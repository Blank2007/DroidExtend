#!/usr/bin/env python3
"""Generate docs/evidence/stage10/EVIDENCE-INDEX.md from files on disk.

Rerunnable; computes size + SHA-256 for every file under docs/evidence/stage10
(excluding EVIDENCE-INDEX.md itself and __pycache__). Descriptions come from the
static map below; unknown files fall back to directory-level description.
"""
from __future__ import annotations

import hashlib
from datetime import datetime
from pathlib import Path

ROOT = Path(r"D:\dsh projects\droid-extend")
BASE = ROOT / "docs" / "evidence" / "stage10"
OUT = BASE / "EVIDENCE-INDEX.md"

DESCRIPTIONS = {
    "gates/fmt.txt": "cargo fmt --all --check 输出（空文件；exitcodes.txt 记 fmt=0）",
    "gates/clippy.txt": "cargo clippy --workspace --all-targets --offline -- -D warnings 输出（exit 0）",
    "gates/cargo-test.txt": "cargo test --workspace --offline 全量输出",
    "gates/xtask-check.txt": "cargo xtask check（verify-version + 全量测试汇总）输出；37 suites / 1265 passed / 0 failed",
    "gates/verify-version.txt": "cargo xtask verify-version 输出：version check: PASS (3.0.0, versionCode 76, 25 literals checked)",
    "gates/python-tests.txt": "python -B -m unittest 保留的 Python 静态/打包测试输出（Ran 44 tests OK）",
    "gates/exitcodes.txt": "各门禁 exit code 汇总（fmt/clippy/cargo-test/xtask-check/verify-version/python-tests 全 0）",
    "verifier-report.md": "独立验证员阶段 10 验证报告",
    "release/README.md": "v3.0.0 发布前已知事实（分支/HEAD/版本/本地构建资产哈希/notes 终稿）与发布后回填流程；发布记录、tag、Release URL、资产校验表与 CI 链接待发布后在本目录回填（不改写已上传 ZIP 与报告副本）",
    "scripts/build_stage10_archive.py": "可重跑归档脚本：生成 dist/Stage10-Evidence-and-Release.zip（固定时间戳、排序、MANIFEST.sha256），REQUIRED 含 upgrade-fixture",
    "upgrade-fixture/RESULT.md": "MAJOR-1 修复验证结论：Inno 升级后卸载误删用户数据（UninstallLogMode=overwrite + [InstallDelete] _internal/_runtime）",
    "upgrade-fixture/fixture-output.txt": "fixture 实测输出：with_overwrite 保留 settings/日志/data_dir，without_overwrite 对照复现误删（EXPECTED -> OK）",
    "upgrade-fixture/old.iss": "fixture 旧版安装器（镜像 2.4.9：_internal + [UninstallDelete] settings.json/{app}/*）",
    "upgrade-fixture/new.iss": "fixture 新版安装器（含 UninstallLogMode=overwrite + [InstallDelete] _internal，验证 MAJOR-1 修复）",
    "upgrade-fixture/ctrl.iss": "fixture 对照组（同 new.iss 但无 overwrite，复现 MAJOR-1 误删）",
    "upgrade-fixture/run_fixture.py": "fixture 自动运行脚本（无需管理员权限，PrivilegesRequired=lowest）",
    "smoke_b2/final_recheck.json": "smoke 场景 B 最终复核结构化结果（02 单实例诊断/更新模态与 about 等检查）",
    "smoke_b2/final_recheck.log": "smoke 场景 B 最终复核日志",
    "smoke/report.md": "e2e 冒烟报告（GUI-only，最终 38/38 PASS；含 B 项改判 N/A 与新增预期更新模态检查说明）",
    "smoke/smoke.json": "e2e 冒烟最终结构化结果（38 checks）",
    "smoke/smoke.original.json": "e2e 冒烟原始结构化结果（36/38，保留原判）",
    "smoke/SUMMARY.md": "e2e agent 汇总（smoke + stability + 环境 + 未运行项）",
    "smoke/INVENTORY.txt": "e2e 证据文件清单（大小/SHA-256）",
    "stability/STABILITY.md": "40 分钟 GUI 稳定性报告（PASS：约 80 samples、5/5 轻交互、RSS 约 25 MB、无崩溃/窗口存活）",
    "stability/stability.json": "40 分钟 GUI 稳定性结构化结果（最终汇总）",
    "stability/stability.csv": "40 分钟 GUI 稳定性逐样本 CSV（UTF-8-SIG：时间、RSS、CPU、窗口存活等）",
    "stability/stability-samples.jsonl": "40 分钟 GUI 稳定性逐样本 JSONL（约 80 samples）",
}

