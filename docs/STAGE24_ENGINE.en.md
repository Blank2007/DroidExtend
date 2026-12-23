# Stage 4: Engine process entry and service layer (dx-engine)

> Based on: "DroidExtend dual-process split and interface design stage tasks (revision v2)" §6; protocol baseline [ENGINE_PROTOCOL.md](ENGINE_PROTOCOL.md); transport [STAGE23_IPC.md](STAGE23_IPC.md). Chinese original: [STAGE24_ENGINE.md](STAGE24_ENGINE.md).

## 1. Scope and boundaries

- New crate `rust/dx-engine`: the Engine executable entry (`dx-engine.exe`), the Application Service layer, IPC Server + service integration, Ready/Shutdown states, unit and integration tests.
- Dependencies: `dx-core`, `dx-device`, `dx-display`, `dx-session`, `dx-update`, `dx-engine-protocol`, `dx-ipc`, `serde_json`; it does **not** depend on `dx-shell`, `wry`, `tao`, WebView or any window/tray component (verify with `cargo tree -p dx-engine`).
- State at the end of stage 4: all 32 protocol requests have handlers in the Engine; flows whose business crate already exposes a service interface return real data/tasks, while flows still orchestrated by the UI process `gui.rs` (session start/stop, APK/USB driver install, display fix, two diagnostics) return the structured `resource` error `not_migrated(op)` instead of fabricating results; switching the UI to IPC calls is stage 5.
- Inside the workspace the binary is `dx-engine.exe` (`[[bin]] name = "dx-engine"`); the task sheet's `DroidExtend.Engine.exe` product name is applied when packaging and spawning the Engine in stage 5, stage 4 does not change the installer contents.

## 2. Module layout

| File | Contents |
| --- | --- |
| `src/lib.rs` | crate docs, `VERSION`, module declarations and re-exports |
| `src/engine.rs` | `Engine`: composes Core and the Services; `new(PathResolver)`, `snapshot()`, `handle(&Request)`, `mark_ready()`; Draining orchestration for `engine_shutdown` |
| `src/server.rs` | `EngineServerConfig`, `EngineServer`: bind/accept, per-connection request loop, hello orchestration, event writer thread (monotonic seq) |
| `src/main.rs` | `dx-engine` entry: argument parsing, logging, single instance, startup failure diagnostics, exit |
| `src/instance.rs` | `InstanceGuard`: per-user single-instance mutex (`Local\DroidExtend.Engine.<suffix>`, `DX_INSTANCE_SUFFIX` isolates tests) |
| `src/services/mod.rs` | `Core` (shared paths/events/logs/tasks/lifecycle/rev), `not_migrated(op)` |
| `src/services/settings.rs` | `SettingsService`: dx-core settings exposed as snapshot/update/reset |
| `src/services/devices.rs` | `DeviceService`: cached device list, refresh, diagnose task, APK/USB driver install entry points |
| `src/services/display.rs` | `DisplayService`: virtual display state, attach/detach, VDD enable/disable, install/uninstall tasks, orphan cleanup |
| `src/services/projection.rs` | `ProjectionService`: session state and start/stop (currently not-migrated placeholders) |
| `src/services/update.rs` | `UpdateService`: update check and install task (dx-update) |
| `src/services/announcements.rs` | `AnnouncementService`: check and mark-read (dx-update `announce`) |
| `src/events.rs` | `EventHub`/`Subscription`: in-engine event broadcast, `next_event(timeout, cancel)` |
| `src/tasks.rs` | `TaskTable`/`TaskHandle`: bounded task table, cancel, prompt answer (`offer_answer`), `drain`/`cancel_all` |
| `src/logs.rs` | `LogStore`: 4000-line ring buffer, `LogsGet` paging |
| `src/limits.rs` | Engine-side limit constants and validation |
| `src/tests.rs` | 15 unit tests (Engine level, no pipe) |
| `tests/pipe.rs` | 8 real named-pipe integration tests (including the `dx-engine` binary end to end) |

## 3. Startup order and lifecycle

`main.rs` follows the task sheet's order:

