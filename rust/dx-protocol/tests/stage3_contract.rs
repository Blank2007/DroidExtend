//! Stage 3 protocol contract tests: frozen fixtures + behavioral invariants.
//!
//! Every test here is required (no `#[ignore]`) and runs against the public API
//! of `dx-protocol` only. Vectors come from `tests/fixtures/protocol/*.json`.

use dx_core::serde_json::{self, Value};
use dx_protocol::clock::{
    drift_step, dxu1_line, early_fix_decision, java_round, percentile_ms, pts_us,
    report_fix_decision, sample_window, should_skip_stale, shown_latency, DriftAction,
    ReportOutcome, StreamClockModel,
};
use dx_protocol::frame::{
    decode_stream, encode_frame, encode_frame_header, validate_frame_length, FrameHeader,
};
use dx_protocol::touch::{
    decode_scroll, decode_touch_record, encode_scroll, encode_touch_record, notice_text,
    scroll_record, TouchRecord, DOWN, MOVE, NOTICE, RCLICK, SCROLL, TOUCH_RECORD_LEN, UP,
};
use dx_protocol::uplink::{
    hello_late_log_line, hello_log_line, parse_hello_bytes, parse_hello_line, parse_portrait_line,
    parse_stats_line, parse_stats_line_detailed, parse_stats_raw, phone_log_line,
    portrait_log_line, scan_hello, HelloParse, HelloScan, PortraitParse, StatsParse, UplinkEvent,
    UplinkReader, UplinkState, UplinkStats,
};
use dx_protocol::video::{
    codec_from_note, encode_header, encode_header_dxs2, Codec, HeaderMagic, VideoHeader,
};
use dx_protocol::{
    ProtocolError, EVENT_MAGIC, FRAME_HEADER_SIZE, HEADER_SIZE, HELLO_LATE_MS, HELLO_MAGIC,
    HELLO_MAX, HELLO_TIMEOUT_MS, HOST_PORT, INPUT_PORT, KEYFRAME_MAGIC, MAGIC_DXS2, MAGIC_DXS3,
    MAX_UNIT, NOTE_MAX, PORTRAIT_MAGIC, UPLINK_LINE_MAX, UPLINK_MAGIC, UPLINK_POLL_MS,
};

const VIDEO_JSON: &str = include_str!("../../../tests/fixtures/protocol/video.json");
const UPLINK_JSON: &str = include_str!("../../../tests/fixtures/protocol/uplink.json");
const TOUCH_JSON: &str = include_str!("../../../tests/fixtures/protocol/touch.json");
const CLOCK_JSON: &str = include_str!("../../../tests/fixtures/protocol/clock.json");

fn video_fixture() -> Value {
    serde_json::from_str(VIDEO_JSON).expect("video.json must be valid JSON")
}
fn uplink_fixture() -> Value {
    serde_json::from_str(UPLINK_JSON).expect("uplink.json must be valid JSON")
}
fn touch_fixture() -> Value {
    serde_json::from_str(TOUCH_JSON).expect("touch.json must be valid JSON")
}
fn clock_fixture() -> Value {
    serde_json::from_str(CLOCK_JSON).expect("clock.json must be valid JSON")
}

fn arr<'a>(value: &'a Value, key: &str) -> &'a Vec<Value> {
    value
        .get(key)
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("missing array field {key}"))
}
fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("missing string field {key} in {value}"))
}
fn int(value: &Value, key: &str) -> i64 {
    value
        .get(key)
        .and_then(Value::as_i64)
        .unwrap_or_else(|| panic!("missing i64 field {key} in {value}"))
}
fn uint(value: &Value, key: &str) -> u64 {
    value
        .get(key)
        .and_then(Value::as_u64)
        .unwrap_or_else(|| panic!("missing u64 field {key} in {value}"))
}
fn flag(value: &Value, key: &str) -> bool {
    value
        .get(key)
        .and_then(Value::as_bool)
        .unwrap_or_else(|| panic!("missing bool field {key} in {value}"))
}
fn opt_i(value: &Value, key: &str) -> Option<i64> {
    let field = value
        .get(key)
        .unwrap_or_else(|| panic!("missing field {key} in {value}"));
    if field.is_null() {
        None
    } else {
        Some(
            field
                .as_i64()
                .unwrap_or_else(|| panic!("field {key} is not i64 in {value}")),
        )
    }
}
fn opt_b(value: &Value, key: &str) -> Option<bool> {
    let field = value
        .get(key)
        .unwrap_or_else(|| panic!("missing field {key} in {value}"));
    if field.is_null() {
        None
    } else {
        Some(
            field
                .as_bool()
                .unwrap_or_else(|| panic!("field {key} is not bool in {value}")),
        )
    }
}
fn stats_from(value: &Value) -> UplinkStats {
    UplinkStats {
        recv_fps: int(value, "recv_fps"),
        shown_fps: int(value, "shown_fps"),
        kbps: int(value, "kbps"),
        latency_ms: int(value, "latency_ms"),
    }
}
fn opt_stats(value: &Value, key: &str) -> Option<UplinkStats> {
    let field = value
        .get(key)
        .unwrap_or_else(|| panic!("missing field {key} in {value}"));
    if field.is_null() {
        None
    } else {
        Some(stats_from(field))
    }
}
fn from_hex(text: &str) -> Vec<u8> {
    assert_eq!(text.len() % 2, 0, "odd hex string: {text}");
    (0..text.len())
        .step_by(2)
        .map(|index| {
            u8::from_str_radix(&text[index..index + 2], 16)
                .unwrap_or_else(|error| panic!("bad hex {text}: {error}"))
        })
        .collect()
}
fn to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed | 1)
    }
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % (n as u64)) as usize
    }
    fn byte(&mut self) -> u8 {
        (self.next() >> 24) as u8
    }
}

// ---------------------------------------------------------------------------
// Frozen constants and error texts
// ---------------------------------------------------------------------------

#[test]
fn protocol_constants_match_frozen_contract() {
    assert_eq!(MAGIC_DXS3, b"DXS3");
    assert_eq!(MAGIC_DXS2, b"DXS2");
    assert_eq!(HOST_PORT, 27183);
    assert_eq!(INPUT_PORT, 27184);
    assert_eq!(MAX_UNIT, 8 * 1024 * 1024);
    assert_eq!(HEADER_SIZE, 24);
    assert_eq!(NOTE_MAX, 255);
    assert_eq!(FRAME_HEADER_SIZE, 12);
    assert_eq!(HELLO_TIMEOUT_MS, 1600);
    assert_eq!(HELLO_LATE_MS, 3000);
    assert_eq!(UPLINK_POLL_MS, 500);
    assert_eq!(UPLINK_LINE_MAX, 400);
    assert_eq!(HELLO_MAX, 32);
    assert_eq!(HELLO_MAGIC, "DXH1");
    assert_eq!(UPLINK_MAGIC, "DXU1");
    assert_eq!(EVENT_MAGIC, "DXL1");
    assert_eq!(KEYFRAME_MAGIC, "DXK1");
    assert_eq!(PORTRAIT_MAGIC, "DXP1");
    assert_eq!(HeaderMagic::Dxs3.as_bytes(), MAGIC_DXS3);
    assert_eq!(HeaderMagic::Dxs2.as_bytes(), MAGIC_DXS2);
    assert_eq!(HeaderMagic::Dxs3.to_string(), "DXS3");
    assert_eq!(HeaderMagic::Dxs2.to_string(), "DXS2");
}

#[test]
fn protocol_error_display_and_kinds() {
    let bad = ProtocolError::BadHandshake {
        detail: "DXS1".to_string(),
    };
    assert_eq!(bad.to_string(), "bad handshake DXS1");
    assert_eq!(bad.kind(), "bad_handshake");
    assert!(!bad.is_eof());

    let trunc = ProtocolError::Truncated { needed: 24, got: 5 };
    assert_eq!(trunc.to_string(), "eof");
    assert_eq!(trunc.kind(), "eof");
    assert!(trunc.is_eof());

    let eof = ProtocolError::Eof;
    assert_eq!(eof.to_string(), "eof");
    assert_eq!(eof.kind(), "eof");
    assert!(eof.is_eof());

    let eof_exc = ProtocolError::EofException;
    assert_eq!(eof_exc.to_string(), "EOFException");
    assert_eq!(eof_exc.kind(), "eof_exception");

    let bad_len = ProtocolError::BadFrameLength(-1);
    assert_eq!(bad_len.to_string(), "bad frame length -1");
    assert_eq!(bad_len.kind(), "bad_frame_length");
    assert!(!bad_len.is_eof());

    let input = ProtocolError::InvalidInput("custom message".to_string());
    assert_eq!(input.to_string(), "custom message");
    assert_eq!(input.kind(), "invalid_input");
    assert!(!input.is_eof());
}

// ---------------------------------------------------------------------------
// Handshake header vectors
// ---------------------------------------------------------------------------

#[test]
fn header_vectors_encode_exactly() {
    let fixture = video_fixture();
    let rows = arr(&fixture, "header_vectors");
    assert_eq!(rows.len(), 21);
    for row in rows {
        let id = text(row, "id");
        let width = uint(row, "width") as u32;
        let height = uint(row, "height") as u32;
        let fps = uint(row, "fps") as u32;
        let expected_header = from_hex(text(row, "header_hex"));
        let stamp = u64::from_le_bytes(
            expected_header[16..24]
                .try_into()
                .expect("8-byte stamp slice"),
        );
        if let Some(plain) = row.get("host_now_us").and_then(Value::as_u64) {
            assert_eq!(stamp, plain, "{id}");
        }
        let note = text(row, "note");
        let encoded = VideoHeader::new(width, height, fps, stamp, note).encode();
        assert_eq!(to_hex(&encoded), text(row, "header_hex"), "{id}");
        assert_eq!(encoded.len(), uint(row, "header_len") as usize, "{id}");
        assert_eq!(
            encode_header(width, height, fps, stamp, note),
            encoded,
            "{id}"
        );
        let note_wire = from_hex(text(row, "note_bytes_hex"));
        assert_eq!(note_wire.len(), uint(row, "note_len") as usize, "{id}");
        assert_eq!(encoded[HEADER_SIZE] as usize, note_wire.len(), "{id}");
        assert_eq!(&encoded[HEADER_SIZE + 1..], note_wire.as_slice(), "{id}");
        assert_eq!(encoded.len(), 25 + note_wire.len(), "{id}");
        assert_eq!(&encoded[..4], MAGIC_DXS3, "{id}");
        assert_eq!(&encoded[4..8], &width.to_le_bytes(), "{id}");
        assert_eq!(&encoded[8..12], &height.to_le_bytes(), "{id}");
        assert_eq!(&encoded[12..16], &fps.to_le_bytes(), "{id}");
        assert_eq!(&encoded[16..24], &stamp.to_le_bytes(), "{id}");
    }
}

