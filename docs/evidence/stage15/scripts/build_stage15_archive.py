#!/usr/bin/env python3
"""Build the deterministic Stage 15 evidence archive and generated indexes.

Usage:
  python build_stage15_archive.py            # write generated files + ZIP
  python build_stage15_archive.py --no-zip   # only write generated files
"""
import hashlib
import os
import sys
import zipfile
from datetime import datetime, timezone

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", "..", ".."))
EV_REL = "docs/evidence/stage15"
EV = os.path.join(ROOT, "docs", "evidence", "stage15")
ZIP_REL = "dist/Stage15-Evidence-and-Release.zip"
ZIP_PATH = os.path.join(ROOT, "dist", "Stage15-Evidence-and-Release.zip")
GENERATED = ["EVIDENCE-INDEX.md", "SUMMARY.md", "INVENTORY.txt"]

EXTERNAL = [
    "docs/阶段15-图标托盘激活与安装目录修复.md",
    "docs/STAGE15_ICONS_TRAY_ACTIVATION_INSTALLER.en.md",
    "dist/notes-3.2.1.release.md",
    "README.md", "README.en.md", "rust/README.md", "rust/README.en.md",
    "docs/ADR.md", "docs/ADR.en.md",
    "开发日志.md", "CHANGELOG.en.md",
    "AGENTS.md", "第三方组件许可.txt", "DroidExtend.ico",
    "rust/Cargo.toml", "rust/Cargo.lock",
    "tools/installer/DroidExtend.iss", "android/AndroidManifest.xml",
    ".github/workflows/rust.yml", ".github/workflows/ci.yml",
    "tools/toolchain.lock.json",
    "rust/xtask/Cargo.toml", "rust/xtask/src/main.rs", "rust/xtask/src/build.rs",
    "rust/xtask/src/release.rs", "rust/xtask/src/autorel.rs",
    "rust/xtask/tests/stage9_packaging.rs",
    "rust/dx-app/Cargo.toml", "rust/dx-app/build.rs", "rust/dx-app/src/main.rs",
    "rust/dx-app/src/cli.rs", "rust/dx-app/src/cli/gui.rs", "rust/dx-app/src/cli/tools.rs",
    "rust/dx-app/tests/stage7_cli.rs",
    "rust/dx-app/assets/changelog_zh.txt", "rust/dx-app/assets/changelog_en.txt",
    "rust/dx-shell/Cargo.toml", "rust/dx-shell/src/lib.rs", "rust/dx-shell/src/icon.rs",
    "rust/dx-shell/src/single.rs", "rust/dx-shell/src/gui.rs", "rust/dx-shell/src/tray.rs",
    "rust/dx-shell/src/bridge.rs", "rust/dx-shell/web/app.js",
    "rust/dx-session/tests/server_loopback.rs",
    "rust/dx-core/src/version.rs", "rust/dx-core/tests/stage1_contract.rs",
    "rust/dx-device/src/apk/tests.rs", "rust/dx-device/tests/stage2_contract.rs",
]

GROUP_NOTES = {
    "build": "构建与产物",
    "gates": "门禁日志",
    "probe": "真机探针（图标/激活/托盘）",
    "uac-activate": "提权激活探针",
    "upgrade": "真机升级测试（3.2.0→3.2.1）",
    "e2e": "全量镜像 e2e",
    "stability": "稳定性说明",
    "release": "发布时快照",
    "scripts": "脚本",
}


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        while True:
            b = f.read(1 << 20)
            if not b:
                break
            h.update(b)
    return h.hexdigest()


def group_of(rel):
    if rel.startswith(EV_REL + "/"):
        sub = rel[len(EV_REL) + 1:]
        if "/" in sub:
            top = sub.split("/", 1)[0]
            return GROUP_NOTES.get(top, top)
        return "证据顶层"
    if rel.startswith("docs/阶段15") or rel.startswith("docs/STAGE15"):
        return "验收报告"
    if rel.startswith("dist/notes-"):
        return "发布说明（notes）"
    return "冻结源文件（源码/配置/ADR/README/日志/许可）"


