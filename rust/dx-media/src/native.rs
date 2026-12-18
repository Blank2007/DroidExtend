//! DroidCapture.exe protocol: list/frame/perf line parsing, output selection
//! and native command-line construction.

use std::path::Path;

use crate::types::{CaptureRect, MediaConfig, NativeOutput, NativePerfLine};

/// One DroidCapture.exe --verbose per-frame line
/// (frame N t=.. fresh=0|1 enc=.. ms B ...).
#[derive(Clone, Debug, PartialEq)]
pub struct NativeFrameLine {
    /// Frame number printed by the sidecar.
    pub frame_index: u64,
    /// Native-clock acquisition/encode timestamp in microseconds.
    pub t_out_us: u64,
    /// True when the frame was freshly acquired (false = repeat of last surface).
    pub fresh: bool,
    /// Encode time in milliseconds.
    pub enc_ms: f64,
    /// Access-unit byte count reported by the sidecar.
    pub bytes: usize,
}

/// Splits a line on whitespace while treating double quotes as grouping.
/// The quote characters themselves are dropped from the tokens.
fn split_quoted_tokens(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    for ch in line.chars() {
        if ch == '"' {
            in_quotes = !in_quotes;
        } else if ch.is_whitespace() && !in_quotes {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
        } else {
            cur.push(ch);
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Parses one verbose frame line:
/// frame N t=.. fresh=0|1 enc=.. ms BYTES B slot=.. ...
///
/// Returns None for every other line (perf lines, idr notices, errors).
#[must_use]
pub fn parse_native_frame_line(line: &str) -> Option<NativeFrameLine> {
    let mut it = line.split_whitespace();
    if it.next()? != "frame" {
        return None;
    }
    let frame_index: u64 = it.next()?.parse().ok()?;
    let mut t_out_us = None;
    let mut fresh = None;
    let mut enc_ms = None;
    let mut bytes = None;
    while let Some(tok) = it.next() {
        if let Some(v) = tok.strip_prefix("t=") {
            t_out_us = Some(v.parse::<u64>().ok()?);
        } else if let Some(v) = tok.strip_prefix("fresh=") {
            fresh = Some(match v {
                "1" => true,
                "0" => false,
                _ => return None,
            });
        } else if let Some(v) = tok.strip_prefix("enc=") {
            enc_ms = Some(v.parse::<f64>().ok()?);
            if it.next()? != "ms" {
                return None;
            }
            bytes = Some(it.next()?.parse::<usize>().ok()?);
            if it.next()? != "B" {
                return None;
            }
        }
    }
    Some(NativeFrameLine {
        frame_index,
        t_out_us: t_out_us?,
        fresh: fresh?,
        enc_ms: enc_ms?,
        bytes: bytes?,
    })
}

fn parse_pair(value: &str) -> Option<(u64, u64)> {
    let open = value.find('(')?;
    let close = value.rfind(')')?;
    if close <= open {
        return None;
    }
    let first = value[..open].parse().ok()?;
    let second = value[open + 1..close].parse().ok()?;
    Some((first, second))
}

/// Parses one perf line:
/// perf fps=.. mbps=.. enc_p50=.. enc_p90=.. enc_max=.. acq_gap_p50=.. repeats=N(M) dropped=N(M)
#[must_use]
pub fn parse_native_perf_line(line: &str) -> Option<NativePerfLine> {
    let mut it = line.split_whitespace();
    if it.next()? != "perf" {
        return None;
    }
    let mut p = NativePerfLine::default();
    let mut any = false;
    for tok in it {
        let Some((key, val)) = tok.split_once('=') else {
            continue;
        };
        match key {
            "fps" => {
                p.fps = val.parse().ok()?;
                any = true;
            }
            "mbps" => {
                p.mbps = val.parse().ok()?;
                any = true;
            }
            "enc_p50" => {
                p.enc_p50_ms = val.parse().ok()?;
                any = true;
            }
            "enc_p90" => {
                p.enc_p90_ms = val.parse().ok()?;
                any = true;
            }
            "enc_max" => {
                p.enc_max_ms = val.parse().ok()?;
                any = true;
            }
            "acq_gap_p50" => {
                p.acq_gap_p50_ms = val.parse().ok()?;
                any = true;
            }
            "repeats" => {
                let (run, max) = parse_pair(val)?;
                p.repeats_run = run;
                p.repeats_max = max;
                any = true;
            }
            "dropped" => {
                let (dropped, max) = parse_pair(val)?;
                p.dropped = dropped;
                p.dropped_max = max;
                any = true;
            }
            _ => {}
        }
    }
    if any {
        Some(p)
    } else {
        None
    }
}

/// Parses one DroidCapture.exe --list output line:
/// out adapter=.. output=.. gpu=".." device=".." pixel=WxH pos=X,Y rect=L,T,R,B attached=0|1
///
/// Lines such as "out total=2" or anything malformed return None.
#[must_use]
pub fn parse_native_output_line(line: &str) -> Option<NativeOutput> {
    let toks = split_quoted_tokens(line);
    if toks.first().map(String::as_str) != Some("out") {
        return None;
    }
    let mut adapter = None;
    let mut output = None;
    let mut gpu = None;
    let mut device = None;
    let mut width = None;
    let mut height = None;
    let mut x = None;
    let mut y = None;
    let mut rect = None;
    let mut attached = None;
    for tok in &toks[1..] {
        let (key, val) = tok.split_once('=')?;
        match key {
            "adapter" => adapter = Some(val.parse::<u32>().ok()?),
            "output" => output = Some(val.parse::<u32>().ok()?),
            "gpu" => gpu = Some(val.to_string()),
            "device" => device = Some(val.to_string()),
            "pixel" => {
                let (w, h) = val.split_once('x')?;
                width = Some(w.parse::<u32>().ok()?);
                height = Some(h.parse::<u32>().ok()?);
            }
            "pos" => {
                let (px, py) = val.split_once(',')?;
                x = Some(px.parse::<i32>().ok()?);
                y = Some(py.parse::<i32>().ok()?);
            }
            "rect" => {
                let parts: Vec<&str> = val.split(',').collect();
                if parts.len() != 4 {
                    return None;
                }
                let l: i64 = parts[0].parse().ok()?;
                let t: i64 = parts[1].parse().ok()?;
                let r: i64 = parts[2].parse().ok()?;
                let b: i64 = parts[3].parse().ok()?;
                let w = (r - l).max(0);
                let h = (b - t).max(0);
                rect = Some(CaptureRect::new(
                    l as i32,
                    t as i32,
                    u32::try_from(w).ok()?,
                    u32::try_from(h).ok()?,
                ));
            }
            "attached" => {
                attached = Some(match val {
                    "1" => true,
                    "0" => false,
                    _ => return None,
                })
            }
            _ => {}
        }
    }
    Some(NativeOutput {
        adapter: adapter?,
        output: output?,
        gpu: gpu?,
        device: device?,
        width: width?,
        height: height?,
        x: x?,
        y: y?,
        rect: rect?,
        attached: attached?,
    })
}

/// Parses the complete stdout of DroidCapture.exe --list and keeps only
/// attached outputs (the only ones that can be captured).
#[must_use]
pub fn parse_native_list(stdout: &str) -> Vec<NativeOutput> {
    stdout
        .lines()
        .filter_map(parse_native_output_line)
        .filter(|o| o.attached)
        .collect()
}

/// Formats the native output list the same way the old host did.
#[must_use]
pub fn describe_native_outputs(outputs: &[NativeOutput]) -> String {
    if outputs.is_empty() {
        return "无".to_string();
    }
    outputs
        .iter()
        .map(|o| {
            format!(
                "显卡{} \"{}\" #{}={}x{}@{},{}",
                o.adapter, o.gpu, o.output, o.width, o.height, o.x, o.y
            )
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

/// Picks the native output for a rectangle, using the old precedence:
/// exact size and position, then a unique same-size output, then a unique
/// output at the same position. Returns None when the choice is ambiguous.
#[must_use]
pub fn pick_native_output(outputs: &[NativeOutput], rect: CaptureRect) -> Option<usize> {
    let attached: Vec<usize> = outputs
        .iter()
        .enumerate()
        .filter(|(_, o)| o.attached)
        .map(|(i, _)| i)
        .collect();
    let same: Vec<usize> = attached
        .iter()
        .copied()
        .filter(|&i| outputs[i].width == rect.width && outputs[i].height == rect.height)
        .collect();
    if let Some(i) = same
        .iter()
        .copied()
        .find(|&i| outputs[i].x == rect.left && outputs[i].y == rect.top)
    {
        return Some(i);
    }
    if same.len() == 1 {
        return Some(same[0]);
    }
    let at: Vec<usize> = attached
        .iter()
        .copied()
        .filter(|&i| outputs[i].x == rect.left && outputs[i].y == rect.top)
        .collect();
    if at.len() == 1 {
        return Some(at[0]);
    }
    None
}

/// Maps a user preset name to an NVENC preset p1..p7 the way the old host did:
/// pN passes through clamped, x264-style names map to p1 or p5, anything else
/// becomes p1.
#[must_use]
pub fn native_preset(preset: Option<&str>) -> String {
    let raw = preset.unwrap_or("").trim().to_ascii_lowercase();
    if let Some(rest) = raw.strip_prefix('p') {
        if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) {
            if let Ok(n) = rest.parse::<u32>() {
                return format!("p{}", n.clamp(1, 7));
            }
        }
    }
    let mapped = match raw.as_str() {
        "fast" | "veryfast" | "faster" | "superfast" | "ultrafast" => 1,
        "medium" | "slow" | "slower" | "veryslow" => 5,
        _ => 1,
    };
    format!("p{mapped}")
}

/// Builds the argument list after the executable for DroidCapture.exe.
#[must_use]
pub fn native_args(config: &MediaConfig, adapter: u32, output: u32) -> Vec<String> {
    let gop = config.gop.unwrap_or(0);
    let mbps = config.bitrate_mbps.max(1);
    let cq = config.quality.clamp(1, 51);
    let mut args: Vec<String> = vec![
        "--adapter".to_string(),
        adapter.to_string(),
        "--output".to_string(),
        output.to_string(),
        "--fps".to_string(),
        config.fps.to_string(),
        "--width".to_string(),
        config.width.to_string(),
        "--height".to_string(),
        config.height.to_string(),
        "--mbps".to_string(),
        mbps.to_string(),
        "--cq".to_string(),
        cq.to_string(),
        "--gop".to_string(),
        gop.to_string(),
        "--preset".to_string(),
        native_preset(config.preset.as_deref()),
        "--rc".to_string(),
        config.rate_control.as_str().to_string(),
        "--pointer".to_string(),
        if config.draw_mouse {
            "1".to_string()
        } else {
            "0".to_string()
        },
        "--codec".to_string(),
        config.codec.native_flag().to_string(),
    ];
    if config.native_verbose {
        args.push("--verbose".to_string());
    }
    args
}

/// Complete argv for DroidCapture.exe, starting with the executable path.
#[must_use]
pub fn native_command(exe: &Path, config: &MediaConfig, adapter: u32, output: u32) -> Vec<String> {
    let mut argv = vec![exe.to_string_lossy().into_owned()];
    argv.extend(native_args(config, adapter, output));
    argv
}

/// Complete argv for DroidCapture.exe --list.
#[must_use]
pub fn native_list_command(exe: &Path) -> Vec<String> {
    vec![exe.to_string_lossy().into_owned(), "--list".to_string()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{BackendPreference, Codec, RateControl};

    const FRAME_LINE: &str = "frame 41 t=1844674407370955 fresh=1 enc=1.27 ms 43210 B slot=2 wait=0 timeout=0 period=8333 ahead=1 ptr=1280,800 vis=1 shape=1 2560x1600";
    const PERF_LINE: &str = "perf fps=119.8 mbps=19.75 enc_p50=1.10 enc_p90=1.90 enc_max=3.25 acq_gap_p50=8.33 repeats=2(4) dropped=3(7)";
    const OUT_LINE: &str = "out adapter=0 output=0 gpu=\"NVIDIA GeForce RTX 5070 Laptop GPU\" device=\"\\\\.\\DISPLAY1\" pixel=2560x1600 pos=0,0 rect=0,0,2560,1600 attached=1";

    #[test]
    fn parses_a_verbose_frame_line() {
        let f = parse_native_frame_line(FRAME_LINE).expect("frame line must parse");
        assert_eq!(f.frame_index, 41);
        assert_eq!(f.t_out_us, 1_844_674_407_370_955);
        assert!(f.fresh);
        assert!((f.enc_ms - 1.27).abs() < 1e-12);
        assert_eq!(f.bytes, 43210);
    }

    #[test]
    fn parses_fresh_zero_and_negative_enc() {
        let line = "frame 7 t=0 fresh=0 enc=0.00 ms 12 B slot=0 wait=0 timeout=0 period=0 ahead=0 ptr=0,0 vis=0 shape=0 10x10";
        let f = parse_native_frame_line(line).unwrap();
        assert!(!f.fresh);
        assert_eq!(f.t_out_us, 0);
        assert_eq!(f.bytes, 12);
    }

    #[test]
    fn rejects_non_frame_lines() {
        assert!(parse_native_frame_line(PERF_LINE).is_none());
        assert!(parse_native_frame_line("idr on request (frame 5)").is_none());
        assert!(parse_native_frame_line("AcquireNextFrame 0x887A0026 access lost (x)").is_none());
        assert!(parse_native_frame_line("frame 1 t=abc fresh=1 enc=1.0 ms 3 B").is_none());
        assert!(parse_native_frame_line("frame 1 t=5 fresh=2 enc=1.0 ms 3 B").is_none());
        assert!(parse_native_frame_line("frame 1 t=5 fresh=1 enc=1.0").is_none());
        assert!(parse_native_frame_line("frame 1 t=5 fresh=1 enc=1.0 ms 3 X").is_none());
        assert!(parse_native_frame_line("").is_none());
        assert!(parse_native_frame_line("frame").is_none());
    }

    #[test]
    fn parses_a_perf_line() {
        let p = parse_native_perf_line(PERF_LINE).expect("perf line must parse");
        assert!((p.fps - 119.8).abs() < 1e-9);
        assert!((p.mbps - 19.75).abs() < 1e-9);
        assert!((p.enc_p50_ms - 1.10).abs() < 1e-9);
        assert!((p.enc_p90_ms - 1.90).abs() < 1e-9);
        assert!((p.enc_max_ms - 3.25).abs() < 1e-9);
        assert!((p.acq_gap_p50_ms - 8.33).abs() < 1e-9);
        assert_eq!((p.repeats_run, p.repeats_max), (2, 4));
        assert_eq!((p.dropped, p.dropped_max), (3, 7));
    }

    #[test]
    fn rejects_malformed_perf_lines() {
        assert!(parse_native_perf_line("frame 1 t=1 fresh=1 enc=1.0 ms 2 B").is_none());
        assert!(parse_native_perf_line("perf").is_none());
        assert!(parse_native_perf_line("perf fps=abc").is_none());
        assert!(parse_native_perf_line("perf repeats=xx").is_none());
        assert!(parse_native_perf_line(
            "perf fps=60 mbps=1 enc_p50=1 enc_p90=1 enc_max=1 acq_gap_p50=1"
        )
        .is_some());
    }

    #[test]
    fn parses_the_real_native_output_line() {
        let o = parse_native_output_line(OUT_LINE).expect("list line must parse");
        assert_eq!(o.adapter, 0);
        assert_eq!(o.output, 0);
        assert_eq!(o.gpu, "NVIDIA GeForce RTX 5070 Laptop GPU");
        assert_eq!(o.device, "\\\\.\\DISPLAY1");
        assert_eq!((o.width, o.height), (2560, 1600));
        assert_eq!((o.x, o.y), (0, 0));
        assert_eq!(o.rect, CaptureRect::new(0, 0, 2560, 1600));
        assert!(o.attached);
    }

    #[test]
    fn parses_negative_positions_and_secondary_outputs() {
        let line = "out adapter=1 output=2 gpu=\"GPU name (with parens)\" device=\"\\\\.\\DISPLAY3\" pixel=1920x1080 pos=-1920,200 rect=-1920,200,0,1280 attached=1";
        let o = parse_native_output_line(line).unwrap();
        assert_eq!(o.adapter, 1);
        assert_eq!(o.output, 2);
        assert_eq!(o.gpu, "GPU name (with parens)");
        assert_eq!((o.x, o.y), (-1920, 200));
        assert_eq!(o.rect, CaptureRect::new(-1920, 200, 1920, 1080));
        assert_eq!((o.width, o.height), (1920, 1080));
    }

    #[test]
    fn rejects_list_noise_and_truncated_lines() {
        assert!(parse_native_output_line("out total=2").is_none());
        assert!(parse_native_output_line("garbage").is_none());
        assert!(parse_native_output_line("out adapter=0 output=0 gpu=\"x\"").is_none());
        let no_attached = OUT_LINE.trim_end_matches("attached=1");
        assert!(parse_native_output_line(no_attached).is_none());
        assert!(
            !parse_native_output_line(&OUT_LINE.replace("attached=1", "attached=0"))
                .unwrap()
                .attached
        );
    }

    #[test]
    fn parse_list_keeps_only_attached_outputs() {
        let detached = OUT_LINE
            .replace("output=0", "output=1")
            .replace("attached=1", "attached=0");
        let text = format!("{OUT_LINE}\n{detached}\nout total=2\n");
        let outs = parse_native_list(&text);
        assert_eq!(outs.len(), 1);
        assert_eq!(outs[0].output, 0);
        assert!(parse_native_list("").is_empty());
    }

    fn out(adapter: u32, output: u32, w: u32, h: u32, x: i32, y: i32) -> NativeOutput {
        NativeOutput {
            adapter,
            output,
            gpu: format!("GPU {adapter}"),
            device: format!("\\\\.\\DISPLAY{output}"),
            width: w,
            height: h,
            x,
            y,
            rect: CaptureRect::new(x, y, w, h),
            attached: true,
        }
    }

    #[test]
    fn describe_matches_the_old_format() {
        assert_eq!(describe_native_outputs(&[]), "无");
        let outs = vec![out(0, 0, 2560, 1600, 0, 0), out(0, 1, 1920, 1080, 2560, 0)];
        assert_eq!(
            describe_native_outputs(&outs),
            "显卡0 \"GPU 0\" #0=2560x1600@0,0 | 显卡0 \"GPU 0\" #1=1920x1080@2560,0"
        );
    }

    #[test]
    fn pick_prefers_exact_size_and_position() {
        let outs = vec![out(0, 0, 2560, 1600, 0, 0), out(0, 1, 2560, 1600, 2560, 0)];
        assert_eq!(
            pick_native_output(&outs, CaptureRect::new(2560, 0, 2560, 1600)),
            Some(1)
        );
        assert_eq!(
            pick_native_output(&outs, CaptureRect::new(0, 0, 2560, 1600)),
            Some(0)
        );
    }

    #[test]
    fn pick_uses_unique_size_then_unique_position() {
        let outs = vec![out(0, 0, 1920, 1080, 0, 0), out(0, 1, 2560, 1600, 1920, 0)];
        // same size unique, position differs from rect -> still picked
        assert_eq!(
            pick_native_output(&outs, CaptureRect::new(0, 0, 2560, 1600)),
            Some(1)
        );
        // position unique but size differs -> picked
        assert_eq!(
            pick_native_output(&outs, CaptureRect::new(1920, 0, 800, 600)),
            Some(1)
        );
        // no size match and no unique position -> ambiguous
        assert_eq!(
            pick_native_output(&outs, CaptureRect::new(10, 10, 800, 600)),
            None
        );
    }

    #[test]
    fn pick_is_ambiguous_with_two_same_size_outputs_and_no_position_match() {
        let outs = vec![out(0, 0, 1920, 1080, 0, 0), out(0, 1, 1920, 1080, 1920, 0)];
        assert_eq!(
            pick_native_output(&outs, CaptureRect::new(0, 0, 1920, 1080)),
            Some(0)
        );
        assert_eq!(
            pick_native_output(&outs, CaptureRect::new(100, 100, 1920, 1080)),
            None
        );
    }

    #[test]
    fn pick_ignores_detached_outputs() {
        let mut a = out(0, 0, 1920, 1080, 0, 0);
        a.attached = false;
        let b = out(0, 1, 1920, 1080, 0, 0);
        let outs = vec![a, b];
        assert_eq!(
            pick_native_output(&outs, CaptureRect::new(0, 0, 1920, 1080)),
            Some(1)
        );
        let detached_only = vec![{
            let mut o = out(0, 0, 1920, 1080, 0, 0);
            o.attached = false;
            o
        }];
        assert_eq!(
            pick_native_output(&detached_only, CaptureRect::new(0, 0, 1920, 1080)),
            None
        );
    }

    #[test]
    fn preset_mapping_matches_the_old_rules() {
        assert_eq!(native_preset(None), "p1");
        assert_eq!(native_preset(Some("")), "p1");
        assert_eq!(native_preset(Some("p3")), "p3");
        assert_eq!(native_preset(Some("P7")), "p7");
        assert_eq!(native_preset(Some("p0")), "p1");
        assert_eq!(native_preset(Some("p99")), "p7");
        assert_eq!(native_preset(Some("veryfast")), "p1");
        assert_eq!(native_preset(Some("ultrafast")), "p1");
        assert_eq!(native_preset(Some("fast")), "p1");
        assert_eq!(native_preset(Some("medium")), "p5");
        assert_eq!(native_preset(Some("slower")), "p5");
        assert_eq!(native_preset(Some("veryslow")), "p5");
        assert_eq!(native_preset(Some("nonsense")), "p1");
        assert_eq!(native_preset(Some(" p2 ")), "p2");
    }

    fn test_config() -> MediaConfig {
        MediaConfig {
            root: std::path::PathBuf::from("R"),
            backend: BackendPreference::Native,
            encoder: "h264_nvenc".to_string(),
            codec: Codec::H264,
            fps: 120,
            width: 2560,
            height: 1600,
            quality: 21,
            rate_control: RateControl::Cbr,
            bitrate_mbps: 30,
            gop: Some(60),
            preset: Some("p3".to_string()),
            draw_mouse: true,
            ..MediaConfig::default()
        }
    }

    #[test]
    fn native_args_follow_the_old_order_and_values() {
        let cfg = test_config();
        let args = native_args(&cfg, 1, 2);
        let expected = [
            "--adapter",
            "1",
            "--output",
            "2",
            "--fps",
            "120",
            "--width",
            "2560",
            "--height",
            "1600",
            "--mbps",
            "30",
            "--cq",
            "21",
            "--gop",
            "60",
            "--preset",
            "p3",
            "--rc",
            "cbr",
            "--pointer",
            "1",
            "--codec",
            "h264",
            "--verbose",
        ];
        assert_eq!(
            args,
            expected.iter().map(|s| s.to_string()).collect::<Vec<_>>()
        );
    }

    #[test]
    fn native_args_defaults_gop_infinite_and_verbose_optional() {
        let cfg = MediaConfig {
            width: 1280,
            height: 720,
            fps: 60,
            ..MediaConfig::default()
        };
        let args = native_args(&cfg, 0, 0);
        let joined = args.join(" ");
        assert!(
            joined.contains("--gop 0 "),
            "gop defaults to infinite: {joined}"
        );
        assert!(
            joined.contains("--preset p1 "),
            "preset defaults to p1: {joined}"
        );
        assert!(joined.contains("--rc vbr "));
        assert!(joined.contains("--pointer 0 "));
        assert!(joined.contains("--codec h264 "));
        assert!(
            args.iter().any(|a| a == "--verbose"),
            "verbose is on by default: {joined}"
        );

        let cfg = MediaConfig {
            native_verbose: false,
            gop: Some(0),
            quality: 0,
            bitrate_mbps: 0,
            ..cfg
        };
        let args = native_args(&cfg, 0, 0);
        let joined = args.join(" ");
        assert!(
            !args.iter().any(|a| a == "--verbose"),
            "verbose can be switched off"
        );
        assert!(joined.contains("--gop 0 "));
        assert!(joined.contains("--cq 1 "), "quality is clamped: {joined}");
        assert!(joined.contains("--mbps 1 "), "bitrate is clamped: {joined}");
    }

    #[test]
    fn native_command_starts_with_the_exe_path() {
        let cfg = test_config();
        let argv = native_command(Path::new("C:/x/DroidCapture.exe"), &cfg, 0, 0);
        assert_eq!(argv[0], "C:/x/DroidCapture.exe");
        assert_eq!(&argv[1..], native_args(&cfg, 0, 0).as_slice());
        assert_eq!(
            native_list_command(Path::new("C:/x/DroidCapture.exe")),
            vec!["C:/x/DroidCapture.exe", "--list"]
        );
    }

    #[test]
    fn hevc_native_flag_is_used() {
        let cfg = MediaConfig {
            codec: Codec::Hevc,
            width: 640,
            height: 480,
            ..MediaConfig::default()
        };
        let args = native_args(&cfg, 0, 0);
        let i = args.iter().position(|a| a == "--codec").unwrap();
        assert_eq!(args[i + 1], "hevc");
    }
}
