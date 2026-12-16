# DroidExtend Stage 3 Acceptance Report (Communication Protocol and Session Management)

> Date: 2026-12-17 | Baseline version: `3.0.0-beta.3` (Stage 3 implementation baseline); Stage 3 prerelease: `v3.0.0-beta.4` (auto-published, see §2.10) | Branch: `rust-rewrite` (base `9e448ae`; Stage 3 implementation commit `7526988`; wrap-up commit `e5f9886`; release commit `e327452`; stage tag `stage3-protocol-session` -> `7526988`; prerelease tag `v3.0.0-beta.4` -> `e327452`; CI run `49840877062` success) | Status: **Stage 3 implementation and real-device verification complete; prerelease `v3.0.0-beta.4` auto-published per user m54231; old 2.4.9 remains the stable release; Stage 4 awaits user instruction**.
> Chinese original: [阶段3-协议与会话.md](阶段3-协议与会话.md) (Chinese). Related documents: [Rust migration audit](RUST_AUDIT.en.md), [ADR](ADR.en.md), [Protocol freeze](PROTOCOL_FREEZE.en.md), [Feature compatibility freeze matrix](COMPAT_MATRIX.en.md), [Stage 2 acceptance report](STAGE2_ADB_ANDROID_DEVICE_MANAGEMENT.en.md), [Stage 3 verifier report](evidence/stage3/verifier-report.md).
> Evidence: `docs/evidence/stage3/`; real-run scratch directory: `D:/probe_test/stage3_real/` (not committed). Stage 3 adds the `dx-protocol`/`dx-session` implementations and the `dx-app proto`/`session` subcommands; it does not change `host/`, `android/`, or the old 2.4.9 installation; see §2.10/§2.11 for the prerelease and automatic release.

## 1. Conclusion

### 1.1 Overall verdict

- **PASS (verification complete; prerelease `v3.0.0-beta.4` auto-published per user m54231)**. Every Stage 3 scope item in audit §9.1 is landed: `dx-protocol` implements DXS3/DXS2 handshake, frame header/frame stream, uplink parsing, touch/scroll records, and the phone clock/latency pure model against the 438 frozen vectors; `dx-session` implements the single-writer `StreamServer` (non-blocking socket + independent logical timeout, fixing audit H4 shared socket timeout defect), explicit session state machine, `keep_link`, capture watchdog, stats line, and `ReplayCapture`; `dx-app proto` and `dx-app session run` provide reproducible CLIs; old `host/` is unchanged and the old 2.4.9 installation is untouched.
- **Rust tests**: `cargo test --workspace --all-targets --offline` **873 passed / 0 failed / 0 ignored** (33 test suites): `dx-core` 132 + Stage 1 contract 48, `dx-protocol` 3 + vectors 55 + Stage 3 contract 53 (111 total), `dx-device` 252 + Stage 2 contract 74, `dx-session` 75 + server loopback 17 + session behavior 6 + Stage 3 contract 59 (157 total), `dx-app` 59 + Stage 3 CLI 9 (68 total), `xtask` 16, 3 each in the 5 later skeleton crates (15). `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --offline -- -D warnings`, and `cargo run -p xtask --offline -- check` (33 suites / 873 passed) all pass.
- **Python tests**: `python -B -m unittest discover -s tests -t .` **259 tests OK** (207 existing + Stage 2 device interop 21 + release script 9 + Stage 3 session interop 22; the session/device interop modules skip when `dx-app.exe` is absent, per existing convention).
- **Independent verification**: `stage3-verifier` (task-29) verdict **PASS**, with no implementation defects found; it delivered 53 protocol contract tests, 59 session contract tests, 22 Python comparison/loopback tests, and the [verifier report](evidence/stage3/verifier-report.md); OBS-01..15, GAP-1..4, and UNVERIFIED items are recorded in §4.
- **Real-device results (old APK 2.4.9 interoperating with the new server)**: the Xiaomi tablet 24091RPADC (`d1de99c4`, Android 17 / SDK 37, old 2.4.9 vc65 installed) received **1567 frames / 92,408,786 B** in a 34 s session; before disconnect the stats line was "采集 60 fps · 发送 28.6 Mbps · 手机 收 60 fps / 显示 60 fps · 17 ms" (capture 60 fps · send 28.6 Mbps · phone receive 60 fps / display 60 fps · 17 ms), and after reconnect "采集 61 fps · 发送 28.3 Mbps · 手机 收 60 fps / 显示 60 fps · 15 ms" (capture 61 fps · send 28.3 Mbps · phone receive 60 fps / display 60 fps · 15 ms); `clients_total=2`, `reconnects=1`, `link.repairs=1`, `dropped=0`. The phone picture and HUD (`60 fps（屏 60 Hz）28.44 Mbps · 16 ms` (60 fps, panel 60 Hz) / `59 fps（屏 60 Hz）28.14 Mbps · 15 ms` (59 fps, panel 60 Hz)) are confirmed by screenshot evidence (§3.4).
- **Key defect found and fixed during the real-device phase**: `dx-session` initially used Unix epoch time for `host_now_us` in the handshake header, while frame stamps used the monotonic clock; the old APK aligned against `SystemClock.elapsedRealtimeNanos()` and computed a `behind` of about 1.797×10^12 ms, skipping every frame and repeatedly requesting keyframes (first test `shown_fps=1`). After switching to the same monotonic clock as frame stamps (`host_now_us = now_monotonic_ms() * 1000`, matching the `time.monotonic()` semantics of old `host/clock.py`), 60/60 and 15–18 ms were restored; the fix is recorded in §2.4.6 and §2.7.
- **Fake-phone matrix**: 9/9 scenarios passed (20 s stable stream, late hello 1.0 s/2.2 s, no hello, normal reconnect, slow client H4 2 s disconnect, capture stall recovery, capture process exit recovery, no client 4 s); results in `fake-matrix-results.json`.
- **Parallel comparison with old version**: Rust `proto header` output is byte-for-byte identical to old Python `struct.pack('<4sIIIQ', ...)` (`old-rust-header-compare.json` `equal=true`); the old Python `StreamServer` probe (`old-server-probe.json`) recorded the old header/frame count/uplink behavior as the dual-implementation comparison baseline.
- **Automatic release**: per m54231 "继续下一阶段 完成后自动发布" (continue to the next stage, auto-publish after completion), `tools/auto_release.py` completed the `3.0.0-beta.4` bump, gates, build, commit/push, prerelease upload, and API verification (top three lines `⚠️极度不建议更新该beta版`, 6 assets, `latest` still v2.4.9); stage tag `stage3-protocol-session` -> `7526988` and prerelease tag `v3.0.0-beta.4` -> `e327452` (release commit) are pushed; GitHub Actions `Rust CI` run `49840877062` on `e327452` is **success** (evidence `docs/evidence/stage3/github-actions-rust-ci-e327452.json`).
- **Old version unaffected**: the installed `D:/DroidExtend/DroidExtend.exe` hash is still `69A1AF1C…49CF1`, and `dist/DroidExtend.apk` (installed copy) is still `57D56F77…05A2` (vc65); Stage 3 did not change `host/`, `android/`, `tools/release.py`, or `.github/workflows/ci.yml`; after phone testing the device remains at 2.4.9 vc65 with reverse 27183/27184, with no leftover `DroidExtend`/`dx-app` processes.

### 1.2 Audit §9.1 Stage 3 scope and DoD mapping

