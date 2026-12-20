# Stage 15 Evidence — Summary

DroidExtend 3.2.1 (Stage 15): window/tray/EXE icons, tray reactivation via named event, installer directory hint and desktop shortcut refresh.

- Repository: DroidExtend (`rust-rewrite`)
- Version: 3.2.1 / versionCode 81
- Archive generated: 2026-12-20 15:05 UTC
- Payload files: 219 (38,329,364 bytes)
- Deterministic ZIP: ` + ZIP_REL + ` (payload + `EVIDENCE-INDEX.md`, `SUMMARY.md`, `INVENTORY.txt`, `MANIFEST.sha256`)

## Final artifacts (release snapshot)

| Artifact | Size (bytes) | SHA-256 |
| --- | ---: | --- |
| `dist/dx-app-3.2.1.exe` | 5,522,944 | `8789a59d3da8eb8241907a6133ac83aa51660f146a91d310ee5b556520a3c407` |
| `dist/DroidExtend.apk` (vc81) | 157,987 | `cc5756684c433009cc57429a97f1c9072e6d594ce3646cefc7733d6b52ccc45d` |
| `dist/DroidExtend-Setup-3.2.1.exe` | 28,328,685 | `f89a373d894c4bdaf5253420205b963ec11a72110ede36c27652cba503241b32` |
| `dist/notes-3.2.1.release.md` | 27,285 | `ebc57e0cc9534a7be7c6922e751877e7ee238e8ed097cbf9d1121f26b55946c3` |

## Verification at a glance

- Gates (`gates/`): fmt exit 0, clippy exit 0, workspace tests 39 suites / 1465 passed / 0 failed / 4 ignored, `verify-version` PASS (3.2.1, versionCode 81, 24 literals), `DX_SYSTEM_LANG=en` 39/1465/0/4.
- e2e (`e2e/`): full mirror suite 163/163 on exe `8789a59d…`.
- Probes (`probe/`, `uac-activate/`): non-elevated activation ALL_OK; elevated activation 17/17 with 0 consent episodes; tray overflow shows the DroidExtend icon; EXE icon resource count 1 (32 px and 16 px pixels match the ICO).
- Upgrade (`upgrade/`): real silent upgrade 3.2.0→3.2.1 with the frozen Setup 17/17 (first round 16/17 found the desktop shortcut gap; fixed with `UsePreviousTasks=no`).
- Stability (`stability/`): not rerun for Stage 15 (shortened testing at user request); recorded honestly, not as PASS.
- Verifier report: `verifier-report.md` (conditional PASS; BLOCKER 0, open MAJOR 0, MINOR 2, OBS 12, NIT 0).

## Contents by group

### 冻结源文件（源码/配置/ADR/README/日志/许可） (46 files)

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
- `rust/dx-session/tests/server_loopback.rs`
- `rust/dx-shell/Cargo.toml`
- `rust/dx-shell/src/bridge.rs`
- `rust/dx-shell/src/gui.rs`
- `rust/dx-shell/src/icon.rs`
- `rust/dx-shell/src/lib.rs`
- `rust/dx-shell/src/single.rs`
- `rust/dx-shell/src/tray.rs`
- `rust/dx-shell/web/app.js`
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

- `dist/notes-3.2.1.release.md`

### 验收报告 (2 files)

- `docs/STAGE15_ICONS_TRAY_ACTIVATION_INSTALLER.en.md`
- `docs/阶段15-图标托盘激活与安装目录修复.md`

### 构建与产物 (13 files)

- `docs/evidence/stage15/build/ARTIFACTS.txt`
- `docs/evidence/stage15/build/build-exe-321.log`
- `docs/evidence/stage15/build/build_apk_321.log`
- `docs/evidence/stage15/build/build_exe_321.log`
- `docs/evidence/stage15/build/build_exe_321b.log`
- `docs/evidence/stage15/build/build_setup_final.log`
- `docs/evidence/stage15/build/build_setup_provisional.log`
- `docs/evidence/stage15/build/build_setup_provisional2.log`
- `docs/evidence/stage15/build/bump.log`
- `docs/evidence/stage15/build/check_exe_icon.py`
- `docs/evidence/stage15/build/exe-icon-check.log`
- `docs/evidence/stage15/build/make_res.py`
- `docs/evidence/stage15/build/verify_321.log`

