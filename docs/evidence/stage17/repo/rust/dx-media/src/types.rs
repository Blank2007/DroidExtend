//! Value types and configuration shared by the capture backends.
//!
//! Every type in this module is re-exported from the crate root; callers
//! normally only need dx_media::MediaConfig and the plain data types.

use std::path::PathBuf;

use dx_core::{DxError, Result};

/// Default location of the bundled native capture executable, relative to
/// MediaConfig::root.
pub const NATIVE_EXE_RELATIVE: &str = "tools/native/DroidCapture.exe";

/// Default location of the bundled ffmpeg executable, relative to
/// MediaConfig::root.
pub const FFMPEG_EXE_RELATIVE: &str = "tools/ffmpeg/bin/ffmpeg.exe";

/// Rectangle, in virtual-screen pixels, that should be captured.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CaptureRect {
    /// Left edge in virtual-screen pixels.
    pub left: i32,
    /// Top edge in virtual-screen pixels.
    pub top: i32,
    /// Width in pixels; 0 means "fall back to the configured frame width".
    pub width: u32,
    /// Height in pixels; 0 means "fall back to the configured frame height".
    pub height: u32,
}

impl CaptureRect {
    /// Creates a rectangle from left, top, width and height.
    #[must_use]
    pub const fn new(left: i32, top: i32, width: u32, height: u32) -> Self {
        Self {
            left,
            top,
            width,
            height,
        }
    }

    /// Returns true when the rectangle has zero width or height (it is unset).
    #[must_use]
    pub const fn is_unset(&self) -> bool {
        self.width == 0 || self.height == 0
    }

    /// Returns true when the rectangle has exactly this size.
    #[must_use]
    pub fn has_size(&self, width: u32, height: u32) -> bool {
        self.width == width && self.height == height
    }
}

/// Which capture backend the caller prefers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BackendPreference {
    /// Pick the best available backend and fall through the list on failure.
    #[default]
    Auto,
    /// The bundled DroidCapture.exe (NVIDIA encoders only).
    Native,
    /// ffmpeg DDAGrab (Desktop Duplication through d3d11va).
    Ddagrab,
    /// ffmpeg gdigrab (GDI desktop capture).
    Gdigrab,
}

impl BackendPreference {
    /// Parses the lower-case spelling: auto, native, ddagrab or gdigrab.
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(Self::Auto),
            "native" => Some(Self::Native),
            "ddagrab" => Some(Self::Ddagrab),
            "gdigrab" => Some(Self::Gdigrab),
            _ => None,
        }
    }

    /// Returns the canonical lower-case spelling.
    #[must_use]
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Native => "native",
            Self::Ddagrab => "ddagrab",
            Self::Gdigrab => "gdigrab",
        }
    }
}

/// Video codec carried in the Annex-B elementary stream.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Codec {
    /// H.264 / AVC.
    #[default]
    H264,
    /// H.265 / HEVC.
    Hevc,
}

impl Codec {
    /// Parses h264 or hevc (case-insensitive; h265 is accepted as HEVC).
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "h264" => Some(Self::H264),
            "hevc" | "h265" => Some(Self::Hevc),
            _ => None,
        }
    }

    /// Returns the canonical lower-case name: h264 or hevc.
    #[must_use]
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::H264 => "h264",
            Self::Hevc => "hevc",
        }
    }

    /// Returns the ffmpeg muxer tag: h264 or hevc.
    #[must_use]
    pub fn ffmpeg_tag(&self) -> &'static str {
        self.as_str()
    }

    /// Returns the DroidCapture.exe --codec flag: h264 or hevc.
    #[must_use]
    pub fn native_flag(&self) -> &'static str {
        self.as_str()
    }

    /// Returns true for HEVC.
    #[must_use]
    pub fn is_hevc(&self) -> bool {
        matches!(self, Self::Hevc)
    }
}

/// Rate-control mode passed to the encoder.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RateControl {
    /// Variable bitrate (capped by a bitrate ceiling).
    #[default]
    Vbr,
    /// Constant bitrate.
    Cbr,
}

impl RateControl {
    /// Parses vbr or cbr (case-insensitive).
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "vbr" => Some(Self::Vbr),
            "cbr" => Some(Self::Cbr),
            _ => None,
        }
    }

    /// Returns the canonical lower-case spelling used by both backends.
    #[must_use]
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Vbr => "vbr",
            Self::Cbr => "cbr",
        }
    }
}

