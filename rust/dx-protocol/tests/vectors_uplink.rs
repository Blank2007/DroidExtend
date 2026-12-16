//! Vector tests for `dx_protocol::uplink` against `tests/fixtures/protocol/uplink.json`.
//!
//! Covers all seven vector groups: `hello_vectors` (24), `hello_overflow_vectors`
//! (4), `stats_vectors` (23), `effect_vectors` (32), `phone_messages` (5),
//! `read_hello_vectors` (13) and `read_uplink_vectors` (21).

use std::path::PathBuf;
use std::time::Duration;

use dx_core::serde_json::{self, Value};
use dx_protocol::uplink::{
    hello_late_log_line, hello_log_line, parse_hello_bytes, parse_hello_line, parse_portrait_line,
    parse_stats_line, parse_stats_line_detailed, parse_stats_raw, phone_log_line,
    portrait_log_line, scan_hello, HelloParse, HelloScan, PortraitParse, StatsParse, UplinkEvent,
    UplinkReader, UplinkState, UplinkStats, EVENT_LOG_MAX_CHARS,
};
use dx_protocol::{HELLO_LATE_MS, HELLO_MAX, UPLINK_POLL_MS};

fn load_fixture() -> Value {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/protocol/uplink.json");
    let raw = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", path.display()));
    serde_json::from_str(&raw).expect("uplink.json is valid JSON")
}

fn field<'a>(value: &'a Value, key: &str) -> &'a Value {
    value
        .get(key)
        .unwrap_or_else(|| panic!("missing field {key}"))
}

fn string_field<'a>(value: &'a Value, key: &str) -> &'a str {
    field(value, key)
        .as_str()
        .unwrap_or_else(|| panic!("field {key} is not a string"))
}

fn vector_id(case: &Value) -> String {
    string_field(case, "id").to_string()
}

fn hex_nibble(byte: u8) -> u8 {
    match byte {
        b'0'..=b'9' => byte - b'0',
        b'a'..=b'f' => byte - b'a' + 10,
        b'A'..=b'F' => byte - b'A' + 10,
        other => panic!("invalid hex digit {:?}", other as char),
    }
}

fn hex_to_bytes(hex: &str) -> Vec<u8> {
    assert_eq!(hex.len() % 2, 0, "odd hex length: {hex}");
    hex.as_bytes()
        .chunks_exact(2)
        .map(|pair| (hex_nibble(pair[0]) << 4) | hex_nibble(pair[1]))
        .collect()
}

fn bytes_to_hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(char::from(DIGITS[usize::from(byte >> 4)]));
        out.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
    }
    out
}

fn expected_stats(value: &Value) -> UplinkStats {
    UplinkStats {
        recv_fps: field(value, "recv_fps").as_i64().expect("recv_fps"),
        shown_fps: field(value, "shown_fps").as_i64().expect("shown_fps"),
        kbps: field(value, "kbps").as_i64().expect("kbps"),
        latency_ms: field(value, "latency_ms").as_i64().expect("latency_ms"),
    }
}

fn expected_stats_opt(value: &Value) -> Option<UplinkStats> {
    if value.is_null() {
        None
    } else {
        Some(expected_stats(value))
    }
}

fn hello_hz(parsed: HelloParse, id: &str) -> u32 {
    match parsed {
        HelloParse::Hz(hz) => hz,
        HelloParse::Invalid => 0,
        HelloParse::Overflow => panic!("vector {id}: unexpected hello overflow"),
    }
}

fn state_snapshot(
    state: &UplinkState,
) -> (
    u32,
    Option<bool>,
    Option<UplinkStats>,
    u64,
    Option<u64>,
    Vec<String>,
) {
    (
        state.client_hz,
        state.client_portrait,
        state.stats,
        state.keyframe_requests,
        state.stats_at_ms,
        state.logs.clone(),
    )
}

