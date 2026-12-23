# Stage 20, Phase 0: Dual-Process Split Repository Audit, ADR and Baseline Report

> Basis: `DroidExtend_双进程拆分与接口设计_阶段任务_v2.txt` (revised v2 task file). Chinese version: [STAGE20_DUAL_PROCESS_AUDIT.md](STAGE20_DUAL_PROCESS_AUDIT.md).
> Audit baseline: `main` @ `35c50ca` (v3.3.2, 2026-12-23). This phase changes no business code; it only adds this report, its English version, the ADRs, `tools/bench/bench.ps1`, and the raw baseline data under `docs/bench/stage20/`.

## 1. Scope and method

- Verify each statement in v2 §0.1: workspace members, every `Cargo.toml`, entry points and modules, direct crate calls in `gui.rs` (with line numbers), `dx-shell` usage points, Bridge commands and field lists.
- Map external processes (ADB, FFmpeg, DroidCapture, VDD/PNP tools, PowerShell, installer): launch sites and resource ownership.
- Verify elevation, the autostart scheduled task, single instance, tray/notifications, updates and the installer flow.
- Verify existing tests, CI, build and release chains; record the contracts that the split must preserve.
- Collect the pre-split baseline (D8) and commit the script; raw data lives under `docs/bench/stage20/`.
- Method: read-only `git grep` / PowerShell scans, `cargo test --offline --workspace`, and measured runs of `tools/bench/bench.ps1`. All line numbers refer to `rust/dx-app/src/cli/gui.rs` (5592 lines) and other files at `35c50ca`.

## 2. Current state (corrections to v2 §0.1)

| Item | v2 statement | Measured at `35c50ca` |
| --- | --- | --- |
| Workspace members | 11 | Confirmed: dx-core, dx-protocol, dx-media, dx-display, dx-device, dx-input, dx-session, dx-update, dx-shell, dx-app, xtask |
| `dx-protocol` semantics | PC↔Android wire protocol | Confirmed (clock/touch/uplink/video/frame); not mixed with UI↔Engine messages |
| `gui.rs` length | 5298 lines | **5592 lines** (the 3.3.2 announcement feature added about 300 lines) |
| `gui.rs` crate reference counts | display×12, core×10, device×9, session×8, update×6, media×5, input×2, protocol×1 | Recounted with word-boundary whole-token matches (including `use` lines): core 10, device 9, display 12, session 8, update **31**, media 5, input 2, protocol 1, shell 8, app 1; the update delta comes almost entirely from announcements |
| Elevation | `rust/dx-app/src/win.rs:410` self-elevates via `ShellExecuteW "runas"` | Confirmed; the entry is `rust/dx-app/src/cli.rs:841 elevate_early`; `--no-elevate` or `DX_NO_ELEVATE=1` skips it (used by tests/preview) |
| Dependency style | No tokio/async-std/smol/futures, no windows crate | Confirmed; external deps in `rust/Cargo.toml`: serde/serde_json, miniz_oxide, sha2, url, tao, wry only |
| `dx-shell` dependencies | dx-core, dx-session, dx-update | **`Cargo.toml` declares dx-session, dx-update and dx-core, but `dx-shell/src` references none of them** (only serde_json, tao, wry are used) → the D10 removal is a `Cargo.toml` edit |
| Notification fix | GUI launches hidden `notify` subcommand with the Explorer token to show a tray balloon | Confirmed: `win.rs` `spawn_notify_helper` → `DroidExtend.exe notify --title --body`; the non-admin path uses the `dx-shell` tray balloon |
| **New finding: DroidCapture.exe** | Not mentioned | The only business child process today: `DroidExtend.exe → DroidCapture.exe` (`tools/native/DroidCapture.cpp`, 76,627 B; exe 221,696 B; launched by `dx-media/src/capture.rs`, hosted by conhost). A measured streaming session tree contains DroidExtend, DroidCapture, conhost and msedgewebview2 |
| Video path | FFmpeg capture/encode → adb reverse → phone | Correction: the native path's capture/encode is actually done by **DroidCapture.exe**; the FFmpeg subprocess (`dx-media/src/ffmpeg.rs:732`) is used for software encoding/fallback. The UI has no live preview; it only receives state and metrics |
| Autostart | Scheduled task runs `DroidExtend.exe gui --minimized --stream` | Confirmed; `schtasks` call sites: `gui.rs:1672`, `:1723`, `:2548` |
| Single instance | — | `dx-shell/src/single.rs:11` named object `Local\DroidExtend.SingleInstance`; the `DX_INSTANCE_SUFFIX` environment variable (`:24`) appends a suffix for parallel instances (preview/benchmark) |
| Version | v3.3.1 (main @ 7e57cc9) | Now **v3.3.2** (`35c50ca`); protocol crates not created yet |

