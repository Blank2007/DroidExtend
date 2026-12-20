# DroidExtend 3.2.2 Stage 16 Acceptance Report: fixing virtual display enablement across reboots and error messages

## What was fixed

- **The virtual display could not be enabled after a reboot**: since 3.1.0 the device-node toggle/restart used pnputil only. On a virtual display node disabled across a reboot (`ROOT\DISPLAY\0001`, ConfigManagerErrorCode 22 / CM_PROB_DISABLED) `pnputil /enable-device` returns exit code 1167 (device not connected), so auto-cast on startup and every retry failed. 3.2.2 falls back to PowerShell when pnputil fails and it is not a user-cancelled UAC (1223) / no-node (4): hidden-window `Enable-PnpDevice` / `Disable-PnpDevice -Confirm:$false` by instance ID with a `Status` check, still with no PowerShell window shown; node restart is now disable + enable + verify OK, with 30 s toggle timeout and 40 s restart timeout.
- **Garbled error output with only the title line left**: pnputil output is decoded with the system OEM code page (Chinese GBK/936) through the new `win32::oem_code_page` / `decode_oem`, and the 「Microsoft PnP 工具」 (Microsoft PnP Tool) title line is stripped; the GUI log replaces `first_line()` with `message_summary()` (joins all non-empty lines), so driver install/uninstall/deep-shutdown/node-disable failures print the full reason; when extend fails the auto-enable failure reason (「自动启用虚拟屏失败：…」 — failed to auto-enable the virtual display) is appended to the error instead of only 「设备节点存在，但屏幕未激活」 (device node exists, but the screen is not active); when both pnputil and PowerShell fail, both sides' details are kept.
- **Version and documents**: 3.2.2 / versionCode 82 (`APP_DATE=2026-12-21`); in-app changelog (zh/en) and manual (zh/en) gain v3.2.2 entries (fix summary first), `DroidExtend.iss` `AppVer` becomes 3.2.2; 3.2.1 can update to 3.2.2 in-app directly.