fn record_event(event: &UplinkEvent, logs: &mut Vec<String>, keyframe_calls: &mut u64) {
    match event {
        UplinkEvent::Stats(_) => {}
        UplinkEvent::Log(text) => logs.push(phone_log_line(text)),
        UplinkEvent::Portrait(true) => logs.push(portrait_log_line(true)),
        UplinkEvent::Portrait(false) => logs.push(portrait_log_line(false)),
        UplinkEvent::KeyframeRequest => *keyframe_calls += 1,
        UplinkEvent::PanelHzLate(hz) => logs.push(hello_late_log_line(*hz)),
        UplinkEvent::Ignored => {}
    }
}

fn classifies_as_overflow(line: &str) -> bool {
    if line.starts_with("DXU1") {
        parse_stats_line_detailed(line) == StatsParse::Overflow
    } else if line.starts_with("DXP1") {
        parse_portrait_line(line) == PortraitParse::Overflow
    } else if line.starts_with("DXH1") {
        parse_hello_line(line) == HelloParse::Overflow
    } else {
        false
    }
}

fn chunk_classifies_overflow(chunk: &[u8]) -> bool {
    chunk.split(|&byte| byte == b'\n').any(|raw_line| {
        let line = String::from_utf8_lossy(raw_line);
        classifies_as_overflow(line.trim())
    })
}

#[test]
fn hello_vectors() {
    let data = load_fixture();
    let vectors = field(&data, "hello_vectors")
        .as_array()
        .expect("hello_vectors is an array");
    assert_eq!(vectors.len(), 24);
    for case in vectors {
        let id = vector_id(case);
        let raw = hex_to_bytes(string_field(case, "raw_hex"));
        let line = string_field(case, "line");
        assert_eq!(raw, line.as_bytes(), "vector {id}: raw_hex vs line");
        let expected_hz = field(case, "expected_hz").as_u64().expect("expected_hz") as u32;
        let expected = if expected_hz == 0 {
            HelloParse::Invalid
        } else {
            HelloParse::Hz(expected_hz)
        };
        assert_eq!(
            parse_hello_bytes(&raw),
            expected,
            "vector {id}: parse_hello_bytes"
        );
        assert_eq!(
            parse_hello_line(line),
            expected,
            "vector {id}: parse_hello_line"
        );
    }
}

#[test]
fn hello_overflow_vectors() {
    let data = load_fixture();
    let vectors = field(&data, "hello_overflow_vectors")
        .as_array()
        .expect("hello_overflow_vectors is an array");
    assert_eq!(vectors.len(), 4);
    for case in vectors {
        let id = vector_id(case);
        assert_eq!(
            string_field(case, "exception"),
            "OverflowError",
            "vector {id}: exception"
        );
        let raw = hex_to_bytes(string_field(case, "raw_hex"));
        let line = string_field(case, "line");
        assert_eq!(raw, line.as_bytes(), "vector {id}: raw_hex vs line");
        assert_eq!(
            parse_hello_bytes(&raw),
            HelloParse::Overflow,
            "vector {id}: parse_hello_bytes"
        );
        assert_eq!(
            parse_hello_line(line),
            HelloParse::Overflow,
            "vector {id}: parse_hello_line"
        );
    }
}

