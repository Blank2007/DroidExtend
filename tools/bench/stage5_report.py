"""Stage-5 report aggregation: round summaries + A/B tables (markdown + JSON)."""
from __future__ import annotations

import math
from pathlib import Path

import stats
from stage5_compare import (DASH, _decision_cell, _group_cell, _noise_cell, _num,
                            compare_aa_docs, compare_docs, fmt_num, is_usable,
                            load_round_docs, render_compare_md, summarize_rows)
from stage5_metrics import DEFAULT_COMPARE_METRICS
from stage5_util import SCHEMA_REPORT, TOOL_VERSION, utc_now_iso, write_json

# Candidate (new) -> baseline (old).  First existing pair of arms per row is used.
DEFAULT_PAIRS = [("rust-native", "old-native"), ("rust-ddagrab", "old-ddagrab"),
                 ("rust-gdigrab", "old-gdigrab"), ("rust-native", "native-direct"),
                 ("rust-session", "old-session"), ("native-direct", "old-native")]

LIMITATIONS = [
    "old-* arms: 旧 Capture 不暴露逐 AU 的 fresh/enc_ms，fresh_ratio、enc_ms_* 为空（数据不足）；用 native-direct 或 rust-* 的逐 AU 指标对照。",
    "old-* arms: 每 AU 的 t_stamp 是 host.Capture reader 读到 stdout chunk 的时刻（同 chunk 同 stamp），不是编码完成时刻；只能作到达节奏/字节/keyframe 与 native perf 窗口的对照。",
    "A/A 噪声: 组由同一 arm 的轮次对半分（或奇偶交替）；n<5 时 MDE 由预注册 floor 主导，'噪声内' 的功效有限。",
    "MDE = max(2*SD_diff, floor)：SD_diff 为轮级配对差值(A−B)的样本 SD(n−1)；非配对时为 sqrt(SD_a^2+SD_b^2)。floor 见 stage5_metrics.MDE_FLOORS（审计 §10.5）。",
    "A/B 配对默认按 round_index（每臂每 index 一轮，按序）；round_index 集合不同则退回按排序配对并给出 warning；--paired none 为独立样本比较。",
    "rust 臂 window 以 trace 首个 capture 的 t_stamp 为 anchor + warmup；dx-app 单调时钟若为进程相对时间则 python 时间 = t_launch + trace_t（映射误差为进程启动+时钟初始化，毫秒~几十毫秒级）。",
    "GPU 占用经 nvidia-smi 采样（默认 0.5 s），无 nvidia-smi 时 gpu=null；CPU% 单核为 100%，可 >100；RSS 为 working set 采样。",
    "native-direct 延迟为估计下界: offset = min(t_stamp - native_t_out) 把最优一次 stdout 收包延迟归零; t_enc_done_est = native_t_out + offset; enc_start_est = t_enc_done_est - enc_ms; 不含 socket send; raw stamp-t_out 分位见 capture_meta.raw_stamp_minus_t_out_us。",
    "rust-session 的 phone 指标来自 adb logcat DroidExtend:V 的 perf 行，按 python 收包时间入窗；phone_window_us 与真实会话时钟有收包延迟级偏差；未启用 logcat 时 phone=null。",
    "compare/report 只使用 valid==true 的轮次（--include-invalid 可纳入 invalid 轮次）；failed 轮次永不参与统计。",
]


def _aggregate(values):
    vals = [v for v in values if v is not None]
    s = stats.summarize(vals)
    return {"n": s.get("n"), "mean": s.get("mean"), "sd": s.get("sd"), "cv_pct": s.get("cv_pct"),
            "min": s.get("min"), "p50": s.get("p50"), "max": s.get("max")}