/// Everything needed to start a capture: target rectangle, encoder settings
/// and subprocess tuning.
#[derive(Clone, Debug)]
pub struct MediaConfig {
    /// Repository or installation root; the default exe locations hang off it.
    pub root: PathBuf,
    /// Explicit DroidCapture.exe path (overrides root/tools/native/DroidCapture.exe).
    pub native_exe: Option<PathBuf>,
    /// Explicit ffmpeg.exe path (overrides root/tools/ffmpeg/bin/ffmpeg.exe).
    pub ffmpeg_exe: Option<PathBuf>,
    /// Backend preference (auto falls through the candidate list).
    pub backend: BackendPreference,
    /// ffmpeg encoder name, e.g. h264_nvenc.
    pub encoder: String,
    /// Codec of the produced elementary stream.
    pub codec: Codec,
    /// Capture frame rate in frames per second.
    pub fps: u32,
    /// Requested frame width in pixels.
    pub width: u32,
    /// Requested frame height in pixels.
    pub height: u32,
    /// Capture rectangle; when its width or height is 0 the full frame is used.
    pub rect: CaptureRect,
    /// Optional human-readable display description (ddagrab GPU-name hint).
    pub rect_desc: Option<String>,
    /// Quality parameter (CQ / global_quality / CRF depending on encoder), 1..=51.
    pub quality: u8,
    /// Rate-control mode.
    pub rate_control: RateControl,
    /// Target bitrate in megabits per second.
    pub bitrate_mbps: u32,
    /// GOP length; None means the backend default (infinite GOP for native).
    pub gop: Option<u32>,
    /// Encoder preset; None means the backend default.
    pub preset: Option<String>,
    /// Draw the mouse pointer into the captured image.
    pub draw_mouse: bool,
    /// Enable NVENC spatial AQ (ffmpeg only).
    pub spatial_aq: bool,
    /// Native output adapter index (also default for ddagrab).
    pub adapter: Option<u32>,
    /// Native output index (also default for ddagrab).
    pub output: Option<u32>,
    /// ddagrab adapter index (overrides adapter for ddagrab).
    pub dda_adapter: Option<u32>,
    /// ddagrab output index (overrides output for ddagrab).
    pub dda_output_idx: Option<u32>,
    /// Capacity of the per-backend frame queue (default 6).
    pub queue_capacity: usize,
    /// How long to wait after spawning before declaring the backend started.
    pub startup_wait_ms: u64,
    /// Ask DroidCapture.exe for per-frame verbose metadata on stderr.
    pub native_verbose: bool,
    /// Timeout for a single ddagrab / native probe command.
    pub probe_timeout_ms: u64,
}

impl Default for MediaConfig {
    fn default() -> Self {
        Self {
            root: PathBuf::new(),
            native_exe: None,
            ffmpeg_exe: None,
            backend: BackendPreference::Auto,
            encoder: "h264_nvenc".to_string(),
            codec: Codec::H264,
            fps: 60,
            width: 0,
            height: 0,
            rect: CaptureRect::default(),
            rect_desc: None,
            quality: 20,
            rate_control: RateControl::Vbr,
            bitrate_mbps: 20,
            gop: None,
            preset: None,
            draw_mouse: false,
            spatial_aq: false,
            adapter: None,
            output: None,
            dda_adapter: None,
            dda_output_idx: None,
            queue_capacity: 6,
            startup_wait_ms: 1200,
            native_verbose: true,
            probe_timeout_ms: 8000,
        }
    }
}

fn check_range(name: &str, value: u64, min: u64, max: u64) -> Result<()> {
    if value < min || value > max {
        return Err(DxError::InvalidInput(format!(
            "{name} 超出范围 {min}..={max}（当前 {value}）"
        )));
    }
    Ok(())
}

impl MediaConfig {
    /// Returns the rectangle actually used for capture: the configured rect
    /// unless its width or height is zero, in which case the full frame starts
    /// at (0, 0).
    #[must_use]
    pub fn effective_rect(&self) -> CaptureRect {
        if self.rect.is_unset() {
            CaptureRect::new(0, 0, self.width, self.height)
        } else {
            self.rect
        }
    }

