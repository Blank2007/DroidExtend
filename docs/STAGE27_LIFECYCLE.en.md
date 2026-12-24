# Stage 7: Process Lifecycle, Recovery and Stability

> Basis: *DroidExtend Dual-Process Split and Interface Design Stage Tasks (Revision v2)* §9 (Stage 7); architecture baseline [STAGE21_ARCHITECTURE.md](STAGE21_ARCHITECTURE.md) (decisions D2, D5); protocol baseline [ENGINE_PROTOCOL.md](ENGINE_PROTOCOL.md); preceding stages [STAGE25_UI_BRIDGE.md](STAGE25_UI_BRIDGE.md), [STAGE26_VIDEO_CHANNEL.md](STAGE26_VIDEO_CHANNEL.md). Chinese version: [STAGE27_LIFECYCLE.md](STAGE27_LIFECYCLE.md).

## 0. Summary

- **The state machine is closed**: on the Engine side `Starting → Ready → Draining → Stopping → Stopped` (protocol `EngineLifecycle`, unknown values `Unknown`); on the UI side `Starting / Connected / Disconnected / Reconnecting / Incompatible` (`dx-shell::EngineState`). Stage 7 fills the gaps left before: crash detection, exit-reason recording, Windows log-off/shutdown/suspend handling, duplicate-Engine protection and abnormal pipe disconnects.
- **Exit reasons and diagnostics end to end**: the Engine records `exit_reason` in `begin_shutdown` (idle shutdown / UI shutdown / `engine_shutdown` / Windows session end), and the process-exit log now carries `pid / version / uptime_ms / exit_reason`; `ui_boot` gains `started_at_ms` (`#[serde(default)]`, backward compatible); the UI's `ui_snapshot.engine` gains `pid / version / protocol / started_at_ms / crashes / restarts / last_exit / mem_bytes / cpu_ms / active_processes`, and the settings page gains an "Engine process" diagnostics card.
- **Crash detection and restart**: before each connection attempt the UI link worker checks `Child::try_wait`; a non-zero exit after the link had been connected counts as a crash (`crashes`), a re-spawn after connection history counts as a restart (`restarts`), and the exit status goes into `last_exit` and the log. Reconnects back off exponentially from 250 ms to 2 s; six consecutive failed connects (`MAX_FAILED_CONNECTS`) force-kill the child, and three immediate spawn exits (`MAX_SPAWN_EXITS`) settle on `Disconnected` ("waiting for an existing Engine instance to respond…").
- **Duplicate Engine protection**: the per-session mutex (`InstanceGuard`) is kept; a new startup probe `engine_alive_on_pipe` (connect then close, no `hello`, never counted as a UI connection) makes a second Engine exit 0 quietly without binding when another live Engine already serves the pipe. UI single-instance activation still belongs to the launcher / `dx-shell::single`.
- **Log-off / shutdown / suspend**: the session hook that used to live in `dx-shell/src/winhook.rs` moved to `dx-core::session` (`SessionHook` / `SessionEvent` / `session_event_from_message`); the Engine runs a dedicated `dx-engine-session` thread: `WM_QUERYENDSESSION` logs, `WM_ENDSESSION` starts the `PowerOff` shutdown path (1.2 s grace, below the system log-off limit), suspend/resume are logged; the UI records the same events and requests shutdown. `ui_shutdown { reason: power_off }` uses the same 1.2 s grace.
- **Stale pipes and abnormal disconnects**: named-pipe names vanish when the last handle/process closes, so nothing can be left behind as a kernel object; the startup `engine_alive_on_pipe` probe guarantees a new Engine never fights a live or stale instance for the name. Partial frames, truncated frames and killed clients are absorbed by `dx-ipc` and the Engine connection loop — a client disconnect only cleans up that connection while the server keeps serving (new test `partial_frame_and_abrupt_close_leave_the_engine_serving`).
- **Job Object for accounting only**: new `dx-core::job::JobAccounting` (`create` / `assign_pid` / `query`) is created **without `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`**; the UI only opens a Job for an Engine child it spawned itself and reads peak memory / CPU every 2 s. Closing the handle never kills the Engine or its children (`job_is_created_without_kill_on_close`). When taking over an existing Engine there is no child handle, so no memory/CPU accounting is available (the UI still shows PID / version / start time).
- **Verification**: `cargo test --offline --workspace` → exit 0; `cargo xtask check` → **PASS (53 suites; 1666 passed; 0 failed; 6 ignored)**. New tests: 6 in `dx-core` (3 Job + 3 session hook), 5 real-binary/pipe scenarios in `dx-engine/tests/pipe.rs`, plus diagnostic field assertions added to the 3 `dx-app/tests/link.rs` tests.

