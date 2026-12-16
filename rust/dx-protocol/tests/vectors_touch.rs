//! Golden-vector tests for `dx_protocol::touch`, driven by
//! `tests/fixtures/protocol/touch.json` (DroidExtend 2.4.9 protocol freeze).
//!
//! Covers all ten vector classes (record, scroll, notice, coordinate,
//! desktop_mapping, injector_scroll, stream, input_queue, input_queue_pack,
//! phone_emission) plus the touch constants.

use dx_core::serde_json::Value;
use dx_protocol::touch::{
    abs_coords, clamp_scroll_component, clamp_ticks, decode_scroll, decode_touch_record,
    encode_scroll, encode_touch_record, notice_text, screen_point, scroll_record, touch_to_abs,
    InputQueue, ScreenRect, ScrollInjector, StreamChunk, TouchProcessor, TouchRecord, TouchSink,
    WheelKind, WheelStep, APP_GONE, CLICK_SLOP_TICKS, CONNECT_TIMEOUT_MS, DOUBLE_CLICK_FALLBACK_S,
    DOUBLE_CLICK_SLOP, DOWN, INPUT_PORT, MAX_COORD, MAX_EVENTS, MOVE, MOVE_INTERVAL_MS, NOTICE,
    RCLICK, RECV_SIZE, RECV_TIMEOUT_S, SCREEN_OFF, SCREEN_ON, SCROLL, SCROLL_ACCUM_THRESHOLD,
    STUCK_AFTER_S, TOUCH_DISCONNECTED_LOG, TOUCH_RECORD_FMT, TOUCH_RECORD_LEN, UP,
    WATCHDOG_PERIOD_S, WHEEL_DELTA,
};

fn load_fixture() -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/protocol/touch.json"
    );
    let raw = std::fs::read_to_string(path).expect("read touch.json fixture");
    dx_core::serde_json::from_str(&raw).expect("parse touch.json fixture")
}

fn field<'a>(v: &'a Value, key: &str) -> &'a Value {
    v.get(key)
        .unwrap_or_else(|| panic!("missing field {key:?} in {v}"))
}

fn id_of(v: &Value) -> &str {
    str_field(v, "id")
}

fn str_field<'a>(v: &'a Value, key: &str) -> &'a str {
    field(v, key)
        .as_str()
        .unwrap_or_else(|| panic!("field {key:?} is not a string in {v}"))
}

fn u64_field(v: &Value, key: &str) -> u64 {
    field(v, key)
        .as_u64()
        .unwrap_or_else(|| panic!("field {key:?} is not u64 in {v}"))
}

fn i64_field(v: &Value, key: &str) -> i64 {
    field(v, key)
        .as_i64()
        .unwrap_or_else(|| panic!("field {key:?} is not i64 in {v}"))
}

fn f64_field(v: &Value, key: &str) -> f64 {
    field(v, key)
        .as_f64()
        .unwrap_or_else(|| panic!("field {key:?} is not f64 in {v}"))
}

fn i64_value(v: &Value) -> i64 {
    v.as_i64()
        .unwrap_or_else(|| panic!("expected integer value, got {v}"))
}

fn hex_nibble(byte: u8) -> u8 {
    match byte {
        b'0'..=b'9' => byte - b'0',
        b'a'..=b'f' => byte - b'a' + 10,
        b'A'..=b'F' => byte - b'A' + 10,
        _ => panic!("invalid hex digit {}", char::from(byte)),
    }
}

fn from_hex(text: &str) -> Vec<u8> {
    assert!(text.len() % 2 == 0, "odd-length hex string: {text}");
    let bytes = text.as_bytes();
    (0..bytes.len())
        .step_by(2)
        .map(|i| (hex_nibble(bytes[i]) << 4) | hex_nibble(bytes[i + 1]))
        .collect()
}

