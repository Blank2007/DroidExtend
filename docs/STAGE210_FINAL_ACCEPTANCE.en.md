# Stage 10: Final Acceptance and Delivery Report

> Basis: *DroidExtend Dual-Process Split and Interface Design Stage Tasks (Revision v2)* §12 (Stage 10 final acceptance), §13 (per-stage delivery and acceptance template), §15 (final delivery report, 20 items); Chinese version [STAGE210_FINAL_ACCEPTANCE.md](STAGE210_FINAL_ACCEPTANCE.md).
> Process reports: [Stage 0 audit](STAGE20_DUAL_PROCESS_AUDIT.en.md), [Stage 1 architecture](STAGE21_ARCHITECTURE.en.md), [Stage 3 IPC](STAGE23_IPC.en.md), [Stage 4 Engine](STAGE24_ENGINE.en.md), [Stage 5 UI bridge](STAGE25_UI_BRIDGE.en.md), [Stage 6 video channel](STAGE26_VIDEO_CHANNEL.en.md), [Stage 7 lifecycle](STAGE27_LIFECYCLE.en.md), [Stage 8 build & update](STAGE28_BUILD_UPDATE.en.md), [Stage 9 performance](STAGE29_PERFORMANCE.en.md); protocol document [ENGINE_PROTOCOL.en.md](ENGINE_PROTOCOL.en.md).
> Acceptance commit: the Stage 10 documentation commit on `main` (code baseline is Stage 9's `098e488`; this stage only commits documents and a comment-indentation fix in `dx-engine/src/tests.rs`, and rebuilds the untracked `dist/`). The app version stays **3.3.2**; nothing was released (user instruction: do not publish when done). Real-device addendum (evening of 2026-12-25, connected phone, same `dist/` build `8a321c4`) is in §8.6; data archived under `docs/bench/stage10/`.

## 0. Summary

- **Verdict: pass (with 2 known gaps).** All four categories of task v2 §12 — architecture, functionality, stability, engineering — were checked item by item and pass; the only item not executed in this session is the visual install/upgrade/rollback drill that needs administrator UAC (script paths are covered by `dx-update` e2e and `xtask` packaging tests, see §10), which is not a code defect. Two dedicated diagnostic requests at the protocol layer (`diagnostic_linkspeed`, `diagnostic_cursor_check`) still return `not_migrated` in the Engine (`rust/dx-engine/src/engine.rs:554-555`), but the same UI features (bridge acts `linkspeed`/`cursorCheck`) are implemented in `app.rs` and work; see §4.3 and §10.
- **Architecture**: the UI (`DroidExtend.exe`) and Engine (`DroidExtend.Engine.exe`) are separate processes; `cargo tree` proves the `dx-shell`/`dx-app` dependency trees contain no `dx-session`/`dx-update`/`dx-device`/`dx-display`/`dx-media`/`dx-input`/`dx-protocol`/`dx-engine`, and the `dx-engine` tree contains no `dx-shell`/`tao`/`wry`/`webview2`; `dx-engine-protocol` is the single shared business protocol (39 requests / 17 response payloads / 11 events / 11 error codes, protocol 1.0), `dx-protocol` carries no UI↔Engine messages, and `dx-ipc` depends only on the protocol crate.
- **Functionality**: device management, virtual display, capture/encode/transport, input, Session, logs, settings, update repair, announcements, tray/notifications, autostart, single instance and the two-exe installer are all preserved; the Stage 9 lifecycle drill measured: kill Engine → UI respawns a new Engine in 1.89 s and resumes projection in 4.55 s; kill UI → Engine survives, new UI takes over in 0.64 s; partial-frame disconnect recovers in 0.33 s; `connectloop` 5/5; idle exit 0.80 s.
- **Real-device test (evening of 2026-12-25, phone `24091RPADC · d1de99c4`, mirror mode, non-admin)**: driven through the real Engine pipe `ui_act`; auto-start streamed in 3,133 ms (`h264_nvenc · VBR · mirror 2560x1600@60`), stop 272 ms, `linkspeed` 174.8 Mbps (USB 2.0 High-Speed, suggested cap 131 Mbps), `diagnose` 2,306 ms, `cursorCheck` 255 ms produced a report zip, a second `start` resumed projection in 4,307 ms, and closing the window (`close_action=quit`) exited both UI and Engine in 786 ms; `session_running` was truthful throughout; data under `docs/bench/stage10/` (§8.6).
- **Stability**: Engine single-instance mutex + per-session `InstanceGuard`; UI disconnect without a session exits after 400 ms, with a session after a 30 s grace, and only the last UI connection starts the clock (Stage 9 fix); requests fail or reconnect on link loss; IPC event queues are bounded (256/2048), pending 64, connections 2 — nothing grows without bound; no resource leak (5 connect/disconnect cycles: stopped working set −1.18 MB, threads +6, handles −214).
- **Engineering**: `cargo fmt --all -- --check`, `cargo clippy --offline --workspace --all-targets -- -D warnings`, `cargo test --offline --workspace` (**53 suites; 1675 passed; 0 failed; 6 ignored**), `cargo xtask verify-version` (PASS, 3.3.2, versionCode 86, **38 literals**), `cargo xtask check` (PASS), `cargo xtask build all` (exit 0, APK/UI/Engine/installer) all pass; no new third-party dependencies (`Cargo.lock` only adds the three workspace packages `dx-engine`, `dx-engine-protocol`, `dx-ipc`); no async runtime, no full `windows` crate; no video frames over IPC.
- **Size and resources**: single process 5,780,992 B → dual process 3,077,632 + 6,123,520 = **9,201,152 B** (+59.2%); installer 28,364,474 → **28,885,449 B** (+1.84%); APK unchanged at 162,083 B. Same-condition `idle`: working set 363.10 → **364.19 MB** (+0.3%), CPU 0.164% → **0.126%**, startup 147 → 1413 ms (the UI starts the Engine and completes the `hello` handshake before creating the window — the design since Stage 5). Same-condition `streaming`: CPU 0.303% → **0.301%**, threads 329 → 333.5, handles 4568 → 4475.
- **Permission model**: D2 Option B is used (UI stays elevated, Engine inherits its token; Option A was not adopted, so there is no Option A verification item); pipe DACL is the current user SID only + `PIPE_REJECT_REMOTE_CLIENTS` + bidirectional PID/TokenSID check, see §13.
- **Not completed**: the real UAC visual install/upgrade/rollback drill (needs an interactive elevated desktop); the protocol-layer `diagnostic_linkspeed`/`diagnostic_cursor_check` remain `not_migrated` (UI features work through `ui_act`, see §4.3 and §10); UI redesign / WinUI 3 evaluation stays in a separate project per the task book (§14).

## 1. Goal and Scope

- Goal: final acceptance of the Stage 0–9 split per task v2 §12, and a complete final delivery report per §15 (20 items), recording build/test commands and raw results, open items, rollback commits and next steps per §13.
- Scope: code, scripts, documents and benchmark data on `main`; no business behaviour changes, no version bump, no release. This stage only: formatted a comment indent (`cargo fmt` on the Stage 9 test), rebuilt `dist/` from the final sources, added this report and its English version, and synced README (zh/en) plus the dev log / CHANGELOG.en.
- Out of scope: UI redesign, WinUI 3 evaluation (explicitly a separate project in task v2); a real release (user instruction: do not publish).

## 2. Pre-Split Architecture and Problems (item 1)

The Stage 0 audit targeted `main @ 35c50ca` (v3.3.2, single process). Key points match [STAGE20_DUAL_PROCESS_AUDIT.en.md](STAGE20_DUAL_PROCESS_AUDIT.en.md) §2–§4:

- **One process did everything**: `DroidExtend.exe` (5,780,992 B) combined the WebView2 UI (`dx-shell`: tao/wry/tray/single instance/close state machine) with all business orchestration (`rust/dx-app/src/cli/gui.rs`, 5,592 lines, calling `dx-device` 12 ways, `dx-display`, `dx-session`, `dx-media`, `dx-input`, `dx-update` (31 references), `dx-protocol`). `dx-shell`'s `Cargo.toml` even declared unused `dx-session`/`dx-update` dependencies.
- **Large crash blast radius**: a WebView/UI crash took down the projection session, capture threads and virtual-display orchestration together.
- **UI thread mixed with blocking flows**: the window event loop hosted async `begin_start`, `stop_blocking`, update download/verification, VDD install and adb operations; blocking calls had to be worked around with event pumps and threads (architectural debt before Stage 5).
- **No independent build/update**: one exe in the installer; the update installer replaced the running program; no separately upgradable, rollback-able Engine artifact.
- **Untestable boundary**: all business calls were direct function calls inside `gui.rs`; no versioned protocol, no replaceable transport, no independent Engine test entry point.
- **Privilege status quo**: `dx-app` self-elevated via `ShellExecuteW "runas"` (`dx-app/src/win.rs`, now `ensure_elevated` in `dx-core/src/win.rs`); all business ran with the administrator token; tray balloons used the Explorer-token `notify` hidden subcommand.
- **Video channel facts** (Stage 0 corrected the v2 description): on the native path `DroidCapture.exe` does capture/encode (process tree: `DroidExtend`, `DroidCapture`, `conhost`, `msedgewebview2`); FFmpeg is the software-encode/fallback path; the UI has no live preview, only status and metrics.
- **External dependencies**: ADB, FFmpeg, `DroidCapture.exe`, VDD/PNP tools, PowerShell, installer; single-instance named object `Local\DroidExtend.SingleInstance`; autostart task `DroidExtend.exe gui --minimized --stream`.

## 3. Post-Split Architecture (items 2, 3, 4)

### 3.1 Architecture diagram (item 2)

```text
                 +---------------------------------- DroidExtend.exe (UI, dx-app, admin / self-elevates)
                 |  tao window + wry WebView2 (frontend app.js unchanged)
                 |  dx-shell: window/tray/single instance/close state machine/Bridge remoting/EngineLink supervision & reconnect
                 |  dx-app: CLI forwarding (--version local), notify helper, startup entry
                 +----------------------------+---------------------------+
                                              |  Named Pipe
                                              |  \\.\pipe\DroidExtend.Engine.<SID>
                                              |  frame = u32 LE length + UTF-8 JSON
                                              v
                 +---------------------------------- DroidExtend.Engine.exe (Engine, dx-engine, inherits UI token)
                 |  dx-engine: lifecycle (Starting→Ready→Draining→Stopping→Stopped)
                 |    EngineServer(IPC) + EventHub(TaskTable/LogStore/Subscription)
                 |    services: Settings / Device / Display / Projection / Update / Announcements / EngineStatus
                 |    app.rs: original GuiBackend business implementation (moved as-is)
                 +----+-----------+-----------+-----------+-----------+---------+
                      |           |           |           |           |         |
                 dx-device   dx-display  dx-session  dx-media   dx-input   dx-update
                   (adb)       (VDD)     (orchestration/TCP) (capture/encode) (touch injection) (update/announcements)
                      |           |           |           |           |
                 adb.exe / adb server   VDD/nefcon   DroidCapture.exe / ffmpeg   adb reverse tcp:27183
                      |           |           |           |
                 Android phone (APK)  USB cable (video/control frames over the existing TCP channel, never over IPC)
```

`dx-engine-protocol` (pure types, no I/O) and `dx-ipc` (transport, no business crates) sit on the protocol/transport boundary between the two processes; `dx-protocol` still carries only the PC↔Android wire protocol and is not mixed in.

### 3.2 Responsibility boundary (item 3)

| Capability | UI process (`dx-app` + `dx-shell`) | Engine process (`dx-engine` + business crates) |
| --- | --- | --- |
| Window, WebView2, frontend page, tray, single instance, close state machine | Owns | Not involved (no `tao`/`wry`/window dependencies) |
| Bridge commands (the former `act`/`snapshot`/`logs` etc.) | Window events forwarded via `ui_act`/`ui_event`/`ui_geometry`/`ui_boot`; decodes replies, renders, theme/close actions | Implements business requests (`engine.rs` dispatch) and bridge acts (`app.rs::dispatch_act`); the two dedicated protocol requests `diagnostic_linkspeed`/`diagnostic_cursor_check` still return `not_migrated`, while the matching UI features are implemented via `ui_act` acts `linkspeed`/`cursorCheck` (`app.rs:4576-4577`) |
| Device management (adb/reverse/APK/USB driver/diagnostics) | Display and request only | Owns |
| Virtual display (VDD install/attach/fix/cleanup) | Display and request only | Owns |
| Capture, encoding, video transport (native/FFmpeg) | Not involved | Owns (session lives in the Engine, D7) |
| Input injection (touch/keyboard/mouse) | Not involved | Owns |
| Session orchestration and lifecycle | Only forwards start/stop, watches `engine` state | Owns; 30 s grace when the UI exits with a session |
| Settings read/write (`settings.json`) | Via `settings_*` requests | **Sole writer** (D4) |
| Update/announcements (check, download, verify, install script, read state) | Forward and display only | Owns (D6) |
| Logs and monitoring | `ui_logs` / `logs` event display | `LogStore` (4000-line ring) + log events |
| Administrator privilege | UI self-elevates (`ensure_elevated`) | Started by the UI via `CreateProcess`, inherits the same administrator token (D2 Option B) |
| Notifications | GUI notifications via the Explorer-token `notify` subcommand / tray balloon | Engine decides notification content, delivers via `ui` event or `notify` action to the UI |

### 3.3 Crate ownership and dependency relations (item 4)

Measured with `cargo tree --offline -p <crate> --edges normal` (2026-12-25, `rust/`):

| crate | Owner / responsibility | In-repo crates in its dependency tree | Prohibition check |
| --- | --- | --- | --- |
| `dx-engine-protocol` | Shared protocol (the single UI↔Engine business protocol) | None (only `serde`, `serde_json`) | No business crates/IPC/window dependency |
| `dx-ipc` | Transport (named pipe, framing, pending, event queues, reconnect) | `dx-engine-protocol` | No business crates |
| `dx-engine` | Engine entry, service layer, `EngineServer`, `app.rs` (former GUI business) | `dx-core`, `dx-device`, `dx-display`, `dx-input`, `dx-media`, `dx-protocol`, `dx-session`, `dx-update`, `dx-engine-protocol`, `dx-ipc` | Tree contains **no** `dx-shell`/`tao`/`wry`/`webview2` |
| `dx-shell` | UI shell: window/tray/single instance/close state machine/Bridge remoting + Engine supervision | `dx-core`, `dx-engine-protocol`, `dx-ipc` (plus `serde_json`, `tao`, `wry`) | Tree contains **no** `dx-session`/`dx-update`/`dx-device`/`dx-display`/`dx-media`/`dx-input`/`dx-protocol`/`dx-engine` |
| `dx-app` | UI process entry and CLI | `dx-app`, `dx-core`, `dx-engine-protocol`, `dx-ipc`, `dx-shell` | Same as above; business CLI subcommands are forwarded to the Engine (`dx-app/tests/launcher.rs::forwards_commands_verbatim_to_the_engine`) |
| `dx-core` / `dx-device` / `dx-display` / `dx-media` / `dx-input` / `dx-session` / `dx-update` / `dx-protocol` | Engine-internal business/base crates | Original dependencies | Stay modular, not separate processes; `dx-core` provides pure types (`VERSION`, `STAGE`, i18n, `NotifyKind`, clock) and shared Engine/UI basics (`job`, `session` hooks, `win`) |
| `xtask` | Build/version/release entry | `dx-core`, `serde_json` | — |

- No dependency tree contains `tokio`, `async-std`, `futures` or `smol` (the `trees-*.txt` scripts scan each tree), matching the "no async runtime" constraint.
- Workspace members grew from 11 to **14** (added `dx-engine-protocol`, `dx-ipc`, `dx-engine`).
- Layering: UI → `dx-ipc`(client) → `dx-engine-protocol`; Engine → `dx-ipc`(server) → `dx-engine-protocol`; business crates are unaware of IPC and UI.

## 4. Protocol and Transport (items 5, 6, 7, 8)

### 4.1 Full `dx-engine-protocol` interface directory (item 5)

Files (`rust/dx-engine-protocol/`): `src/lib.rs`, `version.rs`, `capabilities.rs`, `envelope.rs`, `error.rs`, `requests.rs`, `responses.rs`, `events.rs`, `dto.rs`, `tests/wire.rs`. The crate has no I/O and no business dependency (only `serde`, `serde_json`), `unsafe_code = "deny"`.

- **Version**: `PROTOCOL_MAJOR=1`, `PROTOCOL_MINOR=0`, `SUPPORTED_MIN_MINOR=0`, `SUPPORTED_MAX_MINOR=0`; `SUPPORT_WINDOW = 1.0–1.0`; the supported window is authoritative and `minor` is backward-compatible within the same major (`classify` returns compatible / upgrade advice).
- **Envelope** `Envelope`: `protocol_version{major,minor}`, `request_id` (non-zero for requests/responses, 0 for events), `kind` (`request`/`response`/`event`), `task_id` (1–64 B), `seq` (events only, monotonically increasing from 1), `timestamp` (Unix ms), `idempotency_key` (write requests only, 1–128 B), `payload` (request `{method, params}`, response exactly one of `{data|error}`, event `{event, ...}`). `validate()` checks field combinations, `decode()` validates then parses by kind; `serde` tolerates unknown fields and future enum values; `Envelope::event(seq, …)` rejects `seq == 0`.
- **Capability negotiation** `Feature` 11 items: `device_management`, `display_management`, `projection`, `input_control`, `settings`, `announcements`, `updates`, `diagnostics`, `logs`, `task_control`, `prompts` (unknown names degrade to `unknown`; `Capabilities` intersection/union filter unknown).
- **Request directory (39: 32 business requests + 7 UI compatibility bridge requests)**:

| # | method | parameters (summary) | success payload |
| --- | --- | --- | --- |
| 1 | `hello` | `HelloRequest{client, capabilities, protocol_version}` | `hello` |
| 2 | `snapshot` | — | `snapshot` (with rev) |
| 3 | `engine_status` | — | `engine_status` |
| 4 | `engine_shutdown` | `{reason, grace_ms}` | `done` |
| 5 | `cancel` | `{target: request id / task id}` | `cancel` |
| 6 | `settings_get` | — | `settings` |
| 7 | `settings_update` | `{changes}` | `settings` |
| 8 | `settings_reset` | — | `settings` |
| 9 | `device_list` | — | `device_list` |
| 10 | `device_refresh` | — | `device_list` |
| 11 | `device_diagnose` | `{serial?}` | `task_accepted` |
| 12 | `device_install_apk` | `{serial?, force}` | `task_accepted` |
| 13 | `device_install_usb_driver` | — | `task_accepted` |
| 14 | `display_attach` | `{width, height, refresh_hz}` | `display` |
| 15 | `display_detach` | `{display_id?}` | `display` |
| 16 | `display_vdd_on` | — | `display` |
| 17 | `display_vdd_off` | — | `display` |
| 18 | `display_install` | — | `task_accepted` |
| 19 | `display_uninstall` | — | `task_accepted` |
| 20 | `display_cleanup_orphans` | — | `done` |
| 21 | `display_fix` | — | `task_accepted` |
| 22 | `session_start` | `{serial?, restart}` | `session` |
| 23 | `session_stop` | — | `session` |
| 24 | `session_state` | — | `session` |
| 25 | `update_check` | — | `update` |
| 26 | `update_install` | `{version?}` | `task_accepted` |
| 27 | `announcements_check` | — | `announcements` |
| 28 | `announcements_read` | `{ids}` | `announcements` |
| 29 | `task_answer` | `{task_id, prompt_id, choice}` | `done` |
| 30 | `diagnostic_linkspeed` | `{serial?}` | `diagnostic` |
| 31 | `diagnostic_cursor_check` | — | `diagnostic` |
| 32 | `logs_get` | `{limit?, before_ms?}` | `logs` |
| 33 | `ui_snapshot` | — | `ui` (original `snapshot` payload as-is) |
| 34 | `ui_logs` | `{since}` | `ui` |
| 35 | `ui_act` | `{name, payload}` | `ui` (`UiReply{value}` = original frontend Bridge reply) |
| 36 | `ui_event` | `{event, payload}` | `done` |
| 37 | `ui_geometry` | `{geometry}` | `done` |
| 38 | `ui_boot` | — | `ui_boot` |
| 39 | `ui_shutdown` | `{reason: quit / power_off}` | `done` |

- **Response directory (17 success payload types + error)**: `hello`, `snapshot`, `engine_status`, `done`, `task_accepted`, `cancel`, `settings`, `device_list`, `display`, `session`, `update`, `announcements`, `task`, `logs`, `diagnostic`, `ui`, `ui_boot`; success and error are mutually exclusive via `data`/`error` validation.
- **Core DTOs**: `EngineInfo{version,pid,started_at_ms}`, `EngineLifecycle{starting,ready,draining,stopping,stopped,unknown}`, `EngineStatus{lifecycle,info,snapshot_rev,capabilities,active_tasks,session_running}`, `ClientInfo{name,version,pid}`, `HelloAck{engine,protocol,capabilities,snapshot_rev}`, `DeviceState{connected,offline,unauthorized,connecting,unknown}`, `SessionState`, `DisplayState`, `UpdateState`, `AnnouncementsState`, `AskState`, `LogsPage`, `TaskState`, etc. (full definitions in [ENGINE_PROTOCOL.en.md](ENGINE_PROTOCOL.en.md) §8).

### 4.2 `dx-ipc` implementation notes (item 6)

- **Pipe**: `\\.\pipe\DroidExtend.Engine.<current user SID>` (tests/parallel instances may add a suffix, driven by `DX_INSTANCE_SUFFIX`); `FILE_FLAG_FIRST_PIPE_INSTANCE` prevents two Engines from claiming the same name.
- **Security**: SD grants full access to the current user SID only (`create_security_descriptor`), `PIPE_REJECT_REMOTE_CLIENTS`; after connect **both** sides verify the peer PID's token SID via `GetNamedPipeClientProcessId/ServerProcessId` + `OpenProcessToken` + `GetTokenInformation(TokenUser)` (`query_peer`/`server_peer`/`client_peer`) and reject a mismatch.
- **Frame format**: 4-byte little-endian length + UTF-8 JSON `Envelope`; default frame limit **8 MiB**; oversized frames disconnect; partial frames are buffered until complete or closed.
- **Limits and queues** (`limits.rs`): `max_pending_requests=64`, `max_event_queue=256` (hard cap 2048), `max_connections=2` (1 UI + 1 diagnostic), `max_inbound_requests=64`, `request_timeout=30 s`, `connect_timeout=3 s`; writer applies backpressure, reader demultiplexes.
- **Multiplexing**: `PendingTable` matches responses by `request_id`; timed-out/cancelled waiters are removed (late responses count as unmatched and are dropped); `Connection` supports cancellation and `close()`.
- **Event delivery**: `EventQueue` is per-subscriber and bounded; `must_deliver` applies backpressure (never dropped), `coalesce(key)` merges (`metrics`, `task_progress`, `logs`), `droppable` may drop; dropped counts ride on the next `logs` batch's `dropped` field; `seq` is strictly increasing per connection; after reconnect the UI rebuilds state from `snapshot` (with rev) rather than replaying events.
- **Client**: `IpcClient` (multiplexing, background reader, request timeout, cancel, `reconnect` with retry/backoff); `IpcServer`/`Connection`/`InboundRequest` for the Engine; connection-level errors (peer crash, pipe closed) fail all pending requests with `disconnected`.
- **Tests** (`rust/dx-ipc/tests/pipe.rs`, real named pipes): `snapshot_round_trip_and_peer_identity` (peer PID/SID identity assertions), `fragmented_frames_are_reassembled_and_answered`, `concurrent_requests_are_matched_to_their_waiters`, `timed_out_request_is_removed_and_late_response_is_unmatched`, `oversized_frame_disconnects_the_connection`, `events_are_coalesced_and_must_deliver_events_are_kept_in_order`, `must_deliver_events_apply_backpressure_instead_of_dropping`, `max_connections_are_enforced_and_freed_when_a_connection_closes`, `missing_server_times_out_and_busy_pipe_name_is_rejected`, `dropping_the_server_fails_pending_requests_and_client_reconnects`, `duplicate_responses_are_ignored_and_do_not_break_the_connection`, `cancel_request_returns_a_cancel_ack_and_idempotency_key_reaches_the_server`, `too_many_pending_requests_are_rejected_locally`.
- **Micro-benchmarks** (`tests/metrics_bench.rs`, `dx-engine/tests/ipc_traffic_bench.rs`): see §9.3.

### 4.3 Request, response, event and error-code inventory (item 7)

- **Requests (39) and responses (17 success payloads)**: see the request table and response list in §4.1; full parameter structures in [ENGINE_PROTOCOL.en.md](ENGINE_PROTOCOL.en.md) §5–§6 and `requests.rs`/`responses.rs`. Write operations may carry `idempotency_key`; retrying with the same key does not repeat the operation (`cancel_request_returns_a_cancel_ack_and_idempotency_key_reaches_the_server`).
- **Events (11)**:

| `event` | payload | delivery policy | notes |
| --- | --- | --- | --- |
| `engine_state` | `{lifecycle, snapshot_rev, active_tasks}` | must_deliver | lifecycle changes |
| `task_update` | `{task}` | terminal must_deliver, non-terminal coalesce(task_progress) | task progress/terminal |
| `device_changed` | `DeviceList` | must_deliver | device list changes |
| `display_changed` | `DisplayState` | must_deliver | virtual display state changes |
| `session_changed` | `SessionState` | must_deliver | session state (no metrics) |
| `metrics` | `{session, snapshot_rev, timestamp_ms}` | coalesce(metrics) | ~10 Hz live metrics |
| `update_changed` | `UpdateState` | must_deliver | update flow state |
| `announcements_changed` | `AnnouncementsState` | must_deliver | announcements state |
| `logs` | `LogBatch{entries, dropped}` | coalesce(logs) | log lines, bounded coalescing with dropped count |
| `ask_changed` | `AskState` | must_deliver | pending question changes |
| `ui` | `UiEvent{kind, data}` (`theme_changed`/`quit`/`hidden_to_tray`/`shown`/`max_changed`) | must_deliver | UI notifications |

- **Error codes (`ErrorCode`, 11)**: `invalid_argument`, `not_found`, `busy`, `permission`, `resource`, `ipc`, `internal`, `version_incompatible`, `cancelled`, `timeout`, `unknown`; error payload `{code, message, retryable, resource?, details?}`; `version_incompatible` carries `UpgradeGuidance`: `upgrade_application`, `upgrade_peer`, `incompatible_builds`.
- **Unmigrated actions: convention and current state**: in Stage 4, actions still owned by the UI returned a structured `resource` error from the Engine (`not_migrated(op)`); from Stage 5 they were bridged into the Engine via `ui_act` (`app.rs`'s `dispatch_act` covers all bridge acts). As of Stage 10 the dedicated protocol requests `diagnostic_linkspeed` and `diagnostic_cursor_check` still return `Err(not_migrated(...))` at `rust/dx-engine/src/engine.rs:554-555` and have no Engine-side implementation; the UI's actual diagnostic entry is `ui_act` (`name="linkspeed"`/`"cursorCheck"` → `app.rs:4576-4577`, `ActName::Linkspeed`/`CursorCheck`), which works. This gap is listed in §10; it was not implemented in this stage to avoid unreviewed behaviour changes.

### 4.4 Protocol version compatibility strategy (item 8)

- **App version and protocol version are decoupled (D9)**: app version comes from `rust/Cargo.toml` (3.3.2), protocol version from `dx-engine-protocol/src/version.rs` (1.0, window 1.0–1.0); `cargo xtask verify-version` checks 38 literals and the new `check_protocol_versions` validates protocol constants against the documents.
- **Handshake**: the first request after connecting must be `hello` (otherwise rejected with `invalid_argument`/`busy`; a duplicate `hello` is rejected); the Engine classifies with `check_peer_version`:
  - different major → `version_incompatible` (`incompatible_builds`, both sides must update), response then close;
  - same major, minor outside the supported window → `version_incompatible` (`upgrade_application` or `upgrade_peer`);
  - compatible → `HelloAck{engine, protocol, capabilities(intersection), snapshot_rev}`.
- **Tolerance**: unknown envelope fields ignored, unknown enums degrade (`Feature::Unknown`/`DeviceState::Unknown` etc.), new fields do not break old clients; `decode` rejects illegal combinations (`request_id`/`seq`/`idempotency_key` constraints).
- **Reconnect recovery**: events are not replayed; after reconnect the UI re-sends `hello` + `snapshot(rev)`; snapshots carry `rev` and events carry `snapshot_rev` for consistency checks.
- **Tests**: `dx-engine-protocol/tests/wire.rs` (wire round-trips, unknown fields/enums, version matrix, error codes, envelope validation); `dx-engine` lib `hello_negotiates…`, `hello_with_incompatible_major_is_rejected`; `tests/pipe.rs` `first_request_must_be_hello`, `duplicate_hello_is_rejected`, `incompatible_protocol_major_is_rejected_and_disconnects`; `dx-app/tests/launcher.rs` `version_works_without_the_engine_and_names_protocol_and_commit`.

## 5. Engine Lifecycle and Video Channel (items 9, 10)

### 5.1 Engine lifecycle management (item 9)

- **Engine-side state machine**: `Starting → Ready → Draining → Stopping → Stopped` (`EngineLifecycle` also has `unknown` for compatibility); `engine_state` events carry `{lifecycle, snapshot_rev, active_tasks}`; after `Ready` the log records `engine ready (version …, pid …)`.
- **Startup order** (`dx-engine/src/main.rs`): load config and log (with process name/PID) → single-instance mutex (`InstanceGuard`) → init services (`Engine::new`) → start IPC server → `mark_ready()`; failures write the `startup-error` side file and the log, never silently.
- **Single instance**: one Engine per user session; a second Engine detects an existing server via `engine_alive_on_pipe` and exits quietly with 0 (`second_engine_binary_exits_quietly_when_another_serves_the_pipe`), so no duplicate instance.
- **UI exit paths**: a normal UI exit sends `ui_shutdown{reason}` (`ui_shutdown` sets `ui_quit_started`, a background thread runs `backend.shutdown(reason)` then `begin_shutdown`), and the Engine drains tasks within the grace period (default 3 s, max 30 s), cancels on timeout and records `exit_reason`. When the UI connection **drops unexpectedly**, `tick()` times it: no active session exits after 400 ms (`UI_OFFLINE_SETTLE`), an active session after the 30 s (`UI_OFFLINE_GRACE`) grace; the clock starts only when the **last** UI connection closes (Stage 9 fix: `ui_disconnected` clears the count only when `previous <= 1`, so a short-lived helper no longer triggers exit).
- **Crash detection and recovery**: UI-side `EngineState`: `starting/connected/disconnected/reconnecting/incompatible`; `EngineLink` detects Engine exit with `try_wait` (distinguishes crash from intentional exit), records `crashes`/`restarts`/`last_exit`; exponential reconnect backoff (250 ms → 2 s, `MAX_FAILED_CONNECTS=6`), respawns the Engine when needed; after the UI is killed the Engine survives and a new UI takes it over via `hello` (`link_takes_over_an_engine_that_is_already_running`).
- **Session ownership**: sessions live in the Engine (D7), so a UI crash does not take the session down; after an Engine crash the UI (or user) must `session_start` again (lifecycle drill: after `ui_restart`, Engine still `session_running=true`; after an Engine crash, resume via `ui_act start`, 4.55 s).
- **System shutdown hooks**: the session-end message (`session_end`) asks the Engine to shut down; power-off/log-off is handled by the Engine as `engine_shutdown{power_off}`.
- **Job and crash cleanup**: the Job Object is used for accounting/termination fallback only, **without** `KILL_ON_JOB_CLOSE` (constraint 22: no forced kill via Job); the Engine detects the parent/UI disappearing and exits on its own.
- **Tests** (14 added in Stage 7, including): `link_restarts_the_engine_after_it_dies`, `link_takes_over_an_engine_that_is_already_running`, `last_ui_disconnect_shuts_down_idle_engine_without_session`, `partial_frame_and_abrupt_close_leave_the_engine_serving`, `call_after_client_close_fails_with_disconnected_error`, `session_end_message_requests_engine_shutdown`, `shutdown_grace_cancels_stuck_tasks_and_records_exit_reason`, `ui_disconnect_keeps_remaining_connections_counted` (Stage 9). Stage 9 lifecycle measurements: Engine crash → new Engine 1.89 s, projection resumed 4.55 s; UI restart → takeover 0.64 s; partial frame → recovery 0.33 s; short-lived helper → alive after 38 s; idle exit → 0.80 s.

### 5.2 Video and high-frequency data channel conclusion (item 10, D7)

- **Conclusion**: real-time video frames **do not** go over IPC; they stay on the existing TCP channel (`dx-protocol` video/control frames to the phone); IPC carries only the control plane, state, logs and ~10 Hz metrics.
- **Quantitative basis** (Stage 6 benchmarks, `docs/bench/stage26/`):
  - one-way event `Event::Metrics` (285 B) p50 **232.3 µs**, p99 **498.8 µs**;
  - `UiSnapshot` (3,050 B payload → 3,091 B envelope) 10 Hz round-trip p50 **417.9 µs**, p99 **773.9 µs**;
  - real Engine `ui_snapshot` (3,138 B) p50 **1,397.5 µs**, p99 **2,182.7 µs**; `engine_status` (350 B) p50 401.7 µs;
  - 10 Hz mixed traffic ≈ 34 KB/s (0.27 Mbit/s); 0 dropped / 0 coalesced / 0 timeout; `max_event_queue=256`.
  - Counter-argument: 8 Mbit/s, 60 fps video over IPC would be ≈ 1.06 MB/s (8.5 Mbit/s, ~31× the control plane) plus 60 JSON round-trips/s — unacceptable latency/GC risk; hence no shared memory / preview channel, and no frame data in the protocol (constraint 10).
- **Proof that no frames cross IPC**: dependency graph (`dx-session`/`dx-media`/`dx-input`/`dx-protocol` do not depend on `dx-ipc`/`dx-engine-protocol`/`dx-engine`); capture path `spawn_pump → server.put(TCP)` never calls IPC; the protocol crate has no binary frame or large-array types (control DTOs only); the `dx-ipc` 8 MiB frame cap applies to control messages only.

## 6. Independent Build and Update (item 11)

- **Unified build entry** `xtask` (`cargo xtask build apk|ui|engine|installer|all`, `exe` is an alias for `ui`):
  - `build apk` → `dist/DroidExtend.apk` (JVM tests + aapt2/javac/D8/zipalign/apksigner);
  - `build ui` → `dist/dx-app-<version>.exe` (release `dx-app`, installed as `DroidExtend.exe`);
  - `build engine` → `dist/dx-engine-<version>.exe` (release `dx-engine`, installed as `DroidExtend.Engine.exe`);
  - `build installer` → `dist/DroidExtend-Setup-<version>.exe` (Inno Setup 6.7.3, `DX_ISCC` overrides);
  - the two exes compile independently (`cargo build -p dx-app` / `-p dx-engine`), `dx-engine` has no UI dependency; `cargo xtask build all` builds everything.
- **Version**: single source `Cargo.toml`; `verify-version` 38 literals + `check_protocol_versions`; `dx-core/build.rs` injects `BUILD_COMMIT` from `DX_BUILD_COMMIT` → `git rev-parse --short=12 HEAD` → `unknown`; `--version` prints `DroidExtend 3.3.2 (protocol 1.0, commit …, stage …, stage_name …)` and `--version --json` gives machine-readable fields; `DroidExtend.exe --version` answers locally without the Engine exe, all other arguments are forwarded to the Engine (`forwards_commands_verbatim_to_the_engine`).
- **Installer deployment** (`tools/installer/DroidExtend.iss`): installs both `DroidExtend.exe` (UI) and `DroidExtend.Engine.exe` (Engine) into the same install directory; both `PrepareToInstall` and `[UninstallRun]` run `taskkill /F /IM DroidExtend.exe /T` and `DroidExtend.Engine.exe /T` to avoid file locks.
- **In-app update (D6)**: update check/download/verification/install-script preparation all live in the Engine (`dx-update` is Engine-only); `apply_update.ps1` waits for the old UI to exit → backs up `DroidExtend.exe` and `DroidExtend.Engine.exe` to `<log dir>/rollback` → runs the installer silently (`/SILENT /NORESTART /DIR=<install dir>`) → on exit 0 cleans the backup and starts the new version; any non-zero exit restores both exes, does not start the new version and keeps the installer for diagnosis (`dx-update` e2e `failed_installer_rolls_back_and_does_not_restart`); the UI only forwards `update_*` and displays it.
- **Handshake compatibility**: at startup UI and Engine negotiate via `hello`; on mismatch the Engine returns `version_incompatible` and disconnects, and the UI shows upgrade guidance (`EngineState::Incompatible`).

## 7. Changed Files and New Dependencies (items 12, 13)

### 7.1 Change overview (`git diff --name-status v3.3.2..HEAD`, Stage 0–9 plus announcement/licence commits)

- 316 files changed, 71,630 insertions(+), 6,204 deletions(−); **256 added** (181 of them `docs/bench/` benchmark data files, 18 `docs/STAGE2*.md` stage reports), **36 modified**, **0 deleted**.
- Stage commits (new→old): `098e488` Stage 9, `cf6d2cc` MITNC-1.1 licence, `7636a99` announcements, `19c974c` Stage 8, `6acad74` Stage 7, `430806d` Stage 6, `324cddf` Stage 5, `da92e2f` Stage 4, `423e94b` Stage 3, `e20ba00` Stage 2, `bcd7c15` Stage 1, `ddffe22` Stage 0. Reproduce with `git diff --name-status v3.3.2..HEAD`.

### 7.2 Added (non-benchmark data: 57 files; plus 181 under `docs/bench/` and 18 `docs/STAGE2*.md` stage reports)

| Area | Added files |
| --- | --- |
| `rust/dx-engine-protocol/` | `Cargo.toml`, `src/{lib,version,capabilities,envelope,error,requests,responses,events,dto}.rs`, `tests/wire.rs` (11) |
| `rust/dx-ipc/` | `Cargo.toml`, `src/{lib,client,connection,error,events,framing,limits,pending,server,transport}.rs`, `tests/{pipe,metrics_bench}.rs` (13) |
| `rust/dx-engine/` | `Cargo.toml`, `src/{lib,main,app,engine,events,instance,logs,server,tasks,tests}.rs`, `src/services/{mod,settings,devices,display,projection,update,announcements}.rs`, `tests/{pipe,ipc_traffic_bench}.rs` (20) |
| `rust/dx-shell/` | `src/remote.rs` (EngineLink supervision, reconnect, Bridge remoting) |
| `rust/dx-app/` | `src/cli/{mod,forward}.rs`, `tests/{launcher,link}.rs` |
| `rust/dx-core/` | `build.rs`, `src/{job,session}.rs` |
| `tools/bench/` | `bench.ps1` (Stage 0 rework), `engine-ctl.ps1`, `stage9-run.ps1` |
| `docs/` | `ENGINE_PROTOCOL.md`, `ENGINE_PROTOCOL.en.md` (plus the STAGE20–STAGE210 reports and `docs/bench/stage9/`, `docs/bench/stage26/`) |

### 7.3 Modified (36, non-benchmark)

`AGENTS.md`, `CHANGELOG.en.md`, `LICENSE`, `README.md`, `README.en.md`, `android/src/com/droidextend/Terms.java`, `announcements.json`, `assets/intro-{zh,en}.{svg,png}` and `@2x.png`, `rust/Cargo.toml`, `rust/Cargo.lock`, `rust/README.md`, `rust/README.en.md`, `rust/dx-app/{Cargo.toml,src/cli/gui.rs,src/lib.rs,src/main.rs}`, `rust/dx-core/src/lib.rs`, `rust/dx-shell/{Cargo.toml,src/gui.rs,src/lib.rs,src/winhook.rs}`, `rust/dx-shell/web/app.js`, `rust/dx-update/{src/install.rs,tests/fixtures/mock_update.rs}`, `rust/xtask/src/{autorel,build,main,release}.rs`, `tools/installer/DroidExtend.iss`, `开发日志.md`, `第三方组件许可.txt`.

### 7.4 Deleted

None (constraint 3: no removal of existing business functionality).

### 7.5 New dependencies and why (item 13)

- `Cargo.lock` relative to v3.3.2 **only adds 3 workspace packages**: `dx-engine-protocol`, `dx-ipc`, `dx-engine`; **no third-party dependency was added**.
- The new crates reuse dependencies already in the workspace: `dx-engine-protocol` needs `serde` (derive) and `serde_json` (wire format); `dx-ipc` uses `serde_json` for envelopes and hand-writes all Win32 calls as `extern "system"` FFI (same style as the existing `dx-core`/`dx-update`, no `windows` crate); `dx-engine` uses `serde_json`, `dx-core` etc.; `dx-shell` remains `serde_json` + `tao 0.38` + `wry 0.58`.
- No async runtime (`tokio`/`async-std`/`futures`/`smol`) anywhere in the trees; concurrency uses threads, `Condvar`/`mpsc` and named-pipe I/O.

## 8. Build, Test and Regression Results (item 14)

### 8.1 Common acceptance commands (2026-12-25, `rust/`, `GIT_EXE=D:\dsh projects\.tools\git\cmd\git.exe`)

| Command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | PASS (the Stage 9 `dx-engine/src/tests.rs` comment indent was fixed with `cargo fmt --all`, then re-passed) |
| `cargo clippy --offline --workspace --all-targets -- -D warnings` | PASS (no warnings) |
| `cargo test --offline --workspace` | **PASS — 53 suites; 1675 passed; 0 failed; 6 ignored** |
| `cargo xtask verify-version` | PASS (`3.3.2, versionCode 86, 38 literals checked`) |
| `cargo xtask check` | **PASS — 53 suites; 1675 passed; 0 failed; 6 ignored** |
| `cargo xtask build all` | exit 0 (APK/UI/Engine/installer, 21:55:15–21:55:48) |

### 8.2 Final build artifacts (2026-12-25 21:55)

| Artifact | Bytes | sha256 |
| --- | ---: | --- |
| `dist/DroidExtend.apk` | 162,083 | `e1caf7d63e3209ff2147c38431c29188460e419034f5ce70bad858b2fb431dce` |
| `dist/dx-app-3.3.2.exe` | 3,077,632 | `4f5ab6820bb81f505c1de627027c89a62944b3561210312487cb946fc1d7a3e1` |
| `dist/dx-engine-3.3.2.exe` | 6,123,520 | `e9062847c043709dd264ee048ac06e91a6a024f6a472466d15ca92012a2a74ae` |
| `dist/DroidExtend-Setup-3.3.2.exe` | 28,885,449 | `6b8bc5e69e35d30cbfe6a328c60241f95d3549cb5b85588c1068c16b74547c19` |

(`tools/native/DroidCapture.exe` 221,696 B is unchanged; `dist/` is ignored by `.gitignore` and not committed.)

### 8.3 Key test coverage (the dual-process part of the 53 suites)

- `dx-ipc`: 13 real named-pipe integration tests (see §4.2) + `metrics_bench` (ignored manual benchmark).
- `dx-engine`: lib **159** (including `ui_disconnect_keeps_remaining_connections_counted`), `main` 8, `tests/pipe.rs` 13 (handshake/events/first hello/duplicate hello/incompatible major/draining rejection/call fails after disconnect/real exe handshake & exit/last UI disconnect idle exit/session-end shutdown/second Engine quiet exit/partial-frame disconnect/grace cancels stuck tasks), `tests/ipc_traffic_bench.rs` (1 ignored), CLI suites `stage3_cli` 9 / `stage4_cli` 10 / `stage5_gap03_cli` 15 / `stage7_cli` 26.
- `dx-app`: lib **25** + main 1 + `tests/launcher.rs` **7** (`forwards_commands_verbatim_to_the_engine`, `version_works_without_the_engine_and_names_protocol_and_commit`, `missing_engine_reports_a_clean_error`, …) + `tests/link.rs` 3 (`link_restarts_the_engine_after_it_dies`, `link_takes_over_an_engine_that_is_already_running`, `missing_engine_executable_reports_disconnected_status`).
- `dx-shell`: 31 lib tests (including `startup_act_uses_the_engine_link_in_dual_process_mode`, connection state/close state machine/single instance/theme, …).
- `dx-engine-protocol`: lib 46 + `tests/wire.rs` 10; `dx-ipc`: lib 23; `dx-update`: lib 59 (4 ignored) + `dx-update` e2e `failed_installer_rolls_back_and_does_not_restart` etc. (update script backs up/rolls back both exes).
- `xtask`: main 89 + `stage9_packaging` 27 (installer script contains both exes and `taskkill`) + `vdd_install_cmd` 20; version drift tests.
- Historical gate points: after Stage 5 51 suites/1658 passed; after Stage 7 53 suites/1666 passed; after Stage 8 53 suites/1673 passed; after Stage 9 53 suites/**1675 passed**/0 failed/6 ignored.

### 8.4 Functional regression and lifecycle drill (Stage 9 `lifecycle`, real processes)

| Drill | Result |
| --- | --- |
| Engine crash | kill the Engine PID → UI respawns a new Engine in 1,889 ms, `resume_started=true`, projection resumed in 4,550 ms; `session_running` is truthful (initially `true`, `false` after the crash, `true` after resume) |
| UI restart | kill the UI → Engine survives (same PID), new UI window in 632 ms and takeover in 637 ms, projection continues; `engine_status.session_running=true` |
| IPC partial-frame disconnect | a second client writes a 2-byte partial frame and closes → Engine serving again within 331 ms, projection continues, PID unchanged |
| Short-lived helper | connect/disconnect a helper with no session, wait 38 s, Engine still alive (validates the `ui_disconnected` fix) |
| Idle exit | stop projection, close helper, kill UI → Engine exits in 798 ms (< 400 ms decision + shutdown) |
| `connectloop` 5 cycles | 5/5; start 2,105–3,885 ms, stop 351–410 ms; stopped working set 389.5 → 388.3 MB (−1.18 MB), threads 283 → 289 (+6), handles 4149 → 3935 (−214) |
| Device connected/unauthorized/adb missing | covered by `probe_device_text` and device text (`connected` run measured 24091RPADC · d1de99c4) |

### 8.5 Not executed in this stage (recorded honestly)

- The **real visual install/upgrade/rollback desktop drill** requiring administrator UAC: this session runs at Medium integrity (`elevated=False`), `schtasks /Create /RL HIGHEST` was denied (Access denied), there is no installed copy (`%LOCALAPPDATA%\Programs\DroidExtend` does not exist) and UAC cannot be driven non-interactively; Stage 9 attempted and recorded this as well. Script paths (installer ships two exes, `taskkill`, `apply_update.ps1` backup/rollback) are covered by `dx-update` e2e and `xtask` packaging tests; one manual check on a real desktop is recommended (see §14).

### 8.6 Real-device test (evening of 2026-12-25, phone `24091RPADC · d1de99c4`, mirror mode)

The same final build (the 2026-12-25 21:55 `cargo xtask build all` artifacts: `dx-app-3.3.2.exe` 3,077,632 B sha256 `4f5ab682…`, `dx-engine-3.3.2.exe` 6,123,520 B sha256 `e9062847…`, code `8a321c4`) tested on the connected Android phone (USB serial `d1de99c4`, Xiaomi 24091RPADC, Android 17 / API 37); the session runs at Medium integrity (`elevated=False`, `gui --no-elevate --stream`), seed `docs/bench/stage10/seed-mirror.json` (`mode=mirror`, `close_action=quit`, `auto_stream=true`), driven entirely through the real Engine named pipe `ui_act`; raw result `docs/bench/stage10/real-device-result.json`, Engine/shared log `real-device-engine.txt`, script `docs/bench/stage10/real-device-test.ps1`.

| Step | Result |
| --- | --- |
| Auto-start stream (`--stream` → `autoStream`) | streamed in 3,133 ms: `=== 投屏已开始：mirror 2560x1600@60 \\.\DISPLAY1 ===`, `h264_nvenc · VBR · mirror 2560x1600@60`; `ui_snapshot` `device=24091RPADC  ·  d1de99c4`, `stat=streaming`, `session_running=true` |
| Stop (`ui_act stop`) | 272 ms; `streaming=false`, `stat=stopped`, `session_running=false` |
| Link speed (`linkspeed`) | 10,262 ms: `链路实测: 21.85 MB/s = 174.8 Mbps（手机收到 175.1 MB / 8.0s）` → suggested bitrate cap 131 Mbps; current bitrate 40 Mbps was below the cap, settings unchanged |
| Connection diagnosis (`diagnose`) | 2,306 ms: `adb 1.0.41`, phone `24091RPADC  [device]  d1de99c4`, `Xiaomi 24091RPADC · Android 17 (API 37)`, ports 27183/27184 free |
| Cursor rendering check (`cursorCheck`) | 255 ms: produced `cursor-report-20261225-223916.zip` (155,706 B under `run\data\diagnostics\`) |
| Second start (`start`) | projection resumed in 4,307 ms, `session_running=true` |
| Window-close exit (`close_action=quit` → `CloseMainWindow`) | both UI and Engine exited within 786 ms; log `ui requested application shutdown (Quit)` → `ui shutdown completed` → `engine process exiting` |

Note: this run used mirror mode (captures the primary display and does not depend on the virtual display). In a non-elevated session where the VDD device node is not enabled, extend mode reports that administrator rights are required to switch the virtual display device (D2 Option B: the UI elevates itself and the Engine inherits); Stage 9's `streaming`/`highfps` already covered extend-mode projection on the same real device and build while the VDD was active (§9.2), so that part is covered by Stage 9 data. Two real-device runs (22:36 / 22:39) agreed; the first completed every step up to `restart_stream`, and only the final `ui_act quit` sent directly from the helper did not close the UI (a normal exit is triggered by the UI's own act reply or by closing the window), so the final step was switched to `close_action=quit` + window close and passed.

## 9. Size and Resource Comparison Before/After the Split (item 15)

### 9.1 Size

| Artifact | Stage 0 (single-process v3.3.2) | Stage 9/10 (dual-process 3.3.2) | Change |
| --- | ---: | ---: | ---: |
| UI exe (`DroidExtend.exe` / `dx-app-3.3.2.exe`) | 5,780,992 B | 3,077,632 B | −2,703,360 B (−46.8%) |
| Engine exe (`DroidExtend.Engine.exe` / `dx-engine-3.3.2.exe`) | — (nonexistent) | 6,123,520 B | new |
| Two exes combined | 5,780,992 B | 9,201,152 B | +3,420,160 B (+59.2%) |
| Installer (`DroidExtend-Setup-3.3.2.exe`) | 28,364,474 B | 28,885,449 B | +520,975 B (+1.84%) |
| APK (`DroidExtend.apk`) | 162,083 B | 162,083 B | 0 |
| `DroidCapture.exe` | 221,696 B | 221,696 B | 0 |

(The installer growth comes mainly from the compressed second exe plus update-script/installer changes; APK and native helper unchanged.)

### 9.2 Resources (`docs/bench/stage9/final/`, 2×5 s medians; Stage 0 baseline `docs/bench/stage20/`)

| Scenario | Variant | Working set (MB) | Private commit (MB) | CPU avg | CPU median | Threads | Handles | Startup (ms) | Ready/stream (ms) |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| idle | Stage 0 single process | 363.10 | 199.43 | 0.164% | 0.135% | 256 | 3545 | 147 | — |
| idle | Stage 9 dual process | **364.19** | **205.00** | **0.126%** | 0.08% | 272 | 3832 | 1413 | — |
| connected | Stage 9 | 366.14 | 203.32 | 0.175% | 0.16% | 273 | 3833 | 1420 | 1532 |
| streaming | Stage 0 (attached long-running instance) | 164.31 ¹ | 421.08 | 0.303% | 0.23% | 329 | 4568 | — | — |
| streaming | Stage 9 (fresh process) | 434.04 ¹ | 323.72 | **0.301%** | 0.18% | 333.5 | 4475 | 1511 | 5667 |
| highfps | Stage 9 | 442.36 | 363.20 | 0.42% | 0.46% | 330.5 | 4477 | 1453 | 5641 |
| highfps-warm | Stage 9 (stop + restart on the same instance) | 443.00 | 365.67 | 0.30% | 0.26% | 331 | 4401.5 | 1404 | 3161 |

¹ The two are **not directly comparable**: Stage 0 `streaming` attached to a long-running instance (WebView2 trimmed to 115.44 MB) while Stage 9 is a fresh process (WebView2 326.41 MB); CPU/threads/handles are comparable: 0.303% → 0.301%, 329 → 333.5, 4568 → 4475. `idle` is the fair same-condition comparison (fresh process + fresh WebView2 profile).

- Per-process working set (MB, Stage 9 final): idle = UI 27.23 + Engine 14.97 + WebView2 321.98; connected = 27.26 + 14.91 + 323.97; streaming = 32.06 + 17.14 + 326.41 + DroidCapture 51.09 + conhost 7.34; highfps = 32.04 + 17.31 + 325.94 + 59.71 + 7.35; warm = 25.02 + 17.78 + 331.71 + 61.14 + 7.36.
- Startup 147 → 1413 ms: the UI starts the Engine and waits for `Ready`/`hello` before creating the window (design since Stage 5; `gui.rs:233-262` step 3 `EngineLink::start` → step 4 window creation); streaming starts in about 4.2–5.7 s (no Stage 0 equivalent measurement).
- Repeatability (round1/round2 are the 00:20 build): idle 362.64/362.12/364.19 MB; streaming 435.17/435.13/434.04 MB; highfps 446.31/444.45/442.36 MB; all three rounds agree in trend.
- **Bottleneck analysis**: memory is dominated by WebView2 (~322–332 MB, ~89% of idle working set); the new Engine process is only 14.9–17.8 MB (~4.5%); CPU is dominated by `DroidCapture` (0.58% share at highfps; total 0.42–0.60% including the rest of the machine); IPC latency p50 0.23–1.4 ms, p99 ≤ 2.2 ms — imperceptible to the 60–120 fps control plane; the 1.27 s startup increase comes from Engine start + handshake (no optimisation needed, though window pre-creation could run in parallel — out of scope).
- **Optimisation suggestions** (not required by this task): WebView2 memory (lazy load/recycling) has the largest payoff; Engine startup could overlap window pre-creation; `DroidCapture` is the CPU/memory hotspot, evaluate a zero-copy path; IPC metrics at 10 Hz could drop to 5 Hz with no visible effect (current 0.27 Mbit/s is negligible).

### 9.3 IPC latency, throughput and queues (task v2 §11 metrics; Stage 6 benchmark `docs/bench/stage26/`)

| Metric | Measured |
| --- | --- |
| One-way event `Event::Metrics` (285 B) | p50 232.3 µs, p99 498.8 µs |
| `UiSnapshot` request/response (3,091 B envelope) 10 Hz | p50 417.9 µs, p99 773.9 µs |
| Real Engine `ui_snapshot` (3,138 B) | p50 1,397.5 µs, p99 2,182.7 µs |
| Real Engine `engine_status` (350 B) | p50 401.7 µs |
| Mixed request micro-benchmark | p50 354 µs, p99 639 µs |
| 10 Hz mixed throughput | ≈ 34 KB/s (0.27 Mbit/s) |
| Queues/drops | `max_event_queue=256`, pending 64, connections 2; benchmark 0 dropped / 0 coalesced / 0 timeout |

## 10. Open Items and Known Risks (item 16)

| Item | Status | Notes / mitigation |
| --- | --- | --- |
| Real UAC visual install/upgrade/rollback desktop drill | Not executed (attempted in Stage 9 and denied; Stage 10 cannot elevate either) | Needs manual run on an administrator desktop: install `DroidExtend-Setup-3.3.2.exe`, upgrade in place, make `apply_update.ps1` fail with a non-zero exit to see rollback; script paths are covered by `dx-update` e2e and `xtask` packaging tests; does not affect code acceptance |
| Protocol diagnostic requests not migrated | `diagnostic_linkspeed`, `diagnostic_cursor_check` still return `not_migrated` at `rust/dx-engine/src/engine.rs:554-555`; the matching UI features go through `ui_act` (`linkspeed`/`cursorCheck`, `app.rs:4576-4577`) and work | Stage 5 bridged the bridge acts but did not wire these two dedicated protocol requests; this stage only ran acceptance and docs; later they can forward to the same `tools::task_linkspeed`/`task_cursor_check` |
| Real-device test scope | Passed on 2026-12-25 evening (§8.6, mirror mode, non-admin) | In a non-elevated session with the VDD node disabled, extend mode asks for an administrator start (by D2 design); extend-mode real-device data comes from the same build in Stage 9 (§9.2) |
| `highfps-warm` warm profile | No warm-profile benefit measured (443.00 MB vs cold 442.36 MB) | Noted in the report; not a defect |
| `streaming` vs Stage 0 baseline | Different conditions (attached long-running instance vs fresh process) | Noted in §9.2; only same-condition `idle` and CPU/threads/handles are compared |
| Session recovery after UI crash | Engine keeps running; after an Engine crash a `start` is needed to resume projection (`resume_started=true`, 4.55 s) | By design (session lives in the Engine; a restarted Engine does not auto-replay the last session, avoiding uncontrolled auto-reconnect); the user/frontend can click start again |
| adb environment | On this machine `adb start-server` failed on `%TEMP%\adb.log` permissions; WMI `adb nodaemon server` was used instead; the app runs `adb kill-server` on shutdown | Environment issue, not a product defect; `stage9-run.ps1` runs a preflight |
| Engine/UI version consistency in the installer | `build all` rebuilt from the final sources (21:55) | Installer 28,885,449 B, sha in §8.2; the 00:21 installer in the Stage 9 report is superseded |
| Auto-reconnect projection after Engine crash | Not auto-resumed (needs user/frontend `start`) | Consistent with D5/D7; if needed later it should be a separately reviewed feature |

## 11. ADR and Decision Record (item 17, D1–D10 final conclusions)

| Decision | Final conclusion | Rationale and implementation |
| --- | --- | --- |
| D1 protocol/transport | New `dx-engine-protocol` and `dx-ipc`; `dx-protocol` does not carry UI↔Engine | Protocol/transport are independent of business and PC↔Android wire; `cargo tree` proves the layering |
| D2 privilege | Option B: UI stays elevated (`ensure_elevated`), Engine inherits its token; notify helper uses the Explorer token; pipe DACL current SID only + peer PID/SID check | Avoids separate Engine elevation/second UAC prompt; security boundary is the pipe ACL plus peer identity check (§13); Option A not adopted |
| D3 process entry | `DroidExtend.exe` keeps CLI and notify helper; `DroidExtend.Engine.exe` is a separate entry (`--version`/`--help`/`--pipe`/`--data-dir`, …) | UI classifies and forwards arguments (`classification_separates_local_and_forwarded_commands`); `--version` answered locally |
| D4 settings write | Engine is the sole writer of `settings.json` | UI uses `settings_*`; `settings_update_rejects_unknown_keys_without_writing` etc. guarantee atomic validation |
| D5 lifecycle | One Engine per user session; normal UI exit drains immediately; UI disconnect no session 400 ms / with session 30 s grace; no Job forced kill | Stage 7 state machine, Stage 9 `lifecycle` drill |
| D6 update | Update check/download/install script in the Engine; installer stops both exes; failure rolls back both | `dx-update` only in the Engine tree; `apply_update.ps1` backs up/restores |
| D7 video channel | No shared memory/preview channel; video frames stay on the existing TCP channel, IPC is control-plane only | Stage 6 benchmark (§5.2): 10 Hz control plane 0.27 Mbit/s vs video 8.5 Mbit/s |
| D8 benchmark | Same `bench.ps1` re-measurement; data stored in `docs/bench/stage9/` | Stage 9 filled connected/highfps/connectloop + lifecycle; idle re-measured under the same conditions |
| D9 version | Unified app version (`Cargo.toml`/verify-version 38 literals); protocol version independent at 1.0 | `xtask verify-version` PASS; protocol constants checked against docs by `check_protocol_versions` |
| D10 approach | Extract Service layer first (Stage 4), then switch the IPC (Stage 5) | Each stage is a separate commit and gate, individually revertible (§15) |

## 12. Benchmark Raw Data and Re-run Scripts (item 18)

- **Stage 0 baseline**: `docs/bench/stage20/{idle,streaming}/{env,samples,summary}.json` + `seed-settings.json`; script `tools/bench/bench.ps1` (Stage 0 commit); key numbers in §9.2.
- **Stage 9 re-measurement**: `docs/bench/stage9/final/` (58 files: per-scenario `env.json`/`samples.json`/`summary.json`, `highfps-warm/{launch,warm,summary}`, `connectloop/{launch,cycle1..5-{streaming,stopped},summary}`, `lifecycle/{launch,summary}`, `compare.json` 85,223 B); repeatability data in `docs/bench/stage9/round1/`, `round2/` (54 files each); seeds `docs/bench/stage9/seed-{idle,connected,streaming,highfps,connectloop}.json`.
- **Real-device test**: `docs/bench/stage10/{seed-mirror.json,real-device-test.ps1,real-device-result.json,real-device-engine.txt}` (connected phone `d1de99c4`, mirror mode, non-admin; steps and numbers in §8.6).
- **Scripts**: `tools/bench/bench.ps1` (process-tree sampling once per second, 2×5 s, 1000 ms; `-Launch` copies the UI/Engine/helper, junctions adb/ffmpeg, `-WaitStreaming`/`-WaitConnected` throw on timeout); `tools/bench/stage9-run.ps1` (one-shot idle/connected/streaming/highfps/highfps-warm/connectloop/lifecycle and `compare.json`; WMI adb daemon preflight; `-OutDir` must be inside the repo, `-WorkDir` outside); `tools/bench/engine-ctl.ps1` (real named-pipe client + CLI).
- **Reproduce**:

```powershell
cd D:\dsh projects\droid-extend\rust
cargo xtask build all
cd ..
powershell -NoProfile -ExecutionPolicy Bypass -File tools\bench\stage9-run.ps1 `
  -WorkDir D:\dx_bench_runs\stage9_recheck -OutDir D:\dsh projects\droid-extend\docs\bench\stage9\recheck
```

(The script starts the adb daemon, builds/waits/samples each scenario and writes the raw data to `docs/bench/stage9/recheck/`; `compare.json` embeds the Stage 20 baseline.)

Real-device test (needs a connected Android phone with USB debugging authorized; a non-elevated session uses mirror mode and does not need the virtual display):

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File docs\bench\stage10\real-device-test.ps1 `
  -WorkDir D:\dx_bench_runs\real11
```

(The script defaults to `seed-mirror.json` in the same folder (`mode=mirror`, `close_action=quit`, `auto_stream=true`); the result is `<WorkDir>\real-device-result.json`; the archived `real-device-engine.txt` is a copy of that run's `run\data\DroidExtend.log`.)

## 13. Permission Model Verification Record (item 19)

- **Option B is used, not Option A** (task v2 §15.19's "if Option A is adopted" precondition does not hold, so there is no Option A verification item). Option B implementation and verification:
  - UI self-elevation: `dx-core/src/win.rs:255 ensure_elevated(args)` (`ShellExecuteW "runas"`), `--no-elevate`/`DX_NO_ELEVATE=1` for tests/preview only; `dx-app/src/cli/mod.rs:225 elevate_early` is the only entry.
  - Engine inheritance: the UI spawns it via `dx-shell/src/remote.rs:165 fn spawn()` using `Command::new(exe)` (`CREATE_NO_WINDOW`), so the child inherits the UI's administrator token → Engine and services run in the same session with the same rights, no separate UAC.
  - Notification helper: `spawn_notify_helper` (`dx-core/src/win.rs:276`) starts `DroidExtend.exe notify --title --body` from the Explorer/current token (non-admin paths use `dx-shell::show_balloon`).
  - IPC boundary: `dx-ipc/src/transport.rs:666 create_security_descriptor` builds a DACL granting the current user SID full access + `PIPE_REJECT_REMOTE_CLIENTS`; `query_peer` (:358) validates the peer SID via `OpenProcessToken`/`GetTokenInformation(TokenUser)`; `server_peer` (:398)/`client_peer` (:412); the real pipe test `snapshot_round_trip_and_peer_identity` asserts peer PID/SID.
  - CLI forwarding: `dx-app/tests/launcher.rs::forwards_commands_verbatim_to_the_engine` and `classification_separates_local_and_forwarded_commands` verify the UI does not duplicate Engine business logic (constraint 19).
  - Not done/limits: a real two-account cross-user rejection test was not run (same-session SID validation + pipe ACL implement it; this machine has a single user).

## 14. Next Steps and Recommendations (item 20)

- **UI redesign / WinUI 3 evaluation**: start as a separate project (explicitly out of scope here); the current frontend `web/app.js` and Bridge contract are preserved.
- **Manual desktop check**: run one visible install → upgrade → failure-rollback drill on an administrator desktop and record it (fills the only unexecuted item in §8.5).
- **WebView2 memory**: ~89% of idle working set — the biggest optimisation lever; Engine is only ~4.5%.
- **`DroidCapture` CPU**: highest CPU share at highfps; evaluate zero-copy/GPU paths.
- **Protocol evolution**: new fields/capabilities are allowed within the same major; any wire-incompatible change requires a major bump and paired release (`ENGINE_PROTOCOL.en.md` is the frozen baseline).
- **Release**: per the user's rule future releases go through pre-release; this round follows "do not publish when done", `xtask release` was not run.
- **Benchmark script**: `stage9-run.ps1` can serve as a regression baseline; including it in CI requires a fixed machine and an online phone and accepts ~3 minutes of runtime.

## 15. Rollback Commits and Acceptance Verdict

### 15.1 Rollback points (`git log --oneline v3.3.2..HEAD`)

| Stage | Commit | Rollback |
| --- | --- | --- |
| Stage 0 audit/benchmark | `ddffe22` (`docs(stage20)`) | revert to `35c50ca` (v3.3.2) |
| Stage 1 architecture | `bcd7c15` (`docs(stage21)`) | revert to `ddffe22` |
| Stage 2 protocol | `e20ba00` (`feat(protocol)`) | revert to `bcd7c15` |
| Stage 3 IPC | `423e94b` (`feat(ipc)`) | revert to `e20ba00` |
| Stage 4 Engine | `da92e2f` (`feat(engine)`) | revert to `423e94b` |
| Stage 5 UI bridge | `324cddf` | revert to `da92e2f` |
| Stage 6 video channel | `430806d` (`docs(stage26)`) | revert to `324cddf` |
| Stage 7 lifecycle | `6acad74` | revert to `430806d` |
| Stage 8 build & update | `19c974c` | revert to `6acad74` |
| Stage 9 performance | `098e488` | revert to `19c974c` |
| Licence (independent) | `cf6d2cc` | can be reverted on its own |
| Stage 10 report | this commit | docs/formatting only, can be reverted on its own; `dist/` is untracked |

Each stage is one revertible commit or small commits, never mixed (`7636a99` announcements is an unrelated maintenance commit).

### 15.2 Acceptance verdict

- **Architecture**: pass (separate processes, single shared protocol, `dx-ipc` separated from business, `dx-shell` no longer depends on business crates, Engine has no UI/WebView dependency).
- **Functionality**: pass (device/display/capture/encode/transport/input/Session/logs/settings/update repair/announcements/tray notifications/autostart/single instance/installer with two exes preserved; real-device mirror-mode test passed, see §8.6; the visual desktop install drill was not executed, see §8.5; the two protocol-level diagnostic requests remain `not_migrated`, the UI features work, see §10).
- **Stability**: pass (Engine crash does not take down the UI, UI crash leaves the Engine alive and a new UI takes it over, no duplicate Engine, IPC disconnect fails or recovers correctly, queues/threads bounded, no obvious leak).
- **Engineering**: pass (independent build, unified build, protocol and lifecycle tests, regression 1675 passed, installer deploys two exes; D2 Option B implemented with verification record; no unreviewed async runtime/new dependencies; no frames over IPC).
- **Next**: tasks 0–10 all complete; release only when the user asks (following the pre-release rule); real UAC install drill and UI redesign are separate follow-up items.

---

*The Stage 10 report was written by the AI coding agent alongside the acceptance run; every number comes from command output and raw measurements, with no estimates.*
