//! Trace events emitted by the capture pipeline (JSONL, one object per line).

use dx_core::serde_json::{json, Value};

use crate::types::NativePerfLine;

/// One event of the capture trace.
///
/// `to_json` adds the two discriminator fields every trace line carries:
/// `"v": 1` and `"kind"`. The event payload fields match the stage 5
/// contract (3.5). Optional fields are always present and `null` when absent.
#[derive(Clone, Debug, PartialEq)]
pub enum TraceEvent {
    /// One access unit produced by the reader, emitted once when the unit is
    /// enqueued.
    Capture {
        /// Monotonic sequence number, starting at 0 for a `MediaCapture`
        /// and shared by every backend attempt and restart.
        seq: u64,
        /// Backend that produced the unit: `native`, `ddagrab` or `gdigrab`.
        backend: String,
        /// True when the access unit starts with an IDR (or HEVC IRAP) slice.
        keyframe: bool,
        /// Access-unit byte length.
        bytes: usize,
        /// Host monotonic microseconds taken at the access-unit boundary.
        t_stamp_us: u64,
        /// Native: whether the sidecar acquired a fresh frame (false = repeat).
        fresh: Option<bool>,
        /// Native: the sidecar frame number this access unit was paired with.
        native_frame: Option<u64>,
        /// Native: raw `t_out` value from the verbose frame line.
        native_t_out_us: Option<u64>,
        /// Native: encode duration in milliseconds from the verbose frame line.
        enc_ms: Option<f64>,
        /// Native: estimated host-clock moment encoding finished.
        native_t_enc_done_est_us: Option<u64>,
        /// Native: estimated host-clock moment encoding started.
        native_t_enc_start_est_us: Option<u64>,
    },
    /// One `perf ...` line parsed from the native sidecar's stderr.
    NativePerf {
        /// Host monotonic microseconds at which the line was parsed.
        t_us: u64,
        /// The parsed perf window.
        perf: NativePerfLine,
    },
    /// One backend attempt made by `MediaCapture::start`.
    BackendStart {
        /// Candidate backend name.
        backend: String,
        /// Zero-based index of this attempt within one `start` call.
        attempt: u32,
        /// True when the backend started and stayed alive.
        ok: bool,
        /// Failure reason when `ok` is false; None on success.
        reason: Option<String>,
    },
    /// The running backend was stopped (explicitly, or before a restart).
    BackendStop {
        /// Backend name.
        backend: String,
        /// Frames enqueued by this backend over its lifetime.
        frames: u64,
        /// Bytes enqueued by this backend over its lifetime.
        bytes: u64,
        /// Drops reported by the backend (native perf `dropped`), else 0.
        dropped: u64,
    },
}

impl NativePerfLine {
    /// JSON object with the perf window fields, as nested inside
    /// `TraceEvent::NativePerf`.
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({
            "fps": self.fps,
            "mbps": self.mbps,
            "enc_p50_ms": self.enc_p50_ms,
            "enc_p90_ms": self.enc_p90_ms,
            "enc_max_ms": self.enc_max_ms,
            "acq_gap_p50_ms": self.acq_gap_p50_ms,
            "repeats_run": self.repeats_run,
            "repeats_max": self.repeats_max,
            "dropped": self.dropped,
            "dropped_max": self.dropped_max,
        })
    }
}