### 全量镜像 e2e (59 files)

- `docs/evidence/stage15/e2e/e2e-final.log`
- `docs/evidence/stage15/e2e/real-full/auto/auto.json`
- `docs/evidence/stage15/e2e/real-full/auto/auto_01_main.png`
- `docs/evidence/stage15/e2e/real-full/auto/auto_desktop.png`
- `docs/evidence/stage15/e2e/real-full/auto/auto_phone.png`
- `docs/evidence/stage15/e2e/real-full/auto/auto_window.png`
- `docs/evidence/stage15/e2e/real-full/minor1/m1_01_settings.png`
- `docs/evidence/stage15/e2e/real-full/minor1/m1_02_boot.png`
- `docs/evidence/stage15/e2e/real-full/minor1/m1_03_boot_on.png`
- `docs/evidence/stage15/e2e/real-full/minor1/m1_04_boot_off.png`
- `docs/evidence/stage15/e2e/real-full/minor1/minor1.json`
- `docs/evidence/stage15/e2e/real-full/mirror120/mirror120.json`
- `docs/evidence/stage15/e2e/real-full/mirror120/mirror120_after_stop.png`
- `docs/evidence/stage15/e2e/real-full/mirror120/mirror120_desktop.png`
- `docs/evidence/stage15/e2e/real-full/mirror120/mirror120_main.png`
- `docs/evidence/stage15/e2e/real-full/mirror120/mirror120_phone.png`
- `docs/evidence/stage15/e2e/real-full/mirror120/mirror120_phone_restart.png`
- `docs/evidence/stage15/e2e/real-full/mirror120/mirror120_window.png`
- `docs/evidence/stage15/e2e/real-full/mirror30/mirror30.json`
- `docs/evidence/stage15/e2e/real-full/mirror30/mirror30_after_stop.png`
- `docs/evidence/stage15/e2e/real-full/mirror30/mirror30_desktop.png`
- `docs/evidence/stage15/e2e/real-full/mirror30/mirror30_main.png`
- `docs/evidence/stage15/e2e/real-full/mirror30/mirror30_phone.png`
- `docs/evidence/stage15/e2e/real-full/mirror30/mirror30_phone_restart.png`
- `docs/evidence/stage15/e2e/real-full/mirror30/mirror30_window.png`
- `docs/evidence/stage15/e2e/real-full/mirror60/mirror60.json`
- `docs/evidence/stage15/e2e/real-full/mirror60/mirror60_after_stop.png`
- `docs/evidence/stage15/e2e/real-full/mirror60/mirror60_desktop.png`
- `docs/evidence/stage15/e2e/real-full/mirror60/mirror60_main.png`
- `docs/evidence/stage15/e2e/real-full/mirror60/mirror60_phone.png`
- `docs/evidence/stage15/e2e/real-full/mirror60/mirror60_phone_restart.png`
- `docs/evidence/stage15/e2e/real-full/mirror60/mirror60_window.png`
- `docs/evidence/stage15/e2e/real-full/mirror60/toggle_01_settings.png`
- `docs/evidence/stage15/e2e/real-full/mirror60/toggle_02_device.png`
- `docs/evidence/stage15/e2e/real-full/mirror60/toggle_03_device_off.png`
- `docs/evidence/stage15/e2e/real-full/mirror60/toggle_04_device_on.png`
- `docs/evidence/stage15/e2e/real-full/mirror60/toggle_05_main.png`
- `docs/evidence/stage15/e2e/real-full/summary.json`
- `docs/evidence/stage15/e2e/real-full/ui/ui.json`
- `docs/evidence/stage15/e2e/real-full/ui/ui_01_main.png`
- `docs/evidence/stage15/e2e/real-full/ui/ui_02_settings.png`
- `docs/evidence/stage15/e2e/real-full/ui/ui_03_picture.png`
- `docs/evidence/stage15/e2e/real-full/ui/ui_04_about.png`
- `docs/evidence/stage15/e2e/real-full/ui/ui_04_boot.png`
- `docs/evidence/stage15/e2e/real-full/ui/ui_04_codec.png`
- `docs/evidence/stage15/e2e/real-full/ui/ui_04_device.png`
- `docs/evidence/stage15/e2e/real-full/ui/ui_04_look.png`
- `docs/evidence/stage15/e2e/real-full/ui/ui_04_manual.png`
- `docs/evidence/stage15/e2e/real-full/ui/ui_04_notify.png`
- `docs/evidence/stage15/e2e/real-full/ui/ui_05_about_modal.png`
- `docs/evidence/stage15/e2e/real-full/ui/ui_06_after_about_modal.png`
- `docs/evidence/stage15/e2e/real-full/ui/ui_07_manual_modal.png`
- `docs/evidence/stage15/e2e/real-full/ui/ui_08_notify.png`
- `docs/evidence/stage15/e2e/real-full/ui/ui_09_boot.png`
- `docs/evidence/stage15/e2e/real-full/ui/ui_10_main_after.png`
- `docs/evidence/stage15/e2e/real-full/ui/ui_11_ask_close.png`
- `docs/evidence/stage15/e2e/real-full/ui/ui_12_after_cancel.png`
- `docs/evidence/stage15/e2e/real-full/ui/ui_13_ask_close2.png`
- `docs/evidence/stage15/e2e/run_e2e.py`

