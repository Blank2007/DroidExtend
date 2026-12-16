//! Vector and scenario tests for `dx_protocol::clock`.
//!
//! Loads `tests/fixtures/protocol/clock.json` and checks all ten vector
//! classes (6 stale, 9 sample window, 12 early fix, 6 report fix, 12 drift,
//! 54 pts, 12 percentile, 12 shown latency, 8 dxu1, 2 report reset), plus the
//! state-machine scenarios mirrored from `ClockModelTests` in
//! `tests/test_protocol_vectors.py`.

use dx_core::serde_json::Value;
use dx_protocol::clock::{
    self, DriftAction, ReportOutcome, SampleWindow, ShownLatency, StreamClockModel,
};
use std::path::PathBuf;

fn fixture() -> Value {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/protocol/clock.json");
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|err| panic!("failed to read {}: {err}", path.display()));
    dx_core::serde_json::from_str(&text).expect("clock.json must be valid JSON")
}

fn vectors<'a>(root: &'a Value, key: &str) -> &'a [Value] {
    root.get(key)
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("fixture is missing array {key}"))
}

fn id(v: &Value) -> &str {
    v.get("id")
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("vector is missing string id: {v}"))
}

fn i64_of(v: &Value, key: &str) -> i64 {
    v.get(key)
        .and_then(Value::as_i64)
        .unwrap_or_else(|| panic!("clock vector {}: field {key} is not an integer", id(v)))
}

fn opt_i64_of(v: &Value, key: &str) -> Option<i64> {
    match v.get(key) {
        None | Some(Value::Null) => None,
        Some(value) => Some(value.as_i64().unwrap_or_else(|| {
            panic!(
                "clock vector {}: field {key} is not an integer or null",
                id(v)
            )
        })),
    }
}

fn f64_of(v: &Value, key: &str) -> f64 {
    v.get(key)
        .and_then(Value::as_f64)
        .unwrap_or_else(|| panic!("clock vector {}: field {key} is not a number", id(v)))
}

fn bool_of(v: &Value, key: &str) -> bool {
    v.get(key)
        .and_then(Value::as_bool)
        .unwrap_or_else(|| panic!("clock vector {}: field {key} is not a bool", id(v)))
}

fn str_of<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key)
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("clock vector {}: field {key} is not a string", id(v)))
}

fn i64_array(v: &Value, key: &str) -> Vec<i64> {
    v.get(key)
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("clock vector {}: field {key} is not an array", id(v)))
        .iter()
        .map(|item| {
            item.as_i64()
                .unwrap_or_else(|| panic!("clock vector {}: {key} has non-integer", id(v)))
        })
        .collect()
}

fn str_list(v: &Value, key: &str) -> Vec<String> {
    v.get(key)
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("clock vector {}: field {key} is not an array", id(v)))
        .iter()
        .map(|item| {
            item.as_str()
                .unwrap_or_else(|| panic!("clock vector {}: {key} has non-string", id(v)))
                .to_string()
        })
        .collect()
}

fn assert_set_eq(actual: &[String], expected: &[&str], label: &str) {
    let mut got: Vec<&str> = actual.iter().map(String::as_str).collect();
    got.sort_unstable();
    let mut want = expected.to_vec();
    want.sort_unstable();
    assert_eq!(got, want, "{label}");
}

fn assert_const(c: &Value, key: &str, actual: i64) {
    assert_eq!(
        c.get(key).and_then(Value::as_i64),
        Some(actual),
        "clock constant {key}"
    );
}

#[test]
fn fixture_has_all_ten_vector_classes() {
    let root = fixture();
    let expected = [
        ("stale_vectors", 6),
        ("sample_window_vectors", 9),
        ("early_fix_vectors", 12),
        ("report_fix_vectors", 6),
        ("drift_vectors", 12),
        ("pts_vectors", 54),
        ("percentile_vectors", 12),
        ("shown_latency_vectors", 12),
        ("dxu1_vectors", 8),
        ("report_reset_vectors", 2),
    ];
    let mut total = 0;
    for (key, count) in expected {
        let got = vectors(&root, key).len();
        assert_eq!(got, count, "{key} vector count");
        total += got;
    }
    assert_eq!(total, 133, "total clock vectors");
}

