//! Mouse injection backends: coordinate mapping, desktop/device sync,
//! scroll accumulation, held-button bookkeeping and the record/recording
//! injectors used by tests and diagnostics.
//!
//! The semantics mirror the legacy Python `host/touch.py` `Injector` exactly:
//! `SendInput` with `MOVE | ABSOLUTE | VIRTUALDESK` (0xC001), the rejected
//! and swallowed-touch diagnostics, the 40-unit wheel accumulator (120 delta
//! per step) and the held-press reset log lines.

use std::fs::File;
use std::io::Write;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use dx_core::serde_json::{json, Value};
use dx_core::{DxError, Result};
use dx_protocol::touch::{
    abs_coords, screen_point, ScreenRect, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_HWHEEL,
    MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN,
    MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK, MOUSEEVENTF_WHEEL, SCROLL_ACCUM_THRESHOLD,
    STUCK_AFTER_S, WHEEL_DELTA,
};

use crate::types::{InjectMode, LogSink};
use crate::win32;

/// `MOVE | ABSOLUTE | VIRTUALDESK` = 0xC001.
pub(crate) const MOVE_FLAGS: u32 =
    MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK;
/// Exact diagnostic logged the first time `SendInput` returns 0.
pub(crate) const REJECTED_LOG: &str = "系统拒绝了触摸注入（SendInput 返回 0）：前台窗口的权限比本程序高。用管理员身份启动本程序就能解决，否则这个窗口上的触摸会一直没反应";
/// Exact diagnostic logged when the cursor refuses to follow successful `SendInput`s.
pub(crate) const SWALLOWED_LOG: &str =
    "触摸被系统吞掉了（SendInput 说成功，光标不动）：Windows 可能卡在拖动状态，先松开左键再重试";
/// Release reason used when the cursor moves check swallows a held press.
pub(crate) const SWALLOWED_RELEASE_REASON: &str = "输入被系统吞掉，可能卡在拖动状态";
/// Default sync interval matching the Python injector (`Injector.TTL`).
const DEFAULT_SYNC_TTL: Duration = Duration::from_secs(1);

type ClockFn = Arc<dyn Fn() -> f64 + Send + Sync>;
type DeviceProbe = Arc<dyn Fn(&str) -> Option<ScreenRect> + Send + Sync>;

fn monotonic_seconds() -> f64 {
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    ORIGIN.get_or_init(Instant::now).elapsed().as_secs_f64()
}

/// One `SendInput` mouse event, as written to record files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InjectRecord {
    /// `MOUSEEVENTF_*` flags passed as `dwFlags`.
    pub flags: u32,
    /// `dx` field (`INPUT` absolute x tick for move events, otherwise 0).
    pub dx: i32,
    /// `dy` field (`INPUT` absolute y tick for move events, otherwise 0).
    pub dy: i32,
    /// `mouseData` field (wheel delta for wheel events, otherwise 0).
    pub data: u32,
}

impl InjectRecord {
    /// Serialize as `{"flags":..,"dx":..,"dy":..,"data":..}`.
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({
            "flags": self.flags,
            "dx": self.dx,
            "dy": self.dy,
            "data": self.data,
        })
    }
}

/// Sink that turns touch events into desktop mouse input.
pub trait MouseInjector: Send {
    /// Replace the mapped rectangle (`None` = virtual desktop).
    fn set_rect(&mut self, rect: Option<ScreenRect>);
    /// Follow a display device's live rectangle (`None` disables following).
    fn set_device(&mut self, device: Option<String>);
    /// Left button down at normalized phone coordinates `(x, y)`.
    fn down(&mut self, x: u16, y: u16);
    /// Move while the left button is (or is not) held.
    fn move_to(&mut self, x: u16, y: u16);
    /// Left button up at `(x, y)`.
    fn up(&mut self, x: u16, y: u16);
    /// Right click at `(x, y)` (down, 20 ms pause, up).
    fn right_click(&mut self, x: u16, y: u16);
    /// Accumulated scroll (`dx` horizontal, `dy` vertical, 40 units = 120 delta).
    fn scroll(&mut self, dx: i16, dy: i16);
    /// Release a held left button (with the reset log line), clearing
    /// accumulators; returns `true` only when a press was actually held.
    fn release(&mut self, why: &str) -> bool;
    /// Seconds the left button has been held, `0` when not held.
    fn held_for(&self) -> f64;
}

enum Backend {
    Win32,
    Null,
    Record {
        file: Option<File>,
        records: Option<Arc<Mutex<Vec<InjectRecord>>>>,
    },
}

struct CoreOptions {
    log: LogSink,
    double_click_ms: u32,
    desktop_override: Option<ScreenRect>,
    sync_ttl: Duration,
    stuck_after: f64,
    clock: ClockFn,
    device_probe: DeviceProbe,
}