def build_report(out_dir, *, docs=None, metrics=None, all_metrics=False,
                 include_invalid=False, stat="median", n_boot=10000, ci=0.95, seed=0,
                 pairs=None, aa=False):
    out_dir = Path(out_dir)
    if docs is None:
        docs = load_round_docs([out_dir])
    docs = sorted(docs, key=lambda d: (str(d.get("arm")), int(d.get("round_index") or 0),
                                        str(d.get("tag") or ""), str(d.get("_path") or "")))
    usable = [d for d in docs if is_usable(d, include_invalid)]
    arms = sorted({str(d.get("arm")) for d in usable})
    # round table (all docs, including failed)
    rounds = []
    for d in docs:
        h = d.get("headline") or {}
        rounds.append({"arm": d.get("arm"), "round_index": d.get("round_index"),
                       "tag": d.get("tag") or "", "status": d.get("status"),
                       "valid": bool(d.get("valid")), "dir": d.get("run_dir") or str(Path(d.get("_path", "")).parent),
                       "path": d.get("_path"), "error": d.get("error"),
                       "warnings": d.get("warnings") or [],
                       "config_hash": d.get("config_hash"),
                       "headline": h})
    # per-arm aggregates over usable rounds
    arms_out = {}
    for arm in arms:
        ad = [d for d in usable if d.get("arm") == arm]
        keys = sorted({k for d in ad for k, v in (d.get("headline") or {}).items() if _num(v) is not None})
        agg = {k: _aggregate([_num((d.get("headline") or {}).get(k)) for d in ad]) for k in keys}
        arms_out[arm] = {"n_rounds": len(ad), "round_indices": [d.get("round_index") for d in ad],
                         "dirs": [d.get("run_dir") for d in ad], "aggregate": agg}
    # comparisons
    pair_list = list(pairs) if pairs else list(DEFAULT_PAIRS)
    comparisons = []
    for new_arm, old_arm in pair_list:
        a_docs = [d for d in usable if d.get("arm") == new_arm]
        b_docs = [d for d in usable if d.get("arm") == old_arm]
        if not a_docs or not b_docs:
            continue
        cmp_doc = compare_docs(a_docs, b_docs, label_a="%s (new)" % new_arm,
                               label_b="%s (old)" % old_arm, kind="ab", metrics=metrics,
                               all_metrics=all_metrics, stat=stat, n_boot=n_boot, ci=ci,
                               seed=seed, include_invalid=include_invalid)
        cmp_doc["name"] = "%s_vs_%s" % (new_arm, old_arm)
        comparisons.append(cmp_doc)
    aa_list = []
    if aa:
        for arm in arms:
            ad = [d for d in usable if d.get("arm") == arm]
            if len(ad) >= 2:
                try:
                    aa_list.append(compare_aa_docs(ad, arm=arm, metrics=metrics, all_metrics=all_metrics,
                                                   stat=stat, n_boot=n_boot, ci=ci, seed=seed,
                                                   include_invalid=include_invalid))
                except Exception as exc:
                    aa_list.append({"kind": "aa", "error": "%s: %s" % (type(exc).__name__, exc),
                                    "arm": arm})
    warnings = []
    for d in docs:
        if d.get("status") != "ok" or not d.get("valid"):
            warnings.append("round %s/%s: status=%s valid=%s error=%s" % (
                d.get("arm"), d.get("round_index"), d.get("status"), d.get("valid"),
                (d.get("error") or "")[:200]))
    if not usable:
        warnings.append("no usable rounds in %s" % out_dir)
    doc = {
        "schema": SCHEMA_REPORT,
        "tool_version": TOOL_VERSION,
        "created": utc_now_iso(),
        "out_dir": str(out_dir),
        "params": {"stat": stat, "n_boot": int(n_boot), "ci": float(ci), "seed": int(seed),
                   "include_invalid": bool(include_invalid), "aa": bool(aa)},
        "n_docs": len(docs), "n_usable": len(usable),
        "arms": arms_out,
        "rounds": rounds,
        "comparisons": comparisons,
        "aa": aa_list,
        "warnings": warnings,
        "limitations": LIMITATIONS,
    }
    return doc


def _compare_pair_table(cmp_doc, *, legacy_first=True):
    """Compact table: metric | old(B) | new(A) | diff | threshold | CI | decision."""
    lines = ["| 指标 Metric | 旧版 B (均值±SD) | 新版 A (均值±SD) | 差值 A−B | 门限 MDE | 95% CI | Wilcoxon p | 判定 Decision |",
             "|---|---|---|---|---|---|---|---|"]
    for m, r in (cmp_doc.get("metrics") or {}).items():
        ci95 = r.get("ci95") or [None, None]
        test = r.get("test") or {}
        lines.append("| %s | %s | %s | %s | %s | [%s, %s] | %s | %s / %s |" % (
            m, _group_cell(r.get("b")), _group_cell(r.get("a")), fmt_num(r.get("diff")),
            fmt_num(r.get("mde")), fmt_num(ci95[0]), fmt_num(ci95[1]),
            (("%.4g" % test.get("p_value")) if test.get("p_value") is not None else DASH),
            _decision_cell(r), _noise_cell(r)))
    return lines