#[test]
fn constants_match_fixture() {
    let root = fixture();
    let c = root
        .get("constants")
        .unwrap_or_else(|| panic!("fixture is missing constants"));
    assert_const(c, "stale_skip_us", clock::STALE_SKIP_US);
    assert_const(c, "drift_min_us", clock::DRIFT_MIN_US);
    assert_const(c, "drift_cap_us", clock::DRIFT_CAP_US);
    assert_const(c, "feed_retry_ms", clock::FEED_RETRY_MS as i64);
    assert_const(c, "idle_release_ms", clock::IDLE_RELEASE_MS as i64);
    assert_const(c, "connect_timeout_ms", clock::CONNECT_TIMEOUT_MS as i64);
    assert_const(c, "retry_sleep_ms", clock::RETRY_SLEEP_MS as i64);
    assert_const(
        c,
        "keyframe_min_interval_ms",
        clock::KEYFRAME_MIN_INTERVAL_MS as i64,
    );
    assert_const(
        c,
        "sample_lat_min_us_exclusive",
        clock::SAMPLE_LAT_MIN_US_EXCLUSIVE,
    );
    assert_const(
        c,
        "sample_lat_max_us_exclusive",
        clock::SAMPLE_LAT_MAX_US_EXCLUSIVE,
    );
    assert_const(c, "early_fix_min_us", clock::EARLY_FIX_MIN_US);
    assert_const(c, "clock_fix_clamp_us", clock::CLOCK_FIX_CLAMP_US);
    assert_const(c, "early_check_first_frame", clock::EARLY_CHECK_FIRST_FRAME);
    assert_const(c, "early_check_last_frame", clock::EARLY_CHECK_LAST_FRAME);
    assert_const(c, "early_check_every", clock::EARLY_CHECK_EVERY);
    assert_const(c, "report_period_ms", clock::REPORT_PERIOD_MS);
    assert_const(
        c,
        "shown_lat_ignore_above_us",
        clock::SHOWN_LAT_IGNORE_ABOVE_US,
    );
    assert_const(
        c,
        "shown_lat_ignore_below_us",
        clock::SHOWN_LAT_IGNORE_BELOW_US,
    );
    assert_const(c, "lat_window", clock::LAT_WINDOW as i64);
    assert_const(c, "split_window", clock::SPLIT_WINDOW as i64);
    assert_const(c, "handed_window", clock::HANDED_WINDOW as i64);
    assert_const(c, "deq_timeout_us", clock::DEQ_TIMEOUT_US);
    assert_const(c, "deq_output_us", clock::DEQ_OUTPUT_US);
    assert_const(c, "queue_wait_ms", clock::QUEUE_WAIT_MS as i64);
    assert_const(
        c,
        "input_queue_refusals_to_skip",
        clock::INPUT_QUEUE_REFUSALS_TO_SKIP as i64,
    );
    assert_const(c, "hevc_key_nal_min", clock::HEVC_KEY_NAL_MIN as i64);
    assert_const(c, "hevc_key_nal_max", clock::HEVC_KEY_NAL_MAX as i64);
    assert_const(c, "h264_key_nal", clock::H264_KEY_NAL as i64);
}

#[test]
fn stale_skip_vectors() {
    let root = fixture();
    let list = vectors(&root, "stale_vectors");
    assert_eq!(list.len(), 6);
    for v in list {
        let lat_us = i64_of(v, "lat_us");
        let skip = bool_of(v, "skip");
        assert_eq!(
            clock::should_skip_stale(lat_us),
            skip,
            "stale vector {}: lat_us={lat_us}",
            id(v)
        );
    }
}

