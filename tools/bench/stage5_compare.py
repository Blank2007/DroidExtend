"""Stage-5 A/A and A/B comparison statistics (stdlib only).

Roles: A is the candidate (new) arm and B the baseline (old) arm; the
difference is always A - B.  MDE = max(2 * SD, pre-registered floor), where SD
is the sample SD of the paired round-level differences (unpaired:
sqrt(SD_a^2 + SD_b^2)).  "within_noise" means the difference cannot be
distinguished beyond that MDE (95% CI includes 0, or |diff| <= MDE).

All tests come from tools/bench/stats.py (compare_groups, summarize,
noise_floor, Wilcoxon signed-rank, Hodges-Lehmann, paired bootstrap CI).
"""
from __future__ import annotations

import json
import math
from pathlib import Path

import stats
from stage5_metrics import DEFAULT_COMPARE_METRICS, lower_is_better, mde_floor
from stage5_util import SCHEMA_COMPARE, TOOL_VERSION, utc_now_iso, write_json

MDE_RULE = "max(2 * SD, pre-registered floor)"


def _num(v):
    if isinstance(v, bool) or not isinstance(v, (int, float)):
        return None
    f = float(v)
    return f if math.isfinite(f) else None


# --------------------------------------------------------------------------
# loading / selecting rounds
# --------------------------------------------------------------------------
def load_round_docs(paths):
    """Load round.json docs from round dirs, round.json files or bench dirs."""
    if isinstance(paths, (str, Path)):
        paths = [paths]
    out = []
    seen = set()
    for p in paths:
        p = Path(p)
        cands = []
        if p.is_file() and p.name == "round.json":
            cands = [p]
        elif p.is_dir() and (p / "round.json").is_file():
            cands = [p / "round.json"]
        elif p.is_dir():
            cands = sorted(p.glob("*/round.json"))
            if not cands:
                cands = sorted(p.glob("**/round.json"))
        for c in cands:
            key = str(c.resolve())
            if key in seen:
                continue
            seen.add(key)
            try:
                with open(c, "r", encoding="utf-8") as fh:
                    doc = json.load(fh)
            except Exception as exc:
                out.append({"_path": str(c), "_load_error": "%s: %s" % (type(exc).__name__, exc),
                            "arm": None, "status": "failed", "valid": False})
                continue
            if not isinstance(doc, dict):
                continue
            doc["_path"] = str(c)
            out.append(doc)
    return out


def is_usable(doc, include_invalid=False):
    if doc.get("_load_error"):
        return False
    if include_invalid:
        return doc.get("status") in ("ok", "invalid") and isinstance(doc.get("headline"), dict)
    return bool(doc.get("valid")) and doc.get("status") == "ok"


def filter_docs(docs, arm=None, tag=None, include_invalid=False):
    out = []
    for d in docs:
        if not is_usable(d, include_invalid):
            continue
        if arm is not None and d.get("arm") != arm:
            continue
        if tag is not None and (d.get("tag") or "") != tag:
            continue
        out.append(d)
    out.sort(key=_doc_sort_key)
    return out


def _doc_sort_key(d):
    try:
        idx = int(d.get("round_index") or 0)
    except Exception:
        idx = 0
    return (idx, str(d.get("tag") or ""), str(d.get("_path") or d.get("run_dir") or ""))


def doc_id(d):
    return str(d.get("run_dir") or d.get("_path") or "")


def parse_arm_spec(spec):
    """'arm' or 'arm@tag' -> (arm, tag or None)."""
    s = str(spec or "").strip()
    if "@" in s:
        arm, tag = s.split("@", 1)
        return arm, tag
    return s, None


def candidate_rank(arm):
    order = ["rust-session", "rust-native", "rust-ddagrab", "rust-gdigrab",
             "native-direct", "old-native", "old-ddagrab", "old-gdigrab"]
    try:
        return order.index(arm)
    except ValueError:
        return len(order) + 1


