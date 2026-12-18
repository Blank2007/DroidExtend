//! Live capture smoke test for dx-media.
//!
//! Runs one capture session against the real desktop, drains the frames for a
//! fixed duration, writes the JSONL trace through the same TraceSink the CLI
//! uses and prints a JSON summary: frame counts, measured frame rate, fresh
//! ratio, encode-time statistics, native perf windows and exit state.
//! The example only reads the screen; it never changes the desktop layout.

use std::env;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use dx_core::serde_json::{json, Value};
use dx_media::{
    describe_native_outputs, BackendAttempt, BackendPreference, CaptureRect, CapturedFrame, Codec,
    MediaCapture, MediaConfig, MediaLog, NativePerfLine, RateControl, TraceEvent, TraceSink,
};

const USAGE: &str = "\
capture_smoke -- live capture smoke test for dx-media

  --backend auto|native|ddagrab|gdigrab   backend preference (default auto)
  --width N --height N                    frame size in pixels (required)
  --fps N                                 frame rate (default 60)
  --rect L,T,W,H                          capture rectangle (default: full frame)
  --duration S                            seconds to drain frames (default 4)
  --trace PATH                            write JSONL TraceEvents to PATH
  --summary-out PATH                      also write the JSON summary to PATH
  --root PATH                             repository root holding tools/
  --encoder NAME                          ffmpeg encoder (default h264_nvenc)
  --codec h264|hevc                       codec (default h264)
  --quality N --bitrate N                 quality 1..=51, Mbps (defaults 20 / 20)
  --rc vbr|cbr                            rate control (default vbr)
  --gop N --preset P                      optional GOP and encoder preset
  --pointer 0|1                           draw the mouse pointer (default 0)
  --spatial-aq                            enable NVENC spatial AQ (ffmpeg only)
  --adapter N --output N                  native output selection
  --dda-adapter N --dda-output N          ddagrab output selection
  --queue N                               frame queue capacity (default 6)
  --startup-wait MS                       startup alive check (default 1200)
  --probe-timeout MS                      ddagrab probe timeout (default 8000)
  --no-verbose                            do not pass --verbose to DroidCapture.exe
  --idr-at S                              call request_idr() once after S seconds
  --list-native                           print DroidCapture.exe --list and exit
  -h, --help                              show this help
";

#[derive(Clone, Debug)]
struct Options {
    backend: BackendPreference,
    width: u32,
    height: u32,
    fps: u32,
    rect: Option<CaptureRect>,
    duration: f64,
    trace: Option<PathBuf>,
    summary_out: Option<PathBuf>,
    root: Option<PathBuf>,
    encoder: String,
    codec: Codec,
    quality: u8,
    bitrate_mbps: u32,
    rate_control: RateControl,
    gop: Option<u32>,
    preset: Option<String>,
    draw_mouse: bool,
    spatial_aq: bool,
    adapter: Option<u32>,
    output: Option<u32>,
    dda_adapter: Option<u32>,
    dda_output_idx: Option<u32>,
    queue_capacity: usize,
    startup_wait_ms: u64,
    probe_timeout_ms: u64,
    native_verbose: bool,
    idr_at: Option<f64>,
    list_native: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            backend: BackendPreference::Auto,
            width: 0,
            height: 0,
            fps: 60,
            rect: None,
            duration: 4.0,
            trace: None,
            summary_out: None,
            root: None,
            encoder: "h264_nvenc".to_string(),
            codec: Codec::H264,
            quality: 20,
            bitrate_mbps: 20,
            rate_control: RateControl::Vbr,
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
            probe_timeout_ms: 8000,
            native_verbose: true,
            idr_at: None,
            list_native: false,
        }
    }
}

