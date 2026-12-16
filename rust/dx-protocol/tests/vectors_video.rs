//! Golden vector tests for the DXS3/DXS2 handshake, frame headers and streams.
//!
//! Every vector class of `tests/fixtures/protocol/video.json` is exercised:
//! 21 DXS3 headers, 3 DXS2 headers, 12 frame headers, 5 complete streams, 16
//! bad streams and 13 codec notes. The fixture is the single source of truth;
//! the tests compare exact wire bytes and exact error texts with the phone
//! (`StreamClient`) and Python reference model.

use std::fs;
use std::path::Path;

use dx_core::serde_json::Value;
use dx_protocol::error::ProtocolError;
use dx_protocol::frame::{
    decode_stream, encode_frame, encode_frame_header, validate_frame_length, DecodedFrame,
    FrameHeader,
};
use dx_protocol::video::{
    codec_from_note, encode_header, encode_header_dxs2, Codec, HeaderMagic, VideoHeader,
};
use dx_protocol::{
    FRAME_HEADER_SIZE, HEADER_SIZE, HOST_PORT, MAGIC_DXS2, MAGIC_DXS3, MAX_UNIT, NOTE_MAX,
};

fn load_video_json() -> Value {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/protocol/video.json");
    let text = fs::read_to_string(&path)
        .unwrap_or_else(|err| panic!("failed to read {}: {err}", path.display()));
    dx_core::serde_json::from_str(&text)
        .unwrap_or_else(|err| panic!("failed to parse {}: {err}", path.display()))
}

fn s<'a>(value: &'a Value, key: &str) -> &'a str {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("field {key} missing or not a string in {value}"))
}

fn boolv(value: &Value, key: &str) -> bool {
    value
        .get(key)
        .and_then(Value::as_bool)
        .unwrap_or_else(|| panic!("field {key} missing or not a bool in {value}"))
}

fn u64v(value: &Value, key: &str) -> u64 {
    value
        .get(key)
        .and_then(Value::as_u64)
        .unwrap_or_else(|| panic!("field {key} missing or not a u64 in {value}"))
}

fn i64v(value: &Value, key: &str) -> i64 {
    value
        .get(key)
        .and_then(Value::as_i64)
        .unwrap_or_else(|| panic!("field {key} missing or not an i64 in {value}"))
}

fn u32v(value: &Value, key: &str) -> u32 {
    let raw = u64v(value, key);
    u32::try_from(raw).unwrap_or_else(|_| panic!("field {key}={raw} does not fit u32 in {value}"))
}

fn usizev(value: &Value, key: &str) -> usize {
    let raw = u64v(value, key);
    usize::try_from(raw).unwrap_or_else(|_| panic!("field {key}={raw} does not fit usize"))
}

fn arr<'a>(value: &'a Value, key: &str) -> &'a Vec<Value> {
    value
        .get(key)
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("field {key} missing or not an array in {value}"))
}

fn hex_to_bytes(hex: &str) -> Vec<u8> {
    assert!(hex.len() % 2 == 0, "odd-length hex string: {hex}");
    (0..hex.len())
        .step_by(2)
        .map(|i| {
            u8::from_str_radix(&hex[i..i + 2], 16)
                .unwrap_or_else(|_| panic!("invalid hex string: {hex}"))
        })
        .collect()
}

fn bytes_to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

fn codec_from_str(value: &str) -> Codec {
    match value {
        "h264" => Codec::H264,
        "hevc" => Codec::Hevc,
        other => panic!("unknown codec name in fixture: {other}"),
    }
}

#[test]
fn fixture_constants_match_protocol_constants() {
    let fixture = load_video_json();
    let constants = fixture.get("constants").expect("constants object");
    assert_eq!(s(constants, "magic"), "DXS3");
    assert_eq!(s(constants, "dxs2_magic"), "DXS2");
    assert_eq!(MAGIC_DXS3, b"DXS3");
    assert_eq!(MAGIC_DXS2, b"DXS2");
    assert_eq!(u64v(constants, "host_port"), u64::from(HOST_PORT));
    assert_eq!(usizev(constants, "header_fixed_size"), HEADER_SIZE);
    assert_eq!(usizev(constants, "note_max_bytes"), NOTE_MAX);
    assert_eq!(usizev(constants, "frame_header_size"), FRAME_HEADER_SIZE);
    assert_eq!(usizev(constants, "max_unit"), MAX_UNIT);
    assert_eq!(s(constants, "header_fmt"), "<4sIIIQ");
    assert_eq!(s(constants, "note_len_fmt"), "<B");
    assert_eq!(s(constants, "frame_header_fmt"), "<IQ");
    assert_eq!(s(constants, "hello_magic"), dx_protocol::HELLO_MAGIC);
    assert_eq!(s(constants, "up_magic"), dx_protocol::UPLINK_MAGIC);
    assert_eq!(s(constants, "event_magic"), dx_protocol::EVENT_MAGIC);
    assert_eq!(s(constants, "keyframe_magic"), dx_protocol::KEYFRAME_MAGIC);
    assert_eq!(s(constants, "portrait_magic"), dx_protocol::PORTRAIT_MAGIC);
    assert_eq!(usizev(constants, "hello_max"), dx_protocol::HELLO_MAX);
    assert_eq!(
        usizev(constants, "uplink_line_max"),
        dx_protocol::UPLINK_LINE_MAX
    );
    // Every vector class is present with the frozen population.
    assert_eq!(arr(&fixture, "header_vectors").len(), 21);
    assert_eq!(arr(&fixture, "dxs2_vectors").len(), 3);
    assert_eq!(arr(&fixture, "frame_header_vectors").len(), 12);
    assert_eq!(arr(&fixture, "stream_vectors").len(), 5);
    assert_eq!(arr(&fixture, "bad_stream_vectors").len(), 16);
    assert_eq!(arr(&fixture, "codec_vectors").len(), 13);
}

