//! Process-backed capture backends, the bounded frame queue and MediaCapture.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use dx_core::clock::monotonic_us;
use dx_core::{DxError, Result};

use crate::annexb::{AnnexBSplitter, RawUnit};
use crate::ffmpeg::{
    describe_ddagrab_outputs, detect_ddagrab_outputs, ffmpeg_args, gpu_vendor, pick_ddagrab_output,
    DdagrabOutput, DdagrabSweep, EncoderKind, FfmpegInput, GpuVendor,
};
use crate::native::{
    describe_native_outputs, native_args, native_list_command, parse_native_frame_line,
    parse_native_list, parse_native_perf_line, pick_native_output, NativeFrameLine,
};
use crate::perf::NativeClockAligner;
use crate::trace::TraceEvent;
use crate::types::{
    BackendAttempt, BackendPreference, CaptureStarted, CapturedFrame, Codec, MediaConfig,
    MediaStats, NativeFrameInfo, NativeOutput, NativePerfLine,
};

/// Log sink used by MediaCapture: receives one formatted line at a time.
/// It is called from several threads (stdout reader, stderr reader, and the
/// start/stop caller), so the closure must synchronize its own output.
pub type MediaLog = Arc<dyn Fn(&str) + Send + Sync>;

/// Trace sink for TraceEvents; also called from several threads, so the
/// closure must synchronize its own output (for example with a Mutex).
pub type TraceSink = Arc<dyn Fn(&TraceEvent) + Send + Sync>;

/// Notice logged when the native backend was requested but cannot be used.
pub const NATIVE_UNAVAILABLE_NOTICE: &str =
    "原生采集不可用（需要 NVIDIA 显卡 + H.264/HEVC），改用 ffmpeg";

const MAX_STDERR_TAIL_BYTES: usize = 8192;
const MAX_PENDING_NATIVE_LINES: usize = 4096;
const READ_BUF_BYTES: usize = 64 * 1024;
const MONITOR_POLL: Duration = Duration::from_millis(10);
const STOP_JOIN_TIMEOUT: Duration = Duration::from_millis(3000);
const WAIT_SLICE: Duration = Duration::from_millis(50);
const NO_WINDOW: u32 = 0x0800_0000;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn configure_child(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(NO_WINDOW);
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}

/// A capture backend: one running encoder pipeline producing access units.
///
/// Implementations are shared across threads and every method takes &self.
pub trait CaptureBackend: Send + Sync {
    /// Name of this backend: native, ddagrab or gdigrab.
    fn backend_name(&self) -> &'static str;
    /// What was started: backend name plus the configured output size.
    fn started(&self) -> &CaptureStarted;
    /// Waits up to timeout for at least one frame, then returns every frame
    /// currently queued. The queue is bounded; the reader blocks instead of
    /// dropping frames.
    fn get_frames(&self, timeout: Duration) -> Vec<CapturedFrame>;
    /// Asks the encoder for a key frame. Only the native backend can do this
    /// (stdin byte i); ffmpeg backends return false.
    fn request_idr(&self) -> bool;
    /// Stops the pipeline: idempotent, kills the child, wakes waiters.
    fn stop(&self);
    /// True when the process exited on its own (not because stop was called).
    fn dead(&self) -> bool;
    /// True when the pipeline is running but no output arrived for limit.
    fn stalled(&self, limit: Duration) -> bool;
    /// True when stderr reported DXGI access loss (887a0026 / access lost).
    fn access_lost(&self) -> bool;
    /// The tail (at most 8 KiB) of the stderr text received so far.
    fn error_tail(&self) -> String;
    /// Frame and byte counters plus the native dropped counter.
    fn stats(&self) -> MediaStats;
    /// Latest perf line parsed from the native sidecar, if any.
    fn native_perf(&self) -> Option<NativePerfLine>;
    /// Exit code of the child once it has exited.
    fn exit_code(&self) -> Option<i32>;
}

/// Concrete backend: a child process whose stdout is an Annex-B elementary
/// stream and whose stderr carries native frame/perf lines or ffmpeg errors.
pub struct ProcessBackend {
    name: &'static str,
    native: bool,
    width: u32,
    height: u32,
    codec: Codec,
    started: CaptureStarted,
    queue_capacity: usize,
    log: MediaLog,
    trace: Option<TraceSink>,
    seq: Arc<AtomicU64>,
    queue: Mutex<VecDeque<CapturedFrame>>,
    queue_cv: Condvar,
    stats: Mutex<MediaStats>,
    tail: Mutex<String>,
    access_lost: AtomicBool,
    perf: Mutex<Option<NativePerfLine>>,
    pending: Mutex<VecDeque<NativeFrameLine>>,
    aligner: Mutex<NativeClockAligner>,
    child: Mutex<Option<Child>>,
    /// stdout pipe held back until startup is over (see start_deferred).
    deferred_stdout: Mutex<Option<ChildStdout>>,
    stdin: Mutex<Option<ChildStdin>>,
    threads: Mutex<Vec<JoinHandle<()>>>,
    exited: AtomicBool,
    stopped: AtomicBool,
    reader_done: AtomicBool,
    exit_code: Mutex<Option<i32>>,
    last_data_us: AtomicU64,
    unpaired: AtomicU64,
}

impl ProcessBackend {
    #[allow(clippy::too_many_arguments)]
    fn new(
        name: &'static str,
        native: bool,
        width: u32,
        height: u32,
        gpu: Option<String>,
        codec: Codec,
        queue_capacity: usize,
        log: MediaLog,
        trace: Option<TraceSink>,
        seq: Arc<AtomicU64>,
    ) -> Self {
        ProcessBackend {
            name,
            native,
            width,
            height,
            codec,
            started: CaptureStarted {
                backend: name.to_string(),
                width,
                height,
                gpu,
            },
            queue_capacity: queue_capacity.max(1),
            log,
            trace,
            seq,
            queue: Mutex::new(VecDeque::new()),
            queue_cv: Condvar::new(),
            stats: Mutex::new(MediaStats::default()),
            tail: Mutex::new(String::new()),
            access_lost: AtomicBool::new(false),
            perf: Mutex::new(None),
            pending: Mutex::new(VecDeque::new()),
            aligner: Mutex::new(NativeClockAligner::new()),
            child: Mutex::new(None),
            deferred_stdout: Mutex::new(None),
            stdin: Mutex::new(None),
            threads: Mutex::new(Vec::new()),
            exited: AtomicBool::new(false),
            stopped: AtomicBool::new(false),
            reader_done: AtomicBool::new(false),
            exit_code: Mutex::new(None),
            last_data_us: AtomicU64::new(monotonic_us()),
            unpaired: AtomicU64::new(0),
        }
    }

    /// Takes over a freshly spawned child (stdout/stderr/stdin must be piped)
    /// and starts the reader, stderr and monitor threads.
    fn start(self: &Arc<Self>, child: Child) -> Result<()> {
        self.start_inner(child, false)
    }

    /// Like start, but leaves the stdout reader unstarted until
    /// [begin_reader] is called.
    ///
    /// The start path sleeps startup_wait_ms before it knows whether the
    /// backend is alive. A reader running during that sleep fills the frame
    /// queue and blocks, so the frames buffered before start() returned carry
    /// old capture stamps and reach the phone hundreds of milliseconds late:
    /// the phone sees stale frames, skips to the next IDR and asks for a
    /// keyframe before the stream has even begun. Holding the reader back
    /// mirrors the legacy host (which started its reader after the same sleep):
    /// the helper blocks on its full stdout pipe, and the first frames the
    /// reader sees are stamped when the stream actually starts.
    fn start_deferred(self: &Arc<Self>, child: Child) -> Result<()> {
        self.start_inner(child, true)
    }

    /// Starts the stdout reader that was deferred by [start_deferred].
    fn begin_reader(self: &Arc<Self>) -> Result<()> {
        let Some(stdout) = lock(&self.deferred_stdout).take() else {
            return Ok(());
        };
        let me = Arc::clone(self);
        let reader = thread::Builder::new()
            .name(format!("dx-media-{}-out", self.name))
            .spawn(move || me.reader_loop(stdout))
            .map_err(|e| DxError::other(format!("无法启动 stdout 读取线程: {e}")))?;
        lock(&self.threads).push(reader);
        Ok(())
    }

