# Stage 5: UI process and Bridge rework

> Basis: *DroidExtend dual-process split and interface design stage tasks (revision 2)* §7; architecture baseline [STAGE21_ARCHITECTURE.en.md](STAGE21_ARCHITECTURE.en.md); protocol baseline [ENGINE_PROTOCOL.en.md](ENGINE_PROTOCOL.en.md); transport layer [STAGE23_IPC.en.md](STAGE23_IPC.en.md); previous stage [STAGE24_ENGINE.en.md](STAGE24_ENGINE.en.md). Chinese version: [STAGE25_UI_BRIDGE.md](STAGE25_UI_BRIDGE.md).

## 1. Scope and boundaries

- `dx-app` (`DroidExtend.exe`) shrinks to the UI launcher: it keeps the GUI entry, the hidden `notify` helper subcommand and the `--fix-display` elevation gate; every other command line is transparently forwarded to the Engine.
- The business command line and `GuiBackend` (formerly the `gui.rs` orchestration) move into `dx-engine`; the UI process no longer depends on any business crate (`dx-device`, `dx-display`, `dx-session`, `dx-update`, `dx-media`, `dx-input`, `dx-protocol`, `dx-ipc`, …).
- `dx-shell` gains a remote mode: `RemoteBackend` (a `HostBackend` implementation that calls the Engine over IPC) and `gui::run_remote`; the JS bridge command names (`snapshot`/`logs`/`act`/`drag`/`win`/`theme_frame`) and their parameter/return structures stay unchanged (additive only). Dependencies become `dx-core` + `dx-ipc` + `dx-engine-protocol` + `serde_json` (`dx-session`, `dx-update` removed).
- Tao / Wry / WebView2, the custom window system and the existing front-end pages are kept; single-instance activation still belongs to the UI.
- Stated deviation: business orchestration on the Engine side is still executed by the embedded `GuiBackend` (the former `gui.rs` state machine, now `dx-engine/src/app.rs`); the 7 protocol-domain requests marked `not_migrated` in stage 4 (`session_start`/`session_stop`, `device_install_apk`/`device_install_usb_driver`, `display_fix`, `diagnostic_linkspeed`/`diagnostic_cursor_check`) keep their structured errors; the UI no longer needs those protocol requests and drives the Engine's `GuiBackend` through `ui_act`, never fabricating results.

## 2. Module layout

| File | Content |
| --- | --- |
| `rust/dx-app/src/main.rs` | UI entry: attach parent console, then `dx_app::cli::run_os` |
| `rust/dx-app/src/cli/mod.rs` | `Invocation::{Gui, Notify, FixDisplay, Forward}`, `classify_for_exe`, `run_os`, `fix_display_gate` |
| `rust/dx-app/src/cli/gui.rs` | GUI launcher: argument parsing (`--minimized`/`--stream`/`--no-elevate`/`--data-dir`/`--config`/`-h`), `implicit_gui_tokens_for_exe`, elevation gate, `EngineLink::start`, `dx_shell::run_gui_remote` |
| `rust/dx-app/src/cli/forward.rs` | Locate the Engine executable (`DX_ENGINE_EXE` → same-dir `DroidExtend.Engine.exe` → same-dir `dx-engine.exe`), forward arguments with inherited stdio, wait and pass the exit code through |
| `rust/dx-app/src/cli/notify.rs` | Hidden `notify --title … --body …` helper subcommand (Explorer token) |
| `rust/dx-app/tests/launcher.rs` | 6 launcher classification / argument / elevation-gate / forwarding helper tests |
| `rust/dx-app/tests/link.rs` | 3 real-process scenario tests (see §8) |
| `rust/dx-shell/src/remote.rs` | `EngineState`, `EngineLaunch`, `EngineLink` (worker thread, cache, reconnect, child process management), `RemoteBackend`, window/theme/close-action sync |
| `rust/dx-shell/src/gui.rs` | Dual-backend window loop: `run_with(options, backend, remote)`, `run_remote`, `drain_remote`, the remote branch of `handle_ipc`, `begin_shutdown` waiting on `link.join` |
| `rust/dx-shell/src/lib.rs` | Exports `remote::{EngineLink, EngineState}` and `run_gui_remote` |
| `rust/dx-engine/src/app.rs` | `GuiBackend` moved from the former `dx-app/src/cli/gui.rs` (business orchestration, bridge actions, `Ctx`, `snapshot()`/`logs()`/`shutdown()`/`save_geometry()`); new `use_settings_file`, `sync_autostart`, `ui_exe` injection |
| `rust/dx-engine/src/cli/**` | Moved from the former `dx-app/src/cli.rs` and `tools/{device,display,input,media,proto,session}`; `cli/mod.rs` no longer declares `gui`/`notify` |
| `rust/dx-engine/src/main.rs` | Two-mode entry: `--pipe`/`--engine` runs the daemon mode (builds `GuiBackend` and `attach_app`, `use_settings_file`, `sync_autostart`, `bind_with`, `mark_ready`, `server.run`); otherwise `dx_engine::cli::run_os` |
| `rust/dx-engine/src/engine.rs` | Handlers for `ui_snapshot`/`ui_logs`/`ui_act`/`ui_event`/`ui_geometry`/`ui_boot`/`ui_shutdown`, `attach_app`/`with_app`, `tick()` (checks `wants_quit`), `ui_connected`/`ui_disconnected` (30 s offline grace) |
| `rust/dx-engine/src/server.rs` | `engine.tick()` before accept; marks the UI connected after hello succeeds and disconnected when the connection ends |
| `rust/dx-engine-protocol` | 7 new UI compatibility requests, 2 response payloads, 1 event (see §7) |
| `rust/dx-engine/src/tests.rs` etc. | New UI request and bridge mapping unit tests; former `dx-app/tests/stage3/4/5_gap03/7_cli.rs` moved to `dx-engine/tests/` |

