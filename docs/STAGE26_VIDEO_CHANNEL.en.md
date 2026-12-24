# Stage 6: Video and High-Frequency Data Channel Conclusion

> Basis: *DroidExtend Dual-Process Split and Interface Design Stage Tasks (Revision v2)* §8 (Stage 6); architecture baseline [STAGE21_ARCHITECTURE.md](STAGE21_ARCHITECTURE.md) (§8 data flow, decision D7); protocol baseline [ENGINE_PROTOCOL.md](ENGINE_PROTOCOL.md); preceding stage [STAGE25_UI_BRIDGE.md](STAGE25_UI_BRIDGE.md). Chinese version: [STAGE26_VIDEO_CHANNEL.md](STAGE26_VIDEO_CHANNEL.md).

## 0. Summary

- **The default conclusion of D7 stands**: no new video data channel is introduced, and the UI does not show a live video preview. The video path remains "capture/encode inside the Engine → TCP `StreamServer` (`127.0.0.1:27183`) → `adb reverse` → phone MediaCodec". IPC (the named pipe) carries only control, state, metrics, tasks, logs and announcements as JSON messages; **no video frame is transported over IPC, relayed through the UI, or copied as raw frames**.
- **IPC overhead at ~10 Hz state/metrics frequency is negligible** (debug build, so an upper bound on cost):
  - Transport layer (real named pipe + real `dx-engine-protocol` envelopes, 10 s per phase): `Event::Metrics` (285 B) one-way latency p50 232 µs / p99 499 µs / mean 249 µs (n=100); `UiSnapshot` (real snapshot payload 3050 B → 3091 B envelope) 10 Hz round trip p50 418 µs / p99 774 µs (n=100); under a **10 Hz mixed load**, request round trip p50 354 µs / p99 639 µs and event latency p50 246 µs / p99 449 µs, with 0 drops, 0 coalescing and 0 timeouts.
  - Real engine (`Engine` + headless `GuiBackend` + `EngineServer`): `UiSnapshot` response **3138 B**, 10 Hz round trip p50 1.40 ms / p99 2.18 ms; the UI's actual polling cadence (300 ms, [`remote.rs`](../rust/dx-shell/src/remote.rs)) p50 1.29 ms; `EngineStatus` (350 B) 10 Hz round trip p50 402 µs. Over the run: 113 frames in / 113 frames out, **largest single frame 3138 B**, frames matching requests one-to-one (`responses_matched = requests_sent = 113`, `events_enqueued = 0`).
  - Total 10 Hz mixed state traffic is about **34 KB/s (~0.27 Mbit/s)**; pushing an 8 Mbit/s, 60 fps video stream through IPC (base64 + JSON envelope) would cost roughly **1.06 MB/s (~8.5 Mbit/s), about 31× the state traffic and 60 more messages per second**, and the protocol layer has no binary frame type.
- **Shared memory / D3D sharing / a dedicated data channel are not needed at this stage**: there is no preview requirement and the state frequency is low (at most 10 Hz, 34 KB/s, sub-millisecond to 2 ms round trips). Re-evaluation is warranted only if a new "live preview in the UI" requirement appears **and** measurement shows copying/decoding is a visible bottleneck (thresholds in §7).
- **Proof that no frame crosses IPC**: the dependency graph (`dx-session` / `dx-media` / `dx-input` / `dx-protocol` depend on none of `dx-ipc` / `dx-engine-protocol` / `dx-engine`), the code path (`spawn_pump` in `dx-session/src/session.rs` → `server.put(&units)` → TCP), the protocol types (no binary frame field), the runtime benchmark statistics (max frame 3138 B, all matching requests) and the existing TCP loopback tests together establish it (§5).
- This stage is **documentation-only**: no runtime code, protocol, frontend or dependency manifest was changed; only two `#[ignore]` benchmark tests and the raw data under `docs/bench/stage26/` were added, plus this report and the README/log sync.

## 1. Scope and Boundaries

Key points of task v2 §8:

- Default conclusion (D7): the UI does not show a live video preview; video goes from the Engine's FFmpeg encode → `adb reverse` → phone, never through IPC.
- Forbidden: transporting live video frames over JSON IPC; making the UI a video relay; needlessly copying raw frames between UI and Engine; introducing GPU sharing without performance testing.
- Evaluation items: whether a UI preview is needed; whether a preview can use the existing output path; whether shared memory / D3D sharing / a dedicated data channel is necessary; buffer ownership and release; resource reclamation when the Engine crashes or the UI closes.
- Deliverables: data-flow architecture diagram, conclusion and rationale, IPC performance data at state/metrics frequency (~10 Hz), thresholds for adding a preview in the future, proof that no frame crosses IPC (code review + logs/packet capture).
- Acceptance: written conclusion, data-flow diagram, performance data, review evidence.

This stage follows "a written conclusion is sufficient": two manual benchmarks were added (`#[ignore]`, so they compile but do not enter regular test timing), three raw JSON files were saved (environment, transport layer, real engine), and this report, its English counterpart, the README and the changelog were written or synced. **No** runtime code, wire protocol, frontend page or installer was changed, and **no** real projection was started or user device connected.

## 2. Data-Flow Architecture Diagram

```text
Windows host (same administrator session)
┌──────────────────────────── Engine process (dx-engine / DroidExtend.Engine.exe)────────────────────────────┐
│                                                                                                           │
│  dx-media capture/encode (ffmpeg child process or DroidCapture.exe sidecar)                                 │
│       │ stdout: H.264 Annex-B access units                                                                  │
│       ▼                                                                                                   │
│  dx-media::annexb parse / Annex-B framing → bounded frame queue (MediaCapture)                              │
│       │                                                                                                   │
│       ▼                                                                                                   │
│  dx-session: `dx-session-pump` thread  capture.get_units(PUMP_POLL)                                         │
│       │                                                                                                   │
│       ▼                                                                                                   │
│  dx-session::StreamServer::put(&units)   (single writer, per-connection write lock, non-blocking send +     │
│       │                                   deadline/budget checks)                                            │
│       │ TCP 127.0.0.1:27183 (DXS3/DXS2 handshake + `<IQ>` frame header + Annex-B payload)                  │
│       │                                                                                                   │
│  control/events (EventHub) ──▶ EngineServer (dx-ipc server) ◀── JSON requests/responses/events (named pipe) │
└───────┼───────────────────────────────────────────────────────────────────────────┼───────────────────────┘
        │ adb reverse tcp:27183 tcp:27183 (video tunnel; touch input uses its own port)  │
        ▼                                                                           │
   Android client: MediaCodec decode → Surface (the phone is the only display)          │
                                                                                        │
┌──────────────────────────── UI process (dx-app / DroidExtend.exe)──────────────────────┼───────────────────┐
│  Tao / Wry / WebView2 window · frontend page (8 settings pages, status cards, announcements)                     │
│      ⇅  window.ipc.postMessage ⇄ `__dxResolve` (shim.js, command names/shapes unchanged)                         │
│  dx-shell::remote: worker thread (dedicated IPC thread: read events / send requests / timeouts; tao event proxy │
│      to UI thread)                                                                                              │
│      ⇅  `IpcClient` (dx-ipc): hello → ui_boot → ui_snapshot (300 ms poll) / ui_act / ui_logs / events          │
└────────────────────────────────────────────────────────────────────────────────┴───────────────────────────┘
```

Key points:

- **Video plane**: capture/encode → `StreamServer` → TCP happens entirely inside the Engine process, then goes over `adb reverse` to the phone; the UI process holds no frames and neither decodes nor renders video.
- **Control/state plane**: the UI process talks to the Engine over the named pipe, and the content is all JSON requests/responses/events (state, ~10 Hz metrics, tasks, logs, announcements, `ui_*` bridge-compat requests). The two paths are physically separate (named pipe vs TCP); the Stage 6 review confirmed there is no crossing.

## 3. Evaluation Items, One by One

### 3.1 Is a UI preview needed? — No (D7 stands)