# --------------------------------------------------------------------------
# pairing
# --------------------------------------------------------------------------
def make_pairs(a_docs, b_docs, by="auto"):
    """Return (pairsA, pairsB, info).  by: auto|index|order|none."""
    a_docs = list(a_docs)
    b_docs = list(b_docs)
    info = {"requested": by, "used": None, "n_pairs": 0, "pairs": [],
            "unpaired_a": [], "unpaired_b": []}
    if by == "none":
        info["used"] = "none"
        return a_docs, b_docs, info

    def index_map(docs):
        m = {}
        for d in docs:
            m.setdefault(int(d.get("round_index") or 0), []).append(d)
        return m

    if by in ("auto", "index"):
        ma, mb = index_map(a_docs), index_map(b_docs)
        complete = (set(ma) == set(mb) and all(len(ma[k]) == len(mb[k]) for k in ma))
        if by == "auto" and not complete:
            n = min(len(a_docs), len(b_docs))
            pa, pb = a_docs[:n], b_docs[:n]
            info.update({"used": "order", "n_pairs": n,
                         "pairs": [{"a": doc_id(x), "b": doc_id(y),
                                    "a_round_index": x.get("round_index"),
                                    "b_round_index": y.get("round_index")}
                                   for x, y in zip(pa, pb)],
                         "unpaired_a": [doc_id(x) for x in a_docs[n:]],
                         "unpaired_b": [doc_id(x) for x in b_docs[n:]],
                         "note": "round_index sets differ between arms; paired by sorted order"})
            return pa, pb, info
        pa, pb = [], []
        for k in sorted(set(ma) | set(mb)):
            la, lb = ma.get(k, []), mb.get(k, [])
            for x, y in zip(la, lb):
                pa.append(x)
                pb.append(y)
            info["unpaired_a"] += [doc_id(x) for x in la[len(lb):]]
            info["unpaired_b"] += [doc_id(y) for y in lb[len(la):]]
        info.update({"used": "index", "n_pairs": len(pa),
                     "pairs": [{"a": doc_id(x), "b": doc_id(y),
                                "a_round_index": x.get("round_index"),
                                "b_round_index": y.get("round_index")}
                               for x, y in zip(pa, pb)]})
        if info["unpaired_a"] or info["unpaired_b"]:
            info["note"] = "some rounds had no partner with the same round_index and were left unpaired"
        return pa, pb, info

    n = min(len(a_docs), len(b_docs))
    pa, pb = a_docs[:n], b_docs[:n]
    info.update({"used": "order", "n_pairs": n,
                 "pairs": [{"a": doc_id(x), "b": doc_id(y),
                            "a_round_index": x.get("round_index"),
                            "b_round_index": y.get("round_index")}
                           for x, y in zip(pa, pb)],
                 "unpaired_a": [doc_id(x) for x in a_docs[n:]],
                 "unpaired_b": [doc_id(y) for y in b_docs[n:]]})
    return pa, pb, info


# --------------------------------------------------------------------------
# per-metric comparison row
# --------------------------------------------------------------------------
def _paired_or_unpaired_values(pa, pb, metric, paired):
    va, vb = [], []
    dropped = 0
    if paired:
        for da, db in zip(pa, pb):
            x = _num((da.get("headline") or {}).get(metric))
            y = _num((db.get("headline") or {}).get(metric))
            if x is None or y is None:
                dropped += 1
                continue
            va.append(x)
            vb.append(y)
    else:
        for d in pa:
            x = _num((d.get("headline") or {}).get(metric))
            if x is not None:
                va.append(x)
        for d in pb:
            y = _num((d.get("headline") or {}).get(metric))
            if y is not None:
                vb.append(y)
    return va, vb, dropped