fn hex_string(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(char::from(DIGITS[usize::from(b >> 4)]));
        out.push(char::from(DIGITS[usize::from(b & 0x0F)]));
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Call {
    Down(u16, u16),
    Move(u16, u16),
    Up(u16, u16),
    Right(u16, u16),
    Scroll(i16, i16),
    Release(String),
}

#[derive(Debug, Default)]
struct RecordingSink {
    calls: Vec<Call>,
    down_flag: bool,
    released_with: Option<String>,
}

impl TouchSink for RecordingSink {
    fn down(&mut self, x: u16, y: u16) {
        self.calls.push(Call::Down(x, y));
        self.down_flag = true;
    }

    fn move_to(&mut self, x: u16, y: u16) {
        self.calls.push(Call::Move(x, y));
    }

    fn up(&mut self, x: u16, y: u16) {
        self.calls.push(Call::Up(x, y));
        self.down_flag = false;
    }

    fn right_click(&mut self, x: u16, y: u16) {
        self.calls.push(Call::Right(x, y));
    }

    fn scroll(&mut self, dx: i16, dy: i16) {
        self.calls.push(Call::Scroll(dx, dy));
    }

    fn release(&mut self, why: &str) -> bool {
        self.released_with = Some(why.to_string());
        if !self.down_flag {
            return false;
        }
        self.down_flag = false;
        self.calls.push(Call::Release(why.to_string()));
        true
    }
}

fn call_from_json(item: &Value) -> Call {
    let arr = item
        .as_array()
        .unwrap_or_else(|| panic!("call is not an array: {item}"));
    let name = arr
        .first()
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("call name missing: {item}"));
    if name == "release" {
        let why = arr
            .get(1)
            .and_then(Value::as_str)
            .unwrap_or_else(|| panic!("release reason missing: {item}"));
        return Call::Release(why.to_string());
    }
    let a = arr
        .get(1)
        .map(i64_value)
        .unwrap_or_else(|| panic!("call arg missing: {item}"));
    let b = arr
        .get(2)
        .map(i64_value)
        .unwrap_or_else(|| panic!("call arg missing: {item}"));
    match name {
        "down" => Call::Down(a as u16, b as u16),
        "move" => Call::Move(a as u16, b as u16),
        "up" => Call::Up(a as u16, b as u16),
        "right" => Call::Right(a as u16, b as u16),
        "scroll" => Call::Scroll(a as i16, b as i16),
        other => panic!("unknown call {other:?}: {item}"),
    }
}

fn rect_from(v: &Value) -> ScreenRect {
    ScreenRect::new(
        i64_field(v, "left") as i32,
        i64_field(v, "top") as i32,
        i64_field(v, "width") as i32,
        i64_field(v, "height") as i32,
    )
}

#[test]
fn touch_constants_match_fixture() {
    let fixture = load_fixture();
    let c = field(&fixture, "constants");
    assert_eq!(u64::from(INPUT_PORT), u64_field(c, "input_port"));
    assert_eq!(INPUT_PORT, 27184);
    assert_eq!(TOUCH_RECORD_FMT, str_field(c, "record_fmt"));
    assert_eq!(TOUCH_RECORD_LEN, u64_field(c, "record_size") as usize);
    assert_eq!(TOUCH_RECORD_LEN, 9);

    let actions = field(c, "actions");
    assert_eq!(u64::from(DOWN), u64_field(actions, "DOWN"));
    assert_eq!(u64::from(MOVE), u64_field(actions, "MOVE"));
    assert_eq!(u64::from(UP), u64_field(actions, "UP"));
    assert_eq!(u64::from(SCROLL), u64_field(actions, "SCROLL"));
    assert_eq!(u64::from(RCLICK), u64_field(actions, "RCLICK"));
    assert_eq!(u64::from(NOTICE), u64_field(actions, "NOTICE"));

    let codes = field(c, "notice_codes");
    assert_eq!(u64::from(SCREEN_OFF), u64_field(codes, "SCREEN_OFF"));
    assert_eq!(u64::from(SCREEN_ON), u64_field(codes, "SCREEN_ON"));
    assert_eq!(u64::from(APP_GONE), u64_field(codes, "APP_GONE"));

    let texts = field(c, "notice_text")
        .as_object()
        .unwrap_or_else(|| panic!("notice_text is not an object"));
    for (key, value) in texts {
        let code: u16 = key
            .parse()
            .unwrap_or_else(|_| panic!("bad notice code {key}"));
        let expected = value
            .as_str()
            .unwrap_or_else(|| panic!("notice text is not a string: {value}"));
        assert_eq!(notice_text(code), expected, "notice_text({code})");
    }

    assert_eq!(u64::from(MAX_COORD), u64_field(c, "max_coord"));
    assert_eq!(i64::from(WHEEL_DELTA), i64_field(c, "wheel_delta"));
    assert_eq!(WHEEL_DELTA, 120);
    assert_eq!(
        SCROLL_ACCUM_THRESHOLD,
        f64_field(c, "scroll_accum_threshold")
    );
    assert_eq!(STUCK_AFTER_S, f64_field(c, "stuck_after_s"));
    assert_eq!(DOUBLE_CLICK_SLOP, f64_field(c, "double_click_slop"));
    assert!((CLICK_SLOP_TICKS - f64_field(c, "click_slop_ticks")).abs() < 1e-9);
    assert_eq!(
        DOUBLE_CLICK_FALLBACK_S,
        f64_field(c, "double_click_fallback_s")
    );
    assert_eq!(MOVE_INTERVAL_MS, i64_field(c, "move_interval_ms"));
    assert_eq!(MAX_EVENTS, u64_field(c, "max_events") as usize);
    assert_eq!(WATCHDOG_PERIOD_S, f64_field(c, "watchdog_period_s"));
    assert_eq!(RECV_SIZE, u64_field(c, "recv_size") as usize);
    assert_eq!(RECV_TIMEOUT_S, f64_field(c, "recv_timeout_s"));
    assert_eq!(
        u64::from(CONNECT_TIMEOUT_MS),
        u64_field(c, "connect_timeout_ms")
    );
}