## 3. Crate dependency graph (measured from each `Cargo.toml`)

```text
dx-app    → dx-shell, dx-session, dx-media, dx-input, dx-update, dx-display, dx-device, dx-protocol, dx-core
dx-shell  → dx-session*, dx-update*, dx-core*, serde_json, tao, wry        (* zero source references)
dx-session→ dx-protocol, dx-device, dx-display, dx-media, dx-input, dx-core
dx-update → dx-core, dx-device, sha2, url
dx-display→ dx-core
dx-device → dx-core
dx-media  → dx-core
dx-input  → dx-protocol, dx-core
dx-protocol→ dx-core
dx-core   → serde, serde_json
xtask     → dx-core, serde_json
```

- The current direction is "UI shell and orchestration live in dx-app/dx-shell, business crates sit below". `dx-app/gui.rs` directly holds orchestration (sessions, displays, updates, announcements, diagnostics); `dx-shell` only provides window/WebView2/tray/single-instance/close state machine plus pure Bridge logic.
- Target (refined in phase 1): `dx-shell`/`dx-app` depend only on `dx-engine-protocol` + `dx-ipc` client; `dx-engine` depends on business crates + protocol + ipc server; `dx-shell` drops dx-session/dx-update/dx-core (measured zero references, low cost).

## 4. Business calls in `dx-app/src/cli/gui.rs` (line numbers at `35c50ca`)

`use` imports (L21–L54): `dx_core` (clock, i18n, log, notify::NotifyKind, paths, serde_json, settings, VERSION); `dx_device` (adb, apk, devices, diagnose, messages, prepare, transport::CancelToken, constants); `dx_display` (ownership, types, DisplayBackend, selfheal, repair); `dx_input` (auth::AuthMode, InjectMode); `dx_media` (CaptureRect, MediaLog, …); `dx_protocol::touch::ScreenRect`; `dx_session` (capture, keep_link, media_source, note, server, session, state, LogSink).

Direct `crate::`-qualified calls and their enclosing/nearest function:

| Lines | Call | Function / location |
| --- | --- | --- |
| 455, 459, 529 | `dx_update::announce::Item` / `State` fields and defaults | `Inner`, `Shared::new` |
| 957–958 | `dx_update::announce::load_cached_items` / `read_state` | `GuiBackend::new` |
| 1070 | `dx_display::selfheal::check_last_run` | `start_background` |
| 1282–1440 | `dx_update::announce::{now_unix_secs, CHECK_INTERVAL_SECS, today_utc, visible, localized, mark_read, save_state, …}` | announcement methods (auto/periodic check, read state, notification, snapshot) |
| 1546, 1573 | `dx_update::RELEASES_URL`, `dx_update::update_dir` | `start_install_update` |
| 3032–3094 | `dx_media::CaptureRect` | `apply_display` and capture parameter assembly |
| 3163 | `dx_display::selfheal::write_marker` | projection start (near `start_worker`) |
| 3213–3292 | `dx_session::LogSink` etc. | `spawn_session_monitor` |
| 3322–3439 | `dx_media::MediaLog`, `dx_session::{SessionConfig, SessionDeps, SessionHandle, …}`, `dx_device::adb::Adb`, `dx_display::DisplayBackend`, `MediaCaptureSource`, `AdbLinkManager` | `build_session` |
| 3494–3530 | `dx_display::repair::release_display`, `dx_display::selfheal::clear_marker` | `stop_blocking` |
| 3653, 3666, 3748 | `dx_update::check`, `dx_update::RELEASES_URL` | `task_check_update`, `report_check_failure` |
| 3756–3795 | `dx_update::announce::{fetch, now_unix_secs, today_utc, prune_seen, save_cache, save_state}` | `task_check_announcements` |
| 3803, 3834, 3854 | `dx_update::download`, `dx_update::run_installer` | `task_install_update` |
| 3983–3987 | `dx_device::diagnose` | `task_diagnose` |
| 4013–4017 | `dx_display::ownership::orphan_detach_targets` | `cleanup_orphans_inner` |
| 4107–4122 | APK install path (`dx_device`, `adb`) | `task_install_apk` |
| 4538–4648 | `dx_display::repair::release_display`, `selfheal::{prepare_power_off, clear_marker}`, `dx_device::reverse::DEFAULT_REVERSE_MAPPINGS` | `shutdown` |
| 4836–4837 | `dx_core::STAGE` / `STAGE_NAME` | `gui_usage_text` |

Orchestration functions that call business crates through imported symbols (not `crate::` paths): `apply_display` (L3036), `apply_bitrate_cap` (L687), `build_session` (L3322), `spawn_session_monitor` (L3213), `stop_blocking` (L3494), `auto_stream_worker` (L3538), `probe_device_text` (L2910), `refresh_driver_locked` (L2902), `task_check_update` (L3653), `task_check_announcements` (L3756), `task_install_update` (L3803), `task_diagnose` (L3983), `task_install_apk` (L4107), `cleanup_orphans_inner` (L4013), `shutdown` (L4538), and the announcement snapshot/notification methods (L1282–L1440). These are the candidates for Engine Services in phase 4; the rest of `gui.rs` is mostly Bridge state, settings form, logs and UI text.

## 5. UI shell, Bridge and frontend

- `dx-shell/src`: `gui.rs` 886 lines (Tao window + WebView2 host), `bridge.rs` 1006 lines (30 act names + 33 allowed set fields + URL prefix allow-list), `tray.rs` 699, `single.rs` 367, `close.rs` 318, `icon.rs` 303, `winhook.rs` 350, `theme.rs` 92, `assets.rs` 108, `shim.js` 75 (maps `window.pywebview.api` onto the Bridge).
- Current `ACT_NAMES: [&str; 30]`: set, start, stop, save_settings, log, open_url, open_dir, quit, installDriver, uninstallDriver, diagnose, linkspeed, cursorCheck, testNotify, checkUpdate, installUpdate, saveLog, doc, cleanupOrphans, vddOff, installUsbDriver, installApk, openDir, answer, privacy, acceptTerms, autoStream, resetSettings, checkAnnouncements, readAnnouncement.
- `SET_FIELD_NAMES: [&str; 33]`: res, w, h, hz, fps, bitrate, quality, posX, posY, autoStreamWait, encoder, rc, preset, backend, captureGpu, position, mode, theme, language, closeAction, vddOffMode, notify, drawMouse, touch, matchPhone, reinstallApk, autoStream, autostart, checkUpdates, checkPrerelease, logVerbose, checkAnnouncements, announceNotify.
- The `HostBackend` trait is defined in `dx-shell::bridge` and implemented by `dx-app::cli::gui::GuiBackend` (`gui.rs:4461 act`, etc.). The frontend snapshot/log/events go through trait callbacks; `gui.rs` drives UI updates from worker threads via event proxies off the Tao thread.
- Ownership decision: window lifecycle, WebView2, title bar, tray, notification helper, single-instance activation, Bridge and frontend pages stay in the UI; device/session/display/media/input/settings/update/diagnostics move to Engine.

