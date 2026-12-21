//! ffmpeg command-line construction (nvenc/amf/qsv/x264/x265/svt-av1 over
//! ddagrab or gdigrab) and ddagrab output probing.

use std::collections::HashSet;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::types::{CaptureRect, MediaConfig, RateControl};

/// Accepted NVENC preset names for the ffmpeg path (P1 fastest .. P7 slowest).
pub const NVENC_PRESETS: [&str; 7] = ["p1", "p2", "p3", "p4", "p5", "p6", "p7"];
/// Preset names accepted by x264, x265 and the qsv software-style preset option.
pub const X264_PRESETS: [&str; 6] = [
    "ultrafast",
    "superfast",
    "veryfast",
    "faster",
    "fast",
    "medium",
];
/// Preset names accepted by x265 (same list as x264 here).
pub const X265_PRESETS: [&str; 6] = X264_PRESETS;

/// Which family of ffmpeg encoder options an encoder name selects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EncoderKind {
    /// NVIDIA NVENC (names ending in _nvenc).
    Nvenc,
    /// AMD AMF (names ending in _amf).
    Amf,
    /// Intel Quick Sync (names ending in _qsv).
    Qsv,
    /// CPU libx265.
    X265,
    /// CPU SVT-AV1.
    SvtAv1,
    /// CPU libx264 and the fallback for unknown encoder names (as in the old host).
    X264,
}

impl EncoderKind {
    /// Classifies an ffmpeg encoder name by its family suffix. Unknown names
    /// fall back to the x264 option set, matching the old host.
    #[must_use]
    pub fn from_encoder(encoder: &str) -> Self {
        if encoder.ends_with("_nvenc") {
            EncoderKind::Nvenc
        } else if encoder.ends_with("_amf") {
            EncoderKind::Amf
        } else if encoder.ends_with("_qsv") {
            EncoderKind::Qsv
        } else if encoder == "libx265" {
            EncoderKind::X265
        } else if encoder == "libsvtav1" {
            EncoderKind::SvtAv1
        } else {
            EncoderKind::X264
        }
    }

    /// Short family name (nvenc, amf, qsv, x264, x265, svtav1).
    #[must_use]
    pub fn as_str(&self) -> &'static str {
        match self {
            EncoderKind::Nvenc => "nvenc",
            EncoderKind::Amf => "amf",
            EncoderKind::Qsv => "qsv",
            EncoderKind::X264 => "x264",
            EncoderKind::X265 => "x265",
            EncoderKind::SvtAv1 => "svtav1",
        }
    }

    /// True for the hardware families (nvenc, amf, qsv). Only they can take
    /// hardware frames straight from ddagrab and only they enable the
    /// native DroidCapture path.
    #[must_use]
    pub fn is_hardware(&self) -> bool {
        matches!(
            self,
            EncoderKind::Nvenc | EncoderKind::Amf | EncoderKind::Qsv
        )
    }

    /// The GPU vendor whose hardware encoder this family uses (None for the
    /// software codecs). Used to pick a ddagrab capture adapter that matches
    /// the encoder and to detect cross-GPU captures.
    #[must_use]
    pub fn preferred_vendor(&self) -> Option<GpuVendor> {
        match self {
            EncoderKind::Nvenc => Some(GpuVendor::Nvidia),
            EncoderKind::Amf => Some(GpuVendor::Amd),
            EncoderKind::Qsv => Some(GpuVendor::Intel),
            EncoderKind::X264 | EncoderKind::X265 | EncoderKind::SvtAv1 => None,
        }
    }
}

/// GPU vendor inferred from an adapter name (for encoder/GPU pairing).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GpuVendor {
    /// NVIDIA (NVENC).
    Nvidia,
    /// AMD (AMF).
    Amd,
    /// Intel (QSV).
    Intel,
    /// Not recognised or not available.
    Other,
}

/// Classifies a GPU adapter name such as "NVIDIA GeForce RTX 5070 Laptop
/// GPU" or "AMD Radeon(TM) 610M" by its vendor.
#[must_use]
pub fn gpu_vendor(name: &str) -> GpuVendor {
    let lower = name.to_ascii_lowercase();
    if ["nvidia", "geforce", "quadro", "rtx", "gtx"]
        .iter()
        .any(|needle| lower.contains(needle))
    {
        GpuVendor::Nvidia
    } else if ["amd", "radeon", "ati "]
        .iter()
        .any(|needle| lower.contains(needle))
    {
        GpuVendor::Amd
    } else if ["intel", "iris", "uhd graphics", "arc "]
        .iter()
        .any(|needle| lower.contains(needle))
    {
        GpuVendor::Intel
    } else {
        GpuVendor::Other
    }
}

/// Convenience wrapper: EncoderKind::from_encoder.
#[must_use]
pub fn encoder_kind(encoder: &str) -> EncoderKind {
    EncoderKind::from_encoder(encoder)
}

/// True when the encoder belongs to a hardware family (nvenc/amf/qsv).
#[must_use]
pub fn is_hardware_encoder(encoder: &str) -> bool {
    EncoderKind::from_encoder(encoder).is_hardware()
}

/// The ffmpeg input side: either GDI desktop capture at the configured rect or
/// one probed/explicit ddagrab output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FfmpegInput {
    /// gdigrab captures the rect by desktop offset and size.
    Gdigrab,
    /// ddagrab captures a whole DXGI output; native_size is its size when
    /// known (a different size switches on the download+scale filter chain).
    Ddagrab {
        /// DXGI adapter index passed to -init_hw_device d3d11va=gpu:A.
        adapter: u32,
        /// Output index passed to ddagrab=output_idx=I.
        output_idx: u32,
        /// Native width/height of that output, if known.
        native_size: Option<(u32, u32)>,
        /// Adapter holding the encoder's hardware device when it differs from
        /// the capture adapter. None means the encoder runs on the capture
        /// adapter itself (single-device path, as on a single-GPU machine).
        encoder_adapter: Option<u32>,
    },
}

fn validate_preset(preset: Option<&str>, allowed: &[&str], default: &str) -> String {
    match preset.map(str::trim).filter(|p| !p.is_empty()) {
        Some(p) if allowed.contains(&p) => p.to_string(),
        _ => default.to_string(),
    }
}