## 1. Scope and Boundaries (task v2 §9)

Task points:

- State machines: Engine Stopped / Starting / Ready / Busy / Stopping / Crashed; UI Connecting / Connected / Reconnecting / Incompatible.
- Implementation: Engine start, Ready wait, IPC connect, normal stop, crash detection, restart; UI restart discovers an existing Engine and takes it over.
- Prevent duplicate Engine instances; reject new tasks during shutdown; running tasks follow cancel / wait / safe-terminate policies.
- Handle Windows log-off, shutdown, suspend/resume; handle stale pipes and abnormal disconnects (clean up stale named objects of old instances before the first connection).
- Record Engine PID, start time, version and exit reason in logs and UI diagnostics.
- Job Object: do not use KILL_ON_JOB_CLOSE; it may be used for resource accounting / child grouping but must never kill the Engine automatically; avoid killing other DroidExtend components or user processes.
- Tests: kill UI, kill Engine, start two UIs at once, restart UI and take over, shutdown simulation, abnormal pipe disconnect.
- Deliverables: lifecycle state machine, start/stop flows, crash recovery flow, restart/orphan tests, logs and diagnostics.
- Acceptance: integration tests pass + manual scenario record.

This stage **does not** touch wire protocol numbering, `hello` handshake semantics, `dx-ipc` framing, frontend command contracts, the installer or the version number; nothing is released. `ui_boot` only gains one field with a default.

## 2. State Machines

### 2.1 Engine process (`dx_engine_protocol::EngineLifecycle` / `dx-engine`)

| State | Entered when | Behaviour |
| --- | --- | --- |
| `Starting` | initial value of `Engine::new`, process start-up | initialise services, load settings, bind the pipe; `ui_snapshot.engine.state` shows `connected` after the handshake |
| `Ready` | `Engine::mark_ready()` (pipe bound, session watcher started) | serve requests normally |
| `Draining` | first entry into `begin_shutdown` | new requests return `busy` (`draining_engine_rejects_new_requests_with_busy`); tasks `drain(grace)` |
| `Stopping` | grace elapsed / tasks cleared | `cancel_all()` cancels remaining tasks, stops the projection session |
| `Stopped` | before `Core::request_shutdown()` | pushes the last `EngineState` event to connected clients, closes, `wait_shutdown` returns, process exits |

The command `Request::EngineShutdown { grace_ms, reason }` requests the same drain directly, clamping the grace to 30 s (`MAX_SHUTDOWN_GRACE`); `ui_shutdown { reason: quit | power_off }` first lets `GuiBackend::shutdown(reason)` stop the session/capture, then enters `begin_shutdown`.

### 2.2 UI side (`dx_shell::EngineState`, written to `ui_snapshot.engine.state` and the diagnostics card)

| State | Meaning | Entered when |
| --- | --- | --- |
| `starting` | spawning the Engine and waiting for the handshake | after the first connect failure an Engine child was spawned; or an existing child is still starting |
| `connected` | handshake done, requests served | `hello → ui_boot → ui_snapshot` all succeed (`epoch += 1`, caching `pid/version/started_at_ms/protocol`) |
| `reconnecting` | connection dropped or Engine is shutting down, backing off | disconnect after a previous connection (`on_disconnect`), `hello` returning `busy`, or respawn after the child exited |
| `disconnected` | no Engine available after repeated failed starts | never connected before and three immediate spawn exits; or the Engine executable is missing / failed to start |
| `incompatible` | incompatible protocol major version | `hello` returns `VersionIncompatible` (retried every 3 s, UI suggests updating) |

