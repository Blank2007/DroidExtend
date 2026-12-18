# Stage 9 lead addendum — reconciliation of verifier MINOR/OBS (verifier report left unmodified) / 阶段 9 负责人补充说明

> Author: lead (2026-12-19, Asia/Shanghai). Scope: documentation reconciliation only. No source, test, installer, evidence raw capture, or verifier report content was modified here.
> 作者：lead（2026-12-19，Asia/Shanghai）。范围：仅文档对账。未修改任何源码、测试、安装器、原始证据捕获或 verifier 报告正文。

## 1. Verifier report status / 复验报告状态

- The independent verifier report `docs/evidence/stage9/verifier-report.md` is kept byte-for-byte as written by `stage6-verifier` (24,123 B, 131 lines, SHA-256 `88c9be011bc57d9632e73d645d1c0db35596d44723e568f31f272721780e7bee`).
- First independent verification returned **FAIL** with a single MAJOR-1 (`build-info` resolved paths from `env::current_dir()`, so `version_code` was `null` when run from `rust/`) plus MINOR-1 (wording). The verifier overwrote its first report with the second-pass report after the fix.
- Second pass on the fixed frozen object: **PASS** within the local verifiable boundary, no open BLOCKER/MAJOR. MAJOR-1 and MINOR-1 are closed per the verifier; MINOR-2 (toolchain lock hashes not auto-enforced), MINOR-3 (citation figures), OBS-7 (document freshness) and OBS-8 (`git_commit: null` at capture time) are listed there as remaining minor/observation items.
- 独立 verifier 报告 `docs/evidence/stage9/verifier-report.md` 按 `stage6-verifier` 原文保留（24,123 B / 131 行，SHA-256 `88c9be011bc57d9632e73d645d1c0db35596d44723e568f31f272721780e7bee`）。首轮 FAIL（仅 MAJOR-1 + MINOR-1 文档）；修复后复验 **PASS**（本地可验证边界，无未关闭 BLOCKER/MAJOR）；MINOR-2/3 与 OBS-7/8 仍记录在报告中。

## 2. Lead corrections applied to Stage 9 reports (MINOR-3, OBS-7) / 负责人对报告的修正

Without editing the verifier report, the lead updated the Stage 9 acceptance reports and implementation report so they no longer contradict the verifier findings:

| Item | Before | After | Where |
| --- | --- | --- | --- |
| MINOR-3: ISS diff | +185 lines | +152/-33 lines | CN report §1.2/§3/§5.1/§11 table; EN §2.4/§12; `report.md` §3 |
| MINOR-3: rust.yml diff | +27 lines | +38/-2 lines | CN §3/§11; EN §12; `report.md` §3 |
| MINOR-3: IssUninstallPolicy tests | 8 tests (EN) | 6 tests (6 enumerated names) | EN §1.2 table, §2.7 |
| MINOR-3: xtask line count | ~2,700 lines | 2,666 lines | CN §3 table; EN §10 |
| OBS-7: verifier state | first pass FAIL / re-verification pending; verifier-report 21,062 B FAIL | second pass PASS; 24,123 B, SHA-256 `88c9be01…7bee`; MINOR-2/3 and OBS-7/8 in this addendum | CN §1.2/§3/§5.1/§6/§11/§12; EN header/§2.8/§4/§8.3/§10; `report.md` §4 |
| Evidence counts/sizes | 15 files; clippy 176 B, fmt 13 B, python-tests 2,652 B, xtask-tests 565 B | 16 files (adds this addendum); clippy 838 B, fmt 0 B, python-tests 5,162 B, xtask-tests 5,240 B — measured on disk | CN §1.3/§5.1/§11; EN §2.8/§8.1; `report.md` §1 |
| Acceptance conclusion | open items included full `xtask check` (UNVERIFIED-8) and independent verifier review | UNVERIFIED-8 closed (local `xtask check` exit 0, 36 suites/1193 passed, re-run by verifier); verifier review PASS; real build/UAC/upgrade/update remain UNVERIFIED | EN §10 item 4; CN §11 |

## 3. Items intentionally left open / 有意保留的开放项

- **MINOR-2**: `tools/toolchain.lock.json` hashes are recorded and checked by the evidence/CI step only; no automatic enforcement inside `xtask` yet. This is a Stage 10 follow-up.
- **OBS-8**: `build-info.json` captured in the uncommitted Stage 9 worktree therefore has `git_commit: null`. Release artifacts are built from the committed main-tree merge and their build-info includes the commit; the worktree capture is retained as-is to preserve the frozen evidence object.
- **UNVERIFIED-1..7, 9**: real APK/EXE/installer build on this worktree, real UAC install/upgrade/uninstall, `/DELETEUSERDATA` runtime, `dx-update`, CI runner run, toolchain hash enforcement, old-2.4.9 upgrade rehearsal. See the acceptance reports §4/§6.
- **Release facts**: the Stage 9 milestone ships with pre-release `v3.0.0-beta.10`; release facts are backfilled after publication in the main tree (development log / CHANGELOG / release notes), never pre-filled in this frozen worktree report.

## 4. Final report fingerprints / 报告最终指纹

| File | Bytes | Lines | SHA-256 |
| --- | --- | --- | --- |
| `docs/阶段9-构建与升级链.md` | 45,524 | 363 | `4bb7a2adf17baecfed5454a38e8f23b10ea122653a36fe7bd00af1288a2ef1c8` |
| `docs/STAGE9_BUILD_AND_UPGRADE.en.md` | 45,248 | 381 | `99dceb1dfe02fc1093c37a6bc1672766205f141b45849163db866962765ae791` |
| `docs/evidence/stage9/report.md` | 8,063 | 57 | `16e744ea6fc7610f0cc14d8df7bdd5b15aa4ca81795b1b154af301d9781ec34a` |
| `docs\evidence\stage9\verifier-report.md` | 24,123 | 132 | `88c9be011bc57d9632e73d645d1c0db35596d44723e568f31f272721780e7bee` |