    /// Validates the numeric ranges: width 1..=7680, height 1..=4320,
    /// fps 1..=480, quality 1..=51 and bitrate_mbps 1..=1000.
    pub fn validate(&self) -> Result<()> {
        check_range("width", u64::from(self.width), 1, 7680)?;
        check_range("height", u64::from(self.height), 1, 4320)?;
        check_range("fps", u64::from(self.fps), 1, 480)?;
        check_range("quality", u64::from(self.quality), 1, 51)?;
        check_range("bitrate_mbps", u64::from(self.bitrate_mbps), 1, 1000)?;
        Ok(())
    }

    /// Path of DroidCapture.exe: the explicit override when set, otherwise
    /// root/tools/native/DroidCapture.exe. Existence is not checked here.
    #[must_use]
    pub fn native_exe_path(&self) -> PathBuf {
        match &self.native_exe {
            Some(path) => path.clone(),
            None => self.root.join(NATIVE_EXE_RELATIVE),
        }
    }

    /// Path of ffmpeg.exe: the explicit override when set, otherwise
    /// root/tools/ffmpeg/bin/ffmpeg.exe. Existence is not checked here.
    #[must_use]
    pub fn ffmpeg_exe_path(&self) -> PathBuf {
        match &self.ffmpeg_exe {
            Some(path) => path.clone(),
            None => self.root.join(FFMPEG_EXE_RELATIVE),
        }
    }

    /// True when DroidCapture.exe exists at the resolved path.
    #[must_use]
    pub fn native_exe_exists(&self) -> bool {
        self.native_exe_path().is_file()
    }

    /// True when ffmpeg.exe exists at the resolved path.
    #[must_use]
    pub fn ffmpeg_exe_exists(&self) -> bool {
        self.ffmpeg_exe_path().is_file()
    }
}

/// What start() returns on success: the backend that actually came up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CaptureStarted {
    /// Backend name: native, ddagrab or gdigrab.
    pub backend: String,
    /// Capture width in pixels.
    pub width: u32,
    /// Capture height in pixels.
    pub height: u32,
    /// GPU that produced the captured frames (native / ddagrab only).
    pub gpu: Option<String>,
}

/// One access unit (one encoded picture) handed to the caller.
#[derive(Clone, Debug)]
pub struct CapturedFrame {
    /// Annex-B bytes of the access unit (start codes included).
    pub data: Vec<u8>,
    /// True when the first VCL NAL of the access unit is an IDR/IRAP picture.
    pub keyframe: bool,
    /// Host monotonic clock timestamp in microseconds taken at the AU boundary.
    pub stamp_us: u64,
    /// Native fresh-frame flag from the DroidCapture verbose line.
    pub fresh: Option<bool>,
    /// Native per-frame metadata paired with this access unit (native only).
    pub native: Option<NativeFrameInfo>,
}

/// Per-frame metadata parsed from a DroidCapture.exe verbose line.
#[derive(Clone, Debug, PartialEq)]
pub struct NativeFrameInfo {
    /// Frame number reported by DroidCapture.exe.
    pub frame_index: u64,
    /// Native clock time (microseconds) when the frame was acquired and encoded.
    pub t_out_us: u64,
    /// Encode time reported for the frame, in milliseconds.
    pub enc_ms: f64,
    /// True when Desktop Duplication returned a fresh surface.
    pub fresh: bool,
    /// Byte count of the access unit reported by DroidCapture.exe.
    pub bytes: usize,
    /// Frame width in pixels (configured capture width).
    pub width: u32,
    /// Frame height in pixels (configured capture height).
    pub height: u32,
}

/// One desktop output listed by DroidCapture.exe --list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeOutput {
    /// Adapter index passed as --adapter.
    pub adapter: u32,
    /// Output index passed as --output.
    pub output: u32,
    /// GPU description string.
    pub gpu: String,
    /// Device path, e.g. \\.\DISPLAY1.
    pub device: String,
    /// Output width in pixels.
    pub width: u32,
    /// Output height in pixels.
    pub height: u32,
    /// Output x position in the virtual desktop.
    pub x: i32,
    /// Output y position in the virtual desktop.
    pub y: i32,
    /// Output rectangle as reported by the sidecar.
    pub rect: CaptureRect,
    /// True when the output is attached and can be captured.
    pub attached: bool,
}

