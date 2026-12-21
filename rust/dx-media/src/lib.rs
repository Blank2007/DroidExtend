//! dx-media -- capture and encoding orchestration: DroidCapture.exe and ffmpeg subprocesses,
//! argument assembly, bounded queues and backpressure, per-AU timestamps, IDR requests and crash recovery.
//!
//! Stage 5 ports the old host capture pipeline (host/capture.py):
//! * annexb: Annex-B start-code scanning and access-unit splitting (H.264 / HEVC)
//! * types: configuration, capture descriptors and statistics
//! * native: DroidCapture.exe --list / --verbose line parsing and argv
//! * ffmpeg: ffmpeg argv for nvenc/amf/qsv/x264/x265/svt-av1 over ddagrab or gdigrab
//!   plus ddagrab output probing
//! * perf: mapping the native sidecar clock onto the host monotonic clock
//! * trace: JSONL trace events (capture, native_perf, backend_start, backend_stop)
//! * capture: process backends, bounded frame queue, MediaCapture fallback orchestration

pub mod annexb;
pub mod capture;
pub mod ffmpeg;
pub mod native;
pub mod perf;
pub mod trace;
pub mod types;

pub use annexb::{split_access_units, start_codes, AnnexBSplitter, RawUnit};
pub use capture::{
    CaptureBackend, MediaCapture, MediaLog, ProcessBackend, TraceSink, NATIVE_UNAVAILABLE_NOTICE,
};
pub use ffmpeg::{
    ddagrab_probe_args, ddagrab_reason, describe_ddagrab_outputs, detect_ddagrab_adapters,
    detect_ddagrab_outputs, encoder_kind, ffmpeg_args, ffmpeg_command, gpu_vendor,
    is_hardware_encoder, parse_adapter_device, parse_showinfo_size, pick_ddagrab_output,
    probe_ddagrab_output, DdagrabOutput, DdagrabSweep, EncoderKind, FfmpegInput, GpuVendor,
    NVENC_PRESETS, X264_PRESETS, X265_PRESETS,
};
pub use native::{
    describe_native_outputs, native_args, native_command, native_list_command, native_preset,
    parse_native_frame_line, parse_native_list, parse_native_output_line, parse_native_perf_line,
    pick_native_output, NativeFrameLine,
};
pub use perf::{enc_us, NativeClockAligner};
pub use trace::TraceEvent;
pub use types::{
    BackendAttempt, BackendPreference, CaptureRect, CaptureStarted, CapturedFrame, Codec,
    MediaConfig, MediaStats, NativeFrameInfo, NativeOutput, NativePerfLine, RateControl,
    FFMPEG_EXE_RELATIVE, NATIVE_EXE_RELATIVE,
};

/// Cargo package name.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

/// Single-line summary of the crate's responsibilities.
pub const RESPONSIBILITY: &str = "Capture and encoding orchestration: DroidCapture.exe and ffmpeg subprocesses, argument assembly, bounded queues and backpressure, per-AU timestamps, IDR requests and crash recovery.";

/// Workspace version, inherited from [workspace.package] through dx-core.
pub const VERSION: &str = dx_core::VERSION;

/// Returns the workspace version shared by every crate.
#[must_use]
pub fn version() -> &'static str {
    VERSION
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crate_name_matches_cargo() {
        assert_eq!(CRATE_NAME, env!("CARGO_PKG_NAME"));
        assert_eq!(CRATE_NAME, "dx-media");
    }

    #[test]
    fn version_matches_package_and_core() {
        assert_eq!(version(), VERSION);
        assert_eq!(VERSION, env!("CARGO_PKG_VERSION"));
        assert_eq!(VERSION, dx_core::VERSION);
    }

    #[test]
    fn responsibility_is_not_empty() {
        assert!(!RESPONSIBILITY.trim().is_empty());
    }
}