def render_report_md(rep):
    lines = []
    lines.append("# Stage 5 基准汇总报告 / Stage 5 bench summary report")
    lines.append("")
    lines.append("- generated: %s (tool %s)" % (rep.get("created"), rep.get("tool_version")))
    lines.append("- out dir: %s" % rep.get("out_dir"))
    lines.append("- rounds: %s (usable %s); arms: %s" % (
        rep.get("n_docs"), rep.get("n_usable"), ", ".join(rep.get("arms", {}).keys())))
    lines.append("")
    lines.append("## 1. 轮次 / Rounds")
    lines.append("")
    lines.append("| 臂 Arm | 轮 Round | Tag | 状态 Status | 有效 Valid | FPS | fresh_ratio | 关键帧 Keyframes | 样本 Trace events | 目录 Dir |")
    lines.append("|---|---|---|---|---|---|---|---|---|---|")
    for r in rep.get("rounds") or []:
        h = r.get("headline") or {}
        lines.append("| %s | %s | %s | %s | %s | %s | %s | %s | %s | %s |" % (
            r.get("arm"), r.get("round_index"), r.get("tag") or "", r.get("status"),
            r.get("valid"), fmt_num(h.get("capture_fps_window_mean")),
            fmt_num(h.get("fresh_ratio"), 4) if h.get("fresh_ratio") is not None else DASH,
            h.get("capture_keyframes", DASH), h.get("event_total", DASH),
            Path(str(r.get("dir") or "")).name or r.get("dir")))
    if any((not r.get("valid")) for r in (rep.get("rounds") or [])):
        lines.append("")
        for r in rep.get("rounds") or []:
            if not r.get("valid"):
                lines.append("- 无效/失败 %s r%s: %s" % (r.get("arm"), r.get("round_index"),
                                                          (r.get("error") or "; ".join(r.get("warnings") or []) or "invalid")[:300]))
    lines.append("")
    lines.append("## 2. A/B 对照（旧版 B vs 新版 A）/ A/B comparisons")
    lines.append("")
    cmps = rep.get("comparisons") or []
    if not cmps:
        lines.append("_没有可配对的 valid 轮次（需要新旧两组各至少 1 轮 valid）。/ No comparable pair of valid rounds._")
    for c in cmps:
        a, b = c.get("a") or {}, c.get("b") or {}
        lines.append("### %s" % c.get("name"))
        lines.append("")
        lines.append("- A(new)=%s rounds=%s dirs=%s" % (
            ", ".join(a.get("arms") or a.get("arm") or []), a.get("round_indices"),
            ", ".join(Path(x.get("dir", "")).name for x in (a.get("rounds") or []))))
        lines.append("- B(old)=%s rounds=%s dirs=%s" % (
            ", ".join(b.get("arms") or b.get("arm") or []), b.get("round_indices"),
            ", ".join(Path(x.get("dir", "")).name for x in (b.get("rounds") or []))))
        lines.append("- pairing=%s n_pairs=%s; diff=A−B; MDE=max(2×SD_diff, floor); 95%% CI percentile bootstrap (n_boot=%s); "
                     "Wilcoxon two-sided; 判定/噪声内列同 compare 表。" % (
                         (c.get("pairing") or {}).get("used"), (c.get("pairing") or {}).get("n_pairs"),
                         (c.get("params") or {}).get("n_boot")))
        lines.append("")
        lines += _compare_pair_table(c)
        s = c.get("summary") or {}
        lines.append("")
        lines.append("- summary: within_noise=%s, beyond_noise=%s, insufficient=%s; beyond: %s; regressions: %s; improvements: %s" % (
            s.get("n_within_noise"), s.get("n_beyond_noise"), s.get("n_insufficient"),
            ", ".join(s.get("beyond_noise_metrics") or []) or DASH,
            ", ".join(s.get("regressions") or []) or DASH,
            ", ".join(s.get("improvements") or []) or DASH))
        for w in c.get("warnings") or []:
            lines.append("- warning: %s" % w)
        lines.append("")
    aas = rep.get("aa") or []
    if aas:
        lines.append("## 3. A/A 噪声检验 / A/A noise checks")
        lines.append("")
        for c in aas:
            if c.get("error"):
                lines.append("- %s: ERROR %s" % (c.get("arm"), c.get("error")))
                continue
            aa = c.get("aa") or {}
            s = c.get("summary") or {}
            lines.append("### %s — method=%s; A=%s B=%s; noise_ok=%s; beyond=%s" % (
                aa.get("arm"), aa.get("method"), aa.get("group_a_round_indices"),
                aa.get("group_b_round_indices"), s.get("aa_noise_ok"),
                ", ".join(s.get("beyond_noise_metrics") or []) or DASH))
            lines.append("")
            lines.append("| 指标 | A 均值±SD | B 均值±SD | 差值 A−B | MDE | 95% CI | 噪声内? | 判定 |")
            lines.append("|---|---|---|---|---|---|---|---|")
            for m, r in (c.get("metrics") or {}).items():
                ci95 = r.get("ci95") or [None, None]
                lines.append("| %s | %s | %s | %s | %s | [%s, %s] | %s | %s |" % (
                    m, _group_cell(r.get("a")), _group_cell(r.get("b")), fmt_num(r.get("diff")),
                    fmt_num(r.get("mde")), fmt_num(ci95[0]), fmt_num(ci95[1]),
                    _noise_cell(r), _decision_cell(r)))
            lines.append("")
    lines.append("## 4. 各臂指标聚合 / Per-arm aggregates (valid rounds)")
    lines.append("")
    lines.append("| 指标 Metric | " + " | ".join("%s mean±SD (n)" % a for a in rep.get("arms", {})) + " |")
    lines.append("|---" * (len(rep.get("arms", {})) + 1) + "|")
    show_metrics = metrics_for_table(rep)
    for m in show_metrics:
        cells = []
        for a in rep.get("arms", {}):
            g = ((rep["arms"][a].get("aggregate") or {}).get(m) or {})
            if g.get("n"):
                cells.append("%s ± %s (n=%s)" % (fmt_num(g.get("mean")), fmt_num(g.get("sd")), g.get("n")))
            else:
                cells.append(DASH)
        lines.append("| %s | %s |" % (m, " | ".join(cells)))
    lines.append("")
    lines.append("## 5. 警告、有效性、限制 / Warnings, validity, limitations")
    lines.append("")
    for w in rep.get("warnings") or []:
        lines.append("- WARNING: %s" % w)
    for w in rep.get("limitations") or []:
        lines.append("- LIMITATION: %s" % w)
    lines.append("")
    return "\n".join(lines)