### 门禁日志 (6 files)

- `docs/evidence/stage15/gates/clippy.log`
- `docs/evidence/stage15/gates/fmt.log`
- `docs/evidence/stage15/gates/summary.txt`
- `docs/evidence/stage15/gates/tests-en.log`
- `docs/evidence/stage15/gates/tests.log`
- `docs/evidence/stage15/gates/verify-version.log`

### 真机探针（图标/激活/托盘） (38 files)

- `docs/evidence/stage15/probe/act/DroidExtend.log`
- `docs/evidence/stage15/probe/act/desktop-1-visible.png`
- `docs/evidence/stage15/probe/act/desktop-2-hidden.png`
- `docs/evidence/stage15/probe/act/desktop-3-reactivated.png`
- `docs/evidence/stage15/probe/act/first-stderr.log`
- `docs/evidence/stage15/probe/act/first-stdout.log`
- `docs/evidence/stage15/probe/act/ico-16.png`
- `docs/evidence/stage15/probe/act/ico-32.png`
- `docs/evidence/stage15/probe/act/icon-default_small.png`
- `docs/evidence/stage15/probe/act/icon-wm_big.png`
- `docs/evidence/stage15/probe/act/icon-wm_small.png`
- `docs/evidence/stage15/probe/act/result.json`
- `docs/evidence/stage15/probe/act/second-stderr.log`
- `docs/evidence/stage15/probe/act/second-stdout.log`
- `docs/evidence/stage15/probe/probe-activate-final.log`
- `docs/evidence/stage15/probe/probe-activate.log`
- `docs/evidence/stage15/probe/probe-activate2.log`
- `docs/evidence/stage15/probe/probe-tray.log`
- `docs/evidence/stage15/probe/probe-tray2-final.log`
- `docs/evidence/stage15/probe/probe-tray2.log`
- `docs/evidence/stage15/probe/probe_activate.py`
- `docs/evidence/stage15/probe/probe_tray.py`
- `docs/evidence/stage15/probe/probe_tray2.py`
- `docs/evidence/stage15/probe/tray/01-before-popup.png`
- `docs/evidence/stage15/probe/tray/02-popup.png`
- `docs/evidence/stage15/probe/tray/03-after-close.png`
- `docs/evidence/stage15/probe/tray/crop-bottom.png`
- `docs/evidence/stage15/probe/tray/crop-overflow.png`
- `docs/evidence/stage15/probe/tray/crop-popup.png`
- `docs/evidence/stage15/probe/tray/crop-tray.png`
- `docs/evidence/stage15/probe/tray/result.json`
- `docs/evidence/stage15/probe/tray/uia-overflow.png`
- `docs/evidence/stage15/probe/tray2/02-overflow-open.png`
- `docs/evidence/stage15/probe/tray2/03-overflow-closed.png`
- `docs/evidence/stage15/probe/tray2/crop-overflow.png`
- `docs/evidence/stage15/probe/tray2/result.json`
- `docs/evidence/stage15/probe/uia_open_overflow.ps1`
- `docs/evidence/stage15/probe/uia_tray.ps1`

### 发布时快照 (5 files)

- `docs/evidence/stage15/release/README.en.md`
- `docs/evidence/stage15/release/README.md`
- `docs/evidence/stage15/release/notes-3.2.1.release.md`
- `docs/evidence/stage15/release/rust-README.en.md`
- `docs/evidence/stage15/release/rust-README.md`