#[test]
fn record_vectors_golden_encode_decode() {
    let fixture = load_fixture();
    let vectors = field(&fixture, "record_vectors")
        .as_array()
        .expect("record_vectors array");
    assert_eq!(vectors.len(), 17);
    for v in vectors {
        let id = id_of(v);
        let action = u64_field(v, "action") as u8;
        let x = u64_field(v, "x") as u16;
        let y = u64_field(v, "y") as u16;
        let z = u64_field(v, "z") as u32;
        let wire = from_hex(str_field(v, "hex"));
        assert_eq!(wire.len(), TOUCH_RECORD_LEN, "vector {id}: wire length");
        assert_eq!(
            u64_field(v, "record_size") as usize,
            TOUCH_RECORD_LEN,
            "vector {id}: record_size"
        );
        let record = TouchRecord::new(action, x, y, z);
        assert_eq!(
            hex_string(&record.encode()),
            str_field(v, "hex"),
            "vector {id}: TouchRecord::encode"
        );
        assert_eq!(
            encode_touch_record(action, x, y, z).as_slice(),
            wire.as_slice(),
            "vector {id}: encode_touch_record"
        );
        let decoded = TouchRecord::decode(&wire)
            .unwrap_or_else(|e| panic!("vector {id}: TouchRecord::decode failed: {e}"));
        assert_eq!(decoded, record, "vector {id}: TouchRecord::decode");
        let decoded = decode_touch_record(&wire)
            .unwrap_or_else(|e| panic!("vector {id}: decode_touch_record failed: {e}"));
        assert_eq!(decoded, record, "vector {id}: decode_touch_record");
    }
}

#[test]
fn record_decode_rejects_wrong_length() {
    for len in [0usize, 1, 8, 10, 18] {
        let bytes = vec![0u8; len];
        assert!(
            TouchRecord::decode(&bytes).is_err(),
            "TouchRecord::decode must reject {len} bytes"
        );
        assert!(
            decode_touch_record(&bytes).is_err(),
            "decode_touch_record must reject {len} bytes"
        );
    }
}

#[test]
fn record_wire_types_reject_out_of_range_values() {
    assert!(u8::try_from(256i64).is_err());
    assert!(u8::try_from(-1i64).is_err());
    assert!(u16::try_from(65536i64).is_err());
    assert!(u16::try_from(-1i64).is_err());
    assert!(u32::try_from(1i64 << 32).is_err());
    assert!(u32::try_from(-1i64).is_err());
}

#[test]
fn scroll_vectors_clamp_encode_decode_roundtrip() {
    let fixture = load_fixture();
    let vectors = field(&fixture, "scroll_vectors")
        .as_array()
        .expect("scroll_vectors array");
    assert_eq!(vectors.len(), 18);
    for v in vectors {
        let id = id_of(v);
        let dx = i64_field(v, "dx");
        let dy = i64_field(v, "dy");
        let int_dx = i64_field(v, "int_dx");
        let int_dy = i64_field(v, "int_dy");
        let dx32 = i32::try_from(dx).unwrap_or_else(|_| panic!("vector {id}: dx out of i32"));
        let dy32 = i32::try_from(dy).unwrap_or_else(|_| panic!("vector {id}: dy out of i32"));
        assert_eq!(
            i64::from(clamp_scroll_component(dx32)),
            int_dx,
            "vector {id}: clamp dx"
        );
        assert_eq!(
            i64::from(clamp_scroll_component(dy32)),
            int_dy,
            "vector {id}: clamp dy"
        );
        let z = u64_field(v, "z") as u32;
        assert_eq!(encode_scroll(dx32, dy32), z, "vector {id}: encode_scroll z");
        let record = scroll_record(dx32, dy32);
        assert_eq!(
            record,
            TouchRecord::new(SCROLL, 0, 0, z),
            "vector {id}: scroll_record"
        );
        let wire = record.encode();
        assert_eq!(
            hex_string(&wire),
            str_field(v, "hex"),
            "vector {id}: wire hex"
        );
        let decoded = decode_touch_record(&wire)
            .unwrap_or_else(|e| panic!("vector {id}: decode failed: {e}"));
        assert_eq!(
            (decoded.action, decoded.x, decoded.y, decoded.z),
            (SCROLL, 0, 0, z),
            "vector {id}: decoded fields"
        );
        let (ddx, ddy) = decode_scroll(z);
        let host = field(v, "host_decode");
        assert_eq!(
            (i64::from(ddx), i64::from(ddy)),
            (i64_field(host, "dx"), i64_field(host, "dy")),
            "vector {id}: host decode"
        );
        assert_eq!(
            (i64::from(ddx), i64::from(ddy)),
            (int_dx, int_dy),
            "vector {id}: host decode equals clamped ints"
        );

        let mut sink = RecordingSink::default();
        let mut proc = TouchProcessor::new();
        proc.apply_record(decoded, 0, &mut sink);
        assert_eq!(
            sink.calls,
            vec![Call::Scroll(int_dx as i16, int_dy as i16)],
            "vector {id}: scroll applied to sink"
        );
    }
}