/// One DroidCapture.exe perf line (emitted roughly every five seconds).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NativePerfLine {
    /// Frames per second over the measurement window.
    pub fps: f64,
    /// Encoded megabits per second over the measurement window.
    pub mbps: f64,
    /// Encode time p50 in milliseconds.
    pub enc_p50_ms: f64,
    /// Encode time p90 in milliseconds.
    pub enc_p90_ms: f64,
    /// Maximum encode time in milliseconds.
    pub enc_max_ms: f64,
    /// Median acquisition gap in milliseconds.
    pub acq_gap_p50_ms: f64,
    /// Number of repeat acquisitions in the window.
    pub repeats_run: u64,
    /// Longest run of repeat acquisitions.
    pub repeats_max: u64,
    /// Cumulative dropped frames reported by the sidecar.
    pub dropped: u64,
    /// Maximum dropped count in a window.
    pub dropped_max: u64,
}

/// Counters for one backend run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MediaStats {
    /// Access units enqueued since the backend started.
    pub frames: u64,
    /// Total Annex-B bytes enqueued since the backend started.
    pub bytes: u64,
    /// Frames the backend explicitly reported as dropped (native perf only).
    pub dropped: u64,
}

/// Result of one backend attempt made by start().
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackendAttempt {
    /// Backend name tried: native, ddagrab or gdigrab.
    pub backend: String,
    /// True when this attempt produced the running capture.
    pub ok: bool,
    /// Why the attempt failed (None on success).
    pub reason: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_matches_contract() {
        let cfg = MediaConfig::default();
        assert_eq!(cfg.root, PathBuf::new());
        assert_eq!(cfg.backend, BackendPreference::Auto);
        assert_eq!(cfg.encoder, "h264_nvenc");
        assert_eq!(cfg.codec, Codec::H264);
        assert_eq!(cfg.fps, 60);
        assert_eq!((cfg.width, cfg.height), (0, 0));
        assert_eq!(cfg.rect, CaptureRect::default());
        assert_eq!(cfg.quality, 20);
        assert_eq!(cfg.rate_control, RateControl::Vbr);
        assert_eq!(cfg.bitrate_mbps, 20);
        assert_eq!(cfg.gop, None);
        assert_eq!(cfg.preset, None);
        assert!(!cfg.draw_mouse);
        assert!(!cfg.spatial_aq);
        assert_eq!(cfg.adapter, None);
        assert_eq!(cfg.output, None);
        assert_eq!(cfg.dda_adapter, None);
        assert_eq!(cfg.dda_output_idx, None);
        assert_eq!(cfg.queue_capacity, 6);
        assert_eq!(cfg.startup_wait_ms, 1200);
        assert!(cfg.native_verbose);
        assert_eq!(cfg.probe_timeout_ms, 8000);
        assert_eq!(cfg.rect_desc, None);
        assert_eq!(cfg.native_exe, None);
        assert_eq!(cfg.ffmpeg_exe, None);
    }

    #[test]
    fn backend_preference_round_trips() {
        for value in ["auto", "native", "ddagrab", "gdigrab"] {
            let parsed = BackendPreference::parse(value).unwrap();
            assert_eq!(parsed.as_str(), value);
            assert_eq!(
                BackendPreference::parse(value.to_uppercase().as_str()),
                Some(parsed)
            );
            assert_eq!(
                BackendPreference::parse(&format!("  {value} ")),
                Some(parsed)
            );
        }
        assert_eq!(BackendPreference::parse("ffmpeg"), None);
        assert_eq!(BackendPreference::parse(""), None);
        assert_eq!(BackendPreference::default(), BackendPreference::Auto);
    }

    #[test]
    fn codec_spellings_and_flags() {
        assert_eq!(Codec::parse("H264"), Some(Codec::H264));
        assert_eq!(Codec::parse("hevc"), Some(Codec::Hevc));
        assert_eq!(Codec::parse("h265"), Some(Codec::Hevc));
        assert_eq!(Codec::parse("av1"), None);
        assert_eq!(Codec::H264.as_str(), "h264");
        assert_eq!(Codec::Hevc.as_str(), "hevc");
        assert_eq!(Codec::H264.ffmpeg_tag(), "h264");
        assert_eq!(Codec::Hevc.ffmpeg_tag(), "hevc");
        assert_eq!(Codec::H264.native_flag(), "h264");
        assert_eq!(Codec::Hevc.native_flag(), "hevc");
        assert!(!Codec::H264.is_hevc());
        assert!(Codec::Hevc.is_hevc());
        assert_eq!(Codec::default(), Codec::H264);
    }

    #[test]
    fn rate_control_spellings() {
        assert_eq!(RateControl::parse("VBR"), Some(RateControl::Vbr));
        assert_eq!(RateControl::parse("cbr"), Some(RateControl::Cbr));
        assert_eq!(RateControl::parse("crf"), None);
        assert_eq!(RateControl::Vbr.as_str(), "vbr");
        assert_eq!(RateControl::Cbr.as_str(), "cbr");
        assert_eq!(RateControl::default(), RateControl::Vbr);
    }

    #[test]
    fn rect_falls_back_to_full_frame_when_unset() {
        let mut cfg = MediaConfig {
            width: 2560,
            height: 1600,
            fps: 120,
            ..MediaConfig::default()
        };
        assert_eq!(cfg.effective_rect(), CaptureRect::new(0, 0, 2560, 1600));
        cfg.rect = CaptureRect::new(10, 20, 0, 900);
        assert_eq!(cfg.effective_rect(), CaptureRect::new(0, 0, 2560, 1600));
        cfg.rect = CaptureRect::new(10, 20, 800, 600);
        assert_eq!(cfg.effective_rect(), CaptureRect::new(10, 20, 800, 600));
    }

    #[test]
    fn rect_helpers() {
        assert!(CaptureRect::default().is_unset());
        assert!(!CaptureRect::new(0, 0, 10, 20).is_unset());
        assert!(CaptureRect::new(0, 0, 10, 20).has_size(10, 20));
        assert!(!CaptureRect::new(0, 0, 10, 20).has_size(20, 10));
    }

    #[test]
    fn validate_accepts_known_good_config() {
        let cfg = MediaConfig {
            width: 2560,
            height: 1600,
            fps: 120,
            ..MediaConfig::default()
        };
        cfg.validate().expect("default-derived config is valid");
    }

    #[test]
    fn validate_rejects_bad_ranges() {
        let base = || MediaConfig {
            width: 1280,
            height: 720,
            ..MediaConfig::default()
        };
        let cases: Vec<(MediaConfig, &str)> = vec![
            (MediaConfig { width: 0, ..base() }, "width"),
            (
                MediaConfig {
                    width: 7681,
                    ..base()
                },
                "width",
            ),
            (
                MediaConfig {
                    height: 0,
                    ..base()
                },
                "height",
            ),
            (
                MediaConfig {
                    height: 4321,
                    ..base()
                },
                "height",
            ),
            (MediaConfig { fps: 0, ..base() }, "fps"),
            (MediaConfig { fps: 481, ..base() }, "fps"),
            (
                MediaConfig {
                    quality: 0,
                    ..base()
                },
                "quality",
            ),
            (
                MediaConfig {
                    quality: 52,
                    ..base()
                },
                "quality",
            ),
            (
                MediaConfig {
                    bitrate_mbps: 0,
                    ..base()
                },
                "bitrate_mbps",
            ),
            (
                MediaConfig {
                    bitrate_mbps: 1001,
                    ..base()
                },
                "bitrate_mbps",
            ),
        ];
        for (cfg, field) in cases {
            let err = cfg.validate().expect_err("must reject");
            let text = err.to_string();
            assert!(text.contains(field), "error should mention {field}: {text}");
        }
    }

    #[test]
    fn validate_accepts_range_boundaries() {
        for (width, height, fps, quality, bitrate) in [
            (1, 1, 1, 1, 1),
            (7680, 4320, 480, 51, 1000),
            (2560, 1600, 120, 20, 20),
        ] {
            let cfg = MediaConfig {
                width,
                height,
                fps,
                quality,
                bitrate_mbps: bitrate,
                ..MediaConfig::default()
            };
            cfg.validate().expect("boundary must be accepted");
        }
    }

    #[test]
    fn exe_paths_prefer_explicit_override() {
        let cfg = MediaConfig {
            root: PathBuf::from("R"),
            native_exe: Some(PathBuf::from("N.exe")),
            ffmpeg_exe: Some(PathBuf::from("F.exe")),
            ..MediaConfig::default()
        };
        assert_eq!(cfg.native_exe_path(), PathBuf::from("N.exe"));
        assert_eq!(cfg.ffmpeg_exe_path(), PathBuf::from("F.exe"));

        let cfg = MediaConfig {
            root: PathBuf::from("R"),
            ..MediaConfig::default()
        };
        assert_eq!(
            cfg.native_exe_path(),
            PathBuf::from("R/tools/native/DroidCapture.exe")
        );
        assert_eq!(
            cfg.ffmpeg_exe_path(),
            PathBuf::from("R/tools/ffmpeg/bin/ffmpeg.exe")
        );
    }
}