- Product shape: the phone is the only display; the UI is a settings/control centre (8 settings pages, status cards, announcements). Stage 5 introduced no video rendering into the frontend and has no preview widget.
- Cost/benefit: a preview would mean decoding another 1080p+ stream on the host (or a second encoder output), competing with capture/encode for CPU/GPU and the latency budget, directly conflicting with the Stage 9 resource goals — while the phone-side path would still have to stay.
- Conclusion: preview is not folded into the dual-process split; if it becomes necessary later, it is reviewed as an independent requirement (a new ADR) under the §7 thresholds, not enabled by default.

### 3.2 Can a preview use the existing output path? — Not directly

- What the existing path produces is a **compressed H.264 Annex-B stream**: `capture → StreamServer::put → TCP → adb reverse → phone MediaCodec`. The host has no decoder instance and no link that hands the picture back to the UI.
- Previewing in the UI would require a new host-side decode/present path (a new decoder plus a new data path) or the phone sending the picture back (worse: an extra upstream video channel). Neither is a zero-cost reuse of the existing output path.
- The existing path itself is healthy: `dx-session`/`dx-media` have zero dependency on IPC (§5.1), and the Stage 5 UI rework did not touch the video side.

### 3.3 Are shared memory / D3D sharing / a dedicated data channel needed? — None are needed at this stage

Rationale:

1. **No requirement**: the UI does not preview (§3.1).
2. **State/metrics frequency is low and IPC cost is negligible**: measured 10 Hz mixed load has sub-millisecond to 2 ms latency and about 34 KB/s of bandwidth (§4); even raising the poll rate from the UI's actual 3.3 Hz to 10 Hz, the real `UiSnapshot` (3138 B) round trip p99 is still only 2.18 ms (debug build).
3. **Putting frames through IPC is worse on every axis**:

| Traffic | Frequency | Size per message | Bandwidth (measured / estimated) |
| --- | --- | --- | --- |
| 10 Hz `UiSnapshot` (real 3138 B JSON response) | 10/s | 3.1 KB | ~31 KB/s |
| 10 Hz `Event::Metrics` (285 B envelope) | 10/s | 0.29 KB | ~2.9 KB/s |
| **Measured 10 Hz mixed total** | 20 msgs/s | — | **~34 KB/s (0.27 Mbit/s)** |
| Hypothetical video-over-IPC: 8 Mbit/s H.264, 60 fps, base64 + JSON envelope | 60 msgs/s | ~16.7 KB raw → ~22 KB | **~1.06 MB/s (~8.5 Mbit/s payload), ≈ 31× state traffic, 3× messages** |

4. **Protocol facts**: `dx-engine-protocol` depends only on `serde`/`serde_json`; there is no binary frame or blob type in `Request` / `ResponseData` / `Event` (no `Vec<u8>`/base64/blob field). Carrying frames would require a protocol change, and a JSON text protocol is inherently unfriendly to binary (base64 inflation ~33%, per-frame JSON serialisation/deserialisation, length-prefixed framing per frame).

Conclusion: video stays on the existing TCP path and IPC stays a pure JSON control/state plane; no shared memory, D3D sharing or dedicated data channel is introduced (consistent with D7).

### 3.4 Buffer ownership and release (code review)

- **Frame ownership chain**: capture/encode backend (ffmpeg child stdout or the `DroidCapture.exe` sidecar) → `dx-media` Annex-B parsing yields `AccessUnit`s, handed to the caller through a bounded queue in `MediaCapture` → the `dx-session-pump` thread (`spawn_pump` in `rust/dx-session/src/session.rs`) calls `capture.get_units(PUMP_POLL)` to get `Vec<AccessUnit>` → `StreamServer::put(&units)` (`rust/dx-session/src/server.rs`) writes synchronously on the current connection (each frame checks the `1..=max_unit` payload length; non-blocking `send` + `send_wait` slices + a `send_stall` budget) → returns `PutOutcome { sent, dropped_connection }`, after which `units` is released (dropped) by the pump thread.
- **Frames never appear in the UI process**: ownership is never shared across processes and frames never enter the `dx-ipc` encoder. The UI only gets numbers from the JSON snapshot (`capture_fps`/`send_mbps` etc., see the real 3138 B snapshot in §4.2).
- **Slow client / disconnect**: when `send_stall` expires or a write fails, `put` drops that connection and returns `dropped_connection=true` (without blocking the pump); with no connection `put` is a no-op and frames are not cached (no memory held for history frames).
- **Capture side**: the bounded queue in `dx-media` is released by `MediaCapture::stop()` when the capture backend stops or crashes; the capture backend is a separate child process, terminated by existing logic on session stop / Engine exit (Stage 5 did not change this path).
- **No shared memory/handles**: this stage's conclusion introduces no shared memory, D3D shared textures or extra channel, so there is no cross-process buffer ownership/release problem.