#[test]
fn scroll_sign_roundtrip_exhaustive_edges() {
    let edges: [i32; 15] = [
        -32768, -32767, -256, -129, -121, -120, -1, 0, 1, 120, 240, 255, 256, 32766, 32767,
    ];
    for &dx in &edges {
        for &dy in &edges {
            let z = encode_scroll(dx, dy);
            assert_eq!(decode_scroll(z), (dx as i16, dy as i16), "dx={dx} dy={dy}");
            let wire = scroll_record(dx, dy).encode();
            let mut sink = RecordingSink::default();
            let mut proc = TouchProcessor::new();
            let rec = TouchRecord::decode(&wire).expect("decode scroll wire");
            proc.apply_record(rec, 0, &mut sink);
            assert_eq!(
                sink.calls,
                vec![Call::Scroll(dx as i16, dy as i16)],
                "dx={dx} dy={dy}"
            );
        }
    }
}

#[test]
fn scroll_research_example_hex() {
    // dx=-120, dy=240 -> z=0x00F0FF88, LE bytes 88 ff f0 00 after action/x/y.
    let wire = encode_touch_record(SCROLL, 0, 0, 0x00F0_FF88);
    assert_eq!(wire.as_slice(), from_hex("040000000088fff000").as_slice());
    assert_eq!(hex_string(&wire), "040000000088fff000");
    assert_eq!(decode_scroll(0x00F0_FF88), (-120, 240));
}

#[test]
fn notice_vectors_text_callback_and_log() {
    let fixture = load_fixture();
    let vectors = field(&fixture, "notice_vectors")
        .as_array()
        .expect("notice_vectors array");
    assert_eq!(vectors.len(), 7);
    for v in vectors {
        let id = id_of(v);
        let code = u64_field(v, "code") as u16;
        let x = u64_field(v, "x") as u16;
        let y = u64_field(v, "y") as u16;
        let z = u64_field(v, "z") as u32;
        let wire = from_hex(str_field(v, "hex"));
        assert_eq!(
            wire.as_slice(),
            encode_touch_record(NOTICE, x, y, z).as_slice(),
            "vector {id}: encode"
        );
        let rec = decode_touch_record(&wire)
            .unwrap_or_else(|e| panic!("vector {id}: decode failed: {e}"));
        assert_eq!(
            rec,
            TouchRecord::new(NOTICE, x, y, z),
            "vector {id}: decode"
        );
        assert_eq!(x, code, "vector {id}: notice code lives in x");
        let expected = str_field(v, "expected_text");
        assert_eq!(notice_text(code), expected, "vector {id}: notice_text");

        let mut sink = RecordingSink::default();
        let mut proc = TouchProcessor::new();
        proc.apply_record(rec, 0, &mut sink);
        assert!(sink.calls.is_empty(), "vector {id}: notice must not inject");
        assert_eq!(proc.logs().len(), 1, "vector {id}: log count");
        assert_eq!(proc.logs()[0], expected, "vector {id}: log text");
        assert_eq!(proc.notices().len(), 1, "vector {id}: notice count");
        assert_eq!(
            proc.notices()[0],
            (code, expected.to_string()),
            "vector {id}: notice callback pair"
        );
        assert_eq!(proc.stats().notices, 1, "vector {id}: notices stat");
        assert_eq!(proc.stats().events, 1, "vector {id}: events stat");
    }
}

#[test]
fn notice_callback_panic_is_swallowed() {
    let mut sink = RecordingSink::default();
    let mut proc = TouchProcessor::new();
    proc.set_notice_hook(Box::new(|_code, _msg| panic!("callback exploded")));
    proc.apply_record(TouchRecord::new(NOTICE, SCREEN_OFF, 0, 0), 0, &mut sink);
    assert_eq!(proc.stats().notices, 1);
    assert_eq!(proc.logs().len(), 1);
    assert_eq!(proc.logs()[0], notice_text(SCREEN_OFF));
    assert!(sink.calls.is_empty());
}

#[test]
fn coordinate_vectors_java_rounding_and_clamp() {
    let fixture = load_fixture();
    let vectors = field(&fixture, "coordinate_vectors")
        .as_array()
        .expect("coordinate_vectors array");
    assert_eq!(vectors.len(), 18);
    for v in vectors {
        let id = id_of(v);
        let input = field(v, "input");
        let value = match str_field(input, "kind") {
            "number" => field(input, "value")
                .as_f64()
                .unwrap_or_else(|| panic!("vector {id}: numeric input value")),
            "special" => match str_field(input, "value") {
                "NaN" => f64::NAN,
                "Infinity" => f64::INFINITY,
                "-Infinity" => f64::NEG_INFINITY,
                other => panic!("vector {id}: unknown special value {other}"),
            },
            other => panic!("vector {id}: unknown input kind {other}"),
        };
        let expected = u64_field(v, "expected_ticks") as u16;
        assert_eq!(clamp_ticks(value), expected, "vector {id}: clamp_ticks");
    }
    assert_eq!(clamp_ticks(0.5 / 65535.0), 1);
    assert_eq!(clamp_ticks(2.5 / 65535.0), 3);
}

