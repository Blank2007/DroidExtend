# Stage 2: shared protocol dx-engine-protocol

> Based on: "DroidExtend dual-process split and interface design — stage task (revision v2)" §4; architecture baseline [STAGE21_ARCHITECTURE.en.md](STAGE21_ARCHITECTURE.en.md) (ADRs D1–D10 frozen). Chinese version: [ENGINE_PROTOCOL.md](ENGINE_PROTOCOL.md).

## 1. Scope and boundaries

- New crate `rust/dx-engine-protocol` describing **UI ↔ Engine** messages only: envelope, requests, responses, events, DTOs, errors, version and capability negotiation.
- It depends on no business crate (dx-core/dx-device/dx-display/dx-media/dx-input/dx-session/dx-update/dx-protocol), no window library and no IPC implementation; only `serde` and `serde_json`. The device wire protocol `dx-protocol` carries no UI↔Engine messages.
- Strongly typed Rust data structures with `serde`/`serde_json`; business code never hand-builds JSON.
- This stage delivers only the protocol crate and this document; the transport layer (Named Pipes, framing, pending table, event queue) is `dx-ipc` in stage 3.

## 2. Module layout

| File | Contents |
| --- | --- |
| `src/envelope.rs` | `Envelope`, `MessageKind`, `Message`, `RequestId`/`TaskId`, `validate()`, `negotiate()`, `decode()` |
| `src/version.rs` | `ProtocolVersion`, `SupportWindow`, `VersionCompatibility`, `SUPPORT_WINDOW`, `check_peer_version()` |
| `src/capabilities.rs` | `Feature`, `Capabilities` (deduplicated ordered set, intersection/union, unknown-value degradation) |
| `src/error.rs` | `ErrorCode`, `UpgradeGuidance`, `VersionConflict`, `ErrorContext`, `ProtocolError` |
| `src/requests.rs` | `Request` (32 domain requests + 7 stage-5 UI compatibility bridge requests = 39) and parameter structs |
| `src/responses.rs` | `Response`, `ResponseData` (17 success payloads: 15 domain payloads + `ui`/`ui_boot`) |
| `src/events.rs` | `Event` (11 events), `EventDelivery`, `CoalesceKey` |
| `src/dto.rs` | Every DTO visible to the UI (device, display, session, settings, announcements, update, task, logs, diagnostic, prompts, snapshot) |
| `src/lib.rs` | Re-exports, `CRATE_NAME`/`RESPONSIBILITY`/`VERSION`, doc example |
| `tests/wire.rs` | Integration tests across the JSON wire format (round trips, unknown fields/enums, version matrix, error codes, envelope validation) |

## 3. Envelope and wire format

Every frame is one JSON object (stage 3 adds a `u32 LE` length prefix in front of it):

```json
{
  "protocol_version": { "major": 1, "minor": 0 },
  "request_id": 7,
  "kind": "request",
  "task_id": null,
  "seq": null,
  "timestamp": 1798041600000,
  "idempotency_key": "settings-1",
  "payload": { }
}
```

| Field | Type | Meaning |
| --- | --- | --- |
| `protocol_version` | `{major: u16, minor: u16}` | Sender's protocol version; `major` must be non-zero |
| `request_id` | `u64` | Unique within the connection; non-zero for request/response; `0` for events |
| `kind` | `"request" \| "response" \| "event"` | Message kind |
| `task_id` | `Option<String>` | Related task; 1–64 bytes; omitted when absent |
| `seq` | `Option<u64>` | Events only; strictly increasing per connection starting at 1 |
| `timestamp` | `Option<u64>` | Frame creation time, Unix milliseconds |
| `idempotency_key` | `Option<String>` | Write requests only; 1–128 bytes; retrying with the same key does not re-apply |
| `payload` | JSON object | Kind-specific structure: request `{method, params}`, response `{data\|error}`, event `{event, ...}` |

Structural invariants enforced by `Envelope::validate()`:

1. `protocol_version.major != 0`.
2. Request/response: `request_id != 0` and `seq` must be `None`.
3. Event: `request_id == 0` and `seq` must be `Some`; `Envelope::event(seq, …)` rejects `seq == 0`.
4. `task_id`, when present, is 1–64 bytes.
5. `idempotency_key` is allowed on requests only and is 1–128 bytes.

`Envelope::negotiate()` checks the peer version (see §4); `Envelope::decode()` runs `validate()` and then parses `payload` into `Message::Request/Response/Event` according to `kind`; responses additionally require exactly one of `data`/`error`. Every validation failure returns the `invalid_argument` error code.

> Naming note: stage 1 §7 used dotted illustrative names (e.g. `settings.get`) for request groups; the wire names frozen in stage 2 are flat `snake_case` (e.g. `settings_get`). Requests, responses and events all use underscores; §5–§7 below are authoritative.

## 4. Version and capability negotiation

### 4.1 Protocol version

- The protocol version `MAJOR.MINOR` is independent of the application version (app 3.3.2 still speaks protocol 1.0).
- Constants: `PROTOCOL_VERSION = 1.0`, `PROTOCOL_MAJOR = 1`, `PROTOCOL_MINOR = 0`, `SUPPORT_WINDOW = SupportWindow{major: 1, min_minor: 0, max_minor: 0}`. `ProtocolVersion::parse()` accepts only decimal digits around a single dot (`1.0`, `65535.65535`) and rejects whitespace, signs and extra dots.
- Same `MAJOR` and a peer `minor` inside `[min_minor, max_minor]` are compatible; the negotiated result is `major` plus the smaller minor of the two sides.

### 4.2 Compatibility matrix

| Peer version | `VersionCompatibility` | `UpgradeGuidance` | Meaning |
| --- | --- | --- | --- |
| different `major` | `MajorMismatch` | `incompatible_builds` | Incompatible builds; update UI and Engine together |
| `minor > max_minor` | `PeerTooNew` | `upgrade_application` | Peer is newer; upgrade this application |
| `minor < min_minor` | `PeerTooOld` | `upgrade_peer` | Peer is too old; upgrade the peer |
| inside the window | `Compatible{negotiated}` | — | Compatible; the negotiated version applies |

When incompatible, `check_peer_version()` returns a `version_incompatible` `ProtocolError` whose `context.version` carries `{local, peer, guidance}` (`local` is the upper bound of the support window) and whose `context.operation` is `hello` (incompatibility can only happen during the handshake).

### 4.3 Handshake flow

1. The first request after a UI connects must be `hello`, with `params` `{client, capabilities, protocol_version}`.
2. The Engine checks it with `check_peer_version(peer)`: incompatible peers get a `version_incompatible` error response and are disconnected; otherwise the Engine's negotiated capability set is `Capabilities::intersection`.
3. The Engine replies with `hello`, whose `data` is `{engine, protocol, capabilities, snapshot_rev}`.
4. The UI then fetches `snapshot` (with `rev`) and starts receiving events (`seq` strictly increasing per connection; a gap or a stale `rev` triggers a fresh snapshot).

### 4.4 Capability sets

`Feature` wire names: `device_management`, `display_management`, `projection`, `input_control`, `settings`, `announcements`, `updates`, `diagnostics`, `logs`, `task_control`, `prompts`, and `unknown`. `Capabilities` is a transparent wrapper around a `BTreeSet<Feature>`: deduplicated, ordered, and `unknown` is filtered by intersection and union. An unknown capability name deserializes to `Feature::Unknown`, so extra capabilities of a newer peer never fail the older side.

## 5. Request catalog (39)

A request `payload` is `{"method": "<wire name>", "params": {...}}` (`params` omitted when empty). Write requests may carry `idempotency_key` in the envelope; `Request::is_write()` marks writes and `is_handshake()` marks `hello`.