### 3.5 Resource reclamation when the Engine crashes or the UI closes

- **Normal UI close** (implemented in Stage 5): `EngineLink` sends `ui_shutdown { reason: quit|power_off }` → Engine `begin_shutdown`: Draining (reject new tasks) → task table `drain(grace)` → `cancel_all()` → Stopping → Stopped → `core.request_shutdown()`; sessions, capture and `StreamServer` are released by `GuiBackend::shutdown` inside the Engine via the existing stop path. If the Engine has no UI connection for the 30 s grace (e.g. the UI was force-killed), it enters the same shutdown flow on its own (D5).
- **Engine crash**: the video TCP connections break, the capture-backend child processes are cleaned up by the OS as the session stops / the parent disappears, and the `adb reverse` tunnel is restored by `keep_link` on the next session start (existing logic). On the UI side, `EngineLink` detects the disconnect → `Reconnecting` (backoff reconnect, starting a new Engine if needed) → after reconnecting it re-runs `hello/ui_boot/ui_snapshot` for a full snapshot. Pipe handles are closed by the OS on process exit; this stage added no resource-reclamation code.
- **No Job Object `KILL_ON_JOB_CLOSE`** (D7 / Stage 7 constraint), to avoid killing other DroidExtend components or user processes.
- Neither side needs to clean up shared memory/textures (there is none).

## 4. Measured IPC Performance at ~10 Hz State/Metrics Frequency

### 4.1 Method and Environment

- Environment (`docs/bench/stage26/env.json`): Windows 11 Home 10.0.26100 (64-bit), AMD Ryzen 9 8940HX (16 cores / 32 threads, 2401 MHz), 15.2 GB RAM, rustc/cargo 1.100.1, git `main` @ `324cddf` (Stage 5 commit), **dev (debug) profile**, `--offline`. Captured 2026-12-24 16:19 +08.
- Benchmark 1 — transport layer: `rust/dx-ipc/tests/metrics_bench.rs` (`#[ignore]`, run manually)
  - Real named pipe (`IpcServer::bind` + `IpcClient::connect`) + real `dx-engine-protocol` envelopes (requests, responses and events go through the full framing and protocol validation).
  - The server thread sends one `Event::Metrics` (`SessionStats`, 285 B envelope) every 100 ms; the client sends `Request::UiSnapshot` at 10 Hz (response payload 3050 B → 3091 B envelope, sized after the real 3138 B UI snapshot).
  - Three 10 s phases: A events only, B requests only, C mixed (request then event every 100 ms). Client and server are **two threads in the same process** (real pipe round trips; no WebView2, no UI thread).
  - Command: `DX_BENCH_SECS=10 DX_BENCH_REPLY_BYTES=3050 cargo test --offline -p dx-ipc --test metrics_bench -- --ignored --nocapture`