/// Builds the ffmpeg argument list (without the executable) for the given input.
#[must_use]
pub fn ffmpeg_args(config: &MediaConfig, input: &FfmpegInput) -> Vec<String> {
    let w = config.width;
    let h = config.height;
    let fps = config.fps.max(1);
    let bitrate = format!("{}M", config.bitrate_mbps.max(1));
    let q = config.quality.clamp(1, 51).to_string();
    // Old host: an explicit non-zero gop wins; None or 0 means one second.
    let gop = match config.gop {
        Some(g) if g > 0 => g.to_string(),
        _ => fps.to_string(),
    };
    let mouse = if config.draw_mouse { "1" } else { "0" };
    let cbr = config.rate_control == RateControl::Cbr;
    let encoder = config.encoder.as_str();
    let kind = EncoderKind::from_encoder(encoder);

    let mut cmd: Vec<String> = ["-hide_banner", "-loglevel", "error", "-nostats"]
        .iter()
        .map(|s| (*s).to_string())
        .collect();

    match input {
        FfmpegInput::Ddagrab {
            adapter,
            output_idx,
            native_size,
            encoder_adapter,
        } => {
            // NVENC on the same adapter can consume ddagrab's D3D11 frames
            // directly (zero-copy passthrough). Every other combination --
            // AMF/QSV, or an encoder on a different GPU than the captured
            // output -- must download the BGRA frames to system memory and
            // convert to NV12 first; AMF rejects the bgra hardware frames
            // ("Format of input frames context (bgra) is not supported by
            // AMF") and a cross-GPU encoder cannot open a session on the
            // capture device.
            let encoder_adapter = encoder_adapter.filter(|_| kind.is_hardware());
            let same_device = encoder_adapter.map_or(true, |e| e == *adapter);
            let passthrough = kind == EncoderKind::Nvenc && same_device;
            if same_device {
                cmd.push("-init_hw_device".to_string());
                cmd.push(format!("d3d11va=gpu:{adapter}"));
                cmd.push("-filter_hw_device".to_string());
                cmd.push("gpu".to_string());
            } else {
                let enc = encoder_adapter.unwrap_or(*adapter);
                cmd.push("-init_hw_device".to_string());
                cmd.push(format!("d3d11va=cap:{adapter}"));
                cmd.push("-init_hw_device".to_string());
                match kind {
                    EncoderKind::Nvenc => cmd.push(format!("cuda=enc:{enc}")),
                    _ => cmd.push(format!("d3d11va=enc:{enc}")),
                }
                cmd.push("-filter_hw_device".to_string());
                cmd.push("cap".to_string());
            }
            cmd.push("-f".to_string());
            cmd.push("lavfi".to_string());
            cmd.push("-i".to_string());
            cmd.push(format!(
                "ddagrab=output_idx={output_idx}:framerate={fps}:draw_mouse={mouse}"
            ));
            // Drop the duplication API's all-black priming frame and resize only
            // when the picked output is not already the size we asked for
            // (scale cannot touch D3D11 frames, so the fallback downloads first).
            let drops = "select=gt(n\\,0)";
            let filter = if passthrough {
                match native_size {
                    Some((nw, nh)) if *nw == w && *nh == h => drops.to_string(),
                    Some(_) => format!("hwdownload,format=bgra,scale={w}:{h},format=nv12,{drops}"),
                    None => drops.to_string(),
                }
            } else {
                match native_size {
                    Some((nw, nh)) if *nw == w && *nh == h => {
                        format!("hwdownload,format=bgra,format=nv12,{drops}")
                    }
                    Some(_) => {
                        format!("hwdownload,format=bgra,scale={w}:{h},format=nv12,{drops}")
                    }
                    None => format!("hwdownload,format=bgra,format=nv12,{drops}"),
                }
            };
            cmd.push("-vf".to_string());
            cmd.push(filter);
        }
        FfmpegInput::Gdigrab => {
            cmd.extend([
                "-f".to_string(),
                "gdigrab".to_string(),
                "-framerate".to_string(),
                fps.to_string(),
                "-draw_mouse".to_string(),
                mouse.to_string(),
                "-offset_x".to_string(),
                config.rect.left.to_string(),
                "-offset_y".to_string(),
                config.rect.top.to_string(),
                "-video_size".to_string(),
                format!("{w}x{h}"),
                "-i".to_string(),
                "desktop".to_string(),
                "-vf".to_string(),
                format!("fps={fps}"),
            ]);
        }
    }

    cmd.push("-c:v".to_string());
    cmd.push(encoder.to_string());

    let ceiling = vec![
        "-b:v".to_string(),
        bitrate.clone(),
        "-maxrate".to_string(),
        bitrate.clone(),
        "-bufsize".to_string(),
        bitrate.clone(),
    ];
    let profile = if config.codec.is_hevc() {
        "main"
    } else {
        "high"
    };
    let prof_args = ["-profile:v".to_string(), profile.to_string()];
    let push = |cmd: &mut Vec<String>, items: &[String]| cmd.extend(items.iter().cloned());

    match kind {
        EncoderKind::Nvenc => {
            let preset = validate_preset(config.preset.as_deref(), &NVENC_PRESETS, "p4");
            let mut ctl = if cbr {
                vec!["-rc".to_string(), "cbr".to_string()]
            } else {
                vec![
                    "-rc".to_string(),
                    "vbr".to_string(),
                    "-cq".to_string(),
                    q.clone(),
                ]
            };
            ctl.extend(ceiling.iter().cloned());
            let mut tail: Vec<String> = vec![
                "-preset".to_string(),
                preset,
                "-tune".to_string(),
                "ll".to_string(),
            ];
            tail.extend(ctl);
            tail.extend(
                ["-g", &gop, "-bf", "0", "-zerolatency", "1", "-delay", "0"]
                    .iter()
                    .map(|s| (*s).to_string()),
            );
            tail.extend(prof_args.iter().cloned());
            if !config.codec.is_hevc() {
                // Four concurrent surfaces, not eight (old host comment): less
                // encoder buffering in front of the socket.
                tail.extend(
                    ["-aud", "0", "-surfaces", "4"]
                        .iter()
                        .map(|s| (*s).to_string()),
                );
            }
            if config.spatial_aq {
                tail.extend(["-spatial-aq", "1"].iter().map(|s| (*s).to_string()));
            }
            push(&mut cmd, &tail);
        }
        EncoderKind::Amf => {
            let mut ctl = vec![
                "-rc".to_string(),
                if cbr {
                    "cbr".to_string()
                } else {
                    "vbr_peak".to_string()
                },
            ];
            ctl.extend(ceiling.iter().cloned());
            if !cbr {
                ctl.extend(["-qp_i", &q, "-qp_p", &q].iter().map(|s| (*s).to_string()));
            }
            let mut tail: Vec<String> = vec![
                "-usage".to_string(),
                "ultralowlatency".to_string(),
                "-quality".to_string(),
                "speed".to_string(),
            ];
            tail.extend(ctl);
            tail.extend(["-g", &gop, "-bf", "0"].iter().map(|s| (*s).to_string()));
            tail.extend(prof_args.iter().cloned());
            push(&mut cmd, &tail);
        }
        EncoderKind::Qsv => {
            let preset = validate_preset(config.preset.as_deref(), &X264_PRESETS, "veryfast");
            let mut ctl = if cbr {
                vec![
                    "-b:v".to_string(),
                    bitrate.clone(),
                    "-maxrate".to_string(),
                    bitrate.clone(),
                ]
            } else {
                vec!["-global_quality".to_string(), q.clone()]
            };
            ctl.extend(["-look_ahead".to_string(), "0".to_string()]);
            let mut tail: Vec<String> = vec!["-preset".to_string(), preset];
            tail.extend(ctl);
            tail.extend(["-g", &gop, "-bf", "0"].iter().map(|s| (*s).to_string()));
            tail.extend(prof_args.iter().cloned());
            push(&mut cmd, &tail);
        }
        EncoderKind::X265 => {
            let preset = validate_preset(config.preset.as_deref(), &X265_PRESETS, "veryfast");
            let mut ctl = if cbr {
                ceiling.clone()
            } else {
                vec![
                    "-crf".to_string(),
                    q.clone(),
                    "-maxrate".to_string(),
                    bitrate.clone(),
                    "-bufsize".to_string(),
                    bitrate.clone(),
                ]
            };
            let mut tail: Vec<String> = vec![
                "-preset".to_string(),
                preset,
                "-tune".to_string(),
                "zerolatency".to_string(),
            ];
            tail.append(&mut ctl);
            tail.extend(["-g", &gop, "-bf", "0"].iter().map(|s| (*s).to_string()));
            tail.extend(prof_args.iter().cloned());
            tail.extend(
                ["-x265-params", "repeat-headers=1:scenecut=0:rc-lookahead=0"]
                    .iter()
                    .map(|s| (*s).to_string()),
            );
            push(&mut cmd, &tail);
        }
        EncoderKind::SvtAv1 => {
            let ctl = if cbr {
                ceiling.clone()
            } else {
                vec!["-crf".to_string(), q.clone()]
            };
            let mut tail: Vec<String> = vec![
                "-preset".to_string(),
                "10".to_string(),
                "-g".to_string(),
                gop.clone(),
                "-svtav1-params".to_string(),
                "rc=1:pred-struct=1".to_string(),
            ];
            tail.extend(ctl);
            push(&mut cmd, &tail);
        }
        EncoderKind::X264 => {
            let preset = validate_preset(config.preset.as_deref(), &X264_PRESETS, "veryfast");
            let mut ctl = if cbr {
                ceiling.clone()
            } else {
                vec![
                    "-crf".to_string(),
                    q.clone(),
                    "-maxrate".to_string(),
                    bitrate.clone(),
                    "-bufsize".to_string(),
                    bitrate.clone(),
                ]
            };
            let mut tail: Vec<String> = vec![
                "-preset".to_string(),
                preset,
                "-tune".to_string(),
                "zerolatency".to_string(),
            ];
            tail.append(&mut ctl);
            tail.extend(["-g", &gop, "-bf", "0"].iter().map(|s| (*s).to_string()));
            tail.extend(prof_args.iter().cloned());
            tail.extend(
                ["-x264-params", "repeat-headers=1:scenecut=0:rc-lookahead=0"]
                    .iter()
                    .map(|s| (*s).to_string()),
            );
            push(&mut cmd, &tail);
        }
    }

    if matches!(input, FfmpegInput::Gdigrab) {
        cmd.push("-pix_fmt".to_string());
        cmd.push("yuv420p".to_string());
    }
    cmd.push("-f".to_string());
    cmd.push(config.codec.ffmpeg_tag().to_string());
    cmd.push("-flush_packets".to_string());
    cmd.push("1".to_string());
    cmd.push("-".to_string());
    cmd
}