1. Parse arguments (`--pipe <name>` / `--pipe=<name>`, `--data-dir <path>` / `--data-dir=<path>`, `-V/--version`, `-h/--help`; unknown flags or missing values → usage error exit 2).
2. Open logging: `Logger::open(log_path, "engine pid=<pid>", …)`; log lines always carry process name and PID.
3. Single instance: `InstanceGuard::acquire()`; when an instance already exists, log and exit 0 (the later process yields and does not take the pipe).
4. Build `Engine` (initialize services; install a panic hook that writes panics to the engine log).
5. Bind `EngineServer` (`--pipe` overrides the pipe name); binding failures write the log and the `engine-startup-error.txt` sidecar file, then exit 1 — never silently.
6. Log `listening on <pipe>` → `Engine::mark_ready()` (set `Ready`, emit the first `engine_state` event, write `engine ready (version …, pid …)`) → block in `server.run()`.
7. After `EngineShutdown`, set `Draining`, wait for in-flight tasks in a background thread (`grace_ms`, 0 → default 3 s, cap 30 s) → on timeout `cancel_all()` and wait 2 s more → `Stopping` → `Stopped` → `core.request_shutdown()`; if `run()` returns within 5 s the process exits 0.

Lifecycle: `Starting → Ready → Draining → Stopping → Stopped`; every transition publishes an `engine_state` event and logs.

## 4. Service layer

| Service | Wraps | Requests handled |
| --- | --- | --- |
| `SettingsService` | dx-core `settings` | `settings_get` / `settings_update` / `settings_reset` (unknown keys rejected without writing; `engine_shutdown` etc. never touch `settings.json`) |
| `DeviceService` | `dx_device` + adb | `device_list` (cache), `device_refresh` (real adb), `device_diagnose` (task), `device_install_apk`/`device_install_usb_driver` (not migrated) |
| `DisplayService` | `dx_display` + VDD | `display_attach`/`detach` (reads current settings), `display_vdd_on`/`display_vdd_off`, `display_install`/`display_uninstall` (tasks), `display_cleanup_orphans`, `display_fix` (not migrated) |
| `ProjectionService` | session state of `dx_session`/`dx_media`/`dx_input` | `session_state` (real state); `session_start`/`session_stop` (not migrated) |
| `UpdateService` | `dx_update` | `update_check` (real check), `update_install` (task) |
| `AnnouncementService` | `dx_update::announce` | `announcements_check`, `announcements_read` (read state persisted via the settings/state file) |
| `EngineStatusService` | `Core` (merged) | `engine_status`, `snapshot`, `hello`, `logs_get`, `cancel`, `task_answer` |

Conventions: handlers synchronously return `Result<ResponseData, ProtocolError>`; argument/state errors map to protocol error codes; long tasks go through `TaskTable::spawn` and return `TaskAccepted { task_id }`, publishing `task_update` on completion.

## 5. Request mapping (32 requests)

- Really implemented (25): `hello`, `snapshot`, `engine_status`, `engine_shutdown`, `cancel`, `settings_get`, `settings_update`, `settings_reset`, `device_list`, `device_refresh`, `device_diagnose`, `display_attach`, `display_detach`, `display_vdd_on`, `display_vdd_off`, `display_install`, `display_uninstall`, `display_cleanup_orphans`, `update_check`, `update_install`, `session_state`, `announcements_check`, `announcements_read`, `logs_get`, `task_answer`.
- Not migrated (7, return `ErrorCode::Resource` with message `not_migrated(<op>)`): `device_install_apk`, `device_install_usb_driver`, `display_fix`, `session_start`, `session_stop`, `diagnostic_linkspeed`, `diagnostic_cursor_check`. Stage 5 moves those flows from `gui.rs` into the services and replaces them one by one.
- `hello`: `check_peer_version` validates major compatibility and window; negotiated capabilities are the intersection of both sides; repeated `EngineShutdown` is idempotent and returns `Done`.

## 6. IPC Server rules

- Each connection runs one request thread and one event writer thread; events come from an `EventHub` subscription with `Envelope::event(seq, &event)` where `seq` starts at 1 and increases.
- Handshake: the first request must be `hello`, otherwise reply `invalid_argument` and disconnect; a duplicate `hello` on the same connection is rejected and disconnects; an incompatible version gets a `version_incompatible` response followed by disconnect (client reconnects/upgrades).
- Lifecycle gate: while `Draining`/`Stopping`/`Stopped`, new requests (except `engine_shutdown`) receive `busy`; after replying to `engine_shutdown` the connection is closed.
- `run()` polls `accept` every 100 ms and joins connection threads on exit; connection threads exit within 100 ms after the Engine closes or `server.shutdown()` is called.