    fn start_inner(self: &Arc<Self>, mut child: Child, defer_reader: bool) -> Result<()> {
        let Some(stdout) = child.stdout.take() else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(DxError::other("子进程没有 stdout 管道"));
        };
        let Some(stderr) = child.stderr.take() else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(DxError::other("子进程没有 stderr 管道"));
        };
        let stdin = child.stdin.take();
        *lock(&self.stdin) = stdin;
        *lock(&self.child) = Some(child);
        self.last_data_us.store(monotonic_us(), Ordering::Relaxed);

        if defer_reader {
            *lock(&self.deferred_stdout) = Some(stdout);
        } else {
            let me = Arc::clone(self);
            let reader = thread::Builder::new()
                .name(format!("dx-media-{}-out", self.name))
                .spawn(move || me.reader_loop(stdout));
            let reader = match reader {
                Ok(h) => h,
                Err(e) => {
                    self.shutdown();
                    return Err(DxError::other(format!("无法启动 stdout 读取线程: {e}")));
                }
            };
            lock(&self.threads).push(reader);
        }

        let me = Arc::clone(self);
        let err = thread::Builder::new()
            .name(format!("dx-media-{}-err", self.name))
            .spawn(move || me.stderr_loop(stderr));
        let err = match err {
            Ok(h) => h,
            Err(e) => {
                self.shutdown();
                return Err(DxError::other(format!("无法启动 stderr 读取线程: {e}")));
            }
        };
        lock(&self.threads).push(err);

        let me = Arc::clone(self);
        let mon = thread::Builder::new()
            .name(format!("dx-media-{}-mon", self.name))
            .spawn(move || me.monitor_loop());
        let mon = match mon {
            Ok(h) => h,
            Err(e) => {
                self.shutdown();
                return Err(DxError::other(format!("无法启动进程监控线程: {e}")));
            }
        };
        lock(&self.threads).push(mon);
        Ok(())
    }

    fn reader_loop(&self, stdout: ChildStdout) {
        self.pump(stdout);
    }

    /// Reads raw bytes, splits access units and delivers them. Returns at EOF
    /// or after stop; the trailing incomplete access unit is discarded.
    fn pump(&self, mut src: impl Read) {
        let mut splitter = AnnexBSplitter::new(self.codec);
        let mut buf = vec![0u8; READ_BUF_BYTES];
        loop {
            if self.stopped.load(Ordering::SeqCst) {
                break;
            }
            match src.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    self.last_data_us.store(monotonic_us(), Ordering::Relaxed);
                    let units = splitter.push(&buf[..n]);
                    if units.is_empty() {
                        continue;
                    }
                    // One host stamp per read; units completed by the same read
                    // share it, later reads get a later stamp.
                    let stamp = monotonic_us();
                    for unit in units {
                        self.deliver(unit, stamp);
                        if self.stopped.load(Ordering::SeqCst) {
                            break;
                        }
                    }
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
        self.reader_done.store(true, Ordering::SeqCst);
        self.queue_cv.notify_all();
    }

    fn deliver(&self, unit: RawUnit, stamp: u64) {
        if self.stopped.load(Ordering::SeqCst) {
            return;
        }
        let mut fresh = None;
        let mut native_frame = None;
        let mut native_t_out_us = None;
        let mut enc_ms = None;
        let mut done_est = None;
        let mut start_est = None;
        let mut info = None;
        if self.native {
            let line = lock(&self.pending).pop_front();
            match line {
                Some(l) => {
                    fresh = Some(l.fresh);
                    native_frame = Some(l.frame_index);
                    native_t_out_us = Some(l.t_out_us);
                    enc_ms = Some(l.enc_ms);
                    let est = {
                        let mut aligner = lock(&self.aligner);
                        aligner.update(stamp, l.t_out_us);
                        aligner.estimate(stamp, l.t_out_us, l.enc_ms)
                    };
                    if let Some((done, start)) = est {
                        done_est = Some(done);
                        start_est = Some(start);
                    }
                    info = Some(NativeFrameInfo {
                        frame_index: l.frame_index,
                        t_out_us: l.t_out_us,
                        enc_ms: l.enc_ms,
                        fresh: l.fresh,
                        bytes: l.bytes,
                        width: self.width,
                        height: self.height,
                    });
                }
                None => {
                    let n = self.unpaired.fetch_add(1, Ordering::Relaxed);
                    if n < 3 {
                        (self.log)(&format!(
                            "  {}: 访问单元没有可配对的 native verbose 帧行（检查 native_verbose）",
                            self.name
                        ));
                    }
                }
            }
        }
        let bytes = unit.data.len();
        let keyframe = unit.keyframe;
        let frame = CapturedFrame {
            data: unit.data,
            keyframe,
            stamp_us: stamp,
            fresh,
            native: info,
        };
        {
            // Bounded queue: block the reader while full, never drop.
            let mut q = lock(&self.queue);
            while q.len() >= self.queue_capacity && !self.stopped.load(Ordering::SeqCst) {
                let (guard, _) = self
                    .queue_cv
                    .wait_timeout(q, WAIT_SLICE)
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                q = guard;
            }
            if self.stopped.load(Ordering::SeqCst) {
                return;
            }
            q.push_back(frame);
        }
        {
            let mut st = lock(&self.stats);
            st.frames += 1;
            st.bytes += bytes as u64;
        }
        self.queue_cv.notify_all();
        if let Some(trace) = &self.trace {
            let seq = self.seq.fetch_add(1, Ordering::SeqCst);
            trace(&TraceEvent::Capture {
                seq,
                backend: self.name.to_string(),
                keyframe,
                bytes,
                t_stamp_us: stamp,
                fresh,
                native_frame,
                native_t_out_us,
                enc_ms,
                native_t_enc_done_est_us: done_est,
                native_t_enc_start_est_us: start_est,
            });
        }
    }

    fn stderr_loop(&self, stderr: impl Read) {
        let mut reader = BufReader::new(stderr);
        let mut raw: Vec<u8> = Vec::new();
        loop {
            raw.clear();
            match reader.read_until(b'\n', &mut raw) {
                Ok(0) => break,
                Ok(_) => {}
                Err(ref e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
            let text = String::from_utf8_lossy(&raw).into_owned();
            let line = text.trim_end_matches(['\r', '\n']);
            if line.is_empty() {
                continue;
            }
            {
                let mut tail = lock(&self.tail);
                tail.push_str(line);
                tail.push('\n');
                if tail.len() > MAX_STDERR_TAIL_BYTES {
                    let mut cut = tail.len() - MAX_STDERR_TAIL_BYTES;
                    while cut < tail.len() && !tail.is_char_boundary(cut) {
                        cut += 1;
                    }
                    let kept = tail[cut..].to_string();
                    *tail = kept;
                }
            }
            let lower = line.to_ascii_lowercase();
            if (lower.contains("887a0026") || lower.contains("access lost"))
                && !self.access_lost.swap(true, Ordering::SeqCst)
            {
                (self.log)(&format!(
                    "  {}: 采集访问丢失（access lost）: {line}",
                    self.name
                ));
            }
            if self.native {
                if let Some(frame) = parse_native_frame_line(line) {
                    let mut pending = lock(&self.pending);
                    if pending.len() >= MAX_PENDING_NATIVE_LINES {
                        pending.pop_front();
                    }
                    pending.push_back(frame);
                    continue;
                }
                if let Some(perf) = parse_native_perf_line(line) {
                    *lock(&self.perf) = Some(perf.clone());
                    if let Some(trace) = &self.trace {
                        trace(&TraceEvent::NativePerf {
                            t_us: monotonic_us(),
                            perf,
                        });
                    }
                    continue;
                }
            }
            (self.log)(&format!("  [{}] {line}", self.name));
        }
    }

    fn monitor_loop(&self) {
        loop {
            if self.stopped.load(Ordering::SeqCst) {
                break;
            }
            let mut done: Option<Option<i32>> = None;
            {
                let mut guard = lock(&self.child);
                if let Some(child) = guard.as_mut() {
                    match child.try_wait() {
                        Ok(Some(status)) => done = Some(status.code()),
                        Ok(None) => {}
                        Err(_) => done = Some(None),
                    }
                } else {
                    done = Some(None);
                }
            }
            if let Some(code) = done {
                if let Some(c) = code {
                    *lock(&self.exit_code) = Some(c);
                }
                self.exited.store(true, Ordering::SeqCst);
                self.queue_cv.notify_all();
                break;
            }
            thread::sleep(MONITOR_POLL);
        }
    }

    /// Stops the process and joins its threads with a bounded wait. Idempotent.
    fn shutdown(&self) {
        if self.stopped.swap(true, Ordering::SeqCst) {
            return;
        }
        self.queue_cv.notify_all();
        lock(&self.stdin).take();
        {
            let mut guard = lock(&self.child);
            if let Some(mut child) = guard.take() {
                let _ = child.kill();
                if let Ok(status) = child.wait() {
                    let mut code = lock(&self.exit_code);
                    if code.is_none() {
                        *code = status.code();
                    }
                }
            }
        }
        self.exited.store(true, Ordering::SeqCst);
        self.queue_cv.notify_all();
        let handles = std::mem::take(&mut *lock(&self.threads));
        for handle in handles {
            let _ = join_with_timeout(handle, STOP_JOIN_TIMEOUT);
        }
    }
}

impl Drop for ProcessBackend {
    fn drop(&mut self) {
        self.shutdown();
    }
}

impl CaptureBackend for ProcessBackend {
    fn backend_name(&self) -> &'static str {
        self.name
    }

    fn started(&self) -> &CaptureStarted {
        &self.started
    }

    fn get_frames(&self, timeout: Duration) -> Vec<CapturedFrame> {
        let deadline = Instant::now() + timeout;
        let mut q = lock(&self.queue);
        loop {
            if !q.is_empty() {
                break;
            }
            if self.stopped.load(Ordering::SeqCst) || self.reader_done.load(Ordering::SeqCst) {
                break;
            }
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            let (guard, _) = self
                .queue_cv
                .wait_timeout(q, deadline - now)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            q = guard;
        }
        let mut out = Vec::new();
        while let Some(frame) = q.pop_front() {
            out.push(frame);
        }
        if !out.is_empty() {
            self.queue_cv.notify_all();
        }
        out
    }

    fn request_idr(&self) -> bool {
        if !self.native || self.stopped.load(Ordering::SeqCst) || self.exited.load(Ordering::SeqCst)
        {
            return false;
        }
        let mut guard = lock(&self.stdin);
        match guard.as_mut() {
            Some(stdin) => stdin.write_all(b"i").and_then(|()| stdin.flush()).is_ok(),
            None => false,
        }
    }

    fn stop(&self) {
        self.shutdown();
    }

    fn dead(&self) -> bool {
        self.exited.load(Ordering::SeqCst) && !self.stopped.load(Ordering::SeqCst)
    }

    fn stalled(&self, limit: Duration) -> bool {
        if self.stopped.load(Ordering::SeqCst) || self.exited.load(Ordering::SeqCst) {
            return false;
        }
        let last = self.last_data_us.load(Ordering::Relaxed);
        monotonic_us().saturating_sub(last) > limit.as_micros() as u64
    }

    fn access_lost(&self) -> bool {
        self.access_lost.load(Ordering::SeqCst)
    }

    fn error_tail(&self) -> String {
        lock(&self.tail).clone()
    }

    fn stats(&self) -> MediaStats {
        let mut s = *lock(&self.stats);
        if let Some(perf) = lock(&self.perf).as_ref() {
            s.dropped = perf.dropped;
        }
        s
    }

    fn native_perf(&self) -> Option<NativePerfLine> {
        lock(&self.perf).clone()
    }

    fn exit_code(&self) -> Option<i32> {
        *lock(&self.exit_code)
    }
}

fn join_with_timeout(handle: JoinHandle<()>, timeout: Duration) -> bool {
    let (tx, rx) = mpsc::channel::<()>();
    let watcher = thread::spawn(move || {
        let _ = handle.join();
        let _ = tx.send(());
    });
    let finished = rx.recv_timeout(timeout).is_ok();
    if finished {
        let _ = watcher.join();
    }
    finished
}

fn last_nonempty_line(text: &str) -> String {
    text.lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .map_or_else(
            || "没有 stderr 输出".to_string(),
            |l| l.trim().chars().take(200).collect(),
        )
}

struct CommandOutput {
    status: Option<i32>,
    stdout: String,
    stderr: String,
    timed_out: bool,
}

/// Runs a command with stdin closed and both pipes captured; kills it at the
/// deadline. Reader threads drain the pipes so the child cannot block on them.
fn run_command_with_timeout(
    argv: &[String],
    timeout: Duration,
) -> std::result::Result<CommandOutput, String> {
    let Some((exe, args)) = argv.split_first() else {
        return Err("命令为空".to_string());
    };
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    configure_child(&mut cmd);
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("无法启动进程（{exe}）: {e}"))?;
    let out_pipe = child.stdout.take();
    let err_pipe = child.stderr.take();
    let out_reader = thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut s) = out_pipe {
            let _ = s.read_to_end(&mut buf);
        }
        buf
    });
    let err_reader = thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut s) = err_pipe {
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
                thread::sleep(Duration::from_millis(10));
            }
            Err(_) => break None,
        }
    };
    let stdout = String::from_utf8_lossy(&out_reader.join().unwrap_or_default()).into_owned();
    let stderr = String::from_utf8_lossy(&err_reader.join().unwrap_or_default()).into_owned();
    Ok(CommandOutput {
        status,
        stdout,
        stderr,
        timed_out,
    })
}