#[test]
fn header_vectors_decode_and_phone_view() {
    let fixture = video_fixture();
    for row in arr(&fixture, "header_vectors") {
        let id = text(row, "id");
        let wire = from_hex(text(row, "header_hex"));
        let phone = &row["phone"];
        let wire_stamp = u64::from_le_bytes(wire[16..24].try_into().expect("8-byte stamp slice"));
        let (decoded, consumed) = VideoHeader::decode_prefix(&wire)
            .unwrap_or_else(|error| panic!("{id}: decode_prefix failed: {error}"));
        assert_eq!(consumed, uint(row, "header_len") as usize, "{id}");
        assert_eq!(decoded.magic, HeaderMagic::Dxs3, "{id}");
        assert_eq!(u64::from(decoded.width), uint(row, "width"), "{id}");
        assert_eq!(u64::from(decoded.height), uint(row, "height"), "{id}");
        assert_eq!(u64::from(decoded.fps), uint(row, "fps"), "{id}");
        assert_eq!(decoded.host_now_us, wire_stamp, "{id}");
        if let Some(plain) = row.get("host_now_us").and_then(Value::as_u64) {
            assert_eq!(decoded.host_now_us, plain, "{id}");
        }
        assert_eq!(text(phone, "magic"), "DXS3", "{id}");
        assert_eq!(u64::from(decoded.width), uint(phone, "width"), "{id}");
        assert_eq!(u64::from(decoded.height), uint(phone, "height"), "{id}");
        assert_eq!(u64::from(decoded.fps), uint(phone, "fps"), "{id}");
        if let Some(plain) = phone.get("host_now_us").and_then(Value::as_u64) {
            assert_eq!(decoded.host_now_us, plain, "{id}");
        }
        assert_eq!(decoded.note, text(phone, "note"), "{id}");
        assert_eq!(
            uint(phone, "note_len") as usize,
            uint(row, "note_len") as usize,
            "{id}"
        );
        assert_eq!(
            decoded.note.contains('\u{FFFD}'),
            flag(phone, "note_has_utf8_replacement"),
            "{id}"
        );
        assert_eq!(decoded.codec().as_str(), text(phone, "codec"), "{id}");
        assert_eq!(
            codec_from_note(&decoded.note).as_str(),
            text(phone, "codec"),
            "{id}"
        );
        let exact = VideoHeader::decode(&wire)
            .unwrap_or_else(|error| panic!("{id}: decode failed: {error}"));
        assert_eq!(exact, decoded, "{id}");
        let mut with_trailer = wire.clone();
        with_trailer.push(0);
        match VideoHeader::decode(&with_trailer) {
            Err(ProtocolError::InvalidInput(message)) => {
                assert!(message.contains("trailing"), "{id}: {message}");
            }
            other => panic!("{id}: expected InvalidInput for trailing byte, got {other:?}"),
        }
    }
}

#[test]
fn header_decode_truncation_ladder() {
    let fixture = video_fixture();
    let rows = arr(&fixture, "header_vectors");
    let row = rows
        .iter()
        .find(|candidate| text(candidate, "id") == "nvenc-h264")
        .expect("nvenc-h264 fixture row");
    let wire = from_hex(text(row, "header_hex"));
    let note_len = uint(row, "note_len") as usize;
    assert!(note_len > 0);
    for len in 0..wire.len() {
        let error = VideoHeader::decode_prefix(&wire[..len]).expect_err("truncated header");
        let in_note = len > HEADER_SIZE;
        match error {
            ProtocolError::Eof => assert_eq!(len, 0),
            ProtocolError::Truncated { .. } => assert!(!in_note, "len {len}"),
            ProtocolError::EofException => assert!(in_note, "len {len}"),
            other => panic!("len {len}: unexpected {other:?}"),
        }
        let expected_kind = if in_note { "eof_exception" } else { "eof" };
        assert_eq!(error.kind(), expected_kind, "len {len}");
        let expected_display = if in_note { "EOFException" } else { "eof" };
        assert_eq!(error.to_string(), expected_display, "len {len}");
    }
    // Missing note-length byte at exactly 24 bytes maps to eof (Truncated).
    let error = VideoHeader::decode_prefix(&wire[..HEADER_SIZE]).expect_err("24 bytes");
    assert!(matches!(
        error,
        ProtocolError::Truncated {
            needed: 25,
            got: 24
        }
    ));
    assert_eq!(error.to_string(), "eof");
    // DXS2 ladder: 0..23 -> eof, 24 -> ok.
    let dxs2 = from_hex(text(&arr(&fixture, "dxs2_vectors")[0], "wire_hex"));
    for len in 0..24 {
        let error = VideoHeader::decode_prefix(&dxs2[..len]).expect_err("truncated dxs2");
        assert_eq!(error.to_string(), "eof", "dxs2 len {len}");
        if len > 0 && len < 4 {
            assert_eq!(
                error,
                ProtocolError::Truncated {
                    needed: 4,
                    got: len,
                },
                "dxs2 len {len}"
            );
        }
    }
    let (decoded, consumed) = VideoHeader::decode_prefix(&dxs2).expect("full dxs2");
    assert_eq!(consumed, 24);
    assert_eq!(decoded.magic, HeaderMagic::Dxs2);
}

#[test]
fn header_bad_magic_detail_is_latin1() {
    let error = VideoHeader::decode_prefix(b"DXS1").expect_err("bad magic");
    match error {
        ProtocolError::BadHandshake { ref detail } => assert_eq!(detail, "DXS1"),
        ref other => panic!("expected BadHandshake, got {other:?}"),
    }
    assert_eq!(error.to_string(), "bad handshake DXS1");
    let error = VideoHeader::decode_prefix(&[b'D', b'X', b'S', 0xff]).expect_err("bad magic");
    match error {
        ProtocolError::BadHandshake { ref detail } => assert_eq!(detail, "DXS\u{ff}"),
        ref other => panic!("expected BadHandshake, got {other:?}"),
    }
    assert_eq!(error.to_string(), "bad handshake DXS\u{ff}");
    let short = VideoHeader::decode_prefix(b"DX").expect_err("short magic");
    assert!(matches!(
        short,
        ProtocolError::Truncated { needed: 4, got: 2 }
    ));
    assert_eq!(short.to_string(), "eof");
    let empty = VideoHeader::decode_prefix(&[]).expect_err("empty");
    assert!(matches!(empty, ProtocolError::Eof));
    assert_eq!(empty.to_string(), "eof");
    // Lowercase magic is rejected.
    let mut lower_wire = b"dxs3".to_vec();
    lower_wire.extend_from_slice(&[0_u8; 21]);
    let lower = VideoHeader::decode_prefix(&lower_wire).expect_err("lowercase magic");
    assert_eq!(lower.to_string(), "bad handshake dxs3");
}

// ---------------------------------------------------------------------------
// DXS2 vectors
// ---------------------------------------------------------------------------

#[test]
fn dxs2_vectors_encode_and_decode() {
    let fixture = video_fixture();
    let rows = arr(&fixture, "dxs2_vectors");
    assert_eq!(rows.len(), 3);
    for row in rows {
        let id = text(row, "id");
        let width = uint(row, "width") as u32;
        let height = uint(row, "height") as u32;
        let fps = uint(row, "fps") as u32;
        let stamp = uint(row, "host_now_us");
        let encoded = encode_header_dxs2(width, height, fps, stamp);
        assert_eq!(encoded.len(), 24, "{id}");
        assert_eq!(encoded.len(), uint(row, "wire_len") as usize, "{id}");
        assert_eq!(to_hex(&encoded), text(row, "wire_hex"), "{id}");
        let header = VideoHeader::dxs2(width, height, fps, stamp);
        assert_eq!(header.encode(), encoded, "{id}");
        assert_eq!(
            VideoHeader::encode_header_dxs2(width, height, fps, stamp),
            encoded,
            "{id}"
        );
        let (decoded, consumed) = VideoHeader::decode_prefix(&encoded).expect(id);
        assert_eq!(consumed, 24, "{id}");
        assert_eq!(decoded.magic, HeaderMagic::Dxs2, "{id}");
        assert_eq!(decoded.note, "", "{id}");
        assert_eq!(u64::from(decoded.width), uint(row, "width"), "{id}");
        assert_eq!(u64::from(decoded.height), uint(row, "height"), "{id}");
        assert_eq!(u64::from(decoded.fps), uint(row, "fps"), "{id}");
        assert_eq!(decoded.host_now_us, uint(row, "host_now_us"), "{id}");
        assert_eq!(decoded.codec(), Codec::H264, "{id}");
        let phone = &row["phone"];
        assert_eq!(text(phone, "magic"), "DXS2", "{id}");
        assert_eq!(text(phone, "note"), "", "{id}");
        assert_eq!(uint(phone, "note_len"), 0, "{id}");
        assert_eq!(text(phone, "codec"), "h264", "{id}");
        assert_eq!(uint(phone, "host_now_us"), uint(row, "host_now_us"), "{id}");
        // A DXS2 header never writes a note, even if one is set in memory.
        let mut with_note = VideoHeader::dxs2(width, height, fps, stamp);
        with_note.note = "HEVC x265".to_string();
        assert_eq!(with_note.encode(), encoded, "{id}");
        assert_eq!(with_note.codec(), Codec::Hevc, "{id}");
    }
}

#[test]
fn header_magic_roundtrip() {
    for (bytes, magic) in [(*b"DXS3", HeaderMagic::Dxs3), (*b"DXS2", HeaderMagic::Dxs2)] {
        assert_eq!(HeaderMagic::from_bytes(&bytes), Some(magic));
        assert_eq!(*magic.as_bytes(), bytes);
    }
    for bad in [*b"DXS1", *b"DXS4", *b"dxs3", *b"DXS0", *b"DXH1", *b"DXS "] {
        assert_eq!(HeaderMagic::from_bytes(&bad), None);
    }
}

// ---------------------------------------------------------------------------
// Codec rule
// ---------------------------------------------------------------------------