#[test]
fn sample_window_vectors() {
    let root = fixture();
    let list = vectors(&root, "sample_window_vectors");
    assert_eq!(list.len(), 9);
    for v in list {
        let lat_us = i64_of(v, "lat_us");
        let expected = SampleWindow {
            sampled: bool_of(v, "sampled"),
            contributes_positive_min: bool_of(v, "contributes_positive_min"),
            contributes_min_all: bool_of(v, "contributes_min_all"),
        };
        assert_eq!(
            clock::sample_window(lat_us),
            expected,
            "sample window vector {}: lat_us={lat_us}",
            id(v)
        );
    }
}

#[test]
fn early_fix_vectors() {
    let root = fixture();
    let list = vectors(&root, "early_fix_vectors");
    assert_eq!(list.len(), 12);
    for v in list {
        let clock_fixed = bool_of(v, "clock_fixed");
        let frames = i64_of(v, "frames");
        let lat_min_all = opt_i64_of(v, "lat_min_all");
        let expect_fix = opt_i64_of(v, "expect_fix");
        assert_eq!(
            clock::early_fix_decision(clock_fixed, frames, lat_min_all),
            expect_fix,
            "early fix vector {}: fixed={clock_fixed} frames={frames} lat_min_all={lat_min_all:?}",
            id(v)
        );
    }
}

#[test]
fn report_fix_vectors() {
    let root = fixture();
    let list = vectors(&root, "report_fix_vectors");
    assert_eq!(list.len(), 6);
    for v in list {
        let lat_min_all = opt_i64_of(v, "lat_min_all");
        let expect_fix = opt_i64_of(v, "expect_fix");
        assert_eq!(
            clock::report_fix_decision(lat_min_all),
            expect_fix,
            "report fix vector {}: lat_min_all={lat_min_all:?}",
            id(v)
        );
    }
}

#[test]
fn drift_vectors() {
    let root = fixture();
    let list = vectors(&root, "drift_vectors");
    assert_eq!(list.len(), 12);
    for v in list {
        let floor_us = opt_i64_of(v, "floor_us");
        let lat_min_us = opt_i64_of(v, "lat_min_us");
        let got = clock::drift_step(floor_us, lat_min_us);
        let name = id(v);
        assert_eq!(
            got.action.as_str(),
            str_of(v, "action"),
            "drift vector {name}: action"
        );
        assert_eq!(
            got.excess_us,
            opt_i64_of(v, "excess_us"),
            "drift vector {name}: excess_us"
        );
        assert_eq!(
            got.new_floor_us,
            opt_i64_of(v, "new_floor_us"),
            "drift vector {name}: new_floor_us"
        );
        assert_eq!(
            got.skew_delta_us,
            i64_of(v, "skew_delta_us"),
            "drift vector {name}: skew_delta_us"
        );
    }
}

#[test]
fn pts_vectors() {
    let root = fixture();
    let list = vectors(&root, "pts_vectors");
    assert_eq!(list.len(), 54);
    for v in list {
        let fps = i64_of(v, "fps");
        let frame_index = i64_of(v, "frame_index");
        let pts_us = i64_of(v, "pts_us");
        assert_eq!(
            clock::pts_us(frame_index, fps),
            pts_us,
            "pts vector {}: fps={fps} frame_index={frame_index}",
            id(v)
        );
    }
}

#[test]
fn percentile_vectors() {
    let root = fixture();
    let list = vectors(&root, "percentile_vectors");
    assert_eq!(list.len(), 12);
    for v in list {
        let values = i64_array(v, "values_us");
        let p = i64_of(v, "p");
        let fallback = opt_i64_of(v, "shown_latency_us").unwrap_or(-1);
        let expected = f64_of(v, "expected_ms");
        let got = clock::percentile_ms(&values, p, fallback);
        assert!(
            (got - expected).abs() <= 1e-9,
            "percentile vector {}: p={p} fallback={fallback} expected={expected} got={got}",
            id(v)
        );
    }
}