def metric_row(metric, va, vb, *, paired, stat="median", n_boot=10000, ci=0.95,
               seed=0, dropped_pairs=0):
    """One comparison row: stats.compare_groups + MDE/noise verdict fields."""
    floor = float(mde_floor(metric))
    row = {"metric": metric, "mde_floor": floor, "n_dropped_pairs": int(dropped_pairs),
           "mde_rule": MDE_RULE}
    if not va or not vb:
        row.update({"metric": metric, "decision": "insufficient_data",
                    "within_noise": None, "noise_verdict": "insufficient_data",
                    "diff": None, "ci95": None, "mde": None, "mde_2sd": None,
                    "sd_diff": None, "sd_method": None})
        return row
    if paired:
        diffs = [x - y for x, y in zip(va, vb)]
        sd_diff = stats.summarize(diffs)["sd"]
        sd_method = "sample SD (n-1) of paired differences A-B"
    else:
        sd_a = stats.summarize(va)["sd"]
        sd_b = stats.summarize(vb)["sd"]
        sd_diff = math.sqrt(sd_a * sd_a + sd_b * sd_b) if (sd_a is not None and sd_b is not None) else None
        sd_method = "sqrt(SD_a^2 + SD_b^2) (unpaired)"
    mde_2sd = (2.0 * sd_diff) if sd_diff is not None else None
    mde = max(mde_2sd, floor) if mde_2sd is not None else None
    cmp = stats.compare_groups(va, vb, paired=bool(paired), stat=stat, n_boot=n_boot,
                               ci=ci, seed=seed, mde=mde,
                               lower_is_better=lower_is_better(metric), metric=metric)
    row.update(cmp)
    row.update({"mde_floor": floor, "mde_2sd": mde_2sd, "sd_diff": sd_diff,
                "sd_method": sd_method, "mde_rule": MDE_RULE,
                "mean_diff": (sum(va) / len(va) - sum(vb) / len(vb))})
    if cmp.get("diff") is None:
        row.update({"within_noise": None, "noise_verdict": "insufficient_data",
                    "direction": None})
        return row
    diff = float(cmp["diff"])
    ex0 = bool(cmp.get("ci_excludes_zero"))
    exm = bool(cmp.get("exceeds_mde"))
    if mde is None:
        within = None
        verdict = "insufficient_replicates"
    else:
        within = not (ex0 and exm)
        verdict = "within_noise" if within else "beyond_noise"
    row.update({"within_noise": within, "noise_verdict": verdict,
                "direction": "higher" if diff > 0 else ("lower" if diff < 0 else "same"),
                "se_of_diff": (sd_diff / math.sqrt(len(va))) if sd_diff is not None else None})
    # per-group single-sample noise floors (context only; not used for the verdict)
    row["a_noise_floor"] = stats.noise_floor(va, floor)
    row["b_noise_floor"] = stats.noise_floor(vb, floor)
    return row


def available_metrics(docs):
    names = set()
    for d in docs:
        h = d.get("headline") or {}
        for k, v in h.items():
            if _num(v) is not None:
                names.add(k)
    return names


def choose_metrics(docs, metrics=None, all_metrics=False):
    present = available_metrics(docs)
    if metrics is None:
        if all_metrics:
            return sorted(present)
        return [m for m in DEFAULT_COMPARE_METRICS if m in present]
    if isinstance(metrics, str):
        metrics = [x.strip() for x in metrics.split(",") if x.strip()]
    out = []
    for m in metrics:
        if m == "all":
            out.extend(sorted(present))
        else:
            out.append(m)
    seen = set()
    return [m for m in out if not (m in seen or seen.add(m))]


def _rounds_brief(docs):
    return [{"round_index": d.get("round_index"), "tag": d.get("tag") or "",
             "dir": doc_id(d), "status": d.get("status"), "valid": bool(d.get("valid"))}
            for d in docs]