/// Complete argv for ffmpeg, starting with the executable path.
#[must_use]
pub fn ffmpeg_command(exe: &Path, config: &MediaConfig, input: &FfmpegInput) -> Vec<String> {
    let mut argv = vec![exe.to_string_lossy().into_owned()];
    argv.extend(ffmpeg_args(config, input));
    argv
}

// ---------------------------------------------------------------------------
// ddagrab probing
// ---------------------------------------------------------------------------

/// One DXGI output discovered by a one-frame ddagrab probe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DdagrabOutput {
    /// DXGI adapter index.
    pub adapter: u32,
    /// Output index on that adapter.
    pub output_idx: u32,
    /// Width of the output as reported by ffmpeg's showinfo filter.
    pub width: u32,
    /// Height of the output as reported by ffmpeg's showinfo filter.
    pub height: u32,
    /// GPU name read from ffmpeg's "Using device" line, when present.
    pub gpu: Option<String>,
}

/// Result of one ddagrab sweep over adapters and outputs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DdagrabSweep {
    /// Probed outputs that produced a frame.
    pub outputs: Vec<DdagrabOutput>,
    /// Adapters that exist: index and GPU name.
    pub adapters: Vec<(u32, String)>,
    /// One human-readable line per failed probe.
    pub errors: Vec<String>,
}

/// Number of adapters swept (0..=7).
pub const MAX_DDA_ADAPTERS: u32 = 8;
/// Number of outputs swept per adapter (0..=7).
pub const MAX_DDA_OUTPUTS: u32 = 8;
/// Consecutive failed output probes after which an adapter's remaining outputs
/// are not probed (same rule as the old host).
pub const DDA_MISSES_BEFORE_STOP: u32 = 3;

/// argv for one one-frame ddagrab probe on adapter / output_idx.
#[must_use]
pub fn ddagrab_probe_args(exe: &Path, adapter: u32, output_idx: u32) -> Vec<String> {
    let mut argv = vec![exe.to_string_lossy().into_owned()];
    argv.extend([
        "-hide_banner".to_string(),
        "-loglevel".to_string(),
        "verbose".to_string(),
        "-nostdin".to_string(),
        "-init_hw_device".to_string(),
        format!("d3d11va=gpu:{adapter}"),
        "-filter_hw_device".to_string(),
        "gpu".to_string(),
        "-f".to_string(),
        "lavfi".to_string(),
        "-i".to_string(),
        format!("ddagrab=output_idx={output_idx}:framerate=30:draw_mouse=0"),
        "-vf".to_string(),
        "hwdownload,format=bgra,showinfo".to_string(),
        "-frames:v".to_string(),
        "1".to_string(),
        "-f".to_string(),
        "null".to_string(),
        "-".to_string(),
    ]);
    argv
}