#[test]
fn header_vectors_encode_decode_and_phone_view() {
    let fixture = load_video_json();
    let vectors = arr(&fixture, "header_vectors");
    assert_eq!(vectors.len(), 21);
    let mut saw_replacement = false;
    let mut saw_hevc = false;
    let mut saw_truncated = false;
    for v in vectors {
        let id = s(v, "id");
        let width = u32v(v, "width");
        let height = u32v(v, "height");
        let fps = u32v(v, "fps");
        let host_now_us = u64v(v, "host_now_us");
        let note = s(v, "note");
        let note_len = usizev(v, "note_len");
        let header_len = usizev(v, "header_len");
        let wire = hex_to_bytes(s(v, "header_hex"));
        let note_bytes = hex_to_bytes(s(v, "note_bytes_hex"));
        let phone = v
            .get("phone")
            .unwrap_or_else(|| panic!("{id}: missing phone"));
        assert_eq!(bytes_to_hex(&wire), s(v, "header_hex"), "{id}");
        assert_eq!(wire.len(), header_len, "{id}");
        assert_eq!(header_len, HEADER_SIZE + 1 + note_len, "{id}");
        assert_eq!(note_len, note.len().min(NOTE_MAX), "{id}");
        assert_eq!(note_bytes.len(), note_len, "{id}");
        assert_eq!(note_bytes.as_slice(), &note.as_bytes()[..note_len], "{id}");
        if note.len() > NOTE_MAX {
            saw_truncated = true;
        }
        // Host encoding: constructor, method and free function agree with the golden bytes.
        let header = VideoHeader::new(width, height, fps, host_now_us, note);
        assert_eq!(header.magic, HeaderMagic::Dxs3, "{id}");
        assert_eq!(header.width, width, "{id}");
        assert_eq!(header.height, height, "{id}");
        assert_eq!(header.fps, fps, "{id}");
        assert_eq!(header.host_now_us, host_now_us, "{id}");
        assert_eq!(header.note, note, "{id}");
        assert_eq!(header.encode(), wire, "{id}");
        assert_eq!(
            encode_header(width, height, fps, host_now_us, note),
            wire,
            "{id}"
        );
        assert_eq!(
            VideoHeader::encode_header(width, height, fps, host_now_us, note),
            wire,
            "{id}"
        );
        assert_eq!(&wire[..4], &b"DXS3"[..], "{id}");
        assert_eq!(&wire[..4], &HeaderMagic::Dxs3.as_bytes()[..], "{id}");
        assert_eq!(usize::from(wire[HEADER_SIZE]), note_len, "{id}");
        assert_eq!(&wire[HEADER_SIZE + 1..], note_bytes.as_slice(), "{id}");
        let magic_bytes: [u8; 4] = [wire[0], wire[1], wire[2], wire[3]];
        assert_eq!(
            HeaderMagic::from_bytes(&magic_bytes),
            Some(HeaderMagic::Dxs3)
        );
        // Phone decoding through decode_prefix (header + consumed byte count).
        let (decoded, consumed) = VideoHeader::decode_prefix(&wire)
            .unwrap_or_else(|err| panic!("{id}: decode_prefix failed: {err}"));
        assert_eq!(consumed, header_len, "{id}");
        assert_eq!(decoded.magic, HeaderMagic::Dxs3, "{id}");
        assert_eq!(decoded.width, width, "{id}");
        assert_eq!(decoded.height, height, "{id}");
        assert_eq!(decoded.fps, fps, "{id}");
        assert_eq!(decoded.host_now_us, host_now_us, "{id}");
        // Phone view: fields and byte-exact note, replacement and codec agree.
        assert_eq!(s(phone, "magic"), "DXS3", "{id}");
        assert_eq!(u32v(phone, "width"), decoded.width, "{id}");
        assert_eq!(u32v(phone, "height"), decoded.height, "{id}");
        assert_eq!(u32v(phone, "fps"), decoded.fps, "{id}");
        assert_eq!(u64v(phone, "host_now_us"), decoded.host_now_us, "{id}");
        assert_eq!(
            i64v(phone, "host_now_us_signed"),
            decoded.host_now_us as i64,
            "{id}"
        );
        assert_eq!(usizev(phone, "note_len"), note_len, "{id}");
        assert_eq!(s(phone, "note_hex"), bytes_to_hex(&note_bytes), "{id}");
        assert_eq!(s(phone, "note"), decoded.note, "{id}");
        let has_replacement = decoded.note.contains('\u{FFFD}');
        assert_eq!(
            boolv(phone, "note_has_utf8_replacement"),
            has_replacement,
            "{id}"
        );
        if has_replacement {
            saw_replacement = true;
        }
        let expected_codec = codec_from_str(s(phone, "codec"));
        assert_eq!(decoded.codec(), expected_codec, "{id}");
        assert_eq!(codec_from_note(&decoded.note), expected_codec, "{id}");
        assert_eq!(decoded.codec().as_str(), s(phone, "codec"), "{id}");
        if expected_codec == Codec::Hevc {
            saw_hevc = true;
        }
        // decode() is the exact-length form of decode_prefix().
        assert_eq!(VideoHeader::decode(&wire), Ok(decoded.clone()), "{id}");
        let mut with_trailing = wire.clone();
        with_trailing.push(0);
        assert!(
            matches!(
                VideoHeader::decode(&with_trailing),
                Err(ProtocolError::InvalidInput(_))
            ),
            "{id}: decode must reject trailing bytes"
        );
        let (prefix_decoded, prefix_consumed) = VideoHeader::decode_prefix(&with_trailing)
            .unwrap_or_else(|err| panic!("{id}: decode_prefix with trailing byte: {err}"));
        assert_eq!(prefix_consumed, wire.len(), "{id}");
        assert_eq!(prefix_decoded, decoded, "{id}");
        // Cutting one byte from the end truncates the note (or the note length byte).
        let cut = &wire[..wire.len() - 1];
        let cut_err = VideoHeader::decode_prefix(cut)
            .expect_err(&format!("{id}: truncated header must fail"));
        if note_len == 0 {
            assert_eq!(cut.len(), HEADER_SIZE, "{id}");
            assert_eq!(cut_err.to_string(), "eof", "{id}");
            assert_eq!(cut_err.kind(), "eof", "{id}");
        } else {
            assert_eq!(cut_err, ProtocolError::EofException, "{id}");
            assert_eq!(cut_err.to_string(), "EOFException", "{id}");
        }
    }
    // The fixture must really contain the UTF-8 split, truncation and HEVC cases.
    assert!(saw_replacement, "missing UTF-8 replacement vector");
    assert!(saw_hevc, "missing HEVC note vector");
    assert!(saw_truncated, "missing >255-byte note vector");
}

