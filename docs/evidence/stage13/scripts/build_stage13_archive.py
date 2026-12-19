#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Stage 13 evidence index / inventory / summary / release-snapshot ZIP builder.

Deterministic archive: entries sorted, fixed timestamp 1980-01-01T00:00:00Z,
deflate. MANIFEST.sha256 lists every entry except itself as
'<sha256>  <size:>10>  <rel>'. Re-running overwrites the ZIP and the generated
EVIDENCE-INDEX.md, SUMMARY.md and INVENTORY.txt.

Usage: python docs/evidence/stage13/scripts/build_stage13_archive.py [--no-zip]
"""
import hashlib
import os
import sys
import zipfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", "..", ".."))
EV = "docs/evidence/stage13"
ZIP_OUT = "dist/Stage13-Evidence-and-Release.zip"
GENERATED = {"EVIDENCE-INDEX.md", "SUMMARY.md", "INVENTORY.txt"}
FIXED = (1980, 1, 1, 0, 0, 0)

EXTERNAL = [
    "docs/阶段13-UAC自提权去窗口与日志两档.md",
    "docs/STAGE13_UAC_ELEVATION_WINDOWLESS_LOGS.en.md",
    "dist/notes-3.1.0.release.md",
    "README.md", "README.en.md",
    "docs/ADR.md", "docs/ADR.en.md",
    "开发日志.md", "CHANGELOG.en.md",
    "AGENTS.md", "第三方组件许可.txt",
    "rust/Cargo.toml", "rust/Cargo.lock",
    "tools/installer/DroidExtend.iss", "android/AndroidManifest.xml",
    ".github/workflows/rust.yml", ".github/workflows/ci.yml",
    "tools/toolchain.lock.json",
    "rust/xtask/Cargo.toml", "rust/xtask/src/main.rs", "rust/xtask/src/build.rs",
    "rust/xtask/src/release.rs", "rust/xtask/src/autorel.rs",
    "rust/xtask/tests/stage9_packaging.rs", "rust/xtask/tests/vdd_install_cmd.rs",
    "rust/dx-app/Cargo.toml", "rust/dx-app/src/win.rs", "rust/dx-app/src/main.rs",
    "rust/dx-app/src/cli.rs", "rust/dx-app/src/cli/gui.rs",
    "rust/dx-app/assets/manual_zh.txt", "rust/dx-app/assets/manual_en.txt",
    "rust/dx-app/assets/about_zh.txt", "rust/dx-app/assets/about_en.txt",
    "rust/dx-app/assets/changelog_zh.txt", "rust/dx-app/assets/changelog_en.txt",
    "rust/dx-core/src/clock.rs", "rust/dx-core/src/log.rs", "rust/dx-core/src/settings.rs",
    "rust/dx-display/src/vdd.rs", "rust/dx-display/src/win32.rs",
    "rust/dx-shell/src/bridge.rs", "rust/dx-shell/src/tray.rs",
    "rust/dx-shell/src/single.rs", "rust/dx-shell/src/gui.rs",
    "rust/dx-shell/web/app.js", "rust/dx-session/src/watchdog.rs",
]

GROUP_LABELS = [
    ("build", "build: 产物哈希/构建日志"),
    ("e2e", "e2e: 全量真机测试（mirror 163/163 证据 61 文件）"),
    ("gates", "gates: 门禁日志（fmt/clippy/tests/xtask-check/verify-version/en-locale）"),
    ("probe/verbose", "probe/verbose: mirror 简洁/完整日志探针 28/28"),
    ("probe/native-verbose", "probe/native-verbose: native/NVENC 日志与无窗口审计 34/34"),
    ("release", "release: 发布时快照（README 中英 + notes-3.1.0）"),
    ("scripts", "scripts: 探针/门禁/稳定性/归档脚本"),
    ("stability", "stability: GUI 稳定性（1260 s / 2400 s 提前结束）"),
    ("uac-extend", "uac-extend: 扩展屏 UAC 自提权真机 21/22 + 手动关窗 5/5"),
]


def sha256_bytes(data):
    return hashlib.sha256(data).hexdigest()


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def collect():
    files = set()
    for rel in EXTERNAL:
        p = os.path.join(ROOT, rel)
        if not os.path.isfile(p):
            raise SystemExit("missing external input: " + rel)
        files.add(rel)
    ev_root = os.path.join(ROOT, EV)
    for dirpath, dirnames, filenames in os.walk(ev_root):
        dirnames.sort()
        for name in sorted(filenames):
            full = os.path.join(dirpath, name)
            rel = os.path.relpath(full, ROOT).replace(os.sep, "/")
            if os.path.dirname(rel) == EV and name in GENERATED:
                continue
            files.add(rel)
    return sorted(files)


def group_of(rel):
    if rel.startswith(EV + "/"):
        sub = rel[len(EV) + 1:]
        if "/" in sub:
            top = sub.split("/")[0]
            if top == "probe":
                return "probe/" + sub.split("/")[1]
            return top
        return "evidence 顶层"
    if rel.startswith("docs/阶段13") or rel.startswith("docs/STAGE13"):
        return "报告: 中文/英文验收报告"
    if rel.startswith("dist/notes-"):
        return "发布说明: notes-3.1.0.release.md"
    return "冻结源文件: 源码/配置/ADR/README/日志/许可"


def label_of(group):
    for g, lab in GROUP_LABELS:
        if g == group:
            return lab
    return group


def main():
    no_zip = "--no-zip" in sys.argv
    files = collect()
    entries = []
    for rel in files:
        full = os.path.join(ROOT, rel)
        data = open(full, "rb").read()
        entries.append({"rel": rel, "size": len(data), "sha": sha256_bytes(data), "data": data})

    groups = {}
    for e in entries:
        g = group_of(e["rel"])
        groups.setdefault(g, []).append(e)

    order = [g for g, _ in GROUP_LABELS] + ["evidence 顶层", "报告: 中文/英文验收报告",
             "发布说明: notes-3.1.0.release.md", "冻结源文件: 源码/配置/ADR/README/日志/许可"]
    group_names = [g for g in order if g in groups] + sorted(g for g in groups if g not in order)

    total_bytes = sum(e["size"] for e in entries)
    total_files = len(entries)
    BT = chr(96)

    inv = ["# Stage 13 payload inventory — %d files, %d bytes" % (total_files, total_bytes),
           "# <sha256>  <size>  <repo-relative path>"]
    for e in entries:
        inv.append("%s  %10d  %s" % (e["sha"], e["size"], e["rel"]))
    inv_text = "\n".join(inv) + "\n"

    idx = ["# Stage 13 Evidence Index — DroidExtend 3.1.0", "",
           "阶段 13（启动一次 UAC 自提权、去 PowerShell/cmd 窗口与日志两档）验收证据索引。由 " + BT + "docs/evidence/stage13/scripts/build_stage13_archive.py" + BT + " 生成。", "",
           "## 摘要", "",
           "| 项 | 值 |", "|---|---|",
           "| 生成时间 | 2026-12-20 |",
           "| 归档载荷文件数 | %d（另有 SUMMARY.md、EVIDENCE-INDEX.md、INVENTORY.txt 与 MANIFEST.sha256） |" % total_files,
           "| 归档载荷总字节 | %s |" % format(total_bytes, ","),
           "| 目标版本 | 3.1.0（正式版；versionCode 79；24 处版本字面量） |",
           "| 复核 | " + BT + "verifier-report.md" + BT + "（21,212 B，" + BT + "3708b34b…" + BT + "，带条件 PASS，BLOCKER 0） |",
           "| 发布事实 | 发布前快照；发布后回填 docs 报告 §5.2、" + BT + "release/release-record.md" + BT + "、日志 §79.3 与 README |", "",
           "## 分组统计", "",
           "| 分组 | 文件数 | 字节 |", "|---|---|---|"]
    for g in group_names:
        es = groups[g]
        idx.append("| %s | %d | %s |" % (label_of(g), len(es), format(sum(e["size"] for e in es), ",")))
    for g in group_names:
        idx += ["", "## " + label_of(g), "", "| 文件 | 字节 | SHA-256 |", "|---|---|---|"]
        for e in sorted(groups[g], key=lambda x: x["rel"]):
            idx.append("| " + BT + e["rel"] + BT + " | " + format(e["size"], ",") + " | " + BT + e["sha"] + BT + " |")
    idx_text = "\n".join(idx) + "\n"

    groups_md = "\n".join("| %s | %d | %s |" % (label_of(g), len(groups[g]), format(sum(e["size"] for e in groups[g]), ",")) for g in group_names)
    summary = """# Stage 13 Evidence Summary — DroidExtend 3.1.0

