# Stage 16 Evidence — Summary

DroidExtend 3.2.2 (Stage 16): cross-reboot disabled virtual-display node auto-enable (pnputil 1167 fallback to hidden PowerShell Enable-PnpDevice), OEM-code-page pnputil decoding, and full readable error messages.

- Repository: DroidExtend (`rust-rewrite`)
- Version: 3.2.2 / versionCode 82
- Archive generated: 2026-12-20 18:34 UTC
- Payload files: 176 (25,191,887 bytes)
- Deterministic ZIP: `dist/Stage16-Evidence-and-Release.zip` (payload + `EVIDENCE-INDEX.md`, `SUMMARY.md`, `INVENTORY.txt`, `MANIFEST.sha256`)

## Final artifacts (release snapshot)

| Artifact | Size (bytes) | SHA-256 |
| --- | ---: | --- |
| `dist/dx-app-3.2.2.exe` | 5,573,632 | `50723fe4519519518b33239fe8ddf2a1260d9c6beecd5db5e313e242fd837649` |
| `dist/DroidExtend.apk` (vc82) | 157,987 | `4f679f7bb6b2f418d043636079bb4e5f244eaebb8cc7f451da2735fa2de26d99` |
| `dist/DroidExtend-Setup-3.2.2.exe` | 28,338,063 | `0b337d7b4ceb0ac851373c0b0a6208dbffe8a52c4ad0fd538516e0ff12a57697` |
| `dist/notes-3.2.2.release.md` (pre-release) | 21,671 | `79930d26aa408365154f2c5af76061c8e57684f903ff590b5a360c01e23fae4a` |
| `docs/evidence/stage16/verifier-report.md` (v1.1) | 42,716 | `82fe64eb5770adb4d38e9dcc1ba7fd9bdb40ec87e728184e03a9c2bf5503d08a` |

## Verification at a glance

- Gates (`gates/`): fmt exit 0, clippy exit 0, workspace tests 39 suites / 1473 passed / 0 failed / 4 ignored, `verify-version` PASS (3.2.2, versionCode 82, 24 literals), `DX_SYSTEM_LANG=en` 39/1473/0/4.
- e2e (`e2e/`): full mirror suite 163/163 on exe `50723fe4…` (minor1 rerun 22/22 after backing up and temporarily removing the user autostart task; task restored).
- Elevated extend probe (`probe/extend/`): 21/21 — disabled node problem 22 → product auto-enables → extended screen DISPLAY40 1920x1080@60 → 60 fps/10 Mbps/16 ms, first frame, phone screenshot, clean exit, deep disable and cleanup re-enable; `fallback_used=False` (pnputil succeeded in-session; cross-reboot 1167 fallback verified separately on real hardware and by unit/integration tests).
- Upgrade (`upgrade/`): real silent upgrade 3.2.1→3.2.2 with the frozen Setup 20/20 (Setup rc=0 in 2.70 s; registry 3.2.2, install location kept, shortcut args gui, icon resource 1, APK vc82, no new directory, smoke launch/exit 0).
- Stability (`stability/`): not rerun for Stage 16 (shortened testing at user request); recorded honestly, not as PASS.
- Verifier report: `verifier-report.md` v1.1 (conditional PASS; BLOCKER 0, MAJOR 0, MINOR 2, OBS 8, NIT 0).

## Contents by group

### 冻结源文件（源码/配置/ADR/README/日志/许可） (45 files)