## 3. Startup and lifecycle

1. `DroidExtend.exe` classification (`cli/mod.rs`): `gui` or implicit GUI arguments (no arguments / `--minimized` / `--stream` / `--no-elevate` / `--data-dir` / `--config`) → GUI launcher; `notify` → notification helper; `--fix-display` → elevation gate at the UI entry (`--json`/`--no-box` never prompt UAC) then forwarded to the Engine; everything else → forwarded to the Engine (inherited stdio, wait, exit code passed through).
2. GUI launcher: parse arguments → single instance (`dx_shell::single::SingleInstance`, an existing instance is activated and the new one exits) → elevation gate (`dx_core::win::ensure_elevated`, skipped with `--no-elevate`) → `EngineLink::start`: pipe name from `dx_ipc::default_pipe_name()` (overridable via `DX_ENGINE_PIPE`), Engine arguments from `build_engine_args` (`--pipe <pipe> --ui-exe <current UI path>`, forwards `--data-dir`/`--config`, maps `--stream` → `--ui-stream`, drops `--minimized`/`--no-elevate`) → `dx_shell::run_gui_remote(options, link)`.
3. Engine daemon startup order: log (`engine pid=<pid>`) → single-instance mutex → `Engine::new` and services → `GuiBackend::new(resolver, gui_options, headless=false)` (opens the GUI log, starts background probe threads) → `use_settings_file` (the Engine becomes the sole writer of `settings.json`) → `sync_autostart(Startup)` (autostart command points at the UI exe) → `engine.attach_app(app)` → `EngineServer::bind_with` → `mark_ready()` → `server.run()` (`wait_shutdown` within 5 s).
4. Handshake and first screen (done by the worker thread): `hello` (client identity + protocol 1.0) → `ui_boot` (appearance, close action, geometry, language, version, pid) → `ui_snapshot`; on success the state becomes Connected and the theme/node is pushed to the window.
5. Shutdown (D5): UI exits → sends `ui_shutdown{reason}` → Engine waits 120 ms then calls `GuiBackend::shutdown` (returns at once without a stream, otherwise finishes within the grace window) → drains/cancels tasks → `Stopping`/`Stopped` → Engine exits. The UI side `EngineLink::shutdown` waits for the child process (≤5 s) and then exits. If the UI crashes or is killed: the server calls `ui_disconnected()` when the connection ends and the Engine exits on its own after a 30 s grace window (`tick()` checks `wants_quit()`).
6. Single instance: the UI holds `SingleInstance`; the Engine holds its own `InstanceGuard` (per-user mutex, a later instance yields and exits 0).

## 4. Threading model and IPC