fn is_hex4(s: &str) -> bool {
    s.len() == 4 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Parses ffmpeg's "Using device VVVV:DDDD (GPU name)" line.
/// Returns (vendor:device lower-case, GPU name).
#[must_use]
pub fn parse_adapter_device(stderr: &str) -> Option<(String, String)> {
    let line = stderr.lines().find(|l| l.contains("Using device "))?;
    let rest = line.split_once("Using device ")?.1.trim_start();
    let mut parts = rest.splitn(2, ' ');
    let id = parts.next()?.trim();
    let (vendor, device) = id.split_once(':')?;
    if !is_hex4(vendor) || !is_hex4(device) {
        return None;
    }
    let tail = parts.next().unwrap_or("").trim();
    let name = match tail.strip_prefix('(') {
        Some(inner) => match inner.rfind(')') {
            Some(k) => &inner[..k],
            None => inner,
        },
        None => tail,
    };
    Some((
        format!(
            "{}:{}",
            vendor.to_ascii_lowercase(),
            device.to_ascii_lowercase()
        ),
        name.trim().to_string(),
    ))
}

/// Parses the frame size out of a showinfo log line (s:2560x1600).
#[must_use]
pub fn parse_showinfo_size(stderr: &str) -> Option<(u32, u32)> {
    for line in stderr.lines() {
        let mut rest = line;
        while let Some(pos) = rest.find("s:") {
            let after = &rest[pos + 2..];
            let bytes = after.as_bytes();
            let mut i = 0;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if i > 0 && i < bytes.len() && (bytes[i] == b'x' || bytes[i] == b'X') {
                let w = &after[..i];
                let mut j = i + 1;
                while j < bytes.len() && bytes[j].is_ascii_digit() {
                    j += 1;
                }
                if j > i + 1 {
                    if let (Ok(w), Ok(h)) = (w.parse::<u32>(), after[i + 1..j].parse::<u32>()) {
                        if w > 0 && h > 0 {
                            return Some((w, h));
                        }
                    }
                }
            }
            rest = after;
        }
    }
    None
}

/// Picks the one line of a failed ffmpeg run that best explains it, the way
/// the old host did: a ddagrab error line, else any error line, else the last
/// line. Truncated to 160 characters.
#[must_use]
pub fn ddagrab_reason(stderr: &str) -> String {
    let lines: Vec<&str> = stderr
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let pick = lines
        .iter()
        .find(|l| {
            l.contains("ddagrab")
                && (l.contains("ailed") || l.contains("rror") || l.contains("not"))
        })
        .or_else(|| {
            lines
                .iter()
                .find(|l| l.contains("iled") || l.contains("rror"))
        })
        .or_else(|| lines.last());
    match pick {
        Some(line) => line.chars().take(160).collect(),
        None => "没有 stderr 输出".to_string(),
    }
}

/// Formats a ddagrab sweep for the log (one line, grouped by adapter).
#[must_use]
pub fn describe_ddagrab_outputs(outputs: &[DdagrabOutput], adapters: &[(u32, String)]) -> String {
    if outputs.is_empty() {
        return "无".to_string();
    }
    let mut order: Vec<u32> = Vec::new();
    for o in outputs {
        if !order.contains(&o.adapter) {
            order.push(o.adapter);
        }
    }
    let mut parts = Vec::new();
    for a in order {
        let gpu = adapters
            .iter()
            .find(|(i, _)| *i == a)
            .map(|(_, n)| n.clone())
            .or_else(|| {
                outputs
                    .iter()
                    .find(|o| o.adapter == a)
                    .and_then(|o| o.gpu.clone())
            });
        let head = match gpu {
            Some(name) if !name.is_empty() => format!("显卡{a} \"{name}\""),
            _ => format!("显卡{a}"),
        };
        let items: Vec<String> = outputs
            .iter()
            .filter(|o| o.adapter == a)
            .map(|o| format!("#{}={}x{}", o.output_idx, o.width, o.height))
            .collect();
        parts.push(format!("{head} {}", items.join(", ")));
    }
    parts.join(" | ")
}

/// Picks the ddagrab output for a rect: the single output whose probed size
/// equals the rect size. None when no output has that size or when several do
/// (never guesses output 0).
#[must_use]
pub fn pick_ddagrab_output(outputs: &[DdagrabOutput], rect: CaptureRect) -> Option<usize> {
    let same: Vec<usize> = outputs
        .iter()
        .enumerate()
        .filter(|(_, o)| o.width == rect.width && o.height == rect.height)
        .map(|(i, _)| i)
        .collect();
    if same.len() == 1 {
        Some(same[0])
    } else {
        None
    }
}

fn apply_no_window(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: no console flash for the probe processes.
        cmd.creation_flags(0x0800_0000);
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}

struct ProbeRun {
    status: Option<i32>,
    stderr: String,
    timed_out: bool,
}

/// Runs a command to completion or timeout (kills the child at the deadline)
/// and returns its exit code and stderr text.
fn run_probe(argv: &[String], timeout: Duration) -> Result<ProbeRun, String> {
    let Some((exe, args)) = argv.split_first() else {
        return Err("探测命令为空".to_string());
    };
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    apply_no_window(&mut cmd);
    let mut child = cmd.spawn().map_err(|e| format!("无法启动 ffmpeg: {e}"))?;
    let stderr_pipe = child.stderr.take();
    let stdout_pipe = child.stdout.take();
    let err_reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut s) = stderr_pipe {
            use std::io::Read;
            let _ = s.read_to_end(&mut buf);
        }
        buf
    });
    let out_reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut s) = stdout_pipe {
            use std::io::Read;
            let _ = s.read_to_end(&mut buf);
        }
        buf
    });
    let deadline = Instant::now() + timeout;
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st.code(),
            Ok(None) => {
                if Instant::now() >= deadline {
                    timed_out = true;
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(_) => break None,
        }
    };
    let stderr_buf = err_reader.join().unwrap_or_default();
    let _stdout_buf = out_reader.join().unwrap_or_default();
    Ok(ProbeRun {
        status,
        stderr: String::from_utf8_lossy(&stderr_buf).into_owned(),
        timed_out,
    })
}

#[derive(Clone, Debug)]
struct ProbeDetail {
    adapter: u32,
    output_idx: u32,
    device: Option<(String, String)>,
    size: Option<(u32, u32)>,
    ok: bool,
    error: Option<String>,
}

fn probe_detail(exe: &Path, adapter: u32, output_idx: u32, timeout: Duration) -> ProbeDetail {
    let argv = ddagrab_probe_args(exe, adapter, output_idx);
    let mut detail = ProbeDetail {
        adapter,
        output_idx,
        device: None,
        size: None,
        ok: false,
        error: None,
    };
    match run_probe(&argv, timeout) {
        Err(e) => detail.error = Some(e),
        Ok(run) => {
            detail.device = parse_adapter_device(&run.stderr);
            detail.size = parse_showinfo_size(&run.stderr);
            if run.timed_out {
                detail.error = Some(format!(
                    "ddagrab 探测超时（{} ms，adapter {adapter} output {output_idx}）",
                    timeout.as_millis()
                ));
            } else if run.status == Some(0) {
                if detail.size.is_some() {
                    detail.ok = true;
                } else {
                    detail.error = Some("探测成功但没有 showinfo 尺寸行".to_string());
                }
            } else {
                detail.error = Some(format!(
                    "退出码 {}: {}",
                    run.status
                        .map_or_else(|| "?".to_string(), |c| c.to_string()),
                    ddagrab_reason(&run.stderr)
                ));
            }
        }
    }
    detail
}

fn probe_detail_to_output(d: &ProbeDetail) -> Option<DdagrabOutput> {
    if !d.ok {
        return None;
    }
    let (w, h) = d.size?;
    Some(DdagrabOutput {
        adapter: d.adapter,
        output_idx: d.output_idx,
        width: w,
        height: h,
        gpu: d.device.as_ref().map(|(_, name)| name.clone()),
    })
}

/// Probes one ddagrab (adapter, output) pair by capturing a single frame and
/// reading its size from showinfo. The timeout covers the whole probe.
pub fn probe_ddagrab_output(
    exe: &Path,
    adapter: u32,
    output_idx: u32,
    timeout: Duration,
) -> Result<DdagrabOutput, String> {
    let d = probe_detail(exe, adapter, output_idx, timeout);
    match probe_detail_to_output(&d) {
        Some(o) => Ok(o),
        None => Err(d.error.unwrap_or_else(|| "ddagrab 探测失败".to_string())),
    }
}

fn probe_details_many(exe: &Path, pairs: &[(u32, u32)], timeout: Duration) -> Vec<ProbeDetail> {
    std::thread::scope(|scope| {
        let handles: Vec<_> = pairs
            .iter()
            .map(|&(a, i)| scope.spawn(move || probe_detail(exe, a, i, timeout)))
            .collect();
        handles
            .into_iter()
            .enumerate()
            .map(|(k, h)| {
                h.join().unwrap_or_else(|_| ProbeDetail {
                    adapter: pairs[k].0,
                    output_idx: pairs[k].1,
                    device: None,
                    size: None,
                    ok: false,
                    error: Some("ddagrab 探测线程崩溃".to_string()),
                })
            })
            .collect()
    })
}