#[test]
fn dxs2_vectors_encode_decode_and_phone_view() {
    let fixture = load_video_json();
    let vectors = arr(&fixture, "dxs2_vectors");
    assert_eq!(vectors.len(), 3);
    for v in vectors {
        let id = s(v, "id");
        let width = u32v(v, "width");
        let height = u32v(v, "height");
        let fps = u32v(v, "fps");
        let host_now_us = u64v(v, "host_now_us");
        let wire = hex_to_bytes(s(v, "wire_hex"));
        let wire_len = usizev(v, "wire_len");
        let phone = v
            .get("phone")
            .unwrap_or_else(|| panic!("{id}: missing phone"));
        assert_eq!(wire.len(), wire_len, "{id}");
        assert_eq!(wire_len, HEADER_SIZE, "{id}");
        let header = VideoHeader::dxs2(width, height, fps, host_now_us);
        assert_eq!(header.magic, HeaderMagic::Dxs2, "{id}");
        assert_eq!(header.note, "", "{id}");
        assert_eq!(header.encode(), wire, "{id}");
        assert_eq!(
            encode_header_dxs2(width, height, fps, host_now_us),
            wire,
            "{id}"
        );
        assert_eq!(
            VideoHeader::encode_header_dxs2(width, height, fps, host_now_us),
            wire,
            "{id}"
        );
        assert_eq!(&wire[..4], &b"DXS2"[..], "{id}");
        assert_eq!(&wire[..4], &HeaderMagic::Dxs2.as_bytes()[..], "{id}");
        let magic_bytes: [u8; 4] = [wire[0], wire[1], wire[2], wire[3]];
        assert_eq!(
            HeaderMagic::from_bytes(&magic_bytes),
            Some(HeaderMagic::Dxs2)
        );
        // DXS2 never writes a note, even if one is present on a header value.
        let mut with_note = VideoHeader::dxs2(width, height, fps, host_now_us);
        with_note.note = "HEVC".to_string();
        assert_eq!(with_note.encode(), wire, "{id}");
        let (decoded, consumed) = VideoHeader::decode_prefix(&wire)
            .unwrap_or_else(|err| panic!("{id}: decode_prefix failed: {err}"));
        assert_eq!(consumed, HEADER_SIZE, "{id}");
        assert_eq!(decoded, header, "{id}");
        assert_eq!(VideoHeader::decode(&wire), Ok(header.clone()), "{id}");
        assert_eq!(decoded.width, width, "{id}");
        assert_eq!(decoded.height, height, "{id}");
        assert_eq!(decoded.fps, fps, "{id}");
        assert_eq!(decoded.host_now_us, host_now_us, "{id}");
        assert_eq!(s(phone, "magic"), "DXS2", "{id}");
        assert_eq!(u32v(phone, "width"), width, "{id}");
        assert_eq!(u32v(phone, "height"), height, "{id}");
        assert_eq!(u32v(phone, "fps"), fps, "{id}");
        assert_eq!(u64v(phone, "host_now_us"), host_now_us, "{id}");
        assert_eq!(
            i64v(phone, "host_now_us_signed"),
            host_now_us as i64,
            "{id}"
        );
        assert_eq!(s(phone, "note"), "", "{id}");
        assert_eq!(usizev(phone, "note_len"), 0, "{id}");
        assert_eq!(decoded.note, "", "{id}");
        assert_eq!(decoded.codec(), Codec::H264, "{id}");
        assert_eq!(decoded.codec(), codec_from_str(s(phone, "codec")), "{id}");
        // A DXS2 header followed by bytes treats them as frames, not as a note.
        let mut with_extra = wire.clone();
        with_extra.extend_from_slice(&[0x01, 0x00, 0x00, 0x00, 0, 0, 0, 0, 0, 0, 0, 0, 0xaa]);
        let (header_with_extra, extra_consumed) = VideoHeader::decode_prefix(&with_extra)
            .unwrap_or_else(|err| panic!("{id}: decode_prefix with frame: {err}"));
        assert_eq!(extra_consumed, HEADER_SIZE, "{id}");
        assert_eq!(header_with_extra, header, "{id}");
    }
}