#[test]
fn stats_vectors() {
    let data = load_fixture();
    let vectors = field(&data, "stats_vectors")
        .as_array()
        .expect("stats_vectors is an array");
    assert_eq!(vectors.len(), 23);
    for case in vectors {
        let id = vector_id(case);
        let raw = hex_to_bytes(string_field(case, "line_hex"));
        let line = string_field(case, "line");
        assert_eq!(raw, line.as_bytes(), "vector {id}: line_hex vs line");
        let raw_result = parse_stats_raw(line);
        let detailed = parse_stats_line_detailed(line);
        let public = parse_stats_line(line);
        let exception = field(case, "exception");
        let expected = field(case, "expected");
        if !exception.is_null() {
            assert_eq!(
                exception.as_str(),
                Some("OverflowError"),
                "vector {id}: exception"
            );
            assert_eq!(
                raw_result,
                StatsParse::Overflow,
                "vector {id}: parse_stats_raw overflow"
            );
            assert_eq!(
                public, None,
                "vector {id}: parse_stats_line must return None"
            );
            if line.starts_with("DXU1") {
                assert_eq!(
                    detailed,
                    StatsParse::Overflow,
                    "vector {id}: detailed overflow"
                );
            }
        } else if expected.is_null() {
            assert_eq!(
                raw_result,
                StatsParse::Invalid,
                "vector {id}: parse_stats_raw invalid"
            );
            assert_eq!(
                detailed,
                StatsParse::Invalid,
                "vector {id}: detailed invalid"
            );
            assert_eq!(public, None, "vector {id}: parse_stats_line none");
        } else {
            let stats = expected_stats(expected);
            assert_eq!(
                raw_result,
                StatsParse::Stats(stats),
                "vector {id}: parse_stats_raw"
            );
            if line.starts_with("DXU1") {
                assert_eq!(detailed, StatsParse::Stats(stats), "vector {id}: detailed");
                assert_eq!(public, Some(stats), "vector {id}: parse_stats_line");
            } else {
                // `direct-parse-wrong-prefix`: `_parse_stats` slices the first 4
                // bytes without a magic check; dispatch (`parse_stats_line`) does
                // enforce the `DXU1` prefix.
                assert_eq!(
                    detailed,
                    StatsParse::Invalid,
                    "vector {id}: prefix must be enforced"
                );
                assert_eq!(public, None, "vector {id}: prefix must be enforced");
            }
        }
    }
}

#[test]
fn effect_vectors() {
    let data = load_fixture();
    let vectors = field(&data, "effect_vectors")
        .as_array()
        .expect("effect_vectors is an array");
    assert_eq!(vectors.len(), 32);
    let now_ms = 5_000_u64;
    for case in vectors {
        let id = vector_id(case);
        let raw = hex_to_bytes(string_field(case, "line_hex"));
        let line = String::from_utf8_lossy(&raw).into_owned();
        let initial = field(case, "initial");
        let mut state = UplinkState::new();
        state.client_hz = field(initial, "client_hz").as_u64().expect("client_hz") as u32;
        state.client_portrait = field(initial, "client_portrait").as_bool();
        state.stats = expected_stats_opt(field(initial, "stats"));
        state.keyframe_requests = field(initial, "keyframe_requests")
            .as_u64()
            .expect("keyframe_requests");
        if state.stats.is_some() {
            state.stats_at_ms = Some(123);
        }
        let raise_keyframe = initial
            .get("raise_keyframe")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let before = state_snapshot(&state);
        let exception = field(case, "exception");
        if !exception.is_null() {
            assert_eq!(
                exception.as_str(),
                Some("OverflowError"),
                "vector {id}: exception"
            );
            assert!(
                classifies_as_overflow(&line),
                "vector {id}: expected overflow classification for {line:?}"
            );
            let event = state.handle_line(&line, now_ms);
            assert_eq!(
                event,
                UplinkEvent::Ignored,
                "vector {id}: overflow line must be ignored without panic"
            );
            assert_eq!(
                state_snapshot(&state),
                before,
                "vector {id}: overflow line must not mutate state"
            );
            assert!(
                state.logs.is_empty(),
                "vector {id}: overflow line must not log"
            );
            continue;
        }
        let event = state.handle_line(&line, now_ms);
        let mut logs = Vec::new();
        let mut keyframe_calls = 0_u64;
        record_event(&event, &mut logs, &mut keyframe_calls);
        if raise_keyframe {
            // Vector `dxk1-callback-raises`: the old server swallowed callback
            // exceptions inside `_handle_uplink_line`; the keyframe request is
            // still counted and `keyframe_calls` is 1. The callback itself lives
            // on the server side; the event count models the call.
            assert_eq!(
                keyframe_calls, 1,
                "vector {id}: raising callback still counts"
            );
        }
        let expected = field(case, "expected");
        assert_eq!(
            state.client_hz,
            field(expected, "client_hz").as_u64().expect("client_hz") as u32,
            "vector {id}: client_hz"
        );
        assert_eq!(
            state.client_portrait,
            field(expected, "client_portrait").as_bool(),
            "vector {id}: client_portrait"
        );
        let expected_st = expected_stats_opt(field(expected, "stats"));
        assert_eq!(state.stats, expected_st, "vector {id}: stats");
        let expected_kf = field(expected, "keyframe_requests")
            .as_u64()
            .expect("keyframe_requests");
        assert_eq!(
            state.keyframe_requests, expected_kf,
            "vector {id}: keyframe_requests"
        );
        let expected_calls = field(expected, "keyframe_calls")
            .as_u64()
            .expect("keyframe_calls");
        assert_eq!(
            keyframe_calls, expected_calls,
            "vector {id}: keyframe_calls"
        );
        let initial_stats = field(initial, "stats");
        if expected_st.is_none() {
            assert_eq!(
                state.stats_at_ms, None,
                "vector {id}: stats_at_ms should stay empty"
            );
        } else if initial_stats.is_null() {
            assert_eq!(
                state.stats_at_ms,
                Some(now_ms),
                "vector {id}: stats_at_ms updated"
            );
        } else {
            assert_eq!(
                state.stats_at_ms,
                Some(123),
                "vector {id}: stats_at_ms unchanged"
            );
        }
        assert!(
            state
                .logs
                .iter()
                .all(|text| text.chars().count() <= EVENT_LOG_MAX_CHARS),
            "vector {id}: logs truncated to 200 chars"
        );
        let log_contains = field(case, "log_contains");
        if log_contains.is_null() {
            assert!(
                logs.is_empty(),
                "vector {id}: expected no logs, got {logs:?}"
            );
        } else {
            let needle = log_contains.as_str().expect("log_contains string");
            assert!(
                logs.iter().any(|log| log.contains(needle)),
                "vector {id}: {needle:?} not found in {logs:?}"
            );
        }
    }
}