| Requirement | Deliverable | Status | Evidence |
| --- | --- | --- | --- |
| `dx-protocol` frozen protocol test vectors all pass | `error.rs`/`video.rs`/`frame.rs`/`uplink.rs`/`touch.rs`/`clock.rs`; 438 vectors (video 70, uplink 122, touch 113, clock 133) tested item by item | Done | §2.2, §3.1, §3.3; `dx-protocol` 111 tests, verifier 53 tests, Python three-way comparison |
| `StreamServer` refactor: single writer, independent timeouts, no shared socket timeout (H4) | `server.rs`: non-blocking socket + logical deadlines (hello 1.6 s / hello_late 3.0 s / uplink 0.5 s / send_wait 0.25 s / send_stall 2.0 s); single-writer synchronous `put`; out-of-order/concurrent-write tests | Done | §2.3, §3.1, §3.5; 17 server loopback tests, H4 slow-client real-phone and fake-phone scenarios |
| Late hello, old APK DXS3 compatibility, complete stats | `hello` 32 B cap and late DXH1; DXS3/DXS2; `sent/dropped/bytes/clients/slow/send_ms`; handshake/uplink/disconnect logs | Done | §2.3, §3.3, §3.4; latehello/nohello fake phone, real-phone old APK |
| `dx-session` state machine, `keep_link`, capture watchdog | `state.rs`/`session.rs`/`keep_link.rs`/`watchdog.rs`/`stats.rs`/`capture.rs`/`replay.rs`; explicit states and event sequence; 2 s/6 s retry, 3 s first grace; stall 3 s, dead, recovery throttling | Done | §2.4, §3.1, §3.4, §3.5; 157 tests, real-phone keep-link, fake-phone stall/die |
| Disconnect/reconnect/late-hello/no-capture link-loss scenarios | Fake-phone 9 scenarios + real-phone reverse deletion/force-stop/App restart reconnect + no client 4 s | Done | §3.4, §3.5; `fake-matrix-results.json`, `real-phone-combined.json` |
| 20 s stream stable | Fake-phone normal20 (20.01 s, 1109 frames, 60 fps); real-phone 34 s (1567 frames) | Done | §3.4, §3.5 |
| Send timeout/large IDR does not disconnect erroneously | H4 2 s slow client silently disconnected (dropped=1); 8 MiB max-frame unit test; 1080p60 replay max keyframe 106,475 B with 0 dropped throughout | Done | §2.3, §3.4, §3.5; `replay-stats.json` |
| Parallel comparison with old version | Old `server.py` probe; header byte comparison; old APK 2.4.9 real-phone decoding/display; old diagnose lines comparison (Stage 2) | Done | §3.3, §3.4; `old-server-probe-raw.json`, `old-rust-header-compare.json` |
| `--minimized/--stream` lifecycle | — | Deferred to Stage 7 (audit designates Stage 7 verification; Stage 3 does not implement GUI/autostart lifecycle) | §1.4, §4.3 |
| Dual-implementation comparison and rollback | Old `host/server.py`/`session.py` unchanged; can move back to the old path; this stage only adds Rust code and CLI | Done | §5, §6.3 |
| Docs bilingual pairs; no `unsafe`, no new external dependencies | Report/log/README/ADR bilingual; `dx-protocol`/`dx-session` depend only on workspace crates; no `unsafe` | Done | §3.8; `gates-rust.txt` |

### 1.3 Deliverables