## 6. External processes and resource ownership

| Component | Launch / call site | Current owner | Owner after split |
| --- | --- | --- | --- |
| adb | `dx-device/src/adb.rs`, `process.rs:189` (plus `taskkill` at `process.rs:246`) | inside dx-app | Engine (DeviceService) |
| FFmpeg | `dx-media/src/ffmpeg.rs:732` | inside dx-app | Engine (ProjectionService) |
| DroidCapture.exe | `dx-media/src/capture.rs:677`, `:1295`; source `tools/native/DroidCapture.cpp` | child of dx-app | child of Engine (never crosses IPC) |
| Virtual display VDD / PNP | `dx-display/src/vdd.rs:312`, `selfheal.rs`, `repair.rs`, `ownership.rs`; `dx-app/src/cli/tools.rs:1133`, `:1537` (pnputil) | dx-app | Engine (DisplayService) |
| PowerShell helpers | `dx-device/src/powershell.rs:256`, `dx-update/src/install.rs:194` | dx-app | Engine |
| Installer (updates) | `dx-update/src/install.rs` (`run_installer`, `cmd` sleeper `:482`); `gui.rs:3854` | dx-app | Engine (UpdateService); installer closes both processes |
| Self-elevation | `dx-app/src/win.rs:410` (`runas`), `cli.rs:841` | dx-app entry | UI entry; Engine is started by the elevated UI (D2 option B) |
| Notification helper | `dx-app/src/win.rs` `spawn_notify_helper` (`CreateProcessWithTokenW` `:373`) → `DroidExtend.exe notify` | dx-app | stays in the UI (`DroidExtend.exe` keeps the notify subcommand) |
| Tray icon / balloon | `dx-shell/src/tray.rs`, `dx-shell/src/gui.rs:682` | dx-shell (called by dx-app) | stays in UI |
| Scheduled task | `gui.rs:1672/1723/2548` (`schtasks`) | dx-app | still managed by the UI (UI starts Engine) |
| Single-instance object | `dx-shell/src/single.rs:11`, `:24`, `:86–95` | dx-app | UI keeps it; Engine adds a per-user-session mutex (D5) |
| WebView2 | `dx-shell/src/gui.rs` (wry) | dx-app | stays in UI |
| Phone-side adb reverse ports | `dx-session`, `dx-input` (`HOST_PORT`/`INPUT_PORT` constants in `dx-device`) | inside dx-app | Engine; UI only displays state |
| settings.json | `dx-core::settings` (`gui.rs:27` loads/saves directly) | dx-app | Engine is the only writer (SettingsService, D4) |
| Logs / announcement cache | `dx-core::log`, `dx-update::announce` (data dir) | dx-app | logs per process; announcements/updates in Engine |
| Window handles / GPU / frame buffers | Tao window handle in dx-shell; DroidCapture frame data goes straight to the phone, never through dx-app | dx-app / DroidCapture | window in UI; frame buffers in Engine/DroidCapture, never over IPC (D7) |

## 7. Elevation differences (D2 option B: UI stays admin, Engine inherits the UI token)

1. Autostart: the scheduled task still runs `DroidExtend.exe gui --minimized --stream`; the UI launches Engine with the same admin token; task arguments stay unchanged (re-verify in phase 8).
2. Elevation point: `cli.rs:841 elevate_early` remains the only UAC entry; Engine never runs `runas` itself (no double UAC).
3. Install/update: the installer must close both `DroidExtend.exe` and `DroidExtend.Engine.exe`; in-app update stops session/Engine first, then launches the installer detached (D6).
4. Single instance: UI keeps `Local\DroidExtend.SingleInstance`; Engine adds a per-user-session named mutex (e.g. `Local\DroidExtend.Engine`); pipe name `\\.\pipe\DroidExtend.Engine.<user SID or session id>`.
5. Pipe ACL / peer check: current user only; verify peer PID + token SID (both processes are elevated; test medium→high and high→medium directions).
6. Notifications: keep the Explorer-token helper; the split does not affect the 3.3.1 fix.
7. No Job Object `KILL_ON_JOB_CLOSE`; Engine is never force-killed by the UI.