| # | `method` | Parameters | Expected success payload | Purpose |
| --- | --- | --- | --- | --- |
| 1 | `hello` | `HelloRequest{client, capabilities, protocol_version}` | `hello` | Handshake; must be first |
| 2 | `snapshot` | — | `snapshot` | Full state (with `rev`) |
| 3 | `engine_status` | — | `engine_status` | Engine status |
| 4 | `engine_shutdown` | `{reason: ShutdownReason, grace_ms: u32}` | `done` | Drain tasks, then exit; `engine_state` events meanwhile |
| 5 | `cancel` | `{target: CancelTarget}` | `cancel` | Cancel an in-flight request or background task |
| 6 | `settings_get` | — | `settings` | Read the settings document |
| 7 | `settings_update` | `{changes: SettingsValues}` | `settings` | Apply changes atomically, return the new snapshot |
| 8 | `settings_reset` | — | `settings` | Restore defaults |
| 9 | `device_list` | — | `device_list` | Refresh the device list |
| 10 | `device_refresh` | — | `device_list` | Rediscover devices |
| 11 | `device_diagnose` | `{serial?: Option<String>}` | `task_accepted` | Device diagnostics task |
| 12 | `device_install_apk` | `{serial?, force: bool}` | `task_accepted` | Install the phone APK |
| 13 | `device_install_usb_driver` | — | `task_accepted` | Install/repair the USB driver |
| 14 | `display_attach` | `{width, height, refresh_hz}` | `display` | Attach a virtual display |
| 15 | `display_detach` | `{display_id?: Option<String>}` | `display` | Detach a virtual display |
| 16 | `display_vdd_on` | — | `display` | Enable VDD |
| 17 | `display_vdd_off` | — | `display` | Disable VDD |
| 18 | `display_install` | — | `task_accepted` | Install VDD |
| 19 | `display_uninstall` | — | `task_accepted` | Uninstall VDD |
| 20 | `display_cleanup_orphans` | — | `done` | Clean orphan displays |
| 21 | `display_fix` | — | `task_accepted` | Self-heal / repair the virtual display |
| 22 | `session_start` | `{serial?: Option<String>, restart: bool}` | `session` | Start projection (progress via `session_changed`) |
| 23 | `session_stop` | — | `session` | Stop projection |
| 24 | `session_state` | — | `session` | Current session state |
| 25 | `update_check` | — | `update` | Check for updates |
| 26 | `update_install` | `{version?: Option<String>}` | `task_accepted` | Download/verify/install coordination |
| 27 | `announcements_check` | — | `announcements` | Fetch announcements |
| 28 | `announcements_read` | `{ids: Vec<String>}` | `announcements` | Mark read (empty list means all) |
| 29 | `task_answer` | `{task_id, prompt_id, choice}` | `done` | Answer a waiting task prompt |
| 30 | `diagnostic_linkspeed` | `{serial?: Option<String>}` | `diagnostic` | Link-speed diagnostic report |
| 31 | `diagnostic_cursor_check` | — | `diagnostic` | Cursor-check report |
| 32 | `logs_get` | `{limit?: u32, before_ms?: Option<u64>}` | `logs` | Paged Engine logs |
| 33 | `ui_snapshot` | — | `ui` | Compatibility bridge `snapshot`: the old bridge snapshot payload, with the `engine` section carrying the connection state |
| 34 | `ui_logs` | `{since: u64}` | `ui` | Compatibility bridge `logs`: log page starting at `since` |
| 35 | `ui_act` | `{name: String, payload: Value}` | `ui` | Compatibility bridge `act`: action name and payload handed verbatim to `GuiBackend` in the Engine |
| 36 | `ui_event` | `{event: String, payload: Value}` | `done` | Window notice: `hidden_to_tray`, `shown`, `theme_changed{data.dark}`, `max_changed{data.maximized}` |
| 37 | `ui_geometry` | `{geometry: {x, y, width, height, maximized}}` | `done` | Save window geometry (`UiGeometry`) |
| 38 | `ui_boot` | — | `ui_boot` | Bootstrap data (appearance, close action, geometry, language, version, PID) |
| 39 | `ui_shutdown` | `{reason: "quit" \| "power_off"}` | `done` | Compatibility bridge quit request: the Engine runs its shutdown flow |