#[test]
fn codec_rule_vectors() {
    let fixture = video_fixture();
    let rows = arr(&fixture, "codec_vectors");
    assert_eq!(rows.len(), 13);
    for row in rows {
        let id = text(row, "id");
        let note = text(row, "note");
        let expected = text(row, "codec");
        assert_eq!(codec_from_note(note).as_str(), expected, "{id}");
        assert_eq!(Codec::from_note(note).as_str(), expected, "{id}");
        assert_eq!(Codec::from_note(note).to_string(), expected, "{id}");
    }
    assert_eq!(codec_from_note("HEVC"), Codec::Hevc);
    assert_eq!(codec_from_note("hevc"), Codec::H264);
    assert_eq!(codec_from_note("x265"), Codec::Hevc);
    assert_eq!(codec_from_note("X265"), Codec::H264);
    assert_eq!(Codec::Hevc.as_str(), "hevc");
    assert_eq!(Codec::H264.as_str(), "h264");
}

// ---------------------------------------------------------------------------
// Frame header and stream vectors
// ---------------------------------------------------------------------------

#[test]
fn frame_header_vectors_encode_exactly() {
    let fixture = video_fixture();
    let rows = arr(&fixture, "frame_header_vectors");
    assert_eq!(rows.len(), 12);
    for row in rows {
        let id = text(row, "id");
        let length = int(row, "length");
        let expected = from_hex(text(row, "header_hex"));
        assert_eq!(expected.len(), 12, "{id}");
        let stamp = u64::from_le_bytes(expected[4..12].try_into().expect("8-byte stamp slice"));
        let encoded = encode_frame_header(length as u32, stamp);
        assert_eq!(to_hex(&encoded), text(row, "header_hex"), "{id}");
        let header = FrameHeader::new(length as u32, stamp);
        assert_eq!(header.encode(), encoded, "{id}");
        assert_eq!(header.len as u64, length as u32 as u64, "{id}");
        assert_eq!(header.stamp_us, stamp, "{id}");
        // Header bytes are always <IQ>: length split into two signed i32 halves.
        assert_eq!(&expected[..4], &(length as u32).to_le_bytes(), "{id}");
        assert_eq!(&expected[4..], &stamp.to_le_bytes(), "{id}");
    }
}

#[test]
fn frame_header_vectors_accepted_decode() {
    let fixture = video_fixture();
    for row in arr(&fixture, "frame_header_vectors") {
        let id = text(row, "id");
        let phone = &row["phone"];
        if !flag(phone, "accepted") {
            continue;
        }
        assert_eq!(int(phone, "consumed_prefix_bytes"), 12, "{id}");
        let wire = from_hex(text(row, "header_hex"));
        let decoded = FrameHeader::decode(&wire).unwrap_or_else(|e| panic!("{id}: {e}"));
        assert_eq!(i64::from(decoded.len), int(phone, "length_signed"), "{id}");
        let wire_stamp = u64::from_le_bytes(wire[4..12].try_into().expect("8-byte stamp slice"));
        assert_eq!(decoded.stamp_us, wire_stamp, "{id}");
        let length = int(row, "length");
        assert_eq!(
            i64::from(validate_frame_length(length).expect(id)),
            length,
            "{id}"
        );
        // Extra bytes after the 12-byte header are ignored by FrameHeader::decode.
        let mut extended = wire.clone();
        extended.extend_from_slice(b"payload");
        assert_eq!(FrameHeader::decode(&extended).expect(id), decoded, "{id}");
    }
}

#[test]
fn frame_header_vectors_rejected_bad_length() {
    let fixture = video_fixture();
    let mut rejected = 0_usize;
    for row in arr(&fixture, "frame_header_vectors") {
        let id = text(row, "id");
        let phone = &row["phone"];
        if flag(phone, "accepted") {
            continue;
        }
        rejected += 1;
        let wire = from_hex(text(row, "header_hex"));
        let expected = text(phone, "error");
        let error = FrameHeader::decode(&wire).expect_err(id);
        assert_eq!(error.kind(), "bad_frame_length", "{id}");
        assert_eq!(error.to_string(), expected, "{id}");
        let signed = int(phone, "length_signed");
        assert_eq!(error, ProtocolError::BadFrameLength(signed), "{id}");
        match validate_frame_length(signed) {
            Err(ProtocolError::BadFrameLength(value)) => assert_eq!(value, signed, "{id}"),
            other => panic!("{id}: expected BadFrameLength, got {other:?}"),
        }
        match validate_frame_length(int(row, "length")) {
            Err(ProtocolError::BadFrameLength(value)) => {
                assert_eq!(value, int(row, "length"), "{id}");
            }
            other => panic!("{id}: expected BadFrameLength, got {other:?}"),
        }
        // The signed length is validated before the timestamp bytes are needed.
        let error = FrameHeader::decode(&wire[..4]).expect_err(id);
        assert_eq!(error.to_string(), expected, "{id}");
    }
    assert_eq!(rejected, 5);
}

#[test]
fn frame_header_decode_truncation_and_boundaries() {
    let valid = encode_frame_header(16, 0x0102_0304_0506_0708);
    let error = FrameHeader::decode(&[]).expect_err("empty");
    assert!(matches!(error, ProtocolError::Eof));
    assert_eq!(error.to_string(), "eof");
    for len in 1..4 {
        let error = FrameHeader::decode(&valid[..len]).expect_err("short length");
        assert_eq!(
            error,
            ProtocolError::Truncated {
                needed: 4,
                got: len,
            },
            "len {len}"
        );
        assert_eq!(error.to_string(), "eof");
    }
    for len in 4..12 {
        let error = FrameHeader::decode(&valid[..len]).expect_err("short stamp");
        assert!(
            matches!(error, ProtocolError::Truncated { .. }),
            "len {len}"
        );
        assert_eq!(error.to_string(), "eof", "len {len}");
    }
    let decoded = FrameHeader::decode(&valid).expect("valid");
    assert_eq!(decoded.len, 16);
    assert_eq!(decoded.stamp_us, 0x0102_0304_0506_0708);
    let max = validate_frame_length(MAX_UNIT as i64).expect("max unit");
    assert_eq!(max as usize, MAX_UNIT);
    assert_eq!(validate_frame_length(1).expect("min"), 1);
    for bad in [
        -1_i64,
        0,
        MAX_UNIT as i64 + 1,
        i64::from(i32::MAX),
        i64::from(i32::MIN),
        i64::MAX,
        i64::MIN,
    ] {
        match validate_frame_length(bad) {
            Err(ProtocolError::BadFrameLength(value)) => assert_eq!(value, bad),
            other => panic!("validate_frame_length({bad}) -> {other:?}"),
        }
    }
}

#[test]
fn encode_frame_validates_length() {
    let frame = encode_frame(b"abc", 42).expect("encode");
    assert_eq!(frame.len(), 15);
    assert_eq!(&frame[..12], &encode_frame_header(3, 42)[..]);
    assert_eq!(&frame[12..], b"abc");
    assert!(matches!(
        encode_frame(&[], 0),
        Err(ProtocolError::BadFrameLength(0))
    ));
    let too_big = vec![0_u8; MAX_UNIT + 1];
    assert!(matches!(
        encode_frame(&too_big, 7),
        Err(ProtocolError::BadFrameLength(8_388_609))
    ));
    let max_payload = vec![0xAB_u8; MAX_UNIT];
    let frame = encode_frame(&max_payload, 99).expect("max unit");
    assert_eq!(frame.len(), FRAME_HEADER_SIZE + MAX_UNIT);
    assert_eq!(&frame[..4], &(MAX_UNIT as u32).to_le_bytes());
    assert_eq!(&frame[4..12], &99_u64.to_le_bytes());
    assert_eq!(&frame[12..], max_payload.as_slice());
}

#[test]
fn stream_vectors_decode_exact() {
    let fixture = video_fixture();
    let rows = arr(&fixture, "stream_vectors");
    assert_eq!(rows.len(), 5);
    for row in rows {
        let id = text(row, "id");
        let wire = from_hex(text(row, "wire_hex"));
        assert_eq!(wire.len(), uint(row, "wire_len") as usize, "{id}");
        let phone = &row["phone"];
        let (header, consumed) = VideoHeader::decode_prefix(&wire).expect(id);
        let expected_magic = match text(phone, "magic") {
            "DXS3" => HeaderMagic::Dxs3,
            "DXS2" => HeaderMagic::Dxs2,
            other => panic!("{id}: unknown phone magic {other}"),
        };
        assert_eq!(header.magic, expected_magic, "{id}");
        assert_eq!(u64::from(header.width), uint(phone, "width"), "{id}");
        assert_eq!(u64::from(header.height), uint(phone, "height"), "{id}");
        assert_eq!(u64::from(header.fps), uint(phone, "fps"), "{id}");
        assert_eq!(header.host_now_us, uint(phone, "host_now_us"), "{id}");
        assert_eq!(header.note, text(phone, "note"), "{id}");
        assert_eq!(header.codec().as_str(), text(phone, "codec"), "{id}");
        let frames = decode_stream(&wire).unwrap_or_else(|e| panic!("{id}: {e}"));
        let expected_frames = arr(phone, "frames");
        assert_eq!(frames.len(), expected_frames.len(), "{id}");
        let mut counted = 0_usize;
        let mut offset = consumed;
        for (got, expected) in frames.iter().zip(expected_frames.iter()) {
            let payload = from_hex(text(expected, "payload_hex"));
            assert_eq!(got.payload, payload, "{id}");
            assert_eq!(
                i64::from(got.payload.len() as u32),
                int(expected, "length"),
                "{id}"
            );
            let wire_stamp = u64::from_le_bytes(
                wire[offset + 4..offset + 12]
                    .try_into()
                    .expect("8-byte stamp slice"),
            );
            assert_eq!(got.stamp_us, wire_stamp, "{id}");
            if let Some(stamp) = expected.get("stamp_us").and_then(Value::as_u64) {
                assert_eq!(got.stamp_us, stamp, "{id}");
            }
            if let Some(signed) = expected.get("stamp_signed").and_then(Value::as_i64) {
                assert_eq!(got.stamp_us as i64, signed, "{id}");
            }
            offset += FRAME_HEADER_SIZE + payload.len();
            counted += FRAME_HEADER_SIZE + payload.len();
        }
        assert_eq!(offset, wire.len(), "{id}");
        assert_eq!(counted as u64, uint(phone, "bytes_counted"), "{id}");
        assert_eq!(consumed + counted, wire.len(), "{id}");
    }
}

#[test]
fn bad_stream_vectors_error_kind_and_message() {
    let fixture = video_fixture();
    let rows = arr(&fixture, "bad_stream_vectors");
    assert_eq!(rows.len(), 16);
    for row in rows {
        let id = text(row, "id");
        let wire = from_hex(text(row, "wire_hex"));
        let error = decode_stream(&wire).expect_err(id);
        assert_eq!(error.kind(), text(row, "error_kind"), "{id}");
        assert_eq!(error.to_string(), text(row, "error"), "{id}");
        if let Some(detail) = text(row, "error").strip_prefix("bad handshake ") {
            match error {
                ProtocolError::BadHandshake { detail: got } => assert_eq!(got, detail, "{id}"),
                other => panic!("{id}: expected BadHandshake, got {other:?}"),
            }
        }
    }
}