PREFIX_DESC = {
    "smoke/": "e2e 冒烟证据（GUI-only 窗口/截图/日志；含 SUMMARY.md/INVENTORY.txt）",
    "smoke_b2/": "e2e 场景 B 复核（稳定性实例结束后重跑：final_recheck.json/log 与 final_*.png 截图；原失败因单实例锁非产品缺陷）",
    "stability/": "40 分钟 GUI 稳定性证据（CSV/JSON/日志）",
    "release/": "发布事实与资产哈希证据",
    "scripts/": "证据工具脚本",
    "preflight/": "e2e 预检证据（环境/版本/设备/窗口/优雅退出）",
    "upgrade-fixture/": "MAJOR-1 升级/卸载数据保留 fixture 证据（验证 verifier MAJOR-1 修复）",
}


def sha256(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def describe(rel: str) -> str:
    if rel in DESCRIPTIONS:
        return DESCRIPTIONS[rel]
    for prefix, desc in PREFIX_DESC.items():
        if rel.startswith(prefix):
            return desc
    if rel.startswith("gates/"):
        return "门禁日志"
    if rel.startswith("smoke/"):
        return "e2e 冒烟证据"
    if rel.startswith("stability/"):
        return "稳定性证据"
    return "阶段 10 证据"


def main() -> int:
    files = []
    for p in sorted(BASE.rglob("*")):
        if not p.is_file():
            continue
        if p.name == "EVIDENCE-INDEX.md" or "__pycache__" in p.parts or p.suffix == ".pyc":
            continue
        rel = p.relative_to(BASE).as_posix()
        files.append((rel, p.stat().st_size, sha256(p), describe(rel)))

    total = sum(f[1] for f in files)
    now = datetime.now().strftime("%Y-%m-%d %H:%M:%S %z")
    groups: dict[str, list] = {}
    for f in files:
        key = f[0].split("/")[0] if "/" in f[0] else "(root)"
        groups.setdefault(key, []).append(f)

    lines = [
        "# 阶段 10 证据索引（DroidExtend 3.0.0 正式版与 Python 移除）",
        "",
        f"> 生成时间：{now}（由 `scripts/build_stage10_archive.py` 同目录的归档流程维护；本文件自身不列哈希）。",
        "> 代码基线：主树 `D:\\dsh projects\\droid-extend`，分支 `rust-rewrite`，HEAD `26d8cf6`（阶段 10 功能提交 `d35fb54` 合并）；版本 bump（3.0.0 / versionCode 76）与文档回填在工作树未提交。",
        "> 目录：`docs/evidence/stage10/`；归档：`dist/Stage10-Evidence-and-Release.zip`（用 `scripts/build_stage10_archive.py` 重跑，内含 `MANIFEST.sha256`）。",
        "> 证据来源：lead 门禁（`gates/`）、e2e agent（`D:\\probe_test\\stage10-e2e\\evidence\\` → `smoke/`、`smoke_b2/`、`stability/`）、独立验证员（`verifier-report.md`）、发布回填（`release/README.md`）、本报告归档脚本（`scripts/`）。",
        "",
        "## 1. 汇总",
        "",
        f"- 文件总数（不含本索引）：**{len(files)}**；总大小：**{total:,} B**。",
        "- 分组统计：" + "；".join(f"`{k}` {len(v)} 个 / {sum(x[1] for x in v):,} B" for k, v in groups.items()) + "。",
        "- 门禁结果（摘自 `gates/`）：`exitcodes.txt` 六项全 0；`verify-version.txt` = `version check: PASS (3.0.0, versionCode 76, 25 literals checked)`；`xtask-check.txt` = `37 suites; 1265 passed; 0 failed; 0 ignored`；`python-tests.txt` = `Ran 44 tests ... OK`。",
        "- 验收报告：`docs/阶段10-3.0.0正式版与Python移除.md`（中文）与 `docs/STAGE10_3_0_0_RELEASE.en.md`（英文）；发布说明：`dist/notes-3.0.0.release.md`。",
        "",
        "## 2. 文件清单",
        "",
        "| 路径（相对 `docs/evidence/stage10/`） | 大小 (B) | SHA-256 | 说明 |",
        "| --- | ---: | --- | --- |",
    ]
    for rel, size, digest, desc in files:
        lines.append(f"| `{rel}` | {size:,} | `{digest}` | {desc} |")
    lines += [
        "",
        "## 3. 对账说明",
        "",
        "- **未重跑真机 mirror 流式 / 真机镜像传输**：本次阶段 10 e2e 未重跑真机 mirror 流式（设备处于 `RUNNING_LOCKED` 状态，无法解锁与执行真机操作）；对应验证以阶段 7/8 既有真机证据与本次 GUI-only 冒烟/稳定性证据为准，已在验收报告 §6 UNVERIFIED 与 §5.4 标注（见 `smoke/report.md`、`stability/report.md` 与 `verifier-report.md` 的说明）。",
        "- **GUI-only 冒烟 / 稳定性**：`smoke/` 与 `stability/` 来自 `D:\\probe_test\\stage10-e2e\\evidence\\`，覆盖 3.0.0 exe 的窗口创建、内嵌前端渲染、优雅退出与 40 分钟 GUI 稳定性；启动日志为 `DroidExtend v3.0.0`。",
        "- **构建资产哈希引用**：最终安装器 `dist/DroidExtend-Setup-3.0.0.exe` 28,161,677 B（SHA-256 `e659456fa46aedcfd649254c9f85f7b88aae2aea03e53c4f3b12a14712ea8c5f`，07:13:43 重建，含 MAJOR-1 修复）；e2e 预检记录 `dist/dx-app-3.0.0.exe` 4,880,896 B（SHA-256 `c384a02360055bb53185f2006e58be9f91fe3c71fc7a5a59c652c92ca322db77`）与 `dist/DroidExtend.apk` 162,083 B（SHA-256 `40ae4e42fb5c86485bf5b3efd3705542fb9a148d32227145e096800f8938fc1d`）；apk/exe/安装器本体作为发布资产单独存放，不打入证据 zip。",
        "- **MAJOR-1 修复验证（`upgrade-fixture/`）**：独立验证员 MAJOR-1 指出 Inno 升级默认 append 旧卸载日志导致升级后卸载误删用户数据；修复为 `UninstallLogMode=overwrite` + `[InstallDelete]` 清 `_internal`/`_runtime`。Inno 6.7.3 fixture 实测 `with_overwrite` 升级后卸载保留 settings/日志/data_dir 且升级时删除 `_internal`，`without_overwrite` 对照复现误删；真实 UAC 2.4.9→3.0.0 覆盖安装仍 UNVERIFIED（见报告 §4.1/§6 U1）。",
        "- **第三方组件许可**：`第三方组件许可.txt` 已清理为 8 节 / 249 行 / 14,074 B（VDD、nefcon、FFmpeg、adb、R8/D8、WebView2、Inno Setup、没有用到的），旧 Python/Tcl-Tk/pywebview/pythonnet/PyInstaller 条目已全部删除；仍未逐条列出 Rust crates（U6）。",
        "- **真机已装 APK 版本**：e2e 预检时设备上已装 APK 为 `versionCode=72` / `3.0.0-beta.7`（`preflight.json` 或 `smoke/` 记录）；3.0.0 的 `versionCode 76` APK 已构建但本次未在真机完成安装回归，列入验收报告 §6 UNVERIFIED（U8）。",
        "",
        "## 4. 归档包（`dist/Stage10-Evidence-and-Release.zip`）",
        "",
        "- 由 `scripts/build_stage10_archive.py` 生成，可重跑（固定时间戳 1980-01-01、条目排序、`MANIFEST.sha256` 记录每个条目的 SHA-256 与字节数）。",
        "- 打包内容：`docs/evidence/stage10/**`（含本索引、门禁、MAJOR-1 升级 fixture、冒烟、稳定性、verifier、发布、脚本）、中英文验收报告、`dist/notes-3.0.0.release.md`、`rust/dx-shell/web/**`、关键改动源文件（`tools/installer/DroidExtend.iss`、`tools/release.py`、`tools/auto_release.py`、`rust/dx-app/src/cli.rs`、`rust/dx-app/src/cli/gui.rs`、`rust/dx-shell/src/assets.rs`、`rust/xtask/src/main.rs`、`.github/workflows/{ci,rust}.yml`、`host/version.py`、`android/AndroidManifest.xml`、`tools/toolchain.lock.json`）。",
        "- **不含**：`target/`、`.git/`、`__pycache__/`、以及 `dist/` 下的 exe / apk / Setup 安装器（它们是 GitHub Release 单独发布资产）；zip 目标大小 < 10 MB。",
        "",
        "## 5. 更新记录",
        "",
        f"- {now}：由 `scripts/gen_index.py`（与 `tools/tmp/stage10-evidence/gen_index.py` 一致）扫描磁盘重新生成定稿索引：覆盖 gates/、upgrade-fixture/、smoke/、stability/、release/README.md、verifier-report.md、scripts/；逐文件大小与 SHA-256 均取自磁盘当前值，修复 MINOR-2（06:53 骨架索引大小/哈希不一致且缺文件）。",
        "",
    ]
    OUT.write_text("\n".join(lines), encoding="utf-8", newline="\n")
    print(f"wrote {OUT} files={len(files)} total={total}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())