Notes:

- The expected success payload is the contract between the stage 4 Engine implementation and the stage 5 Bridge mapping. Long-running operations return `task_accepted` (`{task_id}`); progress and terminal states arrive via `task_update` events, and failures carry a structured `TaskState.error`.
- Cancellation: `CancelTarget` is `{"kind":"request","id":<request_id>}` or `{"kind":"task","id":"<task_id>"}`; `CancelAck.outcome` is one of `cancelled`, `not_found`, `already_completed`, `too_late_runs_to_completion`, `unknown`.
- `ShutdownReason`: `client_exit`, `user_quit`, `update`, `session_end`, `system_end`, `unknown`.
- 33–39 are the UI compatibility bridge requests added in stage 5: `dx-shell` asks the Engine over IPC to run the former `gui.rs` bridge actions, keeping front-end command names and return structures unchanged. They are not domain interfaces; domain integration uses 1–32.

## 6. Response catalog (17 success payloads + error)

A response `payload` is either `{"data": {...}}` or `{"error": {...}}`; exactly one of `data`/`error` must be present (`Response::validate()`). Success payloads are tagged by `"type"`:

| `type` | DTO | Purpose |
| --- | --- | --- |
| `hello` | `HelloAck` | Handshake result |
| `snapshot` | `Snapshot` | Full state snapshot (with `rev`) |
| `engine_status` | `EngineStatus` | Engine status |
| `done` | — | Success without payload (reset settings, stop session, …) |
| `task_accepted` | `TaskAccepted{task_id}` | Long-running task accepted |
| `cancel` | `CancelAck{outcome}` | Cancellation outcome |
| `settings` | `SettingsSnapshot{revision, values}` | Settings document |
| `device_list` | `DeviceList` | Device list |
| `display` | `DisplayState` | Virtual display state |
| `session` | `SessionState` | Session state |
| `update` | `UpdateState` | Update state |
| `announcements` | `AnnouncementsState` | Announcement state |
| `task` | `TaskState` | Task state |
| `logs` | `LogsPage` | Log page |
| `diagnostic` | `DiagnosticReport` | Diagnostic report |
| `ui` | `UiReply{value}` | Compatibility bridge payload (`ui_snapshot`/`ui_logs`/`ui_act` return value handed to the front end verbatim) |
| `ui_boot` | `UiBootReply{dark, close_action, geometry, lang, version, pid, started_at_ms}` | Bootstrap data |

## 7. Event catalog (11)

An event `payload` is `{"event": "<wire name>", ...}`; the envelope has `request_id = 0` and a non-zero `seq` that is strictly increasing per connection.

| `event` | Payload | Delivery | Purpose |
| --- | --- | --- | --- |
| `engine_state` | `{lifecycle, snapshot_rev, active_tasks}` | `must_deliver` | Engine lifecycle change |
| `task_update` | `{task: TaskState}` | terminal `must_deliver`; otherwise `coalesce(task_progress)` | Task progress/terminal state |
| `device_changed` | `DeviceList` | `must_deliver` | Device list changed |
| `display_changed` | `DisplayState` | `must_deliver` | Virtual display state changed |
| `session_changed` | `SessionState` | `must_deliver` | Session state changed (no metrics) |
| `metrics` | `{session: SessionStats, snapshot_rev, timestamp_ms}` | `coalesce(metrics)` | ~10 Hz live metrics, latest value kept |
| `update_changed` | `UpdateState` | `must_deliver` | Update flow state changed |
| `announcements_changed` | `AnnouncementsState` | `must_deliver` | Announcement state changed |
| `logs` | `LogBatch{entries, dropped}` | `coalesce(logs)` | Log lines, bounded coalescing with drop count |
| `ask_changed` | `AskState` | `must_deliver` | Pending ask prompts changed |
| `ui` | `UiEvent{kind, data}` | `must_deliver` | UI notice: `theme_changed{data.dark}`, `quit`, `hidden_to_tray`, `shown`, `max_changed{data.maximized}` |