## 7. Tasks, events and logs

- `TaskTable` is bounded; `TaskHandle` supports `cancel()` (`CancelOutcome`) and `offer_answer(choice)` (`task_answer`); `task_update` events carry task state changes.
- `LogStore` is a 4000-line ring; writing a log line also publishes a `logs` event (clients batch/coalesce reads). Logs are also persisted to `DroidExtend.log` in the data directory.
- Snapshots carry `rev` (incremented only on real changes); `snapshot` returns the settings/devices/display/session/update/announcements/ask/engine sections at once.

## 8. Tests

- Unit tests (`src/tests.rs`, 15): Starting/Ready lifecycle and events, hello negotiation and incompatible version, snapshot sections, settings get/update/reset, unknown keys rejected without disk writes, empty device list, `session_start` returns the not-migrated error, `logs_get`, cancelling an unknown task, idempotent shutdown reaching Stopped; `instance.rs` adds 2 unit tests (second instance, mutex name).
- `main.rs` unit tests (6): argument parsing (help/version/both `--pipe` forms/`--data-dir`/unknown flags and missing values), log prefix, default overrides, data-dir override.
- Real named-pipe integration tests (`tests/pipe.rs`, 8):
  1. `handshake_snapshot_and_settings_roundtrip_over_pipe` — hello → snapshot → settings update persisted → engine_status;
  2. `events_are_pushed_to_a_connected_client_with_monotonic_seq` — event push, monotonic seq, `engine_state(Ready)` received;
  3. `first_request_must_be_hello` — non-hello first request rejected and disconnected;
  4. `duplicate_hello_is_rejected` — duplicate hello rejected and disconnected;
  5. `incompatible_protocol_major_is_rejected_and_disconnects` — incompatible error code and disconnect;
  6. `draining_engine_rejects_new_requests_with_busy` — new requests receive `busy` while Draining;
  7. `call_after_client_close_fails_with_disconnected_error` — calls on a closed client return `Disconnected`;
  8. `engine_binary_starts_handshakes_and_exits_on_shutdown` — real `dx-engine.exe` child: starts with `--pipe`/`--data-dir` → handshake (pid equals the child) → `logs_get` contains `engine ready` → exits 0 after `engine_shutdown` → data-dir log contains `engine pid=` and `engine ready`.
- Acceptance: `cargo test -p dx-engine` green (15 + 6 + 8 + 1 doctest, 0 failed); `cargo clippy -p dx-engine --all-targets --offline -- -D warnings` passes; `cargo fmt --all -- --check` passes; `cargo test --offline --workspace` green; `cargo run -p xtask -- verify-version` → `PASS (3.3.2, versionCode 86, 27 literals checked)` (the new workspace member changed the literal count from 26 to 27 and the fixture assertion was updated).
- Test environment: Engine initialization reads the host's real display state (not asserted); pipe tests all use unique names `\\.\pipe\DroidExtend.EngineTest.<pid>.<tag>.<serial>` and temporary data directories, isolate the single-instance mutex via `DX_INSTANCE_SUFFIX`, and clean up afterwards.

## 9. Deviations and leftovers

- Binary name: `dx-engine.exe` inside the workspace; it becomes `DroidExtend.Engine.exe` when packaged in stage 5.
- The 7 unmigrated request kinds return `not_migrated` at the service boundary; read-only queries such as `session_state` work, but starting a stream still happens in the UI process until stage 5 switches over.
- `cancel` with a `RequestId` target currently returns `NotFound` (requests are handled synchronously per connection, so there is no other in-flight request to cancel); the `TaskId` target works for real.
- The single-instance mutex lives in the per-user `Local\` namespace; visibility across sessions/users will be re-evaluated with stage 7/9 installation and launch changes.

## 10. Interfaces for stage 5

- The UI connects with `IpcClient::connect` + `hello` + `snapshot`, runs the event loop on `next_event`, and after a disconnect calls `reconnect()` and redoes handshake and snapshot.
- Spawn the Engine: `dx-engine.exe --pipe <default_pipe_name()> --data-dir <data dir>` (or default paths); a successful `hello` means Ready; on exit send `engine_shutdown { grace_ms, reason }` and wait for the process to exit.
- Stage 5 must move session start/stop, APK/driver install, display fix and the two diagnostics from `gui.rs` into the matching services and replace the `not_migrated` branches.