def collect():
    files = []
    for base, dirs, names in os.walk(EV):
        dirs.sort()
        for n in sorted(names):
            if base == EV and n in GENERATED:
                continue
            full = os.path.join(base, n)
            rel = os.path.relpath(full, ROOT).replace(os.sep, "/")
            files.append(rel)
    for rel in EXTERNAL:
        full = os.path.join(ROOT, rel)
        if not os.path.isfile(full):
            raise SystemExit("missing external file: " + rel)
        files.append(rel)
    files = sorted(set(files))
    return files


def build_summary(files, total_bytes):
    now = datetime.now(timezone.utc).strftime("%Y-%m-%d %H:%M UTC")
    groups = {}
    for rel in files:
        groups.setdefault(group_of(rel), []).append(rel)
    lines = [
        "# Stage 15 Evidence — Summary",
        "",
        "DroidExtend 3.2.1 (Stage 15): window/tray/EXE icons, tray reactivation via named event, installer directory hint and desktop shortcut refresh.",
        "",
        "- Repository: DroidExtend (`rust-rewrite`)",
        "- Version: 3.2.1 / versionCode 81",
        "- Archive generated: " + now,
        "- Payload files: %d (%s bytes)" % (len(files), format(total_bytes, ",")),
        "- Deterministic ZIP: ` + ZIP_REL + ` (payload + `EVIDENCE-INDEX.md`, `SUMMARY.md`, `INVENTORY.txt`, `MANIFEST.sha256`)",
        "",
        "## Final artifacts (release snapshot)",
        "",
        "| Artifact | Size (bytes) | SHA-256 |",
        "| --- | ---: | --- |",
        "| `dist/dx-app-3.2.1.exe` | 5,522,944 | `8789a59d3da8eb8241907a6133ac83aa51660f146a91d310ee5b556520a3c407` |",
        "| `dist/DroidExtend.apk` (vc81) | 157,987 | `cc5756684c433009cc57429a97f1c9072e6d594ce3646cefc7733d6b52ccc45d` |",
        "| `dist/DroidExtend-Setup-3.2.1.exe` | 28,328,685 | `f89a373d894c4bdaf5253420205b963ec11a72110ede36c27652cba503241b32` |",
        "| `dist/notes-3.2.1.release.md` | 27,285 | `ebc57e0cc9534a7be7c6922e751877e7ee238e8ed097cbf9d1121f26b55946c3` |",
        "",
        "## Verification at a glance",
        "",
        "- Gates (`gates/`): fmt exit 0, clippy exit 0, workspace tests 39 suites / 1465 passed / 0 failed / 4 ignored, `verify-version` PASS (3.2.1, versionCode 81, 24 literals), `DX_SYSTEM_LANG=en` 39/1465/0/4.",
        "- e2e (`e2e/`): full mirror suite 163/163 on exe `8789a59d…`.",
        "- Probes (`probe/`, `uac-activate/`): non-elevated activation ALL_OK; elevated activation 17/17 with 0 consent episodes; tray overflow shows the DroidExtend icon; EXE icon resource count 1 (32 px and 16 px pixels match the ICO).",
        "- Upgrade (`upgrade/`): real silent upgrade 3.2.0→3.2.1 with the frozen Setup 17/17 (first round 16/17 found the desktop shortcut gap; fixed with `UsePreviousTasks=no`).",
        "- Stability (`stability/`): not rerun for Stage 15 (shortened testing at user request); recorded honestly, not as PASS.",
        "- Verifier report: `verifier-report.md` (conditional PASS; BLOCKER 0, open MAJOR 0, MINOR 2, OBS 12, NIT 0).",
        "",
        "## Contents by group",
        "",
    ]
    for g in groups:
        lines.append("### " + g + " (%d files)" % len(groups[g]))
        lines.append("")
        for rel in groups[g]:
            lines.append("- `" + rel + "`")
        lines.append("")
    lines.append("## Notes")
    lines.append("")
    lines.append("- Snapshots in `release/` (README, rust READMEs, notes) are the release-time copies; any later docs-only backfill lives in `docs/` and is recorded in `release/release-record.md`.")
    lines.append("- `release-record.md`, GitHub API snapshots and CI logs are added after publication and are not part of the ZIP.")
    lines.append("")
    return "\n".join(lines)