#[test]
fn shown_latency_vectors() {
    let root = fixture();
    let list = vectors(&root, "shown_latency_vectors");
    assert_eq!(list.len(), 12);
    for v in list {
        let host_stamp_us = i64_of(v, "host_stamp_us");
        let recv_us = i64_of(v, "recv_us");
        let now_us = i64_of(v, "now_us");
        let ignored = bool_of(v, "ignored");
        let got = clock::shown_latency(host_stamp_us, recv_us, now_us);
        let name = id(v);
        assert_eq!(
            got.is_none(),
            ignored,
            "shown latency vector {name}: ignored flag"
        );
        if !ignored {
            let expected = ShownLatency {
                shown_us: i64_of(v, "shown_us"),
                net_us: i64_of(v, "net_us"),
                decode_us: i64_of(v, "decode_us"),
                add_to_window: bool_of(v, "add_to_window"),
            };
            assert_eq!(got, Some(expected), "shown latency vector {name}");
        }
    }
}

#[test]
fn dxu1_vectors() {
    let root = fixture();
    let list = vectors(&root, "dxu1_vectors");
    assert_eq!(list.len(), 8);
    for v in list {
        let line = clock::dxu1_line(
            i64_of(v, "frames"),
            i64_of(v, "bytes"),
            i64_of(v, "secs_ms"),
            i64_of(v, "shown_delta"),
            f64_of(v, "decoder_latency_p50_ms"),
            i64_of(v, "lat_sum"),
            i64_of(v, "lat_count"),
        );
        assert_eq!(line, str_of(v, "expected"), "dxu1 vector {}", id(v));
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct ModelState {
    frames: i64,
    bytes: i64,
    lat_sum: i64,
    lat_count: i64,
    lat_min: Option<i64>,
    lat_min_all: Option<i64>,
    lat_floor_us: Option<i64>,
    last_report: i64,
    skew: f64,
    clock_fixed: bool,
}

impl ModelState {
    fn capture(model: &StreamClockModel) -> Self {
        Self {
            frames: model.frames(),
            bytes: model.bytes(),
            lat_sum: model.lat_sum(),
            lat_count: model.lat_count(),
            lat_min: model.lat_min(),
            lat_min_all: model.lat_min_all(),
            lat_floor_us: model.lat_floor_us(),
            last_report: model.last_report_ms(),
            skew: model.skew(),
            clock_fixed: model.clock_fixed(),
        }
    }
}

#[test]
fn report_reset_vectors() {
    let root = fixture();
    let list = vectors(&root, "report_reset_vectors");
    assert_eq!(list.len(), 2);
    let report_vec = list
        .iter()
        .find(|v| id(v) == "report-resets-window-not-fix-state")
        .unwrap_or_else(|| panic!("missing report reset vector"));
    let fix_vec = list
        .iter()
        .find(|v| id(v) == "fix-resets-all-window-state")
        .unwrap_or_else(|| panic!("missing fix reset vector"));

    let report_reset = str_list(report_vec, "reset");
    let report_kept = str_list(report_vec, "kept");
    let fix_reset = str_list(fix_vec, "reset");
    let fix_kept = str_list(fix_vec, "kept");
    assert_set_eq(
        &report_reset,
        &[
            "frames",
            "bytes",
            "lat_sum",
            "lat_count",
            "lat_min",
            "last_report",
        ],
        "report reset field set",
    );
    assert_set_eq(
        &report_kept,
        &["lat_min_all", "lat_floor_us", "lat_min_all_until_fix"],
        "report kept field set",
    );
    assert_set_eq(
        &fix_reset,
        &[
            "frames",
            "bytes",
            "lat_sum",
            "lat_count",
            "lat_min",
            "lat_min_all",
            "lat_floor_us",
            "last_report",
        ],
        "fix reset field set",
    );
    assert_set_eq(
        &fix_kept,
        &[
            "clock_skew_us (after applying fix)",
            "clock_fixed (set true)",
        ],
        "fix kept field set",
    );

    // Normal report reset: every per-window field is cleared, but lat_min_all,
    // the drift floor, clock_fixed and skew survive.
    let mut model = StreamClockModel::new();
    model.observe_frame(1000, 120);
    assert_eq!(
        model.report(2000),
        ReportOutcome::Report {
            excess_us: None,
            drift_action: DriftAction::SetFloor,
            secs_ms: 2000,
            skew_delta_us: 0,
        }
    );
    model.observe_frame(1000, 300);
    model.observe_frame(1020, 100);
    let before = ModelState::capture(&model);
    assert_eq!(before.frames, 2);
    assert_eq!(before.bytes, 400);
    assert_eq!(before.lat_sum, 2020);
    assert_eq!(before.lat_count, 2);
    assert_eq!(before.lat_min, Some(1000));
    assert_eq!(before.lat_min_all, Some(1000));
    assert_eq!(before.lat_floor_us, Some(1000));
    assert_eq!(before.last_report, 2000);
    assert_eq!(
        model.report(4000),
        ReportOutcome::Report {
            excess_us: Some(0),
            drift_action: DriftAction::None,
            secs_ms: 2000,
            skew_delta_us: 0,
        }
    );
    let after = ModelState::capture(&model);
    for field in &report_reset {
        let cleared = match field.as_str() {
            "frames" => after.frames == 0,
            "bytes" => after.bytes == 0,
            "lat_sum" => after.lat_sum == 0,
            "lat_count" => after.lat_count == 0,
            "lat_min" => after.lat_min.is_none(),
            "last_report" => after.last_report == 4000 && after.last_report != before.last_report,
            other => panic!("unexpected report reset field {other}"),
        };
        assert!(
            cleared,
            "report reset field {field} not reset (before={before:?}, after={after:?})"
        );
    }
    for field in &report_kept {
        let kept = match field.as_str() {
            "lat_min_all" => {
                after.lat_min_all == before.lat_min_all && after.lat_min_all == Some(1000)
            }
            "lat_floor_us" => {
                after.lat_floor_us == before.lat_floor_us && after.lat_floor_us == Some(1000)
            }
            "lat_min_all_until_fix" => after.lat_min_all == Some(1000),
            other => panic!("unexpected report kept field {other}"),
        };
        assert!(
            kept,
            "report kept field {field} not kept (before={before:?}, after={after:?})"
        );
    }

    // Fix reset: the fix clears lat_min_all and lat_floor_us as well, applies
    // the skew delta, marks the clock fixed and restarts the report timer.
    let mut model = StreamClockModel::with_skew(1000.0);
    model.observe_frame(1000, 120);
    assert_eq!(
        model.report(2000),
        ReportOutcome::Report {
            excess_us: None,
            drift_action: DriftAction::SetFloor,
            secs_ms: 2000,
            skew_delta_us: 0,
        }
    );
    model.observe_frame(1200, 100);
    model.observe_frame(-4001, 200);
    let before = ModelState::capture(&model);
    assert_eq!(before.frames, 2);
    assert_eq!(before.bytes, 300);
    assert_eq!(before.lat_sum, 1200);
    assert_eq!(before.lat_count, 2);
    assert_eq!(before.lat_min, Some(1200));
    assert_eq!(before.lat_min_all, Some(-4001));
    assert_eq!(before.lat_floor_us, Some(1000));
    assert_eq!(before.last_report, 2000);
    assert!(!before.clock_fixed);
    assert_eq!(
        model.report(4000),
        ReportOutcome::ClockFix { fixed_us: -4001 }
    );
    let after = ModelState::capture(&model);
    for field in &fix_reset {
        let cleared = match field.as_str() {
            "frames" => after.frames == 0,
            "bytes" => after.bytes == 0,
            "lat_sum" => after.lat_sum == 0,
            "lat_count" => after.lat_count == 0,
            "lat_min" => after.lat_min.is_none(),
            "lat_min_all" => after.lat_min_all.is_none(),
            "lat_floor_us" => after.lat_floor_us.is_none(),
            "last_report" => after.last_report == 4000 && after.last_report != before.last_report,
            other => panic!("unexpected fix reset field {other}"),
        };
        assert!(
            cleared,
            "fix reset field {field} not reset (before={before:?}, after={after:?})"
        );
    }
    for field in &fix_kept {
        let kept = match field.as_str() {
            "clock_skew_us (after applying fix)" => {
                after.skew == before.skew + (-4001.0) && after.skew == 1000.0 - 4001.0
            }
            "clock_fixed (set true)" => after.clock_fixed,
            other => panic!("unexpected fix kept field {other}"),
        };
        assert!(
            kept,
            "fix kept field {field} not kept (before={before:?}, after={after:?})"
        );
    }
}

#[test]
fn stream_clock_early_fix_scenario() {
    let mut model = StreamClockModel::with_skew(500000.0);
    for _ in 0..9 {
        model.observe(-5000);
        assert_eq!(model.maybe_early_fix(), None);
    }
    assert!(!model.clock_fixed());
    assert_eq!(model.frames(), 9);
    model.add_bytes(60);
    model.observe(-5000);
    assert_eq!(model.maybe_early_fix(), Some(-5000));
    assert!(model.clock_fixed());
    assert_eq!(model.skew(), 495000.0);
    assert_eq!(model.frames(), 0);
    assert_eq!(model.bytes(), 0);
    assert_eq!(model.lat_sum(), 0);
    assert_eq!(model.lat_count(), 0);
    assert_eq!(model.lat_min(), None);
    assert_eq!(model.lat_min_all(), None);
    assert_eq!(model.lat_floor_us(), None);
    assert_eq!(model.last_report_ms(), 0);
    for _ in 0..20 {
        model.observe(-9000);
    }
    assert_eq!(model.maybe_early_fix(), None);
}

#[test]
fn stream_clock_early_fix_out_of_window_and_threshold() {
    let mut model = StreamClockModel::new();
    for _ in 0..10 {
        model.observe(-5000000);
    }
    assert_eq!(model.lat_min_all(), None);
    assert_eq!(model.frames(), 10);
    assert_eq!(model.maybe_early_fix(), None);
    assert!(!model.clock_fixed());

    let mut model2 = StreamClockModel::new();
    for _ in 0..10 {
        model2.observe(-900000);
    }
    assert_eq!(model2.maybe_early_fix(), Some(-900000));
    assert_eq!(model2.skew(), -900000.0);

    let mut model3 = StreamClockModel::new();
    for _ in 0..10 {
        model3.observe(-3000);
    }
    assert_eq!(model3.maybe_early_fix(), None);
    assert!(!model3.clock_fixed());
    assert_eq!(model3.lat_min_all(), Some(-3000));
}

#[test]
fn stream_clock_report_fix_then_drift() {
    let mut model = StreamClockModel::with_skew(1000.0);
    model.observe(-4001);
    assert_eq!(model.maybe_early_fix(), None);
    assert_eq!(
        model.report(2000),
        ReportOutcome::ClockFix { fixed_us: -4001 }
    );
    assert_eq!(model.skew(), 1000.0 - 4001.0);
    assert!(model.clock_fixed());
    assert_eq!(model.lat_min_all(), None);
    assert_eq!(model.lat_floor_us(), None);
    assert_eq!(model.last_report_ms(), 2000);

    let mut m2 = StreamClockModel::new();
    for _ in 0..10 {
        m2.observe(1000);
    }
    assert_eq!(
        m2.report(2000),
        ReportOutcome::Report {
            excess_us: None,
            drift_action: DriftAction::SetFloor,
            secs_ms: 2000,
            skew_delta_us: 0,
        }
    );
    assert_eq!(m2.lat_floor_us(), Some(1000));
    assert_eq!(m2.skew(), 0.0);
    assert_eq!(m2.lat_min(), None);
    assert_eq!(m2.lat_min_all(), Some(1000));
    for _ in 0..10 {
        m2.observe(1100);
    }
    assert_eq!(
        m2.report(4000),
        ReportOutcome::Report {
            excess_us: Some(100),
            drift_action: DriftAction::Adjust,
            secs_ms: 2000,
            skew_delta_us: 100,
        }
    );
    assert_eq!(m2.skew(), 100.0);
    assert_eq!(m2.lat_floor_us(), Some(1000));

    let mut m3 = StreamClockModel::new();
    for _ in 0..10 {
        m3.observe(1000);
    }
    assert!(matches!(
        m3.report(2000),
        ReportOutcome::Report {
            drift_action: DriftAction::SetFloor,
            ..
        }
    ));
    for _ in 0..10 {
        m3.observe(1050);
    }
    assert_eq!(
        m3.report(4000),
        ReportOutcome::Report {
            excess_us: Some(50),
            drift_action: DriftAction::None,
            secs_ms: 2000,
            skew_delta_us: 0,
        }
    );
    assert_eq!(m3.skew(), 0.0);

    let mut m4 = StreamClockModel::new();
    for _ in 0..10 {
        m4.observe(1000);
    }
    assert!(matches!(
        m4.report(2000),
        ReportOutcome::Report {
            drift_action: DriftAction::SetFloor,
            ..
        }
    ));
    for _ in 0..10 {
        m4.observe(2501);
    }
    assert_eq!(
        m4.report(4000),
        ReportOutcome::Report {
            excess_us: Some(1501),
            drift_action: DriftAction::ResetFloor,
            secs_ms: 2000,
            skew_delta_us: 0,
        }
    );
    assert_eq!(m4.lat_floor_us(), Some(2501));
    assert_eq!(m4.skew(), 0.0);
}

#[test]
fn report_throttles_before_period() {
    let mut model = StreamClockModel::new();
    model.observe(1000);
    assert_eq!(model.report(1999), ReportOutcome::TooSoon);
    assert_eq!(model.frames(), 1);
    assert_eq!(model.last_report_ms(), 0);
    assert_eq!(
        model.report(2000),
        ReportOutcome::Report {
            excess_us: None,
            drift_action: DriftAction::SetFloor,
            secs_ms: 2000,
            skew_delta_us: 0,
        }
    );
    model.observe(1000);
    assert_eq!(model.report(3999), ReportOutcome::TooSoon);
    assert_eq!(model.frames(), 1);
    assert_eq!(
        model.report(4000),
        ReportOutcome::Report {
            excess_us: Some(0),
            drift_action: DriftAction::None,
            secs_ms: 2000,
            skew_delta_us: 0,
        }
    );
}

#[test]
fn java_round_matches_java_math_round() {
    assert_eq!(clock::java_round(0.5), 1);
    assert_eq!(clock::java_round(1.5), 2);
    assert_eq!(clock::java_round(2.5), 3);
    assert_eq!(clock::java_round(3.5), 4);
    assert_eq!(clock::java_round(-0.5), 0);
    assert_eq!(clock::java_round(-1.5), -1);
    assert_eq!(clock::java_round(-2.5), -2);
    assert_eq!(clock::java_round(-2.6), -3);
    assert_eq!(clock::java_round(f64::NAN), 0);
    assert_eq!(clock::java_round(f64::INFINITY), 1_i64 << 62);
    assert_eq!(clock::java_round(f64::NEG_INFINITY), -(1_i64 << 62));
}

#[test]
fn percentile_window_is_capped_to_256() {
    let mut values = vec![1000_i64; clock::LAT_WINDOW];
    values.extend(std::iter::repeat(1_000_000).take(44));
    assert_eq!(clock::percentile_ms(&values, 50, -1), 1.0);
    assert_eq!(clock::percentile_ms(&values, 90, -1), 1.0);
    assert_eq!(clock::percentile_ms(&[], 50, -1), -1.0);
    assert_eq!(clock::percentile_ms(&[], 50, 5000), 5.0);
    assert_eq!(clock::percentile_ms(&[], 50, 0), 0.0);
}