#[test]
fn frame_header_vectors_match_host_and_phone() {
    let fixture = load_video_json();
    let vectors = arr(&fixture, "frame_header_vectors");
    assert_eq!(vectors.len(), 12);
    for v in vectors {
        let id = s(v, "id");
        let length_u64 = u64v(v, "length");
        let length = u32::try_from(length_u64)
            .unwrap_or_else(|_| panic!("{id}: length {length_u64} does not fit u32"));
        let stamp_us = u64v(v, "stamp_us");
        let wire = hex_to_bytes(s(v, "header_hex"));
        assert_eq!(wire.len(), FRAME_HEADER_SIZE, "{id}");
        assert_eq!(s(v, "host_encode"), "ok", "{id}");
        // Host encoding always packs the raw u32 length and u64 stamp unchanged.
        let expected_wire = encode_frame_header(length, stamp_us);
        assert_eq!(expected_wire.to_vec(), wire, "{id}");
        assert_eq!(
            FrameHeader::new(length, stamp_us).encode(),
            expected_wire,
            "{id}"
        );
        let phone = v
            .get("phone")
            .unwrap_or_else(|| panic!("{id}: missing phone"));
        let length_signed = i64::from(length as i32);
        assert_eq!(i64v(phone, "length_signed"), length_signed, "{id}");
        assert_eq!(i64v(phone, "stamp_signed"), stamp_us as i64, "{id}");
        let accepted = boolv(phone, "accepted");
        let consumed_prefix = usizev(phone, "consumed_prefix_bytes");
        let validate_result = validate_frame_length(length_signed);
        if accepted {
            assert_eq!(consumed_prefix, FRAME_HEADER_SIZE, "{id}");
            assert_eq!(
                FrameHeader::decode(&wire),
                Ok(FrameHeader::new(length, stamp_us)),
                "{id}"
            );
            assert_eq!(validate_result, Ok(length), "{id}");
            // Missing stamp bytes after a valid length: eof (custom read error).
            let short_err = FrameHeader::decode(&wire[..4]).expect_err(&format!(
                "{id}: 4-byte prefix must not complete a frame header"
            ));
            assert_eq!(short_err.to_string(), "eof", "{id}");
            assert_eq!(short_err.kind(), "eof", "{id}");
            let short_err = FrameHeader::decode(&wire[..FRAME_HEADER_SIZE - 1]).expect_err(
                &format!("{id}: 11-byte prefix must not complete a frame header"),
            );
            assert_eq!(short_err.to_string(), "eof", "{id}");
        } else {
            assert_eq!(consumed_prefix, 4, "{id}");
            let expected_error = s(phone, "error");
            let err = match FrameHeader::decode(&wire) {
                Ok(header) => panic!("{id}: expected rejection, got {header:?}"),
                Err(err) => err,
            };
            assert_eq!(err, ProtocolError::BadFrameLength(length_signed), "{id}");
            assert_eq!(err.to_string(), expected_error, "{id}");
            assert_eq!(err.kind(), "bad_frame_length", "{id}");
            assert_eq!(
                validate_result,
                Err(ProtocolError::BadFrameLength(length_signed)),
                "{id}"
            );
            // The length alone (no stamp bytes) is rejected before reading the stamp.
            let err4 = match FrameHeader::decode(&wire[..4]) {
                Ok(header) => panic!("{id}: 4-byte prefix must be rejected, got {header:?}"),
                Err(err) => err,
            };
            assert_eq!(err4, err, "{id}");
        }
    }
}