#[test]
fn desktop_mapping_vectors() {
    let fixture = load_fixture();
    let vectors = field(&fixture, "desktop_mapping_vectors")
        .as_array()
        .expect("desktop_mapping_vectors array");
    assert_eq!(vectors.len(), 14);
    for v in vectors {
        let id = id_of(v);
        let desktop = rect_from(field(v, "desktop"));
        let rect = rect_from(field(v, "rect"));
        let nx = u64_field(v, "nx") as u16;
        let ny = u64_field(v, "ny") as u16;
        let (x, y) = screen_point(&rect, nx, ny);
        let expected_x = f64_field(v, "screen_x");
        let expected_y = f64_field(v, "screen_y");
        assert!(
            (x - expected_x).abs() <= 1e-9,
            "vector {id}: screen_x {x} != {expected_x}"
        );
        assert!(
            (y - expected_y).abs() <= 1e-9,
            "vector {id}: screen_y {y} != {expected_y}"
        );
        let (ax, ay) = abs_coords(&desktop, x, y);
        let expected_ax = u64_field(v, "abs_x");
        let expected_ay = u64_field(v, "abs_y");
        assert_eq!(u64::from(ax), expected_ax, "vector {id}: abs_x");
        assert_eq!(u64::from(ay), expected_ay, "vector {id}: abs_y");
        let (tx, ty) = touch_to_abs(&rect, &desktop, nx, ny);
        assert_eq!(
            (u64::from(tx), u64::from(ty)),
            (expected_ax, expected_ay),
            "vector {id}: touch_to_abs"
        );
    }
}

#[test]
fn injector_scroll_vectors() {
    let fixture = load_fixture();
    let vectors = field(&fixture, "injector_scroll_vectors")
        .as_array()
        .expect("injector_scroll_vectors array");
    assert_eq!(vectors.len(), 11);
    for v in vectors {
        let id = id_of(v);
        let mut injector = ScrollInjector::new();
        let calls = field(v, "calls").as_array().expect("calls array");
        let expected_send = field(v, "expected_send")
            .as_array()
            .expect("expected_send array");
        assert_eq!(calls.len(), expected_send.len(), "vector {id}: call count");
        for (i, (call, expected)) in calls.iter().zip(expected_send.iter()).enumerate() {
            let dx = i64_field(call, "dx") as i32;
            let dy = i64_field(call, "dy") as i32;
            let steps = injector.scroll(dx, dy);
            let expected_steps = expected
                .as_array()
                .unwrap_or_else(|| panic!("vector {id}: call {i} expected_send not array"));
            assert_eq!(
                steps.len(),
                expected_steps.len(),
                "vector {id}: call {i} step count"
            );
            for (step, exp) in steps.iter().zip(expected_steps.iter()) {
                let kind = match step.kind {
                    WheelKind::Vertical => "wheel",
                    WheelKind::Horizontal => "hwheel",
                };
                assert_eq!(kind, str_field(exp, "kind"), "vector {id}: call {i} kind");
                assert_eq!(
                    u64::from(step.data_u32()),
                    u64_field(exp, "data_u32"),
                    "vector {id}: call {i} data_u32"
                );
                assert_eq!(
                    i64::from(step.data),
                    i64_field(exp, "data_signed"),
                    "vector {id}: call {i} data_signed"
                );
            }
        }
        let wheel_left = f64_field(v, "wheel_left");
        let hwheel_left = f64_field(v, "hwheel_left");
        assert!(
            (injector.wheel_left() - wheel_left).abs() < 1e-9,
            "vector {id}: wheel_left {} != {wheel_left}",
            injector.wheel_left()
        );
        assert!(
            (injector.hwheel_left() - hwheel_left).abs() < 1e-9,
            "vector {id}: hwheel_left {} != {hwheel_left}",
            injector.hwheel_left()
        );
    }
}

#[test]
fn injector_scroll_ignores_drag_and_releases_stuck_hold() {
    let mut injector = ScrollInjector::new();
    injector.press(100.0);
    let drag = injector.scroll_at(0, 40, 101.0);
    assert!(
        drag.steps.is_empty(),
        "scroll during a drag must be ignored"
    );
    assert!(!drag.released, "a fresh drag must not release the button");
    assert!(injector.is_down());
    assert!(injector.wheel_left() == 0.0);

    let stuck = injector.scroll_at(0, 40, 100.0 + STUCK_AFTER_S + 1.0);
    assert!(
        stuck.released,
        "stuck hold must be released before scrolling"
    );
    assert!(!injector.is_down());
    assert_eq!(
        stuck.steps,
        vec![WheelStep {
            kind: WheelKind::Vertical,
            data: WHEEL_DELTA,
        }]
    );
    assert_eq!(stuck.steps[0].data_u32(), 120);
    assert!(injector.wheel_left() == 0.0);

    injector.press(200.0);
    assert!((injector.held_for(201.0) - 1.0).abs() < 1e-9);
    assert!(injector.release_hold());
    assert!(!injector.release_hold());
}