#[derive(Default)]
struct CaptureState {
    backend: Option<Arc<dyn CaptureBackend>>,
    started: Option<CaptureStarted>,
    backend_used: Option<String>,
    last_exit_code: Option<i32>,
    attempts: Vec<BackendAttempt>,
    /// Final counters of the most recently stopped backend; stays readable
    /// after stop() until the next start() attempts anything.
    last_stats: MediaStats,
}

/// Chooses the candidate backend order for one start attempt.
///
/// Returns the ordered candidate names and human-readable notices to log
/// first. Candidates whose executable is missing are still attempted so that
/// their failure lands in the attempts list with a concrete reason.
fn plan_backends(cfg: &MediaConfig, native_exe_exists: bool) -> (Vec<&'static str>, Vec<String>) {
    let kind = EncoderKind::from_encoder(&cfg.encoder);
    let hw = kind.is_hardware();
    let native_ok = kind == EncoderKind::Nvenc && native_exe_exists;
    let ffmpeg_order = || -> Vec<&'static str> {
        if hw {
            vec!["ddagrab", "gdigrab"]
        } else {
            vec!["gdigrab", "ddagrab"]
        }
    };
    match cfg.backend {
        BackendPreference::Auto => {
            if native_ok {
                (vec!["native", "ddagrab", "gdigrab"], Vec::new())
            } else if hw {
                (vec!["ddagrab", "gdigrab"], Vec::new())
            } else {
                (vec!["gdigrab", "ddagrab"], Vec::new())
            }
        }
        BackendPreference::Native => {
            if native_ok {
                (vec!["native"], Vec::new())
            } else {
                (ffmpeg_order(), vec![NATIVE_UNAVAILABLE_NOTICE.to_string()])
            }
        }
        BackendPreference::Ddagrab => (vec!["ddagrab"], Vec::new()),
        BackendPreference::Gdigrab => (vec!["gdigrab"], Vec::new()),
    }
}

/// True when the native sidecar reported an attached output on `adapter`.
fn adapter_has_native_output(outputs: &[NativeOutput], adapter: u32) -> bool {
    outputs.iter().any(|o| o.adapter == adapter && o.attached)
}

fn adapter_gpu_name(sweep: &DdagrabSweep, adapter: u32) -> Option<String> {
    sweep
        .adapters
        .iter()
        .find(|(idx, _)| *idx == adapter)
        .map(|(_, name)| name.clone())
}

fn adapter_vendor(sweep: &DdagrabSweep, adapter: u32) -> GpuVendor {
    adapter_gpu_name(sweep, adapter).map_or(GpuVendor::Other, |name| gpu_vendor(&name))
}

/// Picks the adapter holding the encoder's hardware device for a ddagrab
/// capture on `capture_adapter`.
///
/// - `Ok(None)`: the encoder runs on the capture adapter itself (same vendor,
///   or the capture adapter's vendor is unknown so the single-device path is
///   tried).
/// - `Ok(Some(index))`: cross-GPU pair, the encoder device lives on `index`.
/// - `Err(reason)`: the encoder needs a vendor that is not present at all.
fn encoder_adapter_for(
    sweep: &DdagrabSweep,
    encoder: &str,
    capture_adapter: u32,
) -> std::result::Result<Option<u32>, String> {
    let kind = EncoderKind::from_encoder(encoder);
    let Some(want) = kind.preferred_vendor() else {
        return Ok(None);
    };
    let cap_vendor = adapter_vendor(sweep, capture_adapter);
    if cap_vendor == want {
        return Ok(None);
    }
    if let Some((idx, _)) = sweep
        .adapters
        .iter()
        .find(|(_, name)| gpu_vendor(name) == want)
    {
        return Ok(Some(*idx));
    }
    if cap_vendor == GpuVendor::Other {
        // The probe did not name the capture adapter; let the single-device
        // path try it rather than failing on a guess.
        return Ok(None);
    }
    let cap_name = adapter_gpu_name(sweep, capture_adapter)
        .unwrap_or_else(|| format!("显卡{capture_adapter}"));
    let want_name = match want {
        GpuVendor::Nvidia => "NVIDIA",
        GpuVendor::Amd => "AMD",
        GpuVendor::Intel => "Intel",
        GpuVendor::Other => "?",
    };
    Err(format!(
        "ddagrab 采集显卡（{cap_name}）与编码器 {encoder} 不匹配，且没有检测到 {want_name} 显卡"
    ))
}

/// Orchestrates capture startup, backend fallback, frame delivery and restart.
///
/// Every method takes &self; the capture is shared across threads. Expensive
/// state is behind mutexes, and start/stop are serialized internally.
pub struct MediaCapture {
    config: MediaConfig,
    log: MediaLog,
    trace: Option<TraceSink>,
    fps_target: std::sync::atomic::AtomicU32,
    seq: Arc<AtomicU64>,
    state: Mutex<CaptureState>,
    start_lock: Mutex<()>,
    dda_cache: Mutex<Option<DdagrabSweep>>,
}

impl MediaCapture {
    /// Creates a capture from a configuration. Nothing is started yet.
    pub fn new(config: MediaConfig, log: MediaLog, trace: Option<TraceSink>) -> Self {
        let fps = config.fps;
        MediaCapture {
            config,
            log,
            trace,
            fps_target: std::sync::atomic::AtomicU32::new(fps),
            seq: Arc::new(AtomicU64::new(0)),
            state: Mutex::new(CaptureState::default()),
            start_lock: Mutex::new(()),
            dda_cache: Mutex::new(None),
        }
    }

    /// The configuration this capture was created with (the fps field keeps
    /// the constructor value; the effective target is returned by fps()).
    #[must_use]
    pub fn config(&self) -> &MediaConfig {
        &self.config
    }

    /// The frame rate used by the next start (initially config.fps).
    #[must_use]
    pub fn fps(&self) -> u32 {
        self.fps_target.load(Ordering::SeqCst)
    }

    /// Changes the frame rate used by the next start() call, which is when it
    /// takes effect (a running backend keeps its rate). Valid range 1..=480.
    pub fn set_fps(&self, fps: u32) -> Result<()> {
        if !(1..=480).contains(&fps) {
            return Err(DxError::invalid(format!(
                "fps 超出范围 1..=480（当前 {fps}）"
            )));
        }
        self.fps_target.store(fps, Ordering::SeqCst);
        Ok(())
    }

    fn emit(&self, event: &TraceEvent) {
        if let Some(trace) = &self.trace {
            trace(event);
        }
    }

    fn current(&self) -> Option<Arc<dyn CaptureBackend>> {
        lock(&self.state).backend.clone()
    }

    /// Stops the running backend, if any, and emits its BackendStop event.
    /// Idempotent; safe when nothing runs.
    pub fn stop(&self) {
        let backend = lock(&self.state).backend.take();
        if let Some(b) = backend {
            b.stop();
            let stats = b.stats();
            let code = b.exit_code();
            let mut st = lock(&self.state);
            st.last_stats = stats;
            if code.is_some() {
                st.last_exit_code = code;
            }
            drop(st);
            self.emit(&TraceEvent::BackendStop {
                backend: b.backend_name().to_string(),
                frames: stats.frames,
                bytes: stats.bytes,
                dropped: stats.dropped,
            });
            (self.log)(&format!(
                "  {} 采集已停止: 帧 {}，字节 {}，dropped {}",
                b.backend_name(),
                stats.frames,
                stats.bytes,
                stats.dropped
            ));
        }
    }

    /// Starts capture, trying candidate backends in contract order.
    ///
    /// Any previously running backend is stopped first. Returns the started
    /// backend description, records attempts, and logs each attempt. When all
    /// candidates fail the error message carries every reason.
    pub fn start(&self) -> Result<CaptureStarted> {
        let _serial = lock(&self.start_lock);
        let mut cfg = self.config.clone();
        cfg.fps = self.fps_target.load(Ordering::SeqCst);
        cfg.validate()?;
        self.stop();
        {
            let mut st = lock(&self.state);
            st.attempts.clear();
            st.started = None;
            st.backend_used = None;
            st.last_exit_code = None;
            st.last_stats = MediaStats::default();
        }
        let mut native_exe_exists = cfg.native_exe_exists();
        let mut adapter_notice: Option<String> = None;
        if native_exe_exists && EncoderKind::from_encoder(&cfg.encoder) == EncoderKind::Nvenc {
            if let Some(adapter) = cfg.adapter {
                if let Ok(outputs) = self.list_native_outputs() {
                    if !adapter_has_native_output(&outputs, adapter) {
                        native_exe_exists = false;
                        adapter_notice = Some(format!(
                            "所选采集显卡 显卡{adapter} 没有原生采集输出，跳过原生采集"
                        ));
                    }
                }
            }
        }
        let (plan, notices) = plan_backends(&cfg, native_exe_exists);
        if let Some(notice) = &adapter_notice {
            (self.log)(notice);
        }
        for notice in &notices {
            (self.log)(notice);
        }
        let mut attempts: Vec<BackendAttempt> = Vec::new();
        for (index, name) in plan.iter().enumerate() {
            let name = *name;
            let result: Result<Arc<dyn CaptureBackend>> = match name {
                "native" => self.try_start_native(&cfg),
                "ddagrab" => self.try_start_ddagrab(&cfg),
                "gdigrab" => self.try_start_gdigrab(&cfg),
                other => Err(DxError::other(format!("未知后端: {other}"))),
            };
            match result {
                Ok(backend) => {
                    let started = backend.started().clone();
                    attempts.push(BackendAttempt {
                        backend: name.to_string(),
                        ok: true,
                        reason: None,
                    });
                    self.emit(&TraceEvent::BackendStart {
                        backend: name.to_string(),
                        attempt: index as u32,
                        ok: true,
                        reason: None,
                    });
                    (self.log)(&format!(
                        "  {name} 采集已开始 {}x{}@{}",
                        started.width, started.height, cfg.fps
                    ));
                    let mut st = lock(&self.state);
                    st.backend = Some(backend);
                    st.started = Some(started.clone());
                    st.backend_used = Some(name.to_string());
                    st.attempts = attempts;
                    return Ok(started);
                }
                Err(e) => {
                    let reason = e.to_string();
                    (self.log)(&format!("  {name} 启动失败: {reason}"));
                    self.emit(&TraceEvent::BackendStart {
                        backend: name.to_string(),
                        attempt: index as u32,
                        ok: false,
                        reason: Some(reason.clone()),
                    });
                    attempts.push(BackendAttempt {
                        backend: name.to_string(),
                        ok: false,
                        reason: Some(reason),
                    });
                }
            }
        }
        let summary = if attempts.is_empty() {
            "没有可用后端".to_string()
        } else {
            attempts
                .iter()
                .map(|a| format!("{}: {}", a.backend, a.reason.clone().unwrap_or_default()))
                .collect::<Vec<_>>()
                .join("; ")
        };
        lock(&self.state).attempts = attempts;
        Err(DxError::other(format!("采集启动失败: {summary}")))
    }