- `.github/workflows/ci.yml`
- `.github/workflows/rust.yml`
- `AGENTS.md`
- `CHANGELOG.en.md`
- `DroidExtend.ico`
- `README.en.md`
- `README.md`
- `android/AndroidManifest.xml`
- `docs/ADR.en.md`
- `docs/ADR.md`
- `rust/Cargo.lock`
- `rust/Cargo.toml`
- `rust/README.en.md`
- `rust/README.md`
- `rust/dx-app/Cargo.toml`
- `rust/dx-app/assets/changelog_en.txt`
- `rust/dx-app/assets/changelog_zh.txt`
- `rust/dx-app/assets/manual_en.txt`
- `rust/dx-app/assets/manual_zh.txt`
- `rust/dx-app/build.rs`
- `rust/dx-app/src/cli.rs`
- `rust/dx-app/src/cli/gui.rs`
- `rust/dx-app/src/cli/tools.rs`
- `rust/dx-app/src/main.rs`
- `rust/dx-app/tests/stage7_cli.rs`
- `rust/dx-core/src/version.rs`
- `rust/dx-core/tests/stage1_contract.rs`
- `rust/dx-device/src/apk/tests.rs`
- `rust/dx-device/tests/stage2_contract.rs`
- `rust/dx-display/Cargo.toml`
- `rust/dx-display/src/display.rs`
- `rust/dx-display/src/lib.rs`
- `rust/dx-display/src/vdd.rs`
- `rust/dx-display/src/win32.rs`
- `rust/dx-session/tests/server_loopback.rs`
- `rust/xtask/Cargo.toml`
- `rust/xtask/src/autorel.rs`
- `rust/xtask/src/build.rs`
- `rust/xtask/src/main.rs`
- `rust/xtask/src/release.rs`
- `rust/xtask/tests/stage9_packaging.rs`
- `tools/installer/DroidExtend.iss`
- `tools/toolchain.lock.json`
- `开发日志.md`
- `第三方组件许可.txt`

### 发布说明（notes） (1 files)

- `dist/notes-3.2.2.release.md`

### 验收报告 (2 files)

- `docs/STAGE16_FIX_CROSS_REBOOT_VDD_ENABLE_AND_ERRORS.en.md`
- `docs/阶段16-修复跨重启后虚拟屏无法启用与错误信息.md`

### 证据顶层 (2 files)

- `docs/evidence/stage16/MANIFEST.sha256`
- `docs/evidence/stage16/verifier-report.md`

### 构建与产物 (13 files)

- `docs/evidence/stage16/build/ARTIFACTS.txt`
- `docs/evidence/stage16/build/STAGE16_FACTS.md`
- `docs/evidence/stage16/build/build_apk.log`
- `docs/evidence/stage16/build/build_exe.log`
- `docs/evidence/stage16/build/build_setup_final.log`
- `docs/evidence/stage16/build/build_setup_provisional.log`
- `docs/evidence/stage16/build/clippy.log`
- `docs/evidence/stage16/build/fmt.log`
- `docs/evidence/stage16/build/rebuild_logs.ps1`
- `docs/evidence/stage16/build/summary.txt`
- `docs/evidence/stage16/build/tests-en.log`
- `docs/evidence/stage16/build/tests.log`
- `docs/evidence/stage16/build/verify-version.log`

### 全量镜像 e2e (68 files)