enum RawChunk {
    Data(Vec<u8>),
    Timeout,
    Eof,
    Error,
}

#[test]
fn stream_vectors_read_loop() {
    let fixture = load_fixture();
    let vectors = field(&fixture, "stream_vectors")
        .as_array()
        .expect("stream_vectors array");
    assert_eq!(vectors.len(), 13);
    for v in vectors {
        let id = id_of(v);
        assert!(field(v, "exception").is_null(), "vector {id}: exception");
        let raw_chunks = field(v, "chunks").as_array().expect("chunks array");
        let mut raw = Vec::with_capacity(raw_chunks.len());
        for chunk in raw_chunks {
            match str_field(chunk, "kind") {
                "data" => raw.push(RawChunk::Data(from_hex(str_field(chunk, "hex")))),
                "timeout" => raw.push(RawChunk::Timeout),
                "eof" => raw.push(RawChunk::Eof),
                "oserror" => raw.push(RawChunk::Error),
                other => panic!("vector {id}: unknown chunk kind {other}"),
            }
        }
        let chunks: Vec<StreamChunk<'_>> = raw
            .iter()
            .map(|chunk| match chunk {
                RawChunk::Data(bytes) => StreamChunk::Data(bytes.as_slice()),
                RawChunk::Timeout => StreamChunk::Timeout,
                RawChunk::Eof => StreamChunk::Eof,
                RawChunk::Error => StreamChunk::Error,
            })
            .collect();

        let mut sink = RecordingSink::default();
        let mut proc = TouchProcessor::new();
        proc.on_client_connected();
        proc.process_stream_chunks(&chunks, 1_000, &mut sink);

        let expected_calls: Vec<Call> = field(v, "expected_calls")
            .as_array()
            .expect("expected_calls array")
            .iter()
            .map(call_from_json)
            .collect();
        assert_eq!(sink.calls, expected_calls, "vector {id}: calls");
        assert_eq!(
            sink.released_with.as_deref(),
            Some(str_field(v, "released_with")),
            "vector {id}: released_with"
        );
        assert_eq!(proc.stats().clients, 1, "vector {id}: clients stat");

        let expected_stats = field(v, "expected_stats");
        if !expected_stats.is_null() {
            let stats = proc.stats();
            assert_eq!(
                stats.events,
                u64_field(expected_stats, "events"),
                "vector {id}: events stat"
            );
            assert_eq!(
                stats.received,
                u64_field(expected_stats, "received"),
                "vector {id}: received stat"
            );
            assert_eq!(
                stats.merged,
                u64_field(expected_stats, "merged"),
                "vector {id}: merged stat"
            );
            assert_eq!(
                stats.notices,
                u64_field(expected_stats, "notices"),
                "vector {id}: notices stat"
            );
            assert_eq!(
                stats.double,
                u64_field(expected_stats, "double"),
                "vector {id}: double stat"
            );
        }

        let expected_notices: Vec<(u16, String)> = field(v, "expected_notices")
            .as_array()
            .expect("expected_notices array")
            .iter()
            .map(|item| {
                let pair = item.as_array().expect("notice pair array");
                let code = pair
                    .first()
                    .map(i64_value)
                    .unwrap_or_else(|| panic!("vector {id}: notice code"))
                    as u16;
                let text = pair
                    .get(1)
                    .and_then(Value::as_str)
                    .unwrap_or_else(|| panic!("vector {id}: notice text"))
                    .to_string();
                (code, text)
            })
            .collect();
        assert_eq!(
            proc.notices(),
            expected_notices.as_slice(),
            "vector {id}: notices"
        );

        for needle in field(v, "logs_contains")
            .as_array()
            .expect("logs_contains array")
        {
            let needle = needle.as_str().expect("log needle string");
            assert!(
                proc.logs().iter().any(|line| line.contains(needle)),
                "vector {id}: logs {:?} missing {needle:?}",
                proc.logs()
            );
        }
    }
}

#[test]
fn stream_ignores_many_bad_records_without_injection() {
    let mut wire = Vec::new();
    for action in [0u8, 7, 8, 99, 255] {
        wire.extend_from_slice(&encode_touch_record(action, 10, 20, 30));
    }
    let mut sink = RecordingSink::default();
    let mut proc = TouchProcessor::new();
    proc.process_stream_chunks(&[StreamChunk::Data(&wire), StreamChunk::Eof], 0, &mut sink);
    assert!(sink.calls.is_empty(), "unknown actions must not inject");
    assert!(proc.notices().is_empty());
    let stats = proc.stats();
    assert_eq!(stats.events, 5);
    assert_eq!(stats.received, 5);
    assert_eq!(stats.merged, 0);
    assert!(proc.logs().iter().any(|l| l == TOUCH_DISCONNECTED_LOG));
}