    fn try_start_gdigrab(&self, cfg: &MediaConfig) -> Result<Arc<dyn CaptureBackend>> {
        let exe = cfg.ffmpeg_exe_path();
        if !cfg.ffmpeg_exe_exists() {
            return Err(DxError::other(format!(
                "ffmpeg.exe 未找到: {}",
                exe.display()
            )));
        }
        let args = ffmpeg_args(cfg, &FfmpegInput::Gdigrab);
        self.spawn_and_wait(cfg, &exe, &args, "gdigrab", false, None)
    }

    fn ddagrab_sweep(&self, exe: &Path, timeout_ms: u64) -> DdagrabSweep {
        let mut cache = lock(&self.dda_cache);
        if let Some(sweep) = cache.as_ref() {
            return sweep.clone();
        }
        let sweep = detect_ddagrab_outputs(exe, Duration::from_millis(timeout_ms.max(1)));
        *cache = Some(sweep.clone());
        sweep
    }

    fn try_start_ddagrab(&self, cfg: &MediaConfig) -> Result<Arc<dyn CaptureBackend>> {
        let exe = cfg.ffmpeg_exe_path();
        if !cfg.ffmpeg_exe_exists() {
            return Err(DxError::other(format!(
                "ffmpeg.exe 未找到: {}",
                exe.display()
            )));
        }
        let kind = EncoderKind::from_encoder(&cfg.encoder);
        if !kind.is_hardware() {
            return Err(DxError::other(format!(
                "ddagrab 需要硬件编码器（nvenc/amf/qsv），当前编码器: {}",
                cfg.encoder
            )));
        }
        let rect = cfg.effective_rect();
        let explicit_idx = cfg.dda_output_idx.or(cfg.output);
        let explicit_adapter = cfg.dda_adapter.or(cfg.adapter);
        // One sweep per capture instance: it yields the output sizes (so a
        // mismatched size gets downloaded/scaled) and the adapter names (so
        // the capture adapter can be paired with the encoder's GPU).
        let sweep = self.ddagrab_sweep(&exe, cfg.probe_timeout_ms);
        let (adapter, output_idx, native_size, gpu) = match explicit_idx {
            Some(idx) => {
                let adapter = explicit_adapter.unwrap_or(0);
                let gpu_name = adapter_gpu_name(&sweep, adapter);
                let cached = sweep
                    .outputs
                    .iter()
                    .find(|o| o.adapter == adapter && o.output_idx == idx)
                    .map(|o| {
                        (
                            o.width,
                            o.height,
                            o.gpu.clone().or_else(|| gpu_name.clone()),
                        )
                    });
                match cached {
                    Some((w, h, gpu)) => (adapter, idx, Some((w, h)), gpu),
                    None => (adapter, idx, None, gpu_name),
                }
            }
            None => {
                (self.log)(&format!(
                    "  ddagrab 探测: {}",
                    describe_ddagrab_outputs(&sweep.outputs, &sweep.adapters)
                ));
                // Auto mode: prefer outputs on the encoder vendor's GPU so AMF
                // runs on AMD and NVENC on NVIDIA; fall back to every output
                // when the preferred GPU has no display of the requested size
                // (the cross-GPU path below still handles that case).
                let candidates: Vec<DdagrabOutput> = match explicit_adapter {
                    Some(a) => sweep
                        .outputs
                        .iter()
                        .filter(|o| o.adapter == a)
                        .cloned()
                        .collect(),
                    None => {
                        let preferred: Vec<DdagrabOutput> =
                            kind.preferred_vendor().map_or_else(Vec::new, |vendor| {
                                sweep
                                    .outputs
                                    .iter()
                                    .filter(|o| adapter_vendor(&sweep, o.adapter) == vendor)
                                    .cloned()
                                    .collect()
                            });
                        if preferred.is_empty() {
                            sweep.outputs.clone()
                        } else {
                            preferred
                        }
                    }
                };
                let gpu_name = explicit_adapter.and_then(|a| adapter_gpu_name(&sweep, a));
                let picked = pick_ddagrab_output(&candidates, rect);
                let (candidates, picked) = match (picked, explicit_adapter) {
                    (None, None) => {
                        let all = sweep.outputs.clone();
                        let picked = pick_ddagrab_output(&all, rect);
                        (all, picked)
                    }
                    _ => (candidates, picked),
                };
                match picked {
                    Some(i) => {
                        let o = &candidates[i];
                        (
                            o.adapter,
                            o.output_idx,
                            Some((o.width, o.height)),
                            o.gpu
                                .clone()
                                .or_else(|| adapter_gpu_name(&sweep, o.adapter))
                                .or(gpu_name),
                        )
                    }
                    None => {
                        let mut reason = match explicit_adapter {
                            Some(a) => {
                                let name = adapter_gpu_name(&sweep, a)
                                    .map_or_else(String::new, |n| format!("（{n}）"));
                                format!(
                                    "所选采集显卡 显卡{a}{name} 没有可用的 ddagrab 输出（候选: {}）",
                                    describe_ddagrab_outputs(&candidates, &sweep.adapters)
                                )
                            }
                            None => format!(
                                "无法唯一确定 {}x{} 对应的 ddagrab 输出（候选: {}）",
                                rect.width,
                                rect.height,
                                describe_ddagrab_outputs(&candidates, &sweep.adapters)
                            ),
                        };
                        if let Some(first_err) = sweep.errors.first() {
                            reason.push_str(&format!("；探测错误示例: {first_err}"));
                        }
                        return Err(DxError::other(reason));
                    }
                }
            }
        };
        let encoder_adapter = match encoder_adapter_for(&sweep, &cfg.encoder, adapter) {
            Ok(enc) => enc,
            Err(reason) => return Err(DxError::other(reason)),
        };
        if let Some(enc) = encoder_adapter {
            let cap_name =
                adapter_gpu_name(&sweep, adapter).unwrap_or_else(|| format!("显卡{adapter}"));
            let enc_name = adapter_gpu_name(&sweep, enc).unwrap_or_else(|| format!("显卡{enc}"));
            (self.log)(&format!(
                "  ddagrab: 采集显卡 {cap_name} 与编码器 {} 不在同一块显卡，改为下载硬件帧后由 {enc_name} 编码",
                cfg.encoder
            ));
        }
        if let Some((nw, nh)) = native_size {
            if nw != cfg.width || nh != cfg.height {
                (self.log)(&format!(
                    "  ddagrab: 输出 {nw}x{nh} 与请求 {}x{} 不一致，将下载并缩放",
                    cfg.width, cfg.height
                ));
            }
        }
        let input = FfmpegInput::Ddagrab {
            adapter,
            output_idx,
            native_size,
            encoder_adapter,
        };
        let args = ffmpeg_args(cfg, &input);
        self.spawn_and_wait(cfg, &exe, &args, "ddagrab", false, gpu)
    }