#[test]
fn stream_vectors_decode_and_rebuild_wire() {
    let fixture = load_video_json();
    let vectors = arr(&fixture, "stream_vectors");
    assert_eq!(vectors.len(), 5);
    for v in vectors {
        let id = s(v, "id");
        let wire = hex_to_bytes(s(v, "wire_hex"));
        let wire_len = usizev(v, "wire_len");
        assert_eq!(wire.len(), wire_len, "{id}");
        let phone = v
            .get("phone")
            .unwrap_or_else(|| panic!("{id}: missing phone"));
        let frames_json = arr(phone, "frames");
        assert!(!frames_json.is_empty(), "{id}");
        let (header, header_len) = VideoHeader::decode_prefix(&wire)
            .unwrap_or_else(|err| panic!("{id}: header decode failed: {err}"));
        assert_eq!(s(phone, "magic"), header.magic.to_string(), "{id}");
        assert_eq!(u32v(phone, "width"), header.width, "{id}");
        assert_eq!(u32v(phone, "height"), header.height, "{id}");
        assert_eq!(u32v(phone, "fps"), header.fps, "{id}");
        assert_eq!(u64v(phone, "host_now_us"), header.host_now_us, "{id}");
        assert_eq!(
            i64v(phone, "host_now_us_signed"),
            header.host_now_us as i64,
            "{id}"
        );
        assert_eq!(s(phone, "note"), header.note, "{id}");
        assert_eq!(s(phone, "codec"), header.codec().as_str(), "{id}");
        assert_eq!(
            header.encode(),
            wire[..header_len].to_vec(),
            "{id}: re-encoded header must match wire prefix"
        );
        let rebuilt_header = match header.magic {
            HeaderMagic::Dxs3 => VideoHeader::new(
                header.width,
                header.height,
                header.fps,
                header.host_now_us,
                &header.note,
            ),
            HeaderMagic::Dxs2 => {
                VideoHeader::dxs2(header.width, header.height, header.fps, header.host_now_us)
            }
        };
        assert_eq!(rebuilt_header, header, "{id}");
        let frames =
            decode_stream(&wire).unwrap_or_else(|err| panic!("{id}: decode_stream failed: {err}"));
        assert_eq!(frames.len(), frames_json.len(), "{id}");
        let mut bytes_counted = 0_usize;
        for (index, (frame, expected)) in frames.iter().zip(frames_json.iter()).enumerate() {
            assert_eq!(usizev(expected, "index"), index, "{id}[{index}]");
            let payload = hex_to_bytes(s(expected, "payload_hex"));
            let length = usizev(expected, "length");
            let stamp_us = u64v(expected, "stamp_us");
            assert_eq!(payload.len(), length, "{id}[{index}]");
            assert_eq!(frame.payload, payload, "{id}[{index}]");
            assert_eq!(frame.stamp_us, stamp_us, "{id}[{index}]");
            assert_eq!(
                i64v(expected, "stamp_signed"),
                frame.stamp_us as i64,
                "{id}[{index}]"
            );
            bytes_counted += length + FRAME_HEADER_SIZE;
            let frame_wire = encode_frame(&frame.payload, frame.stamp_us)
                .unwrap_or_else(|err| panic!("{id}[{index}]: encode_frame failed: {err}"));
            assert_eq!(
                FrameHeader::decode(&frame_wire),
                Ok(FrameHeader::new(
                    u32::try_from(length).unwrap_or(u32::MAX),
                    stamp_us
                )),
                "{id}[{index}]"
            );
        }
        assert_eq!(usizev(phone, "bytes_counted"), bytes_counted, "{id}");
        assert_eq!(wire_len - header_len, bytes_counted, "{id}");
        // Rebuilding from header + encode_frame reproduces the exact golden wire.
        let mut rebuilt = header.encode();
        for frame in &frames {
            let frame_wire = encode_frame(&frame.payload, frame.stamp_us)
                .unwrap_or_else(|err| panic!("{id}: encode_frame failed: {err}"));
            rebuilt.extend_from_slice(&frame_wire);
        }
        assert_eq!(rebuilt, wire, "{id}");
        // A stream has frames after the handshake, so exact header decode rejects it.
        assert!(
            matches!(
                VideoHeader::decode(&wire),
                Err(ProtocolError::InvalidInput(_))
            ),
            "{id}: decode must reject frames after the handshake"
        );
        // Truncating the last payload byte is the Java EOFException.
        let truncated = &wire[..wire.len() - 1];
        let err =
            decode_stream(truncated).expect_err(&format!("{id}: truncated payload must fail"));
        assert_eq!(err, ProtocolError::EofException, "{id}");
        assert_eq!(err.to_string(), "EOFException", "{id}");
    }
}