#[test]
fn stream_double_click_window_and_slop() {
    let wire = |taps: &[(u16, u16)]| -> Vec<u8> {
        let mut out = Vec::new();
        for &(x, y) in taps {
            out.extend_from_slice(&encode_touch_record(DOWN, x, y, 0));
            out.extend_from_slice(&encode_touch_record(UP, x, y, 0));
        }
        out
    };

    // Two taps within the slop and window snap to the first position.
    let mut sink = RecordingSink::default();
    let mut proc = TouchProcessor::with_double_click_ms(500);
    let first = wire(&[(1000, 1000)]);
    let second = wire(&[(1100, 1100)]);
    proc.feed(&first, 1_000, &mut sink);
    proc.feed(&second, 1_400, &mut sink);
    assert_eq!(
        sink.calls,
        vec![
            Call::Down(1000, 1000),
            Call::Up(1000, 1000),
            Call::Down(1000, 1000),
            Call::Up(1000, 1000),
        ]
    );
    assert_eq!(proc.stats().double, 1);

    // The same taps outside the 500 ms window do not snap.
    let mut sink = RecordingSink::default();
    let mut proc = TouchProcessor::with_double_click_ms(500);
    proc.feed(&first, 1_000, &mut sink);
    proc.feed(&second, 1_600, &mut sink);
    assert_eq!(
        sink.calls,
        vec![
            Call::Down(1000, 1000),
            Call::Up(1000, 1000),
            Call::Down(1100, 1100),
            Call::Up(1100, 1100),
        ]
    );
    assert_eq!(proc.stats().double, 0);

    // Far apart taps inside the window do not snap (slop is 1966.05 ticks).
    let mut sink = RecordingSink::default();
    let mut proc = TouchProcessor::with_double_click_ms(500);
    let far = wire(&[(4000, 4000)]);
    proc.feed(&first, 1_000, &mut sink);
    proc.feed(&far, 1_100, &mut sink);
    assert_eq!(
        sink.calls,
        vec![
            Call::Down(1000, 1000),
            Call::Up(1000, 1000),
            Call::Down(4000, 4000),
            Call::Up(4000, 4000),
        ]
    );
    assert_eq!(proc.stats().double, 0);
}

#[test]
fn release_forgets_click_pairing() {
    let mut sink = RecordingSink::default();
    let mut proc = TouchProcessor::new();
    proc.feed(&encode_touch_record(DOWN, 1000, 1000, 0), 0, &mut sink);
    proc.feed(&encode_touch_record(UP, 1000, 1000, 0), 0, &mut sink);
    proc.release("test", &mut sink);
    proc.feed(&encode_touch_record(DOWN, 1000, 1000, 0), 0, &mut sink);
    assert_eq!(
        sink.calls,
        vec![
            Call::Down(1000, 1000),
            Call::Up(1000, 1000),
            Call::Down(1000, 1000),
        ]
    );
    assert_eq!(proc.stats().double, 0);
}

fn run_queue_op(q: &mut InputQueue, op: &Value, id: &str) {
    let kind = str_field(op, "op");
    match kind {
        "repeat" => {
            let count = u64_field(op, "count");
            let subs = field(op, "do").as_array().expect("repeat do array");
            for _ in 0..count {
                for sub in subs {
                    run_queue_op(q, sub, id);
                }
            }
        }
        "add" => {
            q.add(
                u64_field(op, "action") as u8,
                u64_field(op, "x") as u16,
                u64_field(op, "y") as u16,
                u64_field(op, "z") as u32,
            );
        }
        "drain" => {
            let got = q.drain(i64_field(op, "now"), i64_field(op, "interval"));
            let expect = field(op, "expect");
            let expected = if expect.is_null() {
                None
            } else {
                let records: Vec<TouchRecord> = expect
                    .as_array()
                    .unwrap_or_else(|| panic!("vector {id}: drain expect not array"))
                    .iter()
                    .map(|rec| {
                        let a = rec
                            .as_array()
                            .unwrap_or_else(|| panic!("vector {id}: record"));
                        assert_eq!(a.len(), 4, "vector {id}: record arity");
                        TouchRecord::new(
                            i64_value(&a[0]) as u8,
                            i64_value(&a[1]) as u16,
                            i64_value(&a[2]) as u16,
                            i64_value(&a[3]) as u32,
                        )
                    })
                    .collect();
                Some(records)
            };
            assert_eq!(got, expected, "vector {id}: drain op {op}");
        }
        "waitMs" => {
            let got = q.wait_ms(i64_field(op, "now"), i64_field(op, "interval"));
            let expected = i64_field(op, "expect");
            assert_eq!(got, expected, "vector {id}: waitMs op {op}");
        }
        "check" => {
            let expect = field(op, "expect");
            if let Some(v) = expect.get("size") {
                assert_eq!(
                    q.size() as u64,
                    v.as_u64().unwrap_or_else(|| panic!("vector {id}: size")),
                    "vector {id}: size check {op}"
                );
            }
            if let Some(v) = expect.get("empty") {
                assert_eq!(
                    q.is_empty(),
                    v.as_bool().unwrap_or_else(|| panic!("vector {id}: empty")),
                    "vector {id}: empty check {op}"
                );
            }
            if let Some(v) = expect.get("pressed") {
                assert_eq!(
                    q.pressed(),
                    v.as_bool()
                        .unwrap_or_else(|| panic!("vector {id}: pressed")),
                    "vector {id}: pressed check {op}"
                );
            }
            if let Some(v) = expect.get("release_pending") {
                assert_eq!(
                    q.release_pending(),
                    v.as_bool()
                        .unwrap_or_else(|| panic!("vector {id}: release_pending")),
                    "vector {id}: release_pending check {op}"
                );
            }
            if let Some(v) = expect.get("dropped") {
                assert_eq!(
                    q.dropped(),
                    v.as_u64().unwrap_or_else(|| panic!("vector {id}: dropped")),
                    "vector {id}: dropped check {op}"
                );
            }
            if let Some(v) = expect.get("merged") {
                assert_eq!(
                    q.merged(),
                    v.as_u64().unwrap_or_else(|| panic!("vector {id}: merged")),
                    "vector {id}: merged check {op}"
                );
            }
        }
        "clear" => q.clear(),
        other => panic!("vector {id}: unknown queue op {other}"),
    }
}