### 脚本 (18 files)

- `docs/evidence/stage15/scripts/build_stage15_archive.py`
- `docs/evidence/stage15/scripts/check_exe_icon.py`
- `docs/evidence/stage15/scripts/common11.py`
- `docs/evidence/stage15/scripts/fill_p1.py`
- `docs/evidence/stage15/scripts/fill_p2.py`
- `docs/evidence/stage15/scripts/fill_p3.py`
- `docs/evidence/stage15/scripts/harness11.py`
- `docs/evidence/stage15/scripts/make_res.py`
- `docs/evidence/stage15/scripts/probe_activate.py`
- `docs/evidence/stage15/scripts/probe_elev_activate.py`
- `docs/evidence/stage15/scripts/probe_tray.py`
- `docs/evidence/stage15/scripts/probe_tray2.py`
- `docs/evidence/stage15/scripts/real11_full.py`
- `docs/evidence/stage15/scripts/run_e2e.py`
- `docs/evidence/stage15/scripts/run_gates.py`
- `docs/evidence/stage15/scripts/safe_target11.py`
- `docs/evidence/stage15/scripts/scan_dirs.py`
- `docs/evidence/stage15/scripts/upgrade_probe.py`

### 稳定性说明 (1 files)

- `docs/evidence/stage15/stability/README.md`

### 提权激活探针 (6 files)

- `docs/evidence/stage15/uac-activate/act_elev/elev-01-visible.png`
- `docs/evidence/stage15/uac-activate/act_elev/elev-02-hidden.png`
- `docs/evidence/stage15/uac-activate/act_elev/elev-03-reactivated.png`
- `docs/evidence/stage15/uac-activate/act_elev/result.json`
- `docs/evidence/stage15/uac-activate/probe-elev-activate.log`
- `docs/evidence/stage15/uac-activate/probe_elev_activate.py`

### 真机升级测试（3.2.0→3.2.1） (23 files)

- `docs/evidence/stage15/upgrade/probe-upgrade.log`
- `docs/evidence/stage15/upgrade/run_admin.py`
- `docs/evidence/stage15/upgrade/set_lnk_empty.ps1`
- `docs/evidence/stage15/upgrade/upgrade-final/data/DroidExtend.log`
- `docs/evidence/stage15/upgrade/upgrade-final/data/settings.json`
- `docs/evidence/stage15/upgrade/upgrade-final/data/settings.json.bak`
- `docs/evidence/stage15/upgrade/upgrade-final/probe.log`
- `docs/evidence/stage15/upgrade/upgrade-final/result.json`
- `docs/evidence/stage15/upgrade/upgrade-final/setup-install.log`
- `docs/evidence/stage15/upgrade/upgrade-pass1/data/DroidExtend.log`
- `docs/evidence/stage15/upgrade/upgrade-pass1/data/settings.json`
- `docs/evidence/stage15/upgrade/upgrade-pass1/data/settings.json.bak`
- `docs/evidence/stage15/upgrade/upgrade-pass1/probe.log`
- `docs/evidence/stage15/upgrade/upgrade-pass1/reset-320.log`
- `docs/evidence/stage15/upgrade/upgrade-pass1/result.json`
- `docs/evidence/stage15/upgrade/upgrade-pass1/setup-install.log`
- `docs/evidence/stage15/upgrade/upgrade-pass2-provisional/data/DroidExtend.log`
- `docs/evidence/stage15/upgrade/upgrade-pass2-provisional/data/settings.json`
- `docs/evidence/stage15/upgrade/upgrade-pass2-provisional/data/settings.json.bak`
- `docs/evidence/stage15/upgrade/upgrade-pass2-provisional/probe.log`
- `docs/evidence/stage15/upgrade/upgrade-pass2-provisional/result.json`
- `docs/evidence/stage15/upgrade/upgrade-pass2-provisional/setup-install.log`
- `docs/evidence/stage15/upgrade/upgrade_probe.py`

### 证据顶层 (1 files)

- `docs/evidence/stage15/verifier-report.md`

## Notes

- Snapshots in `release/` (README, rust READMEs, notes) are the release-time copies; any later docs-only backfill lives in `docs/` and is recorded in `release/release-record.md`.
- `release-record.md`, GitHub API snapshots and CI logs are added after publication and are not part of the ZIP.