/// Lists the existing ddagrab adapters as `(index, GPU name)` pairs by probing
/// output 0 of adapters 0..7 once. Adapter existence is proven by ffmpeg's
/// "Using device" line and a repeated vendor:device id ends the list. This is
/// the cheap first pass of [`detect_ddagrab_outputs`]; the GUI's capture-GPU
/// picker uses it. Every probe is bounded by timeout.
#[must_use]
pub fn detect_ddagrab_adapters(exe: &Path, timeout: Duration) -> Vec<(u32, String)> {
    let first_pairs: Vec<(u32, u32)> = (0..MAX_DDA_ADAPTERS).map(|a| (a, 0)).collect();
    let first = probe_details_many(exe, &first_pairs, timeout);
    let mut seen: HashSet<String> = HashSet::new();
    let mut adapters: Vec<(u32, String)> = Vec::new();
    for (a, d) in first.into_iter().enumerate() {
        let Some((vid, name)) = d.device.clone() else {
            // No "Using device" line: ffmpeg could not open this adapter index.
            break;
        };
        if !seen.insert(vid) {
            // An index past the adapter list falls back to the default GPU, so
            // a repeated device id is the only sign that it does not exist.
            break;
        }
        adapters.push((a as u32, name));
    }
    adapters
}

/// Sweeps adapters 0..7 and outputs 0..7 like the old host: adapter existence
/// is proven by ffmpeg's "Using device" line and a repeated vendor:device id
/// ends the adapter list; at most three consecutive failed outputs end an
/// adapter's output list. Every probe is bounded by timeout.
#[must_use]
pub fn detect_ddagrab_outputs(exe: &Path, timeout: Duration) -> DdagrabSweep {
    let mut sweep = DdagrabSweep::default();
    let first_pairs: Vec<(u32, u32)> = (0..MAX_DDA_ADAPTERS).map(|a| (a, 0)).collect();
    let first = probe_details_many(exe, &first_pairs, timeout);
    let mut seen: HashSet<String> = HashSet::new();
    let mut alive: Vec<(u32, String)> = Vec::new();
    let mut first_details: Vec<Option<ProbeDetail>> = vec![None; MAX_DDA_ADAPTERS as usize];
    for (a, d) in first.into_iter().enumerate() {
        let Some((vid, name)) = d.device.clone() else {
            // No "Using device" line: ffmpeg could not open this adapter index.
            break;
        };
        if !seen.insert(vid) {
            // An index past the adapter list falls back to the default GPU, so
            // a repeated device id is the only sign that it does not exist.
            break;
        }
        alive.push((a as u32, name));
        first_details[a] = Some(d);
    }
    sweep.adapters = alive.clone();

    for (a, name) in &alive {
        let mut misses = 0u32;
        if let Some(d) = &first_details[*a as usize] {
            if let Some(o) = probe_detail_to_output(d) {
                sweep.outputs.push(o);
            } else {
                misses += 1;
                sweep.errors.push(format!(
                    "显卡{a} #0: {}",
                    d.error.clone().unwrap_or_else(|| "探测失败".to_string())
                ));
            }
        }
        let pairs: Vec<(u32, u32)> = (1..MAX_DDA_OUTPUTS).map(|i| (*a, i)).collect();
        let rest = probe_details_many(exe, &pairs, timeout);
        for d in rest {
            if let Some(mut o) = probe_detail_to_output(&d) {
                if o.gpu.is_none() {
                    o.gpu = Some(name.clone());
                }
                sweep.outputs.push(o);
                misses = 0;
            } else {
                misses += 1;
                sweep.errors.push(format!(
                    "显卡{} #{}: {}",
                    d.adapter,
                    d.output_idx,
                    d.error.clone().unwrap_or_else(|| "探测失败".to_string())
                ));
                if misses >= DDA_MISSES_BEFORE_STOP {
                    break;
                }
            }
        }
    }
    sweep
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{BackendPreference, Codec};
    use std::path::PathBuf;

    fn base_cfg() -> MediaConfig {
        MediaConfig {
            root: PathBuf::from("R"),
            backend: BackendPreference::Gdigrab,
            width: 2560,
            height: 1600,
            fps: 120,
            ..MediaConfig::default()
        }
    }

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| (*x).to_string()).collect()
    }

    fn joined(cmd: &[String]) -> String {
        cmd.join(" ")
    }

    fn gdigrab(cfg: &MediaConfig) -> Vec<String> {
        ffmpeg_args(cfg, &FfmpegInput::Gdigrab)
    }

    #[test]
    fn gdigrab_nvenc_vbr_full_command_matches_the_old_host() {
        let cfg = base_cfg();
        let args = gdigrab(&cfg);
        let expected = s(&[
            "-hide_banner",
            "-loglevel",
            "error",
            "-nostats",
            "-f",
            "gdigrab",
            "-framerate",
            "120",
            "-draw_mouse",
            "0",
            "-offset_x",
            "0",
            "-offset_y",
            "0",
            "-video_size",
            "2560x1600",
            "-i",
            "desktop",
            "-vf",
            "fps=120",
            "-c:v",
            "h264_nvenc",
            "-preset",
            "p4",
            "-tune",
            "ll",
            "-rc",
            "vbr",
            "-cq",
            "20",
            "-b:v",
            "20M",
            "-maxrate",
            "20M",
            "-bufsize",
            "20M",
            "-g",
            "120",
            "-bf",
            "0",
            "-zerolatency",
            "1",
            "-delay",
            "0",
            "-profile:v",
            "high",
            "-aud",
            "0",
            "-surfaces",
            "4",
            "-pix_fmt",
            "yuv420p",
            "-f",
            "h264",
            "-flush_packets",
            "1",
            "-",
        ]);
        assert_eq!(args, expected);
    }

    #[test]
    fn nvenc_cbr_uses_rc_cbr_and_the_ceiling() {
        let cfg = MediaConfig {
            rate_control: RateControl::Cbr,
            gop: Some(60),
            preset: Some("p2".to_string()),
            quality: 23,
            spatial_aq: true,
            ..base_cfg()
        };
        let args = gdigrab(&cfg);
        let j = joined(&args);
        assert!(j.contains("-preset p2 -tune ll -rc cbr -b:v 20M -maxrate 20M -bufsize 20M -g 60 -bf 0 -zerolatency 1 -delay 0 -profile:v high -aud 0 -surfaces 4 -spatial-aq 1"), "{j}");
        assert!(!j.contains("-cq"));
    }

    #[test]
    fn nvenc_invalid_preset_falls_back_to_p4_and_hevc_has_no_h264_extras() {
        let cfg = MediaConfig {
            codec: Codec::Hevc,
            preset: Some("slow".to_string()),
            encoder: "hevc_nvenc".to_string(),
            ..base_cfg()
        };
        let args = gdigrab(&cfg);
        let j = joined(&args);
        assert!(j.contains("-preset p4 -tune ll"));
        assert!(j.contains("-profile:v main"));
        assert!(!j.contains("-aud 0"));
        assert!(!j.contains("-surfaces 4"));
        assert!(j.ends_with("-f hevc -flush_packets 1 -"));
        assert!(j.contains("-c:v hevc_nvenc"));
    }

    #[test]
    fn explicit_gop_zero_falls_back_to_one_second_and_none_too() {
        let cfg = MediaConfig {
            gop: Some(0),
            fps: 90,
            ..base_cfg()
        };
        assert!(joined(&gdigrab(&cfg)).contains("-g 90 "));
        let cfg = MediaConfig {
            gop: None,
            fps: 75,
            ..base_cfg()
        };
        assert!(joined(&gdigrab(&cfg)).contains("-g 75 "));
        let cfg = MediaConfig {
            gop: Some(45),
            ..base_cfg()
        };
        assert!(joined(&gdigrab(&cfg)).contains("-g 45 "));
    }

    #[test]
    fn amf_vbr_and_cbr_branches() {
        let cfg = MediaConfig {
            encoder: "h264_amf".to_string(),
            ..base_cfg()
        };
        let j = joined(&gdigrab(&cfg));
        assert!(j.contains("-c:v h264_amf -usage ultralowlatency -quality speed -rc vbr_peak -b:v 20M -maxrate 20M -bufsize 20M -qp_i 20 -qp_p 20 -g 120 -bf 0 -profile:v high"), "{j}");
        assert!(!j.contains("-tune"));

        let cfg = MediaConfig {
            encoder: "hevc_amf".to_string(),
            codec: Codec::Hevc,
            rate_control: RateControl::Cbr,
            ..base_cfg()
        };
        let j = joined(&gdigrab(&cfg));
        assert!(j.contains("-usage ultralowlatency -quality speed -rc cbr -b:v 20M -maxrate 20M -bufsize 20M -g 120 -bf 0 -profile:v main"));
        assert!(!j.contains("-qp_i"));
        assert!(j.ends_with("-f hevc -flush_packets 1 -"));
    }

    #[test]
    fn qsv_vbr_and_cbr_branches() {
        let cfg = MediaConfig {
            encoder: "h264_qsv".to_string(),
            ..base_cfg()
        };
        let j = joined(&gdigrab(&cfg));
        assert!(j.contains("-c:v h264_qsv -preset veryfast -global_quality 20 -look_ahead 0 -g 120 -bf 0 -profile:v high"), "{j}");
        assert!(!j.contains("-b:v"));

        let cfg = MediaConfig {
            encoder: "h264_qsv".to_string(),
            rate_control: RateControl::Cbr,
            preset: Some("medium".to_string()),
            ..base_cfg()
        };
        let j = joined(&gdigrab(&cfg));
        assert!(j.contains(
            "-preset medium -b:v 20M -maxrate 20M -look_ahead 0 -g 120 -bf 0 -profile:v high"
        ));
        assert!(!j.contains("-global_quality"));
        assert!(!j.contains("-bufsize"));
    }

    #[test]
    fn qsv_rejects_unknown_preset() {
        let cfg = MediaConfig {
            encoder: "h264_qsv".to_string(),
            preset: Some("p4".to_string()),
            ..base_cfg()
        };
        assert!(joined(&gdigrab(&cfg)).contains("-preset veryfast -global_quality"));
    }

    #[test]
    fn x264_vbr_matches_the_old_host() {
        let cfg = MediaConfig {
            encoder: "libx264".to_string(),
            ..base_cfg()
        };
        let j = joined(&gdigrab(&cfg));
        assert!(j.contains("-c:v libx264 -preset veryfast -tune zerolatency -crf 20 -maxrate 20M -bufsize 20M -g 120 -bf 0 -profile:v high -x264-params repeat-headers=1:scenecut=0:rc-lookahead=0 -pix_fmt yuv420p -f h264 -flush_packets 1 -"), "{j}");
        let cfg = MediaConfig {
            encoder: "libx264".to_string(),
            rate_control: RateControl::Cbr,
            preset: Some("fast".to_string()),
            ..base_cfg()
        };
        let j = joined(&gdigrab(&cfg));
        assert!(j.contains("-preset fast -tune zerolatency -b:v 20M -maxrate 20M -bufsize 20M -g 120 -bf 0 -profile:v high -x264-params"));
        assert!(!j.contains("-crf"));
    }

    #[test]
    fn x265_vbr_and_hevc_profile() {
        let cfg = MediaConfig {
            encoder: "libx265".to_string(),
            codec: Codec::Hevc,
            preset: Some("superfast".to_string()),
            ..base_cfg()
        };
        let j = joined(&gdigrab(&cfg));
        assert!(j.contains("-c:v libx265 -preset superfast -tune zerolatency -crf 20 -maxrate 20M -bufsize 20M -g 120 -bf 0 -profile:v main -x265-params repeat-headers=1:scenecut=0:rc-lookahead=0 -pix_fmt yuv420p -f hevc -flush_packets 1 -"), "{j}");
        let cfg = MediaConfig {
            encoder: "libx265".to_string(),
            rate_control: RateControl::Cbr,
            ..base_cfg()
        };
        let j = joined(&gdigrab(&cfg));
        assert!(j.contains("-preset veryfast -tune zerolatency -b:v 20M -maxrate 20M -bufsize 20M -g 120 -bf 0 -profile:v high -x265-params"));
        assert!(!j.contains("-crf"));
    }

    #[test]
    fn svtav1_uses_preset_10_and_params() {
        let cfg = MediaConfig {
            encoder: "libsvtav1".to_string(),
            ..base_cfg()
        };
        let j = joined(&gdigrab(&cfg));
        assert!(j.contains("-c:v libsvtav1 -preset 10 -g 120 -svtav1-params rc=1:pred-struct=1 -crf 20 -pix_fmt yuv420p -f h264"), "{j}");
        let cfg = MediaConfig {
            encoder: "libsvtav1".to_string(),
            rate_control: RateControl::Cbr,
            ..base_cfg()
        };
        let j = joined(&gdigrab(&cfg));
        assert!(
            j.contains("-svtav1-params rc=1:pred-struct=1 -b:v 20M -maxrate 20M -bufsize 20M "),
            "{j}"
        );
    }

    #[test]
    fn unknown_encoder_falls_back_to_x264_options() {
        let cfg = MediaConfig {
            encoder: "some_encoder".to_string(),
            ..base_cfg()
        };
        let j = joined(&gdigrab(&cfg));
        assert!(
            j.contains("-c:v some_encoder -preset veryfast -tune zerolatency -crf 20"),
            "{j}"
        );
        assert!(j.contains("-x264-params repeat-headers=1:scenecut=0:rc-lookahead=0"));
    }

    #[test]
    fn gdigrab_uses_rect_offsets_and_draw_mouse() {
        let cfg = MediaConfig {
            rect: CaptureRect::new(100, 50, 1280, 720),
            width: 1280,
            height: 720,
            draw_mouse: true,
            fps: 60,
            ..base_cfg()
        };
        let j = joined(&gdigrab(&cfg));
        assert!(j.contains("-framerate 60 -draw_mouse 1 -offset_x 100 -offset_y 50 -video_size 1280x720 -i desktop -vf fps=60 "));
    }

    #[test]
    fn ddagrab_same_size_uses_plain_select_filter() {
        let cfg = base_cfg();
        let input = FfmpegInput::Ddagrab {
            adapter: 0,
            output_idx: 1,
            native_size: Some((2560, 1600)),
            encoder_adapter: None,
        };
        let args = ffmpeg_args(&cfg, &input);
        let j = joined(&args);
        assert!(j.starts_with("-hide_banner -loglevel error -nostats -init_hw_device d3d11va=gpu:0 -filter_hw_device gpu -f lavfi -i ddagrab=output_idx=1:framerate=120:draw_mouse=0 -vf select=gt(n\\,0) -c:v h264_nvenc "), "{j}");
        assert!(!j.contains("hwdownload"));
        assert!(!j.contains("gdigrab"));
        assert!(!j.contains("-pix_fmt yuv420p"));
        assert!(j.ends_with("-f h264 -flush_packets 1 -"));
    }

    #[test]
    fn ddagrab_different_size_downloads_and_scales_then_selects() {
        let cfg = MediaConfig {
            width: 1920,
            height: 1080,
            ..base_cfg()
        };
        let input = FfmpegInput::Ddagrab {
            adapter: 1,
            output_idx: 0,
            native_size: Some((2560, 1600)),
            encoder_adapter: None,
        };
        let j = joined(&ffmpeg_args(&cfg, &input));
        assert!(j.contains("-init_hw_device d3d11va=gpu:1 -filter_hw_device gpu -f lavfi -i ddagrab=output_idx=0:framerate=120:draw_mouse=0 -vf hwdownload,format=bgra,scale=1920:1080,format=nv12,select=gt(n\\,0) -c:v h264_nvenc "), "{j}");
    }

    #[test]
    fn ddagrab_unknown_native_size_keeps_the_plain_select_filter() {
        let cfg = base_cfg();
        let input = FfmpegInput::Ddagrab {
            adapter: 0,
            output_idx: 0,
            native_size: None,
            encoder_adapter: None,
        };
        let j = joined(&ffmpeg_args(&cfg, &input));
        assert!(j.contains("-vf select=gt(n\\,0) -c:v"));
    }

    #[test]
    fn ddagrab_amf_same_adapter_downloads_and_converts_to_nv12() {
        let cfg = MediaConfig {
            encoder: "hevc_amf".to_string(),
            codec: Codec::Hevc,
            ..base_cfg()
        };
        let input = FfmpegInput::Ddagrab {
            adapter: 1,
            output_idx: 1,
            native_size: Some((2560, 1600)),
            encoder_adapter: None,
        };
        let j = joined(&ffmpeg_args(&cfg, &input));
        assert!(j.starts_with("-hide_banner -loglevel error -nostats -init_hw_device d3d11va=gpu:1 -filter_hw_device gpu -f lavfi -i ddagrab=output_idx=1:framerate=120:draw_mouse=0 -vf hwdownload,format=bgra,format=nv12,select=gt(n\\,0) -c:v hevc_amf "), "{j}");
    }

    #[test]
    fn ddagrab_amf_cross_adapter_uses_capture_and_encoder_devices() {
        let cfg = MediaConfig {
            encoder: "hevc_amf".to_string(),
            codec: Codec::Hevc,
            ..base_cfg()
        };
        let input = FfmpegInput::Ddagrab {
            adapter: 0,
            output_idx: 1,
            native_size: Some((2560, 1600)),
            encoder_adapter: Some(1),
        };
        let j = joined(&ffmpeg_args(&cfg, &input));
        assert!(j.starts_with("-hide_banner -loglevel error -nostats -init_hw_device d3d11va=cap:0 -init_hw_device d3d11va=enc:1 -filter_hw_device cap -f lavfi -i ddagrab=output_idx=1:framerate=120:draw_mouse=0 -vf hwdownload,format=bgra,format=nv12,select=gt(n\\,0) -c:v hevc_amf "), "{j}");
    }

    #[test]
    fn ddagrab_nvenc_cross_adapter_uses_cuda_encoder_device() {
        let cfg = base_cfg();
        let input = FfmpegInput::Ddagrab {
            adapter: 1,
            output_idx: 1,
            native_size: Some((2560, 1600)),
            encoder_adapter: Some(0),
        };
        let j = joined(&ffmpeg_args(&cfg, &input));
        assert!(j.starts_with("-hide_banner -loglevel error -nostats -init_hw_device d3d11va=cap:1 -init_hw_device cuda=enc:0 -filter_hw_device cap -f lavfi -i ddagrab=output_idx=1:framerate=120:draw_mouse=0 -vf hwdownload,format=bgra,format=nv12,select=gt(n\\,0) -c:v h264_nvenc "), "{j}");
    }

    #[test]
    fn ddagrab_amf_different_size_downloads_scales_and_converts() {
        let cfg = MediaConfig {
            encoder: "h264_amf".to_string(),
            width: 1920,
            height: 1080,
            ..base_cfg()
        };
        let input = FfmpegInput::Ddagrab {
            adapter: 1,
            output_idx: 0,
            native_size: Some((2560, 1600)),
            encoder_adapter: None,
        };
        let j = joined(&ffmpeg_args(&cfg, &input));
        assert!(j.contains("-init_hw_device d3d11va=gpu:1 -filter_hw_device gpu -f lavfi -i ddagrab=output_idx=0:framerate=120:draw_mouse=0 -vf hwdownload,format=bgra,scale=1920:1080,format=nv12,select=gt(n\\,0) -c:v h264_amf "), "{j}");
    }

    #[test]
    fn gpu_vendor_and_encoder_preferred_vendor() {
        assert_eq!(
            gpu_vendor("NVIDIA GeForce RTX 5070 Laptop GPU"),
            GpuVendor::Nvidia
        );
        assert_eq!(gpu_vendor("AMD Radeon(TM) 610M"), GpuVendor::Amd);
        assert_eq!(gpu_vendor("Intel(R) UHD Graphics"), GpuVendor::Intel);
        assert_eq!(
            gpu_vendor("Microsoft Basic Render Driver"),
            GpuVendor::Other
        );
        assert_eq!(
            EncoderKind::from_encoder("hevc_nvenc").preferred_vendor(),
            Some(GpuVendor::Nvidia)
        );
        assert_eq!(
            EncoderKind::from_encoder("h264_amf").preferred_vendor(),
            Some(GpuVendor::Amd)
        );
        assert_eq!(
            EncoderKind::from_encoder("hevc_qsv").preferred_vendor(),
            Some(GpuVendor::Intel)
        );
        assert_eq!(
            EncoderKind::from_encoder("libx264").preferred_vendor(),
            None
        );
    }

    #[test]
    fn ddagrab_hevc_h264_specific_options_gated_by_codec() {
        let cfg = MediaConfig {
            codec: Codec::Hevc,
            encoder: "hevc_nvenc".to_string(),
            ..base_cfg()
        };
        let input = FfmpegInput::Ddagrab {
            adapter: 0,
            output_idx: 0,
            native_size: Some((2560, 1600)),
            encoder_adapter: None,
        };
        let j = joined(&ffmpeg_args(&cfg, &input));
        assert!(j.ends_with("-profile:v main -f hevc -flush_packets 1 -"));
        assert!(!j.contains("-aud"));
    }

    #[test]
    fn ffmpeg_command_starts_with_exe() {
        let cfg = base_cfg();
        let argv = ffmpeg_command(Path::new("C:/ff/ffmpeg.exe"), &cfg, &FfmpegInput::Gdigrab);
        assert_eq!(argv[0], "C:/ff/ffmpeg.exe");
        assert_eq!(
            &argv[1..],
            ffmpeg_args(&cfg, &FfmpegInput::Gdigrab).as_slice()
        );
    }

    #[test]
    fn encoder_families_and_hardware_flag() {
        assert_eq!(EncoderKind::from_encoder("h264_nvenc"), EncoderKind::Nvenc);
        assert_eq!(EncoderKind::from_encoder("hevc_nvenc"), EncoderKind::Nvenc);
        assert_eq!(EncoderKind::from_encoder("h264_amf"), EncoderKind::Amf);
        assert_eq!(EncoderKind::from_encoder("hevc_qsv"), EncoderKind::Qsv);
        assert_eq!(EncoderKind::from_encoder("libx264"), EncoderKind::X264);
        assert_eq!(EncoderKind::from_encoder("libx265"), EncoderKind::X265);
        assert_eq!(EncoderKind::from_encoder("libsvtav1"), EncoderKind::SvtAv1);
        assert_eq!(EncoderKind::from_encoder("weird"), EncoderKind::X264);
        assert!(is_hardware_encoder("h264_nvenc"));
        assert!(is_hardware_encoder("hevc_amf"));
        assert!(is_hardware_encoder("h264_qsv"));
        assert!(!is_hardware_encoder("libx264"));
        assert!(!is_hardware_encoder("libx265"));
        assert!(!is_hardware_encoder("libsvtav1"));
        assert!(!is_hardware_encoder("unknown"));
        assert_eq!(EncoderKind::Amf.as_str(), "amf");
        assert_eq!(EncoderKind::SvtAv1.as_str(), "svtav1");
    }

    #[test]
    fn parses_using_device_line() {
        let text = "[d3d11va @ 000001] Using device 10de:2d18 (NVIDIA GeForce RTX 5070 Laptop GPU)\n[out#0/null @ 0002] Output #0, null, to 'pipe:':\n";
        let (id, name) = parse_adapter_device(text).unwrap();
        assert_eq!(id, "10de:2d18");
        assert_eq!(name, "NVIDIA GeForce RTX 5070 Laptop GPU");
        assert!(parse_adapter_device("nothing here").is_none());
        assert!(parse_adapter_device("Using device zzzz:2d18 (x)").is_none());
        let (id, name) =
            parse_adapter_device("Using device 8086:46A6 (Intel(R) Iris(R) Xe Graphics) tail")
                .unwrap();
        assert_eq!(id, "8086:46a6");
        assert_eq!(name, "Intel(R) Iris(R) Xe Graphics");
    }

    #[test]
    fn parses_showinfo_size_line() {
        let text = "[Parsed_showinfo_2 @ 0000021]   n:   0 pts: 0 pts_time:0 duration:0 duration_time:0 fmt:bgra w:2560 h:1600 s:2560x1600 i:P iskey:1 type:?? checksum:00000000 plane_checksum:[0]\n";
        assert_eq!(parse_showinfo_size(text), Some((2560, 1600)));
        assert_eq!(parse_showinfo_size("no size here"), None);
        assert_eq!(parse_showinfo_size("s:0x0"), None);
        assert_eq!(parse_showinfo_size("s:abc"), None);
        assert_eq!(
            parse_showinfo_size("first s:fake then s:1920x1080"),
            Some((1920, 1080))
        );
    }

    #[test]
    fn reason_prefers_ddagrab_error_then_error_then_last_line() {
        let text = "line one\n[ddagrab @ 0] Failed to open output: 0x8007000e\nframe=0\n";
        assert_eq!(
            ddagrab_reason(text),
            "[ddagrab @ 0] Failed to open output: 0x8007000e"
        );
        let text = "aaa\n[buffersink @ 0] Error: something broke\nlast line\n";
        assert_eq!(
            ddagrab_reason(text),
            "[buffersink @ 0] Error: something broke"
        );
        assert_eq!(ddagrab_reason("aaa\nbbb\n\n"), "bbb");
        assert!(!ddagrab_reason("  \n").is_empty());
        assert!(ddagrab_reason("x").chars().count() <= 160);
        let long = "e".repeat(400);
        assert_eq!(ddagrab_reason(&long).chars().count(), 160);
    }

    #[test]
    fn probe_args_match_the_old_probe_command() {
        let argv = ddagrab_probe_args(Path::new("ff.exe"), 1, 2);
        let expected = s(&[
            "ff.exe",
            "-hide_banner",
            "-loglevel",
            "verbose",
            "-nostdin",
            "-init_hw_device",
            "d3d11va=gpu:1",
            "-filter_hw_device",
            "gpu",
            "-f",
            "lavfi",
            "-i",
            "ddagrab=output_idx=2:framerate=30:draw_mouse=0",
            "-vf",
            "hwdownload,format=bgra,showinfo",
            "-frames:v",
            "1",
            "-f",
            "null",
            "-",
        ]);
        assert_eq!(argv, expected);
    }

    fn dda(adapter: u32, idx: u32, w: u32, h: u32) -> DdagrabOutput {
        DdagrabOutput {
            adapter,
            output_idx: idx,
            width: w,
            height: h,
            gpu: Some("GPU".to_string()),
        }
    }

    #[test]
    fn pick_ddagrab_output_only_accepts_a_unique_size_match() {
        let outs = vec![dda(0, 0, 2560, 1600), dda(0, 1, 1920, 1080)];
        let rect = CaptureRect::new(0, 0, 2560, 1600);
        assert_eq!(pick_ddagrab_output(&outs, rect), Some(0));
        let rect1080 = CaptureRect::new(2560, 0, 1920, 1080);
        assert_eq!(pick_ddagrab_output(&outs, rect1080), Some(1));
        // No size match: refuse instead of guessing output 0.
        assert_eq!(
            pick_ddagrab_output(&outs, CaptureRect::new(0, 0, 3840, 2160)),
            None
        );
        // Ambiguous same-size outputs: refuse.
        let outs = vec![dda(0, 0, 2560, 1600), dda(1, 0, 2560, 1600)];
        assert_eq!(pick_ddagrab_output(&outs, rect), None);
        assert_eq!(pick_ddagrab_output(&[], rect), None);
    }

    #[test]
    fn describe_groups_outputs_by_adapter() {
        let outs = vec![dda(0, 0, 2560, 1600), dda(0, 1, 1920, 1080)];
        let names = vec![(0u32, "NVIDIA GeForce RTX 5070".to_string())];
        assert_eq!(
            describe_ddagrab_outputs(&outs, &names),
            "显卡0 \"NVIDIA GeForce RTX 5070\" #0=2560x1600, #1=1920x1080"
        );
        assert_eq!(describe_ddagrab_outputs(&[], &names), "无");
    }

    #[test]
    fn missing_exe_probe_returns_an_error_not_a_panic() {
        let exe = Path::new("Z:/definitely/not/here/ffmpeg.exe");
        let r = probe_ddagrab_output(exe, 0, 0, Duration::from_millis(200));
        assert!(r.is_err());
        let sweep = detect_ddagrab_outputs(exe, Duration::from_millis(200));
        assert!(sweep.outputs.is_empty());
        assert!(sweep.adapters.is_empty());
    }
}