struct CoreInjector {
    rect: Option<ScreenRect>,
    device: Option<String>,
    desktop_override: Option<ScreenRect>,
    desk: ScreenRect,
    log: LogSink,
    /// Kept for parity with the constructor signature; the double-click
    /// window itself is applied by `TouchProcessor` inside `TouchServer`.
    _double_click_ms: u32,
    sync_ttl_s: f64,
    stuck_after: f64,
    last_checked: Option<f64>,
    clock: ClockFn,
    device_probe: DeviceProbe,
    backend: Backend,
    held: bool,
    down_at: f64,
    wheel_acc: i32,
    hwheel_acc: i32,
    rejected: u32,
    frozen: u32,
}

impl CoreInjector {
    fn new(
        rect: Option<ScreenRect>,
        device: Option<String>,
        backend: Backend,
        opts: CoreOptions,
    ) -> Self {
        let desktop_override = opts.desktop_override;
        let desk = desktop_override.unwrap_or_else(win32::physical_desktop);
        Self {
            rect,
            device,
            desktop_override,
            desk,
            log: opts.log,
            _double_click_ms: opts.double_click_ms,
            sync_ttl_s: opts.sync_ttl.as_secs_f64(),
            stuck_after: opts.stuck_after,
            last_checked: None,
            clock: opts.clock,
            device_probe: opts.device_probe,
            backend,
            held: false,
            down_at: 0.0,
            wheel_acc: 0,
            hwheel_acc: 0,
            rejected: 0,
            frozen: 0,
        }
    }

    fn now(&self) -> f64 {
        (self.clock)()
    }

    fn log_line(&self, line: &str) {
        (self.log.as_ref())(line);
    }

    /// Old `Injector._sync`: refresh the desktop and (when a device is
    /// configured) follow the device rectangle, at most once per sync TTL.
    fn sync_if_due(&mut self) {
        let now = self.now();
        if let Some(last) = self.last_checked {
            if now - last < self.sync_ttl_s {
                return;
            }
        }
        self.last_checked = Some(now);
        self.desk = self
            .desktop_override
            .unwrap_or_else(win32::physical_desktop);
        if let Some(device) = self.device.clone() {
            if let Some(rect) = (self.device_probe)(&device) {
                if self.rect != Some(rect) {
                    self.rect = Some(rect);
                    self.log_line(&format!(
                        "触摸坐标已跟随显示器移动到 {},{ } {}x{}",
                        rect.left, rect.top, rect.width, rect.height
                    ));
                }
            }
        }
    }

    /// Map normalized phone coordinates to absolute desktop ticks.
    /// Returns `(abs_x, abs_y, screen_x, screen_y)`.
    fn map(&mut self, nx: u16, ny: u16) -> (u16, u16, f64, f64) {
        self.sync_if_due();
        let rect = self.rect.unwrap_or_else(win32::virtual_desktop);
        let (screen_x, screen_y) = screen_point(&rect, nx, ny);
        let (ax, ay) = abs_coords(&self.desk, screen_x, screen_y);
        (ax, ay, screen_x, screen_y)
    }

    fn push_record(&mut self, flags: u32, dx: i32, dy: i32, data: u32) {
        let record = InjectRecord {
            flags,
            dx,
            dy,
            data,
        };
        match &mut self.backend {
            Backend::Record { file, records } => {
                if let Some(sink) = records.as_ref() {
                    if let Ok(mut vec) = sink.lock() {
                        vec.push(record);
                    }
                }
                if let Some(handle) = file.as_mut() {
                    let line = record.to_json().to_string();
                    let _ = writeln!(handle, "{line}");
                    let _ = handle.flush();
                }
            }
            Backend::Win32 | Backend::Null => {}
        }
    }

    fn emit_event(&mut self, flags: u32, dx: i32, dy: i32, data: u32) {
        if matches!(self.backend, Backend::Win32) {
            let _ = win32::send_input_mouse(flags, dx, dy, data);
        } else {
            self.push_record(flags, dx, dy, data);
        }
    }

    fn move_to_impl(&mut self, x: u16, y: u16) {
        if self.held {
            self.down_at = self.now();
        }
        let (ax, ay, screen_x, screen_y) = self.map(x, y);
        if matches!(self.backend, Backend::Win32) {
            let count = win32::send_input_mouse(MOVE_FLAGS, i32::from(ax), i32::from(ay), 0);
            if count == 0 {
                self.rejected = self.rejected.saturating_add(1);
                if self.rejected == 1 {
                    self.log_line(REJECTED_LOG);
                }
            } else {
                self.rejected = 0;
            }
            if let Some((cursor_x, cursor_y)) = win32::cursor_pos() {
                let target_x = screen_x as i32;
                let target_y = screen_y as i32;
                if (cursor_x - target_x).abs() <= 2 && (cursor_y - target_y).abs() <= 2 {
                    self.frozen = 0;
                } else {
                    self.frozen = self.frozen.saturating_add(1);
                    if self.frozen >= 8 {
                        self.frozen = 0;
                        if self.held {
                            self.log_line(SWALLOWED_LOG);
                            let _ = self.release_impl(SWALLOWED_RELEASE_REASON);
                        }
                    }
                }
            }
        } else {
            self.push_record(MOVE_FLAGS, i32::from(ax), i32::from(ay), 0);
        }
    }