`EventDelivery`: `must_deliver` (never dropped; back-pressure when the queue is full), `coalesce(key)` (same key merged, latest value kept), `droppable` (may be dropped). State changes during a disconnect are not replayed: a reconnecting UI recovers them from the snapshot `rev`.

## 8. DTO catalog

All DTOs ignore unknown fields; new optional fields carry `#[serde(default)]` (or `default + skip_serializing_if`); enums use `#[serde(rename_all = "snake_case")]` with `#[serde(other)] Unknown` fallback. DTOs never contain internal handles, pointers or UI copy.

| DTO | Fields |
| --- | --- |
| `EngineInfo` | `version, pid, started_at_ms` |
| `EngineLifecycle` | `starting, ready, draining, stopping, stopped, unknown` |
| `EngineStatus` | `lifecycle, info, snapshot_rev, capabilities, active_tasks, session_running` |
| `ClientInfo` | `name, version, pid` |
| `HelloAck` | `engine, protocol, capabilities, snapshot_rev` |
| `DeviceState` | `connected, offline, unauthorized, connecting, unknown` |
| `DeviceSummary` | `serial, state, model?, android_version?, screen_width?, screen_height?, selected` |
| `DeviceList` | `devices, updated_at_ms` |
| `DisplayMode` | `width, height, refresh_hz, label` |
| `DisplayState` | `attached, display_id?, mode?, vdd_installed?, available_modes, updated_at_ms` |
| `SessionPhase` | `idle, starting, streaming, stopping, error, unknown` |
| `SessionStats` | `fps, target_fps, latency_ms?, bitrate_kbps, frames_sent, dropped_frames, last_frame_at_ms?` |
| `SessionState` | `phase, running, device_serial?, mode?, encoder?, stats, error?, updated_at_ms` |
| `SettingsValues` | `serde_json::Map<String, Value>` (setting keys are strings, values match `settings.json`) |
| `SettingsSnapshot` | `revision, values` |
| `AnnouncementLevel` | `info, important, warning, unknown` |
| `AnnouncementItem` | `id, level, title, title_en?, body, body_en?, link?, link_text?, link_text_en?, published_at, pinned, read` |
| `AnnouncementsState` | `enabled, items, unseen, last_check_ms?, last_error?, fetched_at_ms?` |
| `UpdatePhase` | `idle, checking, up_to_date, available, downloading, ready_to_install, installing, error, unknown` |
| `UpdateProgress` | `downloaded, total?` |
| `UpdateState` | `phase, current_version, latest_version?, notes?, release_url?, progress?, error?, checked_at_ms?` |
| `TaskPhase` | `queued, running, waiting_for_input, succeeded, failed, cancelled, timed_out, unknown` |
| `TaskProgress` | `current, total?, message?` |
| `TaskState` | `task_id, kind, phase, progress?, error?, started_at_ms, updated_at_ms` |
| `TaskAccepted` | `task_id` |
| `CancelTarget` | `{"kind":"request","id":u64}` or `{"kind":"task","id":String}` |
| `CancelOutcome` | `cancelled, not_found, already_completed, too_late_runs_to_completion, unknown` |
| `CancelAck` | `outcome` |
| `LogLevel` | `debug, info, warn, error, unknown` |
| `LogSource` | `engine, ui, unknown` |
| `LogEntry` | `timestamp_ms, level, source, text` |
| `LogBatch` | `entries, dropped` |
| `LogsPage` | `entries, next_before_ms?` |
| `DiagnosticStatus` | `pass, warn, fail, skipped, unknown` |
| `DiagnosticEntry` | `name, status, summary, detail?` |
| `DiagnosticReport` | `kind, entries, generated_at_ms` |
| `AskOption` | `value, label, primary, destructive` |
| `AskPrompt` | `prompt_id, kind, title, body, options, default_choice?` |
| `AskState` | `prompts` |
| `Snapshot` | `rev, engine, settings, devices, display, session, update, announcements, ask` |
| `UiLogsRequest` | `since` |
| `UiActRequest` | `name, payload` |
| `UiEventRequest` | `event, payload` |
| `UiGeometry` | `x, y, width, height, maximized` |
| `UiGeometryRequest` | `geometry` |
| `UiShutdownReason` | `quit, power_off` |
| `UiShutdownRequest` | `reason` |
| `UiReply` | `value` |
| `UiBootReply` | `dark, close_action, geometry, lang, version, pid, started_at_ms` |
| `UiEvent` | `kind, data` |