#[test]
fn bad_stream_vectors_match_reference_errors() {
    let fixture = load_video_json();
    let vectors = arr(&fixture, "bad_stream_vectors");
    assert_eq!(vectors.len(), 16);
    for v in vectors {
        let id = s(v, "id");
        let wire = hex_to_bytes(s(v, "wire_hex"));
        let expected_error = s(v, "error");
        let expected_kind = s(v, "error_kind");
        let err = match decode_stream(&wire) {
            Ok(frames) => panic!("{id}: expected {expected_error:?}, decoded {frames:?}"),
            Err(err) => err,
        };
        // Display and kind must match the vector verbatim.
        assert_eq!(err.to_string(), expected_error, "{id}");
        assert_eq!(err.kind(), expected_kind, "{id}");
        match expected_kind {
            "eof" => {
                assert!(
                    matches!(err, ProtocolError::Eof | ProtocolError::Truncated { .. }),
                    "{id}: expected eof-family error, got {err:?}"
                );
                assert!(err.is_eof(), "{id}");
            }
            "eof_exception" => {
                assert_eq!(err, ProtocolError::EofException, "{id}");
                assert!(err.is_eof(), "{id}");
            }
            "bad_handshake" => match &err {
                ProtocolError::BadHandshake { detail } => {
                    assert_eq!(format!("bad handshake {detail}"), expected_error, "{id}");
                    assert!(!err.is_eof(), "{id}");
                }
                other => panic!("{id}: expected BadHandshake, got {other:?}"),
            },
            "bad_frame_length" => match &err {
                ProtocolError::BadFrameLength(len) => {
                    assert_eq!(format!("bad frame length {len}"), expected_error, "{id}");
                    assert!(!err.is_eof(), "{id}");
                }
                other => panic!("{id}: expected BadFrameLength, got {other:?}"),
            },
            other => panic!("{id}: unknown fixture error_kind {other}"),
        }
        // Per-vector structural checks, one arm per vector id.
        match id {
            "empty-stream" => {
                assert!(wire.is_empty(), "{id}");
                assert!(matches!(
                    VideoHeader::decode_prefix(&wire),
                    Err(ProtocolError::Eof)
                ));
                assert!(matches!(
                    FrameHeader::decode(&wire),
                    Err(ProtocolError::Eof)
                ));
            }
            "short-magic-2" => {
                assert_eq!(wire.len(), 2, "{id}");
                let prefix_err = VideoHeader::decode_prefix(&wire)
                    .expect_err(&format!("{id}: short magic must fail"));
                assert_eq!(prefix_err.to_string(), "eof", "{id}");
                assert_eq!(prefix_err.kind(), "eof", "{id}");
            }
            "short-magic-3" => {
                assert_eq!(wire.len(), 3, "{id}");
                let prefix_err = VideoHeader::decode_prefix(&wire)
                    .expect_err(&format!("{id}: short magic must fail"));
                assert_eq!(prefix_err.to_string(), "eof", "{id}");
                assert_eq!(prefix_err.kind(), "eof", "{id}");
            }
            "magic-dxs1" | "magic-dxs4" | "magic-lowercase" | "magic-dxs0" => {
                assert!(wire.len() >= 4, "{id}");
                let magic_bytes: [u8; 4] = [wire[0], wire[1], wire[2], wire[3]];
                assert_eq!(HeaderMagic::from_bytes(&magic_bytes), None, "{id}");
                let prefix_err = VideoHeader::decode_prefix(&wire)
                    .expect_err(&format!("{id}: bad magic must fail"));
                assert_eq!(prefix_err, err, "{id}");
                let expected_magic = s(v, "wire_hex");
                let detail: String = magic_bytes.iter().map(|&b| char::from(b)).collect();
                assert_eq!(
                    expected_error,
                    format!("bad handshake {detail}"),
                    "{id}: {expected_magic}"
                );
            }
            "short-header-23" => {
                assert!(wire.len() < HEADER_SIZE, "{id}");
                let prefix_err = VideoHeader::decode_prefix(&wire)
                    .expect_err(&format!("{id}: short header must fail"));
                assert_eq!(prefix_err.to_string(), "eof", "{id}");
                assert_eq!(prefix_err.kind(), "eof", "{id}");
            }
            "dxs3-no-note-length" => {
                assert_eq!(wire.len(), HEADER_SIZE, "{id}");
                let prefix_err = VideoHeader::decode_prefix(&wire)
                    .expect_err(&format!("{id}: missing note length must fail"));
                assert_eq!(prefix_err.to_string(), "eof", "{id}");
                assert_eq!(prefix_err.kind(), "eof", "{id}");
            }
            "truncated-note" => {
                let prefix_err = VideoHeader::decode_prefix(&wire)
                    .expect_err(&format!("{id}: truncated note must fail"));
                assert_eq!(prefix_err, ProtocolError::EofException, "{id}");
                assert_eq!(prefix_err.to_string(), "EOFException", "{id}");
            }
            "truncated-frame-stamp" => {
                let (_, header_len) = VideoHeader::decode_prefix(&wire)
                    .unwrap_or_else(|err| panic!("{id}: header should be valid: {err}"));
                let frame_wire = &wire[header_len..];
                assert!(frame_wire.len() < FRAME_HEADER_SIZE, "{id}");
                let frame_err = FrameHeader::decode(frame_wire)
                    .expect_err(&format!("{id}: short stamp must fail"));
                assert_eq!(frame_err.to_string(), "eof", "{id}");
                assert_eq!(frame_err.kind(), "eof", "{id}");
            }
            "truncated-frame-payload" => {
                let (_, header_len) = VideoHeader::decode_prefix(&wire)
                    .unwrap_or_else(|err| panic!("{id}: header should be valid: {err}"));
                let frame_wire = &wire[header_len..];
                let frame_header = FrameHeader::decode(frame_wire)
                    .unwrap_or_else(|err| panic!("{id}: frame header should be valid: {err}"));
                assert_eq!(frame_header.len, 10, "{id}");
                assert_eq!(frame_header.stamp_us, 5, "{id}");
                assert_eq!(frame_wire.len(), FRAME_HEADER_SIZE + 4, "{id}");
                assert_eq!(err, ProtocolError::EofException, "{id}");
            }
            "bad-len-zero" | "bad-len-too-big" | "bad-len-neg1" | "bad-len-min-int32" => {
                let (_, header_len) = VideoHeader::decode_prefix(&wire)
                    .unwrap_or_else(|err| panic!("{id}: header should be valid: {err}"));
                let frame_wire = &wire[header_len..];
                assert_eq!(
                    frame_wire.len(),
                    4,
                    "{id}: length must be rejected before reading the stamp"
                );
                let frame_err = FrameHeader::decode(frame_wire)
                    .expect_err(&format!("{id}: invalid frame length must fail"));
                assert_eq!(frame_err, err, "{id}");
                assert_eq!(frame_err.to_string(), expected_error, "{id}");
                assert_eq!(frame_err.kind(), "bad_frame_length", "{id}");
            }
            other => panic!("unhandled bad_stream vector id {other}"),
        }
    }
}