- A dedicated worker thread (`EngineLink::start_launch`): connect/handshake/read events, send every IPC request, handle timeouts, reconnect backoff, spawn and stop the child process; it never blocks the UI thread.
- The UI thread never waits on IPC: `RemoteBackend::snapshot()`/`logs()` read the shared cache maintained by the worker (`LinkCache`); `act()` submits the request (`submit_act`) and returns immediately; when the worker finishes it posts through the tao event proxy (`send_message` → `ShellUserEvent::Wake` → `drain_remote`) and replies with `WebView::evaluate_script("window.__dxResolve(...)")`. Replies for the JS commands `snapshot`/`logs`/`act` keep the old `shim.js` contract, so the front end is unchanged.
- Key constants: `STARTUP_WAIT` 8 s, `QUERY_TIMEOUT` 5 s, `ACT_TIMEOUT` 120 s, `SNAPSHOT_INTERVAL` 300 ms, `RECONNECT_MIN` 250 ms / `RECONNECT_MAX` 2 s, `SPAWN_RETRY` 120 ms, `CONNECT_ATTEMPT` 700 ms, `MAX_FAILED_CONNECTS` 6, `MAX_SPAWN_EXITS` 3, `EXIT_WAIT` 5 s, `EVENT_WAIT_MS` 15.
- Reconnect: connection lost → `on_disconnect` clears the cache and sets Reconnecting → backoff → if an Engine is already listening it is taken over (no duplicate spawn), otherwise a fresh Engine is spawned (after 3 consecutive abnormal spawn exits the state becomes Disconnected with a "cannot start engine" detail); the handshake is redone and the snapshot refreshed.
- Events: the worker consumes them with a single `next_event(Some(15 ms))` loop; `EngineEvent::Ui{kind}` is adapted to a window event (`theme_changed{data.dark}`, `quit`) or a front-end notice (`hidden_to_tray`, `shown`, `max_changed`); the page never subscribes to IPC directly.

## 5. Connection state and front end

- `EngineState`: `Starting` (正在启动引擎…), `Connected` (已连接), `Disconnected` (引擎未启动), `Reconnecting` (正在重连引擎…), `Incompatible` (引擎版本不兼容) with green/yellow/red dots.
- The cached snapshot injects `engine: {state, detail, epoch, lang}`; while not Connected it overrides `statText`, `dot`, `streaming=false`, `busy=false` and sets `note` to `detail`. The existing front end (`rust/dx-shell/web/app.js`) already consumes `statText`/`note`/`dot`, so the connection state appears in the status bar; a placeholder snapshot keeps the first screen and buttons usable while disconnected.
- After a reconnect or a page reload the snapshot is fetched first; a WebView reload only rebinds the JS bridge — the IPC connection always belongs to the UI process's worker thread and is neither rebuilt nor leaked.
- Bridge actions are idempotent: `act` requests are sent with a UI-thread dedupe key and the front-end `acting` guard against double clicks is unchanged.

## 6. Command dispatch and forwarding

| Invocation | Behaviour |
| --- | --- |
| `DroidExtend.exe` (no arguments or GUI arguments) | Start UI (elevating if needed) → spawn/take over Engine → drive the window over IPC |
| `DroidExtend.exe notify --title … --body …` | Hidden helper subcommand (Explorer token); no UAC, no GUI/Engine |
| `DroidExtend.exe --fix-display …` | Entry elevation gate (`--json`/`--no-box` never prompt UAC) → forward to Engine CLI |
| Any other arguments (`device list`, `session …`, `--version`, …) | Forwarded verbatim to the Engine (`DX_ENGINE_EXE` → same-dir `DroidExtend.Engine.exe` → `dx-engine.exe`) with inherited stdio, wait, exit code passed through; when no Engine is found it exits 2 and explains on stderr |
| Engine daemon mode | `--pipe <name>` (or `--engine`) → daemon; otherwise `dx_engine::cli::run_os` (business command line) |

## 7. Protocol additions ([ENGINE_PROTOCOL.en.md](ENGINE_PROTOCOL.en.md))

- Requests 32 → 39: `ui_snapshot`, `ui_logs{since}`, `ui_act{name, payload}`, `ui_event{event, payload}`, `ui_geometry{geometry:{x,y,width,height,maximized}}`, `ui_boot`, `ui_shutdown{reason: quit|power_off}`.
- Responses 15 → 17: `ui` (`UiReply{value}`, the old bridge payload handed to the front end verbatim), `ui_boot` (`UiBootReply{dark, close_action, geometry, lang, version, pid}`).
- Events 10 → 11: `ui` (`UiEvent{kind, data}`: `theme_changed{data.dark}`, `quit`, `hidden_to_tray`, `shown`, `max_changed{data.maximized}`).
- These `ui_*` requests are for the compatibility bridge only and are not business-domain interfaces; domain integration keeps using requests 1–32.