#[test]
fn phone_messages_vectors() {
    let data = load_fixture();
    let vectors = field(&data, "phone_messages")
        .as_array()
        .expect("phone_messages is an array");
    assert_eq!(vectors.len(), 5);
    for case in vectors {
        let id = vector_id(case);
        let panel_hz = field(case, "panel_hz").as_u64().expect("panel_hz") as u32;
        let portrait = field(case, "portrait").as_u64().expect("portrait");
        assert!(portrait <= 1, "vector {id}: portrait must be 0 or 1");
        let hello_sent = field(case, "hello_sent").as_bool().expect("hello_sent");
        let hello = if hello_sent {
            format!("DXH1 {panel_hz}\n")
        } else {
            String::new()
        };
        let facing = format!("DXP1 {portrait}\n");
        assert_eq!(
            bytes_to_hex(hello.as_bytes()),
            string_field(case, "hello_hex"),
            "vector {id}: hello_hex"
        );
        assert_eq!(
            bytes_to_hex(facing.as_bytes()),
            string_field(case, "facing_hex"),
            "vector {id}: facing_hex"
        );
        let before = format!("{hello}{facing}");
        assert_eq!(
            bytes_to_hex(before.as_bytes()),
            string_field(case, "before_handshake_hex"),
            "vector {id}: before_handshake_hex"
        );
        assert_eq!(
            bytes_to_hex(before.as_bytes()),
            string_field(case, "after_handshake_hex"),
            "vector {id}: after_handshake_hex"
        );
        let before_bytes = hex_to_bytes(string_field(case, "before_handshake_hex"));
        let after_bytes = hex_to_bytes(string_field(case, "after_handshake_hex"));
        assert_eq!(before_bytes, after_bytes, "vector {id}: before/after bytes");
        // Server handshake sequence: `_read_hello` scans the first bytes (hello +
        // orientation), keeps the whole buffer as leftover, then the uplink
        // reader consumes the leftover when the phone's second copy arrives.
        let (scan_hz, hello_left) = match scan_hello(&before_bytes, HELLO_MAX) {
            HelloScan::Complete { parsed, buf } => (hello_hz(parsed, &id), buf),
            HelloScan::NeedMore(need) => {
                panic!("vector {id}: phone handshake needs {need} more bytes")
            }
        };
        let expected_hz = if hello_sent { panel_hz } else { 0 };
        assert_eq!(scan_hz, expected_hz, "vector {id}: scanned hello hz");
        assert_eq!(
            hello_left, before_bytes,
            "vector {id}: _read_hello keeps whole buffer"
        );
        let mut reader = UplinkReader::with_leftover(scan_hz, &hello_left);
        let events = reader.feed(&after_bytes, 1_000);
        assert_eq!(
            reader.state().client_hz,
            expected_hz,
            "vector {id}: client_hz"
        );
        assert_eq!(
            reader.state().client_portrait,
            Some(portrait == 1),
            "vector {id}: client_portrait"
        );
        assert_eq!(
            reader.need_hello(),
            !hello_sent,
            "vector {id}: need_hello after hello scan"
        );
        assert!(
            events.iter().any(
                |event| matches!(event, UplinkEvent::Portrait(value) if *value == (portrait == 1))
            ),
            "vector {id}: missing Portrait event in {events:?}"
        );
        assert!(
            !events
                .iter()
                .any(|event| matches!(event, UplinkEvent::PanelHzLate(_))),
            "vector {id}: unexpected late hello in {events:?}"
        );
        assert_eq!(reader.leftover(), b"", "vector {id}: all lines consumed");
        if hello_sent {
            assert_eq!(
                parse_hello_line(&hello),
                HelloParse::Hz(panel_hz),
                "vector {id}: hello line parse"
            );
        } else {
            assert_eq!(
                parse_hello_line(&hello),
                HelloParse::Invalid,
                "vector {id}: empty hello is invalid"
            );
        }
    }
}