#[test]
fn codec_vectors_match_note_rule() {
    let fixture = load_video_json();
    let vectors = arr(&fixture, "codec_vectors");
    assert_eq!(vectors.len(), 13);
    for v in vectors {
        let id = s(v, "id");
        let note = s(v, "note");
        let codec_name = s(v, "codec");
        let expected = codec_from_str(codec_name);
        assert_eq!(Codec::from_note(note), expected, "{id}");
        assert_eq!(codec_from_note(note), expected, "{id}");
        assert_eq!(expected.as_str(), codec_name, "{id}");
        assert_eq!(expected.to_string(), codec_name, "{id}");
        assert_eq!(VideoHeader::new(1, 1, 1, 0, note).codec(), expected, "{id}");
    }
}

#[test]
fn encode_frame_and_validate_frame_length() {
    assert_eq!(validate_frame_length(1), Ok(1));
    assert_eq!(validate_frame_length(12), Ok(12));
    let max_unit = i64::try_from(MAX_UNIT).unwrap_or(i64::MAX);
    assert_eq!(
        validate_frame_length(max_unit),
        Ok(u32::try_from(MAX_UNIT).unwrap_or(u32::MAX))
    );
    for bad in [
        0_i64,
        -1,
        -2,
        i64::from(i32::MIN),
        i64::from(i32::MAX),
        max_unit + 1,
        i64::MAX,
        i64::MIN,
    ] {
        let err = validate_frame_length(bad).expect_err(&format!("length {bad} must fail"));
        assert_eq!(err, ProtocolError::BadFrameLength(bad));
        assert_eq!(err.to_string(), format!("bad frame length {bad}"));
        assert_eq!(err.kind(), "bad_frame_length");
    }
    // Send path rejects empty and oversized payloads.
    let err = encode_frame(&[], 7).expect_err("empty payload must fail");
    assert_eq!(err, ProtocolError::BadFrameLength(0));
    let oversized = vec![0_u8; MAX_UNIT + 1];
    let err = encode_frame(&oversized, 7).expect_err("oversized payload must fail");
    assert_eq!(err, ProtocolError::BadFrameLength(max_unit + 1));
    // A valid payload round-trips through encode_frame and decode_stream.
    let payload = [0_u8, 0, 0, 1, 0x65, 0xaa];
    let stamp_us = 123_456_789_u64;
    let frame_wire = encode_frame(&payload, stamp_us).expect("valid frame");
    assert_eq!(frame_wire.len(), FRAME_HEADER_SIZE + payload.len());
    let header = encode_header(1920, 1080, 60, 1_000_000, "NVENC HEVC VBR Q20");
    let mut stream = header.clone();
    stream.extend_from_slice(&frame_wire);
    let frames = decode_stream(&stream).expect("stream with one valid frame");
    assert_eq!(
        frames,
        vec![DecodedFrame {
            payload: payload.to_vec(),
            stamp_us,
        }]
    );
    let (decoded_header, consumed) = VideoHeader::decode_prefix(&stream).expect("header");
    assert_eq!(consumed, header.len());
    assert_eq!(decoded_header.codec(), Codec::Hevc);
    // Boundary payload: exactly MAX_UNIT bytes is accepted by the send path.
    let big = vec![0_u8; MAX_UNIT];
    let big_wire = encode_frame(&big, 1).expect("MAX_UNIT payload is valid");
    assert_eq!(big_wire.len(), MAX_UNIT + FRAME_HEADER_SIZE);
    assert_eq!(
        FrameHeader::decode(&big_wire),
        Ok(FrameHeader::new(
            u32::try_from(MAX_UNIT).unwrap_or(u32::MAX),
            1
        ))
    );
    // encode_frame_header packs any u32 unchanged, even invalid lengths.
    let raw = encode_frame_header(u32::MAX, 0);
    assert_eq!(raw.len(), FRAME_HEADER_SIZE);
    assert_eq!(
        FrameHeader::decode(&raw).expect_err("u32::MAX is signed -1"),
        ProtocolError::BadFrameLength(-1)
    );
    // Headers with zero frames and short trailing fragments are eof.
    let empty_dxs3 = encode_header(1, 1, 1, 0, "");
    let err = decode_stream(&empty_dxs3).expect_err("header with zero frames");
    assert_eq!(err, ProtocolError::Eof);
    assert_eq!(err.to_string(), "eof");
    let empty_dxs2 = encode_header_dxs2(1, 1, 1, 0);
    let err = decode_stream(&empty_dxs2).expect_err("DXS2 header with zero frames");
    assert_eq!(err, ProtocolError::Eof);
    let mut short_fragment = empty_dxs3.clone();
    short_fragment.extend_from_slice(&[0x01, 0x00, 0x00]);
    let err = decode_stream(&short_fragment).expect_err("3-byte frame length");
    assert_eq!(err.to_string(), "eof");
    assert_eq!(err.kind(), "eof");
    // FrameHeader::decode ignores bytes after the 12-byte header.
    let frame_header = FrameHeader::new(1024, 123);
    let mut extended_header = frame_header.encode().to_vec();
    extended_header.extend_from_slice(b"payload");
    assert_eq!(FrameHeader::decode(&extended_header), Ok(frame_header));
    assert_eq!(
        FrameHeader::decode(&[]).expect_err("empty"),
        ProtocolError::Eof
    );
    assert_eq!(
        FrameHeader::decode(&frame_header.encode()[..1])
            .expect_err("short length")
            .to_string(),
        "eof"
    );
}