Backoff: `RECONNECT_MIN = 250 ms` doubling up to `RECONNECT_MAX = 2 s`; 120 ms after a spawn (`SPAWN_RETRY`); one connect attempt times out at 700 ms (`CONNECT_ATTEMPT`); each handshake request has a 5 s timeout (`QUERY_TIMEOUT`).

## 3. Start, Shutdown and Crash-Recovery Flows

### 3.1 Engine start (`rust/dx-engine/src/main.rs`)

1. Parse arguments (`--engine` / `--pipe` select Engine mode, everything else runs the CLI), load paths and `Logger` (prefix `engine pid=<pid>`, file `<data dir>/logs/engine.log` with rotation and two-level buffering, plus the synchronous startup-error file via `write_startup_error`).
2. `InstanceGuard::acquire` takes the per-session mutex (`Local\<pipe name>.Mutex`); when already owned the process exits 0 silently, so only one Engine per session gets past this point.
3. Resolve the pipe name (`--pipe` or `dx_ipc::default_pipe_name()`) and call `engine_alive_on_pipe(&pipe_name)`: a successful connect means another live instance already serves the pipe (for example the previous Engine's mutex was released while its pipe instance was still around); log and **exit 0 without binding or initialising services**.
4. `Engine::new` builds `Core`, the 4000-line log ring, the event hub, the task table and the service layer, and loads `settings.json`; a panic hook writes panics into the Engine log.
5. Attach the headless `GuiBackend` (no window/WebView/tray), call `start_background` and `sync_autostart`.
6. `EngineServer::bind_with` binds the pipe; on failure write the startup-error file and return `EXIT_FAILURE`.
7. `Engine::spawn_session_watch()` starts the Windows session/power watcher thread (failure only logs a warn).
8. `mark_ready()` → `server.run()`; on exit the Engine logs `engine process exiting (pid …, version …, uptime_ms …, exit_reason: …)` and waits up to 5 s for the drain thread to finish the `Stopped` transition.

### 3.2 Shutdown paths and grace periods

| Trigger | `GuiBackend::shutdown` reason | `begin_shutdown` grace | `exit_reason` |
| --- | --- | --- | --- |
| UI `ui_shutdown { reason: quit }` (user exit / tray exit) | `Quit` | 3 s (`DEFAULT_SHUTDOWN_GRACE`) | `ui shutdown completed` |
| UI `ui_shutdown { reason: power_off }` (UI got `WM_ENDSESSION`) | `PowerOff` | 1.2 s (`POWER_OFF_SHUTDOWN_GRACE`) | `ui shutdown completed` |
| `engine_shutdown { grace_ms, reason }` | not called (`core` stops tasks/session) | clamped to `0..=30 s`, 0 means 3 s | `shutdown requested by UI ({reason:?})` |
| last UI disconnected, no reconnect for 30 s and no session (D5) | `Quit` | 3 s | `idle shutdown: no UI attached` |
| Windows log-off / shutdown (`WM_ENDSESSION`) | `PowerOff` | 1.2 s | `windows session ending` |
| last UI disconnected while a projection session is active | — | no exit (D5: `tick()` pauses the timer while `has_active_session()`; `ui_connected()` resets it on the next connect) | — |

`begin_shutdown` is idempotent via `Core::shutdown_requested()`; the `ui_quit_started` atomic flag keeps concurrent trigger paths from entering together. The first reason is stored with `get_or_insert_with`; logs also print the concrete source wording (`ui requested application shutdown (…)`, `ui shutdown completed`, `shutdown requested by UI (…)`, `idle shutdown: no UI attached`, `windows session ending`).

### 3.3 Crash detection, restart and takeover (UI `rust/dx-shell/src/remote.rs`)

- **Worker thread** (dedicated IPC thread `dx-shell-engine-link`): connect, handshake, 15 ms event polling, 300 ms snapshot polling (`SNAPSHOT_INTERVAL`), command queue, backoff reconnect; the UI thread never blocks on IPC — results return through the tao event proxy and the shared cache.
- **Child exit detection**: every `try_connect` first calls `child.try_wait()`. If the link had been connected (`had_connection`) and the status is non-zero → `crashes += 1` and log "引擎进程已退出（…），异常退出，准备重启"; the status text goes into `last_exit`; the Engine is spawned again and `restarts += 1`. If the child exits before ever connecting, `spawn_exits` increments; after three times the UI stops spawning and reports `disconnected` / "waiting for an existing Engine instance to respond…".
- **Connect failure**: when the UI spawned the child, each failure increments `failed_connects`; at six, `kill_child()` ends the unhealthy child and starts over; failures back off 250 ms → 2 s.
- **Takeover**: the UI first tries `IpcClient::connect` on the existing pipe; on success it runs `hello → ui_boot → ui_snapshot` directly (`link_takes_over_an_engine_that_is_already_running`) and does not spawn another; no child handle exists, so no memory/CPU accounting.
- **On close**: after `ui_shutdown` the worker sets `shutdown_sent` and leaves the loop on disconnect; it waits up to 5 s (`EXIT_WAIT`) for the Engine process to exit; the launcher waits for the GUI. If the UI is force-killed the Engine exits by the idle rule in §3.2.
- **No orphan Engine**: a normal UI exit sends `ui_shutdown`; a crash/kill is covered by "no UI for 30 s and no projection session"; with an active session the Engine stays up for a new UI to take over (D5).

## 4. Windows Session Events (log-off / shutdown / suspend-resume)

The hidden-window hook from `dx-shell/src/winhook.rs` moved wholesale into `dx-core/src/session.rs` (`SessionEvent { QueryEndSession, EndSession, PowerSuspend, PowerResume }`, `session_event_from_message(msg, wparam)`, `SessionHook::spawn() -> (hook, Receiver<SessionEvent>)`, `post_message` / `find_hook_window_for_pid`); `dx-shell` keeps only a thin wrapper (`winhook.rs` shrinks from 358 lines to ~40).

- Engine: `spawn_session_watch()` runs the `dx-engine-session` thread, polling the channel every 250 ms and exiting once `shutdown_requested()`. `QueryEndSession` only logs; `EndSession` logs a warn and enters `begin_session_end()` (`PowerOff` → `GuiBackend::shutdown` → `begin_shutdown(1.2 s, "windows session ending")`); `PowerSuspend` / `PowerResume` log.
- UI: the same `SessionHook` feeds the UI state machine; `QueryEndSession` / `EndSession` / suspend / resume are logged to the UI log; `EndSession` triggers `begin_shutdown(PowerOff)` and sends `ui_shutdown { reason: power_off }` idempotently.
- Tests: `maps_session_messages` (message → event mapping), `hook_thread_starts_and_stops` (real hidden-window thread), `hook_window_forwards_end_session` (`post_message` delivery); `dx-engine/tests/pipe.rs::session_end_message_requests_engine_shutdown` posts `WM_ENDSESSION` via WIN32 `PostMessageW` to a real Engine process and confirms it exits within the 1.2 s grace with the log line.

## 5. Stale Pipes, Duplicate Instances and Abnormal Disconnects

- **Duplicate Engine**: mutex (`InstanceGuard`) + startup probe `engine_alive_on_pipe`; the probe sends no `hello` and never counts as a UI connection. `second_engine_binary_exits_quietly_when_another_serves_the_pipe` verifies the second Engine exits 0 and does not replace the original.
- **Stale named objects**: Windows named pipes leave nothing on disk; the name disappears when the last handle closes. "Clean up stale objects before first connect" therefore equals "probe at startup whether a live instance still serves the pipe": if yes exit, if no bind the name again.
- **Abnormal disconnect**: `partial_frame_and_abrupt_close_leave_the_engine_serving` sends half a frame, closes the handle abruptly, then connects a fresh client and completes the handshake — proving cleanup of the dead connection does not affect service; `call_after_client_close_fails_with_disconnected_error` checks the closed client's error; `dx-ipc` fails pending requests on disconnect.
- **Two UIs at once**: the UI single-instance gate (launcher mutex + activate existing window, `dx-shell::single::activate_existing`) is unchanged from Stage 5; `dx-app/tests/launcher.rs` tests still pass.

## 6. Logs and Diagnostics

### 6.1 Log lines

- Engine log prefix carries the process name and PID (`engine pid=…`), file `<data dir>/logs/engine.log` (rotating), mirrored into the 4000-line Engine ring buffer.
- Startup: `engine bootstrap (version …, pid …)`, `singleton mutex acquired: …`, `engine services ready (pid …, version …, started_at_ms …); data dir …`, `ui backend attached; ui exe …`, `engine ipc server listening on …`, `session watcher started (WM_ENDSESSION / power events)`; being stopped by the singleton or the probe logs `another Engine instance already owns this session; exiting` / `another Engine instance is already serving <pipe>; exiting without binding`.
- Shutdown: the `begin_shutdown` reason, `shutdown grace elapsed; cancelling remaining tasks` (forced cancel after timeout), and the exit summary `engine process exiting (pid …, version …, uptime_ms …, exit_reason: …)`.
- UI log (`dx-shell` `log_store`): "已连接引擎 v… (pid …)，协议 1.0", "引擎连接已断开：…", "引擎进程已退出（…），异常退出，准备重启", session events and `ui_shutdown` notes; surfaced in the UI log via `ui_logs`.

### 6.2 UI diagnostics data (`ui_snapshot.engine`)

`ui_boot` returns `UiBootReply { dark, close_action, geometry, lang, version, pid, started_at_ms }`; the UI caches it and composes `ui_snapshot.engine`:

| Field | Meaning |
| --- | --- |
| `state` / `detail` / `epoch` / `lang` | connection state machine (§2.2), human-readable detail, connection epoch (incremented per handshake so the frontend drops stale replies), language |
| `pid` | current Engine PID (`null` when disconnected) |
| `version` | Engine version (`ui_boot.version`) |
| `started_at_ms` | Engine process start time (Unix ms, `ui_boot.started_at_ms`) |
| `protocol` | negotiated protocol version (`1.0`) |
| `crashes` | non-zero exits (or kills) after the link had connected |
| `restarts` | re-spawns of the Engine after the link had connected |
| `last_exit` | status text of the last Engine exit (e.g. `exit code: 1 (0x00000001)`) |
| `mem_bytes` / `cpu_ms` / `active_processes` | only when the UI spawned the Engine and Job accounting is available: peak memory (bytes), user+kernel CPU ms, active processes in the job |

The settings page (`web/app.js` engine card) gains an "引擎进程" section showing status, process (`PID …, v…, protocol …`), start time (local), peak memory (MB), CPU time (s), restarts (crashes ×, restarts ×) and last exit.

### 6.3 Job Object accounting (`rust/dx-core/src/job.rs`)

- `JobAccounting::create()` creates an anonymous job **without `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`** (`job_is_created_without_kill_on_close` asserts the flag via `QueryInformationJobObject(JobObjectExtendedLimitInformation)`).
- After spawning the Engine child, the UI assigns it with `assign_pid(child.id())` (its children, e.g. ffmpeg/adb, join automatically); `query()` returns `JobStats { total_user_ms, total_kernel_ms, peak_memory_bytes, active_processes, … }`, refreshed into the UI cache every 2 s (`STATS_INTERVAL`). Closing the handle (`Drop`) only stops accounting and **never** terminates the Engine or any process.
- Error paths are clean: an unknown PID makes `assign_pid` return false (`assigning_an_unknown_process_fails_cleanly`). When taking over an existing Engine `job = None`, `mem_bytes/cpu_ms` are absent and the frontend omits those lines.

## 7. Tests and Verification

### 7.1 New tests

- `rust/dx-core/src/job.rs`: `job_is_created_without_kill_on_close`, `job_reports_the_assigned_process`, `assigning_an_unknown_process_fails_cleanly`.
- `rust/dx-core/src/session.rs`: `maps_session_messages`, `hook_thread_starts_and_stops`, `hook_window_forwards_end_session`.
- `rust/dx-engine/tests/pipe.rs` (13 total, 5 new):
  - `last_ui_disconnect_shuts_down_idle_engine_without_session`: after the only UI disconnects with no session, the real Engine process exits within the idle window and logs it;
  - `session_end_message_requests_engine_shutdown`: posting `WM_ENDSESSION` to the Engine's hook window drives the session-end exit path;
  - `second_engine_binary_exits_quietly_when_another_serves_the_pipe`: a second Engine exits 0 silently while the original keeps serving;
  - `partial_frame_and_abrupt_close_leave_the_engine_serving`: half a frame plus a hard disconnect does not disturb the server;
  - `shutdown_grace_cancels_stuck_tasks_and_records_exit_reason`: an exhausted grace cancels stuck tasks and records `exit_reason` in the exit log.
- `rust/dx-app/tests/link.rs` (3 tests, extended assertions): after takeover and crash-restart, `ui_snapshot.engine` reports the expected `protocol / started_at_ms / version / crashes / restarts / last_exit / mem_bytes` (the restart test really `taskkill`s the Engine child and asserts crash count ≥ 1, restart count ≥ 1 and Job peak memory > 0).

### 7.2 Mapping to the required scenarios

| Required scenario | Automated coverage (this stage) | Notes |
| --- | --- | --- |
| Kill Engine (crash recovery) | `link_restarts_the_engine_after_it_dies` | spawns the real `dx-engine.exe`, kills it, the link restarts and re-handshakes; asserts `crashes/restarts/last_exit/mem_bytes` |
| UI restart takeover | `link_takes_over_an_engine_that_is_already_running` | runs a real Engine first, then builds `EngineLink`; asserts the same PID and the new diagnostics fields |
| Engine not started / executable missing | `missing_engine_executable_reports_disconnected_status` and the on-demand spawn path | missing Engine → `disconnected` with a reason; normal path spawns through the link |
| Kill UI / two UIs at once | `session_end_message_requests_engine_shutdown`, `last_ui_disconnect_shuts_down_idle_engine_without_session`; existing launcher/single tests | Engine only sees the connection close and exits per D5; UI single-instance stays with the launcher |
| Shutdown / log-off simulation | `hook_window_forwards_end_session` (message path), `session_end_message_requests_engine_shutdown` (real Engine), `maps_session_messages` (suspend/resume mapping) | no real system log-off; a real `WM_ENDSESSION` is posted to the Engine's hook window |
| Abnormal pipe disconnect | `partial_frame_and_abrupt_close_leave_the_engine_serving`, `call_after_client_close_fails_with_disconnected_error` | service stays usable after half a frame and a killed connection |

> **Manual GUI note**: this environment cannot perform real desktop clicking or UAC interaction, so a purely manual "open the UI → kill a process → watch the UI hint" walkthrough was not executed by the agent; the table above covers the same paths with the real Engine binary, a real named pipe, real `taskkill`/`WM_ENDSESSION`, and asserts the displayed fields through `ui_snapshot.engine`. For a manual walkthrough, follow the three scenarios in [STAGE25_UI_BRIDGE.md](STAGE25_UI_BRIDGE.md) §7; the settings-page "引擎进程" card shows status, PID, start time, restart counts and last exit directly.

### 7.3 Gates (2026-12-24)

- `cargo test --offline --workspace` → exit 0 (all pass; every suite `test result: ok`).
- `cargo xtask check` (in `rust/`) → **PASS; 53 suites; 1666 passed; 0 failed; 6 ignored**.
- On the first `cargo xtask check`, one `dx_update` installer test failed transiently (57 passed / 1 failed / 4 ignored); `cargo test --offline -p dx-update` alone gave 58 passed / 4 ignored and the full `cargo xtask check` then passed. That test is timing-sensitive (file/process) and unrelated to this stage (no `dx-update` change here).
- Compile check: `cargo check --offline -p dx-core -p dx-shell -p dx-engine -p dx-app --tests` → exit 0.

## 8. Unchanged Parts and Deviations

- **Protocol version unchanged**: `dx-engine-protocol` stays 1.0; `UiBootReply` only gains `#[serde(default)] started_at_ms`, so an old peer deserialises it as 0 and the UI treats it as unknown (hides the start time).
- **No new request types**; the extra `ui_snapshot.engine` fields are appended inside an existing JSON object, read-only and default-safe for the frontend.
- **`dx-shell/src/winhook.rs` slimmed**: the hook implementation moved to `dx-core::session`, `dx-shell` keeps a thin wrapper with the same names so UI call sites did not change; `dx-core` adds `pub mod job` and `pub mod session` (both `#[cfg(windows)]`).
- **Engine mutex-before-probe order**: the mutex is taken before the pipe probe; if both race on the same pipe name the mutex loser exits immediately, and a mutex winner that still finds a live instance also exits (only possible with an abnormal leftover), guaranteeing at most one serving instance.
- **`UiShutdownReason::PowerOff` grace of 1.2 s** is empirical: below the Windows force-kill limit after `WM_ENDSESSION`; expired tasks are cancelled by the task table. Whether the wait is cut short in practice depends on machine load.
- **Known limits**: when the UI takes over an Engine it did not spawn, `mem_bytes/cpu_ms` are unavailable; if the UI is force-killed while a projection session is active, the Engine keeps running (per D5; the no-session auto-exit is tested).
- **Not released**: version remains 3.3.2; all changes are committed to `main`.

## 9. Left for Stage 8

- Stage 8 needs: independent xtask builds for the UI (`DroidExtend.exe`) and the Engine (`DroidExtend.Engine.exe`), `set-version`/`verify-version` covering both executables and the protocol version, `--version` output for both executables (app version + protocol version + build commit), startup handshake and update guidance on incompatibility, updater/installer stopping both processes and restarting, autostart task and existing arguments kept compatible, and the update flow after `dx-update` moves into the Engine. This stage already exposes version / start time / protocol / PID / exit reason in `ui_boot`, `ui_snapshot.engine` and the Engine log, giving Stage 8 the field base for version and update guidance.

## 10. Deliverables

- Code: `rust/dx-core/src/{job.rs,session.rs}` (new), `rust/dx-core/src/lib.rs`, `rust/dx-engine-protocol/src/responses.rs` (`UiBootReply.started_at_ms`), `rust/dx-engine/src/{engine.rs,main.rs,server.rs}`, `rust/dx-shell/src/{remote.rs,gui.rs,lib.rs,winhook.rs}`, `rust/dx-shell/web/app.js` (engine diagnostics card), `rust/dx-engine/tests/pipe.rs`, `rust/dx-app/tests/link.rs`.
- Docs: this file and [STAGE27_LIFECYCLE.md](STAGE27_LIFECYCLE.md); `UiBootReply` field sync in [ENGINE_PROTOCOL.md](ENGINE_PROTOCOL.md) / [ENGINE_PROTOCOL.en.md](ENGINE_PROTOCOL.en.md); README progress sentences gain the Stage 7 link; `开发日志.md` §91 and `CHANGELOG.en.md` §91.
- Verification evidence: §7 tests, gate output and the scenario mapping; per user request (m08109) the work stops after Stage 7 is committed and pushed — Stage 8 is not entered.