#[test]
fn read_hello_vectors() {
    let data = load_fixture();
    let vectors = field(&data, "read_hello_vectors")
        .as_array()
        .expect("read_hello_vectors is an array");
    assert_eq!(vectors.len(), 13);
    for case in vectors {
        let id = vector_id(case);
        let chunks = field(case, "chunks").as_array().expect("chunks array");
        let (hz, buf, recv_sizes) = drive_read_hello(&id, chunks);
        let expected_hz = field(case, "expected_hz").as_u64().expect("expected_hz") as u32;
        assert_eq!(hz, expected_hz, "vector {id}: parsed hz");
        assert_eq!(
            bytes_to_hex(&buf),
            string_field(case, "expected_leftover_hex"),
            "vector {id}: leftover"
        );
        let expected_sizes: Vec<usize> = field(case, "expected_recv_sizes")
            .as_array()
            .expect("expected_recv_sizes array")
            .iter()
            .map(|value| value.as_u64().expect("recv size") as usize)
            .collect();
        assert_eq!(recv_sizes, expected_sizes, "vector {id}: recv sizes");
        // Logging rule from `_read_hello`: only a non-zero hz logs a line.
        let logs = if hz > 0 {
            vec![hello_log_line(hz)]
        } else {
            Vec::new()
        };
        let expected_logs = if hz > 0 {
            vec![format!("手机面板刷新率 {hz}Hz")]
        } else {
            Vec::new()
        };
        assert_eq!(logs, expected_logs, "vector {id}: hello log rule");
    }
}

/// Scripted `_read_hello` socket driver using [`scan_hello`] and FakeConn semantics.
fn drive_read_hello(id: &str, chunks: &[Value]) -> (u32, Vec<u8>, Vec<usize>) {
    let mut buf: Vec<u8> = Vec::new();
    let mut recv_sizes: Vec<usize> = Vec::new();
    let mut pending: Vec<u8> = Vec::new();
    let mut next_chunk = 0_usize;
    loop {
        let need = match scan_hello(&buf, HELLO_MAX) {
            HelloScan::NeedMore(need) => need,
            HelloScan::Complete { parsed, .. } => return (hello_hz(parsed, id), buf, recv_sizes),
        };
        recv_sizes.push(need);
        if pending.is_empty() {
            assert!(next_chunk < chunks.len(), "vector {id}: script exhausted");
            let step = &chunks[next_chunk];
            next_chunk += 1;
            match string_field(step, "kind") {
                "data" => {
                    pending = hex_to_bytes(string_field(step, "hex"));
                    if pending.is_empty() {
                        // recv() returned b"": EOF; the partial buffer is parsed.
                        return (hello_hz(parse_hello_bytes(&buf), id), buf, recv_sizes);
                    }
                }
                "timeout" | "oserror" => {
                    // Timeout/OSError aborts the scan without parsing; hz stays 0
                    // and the partial buffer is returned as leftover.
                    return (0, buf, recv_sizes);
                }
                "eof" => {
                    return (hello_hz(parse_hello_bytes(&buf), id), buf, recv_sizes);
                }
                other => panic!("vector {id}: unknown chunk kind {other:?}"),
            }
        }
        let take = need.min(pending.len());
        buf.extend_from_slice(&pending[..take]);
        pending.drain(..take);
    }
}