`?` marks an `Option`. `Snapshot.rev` is the Engine state revision: it increases on every state change, matches `snapshot_rev` in events, and a UI that sees a gap or a discontinuous `rev` fetches a fresh snapshot.

## 9. Error codes and error object

`ProtocolError{code, message, context?}`: `code` is a stable enum and the only value the UI branches on; `message` is a short English diagnostic for logs/tests, not user-facing copy; `context` is optional structured diagnostics (`operation?`, `field?`, `task_id?`, `retryable`, `retry_after_ms?`, `version?`) and never contains sensitive paths, credentials or system information. `ErrorCode::is_retryable()` is `true` for `busy`, `resource`, `ipc`, `timeout`; `ProtocolError::is_retryable()` is also `true` when `context.retryable == true`.

| `code` | Meaning | Typical case |
| --- | --- | --- |
| `invalid_argument` | Malformed parameter or frame | Envelope validation failure, unknown `method`, wrong field type |
| `not_found` | Target does not exist | Unknown task/device/announcement id |
| `busy` | Resource is occupied | A session is already running, single-instance conflict |
| `permission` | Insufficient privilege | Driver install / system operation denied |
| `resource` | Resource missing or exhausted | No capture source, ports exhausted |
| `ipc` | Connection/pipe failure | Disconnect, write failure, oversized frame |
| `internal` | Unexpected Engine failure | Unclassified internal error |
| `version_incompatible` | Protocol version not supported | Handshake version outside the support window |
| `cancelled` | Request or task cancelled | `cancel` took effect |
| `timeout` | Request or task timed out | Waiting for a device/command timed out |
| `unknown` | Unknown value | Unknown error code from a newer peer |

## 10. Protocol examples

Handshake request:

```json
{
  "protocol_version": { "major": 1, "minor": 0 },
  "request_id": 1,
  "kind": "request",
  "payload": {
    "method": "hello",
    "params": {
      "client": { "name": "DroidExtend.UI", "version": "3.3.2", "pid": 1234 },
      "capabilities": ["device_management", "projection", "settings", "announcements", "updates"],
      "protocol_version": { "major": 1, "minor": 0 }
    }
  }
}
```

Handshake response:

```json
{
  "protocol_version": { "major": 1, "minor": 0 },
  "request_id": 1,
  "kind": "response",
  "payload": {
    "data": {
      "type": "hello",
      "engine": { "version": "3.3.2", "pid": 5678, "started_at_ms": 1798041600000 },
      "protocol": { "major": 1, "minor": 0 },
      "capabilities": ["device_management", "projection", "settings", "announcements", "updates"],
      "snapshot_rev": 12
    }
  }
}
```

Incompatible response (`payload` is `{"error": {...}}`):

```json
{
  "protocol_version": { "major": 1, "minor": 0 },
  "request_id": 1,
  "kind": "response",
  "payload": {
    "error": {
      "code": "version_incompatible",
      "message": "protocol 2.0 is incompatible with 1.0 (install matching UI and Engine builds)",
      "context": {
        "operation": "hello",
        "retryable": false,
        "version": {
          "local": { "major": 1, "minor": 0 },
          "peer": { "major": 2, "minor": 0 },
          "guidance": "incompatible_builds"
        }
      }
    }
  }
}
```

