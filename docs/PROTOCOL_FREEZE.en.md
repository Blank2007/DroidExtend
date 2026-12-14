# Protocol Freeze List for Video, Touch and Control (Stage 0 / 2.4.9)

> Stage 0 baseline document (2026-12-15). Chinese version: [协议冻结清单.md](协议冻结清单.md). This list freezes the 2.4.9 27183 video/control protocol, the 27184 touch protocol, the clock/drift/PTS semantics, the old-APK compatibility requirements, and 438 executable golden vectors (63 unittest cases). All evidence comes from the current `rust-rewrite` branch sources and tests that run offline; no production code is modified and no new on-device measurement claims are made.

## 0. Scope, Evidence and Freeze Conclusions

- Frozen subjects: `host/server.py` (video/control TCP server), `host/touch.py` (touch/input TCP server), `host/clock.py` (monotonic clock), `host/session.py` (post-handshake encoding-fps alignment and header note assembly), `android/src/com/droidextend/StreamClient.java`, `VideoDecoder.java`, `InputClient.java`, `InputQueue.java`, `MainActivity.java`, and `android/AndroidManifest.xml`.
- Test artifacts: `tests/fixtures/protocol/{video,uplink,touch,clock}.json` (438 vectors in total) and `tests/test_protocol_vectors.py` (63 cases, standard library only, no hardware, phone or Windows desktop required).
- Evidence markers: **[Source-confirmed]** means directly provable from the sources above and the offline tests; **[Needs device]** means it can only be verified on a real Android device, a real Windows desktop or historical APKs, and is not stated as established fact here.
- Line numbers refer to the workspace at the time of writing; paths are repository-relative. Drift already noted by the earlier audit is listed in section 11; this list does not edit source comments.
- Freeze conclusion 1 (video): 27183 is a single-active-connection TCP channel; host-to-phone is a byte stream consisting of one handshake (`DXS3`: a 24-byte fixed header, a 1-byte note length and up to 255 bytes of UTF-8 note) followed by an unlimited sequence of frames (12-byte header `<IQ>` plus Annex-B payload). `DXS2` is the compatible 24-byte variant without a note; the 2.4.9 phone accepts both `DXS2` and `DXS3` and rejects `DXS1`.
- Freeze conclusion 2 (control uplink): shares 27183 in the phone-to-host direction, LF-delimited, with five line prefixes: `DXH1` (panel refresh rate), `DXP1` (orientation), `DXU1` (2-second statistics), `DXL1` (free-text events) and `DXK1` (keyframe request). The host is tolerant of unknown or empty lines and malformed numbers, but a non-finite float raises an uncaught `OverflowError`.
- Freeze conclusion 3 (late-hello self-healing): before the handshake the host waits up to `HELLO_TIMEOUT=1.6` seconds for `DXH1` within 32 bytes; the background `_read_uplink` only treats `HELLO_LATE=3.0` as the timeout for its first recv, and as long as `client_hz==0` a `DXH1` is still accepted at any later time. `session.py` uses `HELLO_GRACE=2.5` and a once-per-second poll to restart capture and align with the phone panel without re-handshaking.
- Freeze conclusion 4 (touch): 27184 is an unauthenticated TCP port that allows multiple connections; every record is a fixed 9 bytes `<BHHI>`, actions 1 to 6, `x/y` are normalized coordinates 0 to 65535, and `z` is used only by `SCROLL` (low 16 bits signed dx, high 16 bits signed dy); `NOTICE` uses `x` as the notice code. Since 1.6.0 the record is 9 bytes; before that it was 7 bytes `<BHHH>`, and the two are incompatible.
- Freeze conclusion 5 (clock): the host uses a monotonic microsecond clock, the phone uses `elapsedRealtimeNanos()/1000`, and `clockSkewUs` is estimated once at handshake. There are two whole-offset corrections (early and report; threshold -3 ms, clamp -2 s) and a slow-drift correction (positive minimum above 50 us adjusts, above 1500 us resets the baseline). PTS is synthetic `frameIndex*1000000/fps`; real host timestamps are kept in separate queues for latency statistics.
- Freeze conclusion 6 (compatibility): ADR-004 and ADR-011 require old APKs to keep working and allow only backward-compatible extensions; the 9-byte touch layout and wheel units must not change unilaterally. 27184 is currently unauthenticated; any future compatible authentication must coexist with old versions. Section 8 gives the old/new matrix and hard constraints for Rust stage 1+.
- Freeze conclusion 7 (tests): `python -B -m unittest tests.test_protocol_vectors -v` passes 63 tests; `python -B -m unittest discover -s tests -t . -v` passes 126 tests (workspace on 2026-12-15). The tests verify both independently generated golden bytes and the real behavior of the host sources.

## 1. Topology, Ports and Transport

| Channel | Direction | Listen/target | Transport | Auth | Concurrency | Key parameters |
| --- | --- | --- | --- | --- | --- | --- |
| Video + control uplink | host to phone video; phone to host text lines | host listens on `127.0.0.1:27183`, exposed to the phone via `adb reverse` | TCP, long-lived | none | single active connection; a new connection silently drops the old one | `MAX_UNIT=8 MiB`; host `SO_SNDBUF=256 KiB`; phone receive buffer 1 MiB; `TCP_NODELAY` on both sides |
| Touch + notices + wheel | phone to host | host listens on `127.0.0.1:27184` | TCP, long-lived, 9-byte record stream | none | multiple connections allowed, injecting state shared | phone connect timeout 1200 ms; host `listen(2)`; host recv buffer 4096; MOVE throttle 16 ms |

- Both channels bind to loopback only and are in practice carried over USB `adb reverse`; the protocol itself has no TLS, token, source check or version negotiation.
- The video channel listens in `StreamServer.start()` (`host/server.py:147-155`); the touch channel listens in `TouchServer.start()` (`host/touch.py:431-444`).
- A dropped video connection does not affect the touch connection; the touch reader thread is independent of the video connection; dropping touch only releases the current left button and click-pairing state.
- Phone-side port constants: the `StreamClient` connection arguments come from `MainActivity`, host port fixed at 27183; `InputClient.PORT=27184` (`InputClient.java:33`), address fixed at `127.0.0.1` (`MainActivity.java:250`).

## 2. Byte Order and Primitive Types

- All multi-byte integers are little-endian; no alignment padding and no framing other than the length prefixes described below.
- String encoding: magic and line prefixes are ASCII; `note` and `DXL1` text are UTF-8; the line terminator is a single LF (`0x0A`); the host uses `strip()` to tolerate trailing spaces and CR.
- No floats are sent on the wire: timestamps, lengths, coordinates and statistics are all integers; a few phone-side parsers first convert to Java `float/double` and then truncate or round (`DXH1`, `DXP1`, `DXU1`).

| Type | Bytes | Wire meaning | Notes |
| --- | --- | --- | --- |
| u8 | 1 | action, notice code, note length | 0 to 255 |
| u16 | 2 | normalized touch coordinate | 0 to 65535 |
| i16 | 2 | scroll dx/dy | two's complement inside a half-word of z |
| u32 | 4 | width, height, fps, frame length, z | frame length is read as a signed int on Java |
| u64 | 8 | host timestamp | monotonic microseconds; Java reads it as a signed long |
| i64 | 8 | Java-side stamp value | used only for arithmetic and comparison, never encoded separately |

## 3. Video Handshake: DXS3 and DXS2

### 3.1 Byte Layout

`server.header(width, height, fps, note="")` (`host/server.py:85-97`) produces `DXS3`:

| Offset | Length | Type | Field | Constraints and notes |
| --- | --- | --- | --- | --- |
| 0 | 4 | 4s | magic | fixed ASCII `DXS3`; `DXS2` is the old-phone-compatible version without a note |
| 4 | 4 | u32 | width | capture/virtual-display pixel width; the host performs no range check |
| 8 | 4 | u32 | height | capture/virtual-display pixel height |
| 12 | 4 | u32 | fps | target encoding fps captured by the host at `_on_client` time; the phone uses it for PTS synthesis |
| 16 | 8 | u64 | hostNowUs | host monotonic clock in microseconds at `_now_us()` |
| 24 | 1 | u8 | note_len | 0 to 255; `DXS2` has no such byte and its fixed header ends at offset 24 |
| 25 | note_len | bytes | note | UTF-8; the host takes `encode("utf-8")[:255]` first and then writes the length |

- `DXS2` is exactly 24 bytes, identical to offsets 0 to 23 above, without `note_len` or `note`; when the 2.4.9 phone reads `DXS2` it uses `note=""` and treats the codec as H.264 (`StreamClient.java:263-347`).
- `DXS3` is at least 25 bytes (empty note) and at most 280 bytes (255-byte note).
- Note truncation is **by byte** after encoding, via `[:255]`, not by character; it can therefore cut a multi-byte UTF-8 character in half (the phone `decode` yields U+FFFD) or cut the `HEVC` or `x265` marker (the phone falls back to H.264; see 3.2 and risk R2 in section 12).
- The note is free text, not an enum. The current format built by `session._quality_note()` (`host/session.py:1014-1034`) is `<encoder name> <RC>[ Q<quality>] · <Mbps>Mbps[ · <capture backend>]`; encoder names map to `NVENC`, `NVENC HEVC`, `AMF`, `AMF HEVC`, `x264`, `x265`, with unknown values falling back to the raw encoder value or `?`; examples include `NVENC HEVC VBR Q20 · 40Mbps` and `AMF HEVC CBR Q17 · 80Mbps · DroidCapture`.
- Phone codec selection depends entirely on a case-sensitive note substring: `note.contains("HEVC") || note.contains("x265")` selects HEVC, otherwise H.264 (around `StreamClient.java:309-315`). An empty note, an old host, or a truncated marker all select H.264.
- The host `_on_client` (`host/session.py:1036-1053`) first computes `_wanted_fps()` (`min(configured fps, client_hz)`, using the configured fps when `client_hz` is 0), records `_stream_fps`, immediately calls `send_header(w,h,_stream_fps,_quality_note())`, and then starts the capture-boot thread; the fps in the header is a snapshot at that moment.

### 3.2 Handshake Sequence and Timeouts