#[test]
fn read_uplink_vectors() {
    let data = load_fixture();
    let vectors = field(&data, "read_uplink_vectors")
        .as_array()
        .expect("read_uplink_vectors is an array");
    assert_eq!(vectors.len(), 21);
    const NOW_MS: u64 = 5_000;
    for case in vectors {
        let id = vector_id(case);
        let mut initial = UplinkState::new();
        initial.client_hz = field(case, "initial_client_hz")
            .as_u64()
            .expect("initial_client_hz") as u32;
        initial.client_portrait = field(case, "initial_portrait").as_bool();
        initial.stats = expected_stats_opt(field(case, "initial_stats"));
        initial.keyframe_requests = field(case, "initial_keyframe_requests")
            .as_u64()
            .expect("initial_keyframe_requests");
        if initial.stats.is_some() {
            initial.stats_at_ms = Some(123);
        }
        let initial_snapshot = state_snapshot(&initial);
        let initial_need_hello = field(case, "initial_need_hello")
            .as_bool()
            .expect("initial_need_hello");
        let initial_buf = hex_to_bytes(string_field(case, "initial_buf_hex"));
        let mut reader = UplinkReader::from_state(initial, initial_need_hello, &initial_buf);
        let mut settimeouts: Vec<Option<f64>> = vec![Some(reader.read_timeout().as_secs_f64())];
        let mut logs: Vec<String> = Vec::new();
        let mut keyframe_calls = 0_u64;
        let chunks = field(case, "chunks").as_array().expect("chunks array");
        let exception = field(case, "exception");
        let mut overflow_seen = false;
        for step in chunks {
            match string_field(step, "kind") {
                "data" => {
                    let bytes = hex_to_bytes(string_field(step, "hex"));
                    if bytes.is_empty() {
                        // recv() returned b"": `_read_uplink` returns on empty reads.
                        break;
                    }
                    if !exception.is_null() && chunk_classifies_overflow(&bytes) {
                        overflow_seen = true;
                    }
                    let events = reader.feed(&bytes, NOW_MS);
                    for event in &events {
                        record_event(event, &mut logs, &mut keyframe_calls);
                    }
                    if overflow_seen {
                        // Old code raised OverflowError out of `_read_uplink`; the
                        // `finally` restored timeout None and processing stopped.
                        break;
                    }
                }
                "timeout" => {
                    let was_need_hello = reader.need_hello();
                    reader.on_timeout();
                    if was_need_hello {
                        settimeouts.push(Some(reader.read_timeout().as_secs_f64()));
                    }
                }
                "eof" | "oserror" => break,
                other => panic!("vector {id}: unknown chunk kind {other:?}"),
            }
        }
        settimeouts.push(None);
        let state = reader.state();
        if !exception.is_null() {
            assert_eq!(
                exception.as_str(),
                Some("OverflowError"),
                "vector {id}: exception"
            );
            assert!(
                field(case, "expected").is_null(),
                "vector {id}: expected null for exception vector"
            );
            assert!(
                overflow_seen,
                "vector {id}: expected an overflow-classified line"
            );
            assert_eq!(
                state_snapshot(state),
                initial_snapshot,
                "vector {id}: overflow must leave state unchanged without panic"
            );
            assert!(
                logs.is_empty(),
                "vector {id}: overflow must not log, got {logs:?}"
            );
            assert_eq!(keyframe_calls, 0, "vector {id}: no keyframe callback");
        } else {
            let expected = field(case, "expected");
            assert_eq!(
                state.client_hz,
                field(expected, "client_hz").as_u64().expect("client_hz") as u32,
                "vector {id}: client_hz"
            );
            assert_eq!(
                state.client_portrait,
                field(expected, "portrait").as_bool(),
                "vector {id}: portrait"
            );
            assert_eq!(
                state.stats,
                expected_stats_opt(field(expected, "stats")),
                "vector {id}: stats"
            );
            let expected_kf = field(expected, "keyframe_requests")
                .as_u64()
                .expect("keyframe_requests");
            assert_eq!(
                state.keyframe_requests, expected_kf,
                "vector {id}: keyframe_requests"
            );
            let initial_kf = field(case, "initial_keyframe_requests")
                .as_u64()
                .expect("initial_keyframe_requests");
            assert_eq!(
                keyframe_calls,
                expected_kf - initial_kf,
                "vector {id}: keyframe callbacks"
            );
            if !field(expected, "stats").is_null() {
                assert!(
                    state.stats_at_ms.unwrap_or(0) > 0,
                    "vector {id}: stats_at_ms should be set"
                );
            }
            for needle in field(case, "logs_contains")
                .as_array()
                .expect("logs_contains array")
            {
                let needle = needle.as_str().expect("log needle");
                assert!(
                    logs.iter().any(|line| line.contains(needle)),
                    "vector {id}: {needle:?} not in {logs:?}"
                );
            }
        }
        let expected_timeouts: Vec<Option<f64>> = field(case, "settimeout_calls")
            .as_array()
            .expect("settimeout_calls array")
            .iter()
            .map(Value::as_f64)
            .collect();
        assert_eq!(
            settimeouts, expected_timeouts,
            "vector {id}: settimeout calls"
        );
    }
}