> - Report date: 2026-12-21
> - Baseline: 3.2.1 (versionCode 81) → target version: 3.2.2 (versionCode 82; APP_DATE=2026-12-21)
> - Verdict: **conditional PASS (backfilled after release)** — the user's 3.2.1 log reports 「驱动操作没有成功：Microsoft PnP 工具」 (driver operation failed: Microsoft PnP Tool) and 「准备拓展屏失败: vdd: 设备节点存在，但屏幕未激活」 (failed to prepare the extended screen: vdd: device node exists, but the screen is not active) are fixed; final gates passed (fmt / clippy / tests / verify-version / EN all green; 39 suites / 1473 passed / 0 failed / 4 ignored), elevated extended-screen real-device probe **21/21** (pnputil succeeded within the same boot, `fallback_used=False`; the cross-reboot 1167 case was separately verified on real hardware and fallback is covered by unit tests), full mirror e2e 163/163 (mirror60 47/47, mirror30 24/24, mirror120 24/24, auto 26/26, ui 20/20, minor1 22/22; the first minor1 run scored 18/22 because of the user's real autostart scheduled task \DroidExtend, which was backed up and temporarily removed via admin_service before rerunning to 22/22 and restoring the task; exe 50723fe4… + APK vc82), real-device installer upgrade 3.2.1→3.2.2 passed 20/20 (final Setup 28,338,063 B 0b337d7b… installed via admin_service with /SILENT /NORESTART over D:\DroidExtend, 3.2.1→3.2.2, Setup rc=0 in 2.70 s; registry, shortcut argument gui, icon resource, APK and no new directory all verified), independent verifier conditional PASS (BLOCKER 0 / MAJOR 0 / MINOR 2 / OBS 8 / NIT 0; report docs/evidence/stage16/verifier-report.md); 3.2.2 was released as [v3.2.2](https://github.com/Blank2007/DroidExtend/releases/tag/v3.2.2) on **2026-12-21 02:36:43 +08** (release id 490295141, stable; CI run 50664141996 success; release facts in §5.2).
> - Chinese version: [阶段16-修复跨重启后虚拟屏无法启用与错误信息.md](阶段16-修复跨重启后虚拟屏无法启用与错误信息.md)
> - Verification report: [docs/evidence/stage16/verifier-report.md](evidence/stage16/verifier-report.md)
> - Evidence index: [docs/evidence/stage16/EVIDENCE-INDEX.md](evidence/stage16/EVIDENCE-INDEX.md); archive `dist/Stage16-Evidence-and-Release.zip` (hash and release facts in §5.2)
> - Note: release facts have been backfilled (§5.2); `dist/Stage16-AcceptanceReport-{zh,en}.md` and the ZIP are release-time snapshots and are not rewritten after publication (this docs copy backfills §5.2 and post-release facts).

## 1 Verdict and Scope

### 1.1 Overall verdict

3.2.2 fixes the two failures in the 3.2.1 log the user posted at 01:03 on 2026-12-21 (「驱动操作没有成功：Microsoft PnP 工具」 and 「准备拓展屏失败: vdd: 设备节点存在，但屏幕未激活」) and makes error messages readable: a virtual display node disabled across a reboot (`ROOT\DISPLAY\0001`, problem 22) that returns 1167 from pnputil now falls back to a hidden-window PowerShell (`Enable-PnpDevice` / `Disable-PnpDevice` by instance ID with a `Status` check); pnputil output is decoded with the OEM code page, the title line is stripped and all non-empty lines are joined; when extend fails the auto-enable failure reason is appended. Capture/encoding, touch, display topology, the protocol and the update chain are untouched; logs, reports and release notes lead with “What was fixed” (user m75339).

| # | User report (m75261 log) | Implementation | Probe/real-device evidence | Verdict |
|---|---|---|---|---|
| 1 | Auto-cast on startup / retries fail with 「驱动操作没有成功：Microsoft PnP 工具」 | `run_toggle_nodes` / `run_restart_nodes` in `vdd.rs`: when pnputil fails and it is not `UAC_CANCELLED(1223)` / `EXIT_NO_NODE(4)`, fall back to `toggle_ps_body` / `restart_ps_body` (`Enable-PnpDevice` / `Disable-PnpDevice -Confirm:$false` by instance ID, checking `Status`); `run_ps_body` runs hidden `CREATE_NO_WINDOW` `powershell.exe -NoProfile -NonInteractive -Command` (UTF-8 output); 30 s toggle timeout, 40 s restart timeout; both sides' details kept when both fail | Elevated extended-screen real-device probe **21/21** (`extend/result.json`): `pnputil /disable-device` creates the disabled state (problem 22) → the product auto-enables the node (log 「虚拟屏已重新启用」 — virtual screen re-enabled) → casting + extended screen succeed; separately, cross-reboot 1167 verified on real hardware (pnputil fails 1167 → PS `Enable-PnpDevice` succeeds in 4.3 s) and 7 new unit tests (fake pnputil/ps scripts simulating fallback and double failure) | **PASS** (boundary: this probe run had `fallback_used=False`, see §4.3) |
| 2 | 「准备拓展屏失败: vdd: 设备节点存在，但屏幕未激活」 | In `display.rs` `extend_inner`, when `ensure_on` fails and the state is not Ready, `ensure.message` (carrying 「自动启用虚拟屏失败：…」) is appended to the error as `{summary_line}；{detail}` | Probe `no_enable_failure_message` passes; the log no longer shows 「设备节点存在，但屏幕未激活」 and instead auto-enables and reaches `extend_display_attached` (`\.\DISPLAY40 -> 1920x1080@60 at (-1920,0)`) | **PASS** |
| 3 | Error log leaves only the 「Microsoft PnP 工具」 title line / garbled Chinese | `win32.rs` adds `oem_code_page()` / `decode_oem()` (`GetOEMCP` + `MultiByteToWideChar`, GBK byte test); `vdd.rs` `run_capture` collects raw stdout+stderr bytes and decodes them with the OEM code page, `clean_pnputil_output` strips the title line; `cli/gui.rs` replaces `first_line()` with `message_summary()` (joins all non-empty lines) and driver install/uninstall/deep-shutdown/node-disable failures print the full reason | Unit tests (GBK bytes, `clean_pnputil_output`, fake-script fallback and double failure); probe `deep_disabled_node_logged`, `clean_shutdown_log` pass | **PASS** |

### 1.2 DoD mapping

| # | Acceptance item | Status | Evidence |
|---|---|---|---|
| 1 | `run_capture` collects raw stdout+stderr bytes and decodes them via `win32::decode_oem` using `GetOEMCP` (no UTF-8 lossy) | Done | §3.1, §3.2, §4.1 |
| 2 | `clean_pnputil_output` strips the 「Microsoft PnP 工具」 title line | Done | §3.1, §4.1 |
| 3 | `run_ps_body`: hidden `CREATE_NO_WINDOW` `powershell.exe -NoProfile -NonInteractive -Command`, UTF-8 output | Done | §3.1, §4.3 |
| 4 | `run_toggle_nodes`: when pnputil fails and it is not `UAC_CANCELLED(1223)` / `EXIT_NO_NODE(4)`, logs 「pnputil 没能切换设备状态，改用 PowerShell 再试一次。」 (pnputil could not toggle the device state, retrying with PowerShell) and falls back to `toggle_ps_body`; 30 s timeout | Done | §3.1, §4.1 |
| 5 | `run_restart_nodes`: falls back to `restart_ps_body`; restart is disable + enable + verify OK; 40 s timeout | Done | §3.1, §4.1 |
| 6 | When both fail the error keeps both pnputil and PowerShell details; an `ensure_on` failure returns a message carrying 「自动启用虚拟屏失败：…」 | Done | §3.1, §4.1 |
| 7 | 7 new vdd unit tests (including fake pnputil/ps scripts for fallback and double failure) and a win32 GBK byte test | Done (full run 39 suites / 1473 passed / 0 failed / 4 ignored) | §3.1, §3.2, §4.1 |
| 8 | `display.rs` `extend_inner`: when `ensure_on` fails and the state is not Ready, appends `ensure.message` to `{summary_line}；{detail}` | Done | §3.3, §4.3 |
| 9 | `dx-app/src/cli/gui.rs`: `first_line()` → `message_summary()` (joins all non-empty lines); driver install/uninstall/deep-shutdown/node-disable failure logs print the full reason; `APP_DATE="2026-12-21"` | Done | §3.4 |
| 10 | Version and artifacts: 3.2.2 / versionCode 82 / `APP_DATE=2026-12-21`; exe, APK and Setup frozen | Done (exe, APK and Setup all frozen; Setup 28,338,063 B / `0b337d7b…`) | §3.5, §4.2, §7.3 |
| 11 | Elevated extended-screen real-device probe: create disabled state → product auto-enables → extended screen and casting succeed → clean exit → deep shutdown disables the node | Passed (**21/21**; `fallback_used=False` boundary in §4.3) | §4.3 |
| 12 | Cross-reboot 1167 case: pnputil fails 1167 → PowerShell `Enable-PnpDevice` succeeds | Separately verified on real hardware (Status Error→OK, Problem 22→0, 4.3 s); fallback and double failure covered by unit tests | §2.2, §4.3 |
| 13 | Regression gates: fmt / clippy / workspace tests / verify-version / English locale | Passed (39 suites / 1473 passed / 0 failed / 4 ignored; fmt / clippy / tests / verify-version / EN all green; `verify-version` PASS: 3.2.2, versionCode 82, 24 literals) | §4.1 |
| 14 | Full mirror e2e (exe `50723fe4…` + APK vc82) | 163/163 (mirror60 47/47, mirror30 24/24, mirror120 24/24, auto 26/26, ui 20/20, minor1 22/22; the first minor1 run scored 18/22 because of the user's real autostart scheduled task \DroidExtend, which was backed up and temporarily removed via admin_service before rerunning to 22/22 and restoring the task) | §4.4 |
| 15 | Real-device installer silent upgrade 3.2.1→3.2.2 (`D:\DroidExtend`) | passed 20/20 (final Setup 28,338,063 B 0b337d7b… installed via admin_service with /SILENT /NORESTART over D:\DroidExtend, 3.2.1→3.2.2, Setup rc=0 in 2.70 s; registry, shortcut argument gui, icon resource, APK and no new directory all verified) | §4.5 |
| 16 | GUI stability | 40-minute run not repeated (shorter testing at the user's request; the Stage 13 1260 s / 2400 s early-stop record stands, no PASS claimed) | §4.6 |
| 17 | Independent verifier review | conditional PASS (BLOCKER 0 / MAJOR 0 / MINOR 2 / OBS 8 / NIT 0; report docs/evidence/stage16/verifier-report.md) | §4.7 |
| 18 | Documentation and assets synced: in-app changelog (zh/en, fix summary first), manual (zh/en), ADR-018 (zh/en), devlog / CHANGELOG §82, README (zh/en), notes (zh/en), this report in Chinese and English | Done (notes hash 79930d26aa408365154f2c5af76061c8e57684f903ff590b5a360c01e23fae4a, see §5.2) | §3.5, §5.1 |
| 19 | Publish 3.2.2 (6 assets, stable) and CI | Done (released 2026-12-21 02:36:43 +08, release id 490295141, all 6 assets uploaded with API size/sha256 matching local files; body 18,220 characters; CI run 50664141996 success on the first run) | §5.2 |
| 20 | Post-release backfill (§5.2, report and ZIP hashes) | Done (backfill commit 06b761a5b6ffdecedd1388211b286acf6c160935; docs-only, dist snapshots and ZIP unchanged; its CI run failed on a pre-existing installer-test race, fixed by test commit 285af4b, run 50666766256 success — see §5.2) | §5.2 |

### 1.3 Deliverables

- **Product**: `dist/dx-app-3.2.2.exe` (5,573,632 B, SHA-256 `50723fe4519519518b33239fe8ddf2a1260d9c6beecd5db5e313e242fd837649`; copied to `stage\DroidExtend.exe` and `stage16\DroidExtend.exe`), `dist/DroidExtend.apk` (157,987 B, versionCode 82 / 3.2.2; only the version number changed on Android; `adb install -r` on device `d1de99c4` done, `dumpsys` confirms 82/3.2.2), `dist/DroidExtend-Setup-3.2.2.exe` (28,338,063 B, SHA-256 `0b337d7b4ceb0ac851373c0b0a6208dbffe8a52c4ad0fd538516e0ff12a57697`, frozen with the final README embedded).
- **Code**: modified `rust/dx-display/src/vdd.rs` (+520 lines), `rust/dx-display/src/win32.rs` (+68 lines), `rust/dx-display/src/display.rs`, `rust/dx-app/src/cli/gui.rs`, `tools/installer/DroidExtend.iss`, plus version and asset sync files (`rust/Cargo.toml`, `rust/Cargo.lock`, `android/AndroidManifest.xml`, `rust/dx-core/src/version.rs`, `rust/dx-core/tests/stage1_contract.rs`, `rust/dx-device/src/apk/tests.rs`, `rust/dx-device/tests/stage2_contract.rs`, `rust/dx-app/assets/{changelog_zh.txt,changelog_en.txt,manual_zh.txt,manual_en.txt}`); branch `rust-rewrite`, uncommitted.
- **Tests**: 7 new `vdd.rs` unit tests (including fake pnputil/ps scripts for fallback and double failure) plus the `win32` GBK byte test; full gates passed (39 suites / 1473 passed / 0 failed / 4 ignored; fmt / clippy / tests / verify-version / EN all green).
- **Documentation**: this report in Chinese and English, `dist/notes-3.2.2.release.md` (21,671 B, SHA-256 `79930d26aa408365154f2c5af76061c8e57684f903ff590b5a360c01e23fae4a`), ADR-018 (zh/en), devlog and CHANGELOG §82, README / README.en (and `rust/README.md` / `rust/README.en.md`), in-app changelog and manual (zh/en).
- **Evidence**: `docs/evidence/stage16/` (index in §7.1) and `dist/Stage16-Evidence-and-Release.zip` (hash in §5.2).

### 1.4 Not included in this stage

- A 40-minute GUI stability rerun (shorter testing at the user's request, see §4.6).
- Making pnputil fail within the same boot to trigger the PowerShell fallback on real hardware: this probe run had `fallback_used=False` (see §4.3); that branch is covered by the cross-reboot 1167 real-device verification and unit tests.
- Changes to the driver model, install/uninstall scripts or display topology logic (only node toggle/restart and error messages).
- Android-side Java logic changes (version number only).
- In-app updates inside 3.0.2 / 3.1.0 (3.2.1 can update to 3.2.2 in-app).
- Historic follow-ups: code signing and update receipts (ADR-008), CLI subcommand logging unification (stage 13 MINOR-1), Stage 15 verifier MINOR items.

## 2 Background, Root Causes and Requirements

### 2.1 User words and requirements

- User m75261 (2026-12-21 01:03) posted the 3.2.1 log: auto-cast on startup / retries failed with 「驱动操作没有成功：Microsoft PnP 工具」 and 「准备拓展屏失败: vdd: 设备节点存在，但屏幕未激活」; the node `ROOT\DISPLAY\0001` was disabled across a reboot by the previous night's 「退出时彻底关闭虚拟屏」 (deep shutdown of the virtual screen on exit, `vdd_off_mode=deep`).
- User m75339: 「修复吧 然后那些日志开头就要点出修复了什么 详细的日志写在后面就行」 — “Fix it, and those logs should state what was fixed right at the start; put the detailed log later.” — changelog / notes / acceptance reports must lead with a “What was fixed” summary, with detailed logs and evidence after it.
- User m71915: release directly once done and stop all tasks afterwards; user m73376: shorten testing time and report periodically.
- Release target: 3.2.2 (stable); 3.2.1 can update to 3.2.2 in-app directly.

### 2.2 Root cause 1: pnputil alone cannot enable a node disabled across a reboot

- When 3.1.0 removed the PowerShell window it changed the device-node toggle/restart in `rust/dx-display/src/vdd.rs` to pnputil only; 2.4.9 and ≤3.0.2 had a PowerShell fallback (`Enable-PnpDevice` / `Disable-PnpDevice`).
- On a VDD node disabled across a reboot (`ROOT\DISPLAY\0001`, `ConfigManagerErrorCode` 22 / `CM_PROB_DISABLED` / `Present=True`) elevated `pnputil /enable-device` still returns exit code 1167 (device not connected); the 「Microsoft PnP 工具」 in the log is exactly pnputil's Chinese title line.
- Real-device check: PowerShell `Enable-PnpDevice -InstanceId 'ROOT\DISPLAY\0001' -Confirm:$false` restores the node (`Status` Error→OK, `Problem` 22→0, 4.3 s).

### 2.3 Root cause 2: wrong decoding and truncated error messages

- Chinese pnputil output uses the OEM code page (GBK/936); the old implementation decoded it as UTF-8 lossy → garbled text.
- The GUI used `first_line()` to take only the first non-empty line → only the 「Microsoft PnP 工具」 title line survived and the real cause was lost.
- `extend_inner` in `display.rs` discarded the `ensure_on` error and only reported 「vdd: 设备节点存在，但屏幕未激活」, hiding why enabling failed.

### 2.4 Design principles

- Do not bring back a PowerShell window: the fallback PowerShell runs hidden with `CREATE_NO_WINDOW` (`-NoProfile -NonInteractive -Command`), keeping the Stage 13 promise of no PowerShell/cmd window.
- Fall back only when necessary: pnputil failed and it is not a user-cancelled UAC (1223) / no node (4); a cancelled UAC does not prompt again.
- Complete error information: when both sides fail, both pnputil and PowerShell details are kept; extended-screen errors carry the auto-enable failure reason.
- New behaviour is testable: unit tests use fake pnputil / PowerShell scripts to simulate fallback and double failure without real hardware.
- Logs and documents summarise first (user m75339): fix summary first, detailed logs, evidence and file lists after.

## 3 Implementation

### 3.1 Virtual display node toggle and restart (`rust/dx-display/src/vdd.rs`, +520 lines)

- `run_capture` collects raw stdout + stderr bytes and decodes them via `win32::decode_oem` using `GetOEMCP`; `clean_pnputil_output` strips the 「Microsoft PnP 工具」 title line.
- New `run_ps_body`: runs script bodies through a hidden-window (`CREATE_NO_WINDOW`) `powershell.exe -NoProfile -NonInteractive -Command`, reading output as UTF-8.
- New `run_toggle_nodes` / `run_restart_nodes`: when pnputil fails and it is not `UAC_CANCELLED(1223)` / `EXIT_NO_NODE(4)`, logs 「pnputil 没能切换设备状态，改用 PowerShell 再试一次。」 and falls back to `toggle_ps_body` / `restart_ps_body` (`Enable-PnpDevice` / `Disable-PnpDevice -Confirm:$false` by instance ID, checking `Status`, emitting an error marker on failure).
- Timeouts: 30 s for toggle, 40 s for restart; restart is disable + enable + verify OK; when both fail the error keeps both pnputil and PowerShell details. An `ensure_on` failure returns a message carrying 「自动启用虚拟屏失败：…」.
- 7 new unit tests (including fake pnputil / ps scripts simulating fallback and double failure).

### 3.2 OEM code page decoding (`rust/dx-display/src/win32.rs`, +68 lines)

- New `oem_code_page()`: `GetOEMCP()` returns the system OEM code page; `decode_oem()`: `MultiByteToWideChar` decodes bytes with that code page into a UTF-8 string.
- A unit test covers GBK byte decoding (Chinese output is no longer garbled).

### 3.3 Extended-screen error concatenation (`rust/dx-display/src/display.rs`)

- In `extend_inner`, when `ensure_on` fails and the state is not Ready, `ensure.message` is appended to the error: `{summary_line}；{detail}`.
- Result: the user sees the concrete reason from 「自动启用虚拟屏失败：…」 (pnputil and PowerShell details) instead of only 「设备节点存在，但屏幕未激活」.

### 3.4 Log summary and `APP_DATE` (`rust/dx-app/src/cli/gui.rs`)

- `first_line()` is replaced by `message_summary()`: joins all non-empty lines; driver install, uninstall, deep-shutdown and node-disable failure logs print the full reason.
- `APP_DATE="2026-12-21"`.

### 3.5 Version, assets and documentation

- Version: `cargo xtask bump patch` → 3.2.2 / versionCode 82; `verify-version` PASS (24 literals); `STAGE` stays at its historic value 7 / `gui-app-integration`; `DroidExtend.iss` `AppVer` 3.2.2 (other installer logic is identical to 3.2.1, including `UsePreviousTasks=no`, the `SelectDirReuse` note and the desktop-shortcut refresh).
- In-app changelog (`changelog_zh.txt` / `changelog_en.txt`) gains a v3.2.2 entry at the top (fix summary first); `manual_zh.txt` / `manual_en.txt` gain a 3.2.2 FAQ.
- Stage documents: this report in Chinese and English, `dist/notes-3.2.2.release.md` (bilingual, `---` separator, first line `# DroidExtend 3.2.2 — 阶段 16：修复跨重启后虚拟屏无法启用与错误信息`, no checksum heading, appended by `xtask`), ADR-018 (zh/en), devlog and CHANGELOG §82, README / README.en (and `rust/README.md` / `rust/README.en.md`).

## 4 Verification Results

### 4.1 Gates

| Check | Final round | Log |
|---|---|---|
| `cargo fmt --all -- --check` | exit 0 (passed) | `gates/fmt.log` |
| `cargo clippy --offline --workspace --all-targets -- -D warnings` | exit 0 (passed, 0 warnings) | `gates/clippy.log` |
| `cargo test --offline --workspace` | 39 suites / 1473 passed / 0 failed / 4 ignored (exit 0) | `gates/tests.log` |
| `cargo run --offline -p xtask -- verify-version` | `version check: PASS (3.2.2, versionCode 82, 24 literals checked)` | `gates/verify-version.log` |
| `DX_SYSTEM_LANG=en cargo test --offline --workspace` | 39 suites / 1473 passed / 0 failed / 4 ignored (exit 0) | `gates/tests-en.log` |

Recorded partial facts: the gates ran 2026-12-21 01:42–01:44 via `run_gates.py`, all five exited 0 (`gates/summary.txt`); `dx-display` gains 7 vdd unit tests and the win32 GBK byte test (total passed 1465 → 1473, +8); `verify-version` passed all 24 literals. The first round failed on 2 clippy `dead_code` warnings and a stale APK version; after fixing, the rerun was all green.

### 4.2 Artifacts (frozen hashes)

| Artifact | Size | SHA-256 | Notes |
|---|---|---|---|
| `dist/dx-app-3.2.2.exe` | 5,573,632 B | `50723fe4519519518b33239fe8ddf2a1260d9c6beecd5db5e313e242fd837649` | Frozen; copied to `stage\DroidExtend.exe` and `stage16\DroidExtend.exe`; `--version` = `DroidExtend 3.2.2 (stage 7: gui-app-integration)`; +50,688 B over 3.2.1's 5,522,944 B (vdd fallback logic, OEM decoding and error text) |
| `dist/DroidExtend.apk` | 157,987 B | `4f679f7bb6b2f418d043636079bb4e5f244eaebb8cc7f451da2735fa2de26d99` | versionCode 82 / versionName 3.2.2, Android side version bump only; `adb install -r` on device `d1de99c4` done, `dumpsys` confirms 82/3.2.2; `stage\dist\DroidExtend.apk` has the same hash |
| `dist/DroidExtend-Setup-3.2.2.exe` | 28,338,063 | `0b337d7b4ceb0ac851373c0b0a6208dbffe8a52c4ad0fd538516e0ff12a57697` | Frozen (2026-12-21 02:17:28, embedding the final README; must not be rebuilt once frozen) |
| `dist/notes-3.2.2.release.md` | 21,671 | `79930d26aa408365154f2c5af76061c8e57684f903ff590b5a360c01e23fae4a` | Release body (bilingual, `---` separator; checksum table appended by `release`) |
| `dist/Stage16-AcceptanceReport-zh.md` | 42,170 B | `5add093191d72eb230c1b894100db6877fba6b40ca04cbbb18dfc2c439d8a2e7` | Release-time snapshot of the Chinese report (docs copy backfilled after release) |
| `dist/Stage16-AcceptanceReport-en.md` | 45,220 B | `50ca2a72005085ee5b60d57a39f2f80d0bf088740aa0be652a6915f51e2651d9` | Release-time snapshot of this report (docs copy backfilled after release) |
| `dist/Stage16-Evidence-and-Release.zip` | 21,469,394 B | `b5e92a260debbdc0b63a13e9743177466e4e6e9ddc708c6715a2930d4d395742` | Evidence archive |

The hashes of the release snapshots, the ZIP and `verifier-report.md` are recorded in §5.2 (to avoid self-reference) and are not listed in this table.

### 4.3 Elevated extended-screen real-device probe (21/21)

- **Run**: 2026-12-21 01:57:37–01:58:10, elevated through admin_service, final exe `50723fe4…` + APK vc82; evidence `extend/result.json`, `extend/probe.log`, `extend/data/DroidExtend.log`, `extend/host-extend.png`, `extend/phone-extend.png` (script `scripts/probe_extend_elev.py`).
- **Flow**: first `pnputil /disable-device` puts `ROOT\DISPLAY\0001` into the disabled state (`problem 22`, `Status Error`, `vdd_enabled=false`) → start `DroidExtend.exe --data-dir DATA --stream` (extend / 1920x1080@60 / h264_nvenc / auto_stream / close_action=quit / vdd_off_mode=deep / log_verbose) → the product auto-enables the node (log 「虚拟屏已重新启用」) → extended screen ready `\.\DISPLAY40 -> 1920x1080@60 at (-1920,0)` → casting starts +6.5 s, native capture +10.0 s, phone first frame +10.0 s, stats +18.5 s `采集 60 fps · 发送 10.0 Mbps · 手机 收 60 fps / 显示 60 fps · 16 ms` → phone screenshot 4,058,426 B → `WM_CLOSE` exits 0 in 1.0 s, log 「收尾完成，退出。」 → after deep shutdown the node is `problem 22` → cleanup restores `enabled/OK` with PS `Enable-PnpDevice` rc=0.
- **All 21 items pass**: `stage_apk_is_3_2_2`, `exe_is_3_2_2_final` (`50723fe4…`), `pre_node_disabled` (problem 22 / Error), `node_auto_reenabled` (`reenabled by product (fallback_used=False)`), `stream_started_extend` (6.51 s), `phone_first_frame_rendered` (10.02 s), `native_capture_started` (10.02 s), `host_stats_seen` (18.53 s), `no_enable_failure_message`, `gui_window_visible` (hwnd 14550896 / pid 1820 / rect `[320,320,1642,1308]`), `vdd_enabled_in_stream`, `extend_display_attached` (monitors 2 / ours 1 / state ready / vdd_enabled true / problem 0 OK), `phone_screenshot_saved` (4,058,426 B), `no_visible_console_windows`, `no_shell_child_processes` (audit 134 samples: 0 visible console windows, 0 new shell child processes; only `DroidExtend.exe` and `DroidCapture.exe` seen), `graceful_exit` (rc=0, 1.0 s), `clean_shutdown_log`, `deep_disabled_node_logged`, `vdd_released_after_quit`, `node_disabled_after_deep_quit`, `cleanup_node_reenabled`.
- **Boundary (recorded honestly)**: within the same boot `pnputil /enable-device` succeeded directly, so the PowerShell fallback was **not triggered on real hardware in this run** (`fallback_used=False`; the log has no 「pnputil 没能切换设备状态，改用 PowerShell 再试一次。」). The cross-reboot 1167 case was separately verified on real hardware: elevated pnputil failed with 1167, then `Enable-PnpDevice -InstanceId 'ROOT\DISPLAY\0001' -Confirm:$false` succeeded (Status Error→OK, Problem 22→0, 4.3 s). The fallback branch, double failure and timeouts are covered by the new unit tests (fake pnputil / PowerShell scripts), see §4.1.

### 4.4 Full mirror e2e

**163/163** (mirror60 47/47, mirror30 24/24, mirror120 24/24, auto 26/26, ui 20/20, minor1 22/22; 2026-12-21 01:58:48–02:04:54, then minor1 rerun 02:08:57–02:09:20; exe `50723fe4…` + APK vc82; the first minor1 run scored 18/22 because of the user's real autostart scheduled task `\DroidExtend`, which was backed up and temporarily removed via admin_service before rerunning to 22/22 and restoring the task; merged summary.json reports 163/163; evidence in evidence/real-full/, e2e-final.log and e2e-minor1-rerun.log).

### 4.5 Real-device installer upgrade (3.2.1 → 3.2.2)

- **Change**: version number only (`tools/installer/DroidExtend.iss` `AppVer` 3.2.2); other installer logic is identical to 3.2.1 (directory policy unchanged, `UsePreviousTasks=no`, `SelectDirReuse` note, desktop-shortcut refresh).
- **Plan**: on the user's machine, silently run `dist/DroidExtend-Setup-3.2.2.exe` over the existing 3.2.1 in `D:\DroidExtend`; check that `/SILENT` without `/DIR` reuses `D:\DroidExtend` and creates no new directory; shortcut parameters and icon stay `gui` / `{app}\DroidExtend.ico`; registry `DisplayVersion` 3.2.1→3.2.2; after the upgrade `--version` is 3.2.2 and it launches and exits cleanly.
- **Result**: passed 20/20 (final Setup 28,338,063 B `0b337d7b…` installed via admin_service with /SILENT /NORESTART over D:\DroidExtend: 3.2.1→3.2.2, Setup rc=0 in 2.70 s; registry DisplayVersion 3.2.2, InstallLocation/App Path still D:\DroidExtend, no new directory, desktop shortcut argument gui, exe icon resource group count 1, installed APK 4f679f7b…, non-elevated 3.2.2 launch window in 0.20 s and clean exit in 1.78 s; evidence docs/evidence/stage16/upgrade/).

### 4.6 Stability

At the user's request (m73376, 「缩短测试时间」 — shorten testing time) the 40-minute GUI stability run was not repeated, nor was a separate short stability run done; 3.2.2 only changes the virtual display node toggle/restart (pnputil fallback to PowerShell), pnputil output decoding, error-message joining and wording, plus the version number and documents; capture/encoding, touch, display topology, the protocol and the update chain are untouched. The Stage 13 record stands: GUI stability on 3.1.0 ran 1260 s / 2400 s (21 minutes) before stopping early, 43 samples alive, 4 interactions normal, RSS 27.15 MB; Stage 11 once passed a full 40 minutes on 3.0.1 (2403.8 s, 80 samples). This item is honestly recorded as “not rerun”, not PASS.

### 4.7 Independent review

Independent verifier verdict: conditional PASS (BLOCKER 0 / MAJOR 0 / MINOR 2 / OBS 8 / NIT 0; see `docs/evidence/stage16/verifier-report.md`).

## 5 Release

### 5.1 Release plan

- **Version**: `3.2.2` (stable, not a prerelease); versionCode 82; `APP_DATE=2026-12-21`; `STAGE` stays at its historic value 7 / `gui-app-integration`.
- **6 assets**: `DroidExtend-Setup-3.2.2.exe` (default), `DroidExtend.apk` (default), `dx-app-3.2.2.exe`, `Stage16-AcceptanceReport-zh.md`, `Stage16-AcceptanceReport-en.md`, `Stage16-Evidence-and-Release.zip`.
- **Release command**: `cargo run --offline --manifest-path rust\Cargo.toml -p xtask -- release 3.2.2 --notes dist/notes-3.2.2.release.md --asset dist/dx-app-3.2.2.exe --asset dist/Stage16-AcceptanceReport-zh.md --asset dist/Stage16-AcceptanceReport-en.md --asset dist/Stage16-Evidence-and-Release.zip --branch rust-rewrite` (environment: `GIT_EXE` points to the local git.exe, `DX_UPLOAD_PROXY=http://127.0.0.1:7897`; Setup and APK are default assets and are not passed again as `--asset`).
- **Retained**: installers, branches and tags of 2.4.9, 3.0.0, 3.0.1, 3.0.2, 3.1.0, 3.2.0 and 3.2.1 remain available for rollback.
- **Release body**: `dist/notes-3.2.2.release.md` (bilingual, `---` separator; first line `# DroidExtend 3.2.2 — 阶段 16：修复跨重启后虚拟屏无法启用与错误信息`; no checksum heading, the checksum table is appended by `release`; size and SHA-256 in §7.3).

### 5.2 Release facts (backfilled 2026-12-21 02:50 +08; post-release CI addendum 03:06 +08, verified against the GitHub API)

- **Release facts**: 3.2.2 stable was published on **2026-12-21 02:36:43 +08** as [v3.2.2](https://github.com/Blank2007/DroidExtend/releases/tag/v3.2.2) (release id `490295141`, `prerelease=false`, `draft=false`, `latest` points to `v3.2.2`; body 18,220 characters with the `### 校验` table of 6 rows appended). Release commit `18782e78e37eaababd2d1d8dc064b34ce07a2875` (parent `d6c173eb2036335d20742cd506e2569da5d76bd4`, 02:36:22 +08, title 「DroidExtend 3.2.2 — 阶段 16：修复跨重启后虚拟屏无法启用与错误信息」); annotated tag `v3.2.2` (tag object `10de82c0ff034d319bfc5c7a0b1b0badb5edded9`, 02:36:22 +08); remote `rust-rewrite` = `18782e7`. The 6 assets (API size / sha256 match local files one by one, all `uploaded`): `DroidExtend-Setup-3.2.2.exe` 28,338,063 B `0b337d7b4ceb0ac851373c0b0a6208dbffe8a52c4ad0fd538516e0ff12a57697`; `DroidExtend.apk` 157,987 B `4f679f7bb6b2f418d043636079bb4e5f244eaebb8cc7f451da2735fa2de26d99`; `dx-app-3.2.2.exe` 5,573,632 B `50723fe4519519518b33239fe8ddf2a1260d9c6beecd5db5e313e242fd837649`; `Stage16-AcceptanceReport-zh.md` 42,170 B `5add093191d72eb230c1b894100db6877fba6b40ca04cbbb18dfc2c439d8a2e7`; `Stage16-AcceptanceReport-en.md` 45,220 B `50ca2a72005085ee5b60d57a39f2f80d0bf088740aa0be652a6915f51e2651d9`; `Stage16-Evidence-and-Release.zip` 21,469,394 B `b5e92a260debbdc0b63a13e9743177466e4e6e9ddc708c6715a2930d4d395742`. CI: `Rust CI` run [`50664141996`](https://github.com/Blank2007/DroidExtend/actions/runs/50664141996) (head `18782e7`, 02:36:35–02:40:54 +08) **completed success**; the single job `156333349745` 「Rust baseline (fmt, clippy, test, xtask)」 passed all 11 steps (including `xtask check` with `Result: PASS - 39 suites; 1473 passed; 0 failed; 4 ignored`, independently confirming the update-installer integration test passes), with no fix-forward needed. Verifier conditional PASS (BLOCKER 0, open MAJOR 0, MINOR 2, OBS 8, NIT 0; `docs/evidence/stage16/verifier-report.md` 42,716 B `82fe64eb5770adb4d38e9dcc1ba7fd9bdb40ec87e728184e03a9c2bf5503d08a`).
- **Backfill record**: backfilled on 2026-12-21 02:50 +08; backfill commit `06b761a5b6ffdecedd1388211b286acf6c160935` (docs-only; parent `18782e7`); scope: §5.2/header/§1.2/§4.2/§8 of this report, the Chinese report, `docs/evidence/stage16/release/` (this record, `github-*.json`, `ci-job-156333349745.log`, added after release and not inside the ZIP), ADR-018 (zh/en), devlog / CHANGELOG §82.3, README / README.en / rust README stage 16 sections; the release snapshots and ZIP were not rewritten (`dist/Stage16-AcceptanceReport-zh.md` 42,170 B `5add0931…`, `-en.md` 45,220 B `50ca2a72…`, `dist/Stage16-Evidence-and-Release.zip` 21,469,394 B `b5e92a26…`, identical to release time).
- **Post-release CI record**: the docs-only backfill commit `06b761a` (which also touched rust/README.md) triggered run [`50665680458`](https://github.com/Blank2007/DroidExtend/actions/runs/50665680458) (head `06b761a`, 02:51:13–02:54:48 +08) **failure**: fmt/clippy passed, and the only failure was the pre-existing flaky test `dx-update::install::tests::run_installer_waits_for_pid_runs_installer_with_args_restarts_and_cleans_up` (`panicked at dx-update\src\install.rs:536:9: script should delete itself`; the test asserted the script had deleted itself right after `done` appeared in the log, while PowerShell runs `Remove-Item` on itself only after logging `done` — a race; 44 passed / 1 failed / 4 ignored). This failure is unrelated to release commit `18782e7` and the 6 assets (release run `50664141996` was success). A test-only fix was committed as `285af4bd8a7a441db012c1561f3f1de0954567eb` (`test: 修复安装交接测试对脚本自删的竞态`; after `done`, poll for up to 15 s for the script to disappear; 5 consecutive local `cargo test -p dx-update` runs were 45 passed / 0 failed / 4 ignored, fmt/clippy clean). Run [`50666766256`](https://github.com/Blank2007/DroidExtend/actions/runs/50666766256) (head `285af4b`, 03:01:23–03:04:45 +08) **completed success** (job `156341553926` passed all 11 steps, `xtask check` reported `Result: PASS - 39 suites; 1473 passed; 0 failed; 4 ignored`). This docs-only follow-up commit is `39d80e5397108c130e0281c02b64027ae9c20020@`; the 3.2.2 tag, release commit and 6 published assets are unchanged.
- **Note**: this section, the report header status and §1.2, `docs/evidence/stage16/release/` (release record, GitHub API snapshots and CI logs, added after publication and not inside the ZIP/MANIFEST), README / README.en, ADR-018 (zh/en) and devlog / CHANGELOG §82.3 have been backfilled; the published `dist/Stage16-*` snapshots and `dist/Stage16-Evidence-and-Release.zip` are not rewritten.

## 6 Remaining Items and Boundaries

### 6.1 Stage 15 leftovers and user feedback mapping

| Item | Stage 16 status |
|---|---|
| User's 3.2.1 log reports (「驱动操作没有成功：Microsoft PnP 工具」, 「准备拓展屏失败: vdd: 设备节点存在，但屏幕未激活」, m75261) | **Done**: when pnputil fails (not 1223/4) fall back to hidden-window PowerShell (`Enable-PnpDevice` / `Disable-PnpDevice -Confirm:$false`, checking Status); pnputil output decoded with the OEM code page and title stripped; GUI logs join all non-empty lines; `extend_inner` appends the auto-enable failure reason; elevated extended-screen real-device probe 21/21 (§3, §4.3); shipped with 3.2.2 (§5.2) |
| User's requirement that fix summaries come first (m75339) | Done: in-app changelog (zh/en), manual FAQ, `dist/notes-3.2.2.release.md` and this report all lead with “What was fixed”, with detailed logs, evidence and file lists after |
| 40-minute stability | Not rerun (shorter testing at the user's request; Stage 13's 1260 s / 2400 s early-stop record stands, see §4.6) |
| In-app updates inside 3.0.2 / 3.1.0 | Still open: one manual install is required; 3.2.1 can update to 3.2.2 in-app (§6.2) |
| Stage 15 verifier MINOR items (`SelectDirReuse` text does not follow Browse, `UsePreviousTasks=no` side effect) | Unchanged in this stage (installer logic is identical to 3.2.1) |
| CLI subcommand logs (stage 13 MINOR-1) | Still open (unchanged in this stage) |
| Code signing / update receipts (ADR-008) | Still a follow-up (§1.4, §6.2) |
| Real UAC upgrade/uninstall, clean-machine install, full Rust crate licences | Still open as before |

### 6.2 Known limitations and observations

- **Probe `fallback_used=False` boundary**: the extended-screen probe creates the disabled state with `pnputil /disable-device` within the same boot, and the product's `pnputil /enable-device` then succeeds directly, so the PowerShell fallback was not triggered in the probe; the cross-reboot 1167 case was separately verified on real hardware (pnputil fails 1167 → PS `Enable-PnpDevice` succeeds, 4.3 s), and fallback and double failure are covered by the 7 new unit tests (fake pnputil / ps scripts).
- **Fallback PowerShell process**: `powershell.exe -NoProfile -NonInteractive -Command` is launched only when pnputil fails and it is not `1223` / `4`, with a hidden window (`CREATE_NO_WINDOW`); the audit of 134 samples saw 0 visible console windows and 0 new shell child processes; the PowerShell restore took 4.3 s end-to-end in the cross-reboot real-device check.
- **Cancelled UAC does not fall back**: when pnputil returns `1223` (`UAC_CANCELLED`) there is no PowerShell fallback, to avoid a second UAC prompt; no node (`4`) does not fall back either.
- **Timeouts**: 30 s for toggle, 40 s for restart; a timeout is treated as a failure and leads to fallback/error.
- **Stability not rerun**: testing time was shortened at the user's request, so the 40-minute GUI stability run was not repeated and no PASS is claimed (§4.6).
- **Setup and real upgrade**: `dist/DroidExtend-Setup-3.2.2.exe` is frozen (28,338,063 B, `0b337d7b…`); the 3.2.1→3.2.2 silent real-device upgrade passed 20/20 (§4.5).
- **e2e and verifier**: full mirror e2e 163/163 (§4.4), independent verifier conditional PASS (§4.7).
- **3.0.2 / 3.1.0 cannot update in-app**: they have no update implementation and require one manual run of `DroidExtend-Setup-3.2.2.exe`; 3.2.0 / 3.2.1 can check for updates and install 3.2.2 in-app directly.
- **Driver and phone side**: the virtual display driver keeps its existing install and needs no reinstall; the phone can keep using the old APK or switch to this release's `DroidExtend.apk` (versionCode 82 / 3.2.2).
- **exe size**: grows from 3.2.1's 5,522,944 B to 5,573,632 B (+50,688 B), from the vdd fallback logic, OEM decoding and error text.

### 6.3 Verification boundaries

- The elevated extended-screen probe ran on the final exe `50723fe4…` and APK vc82; pnputil succeeded within the same boot (`fallback_used=False`), the cross-reboot 1167 case was verified in a separate real-device experiment, and fallback and double failure are covered by unit tests.
- The probe covers one combination: extend 1920x1080@60 / h264_nvenc / auto_stream / close_action=quit / vdd_off_mode=deep; other resolutions, multi-display topologies, Windows session switching and lock-screen scenarios are not covered.
- The real-device upgrade is planned only on the user's machine in `D:\DroidExtend` with `/SILENT` (passed 20/20 (final Setup 28,338,063 B 0b337d7b… installed via admin_service with /SILENT /NORESTART over D:\DroidExtend, 3.2.1→3.2.2, Setup rc=0 in 2.70 s; registry, shortcut argument gui, icon resource, APK and no new directory all verified)); fresh installs, the interactive wizard and uninstall/rollback are not covered.
- Full mirror e2e result in 163/163 (mirror60 47/47, mirror30 24/24, mirror120 24/24, auto 26/26, ui 20/20, minor1 22/22; the first minor1 run scored 18/22 because of the user's real autostart scheduled task \DroidExtend, which was backed up and temporarily removed via admin_service before rerunning to 22/22 and restoring the task; exe 50723fe4… + APK vc82); the 40-minute stability run was not repeated (§4.6); independent verifier verdict in conditional PASS (BLOCKER 0 / MAJOR 0 / MINOR 2 / OBS 8 / NIT 0; report docs/evidence/stage16/verifier-report.md), authoritative in `docs/evidence/stage16/verifier-report.md`.

## 7 Evidence and Reproduction

### 7.1 Layout

`docs/evidence/stage16/` (source `D:\probe_test\stage16`):

| Directory/file | Content |
|---|---|
| `EVIDENCE-INDEX.md` / `INVENTORY.txt` / `SUMMARY.md` | Evidence index, file inventory, summary |
| `build/` | `build_exe.log`, `build_apk.log`, `build_setup.log`, `verify-version` log and artifact hashes |
| `gates/` | Final gates (fmt / clippy / tests / verify-version / tests-en) logs, `summary.txt` and `run_gates.py` |
| `extend/` | Elevated extended-screen probe script, `result.json` (21/21), `probe.log`, `data/DroidExtend.log`, `host-extend.png`, `phone-extend.png` |
| `restart.ps1`, `toggle_on.ps1`, `toggle_off.ps1` | Cross-reboot 1167 real-device verification record and node toggle scripts |
| `e2e/` | Full mirror e2e logs, summary and per-phase directories (`e2e-final.log` / `run_e2e.py`) |
| `upgrade/` | 3.2.1→3.2.2 silent real-device upgrade evidence (20/20; `result.json`, `probe.log`, `probe-upgrade.log`) |
| `scripts/` | Probe, gate, e2e and archive scripts (`run_gates.py`, `probe_extend_elev.py`, `run_e2e.py`, `restart.ps1`, `toggle_on.ps1`, `toggle_off.ps1`) |
| `release/` | Release snapshots, release record, GitHub API snapshots and CI logs (added after publication, not inside the ZIP/MANIFEST) |
| `verifier-report.md` | Independent verifier report |

### 7.2 Reproduction commands

- Gates: in `rust/` run `cargo fmt --all -- --check`, `cargo clippy --offline --workspace --all-targets -- -D warnings`, `cargo test --offline --workspace`, `cargo run --offline -p xtask -- verify-version`, `DX_SYSTEM_LANG=en cargo test --offline --workspace`; one-shot script `D:\probe_test\stage16\run_gates.py`, logs in `gates/`.
- Build: `cargo run --offline --manifest-path rust\Cargo.toml -p xtask -- build exe|apk|all`; Setup after the README is finalised: `cargo run --offline --manifest-path rust\Cargo.toml -p xtask -- build installer` (the target is `installer`, not `setup`); logs in `build_exe.log`, `build_apk.log`, `build_setup.log`.
- Version: `cargo xtask bump patch` → 3.2.2 / versionCode 82; `cargo xtask verify-version` checks the 24 literals.
- Elevated extended-screen probe: `D:\probe_test\stage16\probe_extend_elev.py` (elevated via admin_service): `pnputil /disable-device ROOT\DISPLAY\0001` creates the disabled state → start `DroidExtend.exe --data-dir DATA --stream` (extend / 1920x1080@60 / h264_nvenc / auto_stream / close_action=quit / vdd_off_mode=deep / log_verbose) → check 「虚拟屏已重新启用」, the `DISPLAY40` extended screen, cast logs/stats, phone screenshot, window and process audit, `WM_CLOSE` exit, deep-shutdown node disable and cleanup; `result.json` 21/21.
- Cross-reboot 1167 verification and node toggles: `restart.ps1`, `toggle_off.ps1`, `toggle_on.ps1` (elevated, reproduce `pnputil /enable-device` returning 1167, then restore with `Enable-PnpDevice -InstanceId 'ROOT\DISPLAY\0001' -Confirm:$false` and check Status/Problem).
- Full mirror e2e: `run_e2e.py` invokes `D:\probe_test\stage11-e2e\real11_full.py --phase all` (final exe `50723fe4…` + APK vc82; result in 163/163 (mirror60 47/47, mirror30 24/24, mirror120 24/24, auto 26/26, ui 20/20, minor1 22/22; the first minor1 run scored 18/22 because of the user's real autostart scheduled task \DroidExtend, which was backed up and temporarily removed via admin_service before rerunning to 22/22 and restoring the task; exe 50723fe4… + APK vc82)).
- Real upgrade: run `dist/DroidExtend-Setup-3.2.2.exe` silently over the 3.2.1 in `D:\DroidExtend` and check directory, shortcuts, icon, registry version and launch/exit (passed 20/20 (final Setup 28,338,063 B 0b337d7b… installed via admin_service with /SILENT /NORESTART over D:\DroidExtend, 3.2.1→3.2.2, Setup rc=0 in 2.70 s; registry, shortcut argument gui, icon resource, APK and no new directory all verified)).
- Release: `cargo run --offline --manifest-path rust\Cargo.toml -p xtask -- release 3.2.2 --notes dist/notes-3.2.2.release.md --asset … --branch rust-rewrite`.
- Documentation hygiene: reuse `D:\probe_test\stage15\check_stage15_docs.py` with updated paths to check UTF-8 without BOM, LF, no trailing whitespace, final newline, heading levels and the placeholder list.

### 7.3 Frozen hashes

| File | Size | SHA-256 |
|---|---|---|
| `dist/dx-app-3.2.2.exe` | 5,573,632 B | `50723fe4519519518b33239fe8ddf2a1260d9c6beecd5db5e313e242fd837649` |
| `dist/DroidExtend.apk` | 157,987 B | `4f679f7bb6b2f418d043636079bb4e5f244eaebb8cc7f451da2735fa2de26d99` |
| `dist/notes-3.2.2.release.md` (pre-release) | 21,671 | `79930d26aa408365154f2c5af76061c8e57684f903ff590b5a360c01e23fae4a` |
| `dist/DroidExtend-Setup-3.2.2.exe` | 28,338,063 | `0b337d7b4ceb0ac851373c0b0a6208dbffe8a52c4ad0fd538516e0ff12a57697` |

The final hashes of `dist/Stage16-AcceptanceReport-{zh,en}.md`, `dist/Stage16-Evidence-and-Release.zip`, `docs/evidence/stage16/verifier-report.md` and of the notes after release (if xtask appends the checksum table and changes size/hash) are recorded in §5.2 (to avoid report/ZIP/verifier-report self-reference); the per-file inventory and SHA-256 of the evidence directory are in `EVIDENCE-INDEX.md`, `INVENTORY.txt` and `MANIFEST.sha256`.

## 8 Acceptance Conclusion and Follow-ups

1. 3.2.2 completes the fixes for the user's 3.2.1 log: when pnputil fails (including 1167) on a virtual display node disabled across a reboot, it falls back to hidden-window PowerShell (`Enable-PnpDevice` / `Disable-PnpDevice -Confirm:$false`, by instance ID with a Status check); pnputil output is decoded with the system OEM code page and the 「Microsoft PnP 工具」 title line is stripped; GUI logs and the `extend_inner` error join all non-empty lines and keep the auto-enable failure reason; in-app changelog / manual / notes / this report lead with “What was fixed” (m75339).
2. Implementation: `rust/dx-display/src/vdd.rs` (+520 lines: `run_capture`, `clean_pnputil_output`, `run_ps_body`, `run_toggle_nodes` / `run_restart_nodes`, `toggle_ps_body` / `restart_ps_body`, 30 s / 40 s timeouts, 7 new unit tests) + `rust/dx-display/src/win32.rs` (+68 lines: `oem_code_page` / `decode_oem`, GBK byte test) + `display.rs` (`extend_inner` appends `ensure.message`) + `cli/gui.rs` (`message_summary()`, full failure reasons, `APP_DATE=2026-12-21`) + `DroidExtend.iss` (`AppVer` 3.2.2) + version and asset sync (3.2.2 / versionCode 82).
3. Verification conclusion: final gates passed (39 suites / 1473 passed / 0 failed / 4 ignored; fmt / clippy / tests / verify-version / EN all green; `verify-version` PASS: 3.2.2, versionCode 82, 24 literals); elevated extended-screen real-device probe **21/21** (final exe `50723fe4…`; pnputil succeeded directly within the same boot, `fallback_used=False`; cross-reboot 1167 separately verified on real hardware + 7 new unit tests covering fallback and double failure); full mirror e2e 163/163 (mirror60 47/47, mirror30 24/24, mirror120 24/24, auto 26/26, ui 20/20, minor1 22/22; the first minor1 run scored 18/22 because of the user's real autostart scheduled task \DroidExtend, which was backed up and temporarily removed via admin_service before rerunning to 22/22 and restoring the task; exe 50723fe4… + APK vc82); installer silent upgrade 3.2.1→3.2.2 passed 20/20 (final Setup 28,338,063 B 0b337d7b… installed via admin_service with /SILENT /NORESTART over D:\DroidExtend, 3.2.1→3.2.2, Setup rc=0 in 2.70 s; registry, shortcut argument gui, icon resource, APK and no new directory all verified); independent verifier conditional PASS (BLOCKER 0 / MAJOR 0 / MINOR 2 / OBS 8 / NIT 0; report docs/evidence/stage16/verifier-report.md); the 40-minute stability run was not repeated at the user's request (§4.6).
4. User notes: 3.2.1 can check for updates and upgrade to 3.2.2 in-app; 3.0.2 / 3.1.0 need one manual install of `DroidExtend-Setup-3.2.2.exe`; after a reboot the virtual display is re-enabled automatically without touching Device Manager; if enabling still fails, the error shows the full reasons from both pnputil and PowerShell.
5. Release: 3.2.2 stable was published on **2026-12-21 02:36:43 +08** as [v3.2.2](https://github.com/Blank2007/DroidExtend/releases/tag/v3.2.2) (release id `490295141`, all 6 assets `uploaded` with API size/sha256 matching local files; body 18,220 characters; CI run [`50664141996`](https://github.com/Blank2007/DroidExtend/actions/runs/50664141996) success; release facts in §5.2); backfill commit `06b761a5b6ffdecedd1388211b286acf6c160935` (docs-only), `dist/` snapshots and the ZIP are unchanged; the post-release CI race fix and addendum are in §5.2.
6. Follow-up candidates: a 40-minute stability rerun when needed; an automated integration test for the cross-reboot 1167 case; code signing and update receipts (ADR-008); CLI subcommand logging unification (stage 13 MINOR-1); Stage 15 verifier MINOR items (`SelectDirReuse` text, `UsePreviousTasks=no` side effect); Stage 16 verifier MINOR-1 (the successful path of the product's bundled fallback script was not triggered on real hardware and is covered by unit/integration tests).