#[test]
fn decode_stream_empty_and_handshake_only_are_eof() {
    let error = decode_stream(&[]).expect_err("empty stream");
    assert!(matches!(error, ProtocolError::Eof));
    assert_eq!(error.to_string(), "eof");
    let header = encode_header(1920, 1080, 60, 123, "");
    let error = decode_stream(&header).expect_err("header only");
    assert_eq!(error.kind(), "eof");
    assert_eq!(error.to_string(), "eof");
    let dxs2 = encode_header_dxs2(1920, 1080, 60, 123);
    let error = decode_stream(&dxs2).expect_err("dxs2 header only");
    assert_eq!(error.kind(), "eof");
}

#[test]
fn decode_stream_frame_boundary_truncations() {
    let header = encode_header(1280, 720, 30, 555, "note");
    let frame1 = encode_frame(b"hello", 1000).expect("frame1");
    let frame2 = encode_frame(b"world!!", 2000).expect("frame2");
    let base = header.len();
    let mut stream = header.clone();
    stream.extend_from_slice(&frame1);
    let full_len = stream.len();
    for cut in base..full_len {
        let error = decode_stream(&stream[..cut]).expect_err("truncated single-frame");
        if cut < base + FRAME_HEADER_SIZE {
            assert_eq!(error.kind(), "eof", "cut {cut}");
        } else {
            assert_eq!(error.kind(), "eof_exception", "cut {cut}");
            assert_eq!(error.to_string(), "EOFException", "cut {cut}");
        }
    }
    let ok = decode_stream(&stream).expect("full single frame");
    assert_eq!(ok.len(), 1);
    assert_eq!(ok[0].payload, b"hello");
    assert_eq!(ok[0].stamp_us, 1000);
    let frame1_len = full_len;
    stream.extend_from_slice(&frame2);
    for cut in frame1_len..stream.len() {
        let result = decode_stream(&stream[..cut]);
        if cut == frame1_len {
            let frames = result.expect("exact first frame boundary");
            assert_eq!(frames.len(), 1);
            continue;
        }
        let error = result.expect_err("truncated second frame");
        if cut < frame1_len + FRAME_HEADER_SIZE {
            assert_eq!(error.kind(), "eof", "cut {cut}");
        } else {
            assert_eq!(error.kind(), "eof_exception", "cut {cut}");
        }
    }
    // Trailing partial length (1..3 bytes) is eof; trailing bad length is rejected.
    let mut with_tail = stream.clone();
    with_tail.extend_from_slice(&[0x01, 0x02]);
    let error = decode_stream(&with_tail).expect_err("partial trailing length");
    assert_eq!(error.kind(), "eof");
    assert_eq!(error.to_string(), "eof");
    let mut with_bad_len = stream.clone();
    with_bad_len.extend_from_slice(&0_u32.to_le_bytes());
    with_bad_len.extend_from_slice(&0_u64.to_le_bytes());
    let error = decode_stream(&with_bad_len).expect_err("bad length after frames");
    assert_eq!(error, ProtocolError::BadFrameLength(0));
}

#[test]
fn decode_stream_handles_unaligned_and_long_payloads() {
    let header = encode_header(64, 64, 60, 1, "");
    let mut stream = header.clone();
    let mut expected: Vec<(Vec<u8>, u64)> = Vec::new();
    for index in 0_u64..8 {
        let payload: Vec<u8> = (0..(index as usize * 37 + 1))
            .map(|offset| (index as u8).wrapping_mul(31).wrapping_add(offset as u8))
            .collect();
        let stamp = 0xFFFF_FFFF_0000_0000_u64.wrapping_add(index);
        stream.extend_from_slice(&encode_frame(&payload, stamp).expect("encode frame"));
        expected.push((payload, stamp));
    }
    let frames = decode_stream(&stream).expect("decode long stream");
    assert_eq!(frames.len(), expected.len());
    for (got, (payload, stamp)) in frames.iter().zip(expected.iter()) {
        assert_eq!(&got.payload, payload);
        assert_eq!(got.stamp_us, *stamp);
    }
}

#[test]
fn fuzz_random_inputs_never_panic() {
    let mut rng = Rng::new(0x1234_5678_9ABC_DEF0);
    for round in 0..1200_u32 {
        let len = rng.below(300);
        let data: Vec<u8> = (0..len).map(|_| rng.byte()).collect();
        let _ = decode_stream(&data);
        let _ = VideoHeader::decode_prefix(&data);
        let _ = VideoHeader::decode(&data);
        if len >= 12 {
            let _ = FrameHeader::decode(&data);
        }
        if len >= 9 {
            let _ = decode_touch_record(&data[..9]);
        }
        let _ = decode_touch_record(&data);
        let mut reader = UplinkReader::new((round % 3) * 60);
        let _ = reader.feed(&data, u64::from(round));
        assert!(reader.leftover().len() <= UPLINK_LINE_MAX);
        let _ = scan_hello(&data, HELLO_MAX);
        let _ = parse_hello_bytes(&data);
    }
}