fn value(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<String, String> {
    args.next().ok_or_else(|| format!("{flag} 需要一个值"))
}

fn number<T: FromStr>(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<T, String> {
    let raw = value(args, flag)?;
    raw.parse::<T>()
        .map_err(|_| format!("{flag} 的值无效: {raw}"))
}

fn parse_rect(raw: &str) -> Result<CaptureRect, String> {
    let parts: Vec<&str> = raw.split(',').map(str::trim).collect();
    if parts.len() != 4 {
        return Err(format!("--rect 需要 L,T,W,H 四个整数: {raw}"));
    }
    let parse = |s: &str| {
        s.parse::<i64>()
            .map_err(|_| format!("--rect 的值无效: {raw}"))
    };
    let (l, t, w, h) = (
        parse(parts[0])?,
        parse(parts[1])?,
        parse(parts[2])?,
        parse(parts[3])?,
    );
    let to_u32 = |v: i64| u32::try_from(v).map_err(|_| format!("--rect 的宽高必须非负: {raw}"));
    let left = i32::try_from(l).map_err(|_| format!("--rect 的 left 超出 i32: {raw}"))?;
    let top = i32::try_from(t).map_err(|_| format!("--rect 的 top 超出 i32: {raw}"))?;
    Ok(CaptureRect::new(left, top, to_u32(w)?, to_u32(h)?))
}

fn parse_args(args: Vec<String>) -> Result<Options, String> {
    let mut opts = Options::default();
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--backend" => {
                let v = value(&mut it, "--backend")?;
                opts.backend =
                    BackendPreference::parse(&v).ok_or_else(|| format!("未知 backend: {v}"))?;
            }
            "--width" => opts.width = number(&mut it, "--width")?,
            "--height" => opts.height = number(&mut it, "--height")?,
            "--fps" => opts.fps = number(&mut it, "--fps")?,
            "--rect" => opts.rect = Some(parse_rect(&value(&mut it, "--rect")?)?),
            "--duration" => opts.duration = number(&mut it, "--duration")?,
            "--trace" => opts.trace = Some(PathBuf::from(value(&mut it, "--trace")?)),
            "--summary-out" => {
                opts.summary_out = Some(PathBuf::from(value(&mut it, "--summary-out")?))
            }
            "--root" => opts.root = Some(PathBuf::from(value(&mut it, "--root")?)),
            "--encoder" => opts.encoder = value(&mut it, "--encoder")?,
            "--codec" => {
                let v = value(&mut it, "--codec")?;
                opts.codec = Codec::parse(&v).ok_or_else(|| format!("未知 codec: {v}"))?;
            }
            "--quality" => opts.quality = number(&mut it, "--quality")?,
            "--bitrate" => opts.bitrate_mbps = number(&mut it, "--bitrate")?,
            "--rc" => {
                let v = value(&mut it, "--rc")?;
                opts.rate_control =
                    RateControl::parse(&v).ok_or_else(|| format!("未知 rc: {v}"))?;
            }
            "--gop" => opts.gop = Some(number(&mut it, "--gop")?),
            "--preset" => opts.preset = Some(value(&mut it, "--preset")?),
            "--pointer" => match value(&mut it, "--pointer")?.as_str() {
                "0" => opts.draw_mouse = false,
                "1" => opts.draw_mouse = true,
                other => return Err(format!("--pointer 只能是 0 或 1: {other}")),
            },
            "--draw-mouse" => opts.draw_mouse = true,
            "--spatial-aq" => opts.spatial_aq = true,
            "--adapter" => opts.adapter = Some(number(&mut it, "--adapter")?),
            "--output" => opts.output = Some(number(&mut it, "--output")?),
            "--dda-adapter" => opts.dda_adapter = Some(number(&mut it, "--dda-adapter")?),
            "--dda-output" => opts.dda_output_idx = Some(number(&mut it, "--dda-output")?),
            "--queue" => opts.queue_capacity = number(&mut it, "--queue")?,
            "--startup-wait" => opts.startup_wait_ms = number(&mut it, "--startup-wait")?,
            "--probe-timeout" => opts.probe_timeout_ms = number(&mut it, "--probe-timeout")?,
            "--no-verbose" => opts.native_verbose = false,
            "--verbose" => opts.native_verbose = true,
            "--idr-at" => opts.idr_at = Some(number(&mut it, "--idr-at")?),
            "--list-native" => opts.list_native = true,
            other => return Err(format!("未知参数: {other}（--help 查看用法）")),
        }
    }
    if !opts.list_native {
        if opts.width == 0 || opts.height == 0 {
            return Err("缺少 --width / --height".to_string());
        }
        if !(0.1..=3600.0).contains(&opts.duration) {
            return Err(format!("--duration 超出 0.1..=3600 秒: {}", opts.duration));
        }
        if opts.queue_capacity == 0 {
            return Err("--queue 必须 >= 1".to_string());
        }
    }
    Ok(opts)
}