1. The phone connects to `127.0.0.1:27183` (3000 ms connect timeout) and sets `TCP_NODELAY` and a 1 MiB receive buffer.
2. Before reading any handshake bytes, the phone sends: `DXH1 <hz>\n` if `panelMaxHz>0`, then always `DXP1 <portrait?1:0>\n` (`StreamClient.java:270-295`). The phone waits under the 3-second connect timeout of `connectAndStream`; the first hello packet may arrive about 1 second late right after `adb reverse` comes up.
3. After host `accept()`: if an old connection exists it is silently dropped (`_drop_client(quiet=True)`, log "上一路连接已断开，接受新连接"); `client_portrait` is reset to `None`; `_read_hello(conn, timeout=1.6)` is called; only then is the new connection installed as `self.conn`, with `TCP_NODELAY` and `SO_SNDBUF=256 KiB` set, the client count recorded, `_read_uplink(conn, hello_left, client_hz<=0)` started, and `on_client(addr)` invoked (`host/server.py:157-194`).
4. `_read_hello` (`host/server.py:196-224`): sets a 1.6-second timeout; while the buffer is under 32 bytes and has no LF it loops on `recv(HELLO_MAX-len(buf))`; an empty chunk (EOF) breaks out; any `OSError` (including timeout) returns `(0, buf)` immediately without parsing a partial line; `finally` restores the blocking timeout; after the loop it parses the first line with `_parse_hello(buf)`.
5. `_parse_hello` (`host/server.py:226-235`): takes the content before the first LF and `strip()`s it; it must start with `DXH1`; the bytes after the prefix are read, defaulting to `b"0"` when empty, and parsed as `int(float(token))`; only `ValueError` is caught; the result must be within `1..1000`, otherwise 0. Valid examples: `DXH1 120`, `DXH1 90.9` gives 90, `DXH1 1e2` gives 100, `DXH1 +120` gives 120; `DXH1 nan` gives 0; `DXH1 inf` or `DXH1 1e309` raises `OverflowError` (uncaught).
6. The host sends the `DXS3` handshake (or `DXS2`, but the 2.4.9 host always sends `DXS3`); the phone reads 4 magic bytes, requires bytes 0 to 2 to be `DXS` and byte 3 to be `2` or `3`, and otherwise throws `IOException("bad handshake " + magic)`; it then reads width, height, fps (signed int, 4 bytes each) and hostNowUs (8 bytes) little-endian. For `DXS3` it reads one more note-length byte and, when greater than 0, reads that many bytes and decodes UTF-8.
7. The phone computes `clockSkewUs = elapsedRealtimeNanos()/1000 - hostNowUs` (`StreamClient.java:320`), calls `decoder.setClockSkew`, `decoder.setCodec(note contains HEVC or x265)`, `decoder.setFormat(w,h,fps)`, and sends the same hello/facing pair **again** (`StreamClient.java:321-347`); the phone also resends hello when the window regains focus or the Surface is recreated.
8. During `_read_hello` the host has consumed at most 32 bytes; these bytes (including the hello line itself) are passed on as `hello_left` to `_read_uplink`. Only when a later `recv()` returns data does `_read_uplink` split and process any complete lines left in that buffer.

| Constant | Value | Purpose | Evidence |
| --- | --- | --- | --- |
| `HELLO_TIMEOUT` | 1.6 s | default wait in `_read_hello`; paid on every connection where an old app stays silent | `host/server.py:40,196` |
| `HELLO_LATE` | 3.0 s | initial recv timeout of `_read_uplink` when `need_hello=True`; after the timeout it switches to 0.5 s polling, so this is not a 3-second cutoff for hello | `host/server.py:41,250-260` |
| `HELLO_MAX` | 32 bytes | handshake read cap; at 32 bytes it stops reading even without LF and attempts to parse | `host/server.py:42,209-210` |
| `HELLO_GRACE` | 2.5 s | grace period before `session._ensure_capture` starts capture while waiting for `client_hz` | `host/session.py:1108,1129` |
| `CAPTURE_BOOT_WAIT` | 6.0 s | fallback upper bound for the capture-boot thread | `host/session.py:947,1107,1223` |
| `UPLINK_POLL` | 0.5 s | uplink reader poll timeout used to notice stop or connection replacement | `host/server.py:71` |

### 3.3 Late-Hello Self-Healing