Write request with an idempotency key:

```json
{
  "protocol_version": { "major": 1, "minor": 0 },
  "request_id": 2,
  "kind": "request",
  "task_id": null,
  "seq": null,
  "timestamp": null,
  "idempotency_key": "settings-7",
  "payload": { "method": "settings_update", "params": { "changes": { "fps": 60 } } }
}
```

Event:

```json
{
  "protocol_version": { "major": 1, "minor": 0 },
  "request_id": 0,
  "kind": "event",
  "seq": 42,
  "payload": {
    "event": "metrics",
    "session": {
      "fps": 58.2, "target_fps": 60, "latency_ms": 5.1, "bitrate_kbps": 8120,
      "frames_sent": 1200, "dropped_frames": 3, "last_frame_at_ms": 1798041600123
    },
    "snapshot_rev": 12,
    "timestamp_ms": 1798041600123
  }
}
```

## 11. Tests and verification

- 46 unit tests: version parsing / support window / negotiation matrix; capability deduplication, intersection/union and unknown-capability fallback; error codes and retryability; upgrade guidance; envelope validation and codec; request/response/event names and delivery policies; DTO round trips and backward compatibility (missing fields, unknown fields, unknown enums).
- 10 wire-format integration tests in `tests/wire.rs`: every request/response/event round-trips through JSON, `event_delivery_policies_are_stable`, `unknown_fields_are_ignored_end_to_end`, `unknown_enum_values_degrade_to_unknown_end_to_end`, `version_negotiation_matrix`, `incompatible_handshake_yields_structured_error_with_guidance`, `error_codes_cover_the_documented_set`, `envelope_validation_errors_use_invalid_argument`, etc.
- 1 doc test (the `lib.rs` example).
- Results: `cargo test --offline -p dx-engine-protocol` → 46 + 10 + 1 passed, 0 failed; `cargo clippy --offline -p dx-engine-protocol --all-targets -- -D warnings` passes; `cargo fmt --check` passes; `cargo xtask verify-version` passes (3.3.2, versionCode 86, 25 version literals).
- `dx-engine-protocol/Cargo.toml` depends only on `serde` and `serde_json`; there are no `dx-protocol` references in the crate.

## 12. Differences from stage 1 §7

1. Request/response/event wire names are flat `snake_case` (`settings_get`, `task_update`, …), not dotted hierarchy names.
2. Refined fields: `Snapshot` carries `rev, engine, settings, devices, display, session, update, announcements, ask`; `DeviceSummary` includes screen size; `DisplayState` includes `available_modes`; `SessionState` includes `stats` (`SessionStats`).
3. Announcement DTOs follow the existing `AnnouncementsState`/`AnnouncementItem` fields (`enabled/unseen/last_error/fetched_at_ms`, `pinned/read/title_en/body_en/link_text_en`); the stage 4 UpdateService converts directly.
4. Error codes add `unknown` (fallback for unknown codes); the task event is `task_update` (terminal states `must_deliver`, non-terminal coalesced as `task_progress`); log events are `logs`, update events are `update_changed`, announcement events are `announcements_changed`.
5. `engine_shutdown` is a regular request returning `done`; lifecycle progress is visible through `engine_state` events and `EngineState`; there is no separate `shutdown_ack` payload.
6. Stage 5 adds 7 `ui_*` compatibility bridge requests (`ui_snapshot`/`ui_logs`/`ui_act`/`ui_event`/`ui_geometry`/`ui_boot`/`ui_shutdown`), 2 response payloads (`ui`/`ui_boot`) and 1 event (`ui`); the `ui` request/response/event payloads are the old JS bridge JSON and are not modelled as domain DTOs.
7. Stage 7: `UiBootReply` gains `started_at_ms` with a default (Engine process start time, Unix ms); the protocol version stays 1.0 and old peers default it to 0.