    fn try_start_native(&self, cfg: &MediaConfig) -> Result<Arc<dyn CaptureBackend>> {
        let exe = cfg.native_exe_path();
        if !cfg.native_exe_exists() {
            return Err(DxError::other(format!(
                "DroidCapture.exe 未找到: {}",
                exe.display()
            )));
        }
        let outputs = self.list_native_outputs()?;
        (self.log)(&format!(
            "  原生采集输出: {}",
            describe_native_outputs(&outputs)
        ));
        if outputs.is_empty() {
            return Err(DxError::other(
                "DroidCapture.exe --list 没有列出任何已连接的输出",
            ));
        }
        let rect = cfg.effective_rect();
        let (adapter, output) = match (cfg.adapter, cfg.output) {
            (Some(a), Some(o)) => (a, o),
            _ => {
                let candidates: Vec<NativeOutput> = match cfg.adapter {
                    Some(a) => outputs.iter().filter(|o| o.adapter == a).cloned().collect(),
                    None => outputs.clone(),
                };
                match pick_native_output(&candidates, rect) {
                    Some(i) => (candidates[i].adapter, candidates[i].output),
                    None => {
                        let reason = match cfg.adapter {
                            Some(a) => format!(
                                "所选采集显卡 显卡{a} 没有可用的原生采集输出（候选: {}）",
                                describe_native_outputs(&candidates)
                            ),
                            None => format!(
                                "无法确定 {}x{}@{},{} 对应的原生采集输出（候选: {}）",
                                rect.width,
                                rect.height,
                                rect.left,
                                rect.top,
                                describe_native_outputs(&outputs)
                            ),
                        };
                        return Err(DxError::other(reason));
                    }
                }
            }
        };
        let gpu = outputs
            .iter()
            .find(|o| o.adapter == adapter && o.output == output)
            .map(|o| o.gpu.clone());
        if let Some(chosen) = outputs
            .iter()
            .find(|o| o.adapter == adapter && o.output == output)
        {
            if chosen.width != cfg.width || chosen.height != cfg.height {
                (self.log)(&format!(
                    "  原生采集输出 {}x{} 与请求 {}x{} 不一致，DroidCapture 将缩放",
                    chosen.width, chosen.height, cfg.width, cfg.height
                ));
            }
        }
        let args = native_args(cfg, adapter, output);
        self.spawn_and_wait(cfg, &exe, &args, "native", true, gpu)
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_and_wait(
        &self,
        cfg: &MediaConfig,
        exe: &Path,
        args: &[String],
        name: &'static str,
        native: bool,
        gpu: Option<String>,
    ) -> Result<Arc<dyn CaptureBackend>> {
        let mut cmd = Command::new(exe);
        cmd.args(args);
        if native {
            cmd.stdin(Stdio::piped());
        } else {
            cmd.stdin(Stdio::null());
        }
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        configure_child(&mut cmd);
        let child = cmd.spawn().map_err(|e| {
            DxError::other(format!("无法启动 {name} 进程（{}）: {e}", exe.display()))
        })?;
        let backend = Arc::new(ProcessBackend::new(
            name,
            native,
            cfg.width,
            cfg.height,
            gpu,
            cfg.codec,
            cfg.queue_capacity,
            Arc::clone(&self.log),
            self.trace.clone(),
            Arc::clone(&self.seq),
        ));
        if cfg.startup_wait_ms > 0 {
            // The stdout reader starts only after the startup sleep below, so
            // frames produced while waiting are not queued with stale stamps.
            backend.start_deferred(child)?;
            thread::sleep(Duration::from_millis(cfg.startup_wait_ms));
            if backend.dead() {
                let code = backend.exit_code();
                let last = last_nonempty_line(&backend.error_tail());
                backend.stop();
                let code_text = code.map_or_else(|| "未知".to_string(), |c| c.to_string());
                return Err(DxError::other(format!(
                    "进程提前退出（退出码 {code_text}）: {last}"
                )));
            }
            if let Err(e) = backend.begin_reader() {
                backend.stop();
                return Err(e);
            }
        } else {
            backend.start(child)?;
        }
        Ok(backend)
    }

    /// Returns every frame currently available, waiting up to timeout for the
    /// first one. Returns an empty vector when stopped, when no backend runs,
    /// or when the deadline passes.
    pub fn get_frames(&self, timeout: Duration) -> Vec<CapturedFrame> {
        match self.current() {
            Some(b) => b.get_frames(timeout),
            None => Vec::new(),
        }
    }

    /// Requests a key frame from the running backend; false when the backend
    /// is ffmpeg-based or nothing runs.
    pub fn request_idr(&self) -> bool {
        self.current().is_some_and(|b| b.request_idr())
    }

    /// True when the running backend's process exited on its own.
    pub fn dead(&self) -> bool {
        self.current().is_some_and(|b| b.dead())
    }

    /// True when the running backend produced no data for limit.
    pub fn stalled(&self, limit: Duration) -> bool {
        self.current().is_some_and(|b| b.stalled(limit))
    }

    /// True when the running backend reported DXGI access loss on stderr.
    pub fn access_lost(&self) -> bool {
        self.current().is_some_and(|b| b.access_lost())
    }

    /// Tail of the running backend's stderr (empty when nothing runs).
    pub fn error_tail(&self) -> String {
        self.current().map_or_else(String::new, |b| b.error_tail())
    }

    /// Counters of the running backend. After stop() this returns the final
    /// counters of the backend that was stopped, until the next start().
    pub fn stats(&self) -> MediaStats {
        match self.current() {
            Some(b) => b.stats(),
            None => lock(&self.state).last_stats,
        }
    }

    /// Name of the backend used by the last successful start (persists after
    /// stop until the next start).
    pub fn backend_used(&self) -> Option<String> {
        lock(&self.state).backend_used.clone()
    }

    /// Description returned by the last successful start (persists after stop
    /// until the next start).
    pub fn started_info(&self) -> Option<CaptureStarted> {
        lock(&self.state).started.clone()
    }

    /// Latest perf line of the running native backend, if any.
    pub fn native_perf(&self) -> Option<NativePerfLine> {
        self.current().and_then(|b| b.native_perf())
    }

    /// The attempts made by the last start call, in order.
    pub fn attempts(&self) -> Vec<BackendAttempt> {
        lock(&self.state).attempts.clone()
    }

    /// Exit code of the process of the most recently stopped backend.
    pub fn last_exit_code(&self) -> Option<i32> {
        lock(&self.state).last_exit_code
    }

    /// Runs DroidCapture.exe --list (bounded by probe_timeout_ms) and returns
    /// only attached outputs.
    pub fn list_native_outputs(&self) -> Result<Vec<NativeOutput>> {
        let exe = self.config.native_exe_path();
        if !self.config.native_exe_exists() {
            return Err(DxError::other(format!(
                "DroidCapture.exe 未找到: {}",
                exe.display()
            )));
        }
        let argv = native_list_command(&exe);
        let timeout_ms = self.config.probe_timeout_ms.max(1);
        let out = run_command_with_timeout(&argv, Duration::from_millis(timeout_ms))
            .map_err(DxError::other)?;
        if out.timed_out {
            return Err(DxError::timeout("DroidCapture.exe --list", timeout_ms));
        }
        if out.status != Some(0) {
            let tail = last_nonempty_line(&out.stderr);
            let code = out
                .status
                .map_or_else(|| "未知".to_string(), |c| c.to_string());
            return Err(DxError::other(format!(
                "DroidCapture.exe --list 失败（退出码 {code}）: {tail}"
            )));
        }
        Ok(parse_native_list(&out.stdout))
    }
}

impl Drop for MediaCapture {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    type BackendFixture = (
        Arc<ProcessBackend>,
        Arc<Mutex<Vec<String>>>,
        Arc<Mutex<Vec<TraceEvent>>>,
    );
    type CaptureTuple = (
        u64,
        Option<bool>,
        Option<u64>,
        Option<u64>,
        Option<f64>,
        Option<u64>,
        Option<u64>,
        Option<u64>,
    );

    use super::*;
    use std::path::PathBuf;

    fn collect_log() -> (MediaLog, Arc<Mutex<Vec<String>>>) {
        let lines: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&lines);
        let log: MediaLog = Arc::new(move |s: &str| {
            sink.lock()
                .unwrap_or_else(|p| p.into_inner())
                .push(s.to_string());
        });
        (log, lines)
    }