生成：2026-12-20；目标版本 3.1.0（正式版，versionCode 79）；基线 3.0.2 / 阶段 12。

归档载荷 {n} 个文件、{b} 字节（不含 MANIFEST 与生成时自计的 INVENTORY）；生成文件 SUMMARY.md/EVIDENCE-INDEX.md/INVENTORY.txt 一并入包。

| 分组 | 文件数 | 字节 |
|---|---|---|
{gm}

## 关键结论（2026-12-20 03:00 冻结，发布前）

- 需求（m69888/m70017）：启动时只自动请求一次 UAC；不要 PowerShell/cmd 窗口；日志默认回到 2.x 简洁输出、可选完整日志。实现：win.rs 启动自提权（--no-elevate 可跳过）、vdd.rs 原生 pnputil 隐藏执行、全部子进程 CREATE_NO_WINDOW、托盘原生气泡；dx-core 本地时间 + 两级日志，log_verbose 默认 false（ADR-015）。
- 门禁（gates/，02:51–02:53）：fmt/clippy/xtask-check/verify-version/tests-en 均 exit 0；cargo test --workspace 39 suites / 1,388 passed / 0 failed / 0 ignored；verify-version 3.1.0 / vc79 / 24 literals。
- 冻结产物（build/ARTIFACTS.txt）：exe 4,901,888 B a3d1daaf…、APK 157,987 B 628d1270…（vc79）、Setup 28,168,109 B 4657defd…（02:57 冻结）。
- 探针：mirror probe_verbose2.py 28/28；native/NVENC + 无窗口审计 probe_native_verbose.py 34/34（869 次窗口采样零可见控制台/shell 窗口）。
- 全量真机 e2e（最终 exe，mirror --no-elevate）：首轮 162/163（mirror120 瞬时 94 fps），重跑 mirror120 24/24，合计 163/163。
- 扩展屏 UAC 自提权真机（用户点 consent 一次）：探针 21/22（唯一失败为非提权探针 WM_CLOSE 被 UIPI 拦截）；用户手动关窗 5/5；consent.exe 全程 1 次、流中与关窗 0 次；采集 60 fps · 发送 9.4 Mbps · 手机 收 60 fps / 显示 60 fps · 17 ms；关窗后驱动关闭、无残留。
- 稳定性：1260 s / 2400 s 提前结束（用户要求尽快发布），43 采样存活、4 次交互正常；未宣称 40 分钟通过。
- 复核：verifier-report.md 带条件 PASS（BLOCKER 0）；MAJOR-1（xtask 版本号碰撞测试）已修、MINOR-1（CLI Logger 仍 UTC+[INFO]）接受留 3.1.1、MINOR-2 误判已澄清。
- 发布：发布前快照；release commit/tag/URL、6 资产 SHA256 与 CI 结论发布后回填 docs 报告 §5.2、release/release-record.md 与开发日志 §79，不重写本 ZIP。
""".format(n=total_files, b=format(total_bytes, ","), gm=groups_md)
    summary_bytes = summary.encode("utf-8")
    idx_bytes = idx_text.encode("utf-8")
    inv_bytes = inv_text.encode("utf-8")

    with open(os.path.join(ROOT, EV, "INVENTORY.txt"), "wb") as f:
        f.write(inv_bytes)
    with open(os.path.join(ROOT, EV, "EVIDENCE-INDEX.md"), "wb") as f:
        f.write(idx_bytes)
    with open(os.path.join(ROOT, EV, "SUMMARY.md"), "wb") as f:
        f.write(summary_bytes)

    all_entries = list(entries)
    for name, data in (("SUMMARY.md", summary_bytes), ("EVIDENCE-INDEX.md", idx_bytes), ("INVENTORY.txt", inv_bytes)):
        all_entries.append({"rel": EV + "/" + name, "size": len(data), "sha": sha256_bytes(data), "data": data})
    all_entries.sort(key=lambda e: e["rel"])

    manifest_lines = ["%s  %10d  %s" % (e["sha"], e["size"], e["rel"]) for e in all_entries]
    manifest = ("\n".join(manifest_lines) + "\n").encode("utf-8")

    if not no_zip:
        zpath = os.path.join(ROOT, ZIP_OUT)
        os.makedirs(os.path.dirname(zpath), exist_ok=True)
        with zipfile.ZipFile(zpath, "w", compression=zipfile.ZIP_DEFLATED) as z:
            for e in all_entries:
                zi = zipfile.ZipInfo(e["rel"], date_time=FIXED)
                zi.compress_type = zipfile.ZIP_DEFLATED
                zi.create_system = 0
                zi.external_attr = (0o100644 << 16)
                z.writestr(zi, e["data"], compress_type=zipfile.ZIP_DEFLATED)
            zi = zipfile.ZipInfo("MANIFEST.sha256", date_time=FIXED)
            zi.compress_type = zipfile.ZIP_DEFLATED
            zi.create_system = 0
            zi.external_attr = (0o100644 << 16)
            z.writestr(zi, manifest, compress_type=zipfile.ZIP_DEFLATED)
        zsize = os.path.getsize(zpath)
        zsha = sha256_file(zpath)
        print("ZIP %s entries=%d size=%d sha256=%s" % (ZIP_OUT, len(all_entries) + 1, zsize, zsha))

    print("payload files=%d bytes=%d; manifest entries=%d" % (total_files, total_bytes, len(all_entries)))
    for g in group_names:
        print("  %-24s files=%3d bytes=%d" % (g, len(groups[g]), sum(e["size"] for e in groups[g])))


if __name__ == "__main__":
    main()