#[test]
fn protocol_error_magic_and_codec_edge_cases() {
    let cases: [(ProtocolError, &str, &str, bool); 6] = [
        (
            ProtocolError::BadHandshake {
                detail: "DXS1".to_string(),
            },
            "bad handshake DXS1",
            "bad_handshake",
            false,
        ),
        (
            ProtocolError::Truncated {
                needed: 24,
                got: 10,
            },
            "eof",
            "eof",
            true,
        ),
        (
            ProtocolError::BadFrameLength(-1),
            "bad frame length -1",
            "bad_frame_length",
            false,
        ),
        (ProtocolError::Eof, "eof", "eof", true),
        (
            ProtocolError::EofException,
            "EOFException",
            "eof_exception",
            true,
        ),
        (
            ProtocolError::InvalidInput("bad input".to_string()),
            "bad input",
            "invalid_input",
            false,
        ),
    ];
    for (err, display, kind, is_eof) in cases {
        assert_eq!(err.to_string(), display);
        assert_eq!(err.kind(), kind);
        assert_eq!(err.is_eof(), is_eof);
        assert_eq!(err.clone(), err);
        let as_std: &dyn std::error::Error = &err;
        assert_eq!(as_std.to_string(), display);
    }
    assert_eq!(HeaderMagic::from_bytes(b"DXS3"), Some(HeaderMagic::Dxs3));
    assert_eq!(HeaderMagic::from_bytes(b"DXS2"), Some(HeaderMagic::Dxs2));
    let bad_magics: [&[u8; 4]; 6] = [
        b"DXS1",
        b"DXS4",
        b"dxs3",
        b"DXS0",
        b"\0\0\0\0",
        &[0x80, 0xff, b'a', 0],
    ];
    for bad in bad_magics {
        assert_eq!(HeaderMagic::from_bytes(bad), None, "{bad:?}");
    }
    assert_eq!(HeaderMagic::Dxs3.as_bytes(), b"DXS3");
    assert_eq!(HeaderMagic::Dxs2.as_bytes(), b"DXS2");
    assert_eq!(HeaderMagic::Dxs3.to_string(), "DXS3");
    assert_eq!(HeaderMagic::Dxs2.to_string(), "DXS2");
    assert_eq!(Codec::H264.as_str(), "h264");
    assert_eq!(Codec::Hevc.as_str(), "hevc");
    // Bad magic is decoded as latin-1, not UTF-8 replacement.
    let non_ascii_magic = [0x80_u8, 0xff, b'a', 0x00];
    let err =
        VideoHeader::decode_prefix(&non_ascii_magic).expect_err("non-ASCII magic is not DXS2/DXS3");
    let detail: String = non_ascii_magic.iter().map(|&b| char::from(b)).collect();
    assert_eq!(
        err,
        ProtocolError::BadHandshake {
            detail: detail.clone(),
        }
    );
    assert_eq!(err.to_string(), format!("bad handshake {detail}"));
}