def compare_docs(a_docs, b_docs, *, label_a="A", label_b="B", kind="ab",
                 metrics=None, all_metrics=False, paired_by="auto", stat="median",
                 n_boot=10000, ci=0.95, seed=0, include_invalid=False, notes=None):
    """Compare two doc lists (A = candidate/new, B = baseline/old)."""
    a_docs = [d for d in a_docs if is_usable(d, include_invalid)]
    b_docs = [d for d in b_docs if is_usable(d, include_invalid)]
    a_docs.sort(key=_doc_sort_key)
    b_docs.sort(key=_doc_sort_key)
    warnings = []
    if not a_docs or not b_docs:
        warnings.append("empty group: a=%d b=%d usable rounds" % (len(a_docs), len(b_docs)))
    pairs_a, pairs_b, pairing = make_pairs(a_docs, b_docs, paired_by)
    paired = pairing["used"] in ("index", "order")
    if pairing["used"] == "order" and paired_by == "auto" and kind == "ab":
        warnings.append("round_index sets differ; paired by sorted order instead of round_index")
    if pairing["unpaired_a"] or pairing["unpaired_b"]:
        warnings.append("unpaired rounds ignored: a=%d b=%d" % (len(pairing["unpaired_a"]), len(pairing["unpaired_b"])))
    if len(a_docs) < 2 or len(b_docs) < 2:
        warnings.append("fewer than 2 rounds in a group: SD/MDE cannot be estimated (need >=2 paired rounds)")
    mets = choose_metrics(a_docs + b_docs, metrics, all_metrics)
    rows = {}
    for m in mets:
        va, vb, dropped = _paired_or_unpaired_values(pairs_a, pairs_b, m, paired)
        try:
            rows[m] = metric_row(m, va, vb, paired=paired, stat=stat, n_boot=n_boot,
                                 ci=ci, seed=seed, dropped_pairs=dropped)
        except Exception as exc:  # keep the comparison going for other metrics
            rows[m] = {"metric": m, "decision": "error", "noise_verdict": "error",
                       "within_noise": None, "error": "%s: %s" % (type(exc).__name__, exc)}
    summary = summarize_rows(rows)
    arm_a = sorted({str(d.get("arm")) for d in a_docs})
    arm_b = sorted({str(d.get("arm")) for d in b_docs})
    doc = {
        "schema": SCHEMA_COMPARE,
        "tool_version": TOOL_VERSION,
        "created": utc_now_iso(),
        "kind": kind,
        "a": {"label": label_a, "arms": arm_a, "n_rounds": len(a_docs),
              "round_indices": [d.get("round_index") for d in a_docs],
              "rounds": _rounds_brief(a_docs),
              "headline_mean": {m: (stats.summarize([_num((d.get("headline") or {}).get(m)) for d in a_docs])["mean"])
                                for m in mets}},
        "b": {"label": label_b, "arms": arm_b, "n_rounds": len(b_docs),
              "round_indices": [d.get("round_index") for d in b_docs],
              "rounds": _rounds_brief(b_docs),
              "headline_mean": {m: (stats.summarize([_num((d.get("headline") or {}).get(m)) for d in b_docs])["mean"])
                                for m in mets}},
        "paired": paired,
        "pairing": pairing,
        "params": {"stat": stat, "n_boot": int(n_boot), "ci": float(ci), "seed": int(seed),
                   "diff_definition": "A - B", "mde_rule": MDE_RULE,
                   "alpha": 0.05, "ci_method": "percentile bootstrap (stats.paired_bootstrap_ci via compare_groups)",
                   "wilcoxon": "two-sided signed-rank (exact for n<=12 without ties, else normal approx)"},
        "metrics": rows,
        "summary": summary,
        "warnings": warnings,
        "notes": list(notes or []),
    }
    # round-level raw values are kept for auditability
    doc["raw_values"] = {m: {"a": [_num((d.get("headline") or {}).get(m)) for d in pairs_a],
                              "b": [_num((d.get("headline") or {}).get(m)) for d in pairs_b]}
                          for m in mets} if paired else {
        m: {"a": [_num((d.get("headline") or {}).get(m)) for d in a_docs],
            "b": [_num((d.get("headline") or {}).get(m)) for d in b_docs]} for m in mets}
    return doc


def summarize_rows(rows):
    within, beyond, insuff = [], [], []
    for m, r in rows.items():
        v = r.get("noise_verdict")
        if v == "within_noise":
            within.append(m)
        elif v == "beyond_noise":
            beyond.append(m)
        else:
            insuff.append(m)
    return {
        "n_metrics": len(rows),
        "n_within_noise": len(within),
        "n_beyond_noise": len(beyond),
        "n_insufficient": len(insuff),
        "within_noise_metrics": within,
        "beyond_noise_metrics": beyond,
        "insufficient_metrics": insuff,
        "regressions": [m for m, r in rows.items() if r.get("decision") == "regression"],
        "improvements": [m for m, r in rows.items() if r.get("decision") == "improvement"],
        "ci_excludes_zero_metrics": [m for m, r in rows.items() if r.get("ci_excludes_zero")],
    }


# --------------------------------------------------------------------------
# A/A: one arm, split its rounds into two groups
# --------------------------------------------------------------------------
def split_aa_docs(docs, method="halves"):
    """Split one arm's rounds into two equal groups for an A/A noise check."""
    docs = list(docs)
    docs.sort(key=_doc_sort_key)
    warnings = []
    n = len(docs)
    if n < 2:
        raise ValueError("A/A needs at least 2 usable rounds of the same arm (got %d)" % n)
    if n % 2:
        warnings.append("odd number of rounds (%d): dropped the last round to keep equal group sizes" % n)
        docs = docs[:-1]
    k = len(docs) // 2
    if method == "halves":
        a, b = docs[:k], docs[k:2 * k]
    elif method in ("alternating", "odd-even", "oddeven"):
        a, b = docs[0:2 * k:2], docs[1:2 * k:2]
    else:
        raise ValueError("unknown aa split method %r (halves|alternating)" % (method,))
    return a, b, warnings