    fn down_impl(&mut self, x: u16, y: u16) {
        self.move_to_impl(x, y);
        self.held = true;
        self.down_at = self.now();
        self.emit_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0);
    }

    fn up_impl(&mut self, x: u16, y: u16) {
        self.move_to_impl(x, y);
        self.held = false;
        self.wheel_acc = 0;
        self.hwheel_acc = 0;
        self.emit_event(MOUSEEVENTF_LEFTUP, 0, 0, 0);
    }

    fn right_click_impl(&mut self, x: u16, y: u16) {
        self.move_to_impl(x, y);
        self.emit_event(MOUSEEVENTF_RIGHTDOWN, 0, 0, 0);
        std::thread::sleep(Duration::from_millis(20));
        self.emit_event(MOUSEEVENTF_RIGHTUP, 0, 0, 0);
    }

    fn scroll_impl(&mut self, dx: i16, dy: i16) {
        let held = self.held_for_impl();
        if held > 0.0 {
            if held < self.stuck_after {
                return;
            }
            let why = format!("按住超过 {:.0} 秒没有动作", self.stuck_after);
            let _ = self.release_impl(&why);
        }
        let threshold = SCROLL_ACCUM_THRESHOLD as i32;
        self.wheel_acc += i32::from(dy);
        self.hwheel_acc += i32::from(dx);
        while self.wheel_acc.abs() >= threshold {
            let sign = if self.wheel_acc > 0 { 1 } else { -1 };
            let step = WHEEL_DELTA * sign;
            self.emit_event(MOUSEEVENTF_WHEEL, 0, 0, step as u32);
            self.wheel_acc -= threshold * sign;
        }
        while self.hwheel_acc.abs() >= threshold {
            let sign = if self.hwheel_acc > 0 { 1 } else { -1 };
            let step = WHEEL_DELTA * sign;
            self.emit_event(MOUSEEVENTF_HWHEEL, 0, 0, step as u32);
            self.hwheel_acc -= threshold * sign;
        }
    }

    fn release_impl(&mut self, why: &str) -> bool {
        if !self.held {
            self.wheel_acc = 0;
            self.hwheel_acc = 0;
            return false;
        }
        self.held = false;
        self.wheel_acc = 0;
        self.hwheel_acc = 0;
        self.emit_event(MOUSEEVENTF_LEFTUP, 0, 0, 0);
        let reason = if why.is_empty() { "连接结束" } else { why };
        self.log_line(&format!("触摸手势已被重置（{reason}）"));
        true
    }

    fn held_for_impl(&self) -> f64 {
        if self.held {
            (self.now() - self.down_at).max(0.0)
        } else {
            0.0
        }
    }

    fn set_rect_impl(&mut self, rect: Option<ScreenRect>) {
        self.rect = rect;
        self.last_checked = Some(self.now());
    }

    fn set_device_impl(&mut self, device: Option<String>) {
        self.device = device;
        self.last_checked = None;
    }
}

impl MouseInjector for CoreInjector {
    fn set_rect(&mut self, rect: Option<ScreenRect>) {
        self.set_rect_impl(rect);
    }

    fn set_device(&mut self, device: Option<String>) {
        self.set_device_impl(device);
    }

    fn down(&mut self, x: u16, y: u16) {
        self.down_impl(x, y);
    }

    fn move_to(&mut self, x: u16, y: u16) {
        self.move_to_impl(x, y);
    }

    fn up(&mut self, x: u16, y: u16) {
        self.up_impl(x, y);
    }

    fn right_click(&mut self, x: u16, y: u16) {
        self.right_click_impl(x, y);
    }

    fn scroll(&mut self, dx: i16, dy: i16) {
        self.scroll_impl(dx, dy);
    }

    fn release(&mut self, why: &str) -> bool {
        self.release_impl(why)
    }

    fn held_for(&self) -> f64 {
        self.held_for_impl()
    }
}

fn default_device_probe() -> DeviceProbe {
    Arc::new(|device: &str| win32::device_rect(device))
}

fn core_options(
    log: LogSink,
    double_click_ms: u32,
    desktop_override: Option<ScreenRect>,
    sync_ttl: Duration,
    stuck_after: f64,
) -> CoreOptions {
    CoreOptions {
        log,
        double_click_ms,
        desktop_override,
        sync_ttl,
        stuck_after,
        clock: Arc::new(monotonic_seconds),
        device_probe: default_device_probe(),
    }
}

/// Build a no-op injector that still computes mapping and emits log lines.
#[must_use]
pub fn null_injector(
    log: LogSink,
    double_click_ms: u32,
    desktop_override: Option<ScreenRect>,
) -> Box<dyn MouseInjector> {
    let opts = core_options(
        log,
        double_click_ms,
        desktop_override,
        DEFAULT_SYNC_TTL,
        STUCK_AFTER_S,
    );
    Box::new(CoreInjector::new(None, None, Backend::Null, opts))
}