- `docs/evidence/stage16/e2e/DroidExtend-task-backup.xml`
- `docs/evidence/stage16/e2e/e2e-final.log`
- `docs/evidence/stage16/e2e/e2e-minor1-rerun.log`
- `docs/evidence/stage16/e2e/real-full/auto/auto.json`
- `docs/evidence/stage16/e2e/real-full/auto/auto_01_main.png`
- `docs/evidence/stage16/e2e/real-full/auto/auto_desktop.png`
- `docs/evidence/stage16/e2e/real-full/auto/auto_phone.png`
- `docs/evidence/stage16/e2e/real-full/auto/auto_window.png`
- `docs/evidence/stage16/e2e/real-full/minor1-run1-contaminated/m1_01_settings.png`
- `docs/evidence/stage16/e2e/real-full/minor1-run1-contaminated/m1_02_boot.png`
- `docs/evidence/stage16/e2e/real-full/minor1-run1-contaminated/m1_03_boot_on.png`
- `docs/evidence/stage16/e2e/real-full/minor1-run1-contaminated/m1_04_boot_off.png`
- `docs/evidence/stage16/e2e/real-full/minor1-run1-contaminated/minor1.json`
- `docs/evidence/stage16/e2e/real-full/minor1/m1_01_settings.png`
- `docs/evidence/stage16/e2e/real-full/minor1/m1_02_boot.png`
- `docs/evidence/stage16/e2e/real-full/minor1/m1_03_boot_on.png`
- `docs/evidence/stage16/e2e/real-full/minor1/m1_04_boot_off.png`
- `docs/evidence/stage16/e2e/real-full/minor1/minor1.json`
- `docs/evidence/stage16/e2e/real-full/mirror120/mirror120.json`
- `docs/evidence/stage16/e2e/real-full/mirror120/mirror120_after_stop.png`
- `docs/evidence/stage16/e2e/real-full/mirror120/mirror120_desktop.png`
- `docs/evidence/stage16/e2e/real-full/mirror120/mirror120_main.png`
- `docs/evidence/stage16/e2e/real-full/mirror120/mirror120_phone.png`
- `docs/evidence/stage16/e2e/real-full/mirror120/mirror120_phone_restart.png`
- `docs/evidence/stage16/e2e/real-full/mirror120/mirror120_window.png`
- `docs/evidence/stage16/e2e/real-full/mirror30/mirror30.json`
- `docs/evidence/stage16/e2e/real-full/mirror30/mirror30_after_stop.png`
- `docs/evidence/stage16/e2e/real-full/mirror30/mirror30_desktop.png`
- `docs/evidence/stage16/e2e/real-full/mirror30/mirror30_main.png`
- `docs/evidence/stage16/e2e/real-full/mirror30/mirror30_phone.png`
- `docs/evidence/stage16/e2e/real-full/mirror30/mirror30_phone_restart.png`
- `docs/evidence/stage16/e2e/real-full/mirror30/mirror30_window.png`
- `docs/evidence/stage16/e2e/real-full/mirror60/mirror60.json`
- `docs/evidence/stage16/e2e/real-full/mirror60/mirror60_after_stop.png`
- `docs/evidence/stage16/e2e/real-full/mirror60/mirror60_desktop.png`
- `docs/evidence/stage16/e2e/real-full/mirror60/mirror60_main.png`
- `docs/evidence/stage16/e2e/real-full/mirror60/mirror60_phone.png`
- `docs/evidence/stage16/e2e/real-full/mirror60/mirror60_phone_restart.png`
- `docs/evidence/stage16/e2e/real-full/mirror60/mirror60_window.png`
- `docs/evidence/stage16/e2e/real-full/mirror60/toggle_01_settings.png`
- `docs/evidence/stage16/e2e/real-full/mirror60/toggle_02_device.png`
- `docs/evidence/stage16/e2e/real-full/mirror60/toggle_03_device_off.png`
- `docs/evidence/stage16/e2e/real-full/mirror60/toggle_04_device_on.png`
- `docs/evidence/stage16/e2e/real-full/mirror60/toggle_05_main.png`
- `docs/evidence/stage16/e2e/real-full/summary-all-162of163.json`
- `docs/evidence/stage16/e2e/real-full/summary.json`
- `docs/evidence/stage16/e2e/real-full/ui/ui.json`
- `docs/evidence/stage16/e2e/real-full/ui/ui_01_main.png`
- `docs/evidence/stage16/e2e/real-full/ui/ui_02_settings.png`
- `docs/evidence/stage16/e2e/real-full/ui/ui_03_picture.png`
- `docs/evidence/stage16/e2e/real-full/ui/ui_04_about.png`
- `docs/evidence/stage16/e2e/real-full/ui/ui_04_boot.png`
- `docs/evidence/stage16/e2e/real-full/ui/ui_04_codec.png`
- `docs/evidence/stage16/e2e/real-full/ui/ui_04_device.png`
- `docs/evidence/stage16/e2e/real-full/ui/ui_04_look.png`
- `docs/evidence/stage16/e2e/real-full/ui/ui_04_manual.png`
- `docs/evidence/stage16/e2e/real-full/ui/ui_04_notify.png`
- `docs/evidence/stage16/e2e/real-full/ui/ui_05_about_modal.png`
- `docs/evidence/stage16/e2e/real-full/ui/ui_06_after_about_modal.png`
- `docs/evidence/stage16/e2e/real-full/ui/ui_07_manual_modal.png`
- `docs/evidence/stage16/e2e/real-full/ui/ui_08_notify.png`
- `docs/evidence/stage16/e2e/real-full/ui/ui_09_boot.png`
- `docs/evidence/stage16/e2e/real-full/ui/ui_10_main_after.png`
- `docs/evidence/stage16/e2e/real-full/ui/ui_11_ask_close.png`
- `docs/evidence/stage16/e2e/real-full/ui/ui_12_after_cancel.png`
- `docs/evidence/stage16/e2e/real-full/ui/ui_13_ask_close2.png`
- `docs/evidence/stage16/e2e/run_e2e.py`
- `docs/evidence/stage16/e2e/run_minor1.py`