fn default_root() -> PathBuf {
    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    if cwd.join("tools").is_dir() {
        return cwd;
    }
    if let Some(parent) = cwd.parent() {
        if parent.join("tools").is_dir() {
            return parent.to_path_buf();
        }
    }
    cwd
}

fn build_config(opts: &Options) -> MediaConfig {
    MediaConfig {
        root: opts.root.clone().unwrap_or_else(default_root),
        backend: opts.backend,
        encoder: opts.encoder.clone(),
        codec: opts.codec,
        fps: opts.fps,
        width: opts.width,
        height: opts.height,
        rect: opts.rect.unwrap_or_default(),
        quality: opts.quality,
        rate_control: opts.rate_control,
        bitrate_mbps: opts.bitrate_mbps,
        gop: opts.gop,
        preset: opts.preset.clone(),
        draw_mouse: opts.draw_mouse,
        spatial_aq: opts.spatial_aq,
        adapter: opts.adapter,
        output: opts.output,
        dda_adapter: opts.dda_adapter,
        dda_output_idx: opts.dda_output_idx,
        queue_capacity: opts.queue_capacity,
        startup_wait_ms: opts.startup_wait_ms,
        native_verbose: opts.native_verbose,
        probe_timeout_ms: opts.probe_timeout_ms,
        ..MediaConfig::default()
    }
}

struct TraceState {
    writer: Option<BufWriter<File>>,
    capture: u64,
    backend_start: u64,
    backend_stop: u64,
    perf: Vec<NativePerfLine>,
}

fn make_trace(path: Option<&Path>) -> Result<(Arc<Mutex<TraceState>>, TraceSink), String> {
    let writer = match path {
        Some(p) => {
            if let Some(parent) = p.parent() {
                if !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(parent)
                        .map_err(|e| format!("无法创建 trace 目录 {}: {e}", parent.display()))?;
                }
            }
            Some(BufWriter::new(File::create(p).map_err(|e| {
                format!("无法创建 trace 文件 {}: {e}", p.display())
            })?))
        }
        None => None,
    };
    let state = Arc::new(Mutex::new(TraceState {
        writer,
        capture: 0,
        backend_start: 0,
        backend_stop: 0,
        perf: Vec::new(),
    }));
    let shared = Arc::clone(&state);
    let sink: TraceSink = Arc::new(move |event: &TraceEvent| {
        let mut st = shared.lock().unwrap_or_else(|e| e.into_inner());
        match event {
            TraceEvent::Capture { .. } => st.capture += 1,
            TraceEvent::NativePerf { perf, .. } => st.perf.push(perf.clone()),
            TraceEvent::BackendStart { .. } => st.backend_start += 1,
            TraceEvent::BackendStop { .. } => st.backend_stop += 1,
        }
        if let Some(w) = st.writer.as_mut() {
            let _ = w.write_all(event.to_json_line().as_bytes());
            let _ = w.flush();
        }
    });
    Ok((state, sink))
}

#[derive(Default)]
struct Accum {
    frames: u64,
    bytes: u64,
    keyframes: u64,
    fresh_true: u64,
    fresh_false: u64,
    paired: u64,
    unpaired: u64,
    enc: Vec<f64>,
    first_stamp: Option<u64>,
    last_stamp: Option<u64>,
    max_gap_us: u64,
    gaps_over_20ms: u64,
    steady_gaps: u64,
    steady_gap_us: u64,
}