def build_index(files, total_bytes):
    now = datetime.now(timezone.utc).strftime("%Y-%m-%d %H:%M UTC")
    lines = [
        "# Stage 15 Evidence Index — DroidExtend 3.2.1",
        "",
        "- Generated: " + now,
        "- Payload: %d files / %s bytes" % (len(files), format(total_bytes, ",")),
        "- Version: 3.2.1 / versionCode 81 / 24 literals",
        "- ZIP: `" + ZIP_REL + "` (deterministic; contains the payload plus `EVIDENCE-INDEX.md`, `SUMMARY.md`, `INVENTORY.txt`, `MANIFEST.sha256`)",
        "",
        "| Path | Size (bytes) | SHA-256 |",
        "| --- | ---: | --- |",
    ]
    for rel in files:
        full = os.path.join(ROOT, rel)
        lines.append("| `%s` | %d | `%s` |" % (rel, os.path.getsize(full), sha256_file(full)))
    lines.append("")
    return "\n".join(lines)


def build_inventory(files):
    out = []
    for rel in files:
        full = os.path.join(ROOT, rel)
        out.append("%s  %10d  %s" % (sha256_file(full), os.path.getsize(full), rel))
    return "\n".join(out) + "\n"


def write_text(path, text):
    data = text.replace("\r\n", "\n").replace("\n", "\r\n").encode("utf-8")
    with open(path, "wb") as f:
        f.write(data)


def deterministic_zip(entries, dest):
    tmp = dest + ".part"
    with zipfile.ZipFile(tmp, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        for rel in sorted(entries):
            full = os.path.join(ROOT, rel)
            zi = zipfile.ZipInfo(rel, date_time=(1980, 1, 1, 0, 0, 0))
            zi.compress_type = zipfile.ZIP_DEFLATED
            zi.external_attr = 0o100644 << 16
            with open(full, "rb") as f:
                z.writestr(zi, f.read())
    os.replace(tmp, dest)


def main():
    files = collect()
    total_bytes = sum(os.path.getsize(os.path.join(ROOT, rel)) for rel in files)
    for n in GENERATED:
        p = os.path.join(EV, n)
        if os.path.exists(p):
            os.remove(p)
    write_text(os.path.join(EV, "EVIDENCE-INDEX.md"), build_index(files, total_bytes))
    write_text(os.path.join(EV, "SUMMARY.md"), build_summary(files, total_bytes))
    write_text(os.path.join(EV, "INVENTORY.txt"), build_inventory(files))
    for n in GENERATED:
        files.append(EV_REL + "/" + n)
    files = sorted(set(files))
    total = sum(os.path.getsize(os.path.join(ROOT, rel)) for rel in files)
    manifest_rows = []
    for rel in files:
        if rel == EV_REL + "/MANIFEST.sha256":
            continue
        full = os.path.join(ROOT, rel)
        manifest_rows.append("%s  %10d  %s" % (sha256_file(full), os.path.getsize(full), rel))
    manifest_path = os.path.join(EV, "MANIFEST.sha256")
    with open(manifest_path, "wb") as f:
        f.write(("\n".join(manifest_rows) + "\n").encode("utf-8"))
    files.append(EV_REL + "/MANIFEST.sha256")
    files = sorted(set(files))
    print("payload files before generated: %d, total bytes before generated: %s" % (len(files) - 4, format(total_bytes, ",")))
    print("entries: %d, manifest rows: %d" % (len(files), len(manifest_rows)))
    if "--no-zip" not in sys.argv:
        deterministic_zip(files, ZIP_PATH)
        zsha = sha256_file(ZIP_PATH)
        print("zip: %s entries=%d bytes=%d sha256=%s" % (ZIP_REL, len(files), os.path.getsize(ZIP_PATH), zsha))
        with zipfile.ZipFile(ZIP_PATH) as z:
            bad = z.testzip()
            names = set(z.namelist())
        print("testzip=%r missing=%d extra=%d" % (bad, len(set(files) - names), len(names - set(files))))


if __name__ == "__main__":
    main()