- **[Source-confirmed]** Arrives within the handshake window: `_read_hello` returns `hz>0`; the fps in the header sent by `_on_client` is already `min(configured fps, hz)`.
- **[Source-confirmed]** Arrives after the handshake (after 1.6 seconds, delayed by `adb reverse`, or sent by the phone's second send): as long as `client_hz==0`, `_read_uplink` accepts and sets `client_hz` whenever it sees a `DXH1`, logging "手机面板刷新率 %dHz（握手之后才到）" (`host/server.py:308-314`).
- **[Source-confirmed]** If `session._ensure_capture` (`host/session.py:1110-1150`) has not started capture and `client_hz<=0`, it first waits `HELLO_GRACE=2.5` seconds; it then checks `_wanted_fps()` twice and, if the wanted fps changed, restarts capture and logs "编码帧率 %d → %d fps（对齐手机面板 %dHz）". `_pump_loop` (`host/session.py:1211-1238`) rechecks every 1 second and restarts capture when `_wanted_fps()[0] != _stream_fps`.
- **[Source-confirmed]** A late hello does not trigger a new handshake: the fps in the header already sent is the old snapshot; the phone's `decoder.setFormat(w,h,fps)` still uses the old fps while capture may have switched to a new rate (see risk R7 in section 12).
- **[Source-confirmed]** Once `client_hz>0`, later `DXH1` lines are ignored; the panel rate cannot change within one connection except by reconnecting (rotation-driven re-handshakes are handled at the upper layer by stopping and restarting).
- **[Source-confirmed]** If the phone only sent hello + DXP1 before the handshake and no uplink bytes follow, DXP1 may remain in `hello_left` unprocessed; the 2.4.9 phone sends hello + DXP1 again after the handshake, so the normal path is triggered by the next recv (see 5.3 and section 9).
- **[Needs device]** The actual distribution of first-packet delay through `adb reverse`, whether the 2.5-second grace always covers it, and how MediaCodec pacing behaves when the header fps and capture fps diverge after a late hello.

## 4. Video Frame Format and Timestamps

### 4.1 Frame Wire Layout

| Offset | Length | Type | Field | Notes |
| --- | --- | --- | --- | --- |
| 0 | 4 | u32 | length | payload byte count; read as a signed int by the phone; valid range 1 to 8388608 |
| 4 | 8 | u64 | stampUs | host monotonic timestamp in microseconds; read as a signed long by the phone |
| 12 | length | bytes | payload | Annex-B access unit, no padding, no alignment |

- The frame header is produced by `struct.pack("<IQ", len(data), ts)` (`host/server.py:402-435`); a frame is `12-byte header + payload` sent with `sendall`, with no extra framing, checksum or sequence number.
- Host `put(units)`: `units` is a list of `(bytes, is_keyframe[, timestamp_us])`; `is_keyframe` currently does not affect sending; if a third item is given it is used as `stampUs`, otherwise the time of the `put` call from `_now_us()` is used. `put` does not check that the payload is non-empty or `<= MAX_UNIT`; an empty payload writes a frame with length=0, and a payload over 8 MiB writes the entire frame, but the phone rejects both before reading the stamp.
- Host write failure policy: `_write` waits for writability in 0.25-second `select` slices; if it still cannot write after a cumulative `send_stall=2.0` seconds it gives up, logs "手机停止接收数据（2.0 秒写不进去），断开等它重连", and silently drops that connection; counters are `sent/bytes/send_ms/slow` (a frame taking at least 25 ms is counted as slow).
- Phone frame loop (`StreamClient.java:384-427`): reads 4 length bytes; if `len <= 0 || len > MAX_UNIT` it immediately throws `IOException("bad frame length " + len)` **without reading** the 8 stamp bytes; otherwise it reads 8 stamp bytes and exactly `len` payload bytes, then `bytes += len + 12` and `frames++`. At EOF the custom `readIntLE` throws `IOException("eof")`; `readFully` throws `EOFException` on truncation.
- Stream order: one handshake followed by zero or more frames, with no end marker; the stream ends when the connection closes or the phone disconnects. A normal stream has at least one frame; after a handshake with no frames the phone gets EOF when reading the first frame length.

### 4.2 Timestamp Semantics

- **[Source-confirmed]** The host timestamp source is `clock.now_us() = int(time.monotonic() * 1000000)` (`host/clock.py:17`); the handshake `hostNowUs` and frame `stampUs` share the same monotonic clock; it is not wall-clock time and is unaffected by system clock steps.
- A frame's `stampUs` means "the moment the host handed this frame to `put()`", or the capture timestamp if one was passed in; the phone's `recvUs` is "phone monotonic time after reading the whole payload minus `clockSkewUs`". Their difference `latUs` is used for stale-frame checks, statistics sampling and clock corrections.
- End-to-end latency to glass is computed separately in `VideoDecoder`: `nowUs - hostStampUs`, where `nowUs` is taken just before `releaseOutputBuffer(idx, true)`; host timestamps are paired with decoder output through parallel queues (see 7.5).
- The timestamp is a u64 bit pattern received as a signed Java long: wire values at or above 2^63 become negative. The host monotonic clock would need about 290,000 years to reach 2^63 microseconds, so this does not occur in practice, but vectors cover the boundary to freeze the bit-pattern semantics.

### 4.3 Legacy DXS Compatibility

- **[Source-confirmed]** The 2.4.9 phone only accepts magic `DXS2` or `DXS3`; `DXS1`, `DXS4` and lowercase `dxs3` all throw `bad handshake <magic>` (the error message decodes the 4 bytes with the platform default charset, which for ASCII input is the four characters).
- **[Source-confirmed]** `DXS2` has no note: after reading 24 bytes the phone treats subsequent bytes as frame headers; note is empty and the codec is H.264.
- **[Source-confirmed]** The 2.4.9 host always sends `DXS3`. An old host that sends only `DXS2` is decoded fine by the 2.4.9 phone as H.264; whether an old phone accepts `DXS3` depends on its magic check implementation. A source comment claims the note-length prefix lets old phones stop after the bytes they expect, but the 2.4.9 `StreamClient` explicitly accepts both `DXS2` and `DXS3`; the exact version threshold for historical APKs is listed as **[Needs device]**.

## 5. Control Uplink Channel (phone to host, shares 27183)

### 5.1 Line Reading and Framing

- Phone uplink function `up(line)` (`StreamClient.java:248`): locks `upLock`, calls `os.write((line + "\n").getBytes("UTF-8"))` then `flush()`, swallowing exceptions; every line therefore ends with LF, with no CR and no BOM.
- Host `_read_uplink` (`host/server.py:237-276`): first `settimeout(HELLO_LATE if need_hello else UPLINK_POLL)`; loops on `recv(1024)`; on `socket.timeout`, if `need_hello` it sets it `False` and calls `settimeout(0.5)`, then continues; `OSError`, an empty chunk, connection replacement (`self.conn is not conn`) or server stop all end the loop; `finally` restores `settimeout(None)`.
- The buffer is split on LF and each line is `strip()`ped before `_handle_uplink_line`; if the remaining incomplete line is longer than `400` bytes (`UPLINK_LINE_MAX`), the whole remaining buffer is dropped (`buf = b""`). A complete overlong line that arrived with LF is still processed (an unknown prefix is ignored); garbage over 400 bytes without LF cannot grow memory without bound.
- Empty lines, whitespace-only lines and unknown prefixes are ignored; prefix matching uses `startswith` with no word boundary.
- Handshake leftovers in `hello_left` are not parsed immediately when `_read_uplink` starts; they are split only after the first successful `recv()`, together with the new bytes.

### 5.2 The Five Uplink Line Kinds

| Prefix | Wire format | When and how often sent | Host side effect | Parsing details |
| --- | --- | --- | --- | --- |
| `DXH1` | `DXH1 <hz>` | Before the handshake (only when `panelMaxHz>0`) and after it, once each; resent on window focus or Surface recreation | Sets `client_hz`; logs "手机面板刷新率 %dHz" or "手机面板刷新率 %dHz（握手之后才到）" | Parsed only while `client_hz==0`; `_parse_hello` rules in 3.2 |
| `DXP1` | `DXP1 <0 or 1>` | Before and after the handshake, once each; resent when orientation changes | Logs "手机方向: 竖屏" or "横屏" when `client_portrait` changes; reset to `None` when a new connection is accepted | `int(float(token or 0)) != 0`; catches only `ValueError`; invalid values ignored; `None/False` means landscape; non-zero (including negative) means portrait |
| `DXU1` | `DXU1 <recv_fps> <shown_fps> <kbps> <latency_ms>` | At the end of each 2-second statistics window | Writes `client_stats` and `client_stats_at=time.time()` | At least 4 whitespace-separated tokens; the first 4 via `int(float(p))`; any negative value drops the whole line; extra tokens ignored; see 5.3 |
| `DXL1` | `DXL1 <free text>` | When decoder/link events occur | Strips surrounding whitespace, decodes UTF-8 (invalid bytes become U+FFFD); when non-empty logs "手机: " plus the first 200 characters | Truncated to 200 characters; empty text not logged; single-line logging relies on the text containing no newline |
| `DXK1` | `DXK1` (any trailing bytes allowed) | When the decoder falls behind, lacks SPS/PPS, the input queue is full, etc.; throttled to 250 ms on the phone | `keyframe_requests += 1`; calls `on_keyframe_request()` with exceptions swallowed | Any line starting with `DXK1` counts; the host itself writes no log; the changelog says upper-layer logs at most one line per 2 seconds |

- The host dispatch order is `DXU1`, `DXL1`, `DXP1`, `DXK1`, `DXH1` (`host/server.py:278-314`); no prefix is a prefix of another, so order does not affect correctness.
- `_parse_stats` (`host/server.py:316-329`) itself does not check for the `DXU1` prefix; it only takes content after the first 4 bytes; the dispatcher checks the prefix first. Calling `_parse_stats(b"dxu1 1 2 3 4")` directly returns numbers; that is an implementation detail, not the defined line format.
- Lenient token examples (**[Source-confirmed]** Python behavior): `+120`, `1e2` and `1_20` are accepted by `float()`; `-0.4` truncates to 0 through `int(float())` and does not trigger the negative rejection; `nan` raises `ValueError` and is ignored; `inf`/`1e309` raises an uncaught `OverflowError`.
- Unknown prefixes, empty lines and whitespace-only lines are silently ignored with no log; exceptions from `DXL1` or `DXK1` callbacks are swallowed and do not terminate the uplink thread; however an `OverflowError` from `DXH1`/`DXP1`/`DXU1` propagates out of `_read_uplink` and terminates that connection's uplink thread.

### 5.3 DXU1 Statistics Semantics

The phone builds one at the end of each window of at least 2000 ms (`StreamClient.java:490-604`):

- `secs = max(nowMs - lastReport, 1)` in milliseconds; `frames` in the window is the number of frames read and queued successfully; `bytes` is the total of payload plus the 12-byte frame headers.
- `recv_fps = Math.round(frames * 1000.0 / secs)`.
- `shown_fps = Math.round((renderedNow - shownPrev) * 1000.0 / secs)`, where `rendered` comes from `VideoDecoder.renderedFrames`.
- `kbps = Math.round(bytes * 8.0 / secs)` (equivalent to `mbps * 1000` since `mbps = bytes*8/1000/secs`).
- `latency_ms`: prefers `decoder.latencyP50Ms()` (median displayed latency); if that is < 0 (no samples yet), falls back to `latSum / latCount / 1000.0` (average receive latency); if still no samples it is -1; finally clamped with `max(latencyMs, 0)` and rounded with `Math.round`.
- `Math.round` is Java half-up rounding (`floor(x + 0.5)`), not Python's banker's rounding; for negative halves it rounds toward zero, e.g. `-0.5 -> 0`. Tests fix this with `java_round`.
- Example: 2 seconds, 240 frames, 3,000,000 bytes, 240 shown frames, no p50 samples, `latSum=30000, latCount=2` yields `DXU1 120 120 12000 15` (15 comes from half-up rounding of `15.0`).
- A statistics window reset clears only `frames, bytes, latSum, latCount, latMin, lastReport`; it does not clear `latMinAll` or `latFloorUs` (those are cleared only on whole-offset corrections or baseline resets).

## 6. Touch Channel (27184, phone to host)

### 6.1 Record Layout and Stream

`touch.REC = struct.Struct("<BHHI")` (`host/touch.py:37`), fixed 9 bytes:

| Offset | Length | Type | Field | Meaning |
| --- | --- | --- | --- | --- |
| 0 | 1 | u8 | action | 1 DOWN, 2 MOVE, 3 UP, 4 SCROLL, 5 RCLICK, 6 NOTICE; others ignored |
| 1 | 2 | u16 | x | normalized horizontal coordinate inside the image, 0 to 65535; notice code for NOTICE |
| 3 | 2 | u16 | y | normalized vertical coordinate inside the image, 0 to 65535; ignored for NOTICE |
| 5 | 4 | u32 | z | used only by SCROLL: low 16 bits signed dx, high 16 bits signed dy; other actions write 0 or it is ignored |

- On the wire it is a **length-prefix-free record stream**: one TCP connection may carry any number of 9-byte records; TCP fragmentation and coalescing are reassembled at 9-byte boundaries by the receiver.
- Phone `InputQueue.pack` (`InputQueue.java:204-216`) writes explicit little-endian bytes; `InputClient.touch/scroll/notice` build records and hand them to a background thread that writes them in batches.
- Host `_read` (`host/touch.py:466-495`): `settimeout(1.0)`, `recv(4096)`; timeout continues, EOF/`OSError` exits; the loop consumes complete records with `unpack_from` and keeps a trailing `<9`-byte remainder for the next chunk; at EOF the remainder is silently dropped; `finally` closes the connection, calls `release("手机断开")` and logs "触摸通道已断开".
- The host allows several simultaneous touch connections (`listen(2)`, one reader thread per connection), sharing one `Injector` and the double-click/pressed state with no mutex.

### 6.2 Actions and Notice Codes

| Action | Value | Phone origin | Host behavior (`_apply`) | Notes |
| --- | --- | --- | --- | --- |
| `DOWN` | 1 | single-finger down, end of a two-finger gesture | May snap to the previous click point; injects left button down; clears MOVE merging | Double-click pairing in 6.6 |
| `MOVE` | 2 | single-finger movement beyond touchSlop | Refreshes the pressed time while held; moves the cursor | Within a batch only the newest consecutive MOVE is kept |
| `UP` | 3 | single-finger up, cancel, start of two-finger gesture, long-press recognition | Uses the snap point if snapping and counts `double++`; records `_last_click` if it is a clean click; injects left button up | Always ends the pressed state |
| `SCROLL` | 4 | two-finger drag | Forgets click pairing; decodes dx/dy from z; passes to `Injector.scroll` | Injects no mouse buttons |
| `RCLICK` | 5 | long-press, two-finger tap | Forgets click pairing; injects right click (move, right down, 20 ms, right up) | Uses x/y from the record directly |
| `NOTICE` | 6 | screen off, screen on, app killed by the system | Forgets click pairing; uses x as the notice code; logs and calls `on_notice` | Injects no input |
| Other | 0, 7 to 255 | should not occur | Ignored, but `stats["events"]` still increments | No exception |

| Notice code | Constant | Host log/callback text |
| --- | --- | --- |
| 1 | `SCREEN_OFF` | 手机熄屏了 —— 画面会停在最后一帧，点亮手机即可恢复 (the phone screen is off; the picture freezes on the last frame until the screen is turned on) |
| 2 | `SCREEN_ON` | 手机亮屏了 (the phone screen is on) |
| 3 | `APP_GONE` | 手机上的 DroidExtend 被系统关闭了 —— 投屏已中断 (DroidExtend on the phone was closed by the system; casting has stopped) |
| Other | none | 手机发来通知 %d (notice from the phone: %d) |

- `NOTICE_TEXT` is defined at `host/touch.py:49-53`; the unknown-code fallback format is in `_notice` (`host/touch.py:587-601`). Notice text is Chinese and the UI stays Chinese; English documents quote the Chinese and give the meaning.
- On `APP_GONE` the phone sends the notice and then `input.flush(400)` (`MainActivity.java:1488-1489`) to deliver it before the process exits; SCREEN_OFF/ON are sent at lines 1440/1442.

### 6.3 Coordinate Encoding and Host Mapping

- Phone normalization: `InputClient.clamp(v)` (`InputClient.java:247-253`) computes `Math.round(v * 65535.0)` for input `v` and clamps to 0 to 65535; NaN becomes 0, positive infinity clamps to 65535 and negative infinity to 0. Coordinates come from touch positions on the Surface divided by view dimensions; the display mode (contain or fill) is decided on the phone.
- Java `Math.round(x) = floor(x + 0.5)` differs from Python `round` at exact `.5`: `(0.5/65535)*65535 = 0.5` gives 1 in Java and 0 with Python `round(0.5)`; `(2.5/65535)*65535 = 2.5` gives 3 in Java and 2 in Python. Vectors cover these points (`coordinate_vectors` in `touch.json`).
- The host performs no extra range check on `x/y`; a u16 on the wire can only represent 0 to 65535. Passing an out-of-range value to `struct.pack("<BHHI", ...)` raises `struct.error` (covered by tests).
- Host mapping (`Injector._screen`, `host/touch.py:284-289`): for the target rectangle `rect` (the virtual-display rectangle, falling back to the whole virtual desktop) it computes `x = left + nx/65535.0 * max(width-1, 1)` and `y = top + ny/65535.0 * max(height-1, 1)`.
- Injected coordinates (`Injector._move_to`, `host/touch.py:291-311`): maps the floating screen position back onto the whole desktop rectangle `desk`, 0 to 65535: `ax = round((x - desk.left) * 65535.0 / max(desk.width-1, 1))`, same for `ay`, clamped 0 to 65535; sent as `MOUSEEVENTF_MOVE | ABSOLUTE | VIRTUALDESK`. The 0 to 65535 grid of the desktop rectangle and the pixel position round-trip one-to-one.
- `_abs(nx, ny)` (`host/touch.py:181-192`) is used by another path: direct pixel positioning over the whole virtual desktop via `round(nx*w/65535)` followed by normalization again; it differs from `_move_to`, and the vectors only fix the formula used by `_move_to`.
- Coordinate contract: the phone normalizes inside the currently displayed video rectangle and the host maps to the target display rectangle, so letterboxing or stretching does not affect "tapping the top-left of the picture lands at the top-left of the screen". The target rectangle has a 1-second TTL cache and follows display moves (`_sync`).

### 6.4 Scroll Encoding and Wheel

- Phone `InputClient.scroll(dx, dy)` (`InputClient.java:211-215`): truncates `dx/dy` to int, clamps each to `-32768..32767` (int conversion first, then clamp), then `ix = clamp & 0xFFFF`, `iy = clamp & 0xFFFF`, `z = ix | (iy << 16)`, and writes `x=0, y=0`.
- Host decoding (`host/touch.py:580-583`): `dx = unpack("<h", pack("<H", z & 0xFFFF))[0]`, `dy = unpack("<h", pack("<H", (z >> 16) & 0xFFFF))[0]`. The low 16 bits are always signed dx and the high 16 bits always signed dy; `z=0x00F0FF88` decodes to `dx=-120, dy=240`, with record bytes `04 00 00 00 00 88 ff f0 00` (hex `040000000088fff000`).
- Before 1.6.0 `z` was u16 and the record was 7 bytes `<BHHH>`; the high 16 bits were ignored so vertical scroll was always 0. Version 1.6.0 changed it to 9 bytes `<BHHI>`; both ends must be upgraded together (an old APK against the 9-byte host misaligns 7-byte records with following bytes).
- Phone gesture to `scroll`: two-finger center `twoX = average x * aspect`, `twoY = average y` (`MainActivity.java:983-989`); on movement `dx = mx - lastCx`, `dy = my - lastCy`, and `SCROLL` is sent only when `abs(dx)>0.5 or abs(dy)>0.5` (`MainActivity.java:1052-1071`). `aspect` multiplies only X, not Y; this is known audit item M3, and the scale and direction are listed as **[Needs device]**.
- Host `Injector.scroll(dx, dy)` (`host/touch.py:361-381`): if the left button has been held for `0 < held < 30 s`, it treats the scroll as part of a drag and returns 0 (no wheel injected); if `held >= 30 s` it first calls `release("按住超过 30 秒没有动作")` and then continues; it adds `dy` to `_wheel` and `dx` to `_hwheel`; for each direction, when the absolute accumulator is `>= 40` it sends one notch of ±`WHEEL_DELTA=120` and subtracts ±40 from that accumulator (remainder kept); vertical uses `MOUSEEVENTF_WHEEL`, horizontal uses `MOUSEEVENTF_HWHEEL`, and `data = step & 0xFFFFFFFF` (negative values as 32-bit two's complement, read as signed by Windows).
- Accumulators are cleared by `up()` and `release()`; `release()` only clears accumulators without injecting when not pressed; when pressed it sets `_down=False`, clears accumulators, injects left button up and logs "触摸手势已被重置（原因）".
- A single `scroll(dx,dy)` call can produce several notches (e.g. `dy=80` sends two +120 notches, `dy=-80` sends two -120 notches); if one call carries both dx and dy and crosses both thresholds, vertical notches are sent before horizontal ones. The threshold test is `abs(acc) >= 40`; floating accumulation is used only there, and vectors use integer inputs to avoid floating error.
- Wheel direction semantics (finger down on the phone gives `dy>0` and the host sends +120; finger right gives `dx>0` and the host sends +120 HWHEEL) are source-confirmed sign mappings; whether +120 scrolls content up or down on Windows, whether it feels natural, and whether two-finger sensitivity is right are **[Needs device]**.

### 6.5 Phone Gestures and InputQueue

- Single finger: `ACTION_DOWN` sends `DOWN`; `ACTION_MOVE` is throttled after exceeding touchSlop; `ACTION_UP/CANCEL` sends `UP` (`MainActivity.java:1033-1105`).
- Long press: when recognized, sends `UP` first and then `RCLICK` at the pressed point (`MainActivity.java:999-1009`).
- Two fingers: when the second finger lands, sends `UP` for the first finger, enters two-finger scroll mode and records the center; center movement sends `SCROLL`; lifting the second finger ends it; a two-finger tap (short duration and small movement) sends `RCLICK` (`MainActivity.java:1037-1098`).
- Single-finger MOVE during a gesture is merged by `InputQueue` and throttled to 16 ms (`InputClient.MOVE_INTERVAL_MS=16`, `InputClient.java:68`).
- `InputQueue` model (`android/src/com/droidextend/InputQueue.java`):
  - Action constants: DOWN=1, MOVE=2, UP=3, SCROLL=4, RCLICK=5, NOTICE=6; `SIZE=9`, `MAX_EVENTS=256`.
  - Every `add(action,x,y,z)` first sets `lastX=x; lastY=y` (for all actions, including the 0,0 of SCROLL/NOTICE); MOVE does not enter the event queue but writes the single `move` slot, with a newer MOVE overwriting an older one (`mergedMoves++`) and recording `moveSeq=seqIn`; non-MOVE events are appended to `events` and `seqIn` increments.
  - When a non-MOVE event arrives and `events.size() >= 256`: `dropped += events.size()`, clear `events`, set `releaseWanted=true` and `pressed=false`, then append the current new event (the new event is kept; the old backlog is dropped as a whole); the pending `move` slot is not cleared (risk in section 12).
  - `drain(now, intervalMs)`: if `releaseWanted`, first writes a repair record `UP(lastX, lastY, 0)` and clears the flag; then pops events in order, emitting the pending MOVE before an event when `moveSeq <= seqOut`; after the loop, if a `move` remains and (its 16 ms interval is due or this round already emitted other records), emits that MOVE; returns `byte[]` or `null`.
  - `waitMs(now, intervalMs)`: 0 if a release or events are pending; 400 if no MOVE; otherwise remaining throttle time (at least 1 ms).
  - `size()` = events count + pending MOVE (0 or 1) + pending release (0 or 1).
  - Vectors directly reproduce the 10 scenarios of `InputQueueTest.java` (MOVE does not occupy the queue, overflow release, order preserved, MOVE before DOWN, MOVE after UP, throttle wait, position piggyback, drain, little-endian packing, old MOVE overwritten), and add SCROLL/NOTICE overwriting `lastX/lastY` combined with overflow.

### 6.6 Host Processing, Double-Click and Release

- Batch merging (`_apply_all`, `host/touch.py:497-517`): `received += len(recs)`; each run of consecutive MOVE records is collapsed to its newest record (`merged += original - kept`); all other actions keep their order and go through `_apply` one by one. RCLICK, SCROLL, NOTICE, DOWN and UP all break a MOVE run.
- Double-click pairing (`_down/_move/_up`, `host/touch.py:519-561`): on down, if `_last_click` exists and the time since the last up is `<= double_click_time()` (Windows `GetDoubleClickTime()/1000`, fallback 0.5 s) and `abs(dx) <= 1966.05` and `abs(dy) <= 1966.05` (`0.03 * 65535`), both down and up snap to the previous click point; any MOVE in between marks a drag and clears pairing; on up, a clean click records `_last_click=(monotonic,x,y)` for pairing with a third click; a snapped up counts `stats["double"] += 1`.
- RCLICK, NOTICE, SCROLL and `release()` all call `_forget_click()` to prevent pairing across gestures; movement clears `_last_click` and `_snap`.
- Injector exceptions inside `_apply` are caught and logged as "注入输入失败: %s", never terminating the reader thread; unknown actions enter no branch, while `events` still increments.
- Watchdog (`_watchdog`, `host/touch.py:446-450`): every 2 seconds, if `held_for() > STUCK_AFTER=30` it calls `release("手机长时间没有动作")`; on `stop()` it calls `release("触摸服务已停止")` if still held; on disconnect it calls `release("手机断开")`.
- A touch disconnect affects only the touch channel and does not clear host video state; after reconnecting, gesture state is clean (pressed flag, click pairing and accumulators are all reset).
- With several touch connections present, their reader threads call the same `Injector` and `TouchServer` state fields concurrently without a lock; this is the current result of "reconnect allowed, single connection not enforced" and is listed as risk R4.

## 7. Clock, Drift, Latency and PTS

### 7.1 Clock Sources and Initial Offset

- Host: `clock.now_us() = int(time.monotonic() * 1000000)` (`host/clock.py:17`), monotonic and unaffected by wall-clock steps; shared by handshake and frames.
- Phone: `SystemClock.elapsedRealtimeNanos() / 1000`, includes sleep time and counts from boot; a different source from the host monotonic clock.
- At handshake: `clockSkewUs = phoneNowUs - hostNowUs` (a single measurement including host header write, network and scheduling delays); afterwards the phone treats `phoneNowUs - clockSkewUs` as a "receive time" comparable to the host.
- Whether the phone is sleeping and delays between two clock reads enter the offset; therefore the protocol does not assume skew is exact and relies on the correction loop below.

### 7.2 Receiving, Stale Frames and Dropping

- Per frame: `recvUs = phoneNowUs - clockSkewUs`; `latUs = recvUs - stampUs` (`StreamClient.java:384-427`).
- If `latUs > STALE_SKIP_US=120000` (strictly greater; exactly 120000 is not skipped), it calls `decoder.skipToNextKey("behind by " + latUs/1000 + " ms")` and continues reading later frames (the connection is not dropped).
- Decoder `feed(data, offset, length, hostStampUs, recvUs)` returns `false` when the frame was not queued (for example missing SPS/PPS or a temporarily full input buffer); the phone retries for at most `FEED_RETRY_MS=100` ms and then calls `skipToNextKey("decoder busy")`.
- `skipToNextKey` (`VideoDecoder.java:211`): sets `awaitKey=true`, calls `codec.flush()` (or reset on failure), clears timestamp/receive/handed queues and display-latency window state, starts a drain, emits the event "behind (...), asking the host for a keyframe" and calls `askKeyframe -> StreamClient.requestKeyframe()`; while `awaitKey` is set, non-keyframes are skipped and counted; queuing resumes at a keyframe (H.264 NAL 5, HEVC IRAP 16 to 21).
- `requestKeyframe()` (`StreamClient.java:237-246`) sends `DXK1\n` with a 250 ms minimum interval; the host can only notify the capture side through `on_keyframe_request` to force an IDR; the protocol itself does not guarantee response latency.
- After `everConnected` the phone keeps reconnecting if the link drops; only after `IDLE_RELEASE_MS=60000` of disconnect does it call `onDisconnected` to let the UI sleep (2.4.9 changed the 10-second exit to a 60-second idle release; no wire format change).

### 7.3 Sampling Window and Statistics

- Sampling condition (strict interval): `-1000000 < latUs < 5000000`. Samples outside the interval enter no latency statistic.
- Once sampled: `latSum += max(latUs, 0)`; `latCount++`; if `latUs > 0` then `latMin = min(latMin, latUs)`; `latMinAll = min(latMinAll, latUs)` (may be negative, initial +infinity/Long.MAX_VALUE).
- The statistics window closes every ≥ 2000 ms and sends `DXU1`; the latency used for the report is the displayed-latency p50 when available (see 7.5), else `latSum / latCount / 1000.0`, else -1; at send time it takes `max(latencyMs, 0)` and applies Java half-up rounding.
- Report-end reset: `frames=0, bytes=0, latSum=0, latCount=0, latMin=+infinity, lastReport=now`; it does **not** reset `latMinAll` or `latFloorUs`. Whole-offset corrections (early/report) reset `latMinAll`, `latFloorUs`, `latMin`, `latSum`, `latCount`, `frames`, `bytes` and `lastReport`.
- When a report triggers a whole-offset correction it does `continue` directly and does not send `DXU1` for that window, to avoid sending pre-correction statistics.

### 7.4 The Three Correction Paths

| Path | Trigger | Action | State reset | Log | Evidence |
| --- | --- | --- | --- | --- | --- |
| Early whole-offset correction | `!clockFixed && frames>0 && frames%10==0 && frames<=120 && latMinAll<-3000` | `fix = max(latMinAll, -2000000)`; `clockSkewUs += fix`; `decoder.setClockSkew`; `clearLatency`; `clockFixed=true` | Resets `latMinAll`, `latFloorUs`, `latMin`, `latSum`, `latCount`, `frames`, `bytes`, `lastReport` | "clock fix (early): frames arrived X ms before they were sent, offset corrected" | `StreamClient.java:449-470` |
| Report whole-offset correction | At each ≥2000 ms report when `latMinAll < -3000` | Same as above, `fix=max(latMinAll,-2000000)`; skips this DXU1 | Same as above, and sets `lastReport=now` | "clock fix: ..." | `StreamClient.java:490-505` |
| Slow drift correction | At each ≥2000 ms report (when no whole-offset correction) and `latMin != +infinity` | If `latFloorUs==+infinity` set it to `latMin`; otherwise `excess = latMin - latFloorUs`: if `abs(excess) > 1500` reset `latFloorUs = latMin`; else if `abs(excess) > 50` then `clockSkewUs += excess` and update the decoder; otherwise nothing | Does not reset whole-offset state; only the report window resets | "clock resync: the two clocks drifted X ms, offset corrected" | `StreamClient.java:515-541` |

- Boundaries (**[Source-confirmed]**, fixed by vectors): the whole-offset threshold is strict `< -3000`; `-3000` does not fix, `-3001` does; the clamp lower bound is `-2000000`; drift thresholds are strictly greater: `abs(excess)==50` does not adjust, `51` adjusts, `1500` adjusts, `1501` resets the baseline; the first positive sample only establishes the baseline and does not change skew.
- Unreachability of the `-2000000` clamp: the sampling window requires `latUs > -1000000`, so on the normal path `latMinAll` is always greater than -1000000 and the whole-offset `fix` cannot actually be smaller than -999999; the `-2000000` clamp is defensive code that would only trigger if the sampling window were widened. Vectors keep it as a decision-level boundary.
- Division of labour: `latMinAll` looks at the global minimum of all samples (including negative) to detect a one-sided offset where a whole segment arrives early; `latMin` looks only at the minimum positive sample to track slow drift; only whole-offset corrections set `clockFixed`, and the early correction is attempted only once (until reconnect).
- Historical lesson (changelog 2.1.0/2.1.1): a "minimum of the first 20 frames" controller and a slow-drift controller were once used together and fought each other, producing bimodal latency; the current implementation has only the single controller above, and the Rust port must not add a second one.

### 7.5 Latency Metrics, Display Latency and PTS Synthesis

- End-to-end display latency (`VideoDecoder.noteShown`, `VideoDecoder.java:934-964`): just before handing the output buffer to the Surface it takes `nowUs = phoneNowUs - clockSkewUs`; if `hostStampUs <= 0` it ignores the sample; `lat = nowUs - hostStampUs`; if `lat > 10_000_000` (10 s) or `lat < -2000` (-2 ms) it ignores the sample; if `lat < 0` it clamps to 0; it records `shownLatencyUs = lat`; if `lat > 0` it stores it in a 256-slot ring window `latWin`; it updates the maximum `shownLatencyMaxUs`; latency is split into `netUs = max(recvUs - hostStampUs, 0)` and `decodeUs = max(nowUs - recvUs, 0)`.
- Percentiles (`latencyP50Ms` / `latencyP90Ms`, `VideoDecoder.java:291-310`): take at most `LAT_WINDOW=256` samples from the window; when `n == 0` return `shownLatencyUs < 0 ? -1 : shownLatencyUs/1000.0`; otherwise sort and take index `i = round((n-1)*p/100.0)`, clamped to 0..n-1, returning `a[i]/1000.0`. `clearLatency()` empties the window, sample count, maximum and shownLatency.
- Pairing host timestamps with decoder output: `queueInputBuffer` uses the synthetic PTS `frameIndex * 1000000L / Math.max(fps, 1)` (integer division, microseconds; `VideoDecoder.java:697`), then `frameIndex++`; it appends `hostStampUs`, `recvUs` and `handedUs` to the three queues `stamps/recvs/handed`; when the combined length of the three queues exceeds 480 they are all `clear()`ed. On output, the head values are taken for latency computation.
- PTS synthesis assumes "the Nth output buffer corresponds to the Nth queued frame", i.e. no B-frame reordering; the capture side uses a low-latency no-B-frame configuration (changelog 2.4.0: zero reorder delay, no lookahead). If B-frames or out-of-order decoder output are introduced later, both PTS and latency queues must be redone; listed as risk R7.
- Decoder configuration (`VideoDecoder.configure`): MIME is `video/hevc` or `video/avc`; `csd-0` is Annex-B concatenated SPS/PPS (H.264 needs NAL 7 and 8; HEVC needs VPS 32, SPS 33, PPS 34; VPS may be absent, SPS/PPS must be present, otherwise a keyframe is requested); `KEY_MAX_INPUT_SIZE=4 MiB`; `KEY_FRAME_RATE=fps`; first tries 0 with `KEY_LOW_LATENCY=1` and `latency=1`, on failure retries without the low-latency keys; prefers hardware decoders (skipping `c2.android.*` and `omx.google.*`).
- Keyframe detection: scans Annex-B start codes `00 00 01`; H.264 checks that the NAL type of the byte after the start code is 5; HEVC uses the 2-byte header `(b0 >> 1) & 0x3F` in 16 to 21 (BLA/IDR/CRA). CSD scanning is also Annex-B based.

## 8. Compatibility Matrix and Old-APK Requirements

### 8.1 Versions and Protocol Capabilities

| Capability | Introduced (changelog/source) | Old-end behavior | 2.4.9 compatibility | Verification level |
| --- | --- | --- | --- | --- |
| 9-byte touch `<BHHI>` (z 32-bit) | 1.6.0 (changelog 1.6.0 item 4) | Before 1.6.0 it was 7 bytes `<BHHH>`; mixing old and new misaligns | 2.4.9 host accepts only 9 bytes; old APK with new host has no touch support | Source-confirmed; old-APK combinations need device |
| `DXH1` panel refresh rate | 1.7.0 | A 1.6.x host does not read the phone-to-host direction and ignores it; an old app sends no hello and the host uses the configured fps after 1.6 s | New app with old PC is harmless; old app with new host runs at configured fps | Source-confirmed; device test for first-packet delay |
| `DXU1` / `DXL1` uplink | 1.8.4 | Old host does not read that direction; old app does not reply and the host uplink thread blocks silently | Fully backward compatible; old app simply has no statistics or event log | Source-confirmed |
| `DXP1` orientation | 1.8.6 (versionCode 27) | 1.8.5 host reads hello as a single float, so DXP1 must be on its own line or the whole line is discarded; old app sends no DXP1 and is treated as landscape | New host accepts old app as landscape; new app with old host has DXP1 ignored or stuck at the newline | Source-confirmed; old-APK combinations need device |
| `DXS2` timestamp / `DXS3` note | server.py comment says DXS2 added the timestamp and DXS3 the quality note; the changelog shows handshake quality parameters already at 1.4.0 | 2.4.9 phone accepts `DXS2` and `DXS3`, rejects `DXS1`; `DXS2` has no note and is H.264 | 2.4.9 host sends `DXS3`; whether an old phone accepts `DXS3` depends on its magic check | Source-confirmed; exact version threshold and old APKs need device |
| HEVC selection (note contains `HEVC` or `x265`) | 2.1.0 | Old phones may not understand the note or only support H.264; old host notes contain no HEVC | New host + old APK: affected only if the old APK also reads the note and sees HEVC; old host + new APK: falls back to H.264 | Source-confirmed; old-APK implementation needs checking |
| `DXK1` keyframe request | 2.4.0 | Old host ignores unknown lines and does not force IDR; old app sends no DXK1 and relies on periodic/natural keyframes | New host tolerates the absence of requests from old apps; old host with new app ignores requests but the stream does not break | Source-confirmed; stall recovery needs device |
| 60-second idle release notice | 2.4.9 (changed from 10-second exit to 60-second idle release) | Old app exits/notifies after 10 seconds | No wire format change | Source-confirmed |
| 27184 authentication | None yet (ADR-011 plans compatible auth in stages 6/8) | Any local process can currently connect and inject | Future auth must let old apps keep working and must not change the 9-byte format | Design constraint; old-APK regression needs device |

- Changelog 1.6.0 says the 9-byte change has "no compatibility problem" because both ends ship together; that conclusion holds only when both ends are upgraded together. An old APK with a new host misaligns touch, so this freeze list requires paired versions.
- The changelog's old name `_hello_watch` and current `_read_uplink` are not fully equivalent: the old description says "the background thread listens for 3 more seconds", the current implementation accepts a late hello at any time, so 3 seconds is not a hard window (see section 11).
- Changelog 1.9.3 changed the latency metric to "to glass", with handshake timestamps carried per frame (the `DXS2` host timestamp); if an old phone only accepts `DXS1` and not `DXS2` it cannot connect to a 2.4.9 host; the exact old-version coverage needs a device matrix.

### 8.2 Hard Constraints from ADR-004 / ADR-011

- **[Source-confirmed]** ADR-004 (`docs/ADR.md:112-137`): stage 0 establishes freeze vectors; old APKs must keep working; auth/capability negotiation may only be added as backward-compatible extensions; the 9-byte layout or wheel units must not change unilaterally unless Android changes too; stages 6/8 verify the old-host + new-APK and old-APK + new-host matrix.
- **[Source-confirmed]** ADR-011 (`docs/ADR.md:303-328`): 27184 currently has no authentication; stages 6/8 introduce compatible auth, a single active connection, and release of the old connection before takeover; the 9-byte format is not changed.
- This freeze list turns those clauses into testable contract: byte layouts and constants in sections 3 to 7 are the Rust oracle; section 8.3 is the pre-release checklist; exception behavior in section 9 must match the actual tolerance of old host and old app.

### 8.3 Rust Stage 1+ Compatibility Checklist

1. 27183: keep a single active connection, silently drop the old connection first on a new one and reset orientation state, re-handshake on every connection, always send the `DXS3` byte layout and current note format; the phone-side magic acceptance of both `DXS2` and `DXS3` must not be tightened.
2. Frames: keep the 12-byte `<IQ>` header, little-endian, u64 microsecond timestamp and Annex-B payload; validate `1 <= len <= 8 MiB` before sending (safer than the current host without changing valid frame bytes); keep the write-failure policy and disconnect/reconnect behavior.
3. Uplink: keep the tolerance of "split lines on LF, split tokens on whitespace, ignore unknown lines, tolerate malformed numbers, never let a non-finite float kill the receive loop"; stay compatible with all current valid output of `DXH1/DXP1/DXU1/DXL1/DXK1` and the malformed inputs listed in section 9.
4. Touch: keep the 9-byte `<BHHI>` on 27184, actions 1 to 6, the dx/dy half-word layout of z, notice codes and Chinese texts, ignoring unknown actions; keep WHEEL_DELTA=120, 40-unit stepping, ignoring scroll during drags, and releasing the left button on disconnect/watchdog.
5. Clock: keep the monotonic microsecond timestamps, handshake skew initialization, early/report whole-offset thresholds (-3 ms, -2 s clamp), drift thresholds (50 us adjust, 1500 us reset), the PTS formula and display-latency filter boundaries; do not switch timestamps to wall-clock time.
6. Compatibility paths: do not add mandatory handshake fields before auth lands; new capabilities must use extensions old ends can ignore (length prefixes, unknown lines, ignorable fields); 27184 auth must negotiate with old apps and release before takeover.
7. Pre-release matrix: cover at least the cross-combinations of old APKs (1.6.x, 1.7.x, 1.8.4, 1.8.6, 1.9.3, 2.1.0, 2.4.0, 2.4.9) with old hosts (1.8.5, 1.8.6, 2.4.9); section 10 lists what cannot be proven offline and must be confirmed on devices.

## 9. Exception, Truncation, Late and Invalid-Value Behavior

| Scenario | Sender/input | Receiver behavior | Evidence | Notes |
| --- | --- | --- | --- | --- |
| Bad magic | host sends `DXS1`, `DXS4`, `dxs3`, `DXS0` | phone throws `IOException("bad handshake <magic>")` | vectors `bad_stream_vectors` | 2.4.9 accepts only `DXS2`/`DXS3` |
| Empty stream or fewer than 4 magic bytes | none / `DX` / `DXS` | phone `readIntLE` throws `IOException("eof")` | vectors | custom error text is `eof` |
| Fixed header shorter than 24 bytes | truncated at any offset | phone `readIntLE/readLongLE` throws `IOException("eof")` | vector `short-header-23` | the 24-byte fixed header includes magic |
| DXS3 missing note-length byte | 24 bytes sent then EOF | phone `in.read()` returns -1, note treated as empty; reading the first frame length then gets EOF | vector `dxs3-no-note-length` | throws `eof`, not `EOFException` |
| Truncated note | note_len=10 but only 5 bytes given | `readFully` throws `EOFException` | vector `truncated-note` | different from the custom `eof` |
| Empty note | note_len=0 | note is `""`, codec H.264 | vector `empty-note` | shortest DXS3 is 25 bytes |
| Note longer than 255 bytes | host passes 256+ bytes | host truncates to 255 bytes and writes length 255; phone decodes the truncated content | vector `ascii-256-truncated` | byte truncation |
| Note cut inside a multi-byte character | host UTF-8 byte 255 falls inside a character | phone decoding shows U+FFFD; connection unaffected | vector `utf8-split-codepoint` | do not rely on that text in docs/logs |
| Note cut removes codec marker | `x*253 + HEVC` or `A*252 + HEVC` | note has no complete `HEVC`/`x265`; phone selects H.264 | vectors `codec-marker-cut` etc. | risk R2 |
| Frame length 0 | host `put([(b"", ...)])` | phone throws `bad frame length 0` without reading the stamp | vector `bad-len-zero` | host does not validate |
| Frame length > 8 MiB | host sends 8388609 bytes | phone throws `bad frame length 8388609` | vector `bad-len-too-big` | host should enforce the limit |
| Frame length sign bit set | wire u32 ≥ 2^31 | phone reads signed int: `0x80000000 -> -2147483648`, `0xFFFFFFFF -> -1`, both throw `bad frame length <n>` | vectors `bad-len-neg1`, `bad-len-min-int32` | check happens before reading the stamp |
| Truncated frame stamp | only 4 length bytes | phone `readLongLE` throws `IOException("eof")` | vector `truncated-frame-stamp` | |
| Truncated frame payload | declares 10 bytes but gives 4 | phone `readFully` throws `EOFException` | vector `truncated-frame-payload` | |
| Valid handshake but zero frames | handshake then close | phone gets EOF reading the frame length after handshake | reference model and vectors | a normal stream has at least one frame |
| Overlong uplink garbage without LF | more than 400 bytes without newline | the remaining buffer after splitting is cleared; later lines restart cleanly | vectors `garbage-long-unterminated` etc. | a long line that already has LF is still processed |
| Bad hello number | `DXH1 0`, `DXH1 1001`, `DXH1 -60`, `DXH1 nan`, `DXH1 abc` | parsed as 0; `client_hz` not set; no error | vectors `hello_vectors` | range 1 to 1000 |
| Non-finite hello | `DXH1 inf`, `DXH1 -inf`, `DXH1 1e309` | uncaught `OverflowError`; in `_read_hello` it terminates the accept thread, in `_read_uplink` it terminates that connection's uplink thread | vector groups `hello_overflow_vectors`, `effect_vectors` | risk R1 |
| Late hello | 1.6 s after handshake, second send, or any later time | accepted and heals as long as `client_hz==0`; later duplicates ignored; may restart capture | vectors `read_uplink_vectors` | see 3.3 |
| Leftover DXP1 from handshake | hello and DXP1 arrive in one packet, then no new data | DXP1 stays in `hello_left` until the next `recv` returns data | vector `leftover-not-parsed-on-ur-silence` | 2.4.9 phone resends, so normal path recovers |
| Invalid DXP1 | `DXP1 abc`, `DXP1 0.9`, `DXP1 -0.5` | abc ignored; 0.9 truncates to 0 (landscape); -0.5 truncates to 0 (landscape); -1 is non-zero (portrait) | vectors `effect_vectors` | `int(float())` truncation |
| Non-finite DXP1 | `DXP1 inf` | uncaught `OverflowError`, terminates the uplink thread | vectors | risk R1 |
| Missing/negative/invalid DXU1 | fewer than 4 items, any negative, `nan`, `0x10` | whole line ignored; `client_stats` and timestamp not updated | vectors `stats_vectors` | negative rejection is after truncation |
| Non-finite DXU1 | `DXU1 inf ...` or `DXU1 120 -inf ...` | uncaught `OverflowError`, terminates the uplink thread | vectors | risk R1 |
| Negative fractional DXU1 | `DXU1 -0.4 0 0 0` | `int(float(-0.4)) == 0`, treated as valid 0 | vectors | boundary of negative rejection |
| Extra DXU1 tokens | content after the 4th item | only the first 4 are used, extras ignored | vectors | allows future extension |
| Invalid UTF-8 in DXL1 | payload contains 0xFF etc. | decoded with replacement to U+FFFD before logging | vector `dxl1-invalid-utf8` | no crash |
| Overlong DXL1 text | more than 200 characters | log keeps the first 200 characters (decoded characters, not bytes) | vector `dxl1-truncated-200` | |
| DXK1 callback throws | upper-layer `on_keyframe_request` raises anything | swallowed; `keyframe_requests` still increments | vector `dxk1-callback-raises` | |
| Touch tail shorter than 9 bytes | 1 to 8 bytes remain when the connection closes | silently dropped; no injection, no error | vector `truncated-tail-dropped-at-eof` | |
| Touch record fragmentation | one `recv` yields 1 to 8 bytes | kept in the buffer until 9 bytes are available | vectors `fragmented-bytewise` etc. | |
| Touch coalescing | one `recv` holds several records | all parsed in order; consecutive MOVEs merged to the newest | vectors `coalesced-*` | |
| Invalid touch action | action 0, 7, 8, 99, 255 | ignored, no injection; `events` still increments | vector `many-bad-records` | reader thread not terminated |
| Touch timeout | 1 second with no `recv` data | loop continues; buttons not released, connection not closed | vector `timeout-then-data` | independent of the video connection |
| Touch disconnect with left button down | EOF or `OSError` | `finally` calls `release("手机断开")`, injecting left button up and logging | vectors `eof-mid-gesture` etc. | prevents Windows being stuck in a drag loop |
| Out-of-range touch record | sender x/y > 65535 or z beyond u32 | `struct.pack` raises `struct.error`; cannot be represented on the wire | unit test | host does not clamp x/y itself |
| Release while not pressed | only MOVE/SCROLL, or already up | `release` only clears accumulators and click pairing, injects no left up | vectors and `test_touch.py` | |
| Old frame (>120 ms) | `latUs > 120000` | phone skips to the next keyframe and sends DXK1; connection not dropped | vectors `stale_vectors` | exactly 120000 is not skipped |
| Abnormal display latency | `hostStamp<=0`, latency >10 s, < -2 ms | sample ignored; display-latency window and maximum not updated | vectors `shown_latency_vectors` | exactly 10 s and -2 ms are not ignored |
| New phone replaces connection | video accept of a new connection | old `self.conn` cleared and closed; old `_read_uplink` loop condition fails and exits; new connection re-handshakes and gets a header | loopback test | old touch connection unaffected |
| Write stalls 2 seconds | phone does not read the video socket | host abandons the current connection and waits for reconnect; no unbounded accumulation | source-confirmed | `send_stall=2.0` |

## 10. Source-Confirmed vs. Needs-Device Checklist

| Item | Status | Notes |
| --- | --- | --- |
| DXS3/DXS2 byte layout, note truncation, magic checks, error texts | Source-confirmed | covered by `video.json` and the reference phone parser model |
| Frame header `<IQ>`, length/timestamp boundaries, phone error strings | Source-confirmed | `frame_header_vectors`, `bad_stream_vectors` |
| Host handshake read timeout, 32-byte cap, EOF/timeout/OSError differences, leftover hello_left | Source-confirmed | FakeConn drives real `_read_hello/_read_uplink` |
| Parsing of the five uplink line kinds, log texts, callbacks, overflow and tolerance | Source-confirmed | `uplink.json` and real host methods |
| Video loopback: handshake, header, frames, DXU1/DXP1/DXK1/DXL1, reconnect takeover | Source-confirmed (local loopback) | real TCP sockets and threads, no phone |
| Touch 9-byte layout, all actions, z encode/decode, coordinate clamp and Java rounding | Source-confirmed | 438 vectors + 63 cases |
| Host touch read loop, coalescing/fragmentation/truncation/disconnect release, double-click state machine | Source-confirmed | real `_read/_apply_all` and recording injector |
| InputQueue merge, throttle, overflow, release-repair order | Source-confirmed (reference model) | Python model reproduces Java source logic; no JVM was run in this environment |
| Injector.scroll thresholds, accumulation, step, drag ignore, 30-second release | Source-confirmed | only `_send` is replaced; Windows SendInput is not called |
| Clock early/report/drift math, PTS synthesis, display latency and percentiles | Source-confirmed | reference model + vectors; not verified on a real MediaCodec |
| Actual `adb reverse` first-packet delay and whether 1.6 s / 2.5 s grace suffices | Needs device | depends on USB, phone and system load |
| Impact of header fps vs. capture fps after a late hello on PTS and playback pacing | Needs device | see R7 |
| Two-finger scroll direction, sensitivity, twoX multiplied by aspect while twoY is not | Needs device | see R8 and audit M3 |
| Actual direction of wheel +120/-120 in Windows apps and natural-scroll settings | Needs device | source only fixes the sign mapping |
| Feel of the 3% click-snap radius (about 1966 ticks) under real finger jitter | Needs device | the 0.5 s window comes from Windows settings |
| Old APK matrix (1.6.x, 1.7.x, 1.8.4, 1.8.5, 1.8.6, 1.9.3, 2.1.0, 2.4.0) crossed with old and new hosts | Needs device | ADR-004 stages 6/8; this list freezes only source-visible behavior |
| Whether old phones accept DXS3 magic; whether old host notes contain HEVC markers | Needs device / historical package check | source comments and changelog are not enough for per-version claims |
| Whether MediaCodec output order is strictly FIFO (no-B-frame assumption) and the 480-queue clear behavior | Needs device | see R7 |
| Hardware decoder selection and HEVC CSD (tolerating absent VPS) on specific ROMs | Needs device | candidates and fallback logic are in the source |
| 27184 multi-connection concurrency and future auth takeover timing | Needs device / stages 6, 8 | see R4 and ADR-011 |
| 30-second watchdog, 2-second check interval and a frozen phone | Needs device | injector must be verified in a real Windows session |
| User perception of the 4-second/2000 ms statistics windows and 60-second idle release | Needs device | new in 2.4.9 |

## 11. Known Documentation and Comment Drift

| Location | Current text/claim | Source reality | Handling |
| --- | --- | --- | --- |
| `host/server.py:1-14` | top docstring says magic `DXS1`, frames are "size uint32 + payload", no timestamp | actually `DXS3` (24 + 1 + note), frame header `<IQ>` (len + stampUs) | record only, do not edit source; this list is authoritative |
| `host/touch.py:7-12` | top docstring says "one 7-byte record", `z` is u16 | actually 9 bytes `<BHHI>`, `z` is u32; changed in 1.6.0 | record only, do not edit source; this list is authoritative |
| `host/server.py:203` | `_read_hello` docstring says leftover bytes go to `_hello_watch` | no `_hello_watch` method; it is `_read_uplink`, and a late hello has no hard 3-second cutoff | record only |
| `host/session.py:1116,1125,1230` | comments reference `server._hello_watch` | actual method name is `_read_uplink` | record only |
| `android/.../StreamClient.java:323-325` | calls the PC hello window "0.8 s" and references `server.StreamServer._hello_watch` | `HELLO_TIMEOUT=1.6`; method is `_read_uplink` | record only |
| `android/.../StreamClient.java:396` | "Nothing is skipped here any more." | immediately followed by stale-frame skipping at 120 ms (line 407) and feed-retry failure skipping to a keyframe (lines 419-424) | record only |
| `android/.../MainActivity.java:287` | comment says the manifest is `sensorLandscape` | `android/AndroidManifest.xml:44` is already `fullUser` (since 1.8.6) | record only |
| `host/server.py:41` | `HELLO_LATE` comment says the background thread listens for 3 more seconds | 3.0 s is only the first recv timeout; after `need_hello` becomes false it polls at 0.5 s and a `DXH1` is always accepted while `client_hz==0` | record only; compatible implementations must not treat 3 s as a hard cutoff |
| `host/server.py:240` | `_read_uplink` docstring says "Three line kinds can show up" (hello, DXU1, DXL1) | currently five kinds: plus `DXP1` and `DXK1` | record only |
| `host/server.py:92-93` | says a phone that does not know the note stops after reading the bytes it expects | only a phone that accepts `DXS3` magic stops after 24 bytes; one that accepts only `DXS2` rejects at magic | record only; old-APK behavior needs device |
| `CHANGELOG.en.md:1220` | 1.6.0 says the 9-byte change has "no compatibility problem" | true only when phone and PC are upgraded together; old APK with new host misaligns | record only; compatibility matrix assumes paired ends |
| `docs/Rust迁移深度审计报告.md:348` (M11) and `docs/RUST_AUDIT.en.md` | already list DXS1, _hello_watch, 7-byte, sensorLandscape, skip comments and other drift | consistent with this table; the audit does not list `HELLO_LATE` semantics, the number of line kinds in `_read_uplink`, or the old-end DXS3 magic question | supplemented here; the audit doc is not edited |
| `docs/ADR.md` and `ADR.en.md` | stage 0 freeze, stage 6/8 compatibility matrix, 27184 auth | consistent with section 8; this list does not edit ADRs | referenced as authoritative |

- Code comments keep their original language and are not translated (per `AGENTS.md`); this table only records drift so later implementations do not treat old comments as spec.
- Elsewhere in documentation, phrases such as "phone pixels/video pixels" or "3-second late window" should be read according to sections 3, 6 and 7 of this list.

## 12. Protocol Risks and Stage 1+ Rust Contract Recommendations

| ID | Risk | Trigger and impact | Evidence | Recommendation |
| --- | --- | --- | --- | --- |
| R1 | Non-finite floats kill threads | `DXH1 inf` makes the accept thread throw `OverflowError` and exit, so no phone can connect afterwards; `DXU1 inf` or `DXP1 inf` kills the uplink thread, disabling statistics/orientation/keyframe requests | `server.py:232,294,323`; confirmed by vectors | Rust parser returns an error and ignores the line for non-finite values; no single-line error may terminate the accept or uplink loop |
| R2 | Byte truncation of note corrupts UTF-8 and the codec marker | Byte 255 of an overlong note may split a multi-byte character or cut the end of `HEVC`/`x265`; the phone shows garbled note text and wrongly selects H.264, potentially black-screening HEVC until reconnect | vectors `utf8-split-codepoint`, `codec-marker-cut` | Frozen vectors keep the current byte semantics as oracle; Rust host should truncate on character boundaries and keep markers intact, or cap note length in practice; phone keeps the substring rule for old-host compatibility |
| R3 | Host does not validate frame length or empty payload | Empty or over-8-MiB frames are written by the host; the 2.4.9 phone throws `bad frame length` before reading the stamp and disconnects, requiring reconnect | vectors `bad-len-*`, `put` test | Rust send path enforces `1 <= len <= 8 MiB`; valid frame bytes stay identical; phone keeps the same check and error text |
| R4 | 27184 unauthenticated and multi-connection concurrent | Any local process can inject mouse input; two reader threads operate the same `Injector` and double-click state concurrently, risking pressed-state races, click mismatches or release races | `touch.py:431-464`; ADR-011 | Stage 1+ freezes current behavior; stages 6/8 add compatible auth and single active connection, releasing before takeover; until auth, keep the loopback bind and do not change the 9-byte layout |
| R5 | InputQueue overflow repair coordinates can be overwritten | `add` updates `lastX/lastY` for every action, so SCROLL/NOTICE 0,0 overwrite the last touch point; on overflow the pending `move` slot is not cleared, so the repair UP may land at (0,0) or an old position, followed by a possible stale MOVE | `InputQueue.java:76-105`; model vectors | Keep old behavior as oracle; record this boundary in any Rust phone-queue or host diagnostic; a fix would use the last touch-action coordinates and clear the pending MOVE, but requires Android changes to the wire semantics |
| R6 | Leftover handshake lines handled late | When hello and DXP1 arrive in one packet, DXP1 stays in `hello_left` until the next recv; an old app that sends nothing more leaves orientation at `None` (landscape) | vector `leftover-not-parsed-on-ur-silence` | Rust host may parse already-complete lines immediately after handshake (a backward-compatible improvement), but must confirm no side effect on old apps; at minimum document and test the current behavior |
| R7 | Late hello changes capture fps without resending the header; PTS synthesis assumes header fps and FIFO | The header fps is a snapshot at accept; a late hello only restarts capture while the phone still synthesizes PTS with the old fps; if the rate changes, the PTS timeline no longer matches real time; PTS and latency queues also assume strictly FIFO output with no B-frame reordering | `session.py:1036-1053,1110-1150,1211-1238`; `VideoDecoder.java:697,934-964` | Verify playback pacing after a late hello on device; a Rust implementation could resend the header or renegotiate on reconnect, but that is a compatible extension requiring Android coordination; PTS formula and FIFO pairing stay frozen for now |
| R8 | Two-finger scroll scale and direction not verified on device | `twoX = avgX * aspect`, `twoY = avgY`; dx/dy are used directly as wheel accumulators (one notch per 40), aspect applies only to X; direction depends on Windows WHEEL/HWHEEL signs | `MainActivity.java:983-989,1052-1071`; `touch.py:361-381`; audit M3 | Track as needs-device; Rust keeps current signs and 40/120 constants as oracle and must not "fix" the ratio unilaterally |
| R9 | One-shot handshake skew includes host pauses | Scheduling pauses before the host writes the header are seen by the phone as clock skew; early/report corrections heal it; if the first < -3 ms sample appears after 120 frames and before 2 seconds, only the report window can correct it | `StreamClient.java:320,449-541`; changelog 47.5 | Keep the single correction controller; do not add a second "minimum of first N frames" controller; preserve sampling-window semantics for early checks and reports |
| R10 | Touch safety and silent drops | 27184 is unauthenticated; invalid actions, truncated tails and unknown notice codes are silently ignored; a press held over 30 s is auto-released; these behaviors are opaque when debugging | sections 6 and 9 | Diagnostic modes may add counters/logs without changing parsing or release semantics; Rust keeps statistics field semantics |
| R11 | Uplink logs and keyframe requests have no rate limit/ACK | Any line with prefix `DXK1` triggers the callback; host sends no ACK; phone throttles at 250 ms; DXL1 emits one line per event and can flood under errors (text capped at 200 chars) | `server.py:301-307`; `StreamClient.java:237-246` | Rust keeps counting and no-ACK semantics; throttle logs at the host integration layer; do not change the DXK1 line format |
| R12 | Old-APK compatibility gaps not verified per version | Pre-1.6.0 7-byte touch, pre-1.4.0 DXS3 compatibility, pre-1.8.5 DXP1 and pre-2.4.0 DXK1 behavior can only be inferred from changelog and source comments | section 8; ADR-004 stages 6/8 | Run the old-APK cross matrix before release and record results in the stage 6/8 report; until done, do not change the 9-byte layout, wheel units, magic or frame header |
| R13 | u64 timestamps vs. signed Java long | Wire u64 is read as signed long on Java; values ≥ 2^63 become negative, display latency ignores them, and `recvUs - stampUs` may overflow | `StreamClient.java:389,608-623`; boundary vectors | Rust uses i64 internally for "microseconds comparable to the host"; send/parse keeps u64 bit patterns; only a monotonic-clock overflow (about 290,000 years) would trigger this |
| R14 | Host sets TCP_NODELAY only after the handshake | `_accept` calls `_read_hello` before setting `TCP_NODELAY`; the first hello packet may be slowed by Nagle/delayed ACK, amplifying late hello | `server.py:176-179` | Rust host may set `TCP_NODELAY` immediately on accept (no wire byte change), but confirm on device that old-app behavior is unchanged |
| R15 | Neither video nor touch has replay/integrity protection | Frames have no sequence number, checksum or MAC; touch has no auth; only loopback bind over USB | whole protocol | Threat model is local host plus USB; stage 6/8 auth should cover both channels and stay compatible with old ends; do not add frame sequence numbers or checksums unilaterally |

Rust stage 1+ contract recommendations (in priority order):

1. Port `tests/fixtures/protocol/*.json` directly as contract tests for the `dx-protocol` crate: implement pure parsing/encoding and error enums first, then the clock model and touch state machine; any change that diverges from golden bytes must first update this freeze list and notify Android.
2. Types: distinguish `u8/u16/u32/u64/i16/i32/i64` explicitly; use `i64` internally for timestamps and read/write wire bytes as `u64` bit patterns; interpret frame length as `i32` on the phone and validate `1..=8 MiB` in the host sender; error enum should at least separate `BadHandshake`, `Eof`, `TruncatedNote`, `BadFrameLength`, `StaleFrame` and `DecoderBusy`.
3. Two parsing layers: `phone_side` strictly matches 2.4.9 phone behavior (including error texts, note truncation, display-latency filtering and FIFO PTS); `host_side` stays tolerant on uplink and returns errors instead of killing threads on non-finite floats; unknown lines, actions and notice codes stay ignored.
4. Clock implementation keeps a single controller and exact boundaries (strict interval, strict `< -3000`, strict `> 50`/`> 1500`, -2 s clamp, report reset preserving `latMinAll/latFloorUs`); run property tests against the clock vectors.
5. Touch implementation exposes the `Injector` mapping formulas, 40/120 scroll accumulation, 30-second watchdog and disconnect release through injectable interfaces for tests; Windows injection stays for the integration stage and is accepted against the needs-device checklist in section 10.
6. Compatibility path: stages 1 to 5 do not change any wire byte; stage 6/8 auth, single active connection and release-before-takeover are backward-compatible extensions only, and old APKs must still complete handshake and touch; every stage runs the 63 offline cases here plus the old-APK device matrix.

## 13. Test Vectors and How to Run

| File | Vectors | Content | Coverage focus |
| --- | --- | --- | --- |
| `tests/fixtures/protocol/video.json` | 70 | 21 DXS3 headers, 3 DXS2, 12 frame headers, 5 complete streams, 16 bad streams, 13 codec notes | magic, note truncation and UTF-8/marker boundaries, u64 timestamps, frame-length sign and MAX_UNIT, error texts |
| `tests/fixtures/protocol/uplink.json` | 122 | 24 hello parses, 4 overflows, 23 DXU1 parses, 32 `_handle_uplink_line` effects, 5 phone byte-message groups, 13 `_read_hello` scripts, 21 `_read_uplink` scripts | line formats, tolerance, non-finite values, late hello, leftover buffer, 400-byte rule, callback exceptions, error logs |
| `tests/fixtures/protocol/touch.json` | 113 | 17 records, 18 scroll groups, 7 notices, 18 coordinates, 14 mapping groups, 11 Injector scroll groups, 13 read-stream scenarios, 12 InputQueue groups, 3 pack groups | 9-byte layout, actions and unknown actions, z round-trip, coordinate clamp/Java rounding, coalescing/fragmentation/truncation, double-click/release, queue order and overflow |
| `tests/fixtures/protocol/clock.json` | 133 | 6 stale frames, 9 sampling windows, 12 early fixes, 6 report fixes, 12 drift groups, 54 PTS, 12 percentiles, 12 display latencies, 8 DXU1 lines, 2 reset groups | STALE_SKIP, strict interval, thresholds, clamp, drift baseline, PTS formula, display-latency boundaries, Java rounding |

- 438 vectors in total, loaded by 63 unittest cases; the tests verify both the independent reference models (Python copies of Java semantics) and the real host code (`host/server.py`, `host/touch.py`, `host/clock.py`).
- Commands (from the repository root):
  - `python -B -m unittest tests.test_protocol_vectors -v`: 63 tests, OK.
  - `python -B -m unittest discover -s tests -t . -v`: 126 tests, OK (including existing touch, cursor, settings-freeze and update tests).
- Test design: golden bytes are produced by an independent generator script outside the repository using explicit little-endian concatenation, not by the host functions under test; phone behavior is copied by independent `ref_*` models (for example Java half-up `Math.round`, `int(float())` truncation, `readFully` EOFException, `noteShown` filter boundaries); host latency and read loops are driven through real methods with `FakeConn` scripts; the video server is tested end-to-end with local loopback sockets for handshake/uplink/reconnect.
- Limits: this environment does not start a JVM and does not reproduce MediaCodec/SurfaceFlinger/real Windows SendInput; `Injector.scroll` only replaces `_send` to record arguments and does not move the mouse; conclusions involving real devices or historical APKs are in section 10.
- When changing vectors, update in sync: the generator script (outside the repository), the JSON, the counts in section 13 and the source-confirmed/needs-device classification in section 10; do not hand-edit hex bytes in JSON without regenerating.

## 14. References

- Sources: [host/server.py](../host/server.py), [host/touch.py](../host/touch.py), [host/clock.py](../host/clock.py), [host/session.py](../host/session.py), [StreamClient.java](../android/src/com/droidextend/StreamClient.java), [VideoDecoder.java](../android/src/com/droidextend/VideoDecoder.java), [InputClient.java](../android/src/com/droidextend/InputClient.java), [InputQueue.java](../android/src/com/droidextend/InputQueue.java), [MainActivity.java](../android/src/com/droidextend/MainActivity.java), [AndroidManifest.xml](../android/AndroidManifest.xml).
- Tests: [tests/test_protocol_vectors.py](../tests/test_protocol_vectors.py), [tests/fixtures/protocol/video.json](../tests/fixtures/protocol/video.json), [tests/fixtures/protocol/uplink.json](../tests/fixtures/protocol/uplink.json), [tests/fixtures/protocol/touch.json](../tests/fixtures/protocol/touch.json), [tests/fixtures/protocol/clock.json](../tests/fixtures/protocol/clock.json).
- Related documents: [ADR.md](ADR.md) (ADR-004 around line 141 and ADR-011 around line 303; [ADR.en.md](ADR.en.md)), [Rust迁移深度审计报告.md](Rust迁移深度审计报告.md) (M11 and stage 0 requirements; [RUST_AUDIT.en.md](RUST_AUDIT.en.md)), [CHANGELOG.en.md](../CHANGELOG.en.md) (protocol history for 1.6.0, 1.7.0, 1.8.4, 1.8.6, 1.9.3, 2.1.0, 2.4.0, 2.4.9), [配置兼容冻结清单.md](配置兼容冻结清单.md) (sibling Stage 0 document; [STAGE0_CONFIG_FREEZE.en.md](STAGE0_CONFIG_FREEZE.en.md)), [AGENTS.md](../AGENTS.md) (bilingual documentation rule).
- Chinese version: [协议冻结清单.md](协议冻结清单.md).