## 8. Tests, build, CI and release

- Tests (measured in phase 0, `cargo test --offline --workspace` at `35c50ca`): **39 suites, 1508 passed, 0 failed, 4 ignored**; `rust/dx-app/tests` has 4 stage test files (65 test functions); `dx-shell` has 29 headless tests (bridge/close/theme/assets).
- CI: `.github/workflows/ci.yml` (guards: version consistency, no hard-coded dev paths, PowerShell syntax check; Android compile + touch tests) and `rust.yml` (fmt/clippy/test; runners use an English locale, so Chinese assertions in GUI/CLI tests must honor `DX_SYSTEM_LANG`).
- Build: `cargo xtask build apk|exe|installer|all`, `cargo xtask set-version`, `cargo xtask verify-version`, `cargo xtask check`, `cargo xtask release` (release steps in `AGENTS.md` and the release checklist); installer `tools/installer/DroidExtend.iss` (Inno Setup 6.7.3).
- Contracts to preserve across the split: the 30 Bridge act names and their parameters/returns, the 33 set fields, snapshot JSON keys, the settings schema (`KNOWN_KEYS` 50 entries), the hidden `notify` subcommand, `gui`/`session`/`doctor` CLI flags and output, `DroidCapture.exe` and FFmpeg deployment paths, the scheduled-task command line, single-instance activation, the `verify-version` literal list, installer and in-app update flows, and the announcement feature.

## 9. Baseline (D8)

- Script: `tools/bench/bench.ps1` (PowerShell 5.1+, no external dependencies, no hard-coded dev paths). Two modes: `-TargetPid <pid>` attaches to a running instance; `-Launch` copies the exe to a temporary directory outside the repository and starts it with `--no-elevate` (optionally with `-SeedSettings`), measuring window-show time and idle usage.
- Sampling: the process tree (root + all descendants) is sampled once per second and aggregated by process name; each scenario uses 2 rounds × 5–6 s; outputs `env.json`, `samples.json`, `summary.json`. Phase 9 repeats the same scenarios with the same script.
- Environment: Windows 11 Home (10.0.26100), AMD Ryzen 9 8940HX (32 logical processors), 15.2 GB RAM, GPUs: AMD Radeon 610M / NVIDIA RTX 5070 Laptop / virtual display adapters, etc.; PowerShell 5.1.26100.9168; app version 3.3.2.
- Artifact sizes (bytes; sha256 in `docs/bench/stage20/*/summary.json`):
  - `dist/dx-app-3.3.2.exe`: 5,780,992
  - `dist/DroidExtend-Setup-3.3.2.exe`: 28,364,474
  - `dist/DroidExtend.apk`: 162,083
  - `tools/native/DroidCapture.exe`: 221,696
- Measured (raw samples in `docs/bench/stage20/{idle,streaming}/{samples.json,summary.json}`):

| Scenario | Startup | Tree working set (median) | Tree private commit (median) | CPU (share of total, average) | Threads | Handles |
| --- | --- | --- | --- | --- | --- | --- |
| idle (fresh launch, non-elevated, empty data dir + seeded settings) | window shown at 147 ms | 363.10 MB (WebView2 337.22 + dx-app 25.88) | 199.43 MB | 0.164% (WebView2 0.42, app 0.06) | 256 | 3545 |
| streaming (attached to a running 3.3.2 instance, 2560×1700@120 extend, hevc_nvenc, about 120 fps) | — | 164.31 MB (DroidExtend 19.52 + DroidCapture 22.05 + conhost 7.31 + WebView2 115.44) | 421.08 MB | 0.303% (DroidCapture 0.67, DroidExtend 0.31, WebView2 0.09) | 329 | 4568 |