### 门禁日志 (6 files)

- `docs/evidence/stage16/gates/clippy.log`
- `docs/evidence/stage16/gates/fmt.log`
- `docs/evidence/stage16/gates/summary.txt`
- `docs/evidence/stage16/gates/tests-en.log`
- `docs/evidence/stage16/gates/tests.log`
- `docs/evidence/stage16/gates/verify-version.log`

### 真机探针（提权扩展屏与自动启用） (8 files)

- `docs/evidence/stage16/probe/extend/data/DroidExtend.log`
- `docs/evidence/stage16/probe/extend/data/settings.json`
- `docs/evidence/stage16/probe/extend/data/settings.json.bak`
- `docs/evidence/stage16/probe/extend/host-extend.png`
- `docs/evidence/stage16/probe/extend/phone-extend.png`
- `docs/evidence/stage16/probe/extend/probe.log`
- `docs/evidence/stage16/probe/extend/result.json`
- `docs/evidence/stage16/probe/probe_extend_elev.py`

### 发布时快照 (5 files)

- `docs/evidence/stage16/release/README.en.md`
- `docs/evidence/stage16/release/README.md`
- `docs/evidence/stage16/release/notes-3.2.2.release.md`
- `docs/evidence/stage16/release/rust-README.en.md`
- `docs/evidence/stage16/release/rust-README.md`

### 脚本 (17 files)

- `docs/evidence/stage16/scripts/build_stage16_archive.py`
- `docs/evidence/stage16/scripts/common11.py`
- `docs/evidence/stage16/scripts/fill_stage16_docs.py`
- `docs/evidence/stage16/scripts/fix_fill1.py`
- `docs/evidence/stage16/scripts/fix_fill2.py`
- `docs/evidence/stage16/scripts/harness11.py`
- `docs/evidence/stage16/scripts/probe_extend_elev.py`
- `docs/evidence/stage16/scripts/real11_full.py`
- `docs/evidence/stage16/scripts/rebuild_logs.ps1`
- `docs/evidence/stage16/scripts/restart.ps1`
- `docs/evidence/stage16/scripts/run_e2e.py`
- `docs/evidence/stage16/scripts/run_gates.py`
- `docs/evidence/stage16/scripts/run_minor1.py`
- `docs/evidence/stage16/scripts/safe_target11.py`
- `docs/evidence/stage16/scripts/toggle_off.ps1`
- `docs/evidence/stage16/scripts/toggle_on.ps1`
- `docs/evidence/stage16/scripts/upgrade_322.py`

### 稳定性说明 (1 files)

- `docs/evidence/stage16/stability/README.md`

### 真机升级测试（3.2.1→3.2.2） (8 files)

- `docs/evidence/stage16/upgrade/data`
- `docs/evidence/stage16/upgrade/probe-upgrade.log`
- `docs/evidence/stage16/upgrade/result.json`
- `docs/evidence/stage16/upgrade/setup-install.log`
- `docs/evidence/stage16/upgrade/smoke-data/DroidExtend.log`
- `docs/evidence/stage16/upgrade/smoke-data/settings.json`
- `docs/evidence/stage16/upgrade/smoke-data/settings.json.bak`
- `docs/evidence/stage16/upgrade/upgrade_322.py`

## Notes

- Snapshots in `release/` (README, rust READMEs, notes) are the release-time copies; any later docs-only backfill lives in `docs/` and is recorded in `release/release-record.md`.
- `release-record.md`, GitHub API snapshots and CI logs are added after publication and are not part of the ZIP.