def metrics_for_table(rep):
    """Key headline metrics that exist in any arm aggregate (compact)."""
    present = set()
    for a in (rep.get("arms") or {}).values():
        present |= set((a.get("aggregate") or {}).keys())
    order = ["capture_fps_window_mean", "capture_fps_overall", "capture_mbps_mean", "fresh_ratio",
             "repeats_max", "au_gap_p50_ms", "au_gap_p90_ms", "enc_ms_p50", "enc_ms_p90", "enc_ms_p99",
             "enc_ms_max", "native_perf_enc_p50_ms_median", "native_perf_enc_p90_ms_median",
             "acq_gap_p50_ms", "dropped", "capture_keyframes", "startup_ms", "first_frame_ms",
             "stop_ms", "wall_ms", "stamp_minus_enc_done_p50_ms", "enc_start_to_stamp_p50_ms",
             "stamp_to_send_p50_ms", "send_to_release_est_p50_ms", "enc_start_to_release_lower_p50_ms",
             "enc_start_to_release_lower_p90_ms", "latency_p50_ms", "latency_p90_ms", "latency_max_ms",
             "net_ms_median", "iq_ms_median", "codec_ms_median", "dec_ms_median",
             "recv_fps_mean", "shown_fps_mean", "dropped_out", "skipped", "clock_resync_count",
             "gpu_util_mean", "gpu_power_mean_w", "gpu_temp_max_c", "cpu_total_mean_pct",
             "rss_total_mean_mb"]
    return [m for m in order if m in present]


def write_report(out_dir, rep):
    out = Path(out_dir)
    out.mkdir(parents=True, exist_ok=True)
    jpath = out / "report.json"
    mpath = out / "report.md"
    write_json(jpath, rep)
    mpath.write_text(render_report_md(rep), encoding="utf-8", newline="\n")
    return str(jpath), str(mpath)