    fn collect_trace() -> (TraceSink, Arc<Mutex<Vec<TraceEvent>>>) {
        let events: Arc<Mutex<Vec<TraceEvent>>> = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&events);
        let trace: TraceSink = Arc::new(move |e: &TraceEvent| {
            sink.lock()
                .unwrap_or_else(|p| p.into_inner())
                .push(e.clone());
        });
        (trace, events)
    }

    fn make_backend(name: &'static str, native: bool, codec: Codec, cap: usize) -> BackendFixture {
        let (log, lines) = collect_log();
        let (trace, events) = collect_trace();
        let b = Arc::new(ProcessBackend::new(
            name,
            native,
            2560,
            1600,
            None,
            codec,
            cap,
            log,
            Some(trace),
            Arc::new(AtomicU64::new(0)),
        ));
        (b, lines, events)
    }

    fn frame_line(n: u64, t: u64, fresh: bool, enc: f64, bytes: usize) -> String {
        format!(
            "frame {n} t={t} fresh={} enc={enc} ms {bytes} B slot=0",
            if fresh { 1 } else { 0 }
        )
    }

    const PERF_LINE: &str = "perf fps=118.5 mbps=12.3 enc_p50=1.2 enc_p90=2.0 enc_max=3.0 acq_gap_p50=1.5 repeats=3(5) dropped=2(4)";

    fn spawn_missing_root_cfg(backend: BackendPreference, encoder: &str) -> MediaConfig {
        MediaConfig {
            root: PathBuf::from("Z:/dx-media-no-such-root"),
            backend,
            encoder: encoder.to_string(),
            width: 640,
            height: 480,
            fps: 30,
            startup_wait_ms: 0,
            probe_timeout_ms: 200,
            ..MediaConfig::default()
        }
    }

    /// SPS + PPS + IDR (one AU) followed by after_first P-slice AUs and a
    /// trailing start code. The trailing start code keeps the very last
    /// slice in the remainder, so exactly 1 + after_first units come out.
    fn h264_stream(after_first: usize) -> Vec<u8> {
        let mut v = vec![0, 0, 0, 1, 0x67, 0x42, 0x01];
        v.extend_from_slice(&[0, 0, 0, 1, 0x68, 0xCE]);
        v.extend_from_slice(&[0, 0, 0, 1, 0x65, 0x88, 0x84, 0x21]);
        for i in 0..after_first {
            v.extend_from_slice(&[0, 0, 0, 1, 0x41, 0x9A, 0x22, i as u8]);
        }
        v.extend_from_slice(&[0, 0, 0, 1]);
        v
    }

    #[test]
    fn plan_backends_follows_the_contract_order() {
        let cfg = |backend, encoder: &str| MediaConfig {
            backend,
            encoder: encoder.to_string(),
            ..MediaConfig::default()
        };
        let auto_nvenc = plan_backends(&cfg(BackendPreference::Auto, "h264_nvenc"), true);
        assert_eq!(auto_nvenc.0, vec!["native", "ddagrab", "gdigrab"]);
        assert!(auto_nvenc.1.is_empty());
        let auto_hevc = plan_backends(&cfg(BackendPreference::Auto, "hevc_nvenc"), true);
        assert_eq!(auto_hevc.0, vec!["native", "ddagrab", "gdigrab"]);
        let auto_nvenc_missing = plan_backends(&cfg(BackendPreference::Auto, "h264_nvenc"), false);
        assert_eq!(auto_nvenc_missing.0, vec!["ddagrab", "gdigrab"]);
        assert!(auto_nvenc_missing.1.is_empty());
        assert_eq!(
            plan_backends(&cfg(BackendPreference::Auto, "h264_amf"), false).0,
            vec!["ddagrab", "gdigrab"]
        );
        assert_eq!(
            plan_backends(&cfg(BackendPreference::Auto, "h264_qsv"), false).0,
            vec!["ddagrab", "gdigrab"]
        );
        assert_eq!(
            plan_backends(&cfg(BackendPreference::Auto, "libx264"), false).0,
            vec!["gdigrab", "ddagrab"]
        );
        assert_eq!(
            plan_backends(&cfg(BackendPreference::Auto, "libx265"), false).0,
            vec!["gdigrab", "ddagrab"]
        );
        assert_eq!(
            plan_backends(&cfg(BackendPreference::Auto, "libsvtav1"), false).0,
            vec!["gdigrab", "ddagrab"]
        );

        let native_ok = plan_backends(&cfg(BackendPreference::Native, "h264_nvenc"), true);
        assert_eq!(native_ok.0, vec!["native"]);
        assert!(native_ok.1.is_empty());

        let native_fallback = plan_backends(&cfg(BackendPreference::Native, "h264_amf"), false);
        assert_eq!(native_fallback.0, vec!["ddagrab", "gdigrab"]);
        assert_eq!(
            native_fallback.1,
            vec![NATIVE_UNAVAILABLE_NOTICE.to_string()]
        );

        let native_sw = plan_backends(&cfg(BackendPreference::Native, "libx264"), false);
        assert_eq!(native_sw.0, vec!["gdigrab", "ddagrab"]);
        assert_eq!(native_sw.1, vec![NATIVE_UNAVAILABLE_NOTICE.to_string()]);

        let native_missing_exe =
            plan_backends(&cfg(BackendPreference::Native, "h264_nvenc"), false);
        assert_eq!(native_missing_exe.0, vec!["ddagrab", "gdigrab"]);
        assert_eq!(native_missing_exe.1.len(), 1);

        assert_eq!(
            plan_backends(&cfg(BackendPreference::Ddagrab, "libx264"), false).0,
            vec!["ddagrab"]
        );
        assert_eq!(
            plan_backends(&cfg(BackendPreference::Ddagrab, "h264_nvenc"), true).0,
            vec!["ddagrab"]
        );
        let gd = plan_backends(&cfg(BackendPreference::Gdigrab, "h264_nvenc"), true);
        assert_eq!(gd.0, vec!["gdigrab"]);
        assert!(gd.1.is_empty());
    }

    #[test]
    fn adapter_has_native_output_requires_an_attached_output_on_that_adapter() {
        let output = |adapter: u32, output: u32, attached: bool| NativeOutput {
            adapter,
            output,
            gpu: format!("GPU {adapter}"),
            device: format!("\\\\.\\DISPLAY{}", output + 1),
            width: 1920,
            height: 1080,
            x: 0,
            y: 0,
            rect: crate::types::CaptureRect::new(0, 0, 1920, 1080),
            attached,
        };
        let outputs = vec![output(0, 0, true), output(1, 0, false)];
        assert!(adapter_has_native_output(&outputs, 0));
        assert!(!adapter_has_native_output(&outputs, 1));
        assert!(!adapter_has_native_output(&outputs, 2));
        assert!(!adapter_has_native_output(&[], 0));
    }

    #[test]
    fn stats_persist_after_stop_and_reset_on_the_next_start() {
        let (log, _lines) = collect_log();
        let cap = MediaCapture::new(
            spawn_missing_root_cfg(BackendPreference::Gdigrab, "h264_nvenc"),
            log,
            None,
        );
        assert_eq!(cap.stats(), MediaStats::default(), "never started");

        let (b, _bl, _be) = make_backend("gdigrab", false, Codec::H264, 8);
        b.pump(std::io::Cursor::new(h264_stream(2)));
        let before_stop = b.stats();
        assert_eq!(before_stop.frames, 2);
        assert!(before_stop.bytes > 0);
        {
            let mut st = lock(&cap.state);
            st.backend = Some(b.clone() as Arc<dyn CaptureBackend>);
            st.backend_used = Some("gdigrab".to_string());
        }
        assert_eq!(cap.stats(), before_stop, "running backend counters");
        cap.stop();
        assert_eq!(cap.stats(), before_stop, "final counters survive stop()");
        assert!(!cap.dead());
        cap.stop();
        assert_eq!(
            cap.stats(),
            before_stop,
            "a second stop() keeps the snapshot"
        );

        let err = cap.start().expect_err("no ffmpeg under the fake root");
        assert!(err.to_string().contains("采集启动失败"));
        assert_eq!(
            cap.stats(),
            MediaStats::default(),
            "a new start() begins from zero"
        );
        assert!(cap.backend_used().is_none());
    }

    #[test]
    fn start_without_any_executable_records_attempts_and_errors() {
        let (log, lines) = collect_log();
        let (trace, events) = collect_trace();
        let cap = MediaCapture::new(
            spawn_missing_root_cfg(BackendPreference::Gdigrab, "h264_nvenc"),
            log,
            Some(trace),
        );
        let err = cap.start().expect_err("no executables exist");
        let text = err.to_string();
        assert!(text.starts_with("采集启动失败"), "{text}");
        assert!(text.contains("gdigrab"), "{text}");
        assert!(text.contains("ffmpeg.exe 未找到"), "{text}");
        let attempts = cap.attempts();
        assert_eq!(attempts.len(), 1);
        assert_eq!(attempts[0].backend, "gdigrab");
        assert!(!attempts[0].ok);
        assert!(attempts[0]
            .reason
            .as_deref()
            .unwrap_or("")
            .contains("ffmpeg.exe 未找到"));
        assert!(cap.backend_used().is_none());
        assert!(cap.started_info().is_none());
        assert_eq!(cap.stats(), MediaStats::default());
        assert!(cap.get_frames(Duration::from_millis(5)).is_empty());
        assert!(!cap.dead());
        assert!(!cap.stalled(Duration::from_secs(1)));
        assert!(!cap.access_lost());
        assert!(cap.error_tail().is_empty());
        assert!(!cap.request_idr());
        assert!(cap.native_perf().is_none());
        assert!(cap.last_exit_code().is_none());
        {
            let evs = events.lock().unwrap();
            assert_eq!(evs.len(), 1);
            assert!(matches!(
                &evs[0],
                TraceEvent::BackendStart { backend, attempt, ok, reason }
                    if backend == "gdigrab" && *attempt == 0 && !*ok && reason.as_deref().unwrap_or("").contains("ffmpeg.exe 未找到")
            ));
        }
        assert!(lines
            .lock()
            .unwrap()
            .iter()
            .any(|l| l.contains("gdigrab 启动失败")));
        // Idempotent stop while nothing runs.
        cap.stop();
        cap.stop();
        assert!(!cap.dead());
    }

    #[test]
    fn auto_fallback_attempts_every_candidate_in_order() {
        let (log, _l) = collect_log();
        let (trace, events) = collect_trace();
        let cap = MediaCapture::new(
            spawn_missing_root_cfg(BackendPreference::Auto, "h264_nvenc"),
            log,
            Some(trace),
        );
        let err = cap.start().expect_err("nothing can start");
        let text = err.to_string();
        assert!(
            text.contains("ddagrab") && text.contains("gdigrab"),
            "{text}"
        );
        let names: Vec<String> = cap.attempts().into_iter().map(|a| a.backend).collect();
        assert_eq!(names, vec!["ddagrab", "gdigrab"]);
        assert!(cap.attempts().iter().all(|a| !a.ok && a.reason.is_some()));
        let evs = events.lock().unwrap();
        assert_eq!(evs.len(), 2);
        assert!(
            matches!(&evs[0], TraceEvent::BackendStart { attempt, ok, .. } if *attempt == 0 && !*ok)
        );
        assert!(
            matches!(&evs[1], TraceEvent::BackendStart { attempt, ok, .. } if *attempt == 1 && !*ok)
        );

        let (log, _l) = collect_log();
        let cap = MediaCapture::new(
            spawn_missing_root_cfg(BackendPreference::Auto, "libx264"),
            log,
            None,
        );
        cap.start().expect_err("nothing can start");
        let names: Vec<String> = cap.attempts().into_iter().map(|a| a.backend).collect();
        assert_eq!(names, vec!["gdigrab", "ddagrab"]);
    }

    #[test]
    fn explicit_native_logs_the_unavailable_notice_and_falls_back() {
        let (log, lines) = collect_log();
        let (trace, events) = collect_trace();
        let cap = MediaCapture::new(
            spawn_missing_root_cfg(BackendPreference::Native, "libx264"),
            log,
            Some(trace),
        );
        let _ = cap.start().expect_err("native and ffmpeg are missing");
        assert!(lines
            .lock()
            .unwrap()
            .iter()
            .any(|l| l == NATIVE_UNAVAILABLE_NOTICE));
        let names: Vec<String> = cap.attempts().into_iter().map(|a| a.backend).collect();
        assert_eq!(names, vec!["gdigrab", "ddagrab"]);
        assert_eq!(
            events.lock().unwrap().len(),
            2,
            "only BackendStart events, no notice events"
        );
    }

    #[test]
    fn set_fps_validates_and_reports_the_next_start_rate() {
        let (log, _l) = collect_log();
        let cfg = MediaConfig {
            fps: 60,
            ..MediaConfig::default()
        };
        let cap = MediaCapture::new(cfg, log, None);
        assert_eq!(cap.fps(), 60);
        assert_eq!(cap.config().fps, 60);
        assert!(cap.set_fps(0).is_err());
        assert!(cap.set_fps(481).is_err());
        assert_eq!(cap.fps(), 60);
        assert!(cap.set_fps(120).is_ok());
        assert_eq!(cap.fps(), 120);
        assert_eq!(cap.config().fps, 60, "config() keeps the constructor value");
        assert!(cap.set_fps(480).is_ok());
        assert!(cap.set_fps(1).is_ok());
    }

    #[test]
    fn start_validates_the_configuration_before_any_attempt() {
        let (log, _l) = collect_log();
        let cap = MediaCapture::new(MediaConfig::default(), log, None);
        let err = cap.start().expect_err("width 0 is invalid");
        assert!(err.to_string().contains("width"), "{err}");
        assert!(cap.attempts().is_empty());
        assert!(cap.backend_used().is_none());
    }

    #[test]
    fn list_native_outputs_reports_a_missing_sidecar() {
        let (log, _l) = collect_log();
        let cap = MediaCapture::new(
            spawn_missing_root_cfg(BackendPreference::Auto, "h264_nvenc"),
            log,
            None,
        );
        let err = cap.list_native_outputs().expect_err("no sidecar");
        assert!(err.to_string().contains("DroidCapture.exe 未找到"), "{err}");
    }

    #[test]
    fn bounded_queue_blocks_the_reader_instead_of_dropping_frames() {
        let (b, _lines, events) = make_backend("gdigrab", false, Codec::H264, 2);
        let stream = h264_stream(3);
        let producer = Arc::clone(&b);
        let handle = thread::spawn(move || producer.pump(std::io::Cursor::new(stream)));
        let deadline = Instant::now() + Duration::from_secs(5);
        while b.stats().frames < 2 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(b.stats().frames, 2, "two frames should be enqueued");
        thread::sleep(Duration::from_millis(120));
        assert_eq!(
            b.stats().frames,
            2,
            "reader must block at capacity, not drop"
        );
        assert_eq!(b.stats().bytes, 21 + 8);
        assert!(!b.dead());

        let first = b.get_frames(Duration::from_millis(0));
        assert_eq!(first.len(), 2);
        assert!(first[0].keyframe);
        assert_eq!(first[0].data.len(), 21);
        assert_eq!(first[0].data[..4], [0, 0, 0, 1]);
        assert!(!first[1].keyframe);
        assert_eq!(first[1].data.len(), 8);
        assert!(first[0].fresh.is_none() && first[0].native.is_none());

        let deadline = Instant::now() + Duration::from_secs(5);
        while b.stats().frames < 3 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(
            b.stats().frames,
            3,
            "the blocked frame is delivered after draining"
        );
        let rest = b.get_frames(Duration::from_millis(50));
        assert_eq!(rest.len(), 1);
        assert!(!rest[0].keyframe);
        // The trailing start code has no header yet, so the last P slice
        // (byte 2) stays in the remainder; this is the second P slice.
        assert_eq!(rest[0].data, vec![0, 0, 0, 1, 0x41, 0x9A, 0x22, 1]);
        handle.join().unwrap();
        assert!(b.reader_done.load(Ordering::SeqCst));
        assert_eq!(b.stats().frames, 3, "nothing was dropped or duplicated");
        assert_eq!(b.stats().bytes, 21 + 8 + 8);
        assert!(b.get_frames(Duration::from_millis(5)).is_empty());
        let evs = events.lock().unwrap();
        assert_eq!(evs.len(), 3);
        let seqs: Vec<u64> = evs
            .iter()
            .map(|e| match e {
                TraceEvent::Capture {
                    seq,
                    backend,
                    keyframe,
                    bytes,
                    fresh,
                    native_frame,
                    ..
                } => {
                    assert_eq!(backend, "gdigrab");
                    assert!(fresh.is_none() && native_frame.is_none());
                    let _ = keyframe;
                    let _ = bytes;
                    *seq
                }
                other => panic!("unexpected event {other:?}"),
            })
            .collect();
        assert_eq!(seqs, vec![0, 1, 2]);
        match &evs[0] {
            TraceEvent::Capture {
                keyframe, bytes, ..
            } => {
                assert!(*keyframe);
                assert_eq!(*bytes, 21);
            }
            _ => unreachable!(),
        }
        assert!(b.get_frames(Duration::from_millis(0)).is_empty());
    }

    #[test]
    fn get_frames_waits_then_returns_empty_without_data() {
        let (b, _l, _e) = make_backend("gdigrab", false, Codec::H264, 6);
        let t0 = Instant::now();
        let out = b.get_frames(Duration::from_millis(60));
        assert!(out.is_empty());
        assert!(t0.elapsed() >= Duration::from_millis(50));
        b.stop();
        let t0 = Instant::now();
        assert!(b.get_frames(Duration::from_secs(5)).is_empty());
        assert!(t0.elapsed() < Duration::from_millis(500));
        assert!(!b.dead());
    }

    #[test]
    fn native_au_pairs_with_verbose_frame_line_and_aligns_clocks() {
        let (b, lines, events) = make_backend("native", true, Codec::H264, 6);
        {
            let mut p = lock(&b.pending);
            p.push_back(NativeFrameLine {
                frame_index: 7,
                t_out_us: 1_000_000,
                fresh: true,
                enc_ms: 2.5,
                bytes: 100,
            });
        }
        b.deliver(
            RawUnit {
                data: vec![1, 2, 3, 4, 5],
                keyframe: true,
            },
            5_000_000,
        );
        let frames = b.get_frames(Duration::from_millis(50));
        assert_eq!(frames.len(), 1);
        let f = &frames[0];
        assert_eq!(f.stamp_us, 5_000_000);
        assert!(f.keyframe);
        assert_eq!(f.fresh, Some(true));
        assert_eq!(f.data, vec![1, 2, 3, 4, 5]);
        let info = f.native.as_ref().expect("native info");
        assert_eq!(info.frame_index, 7);
        assert_eq!(info.t_out_us, 1_000_000);
        assert_eq!(info.enc_ms, 2.5);
        assert!(info.fresh);
        assert_eq!(info.bytes, 100);
        assert_eq!((info.width, info.height), (2560, 1600));
        let capture_event = |evs: &Arc<Mutex<Vec<TraceEvent>>>, i: usize| -> CaptureTuple {
            match &evs.lock().unwrap()[i] {
                TraceEvent::Capture {
                    seq,
                    t_stamp_us,
                    fresh,
                    native_frame,
                    native_t_out_us,
                    enc_ms,
                    native_t_enc_done_est_us,
                    native_t_enc_start_est_us,
                    ..
                } => (
                    *seq,
                    *fresh,
                    *native_frame,
                    *native_t_out_us,
                    *enc_ms,
                    *native_t_enc_done_est_us,
                    *native_t_enc_start_est_us,
                    Some(*t_stamp_us),
                ),
                other => panic!("unexpected event {other:?}"),
            }
        };
        assert_eq!(
            capture_event(&events, 0),
            (
                0,
                Some(true),
                Some(7),
                Some(1_000_000),
                Some(2.5),
                Some(5_000_000),
                Some(4_997_500),
                Some(5_000_000)
            )
        );

        // diff = stamp - t_out = 4.5 ms is larger than the running minimum
        // (4.0 ms), so the offset stays and done is clamped to t_out + offset.
        {
            let mut p = lock(&b.pending);
            p.push_back(NativeFrameLine {
                frame_index: 8,
                t_out_us: 1_500_000,
                fresh: false,
                enc_ms: 1.0,
                bytes: 80,
            });
        }
        b.deliver(
            RawUnit {
                data: vec![9; 8],
                keyframe: false,
            },
            6_000_000,
        );
        assert_eq!(
            capture_event(&events, 1),
            (
                1,
                Some(false),
                Some(8),
                Some(1_500_000),
                Some(1.0),
                Some(5_500_000),
                Some(5_499_000),
                Some(6_000_000)
            )
        );
        let second = b.get_frames(Duration::from_millis(10));
        assert_eq!(second.len(), 1);
        assert_eq!(second[0].native.as_ref().map(|n| n.frame_index), Some(8));

        // A smaller stamp - t_out difference lowers the running minimum.
        {
            let mut p = lock(&b.pending);
            p.push_back(NativeFrameLine {
                frame_index: 9,
                t_out_us: 3_500_000,
                fresh: true,
                enc_ms: 2.0,
                bytes: 70,
            });
        }
        b.deliver(
            RawUnit {
                data: vec![7; 7],
                keyframe: true,
            },
            7_000_000,
        );
        assert_eq!(
            capture_event(&events, 2),
            (
                2,
                Some(true),
                Some(9),
                Some(3_500_000),
                Some(2.0),
                Some(7_000_000),
                Some(6_998_000),
                Some(7_000_000)
            )
        );
        assert_eq!(lock(&b.aligner).offset_us(), Some(3_500_000));
        // Drain the third paired frame so the queue is empty again.
        let drained = b.get_frames(Duration::from_millis(10));
        assert_eq!(drained.len(), 1);
        assert_eq!(drained[0].native.as_ref().map(|n| n.frame_index), Some(9));

        // No pending native line: the AU is kept, native metadata is absent.
        b.deliver(
            RawUnit {
                data: vec![4; 4],
                keyframe: false,
            },
            7_500_000,
        );
        assert_eq!(
            capture_event(&events, 3),
            (3, None, None, None, None, None, None, Some(7_500_000))
        );
        let unpaired = b.get_frames(Duration::from_millis(10));
        assert_eq!(unpaired.len(), 1);
        assert!(unpaired[0].native.is_none());
        assert!(unpaired[0].fresh.is_none());
        assert_eq!(b.unpaired.load(Ordering::Relaxed), 1);
        assert!(lines
            .lock()
            .unwrap()
            .iter()
            .any(|l| l.contains("native verbose")));
        assert_eq!(b.stats().frames, 4);
        assert_eq!(b.stats().bytes, 5 + 8 + 7 + 4);
    }

    #[test]
    fn ffmpeg_backend_keeps_native_fields_empty_even_with_pending_lines() {
        let (b, _l, events) = make_backend("gdigrab", false, Codec::H264, 6);
        lock(&b.pending).push_back(NativeFrameLine {
            frame_index: 1,
            t_out_us: 5,
            fresh: true,
            enc_ms: 1.0,
            bytes: 9,
        });
        b.deliver(
            RawUnit {
                data: vec![1, 2, 3],
                keyframe: true,
            },
            1000,
        );
        let frames = b.get_frames(Duration::from_millis(10));
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].fresh, None);
        assert!(frames[0].native.is_none());
        assert_eq!(
            lock(&b.pending).len(),
            1,
            "pending lines are only consumed by native backends"
        );
        let evs = events.lock().unwrap();
        match &evs[0] {
            TraceEvent::Capture {
                fresh,
                native_frame,
                native_t_out_us,
                enc_ms,
                native_t_enc_done_est_us,
                native_t_enc_start_est_us,
                ..
            } => {
                assert!(fresh.is_none() && native_frame.is_none() && native_t_out_us.is_none());
                assert!(
                    enc_ms.is_none()
                        && native_t_enc_done_est_us.is_none()
                        && native_t_enc_start_est_us.is_none()
                );
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn stderr_loop_parses_frame_and_perf_lines_and_records_access_loss() {
        let (b, lines, events) = make_backend("native", true, Codec::H264, 6);
        let mut text = String::new();
        text.push_str(&frame_line(1, 1000, true, 2.5, 23));
        text.push('\n');
        text.push_str(&frame_line(2, 2000, false, 3.0, 45));
        text.push_str("\r\n");
        text.push_str(PERF_LINE);
        text.push_str("\nAcquireNextFrame failed: 0x887A0026 (access lost)\n");
        b.stderr_loop(std::io::Cursor::new(text.into_bytes()));
        assert!(b.access_lost());
        let perf = b.native_perf().expect("perf");
        assert_eq!(perf.fps, 118.5);
        assert_eq!(perf.mbps, 12.3);
        assert_eq!(perf.enc_p50_ms, 1.2);
        assert_eq!(perf.enc_p90_ms, 2.0);
        assert_eq!(perf.enc_max_ms, 3.0);
        assert_eq!(perf.acq_gap_p50_ms, 1.5);
        assert_eq!(perf.repeats_run, 3);
        assert_eq!(perf.repeats_max, 5);
        assert_eq!(perf.dropped, 2);
        assert_eq!(perf.dropped_max, 4);
        assert_eq!(b.stats().dropped, 2);
        {
            let p = lock(&b.pending);
            assert_eq!(p.len(), 2);
            assert_eq!(
                *p.front().unwrap(),
                NativeFrameLine {
                    frame_index: 1,
                    t_out_us: 1000,
                    fresh: true,
                    enc_ms: 2.5,
                    bytes: 23
                }
            );
            assert_eq!(p[1].frame_index, 2);
            assert!(!p[1].fresh);
            assert_eq!(p[1].bytes, 45);
        }
        {
            let evs = events.lock().unwrap();
            assert_eq!(evs.len(), 1);
            assert!(
                matches!(&evs[0], TraceEvent::NativePerf { perf, .. } if perf.fps == 118.5 && perf.dropped == 2)
            );
        }
        {
            let logged = lines.lock().unwrap();
            assert!(
                logged.iter().any(|l| l.contains("访问丢失")),
                "access loss is logged once: {logged:?}"
            );
            assert_eq!(logged.iter().filter(|l| l.contains("访问丢失")).count(), 1);
        }
        let tail = b.error_tail();
        assert!(tail.contains("0x887A0026"));
        assert!(tail.contains("perf fps=118.5"));
        assert!(
            tail.contains("frame 1 t=1000"),
            "the raw stderr echo keeps parsed lines too"
        );
    }

    #[test]
    fn access_lost_also_matches_plain_english_and_stays_false_otherwise() {
        let (b, _l, _e) = make_backend("native", true, Codec::H264, 6);
        b.stderr_loop(std::io::Cursor::new(
            "frame 1 t=5 fresh=1 enc=1.0 ms 3 B\n".as_bytes().to_vec(),
        ));
        assert!(!b.access_lost());
        b.stderr_loop(std::io::Cursor::new(
            "DXGI Error: Access Lost\n".as_bytes().to_vec(),
        ));
        assert!(b.access_lost());
        let (c, _l2, _e2) = make_backend("gdigrab", false, Codec::H264, 6);
        c.stderr_loop(std::io::Cursor::new(
            "error 887a0026 happened\n".as_bytes().to_vec(),
        ));
        assert!(c.access_lost(), "ffmpeg backends detect access loss too");
        assert!(c.error_tail().contains("887a0026"));
    }

    #[test]
    fn error_tail_keeps_only_the_last_8kib() {
        let (b, _l, _e) = make_backend("gdigrab", false, Codec::H264, 6);
        let mut text = String::new();
        for i in 0..200 {
            text.push_str(&format!("line {i:03} {}\n", "x".repeat(80)));
        }
        text.push_str("final error marker\n");
        b.stderr_loop(std::io::Cursor::new(text.into_bytes()));
        let tail = b.error_tail();
        assert!(tail.len() <= MAX_STDERR_TAIL_BYTES);
        assert!(tail.ends_with("final error marker\n"));
        assert!(!tail.contains("line 000 "));
        assert!(tail.contains("line 199 "));
        assert_eq!(last_nonempty_line(&tail), "final error marker");
        assert!(!b.access_lost());
        assert_eq!(b.native_perf(), None);
    }

    #[test]
    fn last_nonempty_line_trims_and_falls_back() {
        assert_eq!(last_nonempty_line("a\n  b  \n\n"), "b");
        assert_eq!(last_nonempty_line(""), "没有 stderr 输出");
        assert_eq!(last_nonempty_line("  \n\t"), "没有 stderr 输出");
        assert!(last_nonempty_line(&"z".repeat(300)).chars().count() <= 200);
    }

    #[test]
    fn join_with_timeout_observes_finished_and_slow_threads() {
        let fast = thread::spawn(|| {});
        assert!(join_with_timeout(fast, Duration::from_secs(2)));
        let slow = thread::spawn(|| thread::sleep(Duration::from_millis(250)));
        assert!(!join_with_timeout(slow, Duration::from_millis(20)));
    }

    #[test]
    fn dead_stalled_and_stop_semantics() {
        let (b, _l, _e) = make_backend("native", true, Codec::H264, 6);
        assert!(!b.dead());
        assert!(!b.stalled(Duration::from_secs(3600)));
        b.exited.store(true, Ordering::SeqCst);
        assert!(b.dead());
        b.stop();
        assert!(!b.dead(), "stop clears the dead state");
        assert!(!b.stalled(Duration::from_secs(1)));
        b.stop();
        assert!(!b.dead());

        let (c, _l2, _e2) = make_backend("gdigrab", false, Codec::H264, 6);
        // The monotonic clock starts near process start, so give it at least
        // 20 ms before storing a zero "last data" stamp.
        let deadline = Instant::now() + Duration::from_secs(2);
        while monotonic_us() < 20_000 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(2));
        }
        assert!(monotonic_us() >= 20_000, "monotonic clock did not advance");
        c.last_data_us.store(0, Ordering::Relaxed);
        assert!(c.stalled(Duration::from_millis(10)));
        assert!(!c.stalled(Duration::from_secs(60)));
        c.exited.store(true, Ordering::SeqCst);
        assert!(
            !c.stalled(Duration::from_secs(1)),
            "a dead backend is not stalled"
        );
    }

    #[test]
    fn request_idr_needs_a_running_native_process_with_stdin() {
        let (b, _l, _e) = make_backend("native", true, Codec::H264, 6);
        assert!(!b.request_idr());
        let (f, _l2, _e2) = make_backend("gdigrab", false, Codec::H264, 6);
        assert!(!f.request_idr());
    }

    #[test]
    fn capture_seq_is_shared_and_monotonic_across_backends() {
        let seq = Arc::new(AtomicU64::new(0));
        let (log1, _l1) = collect_log();
        let (trace1, ev1) = collect_trace();
        let b1 = ProcessBackend::new(
            "native",
            false,
            2560,
            1600,
            None,
            Codec::H264,
            6,
            log1,
            Some(trace1),
            Arc::clone(&seq),
        );
        let (log2, _l2) = collect_log();
        let (trace2, ev2) = collect_trace();
        let b2 = ProcessBackend::new(
            "gdigrab",
            false,
            2560,
            1600,
            None,
            Codec::H264,
            6,
            log2,
            Some(trace2),
            seq.clone(),
        );
        b1.deliver(
            RawUnit {
                data: vec![1],
                keyframe: true,
            },
            100,
        );
        b1.deliver(
            RawUnit {
                data: vec![2],
                keyframe: false,
            },
            200,
        );
        b2.deliver(
            RawUnit {
                data: vec![3],
                keyframe: true,
            },
            300,
        );
        let seqs = |evs: &Arc<Mutex<Vec<TraceEvent>>>| -> Vec<u64> {
            evs.lock()
                .unwrap()
                .iter()
                .map(|e| match e {
                    TraceEvent::Capture { seq, .. } => *seq,
                    _ => 999,
                })
                .collect()
        };
        assert_eq!(seqs(&ev1), vec![0, 1]);
        assert_eq!(seqs(&ev2), vec![2]);
        assert_eq!(seq.load(Ordering::SeqCst), 3);
    }

    #[cfg(windows)]
    fn spawn_piped(args: &[&str]) -> Child {
        Command::new("cmd")
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn cmd")
    }

    #[cfg(windows)]
    #[test]
    fn real_child_process_accepts_idr_bytes_and_stops_cleanly() {
        let (b, _l, _e) = make_backend("native", true, Codec::H264, 6);
        let child = spawn_piped(&["/C", "ping -n 30 127.0.0.1 > nul"]);
        b.start(child).expect("start threads");
        assert!(!b.dead());
        assert!(b.request_idr(), "native stdin is open and writable");
        b.stop();
        assert!(!b.dead(), "an intentionally stopped backend is not dead");
        assert!(!b.request_idr(), "request_idr after stop is false");
        assert!(lock(&b.stdin).is_none());
        assert!(
            b.exit_code().is_some(),
            "killed child still yields an exit code"
        );
    }

    #[cfg(windows)]
    #[test]
    fn monitor_thread_records_exit_code_and_marks_the_backend_dead() {
        let (b, _l, _e) = make_backend("gdigrab", false, Codec::H264, 6);
        let child = spawn_piped(&["/C", "exit 7"]);
        b.start(child).expect("start threads");
        let deadline = Instant::now() + Duration::from_secs(5);
        while !b.dead() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        assert!(b.dead(), "exited process is dead");
        assert_eq!(b.exit_code(), Some(7));
        assert!(!b.stalled(Duration::from_secs(1)));
        b.stop();
        assert!(!b.dead());
        assert_eq!(b.exit_code(), Some(7));
    }

    #[cfg(windows)]
    #[test]
    fn deferred_reader_holds_frames_back_until_begin_reader() {
        // A minimal SPS+PPS+IDR access unit followed by a P slice and a
        // trailing start code, so the splitter completes the IDR unit.
        let script = "[Console]::OpenStandardOutput().Write([byte[]](0,0,0,1,103,66,1,0,0,0,1,104,206,0,0,0,1,101,136,132,33,0,0,0,1,65,154,34,0,0,0,0,1),0,30)";
        let mut cmd = Command::new("powershell");
        cmd.args(["-NoProfile", "-Command", script])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let child = cmd.spawn().expect("spawn powershell");
        let (b, _l, _e) = make_backend("gdigrab", false, Codec::H264, 6);
        b.start_deferred(child).expect("start deferred");
        thread::sleep(Duration::from_millis(1500));
        assert!(
            lock(&b.deferred_stdout).is_some(),
            "the stdout reader must stay held back during startup"
        );
        assert!(
            b.get_frames(Duration::from_millis(50)).is_empty(),
            "no frame may be queued before start() returns"
        );
        b.begin_reader().expect("begin reader");
        let deadline = Instant::now() + Duration::from_secs(8);
        let mut got = Vec::new();
        while got.is_empty() && Instant::now() < deadline {
            got = b.get_frames(Duration::from_millis(50));
        }
        b.stop();
        assert_eq!(
            got.len(),
            1,
            "the synthetic AU arrives once the reader starts"
        );
        assert!(got[0].keyframe);
        assert!(got[0].data.len() >= 21);
    }
}