## 8. Tests and verification

- `dx-app`: lib 23 (classification, forwarded arguments, Engine lookup, pipe-name override, GUI arguments, elevation gate) + main 1 + `tests/launcher.rs` 6 + `tests/link.rs` 3.
- `dx-shell`: lib 33 (bridge contract, close machine, theme resolution, remote state labels / snapshot injection / argument forwarding / state machine).
- `dx-engine`: lib 158 + main 8 + `tests/pipe.rs` 8 + `tests/stage3_cli.rs` 9 + `tests/stage4_cli.rs` 10 + `tests/stage5_gap03_cli.rs` 15 + `tests/stage7_cli.rs` 26 (CLI regressions moved from `dx-app`, same assertion counts).
- Three scenarios in `tests/link.rs` (real child process + named pipe): **Engine not running/missing** → `missing_engine_executable_reports_disconnected_status`: state Disconnected, snapshot `engine.state=="disconnected"`, `statText=="引擎未启动"`, detail contains "无法启动引擎"; **Engine restart** → `link_restarts_the_engine_after_it_dies`: after connecting, the Engine is killed with `taskkill /F`, Reconnecting is observed and a fresh Engine completes a new handshake within 30 s (`engine_pid` changes, the process is gone after shutdown); **UI restart takeover** → `link_takes_over_an_engine_that_is_already_running`: a running Engine is taken over by the new UI (`engine_pid` equals the existing PID, the old process stays alive), the log bridge returns a `__dxResolve(…` payload and the old PID is gone after shutdown.
- Results: `cargo fmt --all` (exit 0); `cargo clippy --offline --workspace --all-targets -- -D warnings` (exit 0); `cargo test --offline --workspace` → **51 suites / 1658 passed / 0 failed / 4 ignored**; `cargo run --offline -p xtask -- check` → PASS; `cargo run --offline -p xtask -- verify-version` → `PASS (3.3.2, versionCode 86, 27 literals checked)`.
- Notes:
  - The historical 163 e2e items are a manual/script checklist and their automated suite is not kept in the repository; the GUI interaction regressions are covered by `stage7_cli`, `stage3/4/5_gap03_cli` in `dx-engine` and the bridge contract tests in `dx-shell` (`DX_SYSTEM_LANG=en` switches assertion language).
  - In one parallel run the timing test `install::tests::run_installer_waits_for_pid_runs_installer_with_args_restarts_and_cleans_up` in `dx-update` timed out at 40 s (it compiles a mock installer); re-run alone 3 times it passed in about 4 s each and the following `cargo xtask check` passed, so it is a known flake under parallel load unrelated to this stage.
  - The Engine window tests and the real named-pipe tests use unique pipe names and temporary data directories; `tests/link.rs` locates the Engine binary fixture via `DX_ENGINE_EXE` or the workspace `target` directory.

## 9. Deviations and leftovers

- Business logic in the Engine is still executed by `GuiBackend` (the former `gui.rs` state machine); protocol-domain requests `session_start`/`session_stop`, `device_install_apk`/`device_install_usb_driver`, `display_fix`, `diagnostic_linkspeed`/`diagnostic_cursor_check` still return `not_migrated(op)` (the stage 2–4 boundary); later stages move the `GuiBackend` flows into the service layer and tighten them.
- Renaming the binary to `DroidExtend.Engine.exe`, installer packaging and standalone build commands belong to stage 8; the current artifacts are `dx-app.exe` (UI) and `dx-engine.exe` (Engine), and the launcher looks for both in the same directory.
- One timing test in `dx-update` is occasionally slow under parallel load (flake, not introduced here).
- `open_url`/`open_dir`, appearance, geometry saving and window actions all go through the `ui_*` bridge into `GuiBackend` in the Engine, behaving exactly as before stage 5.

## 10. Left for stages 6/7

- Stage 6 adds no new channel per D7: video goes from the Engine's FFmpeg encoder through `adb reverse` to the phone and never crosses IPC; the UI shows no live preview.
- Stage 7 extends the existing `EngineLink` with the lifecycle state machine: crash detection, restart backoff, logoff/shutdown handling, stale pipe cleanup, PID/start time/version/exit reason in logs and diagnostics; `EngineState` already carries Connecting/Connected/Reconnecting/Disconnected/Incompatible semantics.