#[test]
fn input_queue_vectors() {
    let fixture = load_fixture();
    let vectors = field(&fixture, "input_queue_vectors")
        .as_array()
        .expect("input_queue_vectors array");
    assert_eq!(vectors.len(), 12);
    for v in vectors {
        let id = id_of(v);
        let mut q = InputQueue::new();
        for op in field(v, "ops").as_array().expect("ops array") {
            run_queue_op(&mut q, op, id);
        }
    }
}

#[test]
fn input_queue_pack_vectors() {
    let fixture = load_fixture();
    let vectors = field(&fixture, "input_queue_pack_vectors")
        .as_array()
        .expect("input_queue_pack_vectors array");
    assert_eq!(vectors.len(), 3);
    for v in vectors {
        let id = id_of(v);
        let action = u64_field(v, "action") as u8;
        let x = u64_field(v, "x") as u16;
        let y = u64_field(v, "y") as u16;
        let z = u64_field(v, "z") as u32;
        let wire = encode_touch_record(action, x, y, z);
        let expected = from_hex(str_field(v, "hex"));
        assert_eq!(wire.as_slice(), expected.as_slice(), "vector {id}: pack");
        assert_eq!(wire[0], action, "vector {id}: action offset 0");
        assert_eq!(
            u16::from_le_bytes([wire[1], wire[2]]),
            x,
            "vector {id}: x offset 1..3"
        );
        assert_eq!(
            u16::from_le_bytes([wire[3], wire[4]]),
            y,
            "vector {id}: y offset 3..5"
        );
        assert_eq!(
            u32::from_le_bytes([wire[5], wire[6], wire[7], wire[8]]),
            z,
            "vector {id}: z offset 5..9"
        );
        let record = TouchRecord::decode(&wire).expect("decode packed record");
        assert_eq!(
            record,
            TouchRecord::new(action, x, y, z),
            "vector {id}: roundtrip"
        );
    }
}

#[test]
fn phone_emission_order_example() {
    let fixture = load_fixture();
    let emission = field(&fixture, "phone_emission");
    let example = field(emission, "order_example");
    let wire = from_hex(str_field(example, "records_hex"));
    assert_eq!(wire.len(), 27, "three records");
    let records: Vec<TouchRecord> = wire
        .chunks_exact(TOUCH_RECORD_LEN)
        .map(|chunk| {
            TouchRecord::decode(chunk).unwrap_or_else(|e| panic!("decode emitted record: {e}"))
        })
        .collect();
    assert_eq!(
        records,
        vec![
            TouchRecord::new(DOWN, 10, 20, 0),
            TouchRecord::new(MOVE, 12, 22, 0),
            TouchRecord::new(UP, 13, 23, 0),
        ]
    );

    let mut q = InputQueue::new();
    q.add(DOWN, 10, 20, 0);
    q.add(MOVE, 11, 21, 0);
    q.add(MOVE, 12, 22, 0);
    q.add(UP, 13, 23, 0);
    let drained = q.drain(0, MOVE_INTERVAL_MS).expect("records are due");
    let mut emitted = Vec::new();
    for rec in &drained {
        emitted.extend_from_slice(&rec.encode());
    }
    assert_eq!(emitted, wire, "InputQueue emission order example");
}