#[test]
fn reader_api_and_log_helpers() {
    let mut unknown = UplinkReader::new(0);
    assert!(unknown.need_hello());
    assert_eq!(unknown.read_timeout(), Duration::from_millis(HELLO_LATE_MS));
    assert_eq!(unknown.state().client_hz, 0);
    assert_eq!(unknown.leftover(), b"");
    unknown.on_timeout();
    assert!(!unknown.need_hello());
    assert_eq!(
        unknown.read_timeout(),
        Duration::from_millis(UPLINK_POLL_MS)
    );
    unknown.on_timeout();
    assert_eq!(
        unknown.read_timeout(),
        Duration::from_millis(UPLINK_POLL_MS)
    );

    let known = UplinkReader::new(120);
    assert!(!known.need_hello());
    assert_eq!(known.state().client_hz, 120);
    assert_eq!(known.read_timeout(), Duration::from_millis(UPLINK_POLL_MS));

    let mut partial = UplinkReader::new(0);
    let events = partial.feed(b"DXP1 ", 10);
    assert!(events.is_empty());
    assert_eq!(partial.leftover(), b"DXP1 ");
    let events = partial.feed(b"1\n", 11);
    assert_eq!(events, vec![UplinkEvent::Portrait(true)]);
    assert_eq!(partial.leftover(), b"");
    assert_eq!(partial.state().client_portrait, Some(true));

    let mut state = UplinkState::new();
    state.client_portrait = Some(false);
    let event = state.handle_line("DXP1 0", 12);
    assert_eq!(event, UplinkEvent::Ignored);
    assert_eq!(state.client_portrait, Some(false));
    let mut reader = UplinkReader::from_state(state, false, b"DXL1  tail  \n");
    let events = reader.feed(b"DXK1x\n", 13);
    assert_eq!(
        events,
        vec![
            UplinkEvent::Log("tail".to_string()),
            UplinkEvent::KeyframeRequest
        ]
    );
    assert_eq!(reader.state().logs, vec!["tail".to_string()]);
    let _ = reader.state_mut();

    assert_eq!(hello_log_line(120), "手机面板刷新率 120Hz");
    assert_eq!(
        hello_late_log_line(90),
        "手机面板刷新率 90Hz（握手之后才到）"
    );
    assert_eq!(portrait_log_line(true), "手机方向: 竖屏");
    assert_eq!(portrait_log_line(false), "手机方向: 横屏");
    assert_eq!(phone_log_line("hi"), "手机: hi");
}
