# Stage 3: IPC transport layer dx-ipc

> Basis: *DroidExtend dual-process split and interface design stage tasks (revision v2)* §5; protocol baseline [ENGINE_PROTOCOL.en.md](ENGINE_PROTOCOL.en.md). Chinese version: [STAGE23_IPC.md](STAGE23_IPC.md).

## 1. Scope and boundaries

- New crate `rust/dx-ipc`: the UI ↔ Engine transport layer over Windows Named Pipes — framing, client/server, request/response matching, event queue, timeouts, cancellation, disconnects, reconnect and peer verification.
- Depends only on `dx-engine-protocol` (envelope, requests, responses, events) and `serde_json`; no business crate, no WebView/window library, no async runtime. The concurrency model is blocking threads with explicit timeouts.
- Windows only (non-Windows hits `compile_error!`); handles, overlapped I/O and security descriptors are implemented in `transport.rs` with Win32 FFI; no `windows`/`windows-sys` dependency.
- Out of scope: the Engine process entry, service layer and handshake orchestration (`Hello` negotiation and post-reconnect snapshot are done by the Engine/UI callers in stages 4/5), and video/high-frequency channels (decision in stage 6).

## 2. Module layout

| File | Content |
| --- | --- |
| `src/transport.rs` | `PipeListener`/`PipeStream`, SID-only DACL, `current_user_sid()`, `default_pipe_name()`, `validate_pipe_name()`, overlapped read/write, `shutdown()`, `server_peer()`/`client_peer()` |
| `src/framing.rs` | `u32 LE` length prefix + UTF-8 JSON envelope; `FrameReader` handles partial reads/writes, EOF and interrupts; length checked before encoding and decoding |
| `src/connection.rs` | `Connection`, `Transport` trait, reader thread, `InboundQueue`, `IpcStats`, `fail()` |
| `src/pending.rs` | `PendingTable` (bounded, matched by `request_id`, timeouts, `fail_all`) and `PendingWaiter` |
| `src/events.rs` | `EventQueue` (bounded), `EventFrame`, `PushOutcome`, per-class coalescing/dropping/backpressure |
| `src/client.rs` | `ClientConfig`, `IpcClient`: connect, `call*`, `next_event`, `reconnect`, `close`, `stats` |
| `src/server.rs` | `ServerConfig`, `IpcServer`: bind, accept thread, connection limit, `accept`, `shutdown`, `active_connections` |
| `src/limits.rs` | `IpcLimits`, defaults, `validate()` |
| `src/error.rs` | `IpcError`: classification, `retryable`, `is_disconnected`, source chain |
| `src/lib.rs` | Re-exports and `CRATE_NAME`/`RESPONSIBILITY`/`VERSION` |
| `tests/pipe.rs` | Real named-pipe integration tests (13) |

## 3. Pipe naming, ACL and security boundary