- Benchmark 2 — real engine: `rust/dx-engine/tests/ipc_traffic_bench.rs` (`#[ignore]`, run manually)
  - Real `Engine` + headless `GuiBackend` + real `EngineServer` + `IpcClient` (the same protocol path as the UI's `remote.rs` worker).
  - One `UiBoot` (page load); `UiSnapshot` at 10 Hz (5 s) and at the UI's actual cadence of 300 ms (10 times); `EngineStatus` at 10 Hz (5 s).
  - Command: `cargo test --offline -p dx-engine --test ipc_traffic_bench -- --ignored --nocapture`

### 4.2 Results

**Table 1: Transport-layer 10 Hz benchmark (`docs/bench/stage26/ipc_metrics.json`, 10 s per phase)**

| Phase / metric | Samples | min (µs) | p50 (µs) | p90 (µs) | p99 (µs) | max (µs) | mean (µs) |
| --- | --- | --- | --- | --- | --- | --- | --- |
| A `Event::Metrics` 10 Hz one-way latency | 100 | 145.5 | 232.3 | 346.4 | 498.8 | 517.3 | 248.8 |
| B `UiSnapshot` 10 Hz round trip | 100 | 273.3 | 417.9 | 591.8 | 773.9 | 917.5 | 445.3 |
| C mixed: request round trip | 100 | 204.3 | 353.9 | 498.1 | 638.8 | 914.1 | 370.9 |
| C mixed: event latency | 101 | 135.0 | 246.2 | 355.7 | 449.2 | 454.6 | 253.9 |

- Payloads: `event_wire_bytes` = 285 B; `reply_wire_bytes` = 3091 B (`reply_frame_bytes` = 3082 B).
- Connection stats: `frames_in` 402 / `frames_out` 201; `bytes_in` 695,556 B (avg 1730 B/frame); `bytes_out` 20,066 B (avg 99.8 B/frame); `requests_sent` 201, `responses_matched` 201, `responses_unmatched` 0, `requests_timed_out` 0; `events_enqueued` 201, `events_coalesced` 0, `events_dropped` 0.
- 10 Hz mixed bandwidth estimate: (3082 + 285) B × 10/s ≈ **33.7 KB/s ≈ 0.27 Mbit/s**.

**Table 2: Real-engine UI traffic (`docs/bench/stage26/engine_traffic.json`, 5 s per 10 Hz phase, 10 samples at 300 ms)**

| Measurement | Samples | min (µs) | p50 (µs) | p90 (µs) | p99 (µs) | max (µs) | mean (µs) | Response JSON size |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `UiBoot` | 1 | — | — | — | — | 151.8 | 151.8 | 102 B |
| `UiSnapshot` @10 Hz | 50 | 933.1 | 1397.5 | 1732.5 | 2182.7 | 2182.7 | 1403.4 | 3138 B |
| `UiSnapshot` @300 ms (actual UI cadence) | 10 | 1078.3 | 1290.0 | 1613.1 | 1628.2 | 1628.2 | 1359.0 | 3138 B |
| `EngineStatus` @10 Hz | 50 | 258.7 | 401.7 | 539.9 | 1043.0 | 1043.0 | 429.4 | 350 B |

- Connection stats: `frames_in` 113 / `frames_out` 113; `bytes_in` 217,800 B (avg 1927 B/frame); `bytes_out` 11,450 B; `requests_sent` 113, `responses_matched` 113, `requests_timed_out` 0; `events_enqueued` 0, `events_dropped` 0; `max_frame_bytes` **3138 B**.
- The UI's actual polling interval is 300 ms (3.3 Hz, `SNAPSHOT_INTERVAL` in `dx-shell/src/remote.rs`) plus event pushes; the ~10 Hz frequency required by Stage 6 is covered by the 10 Hz phases above, and with the real snapshot size the round trip is still within ~2 ms, far below the 100 ms period.
- **Note**: all of the above are debug-build, same-process / same-machine headless numbers and should be read as **upper bounds** (release builds were not measured in this stage; Stage 9 re-measures resources and performance).

### 4.3 Limitations

- The client and server in benchmarks 1 and 2 live in the same process (real pipe/envelopes, but not two independent processes); WebView2 rendering, GPU contention and disk/network background load were not layered on top; release-optimised builds were not measured; each phase was run once (10 s / 5 s).
- Only the three high-frequency message types `UiSnapshot` / `EngineStatus` / `Event::Metrics` were covered; low-frequency paths such as `ui_logs`, announcements and updates were not benchmarked separately (their frequency and volume are both smaller than the snapshot's).
- No system-level CPU/RSS/latency comparison was done (that belongs to Stage 9).

## 5. Proof That No Frame Crosses IPC

### 5.1 Code review (static dependency isolation + code paths)

- `cargo tree --offline -p <crate> -e normal`, measured on Stage 5 commit 324cddf:

| crate | depends on `dx-ipc` | depends on `dx-engine-protocol` | depends on `dx-engine` |
| --- | --- | --- | --- |
| `dx-session` (`StreamServer`, `spawn_pump`) | no | no | no |
| `dx-media` (capture, Annex-B, bounded queue) | no | no | no |
| `dx-input` (touch injection) | no | no | no |
| `dx-protocol` (PC↔Android wire protocol) | no | no | no |

  The normal dependencies of `dx-session` are only `dx-protocol`, `dx-device`, `dx-display`, `dx-media`, `dx-input`, `dx-core`; `dx-media` and `dx-input` depend only on `dx-core`; `dx-protocol` has no business dependencies. **Frame/input-related crates cannot call the IPC client or protocol types.**

- Frame sending path (code locations): in `spawn_pump` at `rust/dx-session/src/session.rs:647-674`, `capture.get_units(PUMP_POLL)` produces `units` which go straight to `server.put(&units)`; `StreamServer::put` in `rust/dx-session/src/server.rs` writes `<IQ>` frames on the current TCP connection (`127.0.0.1:<port>`, default 27183; `DXS3`/`DXS2` handshake). The path contains no `dx-ipc`/`dx-engine-protocol` symbol.
- Protocol types: `dx-engine-protocol` depends only on `serde`/`serde_json`; `Request` (39 variants), `ResponseData` and `Event` (11 variants) contain no video frame or binary blob field; `Event::Metrics` is only a stats structure (`SessionStats`).
- Process boundary: the video path runs inside the Engine process (`dx-session` is orchestrated by `GuiBackend`); the UI process depends only on `dx-core` + `dx-shell` + `dx-ipc` + `dx-engine-protocol`, so **there is no code path for a frame to enter the UI process**; the real `ui_snapshot` response is 3138 B (Table 2), JSON state only.

### 5.2 Runtime evidence

- **Pipe statistics from this stage's IPC benchmarks** (§4.2): the transport benchmark saw 402 frames in / 201 frames out with a largest single frame of 3082 B; the real-engine benchmark saw 113 frames in / 113 frames out with a largest single frame of 3138 B and an average of 1927 B/frame, **every inbound frame matching a request one-to-one** (`responses_matched == requests_sent`, `responses_unmatched = 0`, `events_enqueued = 0`) — not one frame was an unsolicited video frame or large object; total inbound bytes over 10 s were 695,556 B (~68 KB/s), and the real engine's 113 round trips totalled 217,800 B (~218 KB), consistent with "pure JSON state/snapshots".
- **Runtime evidence on the video side (existing tests, re-run and passing this stage)**:
  - `dx-session/tests/server_loopback.rs`: drives `StreamServer` over a real loopback TCP socket, `read_frame` reads `(stream_id, seq, payload)` frames, verifying that the handshake and `<IQ>` frames go over TCP only.
  - `dx-engine/tests/stage3_cli.rs`: synthetic Annex-B `replay_bytes()` runs the full "capture source → `dx-session-pump` → `StreamServer::put` → TCP" path via `session run --replay` (no IPC involved).
- Conclusion: **code review + dependency graph + protocol types + benchmark pipe statistics + existing TCP loopback tests** together prove video frames travel only over TCP/`adb reverse`, never through the named-pipe IPC, and are neither relayed nor copied by the UI.

## 6. What Did Not Change and Deviations

- No new external dependencies: the two benchmarks use only the existing `dx-ipc`, `dx-engine-protocol`, `dx-engine`, `dx-core` and `serde_json`; no `Cargo.toml` dependency list was changed.
- No runtime code, wire protocol, frontend or installer was changed; the new test files compile as part of `cargo test --offline --workspace` but do not execute because of `#[ignore]` (ignored count 4 → 6, suites 51 → 53, passed count unchanged at 1658).
- The debug numbers are upper bounds (§4.3); benchmarks 1 and 2 use same-process client/server rather than a cross-process stress test.
- The task v2 §8 item "IPC performance data at state/metrics frequency (~10 Hz)" is understood as the state/metrics channel and measured accordingly; **no** comparative benchmark was run with video frames through IPC (forbidden by D7 + the protocol has no binary frame support); §3.3 only uses a bandwidth estimate to show the order of magnitude of the cost.
- The user had earlier asked to stop after Stage 5 (m06129); after the user said "继续" (m07748) this stage was entered. Stage 6 stops here per the task order and does not automatically enter Stage 7.

## 7. Thresholds for Adding a UI Preview in the Future

Only when **all** of the following hold is it worth introducing shared memory / D3D sharing / a dedicated preview channel (i.e. departing from the default D7 conclusion via a new ADR):

1. **A clear product requirement**: a live preview must be visible in the host UI (not "nice to have"), and the phone-side path must stay;
2. **The IPC approach is measured unacceptable**: a benchmark that puts the **already-encoded** preview frames through IPC shows an unacceptable cost (for 8 Mbit/s, 60 fps that is about 1 MB/s and 60 messages/s, roughly 30× the current 10 Hz state traffic of 34 KB/s), and lowering the rate or coalescing snapshots cannot meet the requirement;
3. **Software copying becomes a visible bottleneck**: on the target machine (including 4K/120 fps or high-motion scenes), host-side decode + present (encoded frames over a local socket / copying) measures below 30 fps or adds more than 50 ms of end-to-end latency;
4. **There is a design and a review**: buffer ownership/release/crash reclamation, the security boundary (same user, same session only), and resource goals (CPU/GPU/RSS) compatible with Stage 9 metrics, endorsed by review; shared memory/D3D sharing would go through a new ADR as a "new channel".

Until then, keep: video only over `StreamServer` → `adb reverse` → phone; the UI only does control and state display. If the goal is merely a low-cost "is the picture moving?" indicator, the existing `UiSnapshot` already includes `capture_fps`/`send_mbps` statistics (3138 B @10 Hz, negligible cost) and no preview data is needed.

## 8. Deliverables and Verification

- Benchmark tests (`#[ignore]`, run manually):
  - `rust/dx-ipc/tests/metrics_bench.rs`: three-phase 10 Hz benchmark of `Event::Metrics` / `UiSnapshot` / mixed over a real named pipe with real protocol envelopes;
  - `rust/dx-engine/tests/ipc_traffic_bench.rs`: real-engine (`Engine` + headless `GuiBackend` + `EngineServer`) benchmark of `UiBoot` / `UiSnapshot` (10 Hz and 300 ms cadence) / `EngineStatus` (10 Hz).
- Raw data: `docs/bench/stage26/ipc_metrics.json`, `docs/bench/stage26/engine_traffic.json`, `docs/bench/stage26/env.json`.
- Documentation: `docs/STAGE26_VIDEO_CHANNEL.md`, `docs/STAGE26_VIDEO_CHANNEL.en.md`; progress sentence in `README.md` / `README.en.md` links Stage 6; `开发日志.md` §90 and `CHANGELOG.en.md` §90 synced.
- Gates (2026-12-24):
  - `cargo fmt --all` (`cargo fmt`) passed;
  - `cargo clippy --offline -p dx-ipc -p dx-engine --tests` warning-free;
  - `cargo test --offline --workspace` → exit 0, **53 suites / 1658 passed / 0 failed / 6 ignored**;
  - `cargo run --offline -p xtask -- check` → **PASS (53 suites; 1658 passed; 0 failed; 6 ignored)**.
- Acceptance mapping: written conclusion (§0, §3), data-flow architecture diagram (§2), performance data (§4) and review evidence (§5) are all provided.

## 9. Left for Stage 7

- Stage 7 extends the existing `EngineLink` with the lifecycle state machine (crash detection, restart backoff, logoff/shutdown/sleep handling, stale-pipe cleanup, PID/start time/version/exit reason written to logs and diagnostics). This stage's conclusion gives it its basis: IPC carries only JSON control/state traffic, and lifecycle events (`EngineState`/`TaskUpdate`/logs) and metrics (`Event::Metrics`) all sit on the same state plane with no video data involved.