def compare_aa_docs(docs, *, arm=None, method="halves", label_prefix="", metrics=None,
                    all_metrics=False, stat="median", n_boot=10000, ci=0.95, seed=0,
                    include_invalid=False, notes=None):
    """A/A noise check: split one arm's rounds into A and B and compare them.

    Expected result: every metric within noise (within_noise != False).  The
    rounds are paired by sorted order (halves) or by position (alternating).
    """
    docs = [d for d in docs if is_usable(d, include_invalid)]
    if arm is not None:
        docs = [d for d in docs if d.get("arm") == arm]
    docs.sort(key=_doc_sort_key)
    arms = sorted({str(d.get("arm")) for d in docs})
    if len(arms) > 1:
        raise ValueError("A/A needs rounds from a single arm; found %s (pass --arm)" % ", ".join(arms))
    a, b, warnings = split_aa_docs(docs, method)
    aa_meta = {"method": method, "arm": arms[0] if arms else None,
               "group_a_round_indices": [d.get("round_index") for d in a],
               "group_b_round_indices": [d.get("round_index") for d in b],
               "group_a_dirs": [doc_id(d) for d in a],
               "group_b_dirs": [doc_id(d) for d in b]}
    doc = compare_docs(a, b, label_a=(label_prefix + "A"), label_b=(label_prefix + "B"),
                       kind="aa", metrics=metrics, all_metrics=all_metrics,
                       paired_by="order", stat=stat, n_boot=n_boot, ci=ci, seed=seed,
                       include_invalid=include_invalid, notes=notes)
    doc["aa"] = aa_meta
    doc["warnings"] = warnings + doc["warnings"]
    beyond = doc["summary"]["beyond_noise_metrics"]
    doc["summary"]["aa_noise_ok"] = (len(beyond) == 0 and doc["summary"]["n_insufficient"] == 0)
    doc["summary"]["aa_within_noise_all"] = len(beyond) == 0
    return doc


# --------------------------------------------------------------------------
# markdown rendering
# --------------------------------------------------------------------------
DASH = "—"


def fmt_num(v, digits=None):
    if v is None:
        return DASH
    try:
        f = float(v)
    except Exception:
        return str(v)
    if not math.isfinite(f):
        return DASH
    if digits is not None:
        return ("%." + str(int(digits)) + "f") % f
    a = abs(f)
    if a >= 1000:
        return "%.1f" % f
    if a >= 100:
        return "%.2f" % f
    if a >= 1:
        return "%.3f" % f
    if a == 0:
        return "0"
    return "%.4g" % f


def _pct(v):
    return DASH if v is None else ("%.1f%%" % v)


def _group_cell(s):
    if not s or s.get("n") in (0, None):
        return DASH
    return "%s ± %s (CV %s, n=%s)" % (fmt_num(s.get("mean")), fmt_num(s.get("sd")),
                                       _pct(s.get("cv_pct")), s.get("n"))


_DECISION_CN = {
    "improvement": "改善",
    "regression": "退化",
    "inconclusive": "不确定",
    "ci_excludes_zero_below_mde": "CI 排除 0 但 < 门限",
    "insufficient_data": "数据不足",
    "error": "计算错误",
}


def _noise_cell(row):
    v = row.get("noise_verdict")
    if v == "within_noise":
        return "是 (噪声内)"
    if v == "beyond_noise":
        return "否 (超噪声)"
    if v == "insufficient_replicates":
        return "重复不足"
    return DASH


def _decision_cell(row):
    d = row.get("decision", "")
    s = _DECISION_CN.get(d, d)
    if row.get("noise_verdict") == "beyond_noise" and d in ("improvement", "regression"):
        s += " ★"
    return s