- Notes and gaps (no invented data):
  - idle is a fresh process (WebView2 uses a brand-new user data directory, hence the higher figure); streaming attaches to a long-running instance (WebView2 uses an existing profile), so the two WebView2 memory figures are not directly comparable; phase 9 must re-measure under identical conditions.
  - `connected` (connected, not streaming), `highfps` (high resolution / high frame rate) and `connectloop` (repeated connect/disconnect) were not collected in this phase: the first two need real UI/projection state and the last needs an automated connect/disconnect driver; the script already supports `-TargetPid` for those states, and phase 9 will fill them in and compare.
  - DroidCapture has the largest CPU share in the streaming sample, confirming that capture/encode runs in a child process rather than the UI process.

## 10. Risks

1. `gui.rs` (5592 lines) mixes Bridge state, settings form, UI text and business orchestration: extracting Services in phase 4 must follow the §4 list function by function to avoid behavior drift; add regression tests before switching to IPC.
2. The lifecycle and exit cleanup of business child processes (DroidCapture.exe, FFmpeg, adb, VDD/PNP) are currently scheduled by `shutdown`/`stop_blocking`/`cleanup_orphans_inner` in `gui.rs`; after moving them to Engine, orphan cleanup and reconnect recovery must stay, and a UI crash must not leave orphans.
3. Update/installer coordination with two processes (closing, file locks, rollback) is the high-risk item of phase 8; Inno Setup must close both processes.
4. Under D2 option B both processes are elevated, so the security gain is limited; pipe ACL + peer verification are mandatory.
5. The 65 stage tests, 29 `dx-shell` headless tests and the frontend contracts depend heavily on the current Bridge; phase 5 must keep the act/set allow-lists and snapshot keys unchanged.
6. Chinese assertions in tests depend on `DX_SYSTEM_LANG`/locale; new protocol/IPC tests must also pass under an English locale.
7. WebView2 memory dominates the idle working set (about 93%); performance acceptance must report WebView2 separately from UI/Engine themselves.
8. With no async runtime, IPC read/write/wait must use std threads + condition variables/channels; never block the UI event loop and never use unbounded queues.

## 11. Minimal migration route (summary; expanded in phase 1)

1. Phases 2–3: create `rust/dx-engine-protocol` and `rust/dx-ipc`; leave `dx-protocol` untouched.
2. Phase 4: create `rust/dx-engine` (`DroidExtend.Engine.exe`) and the Service layer; first extract the `gui.rs` orchestration functions into Services in-process (behavior unchanged, tests green, separate commit), then add the IPC server and the binary entry.
3. Phase 5: adapt the Bridge to an IPC client; keep the 30 acts / 33 set fields and snapshot structure; add Engine connection-state UI and auto-reconnect.
4. Phase 6: confirm no preview/shared-memory channel is introduced (D7).
5. Phases 7–8: lifecycle, single instance, crash recovery; independent builds (UI / Engine / full), versioning and updates; installer closes both processes.
6. Phases 9–10: re-measure with `tools/bench/bench.ps1`, write the comparison report, final acceptance.

## 12. ADR D1–D10 (to be frozen after review)