| Category | Deliverable | Notes |
| --- | --- | --- |
| Protocol layer | `rust/dx-protocol/src/{lib,error,video,frame,uplink,touch,clock}.rs` | Handshake/frame/uplink/touch/clock models and error types; pure functions, no I/O |
| Protocol tests | `rust/dx-protocol/tests/{vectors_video,vectors_uplink,vectors_touch,vectors_clock,stage3_contract}.rs` | Covers 438 frozen vectors (70/122/113/133); `stage3_contract.rs` is written by the independent verifier |
| Session layer | `rust/dx-session/src/{lib,server,session,state,capture,replay,watchdog,stats,keep_link,note}.rs` | Stream server, state machine, capture abstraction/replay, watchdog, stats, keep-link, quality note |
| Session tests | `rust/dx-session/tests/{server_loopback,session_behavior,stage3_contract}.rs` | 17 loopback + 6 behavior + 59 independent contract tests |
| Demo entry | `rust/dx-app/src/cli/{proto,session}.rs`, `cli.rs`, `tests/stage3_cli.rs` | `dx-app proto ...`, `dx-app session run ...`; `dx-app device` and Stage 1/2 behavior preserved |
| Test fixtures | `tests/fixtures/stage3/replay-320x180-2s.h264`, `tests/test_rust_session_interop.py` | Small replay fixture (292,137 B); 22 Python oracle/loopback tests |
| Metadata/dependencies | `rust/dx-core/src/lib.rs` (`STAGE=3`, `protocol-and-session`), `rust/dx-core/tests/stage1_contract.rs`, `rust/xtask`, `rust/Cargo.lock` | Implementation baseline `3.0.0-beta.3`, bumped to `3.0.0-beta.4` for the prerelease; no new external crate added (reuses Stage 2's `miniz_oxide`, only used by `dx-device`) |
| Docs/evidence | This report, `STAGE3_PROTOCOL_AND_SESSION.en.md`, `docs/evidence/stage3/`, log §61/§62, ADR/README updates | Verifier report, matrix, real-phone screenshots, gates and build info |

### 1.4 Out of scope for this stage

- Real desktop capture/encoding (ffmpeg/NVENC/`DroidCapture.exe`, Stage 5); this stage's session uses `ReplayCapture` replaying an Annex-B file to drive tests.
- Virtual display/driver control (Stage 4), touch reverse control 27184 and injection (Stage 6), GUI/tray/autostart (Stage 7), Android changes (Stage 8), packaging/auto-update replacement (Stage 9), removing Python (Stage 10).
- No protocol bytes changed, no APK changed, no new authentication/frame sequence/encryption (R4/R15 remain frozen as-is); `--minimized`/`--stream` lifecycle not implemented (Stage 7).

## 2. Architecture and implementation

### 2.1 Module breakdown and responsibilities

| Module | File (lines) | Responsibility |
| --- | --- | --- |
| Protocol errors/constants | `rust/dx-protocol/src/{lib.rs(53),error.rs(94)}` | `ProtocolError`: `BadHandshake`/`Truncated`/`BadFrameLength`/`Eof`/`EofException`/`InvalidInput` with exact wording; port/cap/timeout constants |
| Handshake/frame | `video.rs(341)`, `frame.rs(188)` | DXS3 `<4sIIIQ>+1B note_len+note` and DXS2 24 B encode/decode; bitrate/encoder hint recognition (HEVC/x265→hevc); `<IQ>` frame header, 1..=8 MiB validation, Annex-B stream decoding |
| Uplink | `uplink.rs(628)` | DXH1/DXU1/DXL1/DXP1/DXK1 parsing, `UplinkState` fixed processing order, `UplinkReader` scanning/400 B buffer/32 B hello cap; non-finite values ignored without crashing |
| Touch/clock | `touch.rs(1023)`, `clock.rs(627)` | 9-byte touch record, scroll z split into dx/dy, NOTICE wording, coordinate/desktop mapping/input queue pure models; stale/sample/early_fix/report_fix/drift/PTS/percentile/shown_latency and `StreamClockModel` |
| Session server | `rust/dx-session/src/server.rs(949)` | Single-writer `StreamServer`; non-blocking socket + logical deadlines; handshake/uplink/send/disconnect; stats and callbacks |
| Session state/orchestration | `session.rs(1362)`, `state.rs(539)` | `SessionHandle`/supervisor thread/command channel/events; `Idle→Starting→Listening→Streaming→RecoveringCapture→Stopping→Stopped/Failed`; capture/server/keep-link/watchdog/stats coordination |
| Session capture/replay | `capture.rs(89)`, `replay.rs(824)` | `CaptureSource` trait; `ReplayCapture` splits by Annex-B AUD, real-time pacing, loop/single, stall_after/die_after, `from_file/from_bytes` |
| Session reliability/stats | `watchdog.rs(421)`, `keep_link.rs(742)`, `stats.rs(707)`, `note.rs(137)` | stall/dead detection and recovery throttling; `LinkManager`/`AdbLinkManager`, first grace/2 s/6 s, loss/recovery logs; stats line 10 s throttling/12 s quiet/20 s late window/movement threshold; `quality_note` |
| CLI | `rust/dx-app/src/cli/{proto.rs(669),session.rs(1465)}` | Protocol vectors/parse/encode-decode subcommands; `session run` replay session, JSON summary, log control, keep-link/ensure-reverse/launch |
| Independent verification | `rust/dx-protocol/tests/stage3_contract.rs(2080)`, `rust/dx-session/tests/stage3_contract.rs(3510)`, `tests/test_rust_session_interop.py` | 53+59 Rust contract tests and 22 Python oracle/loopback tests written independently by the verifier |

### 2.2 Protocol layer implementation (dx-protocol)

- **Handshake**: `DXS3` = 24 B `<4sIIIQ>` (magic, width, height, fps, host_now_us) + 1 B note length + raw note bytes (no BOM, UTF-8 as-is, truncated to 255 B when encoding); `DXS2` is fixed 24 B and ignores the note; other magic generates `bad handshake <latin1>`. `VideoHeader::decode_prefix`/`parse-header` support the truncation ladder and 24 B prefix detection.
- **Video frames**: `<IQ>` (signed i32 len, u64 stamp) followed by Annex-B payload; `len<=0` or `> 8 MiB` returns `bad frame length N`/`BadFrameLength`; `decode_stream` maintains consumed/bytes_counted exactly; the encoder enforces `1..=8 MiB`.
- **Uplink**: `UplinkState::handle_line` preserves the old order **DXU1 → DXL1 → DXP1 → DXK1 → DXH1**; DXH1 is parsed only when `client_hz==0`; DXL1 is logged only when non-empty and truncated to 200 characters; DXK1 uses prefix matching; unknown/empty lines are ignored. `inf`/`nan`/`1e309` do not panic (return `Overflow`/`Invalid` and are ignored, fixing the old Python `OverflowError` R1 risk).
- **Touch/input models**: 9 B record (`<BHHI>` action 1..=6) round-trip; scroll z low 16 bits dx, high 16 bits dy; coordinates clamped to 65535; three NOTICE wordings; `InputQueue`/`ScrollInjector`/`desktop_mapping` pure models (phone Java side unchanged).
- **Clock/latency model**: ports all 133 entries of `clock.json` (stale 120,000 us, drift 50..1500 us, 54 PTS entries, percentile, shown_latency, DXU1 lines, etc.); all constants match old Android; in this stage the host only consumes the protocol and does not replace the phone implementation.

### 2.3 StreamServer and H4 fix (dx-session/server.rs)

- **Single writer**: all frames are written by the session pump thread synchronously calling `put(&[unit])`; `StreamServer` starts no send thread internally, avoiding the extra latency and interleaving risk of the old "queue + send thread"; concurrent `put` is serialized only via the session single thread or an internal mutex (test: 3 threads × 15 frames × 512 B verifies bytes do not interleave).
- **Non-blocking socket + independent logical deadlines**: on Windows, `SO_SNDTIMEO` on a blocking socket may have sent all bytes when the timeout returns, so retrying duplicates the frame header (`D:/probe_test/block_probe5.rs` measured a 12 B frame header timing out 7 times -> the client received 8 copies of the header); therefore all connections call `set_nonblocking(true)`, and reads/writes advance against their own `Instant` deadlines: `hello_timeout=1.6 s`, `hello_late=3.0 s`, `uplink_poll=0.5 s`, `send_wait=0.25 s`, `send_stall=2.0 s`; a cumulative 2.0 s of failed writes silently disconnects (log "手机停止接收数据（2.0 秒写不进去），断开等它重连" (phone stopped receiving data (cannot write for 2.0 seconds), disconnecting and waiting for reconnect)), without killing large IDRs (a single-frame write advances by actual bytes; the 8 MiB unit test passes).
- **Handshake**: set `TCP_NODELAY` immediately after accept (earlier than old version after handshake, R14 improvement); read hello first (≤32 B, first line LF), then send the DXS3 header to the phone; send even without hello within `hello_timeout` (fps from config), accept late DXH1 within `hello_late` and log "手机面板刷新率 120Hz（握手之后才到）" (phone panel refresh rate 120Hz (arrived after handshake)); sessions without hello have `client_hz=0`.
- **Uplink reading**: split lines by LF, strip, clear on 400 B overflow; events update `client_stats`/logs/direction/keyframe count/late panel rate in order; invalid lines (inf, negative, out of range, empty DXL1) are ignored without stopping the reader; uplink EOF/error immediately silently cleans up the current connection and sets `connected=false` (improvement over old Python: reconnect no longer waits for the next accept).
- **Disconnect and replacement**: when a new connection replaces the old one, first `shutdown`+close the old socket and log "上一路连接已断开，接受新连接" (previous connection disconnected, accepting new connection); `put` is a no-op when no connection/handshaking/invalid length (invalid frame length is counted in dropped and not written); callback panics are swallowed and the connection is safely disconnected.
- **Stats**: `sent`/`dropped`/`bytes`/`clients`/`slow` (send_ms ≥25 ms)/`send_ms` cumulative; `put` does not block the whole machine (each write lasts up to 2 s until send_stall), slow-client timeout drops the connection and waits for reconnect.
- **Known differences/limitations**: `SO_SNDBUF=256 KiB` is kept only as a config field because stable Windows `std` cannot set it (noted in comments; TCP flow control and `TCP_NODELAY` take effect); after the `hello_late` timeout there is no extra distinction of whether hello was received (old host's 3 s only affected read timeout); the `hello_grace` field is kept but unused (see §4.1 OBS-03/07).

### 2.4 Session layer implementation (dx-session)

- **State machine and thread model**: `SessionHandle::spawn` starts a supervisor thread; commands are serialized through a bounded channel; explicit states `Idle/Starting/Listening/Streaming/RecoveringCapture/Stopping/Stopped/Failed`, each change emits a `StateChanged` event and log; `start`/`stop` are idempotent (duplicate Start rejected; stop on not-started returns `already_stopped`); `Drop` stops quickly and releases the port; no Tokio/async, keeping the ADR-001 synchronous thread model.
- **Capture abstraction**: the `CaptureSource` trait provides `start/get_units/stop/request_idr/dead/stalled/access_lost/stats`; this stage implements `ReplayCapture` (reads Annex-B `.h264`, splits access units by AUD, outputs at fps pacing, loop/single, `stall_after`/`die_after` fault injection, `from_file/from_bytes`). Real capture is integrated in Stage 5.
- **Startup and handshake**: `Listening`→phone connects→`wanted_stream_fps()` (`min(configured fps, phone panel hz)`, `match_phone` true by default) decides header fps and capture fps; when a late hello changes the panel rate, restart capture per old behavior and log "编码帧率 120 → 60 fps（对齐手机面板 60Hz）" (encoding frame rate 120 -> 60 fps (aligned to phone panel 60Hz)); when phone orientation differs from the virtual screen and `match_phone` is set, warn once.
- **keep_link**: `LinkManager`/`AdbLinkManager` repair `adb reverse` on the old cadence when there is no connection (first client 3.0 s grace, then 2.0 s, 6.0 s after reconnect); logs "手机断开了，等它回来(插回数据线会自动恢复，不用重新点开始投屏)" (phone disconnected, waiting for it to return (plugging the cable back recovers automatically, no need to click Start Casting again)), "手机回来了，adb 转发已经重新建立，等它连上来…" (phone is back, adb forward is re-established, waiting for it to connect…), "手机重新连上了，画面继续" (phone reconnected, picture continues); `--ensure-reverse`/`--launch` call the Stage 2 device layer before the session starts.
- **watchdog**: `stalled(3.0)` / `dead()` trigger recovery; when `tries>1 && tries%6!=0`, retry quietly with logs "采集中断：…正在重连采集…" (capture interrupted: … reconnecting capture…) "采集已恢复: replay" (capture recovered: replay) / "重连失败" (reconnect failed); `access_lost` carries a diagnostic hint; capture size change triggers disconnecting the phone for re-handshake; `RecoverCapture` state reported.
- **Stats line**: `_tick` samples every 750 ms; `STATS_EVERY=10 s` throttling, `STATS_QUIET=12 s`, `STATS_LATE=20 s`, `_stat_moved` thresholds (25%/50 ms) kept; line format "采集 X fps · 发送 Y Mbps · 手机 收 A fps / 显示 B fps · C ms" (capture X fps · send Y Mbps · phone receive A fps / display B fps · C ms) or "手机暂无回报" (phone reports nothing yet); short sessions output no stats line (OBS-11).
- **Stop order**: `stop` sets stopping→stops capture→closes server/connection→(display detach and VDD cleanup only connected in Stage 7/4)→clears stats; CLI `--force-stop-on-exit`/`--keep-app` controls whether to force-stop the phone App; display/driver portions of the full ADR-007 order are left to Stage 4/7.
- **Fix: handshake/frame clock base (critical)**: `session.rs` `host_now_us` changed to `clock.now_monotonic_ms().saturating_mul(1000)`, sharing the same source as `ReplayCapture` frame `stamp_us=monotonic_ms()*1000`; consistent with `time.monotonic()` in old `host/clock.py`. Before the fix, real phone `behind by 1797432936475 ms`, `shown_fps=1`, `keyframe_requests=46`; after the fix 60/60, 15–18 ms (§3.4).
- **Session actions not covered in Stage 3**: virtual screen attach/detach, driver shutdown, touch service start/stop, `.dx-running` cleanup, tray/autostart/`--minimized`/`--stream` lifecycle (Stage 4/6/7).

### 2.5 New dx-app subcommands

- **`dx-app proto`**: `header`/`parse-header`/`frame-header`/`parse-frame-header`/`encode-frame`/`decode-stream`/`stats`/`hello`/`touch`/`parse-touch`/`decode-scroll`/`help`; exit 0 success, 1 runtime error, 2 usage error; `--json` writes only JSON to stdout and error text to stderr (also includes `error` in JSON mode).
- **`dx-app session run`**: `--replay FILE` (required), `--fps`/`--width`/`--height`/`--port` (default 27183), `--duration`, `--loop/--no-loop`, `--stall-after`/`--die-after`, `--encoder`/`--rate-control`/`--quality`/`--bitrate`/`--note`, `--match-phone/--no-match-phone`, `--keep-link/--no-keep-link`, `--ensure-reverse`/`--launch`/`--component`/`--serial`/`--adb`/`--root`/`--force-stop-on-exit`/`--keep-app`, `--log`, `--json`, `--quiet`, `--no-log`, `--help`. `--json` outputs `summary` (version/stage/state/duration/server/client/capture/link/events/logs/stop etc.); `--quiet` only suppresses stderr, `--no-log` writes no file and `logs` still stays in the summary; does not write settings/log data directories, only read-only device-layer calls.
- **Stage identity**: `dx-app --version` = `DroidExtend 3.0.0-beta.4 (stage 3: protocol-and-session)` (prerelease build; development beta.3 build shares stage 3); `--help` usage updated for Stage 3; `--json` has `stage=3`, `stage_name=protocol-and-session`.

### 2.6 Dependencies, toolchain, and compatibility

- Workspace version: implementation baseline `3.0.0-beta.3` (same as the published Stage 2 prerelease); at wrap-up `tools/auto_release.py` bumps to `3.0.0-beta.4` and auto-publishes (see §2.10); gates were rerun and passed on beta.4. `dx-core::STAGE=3`, `STAGE_NAME="protocol-and-session"`; `Cargo.lock` 4,180 B (SHA-256 `2bb73574…5420`), toolchain pinned to `1.100.1` (`rust-toolchain.toml` unchanged).
- New dependencies: none. `dx-protocol` depends only on `dx-core`; `dx-session` depends only on workspace crates (`dx-protocol`/`dx-device`/`dx-display`/`dx-media`/`dx-input`/`dx-core`); `miniz_oxide` is still used only by `dx-device`. No `unsafe` (workspace `unsafe_code=deny`).
- Old `host/`, `android/`, `tools/release.py` (except the beta warning/auto_release already delivered in Stage 2), `.github/workflows/rust.yml`, `ci.yml` are unchanged; old 2.4.9 can still run and roll back.

### 2.7 Issues fixed in this stage

| Issue | How found | Handling | Verification |
| --- | --- | --- | --- |
| Handshake `host_now_us` used Unix epoch while frame stamp used monotonic clock, so the old APK considered every frame expired (behind 1.797×10^12 ms, shown 1 fps, keyframe 46) | First real-phone run 28 s (old APK logs/stats) | `session.rs:772` changed to `now_monotonic_ms()*1000`; contract assertion updated to `5_000_000` | Real-phone 34 s retest 60/60, 15–18 ms; §3.4 |
| Duplicate listening log (printed once by CLI and once by session) | Fake-phone/real-phone log observation | Removed the duplicate CLI line, only `session.rs:828` outputs | loopback/CLI tests; OBS-04 |
| `stage3_contract` reconnect test race (`reconnects` wait condition lacked callback update) | First `xtask check` failure | Added `clients_total/reconnects` to 3 `wait_snapshot` predicates | `cargo test` run 6 times 59/59; §3.1 |
| clippy `-D warnings` production/test lints (4 production, several tests and CLI) | Verifier and Lead gates | Fixed item by item (`note.rs:29`, `replay.rs:176,385`, `stats.rs:466`, etc.) | Full clippy exit 0; OBS-13 |
| Old Python `parse_stats` loose prefix/`OverflowError` differs from Rust | Vectors and verifier tests | Kept Rust strict prefix and non-finite ignore per frozen contract; recorded OBS-08/09/10 | Python comparison 22/22; §4.1 |
| `auto_release.py` bump hard-coded the old stage fallback (`tests/test_rust_settings_interop.py`) and the session interop test hard-coded the version | First bump to `3.0.0-beta.4` failed | Fallback is now replaced by regex with the current stage; session interop reads version/stage dynamically from `dx-app --version` (fallback to `Cargo.toml`/`lib.rs` when no binary); updated the APK version assertion in `test_rust_device_interop.py` | Full 259 Python tests and 873 Rust tests pass after bump; §2.10/§2.11 |

### 2.10 Prerelease 3.0.0-beta.4 (Stage 3 cloud backup, automatic release)

- **Trigger**: user m54231 "继续下一阶段 完成后自动发布" (continue to the next stage, auto-publish after completion). After Stage 3 implementation and verification complete, use `tools/auto_release.py` to auto-publish `v3.0.0-beta.4` as the user-confirmed prerelease cloud backup; do not change `releases/latest` (still v2.4.9) and do not replace the old 2.4.9 installation.
- **Version and behavior**: version `3.0.0-beta.3` -> `3.0.0-beta.4`; Android versionCode 68 -> 69; the installed version is still the old 2.4.9 Python host + bundled APK, with only version identifiers and build artifacts updated; `dx-app-3.0.0-beta.4.exe` is the Rust demo binary with the Stage 3 protocol/session CLI, not a replacement for the installed version.
- **Release body**: `tools/release.py` forces exactly 3 lines `⚠️极度不建议更新该beta版` (strongly not recommended to update to this beta) at the top of beta release bodies; after publishing, `tools/auto_release.py` verifies via API the prerelease flag, the first three warning lines, asset sizes/SHA-256, and that `releases/latest` is not this tag.
- **Build and smoke test**: `D:/probe_test/build_300b4.py` builds APK/exe/Setup (`release.set_version` + `build_apk`/`build_exe`/`build_installer`); an isolated copy at `D:/probe_test/v300b4` launched elevated for a smoke test (title bar/first log line `DroidExtend v3.0.0-beta.4 启动` (started), APK recognition), evidence `release-3.0.0-beta.4-smoke.png`.
- **Release assets (6)**: `DroidExtend-Setup-3.0.0-beta.4.exe`, `DroidExtend.apk`, `dx-app-3.0.0-beta.4.exe`, `Stage3-AcceptanceReport-zh.md`, `Stage3-AcceptanceReport-en.md`, `Stage3-Evidence-and-Rust-Protocol.zip`.
- **Build hashes/URL**: `https://github.com/Blank2007/DroidExtend/releases/tag/v3.0.0-beta.4` (prerelease, `latest` still v2.4.9); Setup 41,527,702 B `B91B7C8925B39AF6F53C459CB478DCDDD5AB5C0398DA763E0364A8CA00FCD29C`; APK 153,891 B `0EC71A163DB27FACE30D8834EAE8D16FB30B3776AB46AD8011CAB948F869FD39` (vc69); dx-app 1,716,224 B `8BDA79DC5BF461BF2F89C6D99FBD0B2FC52C145731E569AFF1961DB30ADA8AF7`; report and evidence package hashes see the release page checksum table and `auto-release-3.0.0-beta.4.json`.
- **Commits, tags and CI**: Stage 3 implementation commit `7526988` (tag `stage3-protocol-session` -> `7526988`); documentation/evidence wrap-up commit `e5f9886`; because publication crossed midnight, `tools/release.py` updated `APP_DATE` in `host/version.py` to `2026-12-17` and created release commit `e327452` (no other change; build artifacts were produced on 12-16 with `APP_DATE=2026-12-16`, so behaviour and hashes are unaffected), tag `v3.0.0-beta.4` -> `e327452`; `rust-rewrite` is pushed; GitHub Actions `Rust CI` run `49840877062` on `e327452` is success (single job, all 10 steps green), evidence `github-actions-rust-ci-e327452.json`; the `auto_release` summary is `auto-release-3.0.0-beta.4.json` (checked_at 2026-12-17T00:04:34+08:00, 6 assets, warning_lines=3, latest=v2.4.9). Rollback only needs to ignore/delete this prerelease; old 2.4.9 and the Stage 2 prerelease `v3.0.0-beta.3` remain.

### 2.11 Automatic release flow (tools/auto_release.py)

- After Stage 2 acceptance, `tools/auto_release.py` was added (carried through Stage 3 and later stages); stable releases still go directly through `tools/release.py`, while beta prereleases can be orchestrated with one command via `auto_release.py`.
- Flow: `bump_versions` (host/version.py, `DroidExtend.iss`, AndroidManifest, Rust workspace/version constants and version-related tests) -> gates (`cargo fmt --check`, `clippy -D warnings`, `cargo test --workspace --all-targets --offline`, `xtask check`, release `dx-app`, build APK/exe/Setup, full Python suite) -> `tools/release.py --prerelease` (sole entry for commit/push/tag/publish) -> API verification (prerelease, three warning lines, asset sizes/body SHA-256, latest is not this tag) -> `dist/auto-release-<ver>.json`.
- Prerequisites: `dist/dx-app-<version>.exe` and the report/evidence zip must be generated before calling; if bumping to a target version, first build that version's APK/exe/Setup (because `stage2_contract` reads the versionCode of `dist/DroidExtend.apk`).
- Stage 2 added beta three-line warning enforcement to `release.py` (`BETA_WARNING`, `ensure_beta_warning`, `normalize_release_notes`, `commit_subject_from_notes`) and 9 `tests/test_release_notes.py` tests; Stage 3 did not change `release.py`; it fixed the `auto_release.py` bump sync for the old stage fallback/hard-coded test versions (see §2.7) and made `test_rust_session_interop.py` and `test_rust_settings_interop.py` read the identity dynamically from `dx-app --version`.

## 3. Verification results

### 3.1 Full Rust gates (2026-12-16)

| Item | Result |
| --- | --- |
| `cargo fmt --all -- --check` | exit 0 |
| `cargo clippy --workspace --all-targets --offline -- -D warnings` | exit 0 |
| `cargo test --workspace --all-targets --offline` | **873 passed / 0 failed / 0 ignored** (33 suites) |
| `cargo run -p xtask --offline -- check` | **PASS** (33 suites / 873 passed) |
| `cargo build -p dx-app --release --offline` | succeeded; beta.3 dev build 1,719,808 B `0D4BC63C…D21B3`; beta.4 prerelease build 1,716,224 B `8BDA79DC…8AF7` |

Test distribution: `dx-core` 132 (settings 36/paths 35/log 10/version 11/i18n 14/notify 10/error 5/clock 6/lib 4 + stage1 contract 48 counted separately) -> 132 unit + 48 contract; `dx-protocol` 111 = lib 3 + vectors 55 (video 9, uplink 8, touch 20, clock 18) + contract 53; `dx-session` 157 = lib 75 + loopback 17 + behavior 6 + contract 59; `dx-app` 68 = lib 59 + stage3_cli 9; `dx-device` 252 + contract 74; `xtask` 16; skeleton 15.

Note: `cargo test` on this machine requires setting `TEMP=TMP=D:/dsh projects/droid-extend/rust/target/test-tmp` (an exe inside the workspace writing directly to system TEMP reports os error 5); CI (`windows-latest`) has no such restriction. Stage 3 commits are pushed; remote CI runs for the new commit are recorded in §3.8 and `github-actions-rust-ci-*.json`.

### 3.2 Independent verification (stage3-verifier / task-29)

- Verdict **PASS**; no production code modified; delivered `stage3_contract.rs` (protocol 53 tests / 79,070 B), `stage3_contract.rs` (session 59 tests / 123,246 B, including the Lead's follow-up race fix), `tests/test_rust_session_interop.py` (22 tests / 57,732 B), [verifier-report.md](evidence/stage3/verifier-report.md) (29,031 B).
- Coverage: protocol contract/boundary/random fuzz 2000+ rounds without panic; 17 server items (handshake, late hello, H4 slow client, 8 MiB large frame, invalid frame length, multi-connection replacement, EOF, stop, port conflict); state machine/capture/replay/watchdog/stats/keep-link; 20 session-layer items; Python comparison of 438 vectors and 9 real loopback CLI scenarios.
- The verifier found 4 production clippy lints in its first round, all fixed; its own test files were also cleaned up to pass `-D warnings`. OBS-01..15, GAP-1..4, UNVERIFIED are in §4; real-phone gaps in its report are filled by the Lead in §3.4/§3.5.

### 3.3 Protocol vectors and old Python comparison

- 438 frozen vectors: video 70, uplink 122, touch 113, clock 133; all actually ran and passed in `dx-protocol` vector tests (55 items), `stage3_contract` (53 items), and Python oracle/CLI comparison (22 items).
- Old Python oracle: directly reuses `ref_header_dxs3`/`ref_frame_header`/`ref_codec`/`ref_handshake_at`/`ref_decode_stream` from `tests/test_protocol_vectors.py` and `_parse_hello`/`_parse_stats` from `host/server.py`; 13 `dx-app proto` subcommands compared item by item against 438 vectors and runtime error wordings, all passing.
- Old `StreamServer` probe (`D:/probe_test/stage3_real/old_server_probe.py` -> `old-server-probe-raw.json`): old host received a 1920×1080@60 note `NVENC VBR Q20 · 40Mbps` 3-frame (507 B) stream, `client_hz=120`, `portrait=true`, `keyframe_requests=1`; used to confirm the Rust comparison basis.
- Byte-level comparison (`old-rust-header-compare.json`): the hex of `dx-app proto header --width 1920 --height 1080 --fps 60 --note 'NVENC VBR Q20 · 40Mbps' --stamp 9816042311` equals old Python `struct.pack('<4sIIIQ', b'DXS3', 1920,1080,60, 9816042311) + len(note) + note` (`equal=true`).
- Old APK side: `dx-app session run --replay` uses the real old APK 2.4.9 to decode/display, see §3.4; old `diagnose` 7 lines are verbatim-identical to Rust (delivered in Stage 2), and the device layer is unchanged in this stage.

### 3.4 Real-device matrix (old APK 2.4.9 vc65 / Xiaomi tablet 24091RPADC)

Environment: `dx-app` 1,719,808 B (`0D4BC63C…D21B3`); replay `replay-1080p60-4s.h264` 14,149,818 B (240 AU, 4 keyframes, max AU 106,475 B, average 58,958 B, `replay-stats.json`); phone Android 17 / SDK 37, wm 2136×3200, adb 1.0.41, ffmpeg 6.0; OS Windows 11 10.0.26100, 32 logical cores.

| Scenario | Config/operation | Result (evidence) |
| --- | --- | --- |
| T1 normal stream + old APK decoding | `session run --replay replay-1080p60-4s.h264 --fps 60 --width 1920 --height 1080 --duration 34 --keep-link --ensure-reverse --launch --keep-app` (`run_real_phone2.py`) | **PASS**: handshake DXS3 1920×1080@60 note `NVENC VBR Q20 · 40Mbps`; old APK selects `c2.qti.avc.decoder`, `first frame rendered`; `手机面板刷新率 120Hz` (phone panel refresh rate 120Hz); `手机方向: 横屏` (phone orientation: landscape); before disconnect at 15:02:48 "采集 60 fps · 发送 28.6 Mbps · 手机 收 60 fps / 显示 60 fps · 17 ms" (capture 60 fps · send 28.6 Mbps · phone receive 60 fps / display 60 fps · 17 ms); screenshot `real-phone-before-reconnect.png` HUD "60 fps（屏 60 Hz）28.44 Mbps · 16 ms" (60 fps (panel 60 Hz) 28.44 Mbps · 16 ms) |
| T2 disconnect + keep-link + reconnect + recovery | At t=12.5 s delete reverse 27183/27184 and force-stop the App; at t=16.5 s restart the App | **PASS**: 15:02:48 "手机回来了，adb 转发已经重新建立，等它连上来…" (phone is back, adb forward is re-established, waiting for it to connect…), 15:02:50 loss notice, 15:02:54 second connection (handshake + late 120Hz + "手机重新连上了，画面继续" (phone reconnected, picture continues)); 6 s decoder initialization after reconnect (behind 4733/3388 ms, input queue full, keyframe requests), then at 15:03:08 "采集 61 fps · 发送 28.3 Mbps · 手机 收 60 fps / 显示 60 fps · 15 ms" (capture 61 fps · send 28.3 Mbps · phone receive 60 fps / display 60 fps · 15 ms); screenshot `real-phone-after-reconnect.png` HUD "59 fps（屏 60 Hz）28.14 Mbps · 15 ms" (59 fps (panel 60 Hz) 28.14 Mbps · 15 ms); `clients_total=2`, `reconnects=1`, `link.attempts=1`, `link.repairs=1`, `dropped=0`, `slow=7` |
| T3 28 s first run (including real-phone H4 slow client) | First round after the fix `run_real_phone.py` (20 s version changed to 28 s; same disconnect operation) | **PASS (with one slow-client disconnect)**: `frames_sent=892`, `bytes=52,656,788`, `clients_total=3`, `reconnects=2`. On the first reconnect after restarting the App, the old APK did not read the socket for about 2 s; the server silently dropped it per H4 "手机停止接收数据（2.0 秒写不进去），断开等它重连" (phone stopped receiving data (cannot write for 2.0 seconds), disconnecting and waiting for reconnect) and recovered via the third connection; shows the send timeout does not kill healthy connections and recovers automatically. |
| T4 no hello/late hello (fake phone) | `fake_phone.py` 9 scenarios | **PASS 9/9**: normal20 1109 frames/65,382,851 B/60 fps/`host_now_us=932000` (monotonic clock microseconds); latehello 292 frames; nohello 204 frames and `hz=0`; latehello22 646 frames then 120 -> 60 and capture restarted; reconnect 2 clients/1 reconnect; slowclient 66 frames/`dropped=1`/2 s disconnect log; stall/die each recovered 2 times; noclient 0 frames no error. `fake-matrix-results.json` |
| T5 capture watchdog | Fake phone `--stall-after 1.5` / `--die-after 1.5` | **PASS**: logs "采集中断：采集卡住（3 秒没有画面），正在重连采集…" (capture interrupted: capture stalled (no picture for 3 seconds), reconnecting capture…) and "采集进程已退出" (capture process exited), each recovered 2 times, session continued until duration and stopped normally |
| T6 stop/cleanup | duration expiry/stop | **PASS**: `stop.elapsed_ms=7`, `state=stopped`; `--keep-app` keeps the phone App; no leftover host process; phone reverse remains 27183/27184 |
| T7 old-version comparison | Old Python `StreamServer` probe + header byte comparison | **PASS**: header hex is fully identical; old probe recorded old behavior (§3.3) |

Real-phone evidence files: `real-phone-combined.json` (config, summary, events, logs, phone snapshot), `real-phone-summary.json`, `real-phone.log`, `real-phone-before-reconnect.png`, `real-phone-after-reconnect.png`, `real-environment.json`, `replay-stats.json`, `fake-matrix-results.json`.

### 3.5 Fake-phone matrix and H4 / large-frame details

- normal20: 20.01 s, 1109 frames, 65,382,851 B, 60 fps, `host_now_us=932000`; `clients=1`, `dropped=0`, 0 errors.
- latehello (`--late 1.0`): 7.0 s, 292 frames; log "手机面板刷新率 120Hz（握手之后才到）" (phone panel refresh rate 120Hz (arrived after handshake)); header first sent at configured 60.
- latehello22 (`--late 2.2 --hz 60 --fps 120`): header 120 fps, then "编码帧率 120 → 60 fps（对齐手机面板 60Hz）" (encoding frame rate 120 -> 60 fps (aligned to phone panel 60Hz)) and capture restarted, 7.5 s received 646 frames.
- nohello: 6.5 s, 204 frames, `hz=0`; header sent after about 1.6 s timeout.
- reconnect: 11 s, 2 clients/1 reconnect; two handshakes and two "手机已连接" (phone connected).
- slowclient (`--no-read-after-header 1.0`): 8.5 s, 66 frames, `dropped=1`, log "手机停止接收数据（2.0 秒写不进去），断开等它重连" (phone stopped receiving data (cannot write for 2.0 seconds), disconnecting and waiting for reconnect) -> H4 send timeout blocks neither uplink nor healthy connections.
- stall/die: each recovered 2 times; noclient: 4 s, 0 frames, no error.
- Large frame: `server_loopback` 8 MiB max-frame round-trip passes; 1080p60 replay max keyframe 106,475 B did not trigger a false disconnect in a 34 s real-phone session (`dropped=0`).

### 3.6 Real-phone reconnect details and old APK behavior

- After reconnect the old APK first reports `first access unit has no SPS/PPS yet, asking for a keyframe`, `behind (behind by 4733 ms)` / `3388 ms`, `input queue full` (about 6 s), then `first frame rendered` and stats return to 60/60; this is old APK decoder initialization + the 4 s replay material/keyframe interval (1 s) behavior; the host keeps sending per protocol and recovers at the next keyframe without dropping the connection (`dropped=0`, `clients_total=2`).
- `client.keyframe_requests=30` (old APK requests keyframes at startup/reconnect; server counts them and throttles for 2 s); top-level `keyframe_requests=0` because `ReplayCapture::request_idr()` returns false (replay source cannot inject IDR immediately, OBS-05); once real capture (Stage 5) wires IDR requests, this count will be non-zero.
- The first connection log shows "手机重新连上了，画面继续" (phone reconnected, picture continues): same as old `host/session.py` behavior (`gone_at` is recorded on the first tick, and old version also prints on first connection); retained behavior, recorded as OBS-16 (not a defect).

### 3.7 Old version and phone environment integrity

- Old install `D:/DroidExtend/DroidExtend.exe`: 6,256,700 B, SHA-256 `69A1AF1C6EF1017ED4A6EB1321E4376D4A66D79FC4E008044CA5D5A809549CF1` (unchanged); old APK 57D56F77…05A2 (vc65/2.4.9, unchanged); old settings 1,059 B, SHA-256 `6C2A5C7D…F5BA8` (compared with the Stage 1 snapshot, only `update_offered` was updated by the external old-version update check to `3.0.0-beta.3（测试版）` (beta)).
- Phone `d1de99c4`: `pm dump`/`dumpsys` parsed installed version is still **vc65 / 2.4.9**; reverse is still `UsbFfs tcp:27183 tcp:27183`, `UsbFfs tcp:27184 tcp:27184`; after testing no `DroidExtend` process remains; `adb devices` is normal.
- The repository does not change old release artifacts: during testing `dist/DroidExtend.apk` was beta.3 (5D332F45…D5E7, vc68); after the wrap-up bump it is beta.4 (0EC71A16…FD39, vc69), uploaded as a prerelease asset (see §2.10); the installed directory `D:/DroidExtend` was not modified.

### 3.8 Gate summary (2026-12-16)

| Gate | Result | Evidence |
| --- | --- | --- |
| Rust fmt / clippy / test / xtask | All pass; 873 tests / 33 suites | `gates-rust.txt` |
| Full Python (including 22 session interop + 21 device interop + 9 release script) | 259 tests OK (95.4 s, beta.4 build) | `gates-python.txt` |
| Documentation format (`doc_check_docs.py` / `tools/tmp/doc_tidy_test.py`) | docs 22 files 0 issue; 119 repository files 0 issue | `docs/evidence/stage3/gates-docs.txt` |
| Old 2.4.9 runnable (isolated home smoke test) | PASS (recorded in Stage 2; old version unchanged in this stage) | `docs/evidence/stage1/old-2.4.9-smoke.png` |
| Old Python regression | 259 tests OK (including 207 original) | `gates-python.txt` |
| Remote CI | run `49840877062` on `e327452` is **success** (`rust.yml` pins 1.100.1; all 10 steps green) | `github-actions-rust-ci-e327452.json` |

### 3.9 Environment and build information

- Baseline environment: Windows 11 10.0.26100 (32 logical cores), Rust 1.100.1 (`rustc 20ddd0171 2026-11-25` / `cargo 3acc79c0c 2026-11-05`), Python 3.14.7, ADB 1.0.41, ffmpeg 6.0; phone 24091RPADC (Android 17/SDK 37, 2136×3200).
- Build info in `build-info.json` (baseline_head `9e448ae`, `Cargo.lock` 4,180 B, dev `dx-app` hash, replay file hash, old install hash) and `release-build.json` (beta.4 prerelease artifacts).
- All real-phone/fake-phone runs were under `D:/probe_test/stage3_real/` (outside the workspace to avoid sandbox write restrictions); scripts `run_real_phone.py`, `run_real_phone2.py`, `run_fake_matrix.py`, `fake_phone.py`, `old_server_probe.py`, `collect-env.py` are archived in the evidence directory or a temporary directory.

## 4. Deviations, observations, and unverified items

### 4.1 OBS (non-blocking)

| ID | Item | Notes/handling |
| --- | --- | --- |
| OBS-01 | Frozen vectors all pass | 438 entries all actually ran and passed in Rust contract/vector and Python comparison |
| OBS-02 | H4 non-blocking logical deadlines | Replaces `SO_RCVTIMEO/SO_SNDTIMEO`; single-writer synchronous `put`; slow client silently disconnected at 2 s |
| OBS-03 | `SO_SNDBUF=256 KiB` not actually set | Stable Windows `std` does not expose it; config field and comment kept; `TCP_NODELAY` set after accept |
| OBS-04 | Duplicate listening log fixed | Only `session.rs:828` outputs once |
| OBS-05 | `ReplayCapture::request_idr()=false` | Replay session top-level `keyframe_requests=0`; `client.keyframe_requests` accumulates normally; real capture wired in Stage 5 |
| OBS-06 | CLI `capture_boot_wait=0` | `--no-loop` is exhausted before the phone connects (about 33 ms); `--loop` default works normally; tests record it |
| OBS-07 | `SessionConfig.hello_grace` unused | Field kept; actual grace is implemented by server `hello_timeout`/`hello_late` + `UplinkReader` |
| OBS-08 | DXS3 24 B has no note_len prefix | Old oracle reads only the 24 B prefix, Rust `parse-header` requires 1 B note_len per contract -> `eof`; Python test branches explicitly |
| OBS-09 | `_parse_stats` loose prefix vs Rust strict `DXU1` | Wire reading never sees a line without prefix; `direct-parse-wrong-prefix` vector records the difference |
| OBS-10 | Non-finite value/late hello differences | Old Python throws `OverflowError`, Rust ignores/flags; `DXH1` accepted when `client_hz==0`, `hello_late` only affects read timeout |
| OBS-11 | Stats line 12 s quiet window | Short CLI tests have no `last_stats_line`; Rust stats tests cover format/suppression/late with custom timing |
| OBS-12 | Uplink EOF immediate cleanup (improvement) | After the phone closes normally, reconnect no longer prints the replacement log; replacement only happens when the old connection is still alive |
| OBS-13 | clippy lint cleanup | 4 production lints + test/CLI lints all fixed; final `-D warnings` fully green |
| OBS-14 | Orientation hint enabled by default | `match_phone` true by default; warns once on mismatch (Rust/Python tests) |
| OBS-15 | Log format | `HH:MM:SS [INFO] `; `--log` matches stderr/summary.logs; `--quiet`/`--no-log` semantics tested |
| OBS-16 | First connection prints "手机重新连上了，画面继续" (phone reconnected, picture continues) | Same as old `host/session.py` (`gone_at` recorded on first tick); old behavior kept, not a defect |
| OBS-17 | About 6 s decoder initialization after real-phone reconnect | Old APK logs `behind 4733 ms`, `input queue full`, then recovers to 60/60; host `dropped=0`; replay material is not real-time capture, retest with real capture in Stage 5 |

### 4.2 GAP (stage boundaries)

- **GAP-1** The real desktop capture/encoding path (ffmpeg/NVENC/`DroidCapture`) is not wired in; this stage drives protocol/session with `ReplayCapture`; P1 metrics such as 20 s stream stability and on-screen latency remain for Stage 5.
- **GAP-2** Virtual screen attach/detach, VDD cleanup, orientation rearrangement, `--minimized`/`--stream` lifecycle are not implemented (Stage 4/7); display/driver parts of the session stop order are not wired.
- **GAP-3** Touch 27184 service and injection are not implemented (Stage 6); only protocol/model vectors.
- **GAP-4** Old APK version matrix only tests `2.4.9` (vc65); 1.6.x–2.4.0 compatibility matrix remains for Stage 8; `--minimized` not verified.
- **GAP-5** Session-layer keep-link verified reverse repair on a real phone with `AdbLinkManager`, but the failure/no-device branches of `--ensure-reverse/--launch` are covered only in the Stage 2 device layer and unit tests.

### 4.3 UNVERIFIED

- 20 s stability, latency/on-screen, large IDR, and scheduling jitter with a real capture source (GPU/DDA/ffmpeg); real-phone/fake-phone runs in this stage all used a replay source.
- Old APK 1.6.x–2.4.0 cross matrix, phone-side PTS rearrangement/drift long-term stability (R7/R12/R13), touch 27184 concurrency and 30 s auto-release (R4/R5/R10), two-finger scroll real-phone feel (R8).
- The actual `SO_SNDBUF` value cannot be read/set from stable `std`; see OBS-17 for the ~6 s old-APK decoder initialization after a real-device reconnect.
- `--minimized`/`--stream` lifecycle (audit designates Stage 7).

### 4.4 Old-version maintenance list handling

- Stage 3-related audit §6 defects (H4 shared socket timeout, late hello, disconnect cleanup, etc.) are fixed in the Rust implementation; old Python `host/server.py` remains as-is (old baseline), with no new old-version patches.
- Phased maintenance items continue to be mapped to Rust stage acceptance items per the user-confirmed plan: this stage covers H4/send timeout/large frame/late hello/keep-link/watchdog; the rest (GAP-1..5) are closed in later stage acceptance.

## 5. Rollback and next steps

### 5.1 Rollback

- Stage 3 only adds Rust crates/CLI/tests/docs and version identifiers; it does not change `host/`, `android/` behavior, release script logic, or the installed 2.4.9; rollback can delete this stage's commit or switch back to base `9e448ae`/tag `stage2-device`; the old 2.4.9 installation and `host/` path remain usable at all times.
- Prerelease `v3.0.0-beta.4` is an optional cloud backup and does not replace `releases/latest` (still v2.4.9); to roll back, just ignore that prerelease.

### 5.2 Next steps

- Stage 3 is complete per m54231 and prerelease `v3.0.0-beta.4` has been auto-published; Stage 4 (`dx-display`: virtual display control) awaits user instruction.
- Reusable inputs before Stage 4: this stage's `Server`/`Session`/`ReplayCapture`, Stage 2's `Adb`/`AdbLinkManager`, protocol vectors, and evidence scripts.
- Later stage plan: 4 virtual display -> 5 desktop capture and encoding -> 6 touch reverse control -> 7 GUI/app integration -> 8 Android adaptation -> 9 packaging/upgrade -> 10 full regression and Python removal.

## 6. Evidence, reproduction, and integrity

### 6.1 Evidence index (`docs/evidence/stage3/`)

| File | Contents |
| --- | --- |
| `verifier-report.md` | Independent verifier report (PASS, coverage matrix, R1–R15, OBS/GAP/UNVERIFIED) |
| `gates-rust.txt` | Full Rust gate output (fmt/clippy/test/xtask) |
| `gates-python.txt` | Python 259 tests output |
| `gates-docs.txt` | Final documentation gate output (docs 22 files / 119 repository files, 0 issue) |
| `real-phone-combined.json`, `real-phone-summary.json`, `real-phone.log` | Real-phone 34 s session summary, events, logs, and phone snapshot |
| `real-phone-before-reconnect.png`, `real-phone-after-reconnect.png` | Real-phone picture and HUD screenshots (before disconnect/after reconnect) |
| `real-environment.json`, `build-info.json`, `replay-stats.json` | Environment, build/hashes, replay material stats |
| `fake-matrix-results.json` | Fake-phone 9 scenario results |
| `fake-phone.py`, `run-fake-matrix.py`, `old-server-probe.py`, `old-server-probe-raw.json`, `old-rust-header-compare.json`, `collect-env.py` | Reproducible scripts and old-version comparison |
| `dx-app-version.txt`, `dx-app-proto-help.txt`, `dx-app-session-help.txt` | CLI version and help output |
| `release-3.0.0-beta.4-smoke.png`, `release-build.json` | beta.4 smoke screenshot and prerelease artifact hashes |
| `auto-release-3.0.0-beta.4.json`, `github-actions-rust-ci-e327452.json` | Prerelease verification (6 assets/three warning lines/latest=v2.4.9) and CI run `49840877062` results (archived) |

### 6.2 Reproduction commands

```text
cd D:/dsh projects/droid-extend/rust
$env:TEMP='D:/dsh projects/droid-extend/rust/target/test-tmp'; $env:TMP=$env:TEMP
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --offline -- -D warnings
cargo test --workspace --all-targets --offline
cargo run -q -p xtask --offline -- check
cargo build -p dx-app --release --offline
```

```text
cd D:/dsh projects/droid-extend
$env:DX_APP_EXE='D:/probe_test/stage3_real/dx-app.exe'
python -B -m unittest discover -s tests -t .
```

Real-phone script (run elevated, outside the workspace): `D:/probe_test/stage3_real/run_real_phone2.py` (requires the phone connected, old 2.4.9 has accepted the terms and shows waiting for the computer); fake phone: `run_fake_matrix.py`. Old 2.4.9 installation hash check and phone restore see §3.7.

### 6.3 Old version and repository integrity

- Old install exe/settings/APK hashes see §3.7; old `host/`, `android/`, `tools/release.py`, `ci.yml` have no diff (Stage 3 file list excludes them); `rust/` changes are concentrated in `dx-protocol`, `dx-session`, `dx-app`, `dx-core` metadata, `xtask` wording, and tests.
- Phone vc65/2.4.9 and reverse 27183/27184 are restored; old 2.4.9 can run again.
- Stage 3 is bumped to `3.0.0-beta.4` and auto-published as a prerelease; stable 2.4.9 is not replaced; prerelease assets and verification see §2.10.

## 7. Audit and ADR mapping

| Source | Requirement | Stage 3 mapping |
| --- | --- | --- |
| Audit §9.1 Stage 3 | Vectors, StreamServer refactor, state machine/keep-link/watchdog, dual-implementation comparison, `--minimized/--stream` | §2.2–§2.4, §3.1–§3.5; `--minimized/--stream` deferred to Stage 7 |
| ADR-001 synchronous thread model | No thread runtime; single writer; bounded queue; blocking with timeout/cancel | §2.3/§2.4; no Tokio/crossbeam/parking_lot; `ReplayCapture`/`StreamServer`/supervisor thread |
| ADR-007 state machine and stop order | Explicit states, serialized commands, idempotent Start/Stop, stop order | §2.4; state/event/idempotency tests; display/driver/touch parts left to Stage 4/6/7 |
| Protocol freeze list | 438 vectors, constants, logs and uplink semantics, H4/late hello/old APK | §2.2/§2.3; R1–R15 in verifier report |
| Feature compatibility freeze matrix | Multi-screen extension, session/reconnect/reverse/APK boundaries | Stage 3 covers only the protocol/session subset; device/display/touch left to later |
| Audit §6 defects (H4 etc.) | Single writer/independent timeouts/no shared socket timeout/late hello | Implemented and verified on real phone/fake phone (§2.3, §2.7) |

## 8. Acceptance conclusion and next steps

1. **Stage 3 verification complete (PASS)**: Rust 873 tests / 33 suites, Python 259 tests, independent verification PASS, real-phone old APK 60/60 and 15–18 ms, fake phone 9/9, old-version byte comparison and hashes intact, all gates pass.
2. **User instruction executed**: m54231 "继续下一阶段 完成后自动发布" (continue to the next stage, auto-publish after completion) — `tools/auto_release.py` completed the `3.0.0-beta.4` bump, gates, build, commit/push, prerelease upload, and verification (see §2.10); `releases/latest` stays v2.4.9; Stage 3 implementation commit `7526988` (tag `stage3-protocol-session`), wrap-up commit `e5f9886` and release commit `e327452` (tag `v3.0.0-beta.4`) are pushed; CI run `49840877062` is success.
3. **Notes**: the §4 OBS/GAP/UNVERIFIED items (replay source, old APK reconnect initialization, `SO_SNDBUF` not set, top-level `keyframe_requests` 0, etc.) are known Stage 3 boundaries; real capture, display/touch/UI will be wired and re-verified in later stages. Auto-publish applies only to beta prereleases; stable releases still go through `tools/release.py` only.
4. **Next**: Stage 4 `dx-display` (virtual display control) awaits user instruction; old 2.4.9 remains runnable, Python eventually removed.

## 9. Audit §10.7 report template mapping

| Template item | Location in this report |
| --- | --- |
| Conclusion (PASS/FAIL/INCONCLUSIVE + evidence) | §1.1, §3, §8 |
| Environment | §3.9, `real-environment.json`, `build-info.json` |
| Test matrix and configuration | §1.2, §3.1, §3.4, §3.5 |
| Results table (itemized/summary) | §3.1–§3.6 |
| Deviations and unverified | §4 |
| Raw data/hashes | §2.6, §3.7, §6.1, §6.3 |
| Reproduction steps | §6.2 |
| Rollback and next steps | §5 |