- Default pipe name: `\\.\pipe\DroidExtend.Engine.<current user SID>` (`default_pipe_name()`); tests and diagnostics may use `\\.\pipe\DroidExtend.*`. `validate_pipe_name()` accepts only the `\\.\pipe\` prefix, no extra backslash and a bounded length.
- The first server instance is created with `FILE_FLAG_FIRST_PIPE_INSTANCE`, so a second Engine cannot bind the same name; further instances are created one by one (`PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT`).
- The security descriptor grants full access only to the current user SID (`D:P(A;;GA;;;<SID>)`) and sets `PIPE_REJECT_REMOTE_CLIENTS`, rejecting remote clients by default.
- Peer verification: after `accept`, the server reads the client PID (`GetNamedPipeClientProcessId`), opens the process token, takes its `TokenUser` SID and compares it with the current user SID; a different user or a failed check closes the pipe and logs/counts `rejected_peer`. The client verifies the server PID's token SID the same way and exposes the result through `peer()`.
- No arbitrary command execution, file access or process launch interface is exposed; the wire carries only `dx-engine-protocol` typed envelopes, and unknown/invalid envelopes disconnect with a protocol error.

## 4. Framing and limits

- Frame = `u32 LE` length prefix + UTF-8 JSON (`Envelope`, validated by `dx-engine-protocol`). Default maximum payload is 8 MiB (`DEFAULT_MAX_FRAME_BYTES`), configurable via `IpcLimits`.
- The reader reads the prefix first and checks the limit: an oversized frame is never read past its prefix and fails with `FrameTooLarge { len, max }`, then disconnects and logs. A frame that is too short or invalid JSON/envelope fails with `InvalidFrame` or `Protocol(ProtocolError)`.
- Both directions loop over partial completion and interrupts; a write lock serialises whole-frame writes so two frames never interleave. A closed peer yields `Disconnected`.
- Defaults (`IpcLimits::default()`):

| Limit | Default |
| --- | --- |
| `max_frame_bytes` | 8 MiB |
| `max_pending_requests` | 64 |
| `max_event_queue` | 256 |
| `max_connections` | 2 (1 UI + 1 diagnostic) |
| `max_inbound_requests` | 64 |
| `request_timeout` | 30 s |
| `connect_timeout` | 3 s |

`validate()` rejects zero, too small or out-of-range limits (`InvalidConfig`).

## 5. Connection and concurrency model

- Per connection, one reader thread blocks on the pipe and dispatches decoded frames:
  - `response` → completes the waiter in `PendingTable` matched by `request_id`; unmatched responses (late or duplicate) are only counted and logged and do not break the connection;
  - `event` → pushed into the bounded `EventQueue`;
  - server-side `request` → pushed into the bounded `InboundQueue` and taken by the Engine via `Connection::recv_request(timeout)`; cancel requests are answered by the server with a `CancelAck` reflecting `CancelRequest.target` (`Request(RequestId)` or `Task(TaskId)`) and the protocol `CancelOutcome` meanings (`Cancelled` / `NotFound` / `AlreadyCompleted` / `TooLateRunsToCompletion`).
- A mutex serialises whole-frame writes; responses and events share the pipe, but the reader thread dispatches independently, so events never block response matching.
- Client API: `IpcClient::connect(config)` / `connect_default()`, `call`, `call_timeout`, `call_with_key` (idempotency key), `call_data`, `next_event(timeout)`, `reconnect()`, `close()`, `is_connected()`, `peer()`, `stats()`.
- `IpcStats` (per connection) counts sent/matched/late/duplicate responses and event enqueued/coalesced/dropped/backpressure plus `last_error`; `ServerStats` counts accepted/rejected connections and handshakes.

## 6. Event channel (bounded queue + per-class policy)

- Delivery policy comes from `dx-engine-protocol` (`Event::delivery()`):
  - `Coalesce`: when full, replaces an unconsumed event of the same class (keeps the newest); the queue does not grow;
  - `Droppable`: when full, drops the new event and counts `dropped`;
  - `MustDeliver`: when full, the producer blocks until the consumer makes room (backpressure), never dropping or reordering.
- `next_event(timeout)` returns `EventFrame { seq, event }` in enqueue order; after the queue is closed (disconnect/close) blocked readers wake up with `Disconnected`.
- Every event beyond the maximum queue length is handled by one of the three policies; there is no unbounded growth.

## 7. Timeouts, cancellation, disconnects, reconnect

- Request timeout: `call_timeout` or the default `request_timeout`; the entry is removed from `PendingTable` and the call returns `IpcError::Timeout { request_id, after_ms }`; later responses are ignored and counted as `late_responses`.
- Cancellation: the caller sends `Request::Cancel` with a `target`; the server replies with `ResponseData::Cancel(CancelAck { outcome, .. })`, where `outcome` distinguishes cancelled, not found, already completed and too late (runs to completion).
- Disconnect (peer closed, process exit, pipe error, oversized frame, protocol error): `Connection::fail()` records only the first reason, then `PendingTable::fail_all()` fails every in-flight request with `IpcError::Disconnected` and closes the event queue; `stats.last_error` keeps the original reason (e.g. the frame-limit reason) and is not overwritten by a reactive local close.
- Reconnect: `IpcClient::reconnect()` drops the old connection and opens a new one (stats restart); the handshake (`Hello`/version negotiation) and `Snapshot` fetch are redone by the caller (the stage 5 UI Bridge).

## 8. Error model (`IpcError`)

| Class | Variants |
| --- | --- |
| Transport/pipe | `Io { context, message }`, `Disconnected`, `Pipe(String)` |
| Timeouts | `Timeout { request_id, after_ms }`, `ConnectTimeout { pipe_name, after_ms }` |
| Frame/protocol | `FrameTooLarge { len, max }`, `InvalidFrame(String)`, `Protocol(ProtocolError)` |
| Peer-returned | `Remote(ProtocolError)` (`source()` chain points at the protocol error) |
| Local constraint/security | `PeerRejected(String)`, `PendingFull { .. }`, `InvalidConfig(String)` |

## 9. Tests

- Unit tests (23): length-prefix round trip, partial read/write and interrupt reassembly, truncated frame/bad prefix/oversized frame (payload never read), invalid envelope, queue coalesce/drop/backpressure/close wake-up, `PendingTable` match/timeout/full/`fail_all`, pipe-name validation, SID shape, default and invalid limits, error classification.
- Real named-pipe integration tests (`tests/pipe.rs`, 13):
  1. `snapshot_round_trip_and_peer_identity` — text/byte round trip, server business thread, snapshot request and peer identity;
  2. `fragmented_frames_are_reassembled_and_answered` — hand-split frames (including across the length prefix);
  3. `concurrent_requests_are_matched_to_their_waiters` — concurrent requests from several threads each get their own response;
  4. `timed_out_request_is_removed_and_late_response_is_unmatched` — late response after timeout is ignored, connection stays usable;
  5. `oversized_frame_disconnects_the_connection` — server rejects and disconnects, `last_error` keeps the reason;
  6. `events_are_coalesced_and_must_deliver_events_are_kept_in_order` — coalescing and must-deliver ordering;
  7. `must_deliver_events_apply_backpressure_instead_of_dropping` — backpressure without loss for must-deliver events;
  8. `max_connections_are_enforced_and_freed_when_a_connection_closes` — connection cap and slot release on close;
  9. `missing_server_times_out_and_busy_pipe_name_is_rejected` — connect timeout with no server, duplicate bind rejected;
  10. `dropping_the_server_fails_pending_requests_and_client_reconnects` — server death fails all pending requests and the client reconnects with fresh stats;
  11. `duplicate_responses_are_ignored_and_do_not_break_the_connection` — mismatched/duplicate response detection;
  12. `cancel_request_returns_a_cancel_ack_and_idempotency_key_reaches_the_server` — cancel outcome and idempotency-key pass-through;
  13. `too_many_pending_requests_are_rejected_locally` — local in-flight request cap.
- Acceptance: `cargo test -p dx-ipc` green (23 + 13, 0 failed); `cargo clippy -p dx-ipc --all-targets -- -D warnings` clean; `cargo fmt --all --check` clean.

## 10. Interfaces left for later stages

- Stage 4 (Engine): bind `default_pipe_name()` with `IpcServer::bind(ServerConfig)`, start a dispatch thread per accepted connection, take requests from `Connection::recv_request`, call the service layer and send response/event envelopes with `Connection::send(&Envelope)`; the Engine entry owns lifecycle and `shutdown()`.
- Stage 5 (UI): connect with `IpcClient::connect`, negotiate version and capabilities with `Hello`, then fetch `Snapshot`; drive the event loop with `next_event`; after a disconnect run `reconnect()` + handshake + snapshot again.