impl TraceEvent {
    /// The `kind` discriminator written into the JSON line.
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self {
            TraceEvent::Capture { .. } => "capture",
            TraceEvent::NativePerf { .. } => "native_perf",
            TraceEvent::BackendStart { .. } => "backend_start",
            TraceEvent::BackendStop { .. } => "backend_stop",
        }
    }

    /// JSON object for this event: payload fields plus `v: 1` and `kind`.
    #[must_use]
    pub fn to_json(&self) -> Value {
        match self {
            TraceEvent::Capture {
                seq,
                backend,
                keyframe,
                bytes,
                t_stamp_us,
                fresh,
                native_frame,
                native_t_out_us,
                enc_ms,
                native_t_enc_done_est_us,
                native_t_enc_start_est_us,
            } => json!({
                "v": 1,
                "kind": "capture",
                "seq": seq,
                "backend": backend,
                "keyframe": keyframe,
                "bytes": bytes,
                "t_stamp_us": t_stamp_us,
                "fresh": fresh,
                "native_frame": native_frame,
                "native_t_out_us": native_t_out_us,
                "enc_ms": enc_ms,
                "native_t_enc_done_est_us": native_t_enc_done_est_us,
                "native_t_enc_start_est_us": native_t_enc_start_est_us,
            }),
            TraceEvent::NativePerf { t_us, perf } => json!({
                "v": 1,
                "kind": "native_perf",
                "t_us": t_us,
                "perf": perf.to_json(),
            }),
            TraceEvent::BackendStart {
                backend,
                attempt,
                ok,
                reason,
            } => json!({
                "v": 1,
                "kind": "backend_start",
                "backend": backend,
                "attempt": attempt,
                "ok": ok,
                "reason": reason,
            }),
            TraceEvent::BackendStop {
                backend,
                frames,
                bytes,
                dropped,
            } => json!({
                "v": 1,
                "kind": "backend_stop",
                "backend": backend,
                "frames": frames,
                "bytes": bytes,
                "dropped": dropped,
            }),
        }
    }

    /// Compact single-line JSON text for this event, without a newline.
    #[must_use]
    pub fn to_json_string(&self) -> String {
        self.to_json().to_string()
    }

    /// One JSONL record: compact JSON followed by a single `\n`.
    #[must_use]
    pub fn to_json_line(&self) -> String {
        let mut line = self.to_json_string();
        line.push('\n');
        line
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dx_core::serde_json::from_str;

    fn capture_event() -> TraceEvent {
        TraceEvent::Capture {
            seq: 7,
            backend: "native".to_string(),
            keyframe: true,
            bytes: 43210,
            t_stamp_us: 1_000_000_123,
            fresh: Some(true),
            native_frame: Some(41),
            native_t_out_us: Some(999_000_000),
            enc_ms: Some(1.27),
            native_t_enc_done_est_us: Some(1_000_000_000),
            native_t_enc_start_est_us: Some(999_998_730),
        }
    }

    #[test]
    fn capture_json_has_every_contract_field() {
        let v = capture_event().to_json();
        assert_eq!(v["v"], 1);
        assert_eq!(v["kind"], "capture");
        assert_eq!(v["seq"], 7);
        assert_eq!(v["backend"], "native");
        assert_eq!(v["keyframe"], true);
        assert_eq!(v["bytes"], 43210);
        assert_eq!(v["t_stamp_us"], 1_000_000_123u64);
        assert_eq!(v["fresh"], true);
        assert_eq!(v["native_frame"], 41);
        assert_eq!(v["native_t_out_us"], 999_000_000u64);
        assert_eq!(v["enc_ms"], 1.27);
        assert_eq!(v["native_t_enc_done_est_us"], 1_000_000_000u64);
        assert_eq!(v["native_t_enc_start_est_us"], 999_998_730u64);
        let keys = v.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
        assert_eq!(keys.len(), 13, "no unexpected or missing keys: {keys:?}");
    }

    #[test]
    fn capture_json_for_ffmpeg_uses_nulls() {
        let ev = TraceEvent::Capture {
            seq: 0,
            backend: "gdigrab".to_string(),
            keyframe: false,
            bytes: 10,
            t_stamp_us: 5,
            fresh: None,
            native_frame: None,
            native_t_out_us: None,
            enc_ms: None,
            native_t_enc_done_est_us: None,
            native_t_enc_start_est_us: None,
        };
        let v = ev.to_json();
        for key in [
            "fresh",
            "native_frame",
            "native_t_out_us",
            "enc_ms",
            "native_t_enc_done_est_us",
            "native_t_enc_start_est_us",
        ] {
            assert!(v.get(key).is_some(), "{key} must be present");
            assert!(v[key].is_null(), "{key} must be null: {}", v[key]);
        }
        assert_eq!(v["keyframe"], false);
        assert_eq!(ev.kind(), "capture");
        // The text form round-trips and keeps nulls.
        let parsed: Value = from_str(&ev.to_json_string()).unwrap();
        assert_eq!(parsed, v);
    }

    #[test]
    fn native_perf_json_nests_the_perf_object() {
        let perf = NativePerfLine {
            fps: 119.8,
            mbps: 19.75,
            enc_p50_ms: 1.10,
            enc_p90_ms: 1.90,
            enc_max_ms: 3.25,
            acq_gap_p50_ms: 8.33,
            repeats_run: 2,
            repeats_max: 4,
            dropped: 3,
            dropped_max: 7,
        };
        let ev = TraceEvent::NativePerf { t_us: 123, perf };
        assert_eq!(ev.kind(), "native_perf");
        let v = ev.to_json();
        assert_eq!(v["v"], 1);
        assert_eq!(v["kind"], "native_perf");
        assert_eq!(v["t_us"], 123);
        assert_eq!(v["perf"]["fps"], 119.8);
        assert_eq!(v["perf"]["mbps"], 19.75);
        assert_eq!(v["perf"]["enc_p50_ms"], 1.10);
        assert_eq!(v["perf"]["enc_p90_ms"], 1.90);
        assert_eq!(v["perf"]["enc_max_ms"], 3.25);
        assert_eq!(v["perf"]["acq_gap_p50_ms"], 8.33);
        assert_eq!(v["perf"]["repeats_run"], 2);
        assert_eq!(v["perf"]["repeats_max"], 4);
        assert_eq!(v["perf"]["dropped"], 3);
        assert_eq!(v["perf"]["dropped_max"], 7);
        assert_eq!(v["perf"].as_object().unwrap().len(), 10);
    }

    #[test]
    fn backend_start_and_stop_json() {
        let start = TraceEvent::BackendStart {
            backend: "native".to_string(),
            attempt: 0,
            ok: false,
            reason: Some("access lost".to_string()),
        };
        assert_eq!(start.kind(), "backend_start");
        let v = start.to_json();
        assert_eq!(v["v"], 1);
        assert_eq!(v["kind"], "backend_start");
        assert_eq!(v["backend"], "native");
        assert_eq!(v["attempt"], 0);
        assert_eq!(v["ok"], false);
        assert_eq!(v["reason"], "access lost");

        let ok = TraceEvent::BackendStart {
            backend: "gdigrab".to_string(),
            attempt: 2,
            ok: true,
            reason: None,
        };
        assert!(ok.to_json()["reason"].is_null());
        assert_eq!(ok.to_json()["attempt"], 2);

        let stop = TraceEvent::BackendStop {
            backend: "gdigrab".to_string(),
            frames: 480,
            bytes: 1_000_000,
            dropped: 0,
        };
        assert_eq!(stop.kind(), "backend_stop");
        let v = stop.to_json();
        assert_eq!(v["v"], 1);
        assert_eq!(v["kind"], "backend_stop");
        assert_eq!(v["backend"], "gdigrab");
        assert_eq!(v["frames"], 480);
        assert_eq!(v["bytes"], 1_000_000);
        assert_eq!(v["dropped"], 0);
    }

    #[test]
    fn lines_are_single_json_objects_with_trailing_newline() {
        let line = capture_event().to_json_line();
        assert!(line.ends_with('\n'));
        assert_eq!(line.matches('\n').count(), 1);
        assert!(!line.trim_end().contains('\n'));
        assert!(!capture_event().to_json_string().ends_with('\n'));
        let parsed: Value = from_str(line.trim_end()).unwrap();
        assert_eq!(parsed["kind"], "capture");
        assert_eq!(parsed["v"], 1);
    }

    #[test]
    fn non_finite_floats_become_null_instead_of_invalid_json() {
        let ev = TraceEvent::Capture {
            seq: 0,
            backend: "native".to_string(),
            keyframe: false,
            bytes: 0,
            t_stamp_us: 0,
            fresh: Some(false),
            native_frame: Some(0),
            native_t_out_us: Some(0),
            enc_ms: Some(f64::NAN),
            native_t_enc_done_est_us: None,
            native_t_enc_start_est_us: None,
        };
        let text = ev.to_json_string();
        assert!(!text.contains("NaN"));
        let parsed: Value = from_str(&text).unwrap();
        assert!(parsed["enc_ms"].is_null());
    }

    #[test]
    fn reason_with_quotes_and_backslashes_round_trips() {
        let ev = TraceEvent::BackendStart {
            backend: "native".to_string(),
            attempt: 1,
            ok: false,
            reason: Some("找不到输出 \"DISPLAY1\" \\ path\nline two".to_string()),
        };
        let text = ev.to_json_string();
        assert!(!text.contains('\n'));
        let parsed: Value = from_str(&text).unwrap();
        assert_eq!(
            parsed["reason"],
            "找不到输出 \"DISPLAY1\" \\ path\nline two"
        );
    }
}