/// Build an injector that records every emitted event into the returned
/// shared vector instead of touching the desktop.
#[must_use]
pub fn recording_injector(
    log: LogSink,
    double_click_ms: u32,
    desktop_override: Option<ScreenRect>,
) -> (Box<dyn MouseInjector>, Arc<Mutex<Vec<InjectRecord>>>) {
    let records = Arc::new(Mutex::new(Vec::new()));
    let opts = core_options(
        log,
        double_click_ms,
        desktop_override,
        DEFAULT_SYNC_TTL,
        STUCK_AFTER_S,
    );
    let backend = Backend::Record {
        file: None,
        records: Some(Arc::clone(&records)),
    };
    (
        Box::new(CoreInjector::new(None, None, backend, opts)),
        records,
    )
}

/// Build the injector selected by a [`TouchConfig`](crate::TouchConfig).
#[allow(clippy::too_many_arguments)] // Mirrors the TouchConfig fields 1:1.
pub(crate) fn build_injector(
    mode: &InjectMode,
    rect: Option<ScreenRect>,
    device: Option<String>,
    log: LogSink,
    double_click_ms: u32,
    desktop_override: Option<ScreenRect>,
    sync_ttl: Duration,
    stuck_after: f64,
) -> Result<Box<dyn MouseInjector>> {
    let backend = match mode {
        InjectMode::Win32 => Backend::Win32,
        InjectMode::Null => Backend::Null,
        InjectMode::Record { path } => {
            let file = File::create(path).map_err(|err| {
                DxError::io(
                    format!("cannot create touch record file {}", path.display()),
                    err,
                )
            })?;
            Backend::Record {
                file: Some(file),
                records: None,
            }
        }
    };
    let opts = core_options(
        log,
        double_click_ms,
        desktop_override,
        sync_ttl,
        stuck_after,
    );
    Ok(Box::new(CoreInjector::new(rect, device, backend, opts)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use dx_protocol::touch::touch_to_abs;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn fake_clock(start: f64) -> (Arc<AtomicU64>, ClockFn) {
        let millis = Arc::new(AtomicU64::new((start * 1000.0) as u64));
        let handle = Arc::clone(&millis);
        let clock: ClockFn = Arc::new(move || handle.load(Ordering::SeqCst) as f64 / 1000.0);
        (millis, clock)
    }

    fn advance(millis: &AtomicU64, seconds: f64) {
        millis.fetch_add((seconds * 1000.0) as u64, Ordering::SeqCst);
    }

    struct Fixture {
        core: CoreInjector,
        records: Arc<Mutex<Vec<InjectRecord>>>,
        logs: Arc<Mutex<Vec<String>>>,
        millis: Arc<AtomicU64>,
        probe_calls: Arc<AtomicU64>,
        probe_rect: Arc<Mutex<Option<ScreenRect>>>,
    }

    impl Fixture {
        fn new(
            rect: Option<ScreenRect>,
            desktop: ScreenRect,
            stuck_after: f64,
            sync_ttl: Duration,
        ) -> Self {
            let (millis, clock) = fake_clock(100.0);
            let logs = Arc::new(Mutex::new(Vec::new()));
            let records = Arc::new(Mutex::new(Vec::new()));
            let probe_calls = Arc::new(AtomicU64::new(0));
            let probe_rect = Arc::new(Mutex::new(None));
            let log_handle = Arc::clone(&logs);
            let probe_calls_handle = Arc::clone(&probe_calls);
            let probe_rect_handle = Arc::clone(&probe_rect);
            let opts = CoreOptions {
                log: Arc::new(move |line: &str| {
                    log_handle.lock().expect("log lock").push(line.to_string());
                }),
                double_click_ms: 500,
                desktop_override: Some(desktop),
                sync_ttl,
                stuck_after,
                clock,
                device_probe: Arc::new(move |_device: &str| {
                    probe_calls_handle.fetch_add(1, Ordering::SeqCst);
                    *probe_rect_handle.lock().expect("probe lock")
                }),
            };
            let backend = Backend::Record {
                file: None,
                records: Some(Arc::clone(&records)),
            };
            Self {
                core: CoreInjector::new(rect, None, backend, opts),
                records,
                logs,
                millis,
                probe_calls,
                probe_rect,
            }
        }

        fn take_records(&self) -> Vec<InjectRecord> {
            self.records.lock().expect("records lock").clone()
        }

        fn log_lines(&self) -> Vec<String> {
            self.logs.lock().expect("logs lock").clone()
        }
    }

    fn rect_of(left: i32, top: i32, width: i32, height: i32) -> ScreenRect {
        ScreenRect::new(left, top, width, height)
    }

    #[test]
    fn move_flags_match_contract() {
        assert_eq!(MOVE_FLAGS, 0xC001);
        assert_eq!(MOVE_FLAGS, 0x0001 | 0x8000 | 0x4000);
    }

    #[test]
    fn inject_record_json_keys_and_values() {
        let record = InjectRecord {
            flags: 0xC001,
            dx: 1234,
            dy: 5678,
            data: 0,
        };
        let value = record.to_json();
        let object = value.as_object().expect("object");
        assert_eq!(object.len(), 4);
        assert_eq!(value["flags"], 0xC001);
        assert_eq!(value["dx"], 1234);
        assert_eq!(value["dy"], 5678);
        assert_eq!(value["data"], 0);
        let negative = InjectRecord {
            flags: 0x0800,
            dx: 0,
            dy: 0,
            data: (-120i32) as u32,
        };
        assert_eq!(negative.to_json()["data"], 4_294_967_176u32);
    }

    #[test]
    fn mapping_matches_dx_protocol_formula() {
        let rect = rect_of(100, 50, 1001, 501);
        let desktop = rect_of(-1920, 0, 3840, 1080);
        let mut fixture = Fixture::new(Some(rect), desktop, 30.0, Duration::from_secs(1));
        for &(nx, ny) in &[
            (0u16, 0u16),
            (65535, 65535),
            (32768, 16384),
            (1, 65534),
            (12345, 54321),
        ] {
            fixture.records.lock().expect("lock").clear();
            fixture.core.move_to(nx, ny);
            let records = fixture.take_records();
            assert_eq!(records.len(), 1);
            let record = records[0];
            assert_eq!(record.flags, MOVE_FLAGS);
            let (ax, ay) = touch_to_abs(&rect, &desktop, nx, ny);
            assert_eq!(record.dx, i32::from(ax));
            assert_eq!(record.dy, i32::from(ay));
            // Also compare against the Python formula with a 1-tick tolerance.
            let (sx, sy) = screen_point(&rect, nx, ny);
            let span_x = f64::from((desktop.width - 1).max(1));
            let span_y = f64::from((desktop.height - 1).max(1));
            let py_x = ((sx - f64::from(desktop.left)) * 65535.0 / span_x).round() as i64;
            let py_y = ((sy - f64::from(desktop.top)) * 65535.0 / span_y).round() as i64;
            assert!(
                (i64::from(record.dx) - py_x).abs() <= 1,
                "{nx},{ny}: {record:?} vs {py_x}"
            );
            assert!(
                (i64::from(record.dy) - py_y).abs() <= 1,
                "{nx},{ny}: {record:?} vs {py_y}"
            );
            assert!((0..=65535).contains(&record.dx));
            assert!((0..=65535).contains(&record.dy));
            assert_eq!(record.data, 0);
        }
        // Corners map to the rectangle edges: nx=0 -> rect.left, nx=65535 -> rect.left+width-1.
        fixture.records.lock().expect("lock").clear();
        fixture.core.move_to(0, 0);
        let (sx, sy) = screen_point(&rect, 0, 0);
        assert!((sx - 100.0).abs() < 1e-9);
        assert!((sy - 50.0).abs() < 1e-9);
        let (sx, sy) = screen_point(&rect, 65535, 65535);
        assert!((sx - 1100.0).abs() < 1e-9);
        assert!((sy - 550.0).abs() < 1e-9);
    }

    #[test]
    fn down_move_up_emit_expected_flags() {
        let desktop = rect_of(0, 0, 1920, 1080);
        let rect = rect_of(0, 0, 1920, 1080);
        let mut fixture = Fixture::new(Some(rect), desktop, 30.0, Duration::from_secs(1));
        fixture.core.down(1000, 1000);
        let records = fixture.take_records();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].flags, 0xC001);
        assert_eq!(
            records[1],
            InjectRecord {
                flags: MOUSEEVENTF_LEFTDOWN,
                dx: 0,
                dy: 0,
                data: 0
            }
        );
        assert!(fixture.core.held_for() >= 0.0);
        assert!(fixture.core.held_for() < 0.000_001);

        advance(&fixture.millis, 0.25);
        assert!((fixture.core.held_for() - 0.25).abs() < 1e-9);
        fixture.records.lock().expect("lock").clear();
        fixture.core.move_to(2000, 2000);
        assert!((fixture.core.held_for() - 0.0).abs() < 1e-9);
        let records = fixture.take_records();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].flags, 0xC001);
        let (ax, ay) = touch_to_abs(&rect, &desktop, 2000, 2000);
        assert_eq!(records[0].dx, i32::from(ax));
        assert_eq!(records[0].dy, i32::from(ay));

        fixture.records.lock().expect("lock").clear();
        fixture.core.up(3000, 3000);
        let records = fixture.take_records();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].flags, 0xC001);
        assert_eq!(
            records[1],
            InjectRecord {
                flags: MOUSEEVENTF_LEFTUP,
                dx: 0,
                dy: 0,
                data: 0
            }
        );
        assert!((fixture.core.held_for() - 0.0).abs() < f64::EPSILON);
        assert!(fixture.log_lines().is_empty());
    }

    #[test]
    fn scroll_accumulates_vertical_before_horizontal_and_handles_negatives() {
        let desktop = rect_of(0, 0, 1920, 1080);
        let mut fixture = Fixture::new(
            Some(rect_of(0, 0, 1920, 1080)),
            desktop,
            30.0,
            Duration::from_secs(1),
        );
        fixture.core.scroll(0, 30);
        assert!(fixture.take_records().is_empty());
        fixture.core.scroll(0, 10);
        let records = fixture.take_records();
        assert_eq!(records.len(), 1);
        assert_eq!(
            records[0],
            InjectRecord {
                flags: MOUSEEVENTF_WHEEL,
                dx: 0,
                dy: 0,
                data: 120
            }
        );

        fixture.records.lock().expect("lock").clear();
        fixture.core.scroll(0, -80);
        let records = fixture.take_records();
        assert_eq!(records.len(), 2);
        let minus_120 = (-120i32) as u32;
        for record in &records {
            assert_eq!(record.flags, MOUSEEVENTF_WHEEL);
            assert_eq!(record.data, minus_120);
            assert_eq!((record.dx, record.dy), (0, 0));
        }

        // Both axes cross the 40-unit threshold in one call: vertical (WHEEL) first.
        fixture.records.lock().expect("lock").clear();
        fixture.core.scroll(40, 40);
        let records = fixture.take_records();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].flags, MOUSEEVENTF_WHEEL);
        assert_eq!(records[0].data, 120);
        assert_eq!(records[1].flags, MOUSEEVENTF_HWHEEL);
        assert_eq!(records[1].data, 120);

        // Negative horizontal scroll.
        fixture.records.lock().expect("lock").clear();
        fixture.core.scroll(-40, 0);
        let records = fixture.take_records();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].flags, MOUSEEVENTF_HWHEEL);
        assert_eq!(records[0].data, minus_120);

        // Leftover accumulator is retained until it reaches another full step.
        fixture.records.lock().expect("lock").clear();
        fixture.core.scroll(0, 39);
        assert!(fixture.take_records().is_empty());
        fixture.core.scroll(0, 1);
        let records = fixture.take_records();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].data, 120);
    }

    #[test]
    fn scroll_while_dragging_is_ignored_and_stuck_press_is_released() {
        let desktop = rect_of(0, 0, 1920, 1080);
        let mut fixture = Fixture::new(
            Some(rect_of(0, 0, 1920, 1080)),
            desktop,
            30.0,
            Duration::from_secs(1),
        );
        fixture.core.down(100, 100);
        fixture.records.lock().expect("lock").clear();
        advance(&fixture.millis, 5.0);
        fixture.core.scroll(0, 100);
        assert!(
            fixture.take_records().is_empty(),
            "scroll during a fresh drag must be ignored"
        );
        assert!(fixture.log_lines().is_empty());

        // Past stuck_after (30 s default) the held press is released, then the wheel scrolls.
        advance(&fixture.millis, 26.0);
        fixture.core.scroll(0, 40);
        let records = fixture.take_records();
        assert_eq!(records.len(), 2);
        assert_eq!(
            records[0],
            InjectRecord {
                flags: MOUSEEVENTF_LEFTUP,
                dx: 0,
                dy: 0,
                data: 0
            }
        );
        assert_eq!(
            records[1],
            InjectRecord {
                flags: MOUSEEVENTF_WHEEL,
                dx: 0,
                dy: 0,
                data: 120
            }
        );
        assert_eq!(
            fixture.log_lines(),
            vec!["触摸手势已被重置（按住超过 30 秒没有动作）".to_string()]
        );
        assert_eq!(fixture.core.held_for(), 0.0);
    }

    #[test]
    fn custom_stuck_after_is_formatted_with_zero_decimals() {
        let desktop = rect_of(0, 0, 1920, 1080);
        let mut fixture = Fixture::new(
            Some(rect_of(0, 0, 1920, 1080)),
            desktop,
            0.15,
            Duration::from_millis(100),
        );
        fixture.core.down(100, 100);
        advance(&fixture.millis, 0.16);
        fixture.core.scroll(0, 40);
        assert_eq!(
            fixture.log_lines(),
            vec!["触摸手势已被重置（按住超过 0 秒没有动作）".to_string()]
        );
        let records = fixture.take_records();
        assert_eq!(records[2].flags, MOUSEEVENTF_LEFTUP);
        assert_eq!(records[3].flags, MOUSEEVENTF_WHEEL);
    }

    #[test]
    fn release_semantics_and_log_reasons() {
        let desktop = rect_of(0, 0, 1920, 1080);
        let mut fixture = Fixture::new(
            Some(rect_of(0, 0, 1920, 1080)),
            desktop,
            30.0,
            Duration::from_secs(1),
        );
        assert!(!fixture.core.release("控制窗口已关闭"));
        assert!(fixture.take_records().is_empty());
        assert!(fixture.log_lines().is_empty());

        fixture.core.down(10, 10);
        fixture.records.lock().expect("lock").clear();
        assert!(fixture.core.release("控制窗口已关闭"));
        let records = fixture.take_records();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].flags, MOUSEEVENTF_LEFTUP);
        assert_eq!(
            fixture.log_lines(),
            vec!["触摸手势已被重置（控制窗口已关闭）".to_string()]
        );
        assert!(!fixture.core.release("again"));
        assert_eq!(fixture.log_lines().len(), 1);

        fixture.core.down(20, 20);
        fixture.core.release("");
        assert_eq!(
            fixture.log_lines().last().map(String::as_str),
            Some("触摸手势已被重置（连接结束）")
        );

        // Release clears pending wheel accumulators.
        fixture.core.scroll(0, 30);
        fixture.core.down(30, 30);
        assert!(fixture.core.release("x"));
        fixture.core.scroll(0, 30);
        let records = fixture.take_records();
        assert_eq!(records.last().map(|r| r.flags), Some(MOUSEEVENTF_LEFTUP));
        let wheel_records: Vec<_> = records
            .iter()
            .filter(|r| r.flags == MOUSEEVENTF_WHEEL)
            .collect();
        assert!(
            wheel_records.is_empty(),
            "accumulator must be cleared by release"
        );
    }

    #[test]
    fn sync_ttl_and_device_following() {
        let desktop = rect_of(-1920, 0, 3840, 1080);
        let r1 = rect_of(0, 0, 1920, 1080);
        let r2 = rect_of(12, 34, 800, 600);
        let r3 = rect_of(50, 60, 1024, 768);
        let r4 = rect_of(70, 80, 640, 480);
        let r5 = rect_of(90, 100, 320, 240);
        let mut fixture = Fixture::new(Some(r1), desktop, 30.0, Duration::from_secs(1));

        // No device configured: the probe is never called and r1 is used.
        fixture.core.move_to(1000, 1000);
        assert_eq!(fixture.probe_calls.load(Ordering::SeqCst), 0);
        let first = fixture.take_records();
        let (ax, ay) = touch_to_abs(&r1, &desktop, 1000, 1000);
        assert_eq!((first[0].dx, first[0].dy), (i32::from(ax), i32::from(ay)));

        // set_device forces a sync on the next mapping; a changed device rect logs once.
        *fixture.probe_rect.lock().expect("lock") = Some(r2);
        fixture
            .core
            .set_device(Some("\\\\.\\DISPLAY99".to_string()));
        fixture.records.lock().expect("lock").clear();
        fixture.core.move_to(1000, 1000);
        assert_eq!(fixture.probe_calls.load(Ordering::SeqCst), 1);
        let (ax, ay) = touch_to_abs(&r2, &desktop, 1000, 1000);
        let after_follow = fixture.take_records();
        assert_eq!(
            (after_follow[0].dx, after_follow[0].dy),
            (i32::from(ax), i32::from(ay))
        );
        assert_eq!(
            fixture.log_lines(),
            vec!["触摸坐标已跟随显示器移动到 12,34 800x600".to_string()]
        );

        // Within the TTL the probe result is not re-read even if the monitor moved.
        *fixture.probe_rect.lock().expect("lock") = Some(r3);
        advance(&fixture.millis, 0.5);
        fixture.records.lock().expect("lock").clear();
        fixture.core.move_to(1000, 1000);
        assert_eq!(fixture.probe_calls.load(Ordering::SeqCst), 1);
        let (ax, ay) = touch_to_abs(&r2, &desktop, 1000, 1000);
        let still_r2 = fixture.take_records();
        assert_eq!(
            (still_r2[0].dx, still_r2[0].dy),
            (i32::from(ax), i32::from(ay))
        );
        assert_eq!(fixture.log_lines().len(), 1);

        // After the TTL the device is re-read and the new rectangle is followed.
        advance(&fixture.millis, 0.6);
        fixture.records.lock().expect("lock").clear();
        fixture.core.move_to(1000, 1000);
        assert_eq!(fixture.probe_calls.load(Ordering::SeqCst), 2);
        let (ax, ay) = touch_to_abs(&r3, &desktop, 1000, 1000);
        let now_r3 = fixture.take_records();
        assert_eq!((now_r3[0].dx, now_r3[0].dy), (i32::from(ax), i32::from(ay)));
        assert_eq!(
            fixture.log_lines(),
            vec![
                "触摸坐标已跟随显示器移动到 12,34 800x600".to_string(),
                "触摸坐标已跟随显示器移动到 50,60 1024x768".to_string(),
            ]
        );

        // set_rect sets last_checked to now: within the TTL no device sync happens.
        *fixture.probe_rect.lock().expect("lock") = Some(r5);
        fixture.core.set_rect(Some(r4));
        advance(&fixture.millis, 0.3);
        fixture.records.lock().expect("lock").clear();
        fixture.core.move_to(1000, 1000);
        assert_eq!(fixture.probe_calls.load(Ordering::SeqCst), 2);
        let (ax, ay) = touch_to_abs(&r4, &desktop, 1000, 1000);
        let manual = fixture.take_records();
        assert_eq!((manual[0].dx, manual[0].dy), (i32::from(ax), i32::from(ay)));
        assert_eq!(fixture.log_lines().len(), 2);

        // Once the TTL expires the device rect replaces the manual rect and logs.
        advance(&fixture.millis, 0.8);
        fixture.records.lock().expect("lock").clear();
        fixture.core.move_to(1000, 1000);
        assert_eq!(fixture.probe_calls.load(Ordering::SeqCst), 3);
        let (ax, ay) = touch_to_abs(&r5, &desktop, 1000, 1000);
        let followed = fixture.take_records();
        assert_eq!(
            (followed[0].dx, followed[0].dy),
            (i32::from(ax), i32::from(ay))
        );
        assert_eq!(
            fixture.log_lines().last().map(String::as_str),
            Some("触摸坐标已跟随显示器移动到 90,100 320x240")
        );

        // An unknown device (probe returns None) leaves the rectangle untouched.
        *fixture.probe_rect.lock().expect("lock") = None;
        fixture.core.set_device(Some("missing".to_string()));
        fixture.records.lock().expect("lock").clear();
        fixture.core.move_to(1000, 1000);
        assert_eq!(fixture.probe_calls.load(Ordering::SeqCst), 4);
        let (ax, ay) = touch_to_abs(&r5, &desktop, 1000, 1000);
        let unchanged = fixture.take_records();
        assert_eq!(
            (unchanged[0].dx, unchanged[0].dy),
            (i32::from(ax), i32::from(ay))
        );
        assert_eq!(fixture.log_lines().len(), 3);
    }

    #[test]
    fn null_injector_logs_release_and_recording_injector_records() {
        let desktop = rect_of(0, 0, 1920, 1080);
        let logs: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let log_handle = Arc::clone(&logs);
        let log: LogSink = Arc::new(move |line: &str| {
            log_handle.lock().expect("lock").push(line.to_string());
        });
        let mut null = null_injector(Arc::clone(&log), 500, Some(desktop));
        null.down(100, 100);
        null.move_to(200, 200);
        assert!(null.held_for() < 1.0);
        assert!(null.release("测试"));
        assert_eq!(
            logs.lock().expect("lock").as_slice(),
            &["触摸手势已被重置（测试）".to_string()]
        );

        let (mut recording, records) = recording_injector(log, 500, Some(desktop));
        // Pin the mapping rectangle to the fake desktop so the expected
        // absolute ticks do not depend on the real machine's virtual desktop
        // (CI runners are typically 1024x768).
        recording.set_rect(Some(desktop));
        recording.down(0, 0);
        recording.up(65535, 65535);
        let recorded = records.lock().expect("lock").clone();
        let flags: Vec<u32> = recorded.iter().map(|r| r.flags).collect();
        assert_eq!(flags, vec![0xC001, 0x0002, 0xC001, 0x0004]);
        let (ax, ay) = touch_to_abs(&rect_of(0, 0, 1920, 1080), &desktop, 65535, 65535);
        assert_eq!(recorded[3].dx, 0);
        assert_eq!(recorded[2].dx, i32::from(ax));
        assert_eq!(recorded[2].dy, i32::from(ay));
    }

    #[test]
    fn record_file_is_truncated_and_matches_jsonl() {
        let unique = format!(
            "dx-input-injector-{}-{}.jsonl",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        let path = std::env::temp_dir().join(unique);
        std::fs::write(&path, "stale garbage line\n").expect("pre-write");
        let desktop = rect_of(0, 0, 1000, 500);
        let rect = rect_of(10, 20, 300, 200);
        let logs: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let log_handle = Arc::clone(&logs);
        let log: LogSink = Arc::new(move |line: &str| {
            log_handle.lock().expect("lock").push(line.to_string());
        });
        let mut injector = build_injector(
            &InjectMode::Record { path: path.clone() },
            Some(rect),
            None,
            log,
            500,
            Some(desktop),
            Duration::from_secs(1),
            30.0,
        )
        .expect("build injector");
        // File is truncated at creation.
        assert_eq!(std::fs::read_to_string(&path).expect("read"), "");
        injector.down(32768, 16384);
        injector.up(32768, 16384);
        let content = std::fs::read_to_string(&path).expect("read records");
        let lines: Vec<&str> = content.lines().collect();
        assert_eq!(lines.len(), 4, "{content}");
        let parsed: Vec<Value> = lines
            .iter()
            .map(|line| dx_core::serde_json::from_str(line).expect("json line"))
            .collect();
        let (ax, ay) = touch_to_abs(&rect, &desktop, 32768, 16384);
        assert_eq!(parsed[0]["flags"], 0xC001);
        assert_eq!(parsed[0]["dx"], i32::from(ax));
        assert_eq!(parsed[0]["dy"], i32::from(ay));
        assert_eq!(parsed[0]["data"], 0);
        assert_eq!(parsed[1]["flags"], 0x0002);
        assert_eq!(parsed[1]["dx"], 0);
        assert_eq!(parsed[1]["dy"], 0);
        assert_eq!(parsed[1]["data"], 0);
        assert_eq!(parsed[2]["flags"], 0xC001);
        assert_eq!(parsed[3]["flags"], 0x0004);
        for value in &parsed {
            let object = value.as_object().expect("object");
            assert_eq!(object.len(), 4);
            assert!(object.contains_key("flags"));
            assert!(object.contains_key("dx"));
            assert!(object.contains_key("dy"));
            assert!(object.contains_key("data"));
        }
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn record_file_creation_error_is_reported() {
        let bad = std::env::temp_dir()
            .join("dx-input-no-such-dir")
            .join("x")
            .join("records.jsonl");
        let log: LogSink = Arc::new(|_line: &str| {});
        let result = build_injector(
            &InjectMode::Record { path: bad },
            None,
            None,
            log,
            500,
            Some(rect_of(0, 0, 100, 100)),
            Duration::from_secs(1),
            30.0,
        );
        assert!(result.is_err());
    }
}