impl Accum {
    fn add(&mut self, f: &CapturedFrame) {
        self.frames += 1;
        self.bytes += f.data.len() as u64;
        if f.keyframe {
            self.keyframes += 1;
        }
        match f.fresh {
            Some(true) => self.fresh_true += 1,
            Some(false) => self.fresh_false += 1,
            None => {}
        }
        if let Some(n) = &f.native {
            self.paired += 1;
            self.enc.push(n.enc_ms);
        } else {
            self.unpaired += 1;
        }
        if self.first_stamp.is_none() {
            self.first_stamp = Some(f.stamp_us);
        }
        if let Some(last) = self.last_stamp {
            let gap = f.stamp_us.saturating_sub(last);
            if gap > self.max_gap_us {
                self.max_gap_us = gap;
            }
            if gap > 20_000 {
                self.gaps_over_20ms += 1;
            } else if gap > 0 {
                self.steady_gaps += 1;
                self.steady_gap_us += gap;
            }
        }
        self.last_stamp = Some(f.stamp_us);
    }
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn enc_stats(enc: &mut [f64]) -> Option<Value> {
    if enc.is_empty() {
        return None;
    }
    enc.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = enc.len();
    let sum: f64 = enc.iter().sum();
    let pick = |p: usize| enc[((n - 1) * p) / 100];
    Some(json!({
        "n": n,
        "min": enc[0],
        "mean": round3(sum / n as f64),
        "p50": pick(50),
        "p90": pick(90),
        "max": enc[n - 1],
    }))
}

fn attempts_json(attempts: &[BackendAttempt]) -> Vec<Value> {
    attempts
        .iter()
        .map(|a| json!({"backend": a.backend, "ok": a.ok, "reason": a.reason}))
        .collect()
}

fn run(opts: Options) -> Result<i32, String> {
    let config = build_config(&opts);
    let log_start = Instant::now();
    let log: MediaLog = Arc::new(move |line: &str| {
        let ms = log_start.elapsed().as_millis();
        println!("[{ms:>6} ms] {line}");
    });

    if opts.list_native {
        let cap = MediaCapture::new(config, log, None);
        return match cap.list_native_outputs() {
            Ok(outputs) => {
                println!("{}", describe_native_outputs(&outputs));
                for o in &outputs {
                    println!(
                        "adapter={} output={} gpu={:?} device={:?} {}x{} at {},{} attached={}",
                        o.adapter,
                        o.output,
                        o.gpu,
                        o.device,
                        o.width,
                        o.height,
                        o.x,
                        o.y,
                        o.attached
                    );
                }
                Ok(0)
            }
            Err(e) => {
                eprintln!("capture_smoke: list_native_outputs failed: {e}");
                Ok(1)
            }
        };
    }

    let (trace_state, sink) = make_trace(opts.trace.as_deref())?;
    let cap = MediaCapture::new(config, log, Some(sink));

    let start_t0 = Instant::now();
    let started = cap.start();
    let startup_ms = start_t0.elapsed().as_secs_f64() * 1000.0;
    let (started_info, start_error) = match started {
        Ok(s) => (Some(s), None),
        Err(e) => (None, Some(e.to_string())),
    };

    let loop_start = Instant::now();
    let mut acc = Accum::default();
    let mut idr_result: Option<bool> = None;
    let mut dead_before_stop = false;
    let mut access_lost = false;
    let mut wall_s = 0.0f64;

    if started_info.is_some() {
        let deadline = loop_start + Duration::from_secs_f64(opts.duration);
        while Instant::now() < deadline {
            if let Some(t) = opts.idr_at {
                if idr_result.is_none() && loop_start.elapsed().as_secs_f64() >= t {
                    idr_result = Some(cap.request_idr());
                }
            }
            for f in &cap.get_frames(Duration::from_millis(50)) {
                acc.add(f);
            }
            if cap.dead() {
                dead_before_stop = true;
                break;
            }
            if cap.access_lost() {
                access_lost = true;
                break;
            }
        }
        wall_s = loop_start.elapsed().as_secs_f64();
        access_lost = access_lost || cap.access_lost();
        dead_before_stop = dead_before_stop || cap.dead();
    }

    // native_perf() and error_tail() describe the running backend, so snapshot
    // them before stop() tears it down. stats() keeps the final counters after
    // stop(), which is what dx-session's summary relies on.
    let last_perf = cap.native_perf();
    let error_tail = cap.error_tail();
    cap.stop();
    let stats = cap.stats();
    let exit_code = cap.last_exit_code();
    let attempts = cap.attempts();
    let backend_used = cap.backend_used();
    let (capture_events, nat_perf_events, start_events, stop_events) = {
        let mut st = trace_state.lock().unwrap_or_else(|e| e.into_inner());
        let perf_values: Vec<Value> = st.perf.iter().map(NativePerfLine::to_json).collect();
        st.perf = Vec::new();
        (st.capture, perf_values, st.backend_start, st.backend_stop)
    };

    let ok = started_info.is_some() && stats.frames > 0 && !dead_before_stop && !access_lost;
    let fps_actual = match (acc.first_stamp, acc.last_stamp) {
        (Some(first), Some(last)) if acc.frames > 1 && last > first => Some(round3(
            (acc.frames - 1) as f64 / ((last - first) as f64 / 1_000_000.0),
        )),
        _ => None,
    };
    let fps_wall = if wall_s > 0.0 {
        Some(round3(acc.frames as f64 / wall_s))
    } else {
        None
    };
    // Frame rate over intervals at or below 20 ms only: the startup queue
    // prefill leaves one long gap after the first frames were stamped.
    let fps_steady = if acc.steady_gap_us > 0 {
        Some(round3(
            acc.steady_gaps as f64 / (acc.steady_gap_us as f64 / 1_000_000.0),
        ))
    } else {
        None
    };
    let fresh_total = acc.fresh_true + acc.fresh_false;
    let fresh_ratio = if fresh_total > 0 {
        Some(round3(acc.fresh_true as f64 / fresh_total as f64))
    } else {
        None
    };
    let mut enc = std::mem::take(&mut acc.enc);
    let rect = opts.rect.unwrap_or_default();
    let rect_json =
        json!({"left": rect.left, "top": rect.top, "width": rect.width, "height": rect.height});

    let summary = json!({
        "ok": ok,
        "backend_requested": opts.backend.as_str(),
        "backend_used": backend_used,
        "started": started_info.as_ref().map(|s| json!({"backend": s.backend, "width": s.width, "height": s.height})),
        "start_error": start_error,
        "attempts": attempts_json(&attempts),
        "requested": {
            "encoder": opts.encoder,
            "codec": opts.codec.as_str(),
            "fps": opts.fps,
            "width": opts.width,
            "height": opts.height,
            "rect": rect_json,
            "duration_s": opts.duration,
            "queue_capacity": opts.queue_capacity,
        },
        "startup_ms": round3(startup_ms),
        "wall_s": round3(wall_s),
        "frames": stats.frames,
        "bytes": stats.bytes,
        "dropped": stats.dropped,
        "keyframes": acc.keyframes,
        "fresh_true": acc.fresh_true,
        "fresh_false": acc.fresh_false,
        "fresh_ratio": fresh_ratio,
        "paired": acc.paired,
        "unpaired": acc.unpaired,
        "fps_actual": fps_actual,
        "fps_wall": fps_wall,
        "fps_steady": fps_steady,
        "steady_gaps": acc.steady_gaps,
        "steady_gap_us": acc.steady_gap_us,
        "stamp_span_ms": match (acc.first_stamp, acc.last_stamp) { (Some(a), Some(b)) => Some(round3(b.saturating_sub(a) as f64 / 1000.0)), _ => None },
        "max_gap_ms": round3(acc.max_gap_us as f64 / 1000.0),
        "gaps_over_20ms": acc.gaps_over_20ms,
        "enc_ms": enc_stats(&mut enc),
        "native_perf": nat_perf_events,
        "last_native_perf": last_perf.as_ref().map(NativePerfLine::to_json),
        "idr_requested": idr_result,
        "dead_before_stop": dead_before_stop,
        "access_lost": access_lost,
        "error_tail": error_tail,
        "last_exit_code": exit_code,
        "trace_path": opts.trace.as_ref().map(|p| p.display().to_string()),
        "trace_counts": {
            "capture": capture_events,
            "native_perf": nat_perf_events.len(),
            "backend_start": start_events,
            "backend_stop": stop_events,
        },
    });

    let pretty =
        dx_core::serde_json::to_string_pretty(&summary).unwrap_or_else(|_| summary.to_string());
    println!("{pretty}");
    if let Some(path) = &opts.summary_out {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("无法创建 summary 目录 {}: {e}", parent.display()))?;
            }
        }
        std::fs::write(path, format!("{pretty}\n"))
            .map_err(|e| format!("无法写入 {}: {e}", path.display()))?;
    }
    Ok(if ok { 0 } else { 2 })
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!("{USAGE}");
        return;
    }
    let result = match parse_args(args) {
        Ok(opts) => run(opts),
        Err(msg) => Err(msg),
    };
    match result {
        Ok(code) => std::process::exit(code),
        Err(msg) => {
            eprintln!("capture_smoke: {msg}");
            std::process::exit(2);
        }
    }
}