def render_compare_md(doc):
    lines = []
    kind = doc.get("kind", "ab")
    title = "Stage 5 A/A 噪声对照" if kind == "aa" else "Stage 5 A/B 对照"
    lines.append("# %s / Stage 5 %s comparison" % (title, kind.upper()))
    lines.append("")
    lines.append("- created: %s" % doc.get("created"))
    a, b = doc.get("a") or {}, doc.get("b") or {}
    lines.append("- A (候选 candidate): %s — arms: %s; rounds: %s; dirs: %s" % (
        a.get("label"), ", ".join(a.get("arms") or a.get("arm") or []),
        a.get("round_indices"), ", ".join(x.get("dir", "") for x in (a.get("rounds") or []))))
    lines.append("- B (基线 baseline): %s — arms: %s; rounds: %s; dirs: %s" % (
        b.get("label"), ", ".join(b.get("arms") or b.get("arm") or []),
        b.get("round_indices"), ", ".join(x.get("dir", "") for x in (b.get("rounds") or []))))
    p = doc.get("params") or {}
    pairing = doc.get("pairing") or {}
    lines.append("- pairing: %s (n_pairs=%s, paired=%s)" % (pairing.get("used"), pairing.get("n_pairs"), doc.get("paired")))
    lines.append("- diff = A − B; MDE = max(2×SD_diff, 预注册门限 floor); 95%% CI = percentile bootstrap (n_boot=%s, seed=%s); "
                 "Wilcoxon signed-rank two-sided; HL = Hodges-Lehmann paired estimate; stat=%s"
                 % (p.get("n_boot"), p.get("seed"), p.get("stat")))
    lines.append("- 判定: ★ = CI 排除 0 且 |diff| > MDE (超噪声); 否则在噪声内. 门限来自 stage5_metrics.MDE_FLOORS (审计 §10.5).")
    if kind == "aa":
        aa = doc.get("aa") or {}
        lines.append("- A/A 分组: %s; 组 A rounds=%s, 组 B rounds=%s; 期望: 全部在噪声内; 结果: %s" % (
            aa.get("method"), aa.get("group_a_round_indices"), aa.get("group_b_round_indices"),
            "OK (噪声内)" if (doc.get("summary") or {}).get("aa_within_noise_all") else "发现超噪声差异"))
    lines.append("")
    lines.append("| 指标 Metric | A 均值±SD (CV, n) | B 均值±SD (CV, n) | 差值 A−B | 95% CI | MDE | Wilcoxon p | HL 估计 | 噪声内? | 判定 |")
    lines.append("|---|---|---|---|---|---|---|---|---|---|")
    for m, r in (doc.get("metrics") or {}).items():
        ci95 = r.get("ci95") or [None, None]
        hl = r.get("hodges_lehmann") or {}
        test = r.get("test") or {}
        lines.append("| %s | %s | %s | %s | [%s, %s] | %s | %s | %s | %s | %s |" % (
            m,
            _group_cell(r.get("a")), _group_cell(r.get("b")),
            fmt_num(r.get("diff")),
            fmt_num(ci95[0]), fmt_num(ci95[1]),
            fmt_num(r.get("mde")),
            (("%.4g" % test.get("p_value")) if test.get("p_value") is not None else DASH),
            fmt_num(hl.get("estimate")),
            _noise_cell(r), _decision_cell(r)))
    lines.append("")
    s = doc.get("summary") or {}
    lines.append("## 汇总 Summary")
    lines.append("")
    lines.append("- metrics=%s; within_noise=%s; beyond_noise=%s; insufficient=%s" % (
        s.get("n_metrics"), s.get("n_within_noise"), s.get("n_beyond_noise"), s.get("n_insufficient")))
    lines.append("- beyond noise: %s" % (", ".join(s.get("beyond_noise_metrics") or []) or DASH))
    lines.append("- regressions: %s" % (", ".join(s.get("regressions") or []) or DASH))
    lines.append("- improvements: %s" % (", ".join(s.get("improvements") or []) or DASH))
    if kind == "aa":
        lines.append("- A/A noise OK (no metric beyond noise, none insufficient): %s" % s.get("aa_noise_ok"))
    warns = doc.get("warnings") or []
    if warns:
        lines.append("")
        lines.append("## 警告 Warnings")
        lines.append("")
        for w in warns:
            lines.append("- " + str(w))
    lines.append("")
    return "\n".join(lines)


def write_compare(doc, out_dir, stem="compare"):
    out = Path(out_dir)
    out.mkdir(parents=True, exist_ok=True)
    jpath = out / (stem + ".json")
    mpath = out / (stem + ".md")
    write_json(jpath, doc)
    mpath.write_text(render_compare_md(doc), encoding="utf-8", newline="\n")
    return str(jpath), str(mpath)