| ID | Decision | Rationale | Main files affected | Rollback |
| --- | --- | --- | --- | --- |
| D1 | Create `dx-engine-protocol` (messages/DTOs/errors/version/capabilities) and `dx-ipc` (Named Pipes transport); leave `dx-protocol` untouched | Device wire protocol and UI↔Engine protocol differ in lifecycle and dependency direction | `rust/Cargo.toml`, new crates, `dx-protocol` (read-only) | Delete the two new crates; business code untouched |
| D2 | Option B: UI stays admin, Engine inherits the UI token; keep the notification helper; pipe ACL current user + PID/SID check | Small change, single UAC; limited security gain but acceptable | `win.rs`, `cli.rs`, new `dx-engine`, `dx-shell/single.rs`, `DroidExtend.iss` | Revert to a non-elevated Engine launched by the UI (re-verify task/update) |
| D3 | `DroidExtend.exe` keeps all existing CLI subcommands and the hidden `notify` helper; Engine only offers `--version`, `--diagnose` (optional, read-only) and internal launch args | Existing scripts, scheduled task and the notification helper depend on this entry | `dx-app/src/cli.rs`, new `dx-engine` entry | Keep the status quo |
| D4 | Engine is the sole writer of `settings.json` (SettingsService); the UI reads a snapshot at startup and mutates via RPC; pure UI preferences such as window placement stay in the UI; notify/auto-update switches remain business settings | Avoid dual writers on one file | `dx-core::settings`, `gui.rs`, `dx-shell` config items | Temporarily allow UI direct writes (not recommended) |
| D5 | Engine is single-instance per user session; the UI owns start/reconnect/shutdown coordination; UI normal exit with no active projection exits Engine immediately; with an active projection Engine keeps running by default and stops safely after a grace period (e.g. 30 s) without a reconnect; no Job Object kill | Crash isolation and resource reclamation | New `dx-engine` lifecycle, `dx-shell/single.rs`, `gui.rs` exit flow | Change the grace period or stop immediately (configurable) |
| D6 | `dx-update` moves to Engine (UpdateService): download + verify → notify UI → stop session → launch installer detached → both processes exit → installer overwrites; Inno Setup closes both processes; keep a backup of old exes on failure; autostart task arguments unchanged | File locks and rollback requirements | `dx-update/src/install.rs`, `tools/installer/DroidExtend.iss`, `xtask/src/release.rs`/`build.rs` | Keep the old installer behavior (closes only the UI process) |
| D7 | Phase 6 default: no shared memory, D3D sharing or dedicated preview channel; the video path never goes through the UI; only control, state and metrics use IPC | The UI needs no live preview; avoid complexity without benefit | Phase 6 report; no code change | Separate future project with performance testing |
| D8 | Collect the phase 0 baseline and commit `tools/bench/bench.ps1`; phase 9 re-measures with the same script | Reproducible and comparable | `tools/bench/bench.ps1`, `docs/bench/stage20/` | Keep data; script can be rerun |
| D9 | Unified app version: `set-version` syncs both exe literals; protocol version is independent (`PROTOCOL_VERSION` 1.0); handshake exchanges version + capabilities; same MAJOR is compatible; incompatible versions get an explicit error and upgrade guidance | Avoid coupling app and protocol versions | `rust/Cargo.toml`, `xtask/src/*`, new protocol crate, `verify-version` contract tests | Keep shipping both exes with the same version |
| D10 | First extract `gui.rs` orchestration into Engine-side Services in-process (behavior unchanged, tests green, separate commit), then switch IPC and crate dependencies; `dx-shell` drops dx-session/dx-update (dx-core is also unreferenced) | Reduce big-bang risk; keep revertible commits | `gui.rs`, new `dx-engine`, `dx-shell/Cargo.toml` | One commit per phase, individually revertible |

## 13. Phase 0 acceptance mapping

- Audit and ADR: this file + the Chinese version; includes state verification, dependency graph, call list, ownership/process mapping, external process and resource ownership, elevation differences, risks, minimal route, ADRs.
- Baseline script and raw data: `tools/bench/bench.ps1` (syntax check passes); `docs/bench/stage20/{idle,streaming}/{env,samples,summary}.json`, `docs/bench/stage20/seed-settings.json`.
- No business code changed: `git status` shows only new `docs/STAGE20_DUAL_PROCESS_AUDIT*.md`, `docs/bench/stage20/`, `tools/bench/bench.ps1`; `cargo test --offline --workspace` is green (39 suites / 1508 passed / 4 ignored).
- Pending review: after D1–D10 are frozen, proceed to phase 1 (target architecture and boundaries).