#[test]
fn fuzz_structured_mutations_never_panic_and_keep_invariants() {
    let fixture = video_fixture();
    let rows = arr(&fixture, "stream_vectors");
    let seed_wire = from_hex(text(&rows[0], "wire_hex"));
    let header = encode_header(640, 480, 60, 77, "fuzz note");
    let frame = encode_frame(&[0x5A; 23], 1234).expect("frame");
    let mut rng = Rng::new(0xDEAD_BEEF_CAFE_1234);
    for round in 0..600_u32 {
        let mut data = match round % 4 {
            0 => seed_wire.clone(),
            1 => header.clone(),
            2 => {
                let mut stream = header.clone();
                stream.extend_from_slice(&frame);
                stream
            }
            _ => {
                let len = rng.below(80);
                (0..len).map(|_| rng.byte()).collect()
            }
        };
        let flips = 1 + rng.below(6);
        for _ in 0..flips {
            if data.is_empty() || rng.below(4) == 0 {
                data.push(rng.byte());
            } else {
                let index = rng.below(data.len());
                data[index] ^= 1_u8 << (rng.below(8) as u32);
            }
        }
        if rng.below(5) == 0 && !data.is_empty() {
            let cut = rng.below(data.len());
            data.truncate(cut);
        }
        let prefix = VideoHeader::decode_prefix(&data);
        let parsed = decode_stream(&data);
        if prefix.is_ok() && data.len() < HEADER_SIZE {
            panic!("round {round}: prefix decode succeeded on short input");
        }
        if let Ok(frames) = parsed {
            for decoded in &frames {
                let len = decoded.payload.len();
                assert!(
                    (1..=MAX_UNIT).contains(&len),
                    "round {round}: payload len {len}"
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Uplink parsing vectors
// ---------------------------------------------------------------------------

#[test]
fn hello_vectors_parse_and_scan() {
    let fixture = uplink_fixture();
    let rows = arr(&fixture, "hello_vectors");
    assert_eq!(rows.len(), 24);
    for row in rows {
        let id = text(row, "id");
        let expected_hz = uint(row, "expected_hz") as u32;
        let expected = if expected_hz > 0 {
            HelloParse::Hz(expected_hz)
        } else {
            HelloParse::Invalid
        };
        let line = text(row, "line");
        assert_eq!(parse_hello_line(line), expected, "{id} line");
        let raw = from_hex(text(row, "raw_hex"));
        assert_eq!(parse_hello_bytes(&raw), expected, "{id} raw");
        match scan_hello(&raw, HELLO_MAX) {
            HelloScan::Complete { parsed, buf } => {
                assert_eq!(parsed, expected, "{id} scan");
                assert_eq!(buf, raw, "{id} scan buf");
            }
            HelloScan::NeedMore(missing) => {
                assert_eq!(missing, HELLO_MAX - raw.len(), "{id} need more");
                assert!(!raw.contains(&b'\n') && raw.len() < HELLO_MAX, "{id}");
            }
        }
    }
}

#[test]
fn hello_overflow_vectors_report_overflow_and_are_ignored() {
    let fixture = uplink_fixture();
    let rows = arr(&fixture, "hello_overflow_vectors");
    assert_eq!(rows.len(), 4);
    for row in rows {
        let id = text(row, "id");
        assert_eq!(text(row, "exception"), "OverflowError", "{id}");
        let raw = from_hex(text(row, "raw_hex"));
        assert_eq!(parse_hello_bytes(&raw), HelloParse::Overflow, "{id} raw");
        assert_eq!(
            parse_hello_line(text(row, "line")),
            HelloParse::Overflow,
            "{id} line"
        );
        let mut state = UplinkState::new();
        let line = text(row, "line").trim();
        assert_eq!(
            state.handle_line(line, 5),
            UplinkEvent::Ignored,
            "{id} handle"
        );
        assert_eq!(state.client_hz, 0, "{id}");
        assert!(state.logs.is_empty(), "{id}");
    }
}

#[test]
fn portrait_line_parsing_variants() {
    assert_eq!(parse_portrait_line("DXP1 1"), PortraitParse::Upright(true));
    assert_eq!(parse_portrait_line("DXP1 0"), PortraitParse::Upright(false));
    assert_eq!(parse_portrait_line("DXP1"), PortraitParse::Upright(false));
    assert_eq!(parse_portrait_line("DXP1 -1"), PortraitParse::Upright(true));
    assert_eq!(
        parse_portrait_line("DXP1 -0.5"),
        PortraitParse::Upright(false)
    );
    assert_eq!(
        parse_portrait_line("DXP1 1.9"),
        PortraitParse::Upright(true)
    );
    assert_eq!(parse_portrait_line("DXP1 abc"), PortraitParse::Invalid);
    assert_eq!(parse_portrait_line("DXP1 nan"), PortraitParse::Invalid);
    assert_eq!(parse_portrait_line("DXP0 1"), PortraitParse::Invalid);
    assert_eq!(parse_portrait_line("DXP1 inf"), PortraitParse::Overflow);
    assert_eq!(parse_portrait_line("DXP1 -inf"), PortraitParse::Overflow);
}

#[test]
fn stats_vectors_parse() {
    let fixture = uplink_fixture();
    let rows = arr(&fixture, "stats_vectors");
    assert_eq!(rows.len(), 23);
    for row in rows {
        let id = text(row, "id");
        let line = text(row, "line");
        let has_exception = row
            .get("exception")
            .map(|value| !value.is_null())
            .unwrap_or(false);
        let expected = opt_stats(row, "expected");
        if has_exception {
            assert_eq!(text(row, "exception"), "OverflowError", "{id}");
            assert_eq!(
                parse_stats_line_detailed(line),
                StatsParse::Overflow,
                "{id}"
            );
            assert_eq!(parse_stats_line(line), None, "{id}");
            continue;
        }
        match expected {
            Some(stats) => {
                if line.starts_with("DXU1") {
                    assert_eq!(parse_stats_line(line), Some(stats), "{id}");
                    assert_eq!(
                        parse_stats_line_detailed(line),
                        StatsParse::Stats(stats),
                        "{id}"
                    );
                } else {
                    // The old raw parser slices off 4 bytes without checking the
                    // prefix; only the public wrapper enforces "DXU1".
                    assert_eq!(id, "direct-parse-wrong-prefix", "{id}");
                    assert_eq!(parse_stats_line(line), None, "{id}");
                    assert_eq!(parse_stats_line_detailed(line), StatsParse::Invalid, "{id}");
                }
                assert_eq!(parse_stats_raw(line), StatsParse::Stats(stats), "{id}");
            }
            None => {
                assert_eq!(parse_stats_line(line), None, "{id}");
                assert_eq!(parse_stats_line_detailed(line), StatsParse::Invalid, "{id}");
                assert_eq!(parse_stats_raw(line), StatsParse::Invalid, "{id}");
            }
        }
    }
    // The raw parser really ignores the prefix; only the public wrapper checks it.
    assert_eq!(
        parse_stats_raw("dxu1 1 2 3 4"),
        StatsParse::Stats(UplinkStats {
            recv_fps: 1,
            shown_fps: 2,
            kbps: 3,
            latency_ms: 4,
        })
    );
    assert_eq!(parse_stats_line("dxu1 1 2 3 4"), None);
    assert_eq!(
        parse_stats_raw("DXU1 -0.4 0 0 0"),
        StatsParse::Stats(UplinkStats {
            recv_fps: 0,
            shown_fps: 0,
            kbps: 0,
            latency_ms: 0
        })
    );
}

#[test]
fn effect_vectors_handle_line() {
    let fixture = uplink_fixture();
    let rows = arr(&fixture, "effect_vectors");
    assert_eq!(rows.len(), 32);
    let now_ms = 7_777_u64;
    for row in rows {
        let id = text(row, "id");
        let initial = &row["initial"];
        let mut state = UplinkState {
            client_hz: uint(initial, "client_hz") as u32,
            client_portrait: opt_b(initial, "client_portrait"),
            keyframe_requests: uint(initial, "keyframe_requests"),
            stats: opt_stats(initial, "stats"),
            stats_at_ms: None,
            logs: Vec::new(),
        };
        let initial_snapshot = (
            state.client_hz,
            state.client_portrait,
            state.keyframe_requests,
            state.stats,
        );
        // Decode line_hex so raw bytes (invalid UTF-8) match the old server loop.
        let mut raw = from_hex(text(row, "line_hex"));
        if raw.last() == Some(&b'\n') {
            raw.pop();
        }
        while raw.first().is_some_and(|b| b.is_ascii_whitespace()) {
            raw.remove(0);
        }
        while raw.last().is_some_and(|b| b.is_ascii_whitespace()) {
            raw.pop();
        }
        let line = String::from_utf8_lossy(&raw).into_owned();
        let event = state.handle_line(&line, now_ms);
        let keyframe_calls = u64::from(matches!(event, UplinkEvent::KeyframeRequest));
        let log_line = match &event {
            UplinkEvent::Log(text) => Some(phone_log_line(text)),
            UplinkEvent::Portrait(upright) => Some(portrait_log_line(*upright)),
            UplinkEvent::PanelHzLate(hz) => Some(hello_late_log_line(*hz)),
            UplinkEvent::Stats(_) | UplinkEvent::KeyframeRequest | UplinkEvent::Ignored => None,
        };
        let expected = row.get("expected").unwrap_or(&Value::Null);
        if expected.is_null() {
            assert_eq!(text(row, "exception"), "OverflowError", "{id}");
            assert_eq!(event, UplinkEvent::Ignored, "{id}");
            assert!(
                (
                    state.client_hz,
                    state.client_portrait,
                    state.keyframe_requests,
                    state.stats
                ) == initial_snapshot,
                "{id}: overflow line must not change state"
            );
            assert!(log_line.is_none(), "{id}");
            assert_eq!(state.stats_at_ms, None, "{id}");
            continue;
        }
        assert_eq!(state.client_hz, uint(expected, "client_hz") as u32, "{id}");
        assert_eq!(
            state.client_portrait,
            opt_b(expected, "client_portrait"),
            "{id}"
        );
        assert_eq!(
            state.keyframe_requests,
            uint(expected, "keyframe_requests"),
            "{id}"
        );
        assert_eq!(keyframe_calls, uint(expected, "keyframe_calls"), "{id}");
        assert_eq!(state.stats, opt_stats(expected, "stats"), "{id}");
        if let Some(stats) = state.stats {
            if matches!(event, UplinkEvent::Stats(_)) {
                assert_eq!(state.stats_at_ms, Some(now_ms), "{id}");
                assert_eq!(event, UplinkEvent::Stats(stats), "{id}");
            }
        } else {
            assert_eq!(state.stats_at_ms, None, "{id}");
        }
        let expected_log = row.get("log_contains").and_then(Value::as_str);
        assert_eq!(log_line.as_deref(), expected_log, "{id}");
        if let (Some(log), UplinkEvent::Log(text)) = (expected_log, &event) {
            assert_eq!(log, phone_log_line(text), "{id}");
            assert_eq!(
                state.logs.last().map(String::as_str),
                Some(text.as_str()),
                "{id}"
            );
        }
    }
}

#[test]
fn uplink_log_truncation_counts_characters() {
    let mut state = UplinkState::new();
    let long_ascii = format!("DXL1 {}", "x".repeat(250));
    let event = state.handle_line(&long_ascii, 1);
    match &event {
        UplinkEvent::Log(text) => {
            assert_eq!(text.len(), 200);
            assert!(text.chars().all(|c| c == 'x'));
        }
        other => panic!("expected Log, got {other:?}"),
    }
    assert_eq!(state.logs.len(), 1);
    let long_cjk = format!("DXL1 {}", "中".repeat(250));
    let event = state.handle_line(&long_cjk, 2);
    match &event {
        UplinkEvent::Log(text) => {
            assert_eq!(text.chars().count(), 200);
            assert_eq!(text.len(), 600);
        }
        other => panic!("expected Log, got {other:?}"),
    }
    assert_eq!(phone_log_line("hello"), "手机: hello");
    assert_eq!(portrait_log_line(true), "手机方向: 竖屏");
    assert_eq!(portrait_log_line(false), "手机方向: 横屏");
    assert_eq!(hello_log_line(120), "手机面板刷新率 120Hz");
    assert_eq!(
        hello_late_log_line(90),
        "手机面板刷新率 90Hz（握手之后才到）"
    );
    let empty = state.handle_line("", 3);
    assert_eq!(empty, UplinkEvent::Ignored);
    let ignored = state.handle_line("DXZ1 whatever", 4);
    assert_eq!(ignored, UplinkEvent::Ignored);
    assert_eq!(state.handle_line("DXL1    ", 5), UplinkEvent::Ignored);
}

#[test]
fn uplink_state_keyframe_and_stats_preservation() {
    let mut state = UplinkState::new();
    for expected in 1..=3_u64 {
        assert_eq!(
            state.handle_line("DXK1", 10 + expected),
            UplinkEvent::KeyframeRequest
        );
        assert_eq!(state.keyframe_requests, expected);
    }
    let stats = UplinkStats {
        recv_fps: 120,
        shown_fps: 121,
        kbps: 15000,
        latency_ms: 13,
    };
    assert_eq!(
        state.handle_line("DXU1 120 121 15000 13", 500),
        UplinkEvent::Stats(stats)
    );
    assert_eq!(state.stats, Some(stats));
    assert_eq!(state.stats_at_ms, Some(500));
    // Invalid stats keep the previous value and timestamp.
    assert_eq!(
        state.handle_line("DXU1 -1 0 0 0", 900),
        UplinkEvent::Ignored
    );
    assert_eq!(
        state.handle_line("DXU1 inf 0 0 0", 901),
        UplinkEvent::Ignored
    );
    assert_eq!(
        state.handle_line("DXU1 nan 0 0 0", 902),
        UplinkEvent::Ignored
    );
    assert_eq!(state.stats, Some(stats));
    assert_eq!(state.stats_at_ms, Some(500));
    // A valid later line refreshes the timestamp.
    let newer = UplinkStats {
        recv_fps: 60,
        shown_fps: 60,
        kbps: 8000,
        latency_ms: 20,
    };
    assert_eq!(
        state.handle_line("DXU1 60 60 8000 20", 1200),
        UplinkEvent::Stats(newer)
    );
    assert_eq!(state.stats_at_ms, Some(1200));
}

// ---------------------------------------------------------------------------
// Uplink reader vectors
// ---------------------------------------------------------------------------

#[test]
fn reader_timeout_schedule_and_state_constructors() {
    let reader = UplinkReader::new(0);
    assert!(reader.need_hello());
    assert_eq!(reader.read_timeout().as_millis(), 3000);
    assert_eq!(reader.state().client_hz, 0);
    let mut reader = UplinkReader::new(120);
    assert!(!reader.need_hello());
    assert_eq!(reader.read_timeout().as_millis(), 500);
    reader.on_timeout();
    assert!(!reader.need_hello());
    assert_eq!(reader.read_timeout().as_millis(), 500);
    let mut reader = UplinkReader::new(0);
    reader.on_timeout();
    assert!(!reader.need_hello());
    assert_eq!(reader.read_timeout().as_millis(), 500);
    let with_leftover = UplinkReader::with_leftover(90, b"DXK1\n");
    assert_eq!(with_leftover.leftover(), b"DXK1\n");
    assert_eq!(with_leftover.state().client_hz, 90);
    assert!(!with_leftover.need_hello());
    let empty = UplinkReader::with_leftover(0, b"");
    assert!(empty.need_hello());
    assert!(empty.leftover().is_empty());
}

#[test]
fn read_hello_vectors_scan_ladder() {
    let fixture = uplink_fixture();
    let rows = arr(&fixture, "read_hello_vectors");
    assert_eq!(rows.len(), 13);
    for row in rows {
        let id = text(row, "id");
        let chunks = arr(row, "chunks");
        let mut buf: Vec<u8> = Vec::new();
        let mut sizes: Vec<usize> = Vec::new();
        let mut cursor = 0_usize;
        let hz = loop {
            match scan_hello(&buf, HELLO_MAX) {
                HelloScan::Complete { parsed, buf: full } => {
                    assert_eq!(full, buf, "{id}");
                    break match parsed {
                        HelloParse::Hz(value) => value,
                        _ => 0,
                    };
                }
                HelloScan::NeedMore(need) => {
                    sizes.push(need);
                }
            }
            assert!(cursor < chunks.len(), "{id}: ran out of chunks");
            let chunk = &chunks[cursor];
            cursor += 1;
            match text(chunk, "kind") {
                "data" => {
                    let bytes = from_hex(text(chunk, "hex"));
                    let need = HELLO_MAX - buf.len();
                    let take = bytes.len().min(need);
                    if take == 0 {
                        break match parse_hello_bytes(&buf) {
                            HelloParse::Hz(value) => value,
                            _ => 0,
                        };
                    }
                    buf.extend_from_slice(&bytes[..take]);
                }
                "timeout" | "oserror" => break 0,
                "eof" => {
                    break match parse_hello_bytes(&buf) {
                        HelloParse::Hz(value) => value,
                        _ => 0,
                    };
                }
                other => panic!("{id}: unknown chunk kind {other}"),
            }
        };
        assert_eq!(hz, uint(row, "expected_hz") as u32, "{id} hz");
        let expected_leftover = from_hex(text(row, "expected_leftover_hex"));
        assert_eq!(buf, expected_leftover, "{id} leftover");
        let expected_sizes: Vec<usize> = arr(row, "expected_recv_sizes")
            .iter()
            .map(|value| value.as_u64().expect("recv size") as usize)
            .collect();
        assert_eq!(sizes, expected_sizes, "{id} recv sizes");
    }
}

fn run_read_uplink_case(row: &Value) -> (UplinkReader, Vec<Option<f64>>, Vec<String>, Vec<u64>) {
    let initial_hz = uint(row, "initial_client_hz") as u32;
    let state = UplinkState {
        client_hz: initial_hz,
        client_portrait: opt_b(row, "initial_portrait"),
        keyframe_requests: uint(row, "initial_keyframe_requests"),
        stats: opt_stats(row, "initial_stats"),
        stats_at_ms: None,
        logs: Vec::new(),
    };
    let leftover = from_hex(text(row, "initial_buf_hex"));
    let need_hello = flag(row, "initial_need_hello");
    let mut reader = UplinkReader::from_state(state, need_hello, &leftover);
    let mut calls: Vec<Option<f64>> = vec![Some(reader.read_timeout().as_secs_f64())];
    let mut logs: Vec<String> = Vec::new();
    let mut keyframe_events: Vec<u64> = Vec::new();
    let mut now_ms = 1000_u64;
    for chunk in arr(row, "chunks") {
        now_ms += 10;
        match text(chunk, "kind") {
            "timeout" => {
                if reader.need_hello() {
                    reader.on_timeout();
                    calls.push(Some(reader.read_timeout().as_secs_f64()));
                }
            }
            "data" => {
                let bytes = from_hex(text(chunk, "hex"));
                for event in reader.feed(&bytes, now_ms) {
                    match event {
                        UplinkEvent::Log(text) => logs.push(phone_log_line(&text)),
                        UplinkEvent::Portrait(upright) => logs.push(portrait_log_line(upright)),
                        UplinkEvent::PanelHzLate(hz) => logs.push(hello_late_log_line(hz)),
                        UplinkEvent::KeyframeRequest => keyframe_events.push(now_ms),
                        UplinkEvent::Stats(_) | UplinkEvent::Ignored => {}
                    }
                }
            }
            "eof" | "oserror" => break,
            other => panic!("{}: unknown chunk kind {other}", text(row, "id")),
        }
    }
    calls.push(None);
    (reader, calls, logs, keyframe_events)
}

#[test]
fn read_uplink_vectors_state_machine() {
    let fixture = uplink_fixture();
    let rows = arr(&fixture, "read_uplink_vectors");
    assert_eq!(rows.len(), 21);
    for row in rows {
        let id = text(row, "id");
        let (reader, calls, logs, keyframe_events) = run_read_uplink_case(row);
        let expected_calls: Vec<Option<f64>> = arr(row, "settimeout_calls")
            .iter()
            .map(|value| value.as_f64())
            .collect();
        assert_eq!(calls, expected_calls, "{id} settimeout calls");
        let expected_logs: Vec<String> = arr(row, "logs_contains")
            .iter()
            .map(|value| value.as_str().expect("log string").to_string())
            .collect();
        assert_eq!(logs, expected_logs, "{id} logs");
        let expected = row.get("expected").unwrap_or(&Value::Null);
        if expected.is_null() {
            // Overflow rows: the old thread died; the Rust reader ignores the
            // line and keeps running with the initial state.
            assert_eq!(text(row, "exception"), "OverflowError", "{id}");
            let state = reader.state();
            assert_eq!(
                state.client_hz,
                uint(row, "initial_client_hz") as u32,
                "{id}"
            );
            assert_eq!(
                state.client_portrait,
                opt_b(row, "initial_portrait"),
                "{id}"
            );
            assert_eq!(
                state.keyframe_requests,
                uint(row, "initial_keyframe_requests"),
                "{id}"
            );
            assert_eq!(state.stats, opt_stats(row, "initial_stats"), "{id}");
            assert!(keyframe_events.is_empty(), "{id}");
            continue;
        }
        let state = reader.state();
        assert_eq!(
            state.client_hz,
            uint(expected, "client_hz") as u32,
            "{id} hz"
        );
        assert_eq!(
            state.client_portrait,
            opt_b(expected, "portrait"),
            "{id} portrait"
        );
        assert_eq!(
            state.keyframe_requests,
            uint(expected, "keyframe_requests"),
            "{id} keyframes"
        );
        assert_eq!(state.stats, opt_stats(expected, "stats"), "{id} stats");
        assert_eq!(
            keyframe_events.len() as u64,
            state.keyframe_requests,
            "{id} keyframe events"
        );
    }
}

#[test]
fn reader_feed_is_inert_on_empty_chunk() {
    let mut reader = UplinkReader::with_leftover(120, b"DXP1 1\nDXK1\n");
    let events = reader.feed(&[], 50);
    assert!(events.is_empty());
    assert_eq!(reader.leftover(), b"DXP1 1\nDXK1\n");
    assert_eq!(reader.state().client_portrait, None);
    assert_eq!(reader.state().keyframe_requests, 0);
    // A non-empty chunk triggers processing of the buffered leftover first.
    let events = reader.feed(b"DXH1 120\n", 60);
    assert_eq!(
        events,
        vec![
            UplinkEvent::Portrait(true),
            UplinkEvent::KeyframeRequest,
            UplinkEvent::Ignored,
        ]
    );
    assert_eq!(reader.state().client_portrait, Some(true));
    assert_eq!(reader.state().keyframe_requests, 1);
    assert_eq!(reader.state().client_hz, 120);
    assert!(reader.leftover().is_empty());
}

#[test]
fn reader_buffer_limit_and_split_lines() {
    let mut reader = UplinkReader::new(120);
    let line = b"DXK1\n";
    let events = reader.feed(&line[..2], 1);
    assert!(events.is_empty());
    assert_eq!(reader.leftover(), b"DX");
    let events = reader.feed(&line[2..], 2);
    assert_eq!(events, vec![UplinkEvent::KeyframeRequest]);
    assert!(reader.leftover().is_empty());
    // Exactly 400 buffered bytes are kept; the 401st clears the buffer.
    let events = reader.feed(&vec![b'X'; 400], 3);
    assert!(events.is_empty());
    assert_eq!(reader.leftover().len(), 400);
    let events = reader.feed(&[b'X'; 1], 4);
    assert!(events.is_empty());
    assert!(reader.leftover().is_empty());
    // A complete long line is still processed before the limit is applied.
    let mut long_line = vec![b'Y'; 450];
    long_line.extend_from_slice(b"DXK1\n");
    let events = reader.feed(&long_line, 5);
    assert_eq!(events, vec![UplinkEvent::Ignored]);
    assert!(reader.leftover().is_empty());
    let mut terminated = b"DXL1 ok".to_vec();
    terminated.push(b'\n');
    let events = reader.feed(&terminated, 6);
    assert_eq!(events, vec![UplinkEvent::Log("ok".to_string())]);
}

#[test]
fn reader_crlf_invalid_utf8_and_multiple_lines() {
    let mut reader = UplinkReader::new(0);
    reader.on_timeout();
    let chunk = b"DXP1 1\r\nDXL1 a\xffb\nDXU1 10 20 30 40\nextra\n";
    let events = reader.feed(chunk, 100);
    assert_eq!(
        events,
        vec![
            UplinkEvent::Portrait(true),
            UplinkEvent::Log("a\u{FFFD}b".to_string()),
            UplinkEvent::Stats(UplinkStats {
                recv_fps: 10,
                shown_fps: 20,
                kbps: 30,
                latency_ms: 40,
            }),
            UplinkEvent::Ignored,
        ]
    );
    let state = reader.state();
    assert_eq!(state.client_portrait, Some(true));
    assert_eq!(state.logs, vec!["a\u{FFFD}b".to_string()]);
    assert_eq!(state.stats_at_ms, Some(100));
}

#[test]
fn phone_messages_vectors_flow() {
    let fixture = uplink_fixture();
    let rows = arr(&fixture, "phone_messages");
    assert_eq!(rows.len(), 5);
    for row in rows {
        let id = text(row, "id");
        let panel_hz = uint(row, "panel_hz") as u32;
        let portrait = uint(row, "portrait") != 0;
        let hello_sent = flag(row, "hello_sent");
        let hello = from_hex(text(row, "hello_hex"));
        let facing = from_hex(text(row, "facing_hex"));
        let before = from_hex(text(row, "before_handshake_hex"));
        let after = from_hex(text(row, "after_handshake_hex"));
        assert_eq!(before, after, "{id}");
        let mut expected_before = hello.clone();
        expected_before.extend_from_slice(&facing);
        assert_eq!(before, expected_before, "{id}");
        let hello_hz = match parse_hello_bytes(&hello) {
            HelloParse::Hz(value) => value,
            _ => 0,
        };
        assert_eq!(hello_hz, panel_hz, "{id} hello hz");
        assert_eq!(!hello.is_empty(), hello_sent, "{id} hello_sent");
        // The hello reader hands the whole buffer to the uplink thread as leftover;
        // processing starts when the next non-empty recv arrives.
        let mut reader = UplinkReader::with_leftover(panel_hz, &before);
        assert_eq!(reader.leftover(), before.as_slice(), "{id}");
        assert_eq!(reader.state().client_hz, panel_hz, "{id}");
        assert_eq!(reader.need_hello(), panel_hz == 0, "{id}");
        let events = reader.feed(b"\n", 100);
        assert_eq!(
            reader.state().client_portrait,
            Some(portrait),
            "{id} portrait (events {events:?})"
        );
        assert_eq!(reader.state().client_hz, panel_hz, "{id} hz");
        assert!(reader.leftover().is_empty(), "{id}");
    }
}

// ---------------------------------------------------------------------------
// Touch record / scroll / notice vectors
// ---------------------------------------------------------------------------

#[test]
fn touch_record_vectors_roundtrip() {
    let fixture = touch_fixture();
    let rows = arr(&fixture, "record_vectors");
    assert_eq!(rows.len(), 17);
    assert_eq!(TOUCH_RECORD_LEN, 9);
    assert_eq!([DOWN, MOVE, UP, SCROLL, RCLICK, NOTICE], [1, 2, 3, 4, 5, 6]);
    for row in rows {
        let id = text(row, "id");
        assert_eq!(uint(row, "record_size"), 9, "{id}");
        let action = uint(row, "action") as u8;
        let x = uint(row, "x") as u16;
        let y = uint(row, "y") as u16;
        let z = uint(row, "z") as u32;
        let hex = text(row, "hex");
        let wire = from_hex(hex);
        let encoded = encode_touch_record(action, x, y, z);
        assert_eq!(encoded.len(), 9, "{id}");
        assert_eq!(to_hex(&encoded), hex, "{id}");
        let record = TouchRecord::new(action, x, y, z);
        assert_eq!(record.encode(), encoded, "{id}");
        assert_eq!(TouchRecord::LEN, 9, "{id}");
        assert_eq!(record.action, action, "{id}");
        assert_eq!(record.x, x, "{id}");
        assert_eq!(record.y, y, "{id}");
        assert_eq!(record.z, z, "{id}");
        assert_eq!(decode_touch_record(&wire).expect(id), record, "{id}");
        assert_eq!(TouchRecord::decode(&wire).expect(id), record, "{id}");
        assert_eq!(wire[0], action, "{id}");
        assert_eq!(&wire[1..3], &x.to_le_bytes(), "{id}");
        assert_eq!(&wire[3..5], &y.to_le_bytes(), "{id}");
        assert_eq!(&wire[5..9], &z.to_le_bytes(), "{id}");
    }
}

#[test]
fn touch_record_decode_rejects_wrong_lengths() {
    for len in [0_usize, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 18] {
        let bytes = vec![0_u8; len];
        let error = decode_touch_record(&bytes).expect_err("bad length");
        assert_eq!(error.kind(), "invalid_input", "len {len}");
        let message = error.to_string();
        assert!(message.contains("9"), "len {len}: {message}");
        assert!(message.contains(&len.to_string()), "len {len}: {message}");
        assert!(matches!(
            TouchRecord::decode(&bytes),
            Err(ProtocolError::InvalidInput(_))
        ));
    }
}

#[test]
fn scroll_vectors_decode_and_encode() {
    let fixture = touch_fixture();
    let rows = arr(&fixture, "scroll_vectors");
    assert_eq!(rows.len(), 18);
    for row in rows {
        let id = text(row, "id");
        let dx = int(row, "dx") as i32;
        let dy = int(row, "dy") as i32;
        let int_dx = int(row, "int_dx") as i16;
        let int_dy = int(row, "int_dy") as i16;
        let z = uint(row, "z") as u32;
        let host = &row["host_decode"];
        assert_eq!(decode_scroll(z), (int_dx, int_dy), "{id} decode_scroll");
        assert_eq!(
            decode_scroll(z),
            (int(host, "dx") as i16, int(host, "dy") as i16),
            "{id} host_decode"
        );
        assert_eq!(encode_scroll(dx, dy), z, "{id} encode_scroll");
        let record = scroll_record(dx, dy);
        assert_eq!(record.action, SCROLL, "{id}");
        assert_eq!(record.x, uint(row, "x") as u16, "{id}");
        assert_eq!(record.y, uint(row, "y") as u16, "{id}");
        assert_eq!(record.z, z, "{id}");
        assert_eq!(to_hex(&record.encode()), text(row, "hex"), "{id}");
        let decoded = decode_touch_record(&from_hex(text(row, "hex"))).expect(id);
        assert_eq!(decoded.action, SCROLL, "{id}");
        assert_eq!(decoded.z, z, "{id}");
        assert_eq!(decode_scroll(decoded.z), (int_dx, int_dy), "{id}");
    }
}

#[test]
fn notice_vectors_texts_and_records() {
    let fixture = touch_fixture();
    let rows = arr(&fixture, "notice_vectors");
    assert_eq!(rows.len(), 7);
    for row in rows {
        let id = text(row, "id");
        let code = uint(row, "code") as u16;
        let wire = from_hex(text(row, "hex"));
        let record = decode_touch_record(&wire).expect(id);
        assert_eq!(record.action, NOTICE, "{id}");
        assert_eq!(record.x, code, "{id}");
        assert_eq!(u32::from(record.y), uint(row, "y") as u32, "{id}");
        assert_eq!(record.z, uint(row, "z") as u32, "{id}");
        assert_eq!(notice_text(code), text(row, "expected_text"), "{id}");
        assert_eq!(notice_text(record.x), text(row, "expected_text"), "{id}");
        let built = encode_touch_record(NOTICE, code, uint(row, "y") as u16, uint(row, "z") as u32);
        assert_eq!(to_hex(&built), text(row, "hex"), "{id}");
    }
    assert_eq!(notice_text(0), "手机发来通知 0");
    assert_eq!(notice_text(7), "手机发来通知 7");
}

// ---------------------------------------------------------------------------
// Clock model vectors
// ---------------------------------------------------------------------------

#[test]
fn clock_stale_vectors() {
    let fixture = clock_fixture();
    let rows = arr(&fixture, "stale_vectors");
    for row in rows {
        assert_eq!(
            should_skip_stale(int(row, "lat_us")),
            flag(row, "skip"),
            "{}",
            text(row, "id")
        );
    }
    assert!(!should_skip_stale(120_000));
    assert!(should_skip_stale(120_001));
}

#[test]
fn clock_sample_window_vectors() {
    let fixture = clock_fixture();
    let rows = arr(&fixture, "sample_window_vectors");
    for row in rows {
        let id = text(row, "id");
        let window = sample_window(int(row, "lat_us"));
        assert_eq!(window.sampled, flag(row, "sampled"), "{id}");
        assert_eq!(
            window.contributes_positive_min,
            flag(row, "contributes_positive_min"),
            "{id}"
        );
        assert_eq!(
            window.contributes_min_all,
            flag(row, "contributes_min_all"),
            "{id}"
        );
    }
}

#[test]
fn clock_early_fix_and_report_fix_vectors() {
    let fixture = clock_fixture();
    for row in arr(&fixture, "early_fix_vectors") {
        let got = early_fix_decision(
            flag(row, "clock_fixed"),
            int(row, "frames"),
            opt_i(row, "lat_min_all"),
        );
        assert_eq!(got, opt_i(row, "expect_fix"), "{}", text(row, "id"));
    }
    for row in arr(&fixture, "report_fix_vectors") {
        let got = report_fix_decision(opt_i(row, "lat_min_all"));
        assert_eq!(got, opt_i(row, "expect_fix"), "{}", text(row, "id"));
    }
}

#[test]
fn clock_drift_vectors() {
    let fixture = clock_fixture();
    let rows = arr(&fixture, "drift_vectors");
    assert_eq!(rows.len(), 12);
    for row in rows {
        let id = text(row, "id");
        let step = drift_step(opt_i(row, "floor_us"), opt_i(row, "lat_min_us"));
        assert_eq!(step.action.as_str(), text(row, "action"), "{id}");
        assert_eq!(step.excess_us, opt_i(row, "excess_us"), "{id}");
        assert_eq!(step.new_floor_us, opt_i(row, "new_floor_us"), "{id}");
        assert_eq!(step.skew_delta_us, int(row, "skew_delta_us"), "{id}");
    }
    assert_eq!(DriftAction::None.as_str(), "none");
    assert_eq!(DriftAction::SetFloor.as_str(), "set_floor");
    assert_eq!(DriftAction::Adjust.as_str(), "adjust");
    assert_eq!(DriftAction::ResetFloor.as_str(), "reset_floor");
}

#[test]
fn clock_pts_vectors() {
    let fixture = clock_fixture();
    let rows = arr(&fixture, "pts_vectors");
    assert!(!rows.is_empty());
    for row in rows {
        assert_eq!(
            pts_us(int(row, "frame_index"), int(row, "fps")),
            int(row, "pts_us"),
            "{}",
            text(row, "id")
        );
    }
    assert_eq!(pts_us(0, 0), 0);
    assert_eq!(pts_us(1, 0), 1_000_000);
    assert_eq!(pts_us(1, 60), 16_666);
    assert_eq!(pts_us(-1, 60), -16_667);
    assert_eq!(pts_us(1, -5), 1_000_000);
}

#[test]
fn clock_java_round_edges() {
    assert_eq!(java_round(0.0), 0);
    assert_eq!(java_round(0.5), 1);
    assert_eq!(java_round(-0.5), 0);
    assert_eq!(java_round(0.4999), 0);
    assert_eq!(java_round(2.5), 3);
    assert_eq!(java_round(-2.5), -2);
    assert_eq!(java_round(2.4999), 2);
    assert_eq!(java_round(f64::NAN), 0);
    assert_eq!(java_round(f64::INFINITY), 1_i64 << 62);
    assert_eq!(java_round(f64::NEG_INFINITY), -(1_i64 << 62));
}

#[test]
fn clock_percentile_vectors() {
    let fixture = clock_fixture();
    let rows = arr(&fixture, "percentile_vectors");
    assert_eq!(rows.len(), 12);
    for row in rows {
        let id = text(row, "id");
        let values: Vec<i64> = arr(row, "values_us")
            .iter()
            .map(|value| value.as_i64().expect("latency value"))
            .collect();
        let got = percentile_ms(&values, int(row, "p"), int(row, "shown_latency_us"));
        let expected = row["expected_ms"].as_f64().expect("expected_ms");
        assert!(
            (got - expected).abs() < 1e-9,
            "{id}: got {got}, want {expected}"
        );
    }
    let many: Vec<i64> = (0..300).map(|value| value * 1000).collect();
    let got = percentile_ms(&many, 50, -1);
    assert!(
        (got - 128.0).abs() < 1e-9,
        "window capped at 256: got {got}"
    );
}

#[test]
fn clock_shown_latency_vectors() {
    let fixture = clock_fixture();
    let rows = arr(&fixture, "shown_latency_vectors");
    assert_eq!(rows.len(), 12);
    for row in rows {
        let id = text(row, "id");
        let got = shown_latency(
            int(row, "host_stamp_us"),
            int(row, "recv_us"),
            int(row, "now_us"),
        );
        if flag(row, "ignored") {
            assert!(got.is_none(), "{id}: expected None");
            continue;
        }
        let value = got.unwrap_or_else(|| panic!("{id}: expected Some"));
        assert_eq!(value.shown_us, int(row, "shown_us"), "{id}");
        assert_eq!(value.net_us, int(row, "net_us"), "{id}");
        assert_eq!(value.decode_us, int(row, "decode_us"), "{id}");
        assert_eq!(value.add_to_window, flag(row, "add_to_window"), "{id}");
    }
}

#[test]
fn clock_dxu1_vectors() {
    let fixture = clock_fixture();
    let rows = arr(&fixture, "dxu1_vectors");
    assert_eq!(rows.len(), 8);
    for row in rows {
        let line = dxu1_line(
            int(row, "frames"),
            int(row, "bytes"),
            int(row, "secs_ms"),
            int(row, "shown_delta"),
            row["decoder_latency_p50_ms"]
                .as_f64()
                .expect("decoder_latency_p50_ms"),
            int(row, "lat_sum"),
            int(row, "lat_count"),
        );
        assert_eq!(line, text(row, "expected"), "{}", text(row, "id"));
    }
}

// ---------------------------------------------------------------------------
// StreamClockModel behavior
// ---------------------------------------------------------------------------

#[test]
fn stream_clock_model_observe_and_counters() {
    let mut model = StreamClockModel::new();
    assert_eq!(model.skew(), 0.0);
    assert!(!model.clock_fixed());
    assert_eq!(model.frames(), 0);
    assert_eq!(model.bytes(), 0);
    assert_eq!(model.lat_sum(), 0);
    assert_eq!(model.lat_count(), 0);
    assert_eq!(model.lat_min(), None);
    assert_eq!(model.lat_min_all(), None);
    assert_eq!(model.lat_floor_us(), None);
    assert_eq!(model.last_report_ms(), 0);

    model.observe(-1_000_001);
    assert_eq!(model.frames(), 1);
    assert_eq!(model.lat_count(), 0);
    assert_eq!(model.lat_sum(), 0);
    assert_eq!(model.lat_min(), None);
    assert_eq!(model.lat_min_all(), None);

    model.observe_frame(-3001, 100);
    assert_eq!(model.frames(), 2);
    assert_eq!(model.bytes(), 100);
    assert_eq!(model.lat_count(), 1);
    assert_eq!(model.lat_sum(), 0);
    assert_eq!(model.lat_min(), None);
    assert_eq!(model.lat_min_all(), Some(-3001));

    model.observe_frame(500, 200);
    assert_eq!(model.frames(), 3);
    assert_eq!(model.bytes(), 300);
    assert_eq!(model.lat_count(), 2);
    assert_eq!(model.lat_sum(), 500);
    assert_eq!(model.lat_min(), Some(500));
    assert_eq!(model.lat_min_all(), Some(-3001));

    model.observe_frame(0, 50);
    assert_eq!(model.frames(), 4);
    assert_eq!(model.bytes(), 350);
    assert_eq!(model.lat_count(), 3);
    assert_eq!(model.lat_sum(), 500);
    assert_eq!(model.lat_min(), Some(500));
    assert_eq!(model.lat_min_all(), Some(-3001));

    model.add_bytes(25);
    assert_eq!(model.bytes(), 375);
    model.observe_frame(5_000_000, 10);
    assert_eq!(model.frames(), 5);
    assert_eq!(model.bytes(), 385);
    assert_eq!(model.lat_count(), 3);
    assert_eq!(model.lat_min_all(), Some(-3001));
}

#[test]
fn stream_clock_model_early_fix_resets_everything() {
    let mut model = StreamClockModel::new();
    for frame in 0..9_u32 {
        model.observe(-5000);
        assert_eq!(model.maybe_early_fix(), None, "frame {frame}");
    }
    assert_eq!(model.frames(), 9);
    assert_eq!(model.lat_min_all(), Some(-5000));
    assert!(!model.clock_fixed());
    model.observe_frame(-5000, 1000);
    assert_eq!(model.frames(), 10);
    assert_eq!(model.bytes(), 1000);
    assert_eq!(model.maybe_early_fix(), Some(-5000));
    assert_eq!(model.skew(), -5000.0);
    assert!(model.clock_fixed());
    assert_eq!(model.frames(), 0);
    assert_eq!(model.bytes(), 0);
    assert_eq!(model.lat_count(), 0);
    assert_eq!(model.lat_sum(), 0);
    assert_eq!(model.lat_min(), None);
    assert_eq!(model.lat_min_all(), None);
    assert_eq!(model.lat_floor_us(), None);
    assert_eq!(model.last_report_ms(), 0);
    // Once fixed, no further early fix fires even after 10 more bad frames.
    for _ in 0..10 {
        model.observe(-900_000);
        assert_eq!(model.maybe_early_fix(), None);
    }
    assert_eq!(model.skew(), -5000.0);
    assert!(model.clock_fixed());
    assert_eq!(model.frames(), 10);
    assert_eq!(model.lat_min_all(), Some(-900_000));
    assert_eq!(model.lat_min(), None);
    assert_eq!(model.lat_count(), 10);
    assert_eq!(model.lat_sum(), 0);
}

#[test]
fn stream_clock_model_report_drift_sequence() {
    let mut model = StreamClockModel::new();
    assert_eq!(model.report(1999), ReportOutcome::TooSoon);
    assert_eq!(model.last_report_ms(), 0);
    model.observe_frame(500, 100);
    assert_eq!(
        model.report(2000),
        ReportOutcome::Report {
            excess_us: None,
            drift_action: DriftAction::SetFloor,
            secs_ms: 2000,
            skew_delta_us: 0,
        }
    );
    assert_eq!(model.lat_floor_us(), Some(500));
    assert_eq!(model.last_report_ms(), 2000);
    assert_eq!(model.skew(), 0.0);
    assert!(!model.clock_fixed());
    assert_eq!(model.frames(), 0);
    assert_eq!(model.bytes(), 0);
    assert_eq!(model.lat_count(), 0);
    assert_eq!(model.lat_sum(), 0);
    assert_eq!(model.lat_min(), None);
    // A normal report keeps lat_min_all.
    assert_eq!(model.lat_min_all(), Some(500));

    model.observe(561);
    assert_eq!(
        model.report(4000),
        ReportOutcome::Report {
            excess_us: Some(61),
            drift_action: DriftAction::Adjust,
            secs_ms: 2000,
            skew_delta_us: 61,
        }
    );
    assert_eq!(model.skew(), 61.0);
    assert_eq!(model.lat_floor_us(), Some(500));
    assert_eq!(model.last_report_ms(), 4000);

    model.observe(2100);
    assert_eq!(
        model.report(6500),
        ReportOutcome::Report {
            excess_us: Some(1600),
            drift_action: DriftAction::ResetFloor,
            secs_ms: 2500,
            skew_delta_us: 0,
        }
    );
    assert_eq!(model.lat_floor_us(), Some(2100));
    assert_eq!(model.skew(), 61.0);
    assert_eq!(model.report(8499), ReportOutcome::TooSoon);
    assert_eq!(
        model.report(8500),
        ReportOutcome::Report {
            excess_us: None,
            drift_action: DriftAction::None,
            secs_ms: 2000,
            skew_delta_us: 0,
        }
    );
    assert_eq!(model.lat_floor_us(), Some(2100));
    assert_eq!(model.skew(), 61.0);
    assert_eq!(model.last_report_ms(), 8500);
}

#[test]
fn stream_clock_model_report_clock_fix_resets_all() {
    let mut model = StreamClockModel::new();
    model.observe_frame(-5000, 250);
    assert_eq!(
        model.report(2000),
        ReportOutcome::ClockFix { fixed_us: -5000 }
    );
    assert_eq!(model.skew(), -5000.0);
    assert!(model.clock_fixed());
    assert_eq!(model.last_report_ms(), 2000);
    assert_eq!(model.lat_min_all(), None);
    assert_eq!(model.lat_floor_us(), None);
    assert_eq!(model.frames(), 0);
    assert_eq!(model.bytes(), 0);
    assert_eq!(model.lat_count(), 0);
    assert_eq!(model.lat_sum(), 0);
    assert_eq!(model.lat_min(), None);
    // After the fix the clock is fixed: later negative minima no longer fix,
    // and the first drift window simply sets the floor.
    model.observe(400);
    assert_eq!(model.report(3999), ReportOutcome::TooSoon);
    assert_eq!(
        model.report(4000),
        ReportOutcome::Report {
            excess_us: None,
            drift_action: DriftAction::SetFloor,
            secs_ms: 2000,
            skew_delta_us: 0,
        }
    );
    assert_eq!(model.lat_floor_us(), Some(400));
    assert_eq!(model.skew(), -5000.0);
    assert!(model.clock_fixed());
    // Negative minima in a later window are ignored in favor of drift only.
    model.observe(-800);
    assert_eq!(
        model.report(6000),
        ReportOutcome::Report {
            excess_us: None,
            drift_action: DriftAction::None,
            secs_ms: 2000,
            skew_delta_us: 0,
        }
    );
    assert_eq!(model.lat_floor_us(), Some(400));
    assert_eq!(model.skew(), -5000.0);
    assert_eq!(model.lat_min_all(), Some(-800));
}

#[test]
fn stream_clock_model_with_skew_and_default() {
    let model = StreamClockModel::with_skew(-120.5);
    assert_eq!(model.skew(), -120.5);
    assert!(!model.clock_fixed());
    assert_eq!(model.frames(), 0);
    assert_eq!(model.bytes(), 0);
    assert_eq!(model.last_report_ms(), 0);
    assert_eq!(StreamClockModel::default(), StreamClockModel::new());
    assert_eq!(StreamClockModel::new(), StreamClockModel::new());
}
