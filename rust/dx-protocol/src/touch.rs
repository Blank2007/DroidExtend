//! Touch/input channel: 9-byte wire records, scroll encoding, phone coordinate
//! ticks, desktop mapping, host wheel accumulation, the host touch stream
//! handler and the Android `InputQueue` state machine.
//!
//! This is a pure port of the host code in `host/touch.py` (2.4.9), the
//! phone-side `InputClient.java` / `InputQueue.java`, and the golden vectors in
//! `tests/fixtures/protocol/touch.json`.
//!
//! # Wire format
//!
//! One touch record is 9 bytes, little-endian `<BHHI>`:
//!
//! | offset | size | field | meaning |
//! | --- | --- | --- | --- |
//! | 0 | 1 | `action` | 1 DOWN, 2 MOVE, 3 UP, 4 SCROLL, 5 RCLICK, 6 NOTICE |
//! | 1 | 2 | `x` | 0..=65535 picture coordinate; notice code for NOTICE |
//! | 3 | 2 | `y` | 0..=65535 picture coordinate (ignored for NOTICE) |
//! | 5 | 4 | `z` | SCROLL only: low 16 bits signed `dx`, high 16 bits signed `dy` |
//!
//! The channel is a raw record stream with no length prefixes: TCP may split
//! or coalesce records, so the receiver reassembles on 9-byte boundaries.
//! Unknown action codes are ignored by the host but still counted in
//! [`TouchStats::events`].
//!
//! # Public API
//!
//! - Records: [`TOUCH_RECORD_LEN`], [`TOUCH_RECORD_FMT`], [`TouchRecord`],
//!   [`encode_touch_record`], [`decode_touch_record`]. [`TouchRecord::encode`]
//!   is `<BHHI>` little-endian; [`TouchRecord::decode`] requires exactly 9
//!   bytes.
//! - Scroll: [`decode_scroll`], [`encode_scroll`], [`scroll_record`],
//!   [`clamp_scroll_component`].
//! - Notices: [`notice_text`], [`SCREEN_OFF`], [`SCREEN_ON`], [`APP_GONE`] and
//!   the `NOTICE_TEXT_*` constants.
//! - Phone coordinates: [`clamp_ticks`] (Java `Math.round` + clamp),
//!   [`ScreenRect`], [`screen_point`], [`abs_coords`], [`touch_to_abs`].
//! - Host wheel translation: [`ScrollInjector`], [`ScrollResult`],
//!   [`WheelKind`], [`WheelStep`].
//! - Host touch stream: [`TouchProcessor`], [`TouchSink`], [`TouchStats`],
//!   [`StreamChunk`], [`NoticeHook`].
//! - Phone queue: [`InputQueue`].
//! - Constants: actions, notice codes, `WHEEL_DELTA`,
//!   `SCROLL_ACCUM_THRESHOLD`, `STUCK_AFTER_S`, `DOUBLE_CLICK_SLOP`,
//!   `CLICK_SLOP_TICKS`, `MAX_EVENTS`, `MOVE_INTERVAL_MS`, etc.

use std::collections::VecDeque;

use crate::{ProtocolError, ProtocolResult};

/// TCP port of the phone-to-host touch channel (second adb reverse tunnel).
pub const INPUT_PORT: u16 = crate::INPUT_PORT;
/// Fixed touch record length in bytes (`<BHHI>`).
pub const TOUCH_RECORD_LEN: usize = 9;
/// `struct` format of one touch record, matching `touch.REC.format`.
pub const TOUCH_RECORD_FMT: &str = "<BHHI";

/// Action code for a finger pressing down.
pub const DOWN: u8 = 1;
/// Action code for a finger moving (position update).
pub const MOVE: u8 = 2;
/// Action code for a finger lifting (or a gesture being cancelled).
pub const UP: u8 = 3;
/// Action code for a two-finger scroll; `z` carries signed `dx`/`dy`.
pub const SCROLL: u8 = 4;
/// Action code for a right click (long press or two-finger tap).
pub const RCLICK: u8 = 5;
/// Action code for a phone notice (not an input event).
pub const NOTICE: u8 = 6;

/// Notice code: the phone screen went off.
pub const SCREEN_OFF: u16 = 1;
/// Notice code: the phone screen came back on.
pub const SCREEN_ON: u16 = 2;
/// Notice code: the DroidExtend app was killed by the system.
pub const APP_GONE: u16 = 3;

/// Notice text for [`SCREEN_OFF`].
pub const NOTICE_TEXT_SCREEN_OFF: &str = "手机熄屏了 —— 画面会停在最后一帧，点亮手机即可恢复";
/// Notice text for [`SCREEN_ON`].
pub const NOTICE_TEXT_SCREEN_ON: &str = "手机亮屏了";
/// Notice text for [`APP_GONE`].
pub const NOTICE_TEXT_APP_GONE: &str = "手机上的 DroidExtend 被系统关闭了 —— 投屏已中断";

/// Maximum coordinate tick (u16 full scale).
pub const MAX_COORD: u16 = 65535;
/// Windows wheel delta per notch.
pub const WHEEL_DELTA: i32 = 120;
/// Accumulated scroll units (phone finger travel) that trigger one wheel notch.
pub const SCROLL_ACCUM_THRESHOLD: f64 = 40.0;
/// Seconds a held left button counts as stuck and is released before scrolling.
pub const STUCK_AFTER_S: f64 = 30.0;
/// Double-click positional slop as a fraction of the screen.
pub const DOUBLE_CLICK_SLOP: f64 = 0.03;
/// [`DOUBLE_CLICK_SLOP`] expressed in 0..=65535 ticks (`1966.05`).
pub const CLICK_SLOP_TICKS: f64 = DOUBLE_CLICK_SLOP * 65535.0;
/// Fallback double-click time window in seconds when Windows cannot be asked.
pub const DOUBLE_CLICK_FALLBACK_S: f64 = 0.5;
/// Phone-side MOVE pacing interval in milliseconds (one 60 fps frame).
pub const MOVE_INTERVAL_MS: i64 = 16;
/// Maximum non-MOVE events the phone-side [`InputQueue`] holds before overflow.
pub const MAX_EVENTS: usize = 256;
/// Host touch watchdog period in seconds.
pub const WATCHDOG_PERIOD_S: f64 = 2.0;
/// Host touch reader `recv` buffer size in bytes.
pub const RECV_SIZE: usize = 4096;
/// Host touch reader socket timeout in seconds.
pub const RECV_TIMEOUT_S: f64 = 1.0;
/// Phone input client connect timeout in milliseconds.
pub const CONNECT_TIMEOUT_MS: u32 = 1200;

/// Release reason the host uses when the touch connection ends.
pub const DISCONNECT_RELEASE_REASON: &str = "手机断开";
/// Log line the host emits when the touch connection ends.
pub const TOUCH_DISCONNECTED_LOG: &str = "触摸通道已断开";

/// Win32 `MOUSEEVENTF_MOVE` flag.
pub const MOUSEEVENTF_MOVE: u32 = 0x0001;
/// Win32 `MOUSEEVENTF_LEFTDOWN` flag.
pub const MOUSEEVENTF_LEFTDOWN: u32 = 0x0002;
/// Win32 `MOUSEEVENTF_LEFTUP` flag.
pub const MOUSEEVENTF_LEFTUP: u32 = 0x0004;
/// Win32 `MOUSEEVENTF_RIGHTDOWN` flag.
pub const MOUSEEVENTF_RIGHTDOWN: u32 = 0x0008;
/// Win32 `MOUSEEVENTF_RIGHTUP` flag.
pub const MOUSEEVENTF_RIGHTUP: u32 = 0x0010;
/// Win32 `MOUSEEVENTF_WHEEL` flag (vertical wheel).
pub const MOUSEEVENTF_WHEEL: u32 = 0x0800;
/// Win32 `MOUSEEVENTF_HWHEEL` flag (horizontal wheel).
pub const MOUSEEVENTF_HWHEEL: u32 = 0x1000;
/// Win32 `MOUSEEVENTF_ABSOLUTE` flag.
pub const MOUSEEVENTF_ABSOLUTE: u32 = 0x8000;
/// Win32 `MOUSEEVENTF_VIRTUALDESK` flag.
pub const MOUSEEVENTF_VIRTUALDESK: u32 = 0x4000;

/// Text for a NOTICE record: the three known codes have fixed Chinese texts;
/// any other code falls back to `手机发来通知 {code}`.
#[must_use]
pub fn notice_text(code: u16) -> String {
    match code {
        SCREEN_OFF => NOTICE_TEXT_SCREEN_OFF.to_string(),
        SCREEN_ON => NOTICE_TEXT_SCREEN_ON.to_string(),
        APP_GONE => NOTICE_TEXT_APP_GONE.to_string(),
        other => format!("手机发来通知 {other}"),
    }
}

/// One 9-byte touch record (`<BHHI>` little-endian).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TouchRecord {
    /// Action code: 1 DOWN, 2 MOVE, 3 UP, 4 SCROLL, 5 RCLICK, 6 NOTICE.
    pub action: u8,
    /// Normalised x in 0..=65535; the notice code for NOTICE.
    pub x: u16,
    /// Normalised y in 0..=65535; ignored for NOTICE.
    pub y: u16,
    /// Scroll payload for SCROLL (low 16 bits `dx`, high 16 bits `dy`).
    pub z: u32,
}

impl TouchRecord {
    /// Record length in bytes.
    pub const LEN: usize = TOUCH_RECORD_LEN;

    /// Build a record from its fields.
    #[must_use]
    pub const fn new(action: u8, x: u16, y: u16, z: u32) -> Self {
        Self { action, x, y, z }
    }

    /// Encode as the 9-byte little-endian `<BHHI>` wire record.
    #[must_use]
    pub fn encode(&self) -> [u8; TOUCH_RECORD_LEN] {
        let mut out = [0u8; TOUCH_RECORD_LEN];
        out[0] = self.action;
        out[1..3].copy_from_slice(&self.x.to_le_bytes());
        out[3..5].copy_from_slice(&self.y.to_le_bytes());
        out[5..9].copy_from_slice(&self.z.to_le_bytes());
        out
    }

    /// Decode exactly one 9-byte wire record.
    ///
    /// Any other length (shorter or longer) is rejected with
    /// [`ProtocolError::InvalidInput`], matching Python `struct.Struct.unpack`.
    pub fn decode(bytes: &[u8]) -> ProtocolResult<Self> {
        let raw: [u8; TOUCH_RECORD_LEN] = bytes.try_into().map_err(|_| {
            ProtocolError::InvalidInput(format!(
                "touch record must be {TOUCH_RECORD_LEN} bytes, got {}",
                bytes.len()
            ))
        })?;
        Ok(Self::from_le_bytes(&raw))
    }

    fn from_le_bytes(raw: &[u8; TOUCH_RECORD_LEN]) -> Self {
        Self {
            action: raw[0],
            x: u16::from_le_bytes([raw[1], raw[2]]),
            y: u16::from_le_bytes([raw[3], raw[4]]),
            z: u32::from_le_bytes([raw[5], raw[6], raw[7], raw[8]]),
        }
    }
}

/// Encode fields directly as a 9-byte touch record (`<BHHI>` little-endian).
#[must_use]
pub fn encode_touch_record(action: u8, x: u16, y: u16, z: u32) -> [u8; TOUCH_RECORD_LEN] {
    TouchRecord::new(action, x, y, z).encode()
}

/// Decode one 9-byte touch record.
pub fn decode_touch_record(bytes: &[u8]) -> ProtocolResult<TouchRecord> {
    TouchRecord::decode(bytes)
}

/// Decode a SCROLL record's `z` into signed `(dx, dy)`.
///
/// The low 16 bits are signed `dx`; the high 16 bits are signed `dy`.
#[must_use]
pub fn decode_scroll(z: u32) -> (i16, i16) {
    let dx = (z & 0xFFFF) as u16 as i16;
    let dy = ((z >> 16) & 0xFFFF) as u16 as i16;
    (dx, dy)
}

/// Clamp a scroll component to the signed 16-bit range used on the wire.
#[must_use]
pub fn clamp_scroll_component(value: i32) -> i16 {
    value.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16
}

/// Encode scroll `dx`/`dy` into the `z` field of a SCROLL record.
///
/// Components are clamped to `-32768..=32767` first, then packed as two's
/// complement halves (`dx` low, `dy` high), matching `InputClient.scroll`.
#[must_use]
pub fn encode_scroll(dx: i32, dy: i32) -> u32 {
    let ix = clamp_scroll_component(dx) as u16;
    let iy = clamp_scroll_component(dy) as u16;
    u32::from(ix) | (u32::from(iy) << 16)
}

/// Build a SCROLL record with `x = 0`, `y = 0` and the encoded `dx`/`dy`.
#[must_use]
pub fn scroll_record(dx: i32, dy: i32) -> TouchRecord {
    TouchRecord::new(SCROLL, 0, 0, encode_scroll(dx, dy))
}

/// Clamp a normalised phone coordinate (`0.0..=1.0`) to `0..=65535` ticks.
///
/// Port of `InputClient.clamp(v)`: Java `Math.round(x * 65535.0)` is
/// `floor(x + 0.5)`, with `NaN -> 0`, `+inf -> 65535` and `-inf -> 0`; the
/// result is then clamped to `0..=65535`. Note that Java rounds halves upward
/// while Python `round` rounds to even, so this uses `floor(x + 0.5)`.
#[must_use]
pub fn clamp_ticks(value: f64) -> u16 {
    let scaled = value * f64::from(MAX_COORD);
    if scaled.is_nan() || scaled < -0.5 {
        return 0;
    }
    if scaled >= f64::from(MAX_COORD) {
        return MAX_COORD;
    }
    let rounded = (scaled + 0.5).floor();
    if rounded <= 0.0 {
        0
    } else if rounded >= f64::from(MAX_COORD) {
        MAX_COORD
    } else {
        rounded as u16
    }
}

/// Axis-aligned rectangle in physical pixels (`left`, `top`, `width`, `height`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ScreenRect {
    /// Left edge in desktop coordinates.
    pub left: i32,
    /// Top edge in desktop coordinates.
    pub top: i32,
    /// Width in pixels.
    pub width: i32,
    /// Height in pixels.
    pub height: i32,
}

impl ScreenRect {
    /// Build a rectangle from its pixel bounds.
    #[must_use]
    pub const fn new(left: i32, top: i32, width: i32, height: i32) -> Self {
        Self {
            left,
            top,
            width,
            height,
        }
    }

    /// Pixel span used for x normalisation: `max(width - 1, 1)`.
    #[must_use]
    pub fn span_x(&self) -> i32 {
        (self.width - 1).max(1)
    }

    /// Pixel span used for y normalisation: `max(height - 1, 1)`.
    #[must_use]
    pub fn span_y(&self) -> i32 {
        (self.height - 1).max(1)
    }
}

/// Map normalised ticks onto a target rectangle (host `Injector._screen`):
/// `x = left + nx / 65535.0 * max(width - 1, 1)`, and likewise for `y`.
#[must_use]
pub fn screen_point(rect: &ScreenRect, nx: u16, ny: u16) -> (f64, f64) {
    let x = f64::from(rect.left) + f64::from(nx) / 65535.0 * f64::from(rect.span_x());
    let y = f64::from(rect.top) + f64::from(ny) / 65535.0 * f64::from(rect.span_y());
    (x, y)
}

/// Round like Python `round()` (ties to even), as used by host `int(round(...))`.
fn python_round(value: f64) -> f64 {
    if !value.is_finite() {
        return value;
    }
    let floor = value.floor();
    let diff = value - floor;
    if diff > 0.5 || (diff == 0.5 && (floor / 2.0).fract() != 0.0) {
        floor + 1.0
    } else {
        floor
    }
}

fn clamp_abs_tick(value: f64) -> u16 {
    if value.is_nan() || value <= 0.0 {
        0
    } else if value >= f64::from(MAX_COORD) {
        MAX_COORD
    } else {
        value as u16
    }
}

/// Map a screen-space point onto the whole desktop's 0..=65535 SendInput grid
/// (host `Injector._move_to`):
/// `ax = round((x - desktop.left) * 65535.0 / max(desktop.width - 1, 1))`, then
/// clamped to `0..=65535`; likewise for `ay`.
#[must_use]
pub fn abs_coords(desktop: &ScreenRect, screen_x: f64, screen_y: f64) -> (u16, u16) {
    let span_x = f64::from(desktop.span_x());
    let span_y = f64::from(desktop.span_y());
    let ax = python_round((screen_x - f64::from(desktop.left)) * 65535.0 / span_x);
    let ay = python_round((screen_y - f64::from(desktop.top)) * 65535.0 / span_y);
    (clamp_abs_tick(ax), clamp_abs_tick(ay))
}

/// Complete host mapping: target rectangle ticks -> desktop absolute ticks.
#[must_use]
pub fn touch_to_abs(rect: &ScreenRect, desktop: &ScreenRect, nx: u16, ny: u16) -> (u16, u16) {
    let (x, y) = screen_point(rect, nx, ny);
    abs_coords(desktop, x, y)
}

/// Direction of one wheel step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WheelKind {
    /// Vertical wheel (`MOUSEEVENTF_WHEEL`), fed by `dy`.
    Vertical,
    /// Horizontal wheel (`MOUSEEVENTF_HWHEEL`), fed by `dx`.
    Horizontal,
}

/// One wheel notch emitted by [`ScrollInjector`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WheelStep {
    /// Wheel axis.
    pub kind: WheelKind,
    /// Signed `mouseData` value: `+WHEEL_DELTA` or `-WHEEL_DELTA`.
    pub data: i32,
}

impl WheelStep {
    /// The raw 32-bit `mouseData` value passed to `SendInput`.
    #[must_use]
    pub fn data_u32(&self) -> u32 {
        self.data as u32
    }
}

/// Result of one [`ScrollInjector::scroll_at`] call.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ScrollResult {
    /// Wheel steps to inject, in order (vertical notches first, then horizontal).
    pub steps: Vec<WheelStep>,
    /// Whether a stuck left button was released before the scroll was applied.
    pub released: bool,
}

/// Host-side wheel translation, ported from `host/touch.py` `Injector.scroll`.
///
/// Scroll inputs (`dx`, `dy` from a SCROLL record) accumulate per axis. Each
/// time an accumulator reaches `±SCROLL_ACCUM_THRESHOLD` (40 units) one notch
/// of `±WHEEL_DELTA` (120) is emitted and 40 units are subtracted, so
/// remainders carry across calls. A scroll while the left button is held for
/// less than [`STUCK_AFTER_S`] is a drag and is ignored; a button held longer
/// is treated as stuck and released before scrolling.
#[derive(Debug, Clone, Default)]
pub struct ScrollInjector {
    down: bool,
    down_at_s: f64,
    wheel: f64,
    hwheel: f64,
}

impl ScrollInjector {
    /// Create an injector with the left button up and zero accumulators.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Record a left button press at `now_s` (host `Injector.down`).
    pub fn press(&mut self, now_s: f64) {
        self.down = true;
        self.down_at_s = now_s;
    }

    /// Refresh the held timestamp on movement while pressed (`Injector.move`).
    pub fn on_move(&mut self, now_s: f64) {
        if self.down {
            self.down_at_s = now_s;
        }
    }

    /// Record a left button release and clear accumulators (`Injector.up`).
    pub fn lift(&mut self) {
        self.down = false;
        self.wheel = 0.0;
        self.hwheel = 0.0;
    }

    /// Release any held button and clear accumulators (`Injector.release`).
    ///
    /// Returns `true` if a button was actually held (a left-up must be sent).
    pub fn release_hold(&mut self) -> bool {
        let was_down = self.down;
        self.down = false;
        self.wheel = 0.0;
        self.hwheel = 0.0;
        was_down
    }

    /// Whether the left button is currently held.
    #[must_use]
    pub fn is_down(&self) -> bool {
        self.down
    }

    /// Seconds the left button has been held at `now_s`, or 0 when it is up.
    #[must_use]
    pub fn held_for(&self, now_s: f64) -> f64 {
        if self.down {
            now_s - self.down_at_s
        } else {
            0.0
        }
    }

    /// Remaining vertical accumulator (`_wheel` in the host).
    #[must_use]
    pub fn wheel_left(&self) -> f64 {
        self.wheel
    }

    /// Remaining horizontal accumulator (`_hwheel` in the host).
    #[must_use]
    pub fn hwheel_left(&self) -> f64 {
        self.hwheel
    }

    /// Accumulate a scroll without any held-button timing check.
    ///
    /// Equivalent to `scroll_at(dx, dy, 0.0)` for an injector whose button is
    /// up, which is what the golden `injector_scroll_vectors` cover.
    pub fn scroll(&mut self, dx: i32, dy: i32) -> Vec<WheelStep> {
        self.scroll_at(dx, dy, 0.0).steps
    }

    /// Accumulate `dx`/`dy` at time `now_s`, applying the drag/stuck rules.
    pub fn scroll_at(&mut self, dx: i32, dy: i32, now_s: f64) -> ScrollResult {
        let held = self.held_for(now_s);
        if held > 0.0 && held < STUCK_AFTER_S {
            return ScrollResult::default();
        }
        let mut released = false;
        if held != 0.0 {
            released = self.release_hold();
        }
        self.wheel += f64::from(dy);
        self.hwheel += f64::from(dx);
        let mut steps = Vec::new();
        while self.wheel.abs() >= SCROLL_ACCUM_THRESHOLD {
            let step = if self.wheel > 0.0 {
                WHEEL_DELTA
            } else {
                -WHEEL_DELTA
            };
            steps.push(WheelStep {
                kind: WheelKind::Vertical,
                data: step,
            });
            self.wheel -= if step > 0 {
                SCROLL_ACCUM_THRESHOLD
            } else {
                -SCROLL_ACCUM_THRESHOLD
            };
        }
        while self.hwheel.abs() >= SCROLL_ACCUM_THRESHOLD {
            let step = if self.hwheel > 0.0 {
                WHEEL_DELTA
            } else {
                -WHEEL_DELTA
            };
            steps.push(WheelStep {
                kind: WheelKind::Horizontal,
                data: step,
            });
            self.hwheel -= if step > 0 {
                SCROLL_ACCUM_THRESHOLD
            } else {
                -SCROLL_ACCUM_THRESHOLD
            };
        }
        ScrollResult { steps, released }
    }
}

/// Receiver of the host's mouse actions during a touch stream.
///
/// The production implementation is the Win32 injector from `host/touch.py`;
/// tests and vector checks use a recording sink.
pub trait TouchSink {
    /// Move to `(x, y)` and press the left button.
    fn down(&mut self, x: u16, y: u16);
    /// Move to `(x, y)`.
    fn move_to(&mut self, x: u16, y: u16);
    /// Move to `(x, y)` and release the left button.
    fn up(&mut self, x: u16, y: u16);
    /// Move to `(x, y)` and perform a right click.
    fn right_click(&mut self, x: u16, y: u16);
    /// Apply scroll units decoded from a SCROLL record.
    fn scroll(&mut self, dx: i16, dy: i16);
    /// Release any held left button; returns whether one was held.
    fn release(&mut self, why: &str) -> bool;
}

/// Counters matching `TouchServer.stats` in `host/touch.py`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TouchStats {
    /// Records passed to `_apply` (including unknown actions).
    pub events: u64,
    /// Touch connections accepted (used by the host TCP server, not the reader).
    pub clients: u64,
    /// NOTICE records processed.
    pub notices: u64,
    /// Records unpacked from the stream.
    pub received: u64,
    /// Consecutive MOVE records collapsed into a newer one.
    pub merged: u64,
    /// Double clicks snapped to the previous click position.
    pub double: u64,
}

/// Input chunk kinds of the host `_read` loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamChunk<'a> {
    /// Bytes returned by `recv(RECV_SIZE)`.
    Data(&'a [u8]),
    /// `socket.timeout`: keep reading.
    Timeout,
    /// Clean EOF (`recv` returned empty): stop reading.
    Eof,
    /// `OSError`: stop reading.
    Error,
}

/// Callback invoked for every NOTICE record with `(code, text)`.
///
/// A panic inside the callback is caught and ignored, mirroring the host's
/// `try/except Exception` around `on_notice`.
pub type NoticeHook = Box<dyn FnMut(u16, &str)>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum PressState {
    #[default]
    Idle,
    Clean,
    Moved,
}

#[derive(Debug, Clone, Copy)]
struct ClickRecord {
    at_ms: u64,
    x: u16,
    y: u16,
}

/// Host touch stream processor: port of `TouchServer` (`host/touch.py`) without
/// sockets or Windows injection.
///
/// Feed it received bytes with [`TouchProcessor::feed`] (or simulate the host
/// `_read` loop with [`TouchProcessor::process_stream_chunks`]), and call
/// [`TouchProcessor::disconnect`] when the connection ends. It reassembles
/// 9-byte records, collapses runs of MOVE per batch, keeps double-click
/// pairing state, logs notices/disconnects and updates [`TouchStats`].
pub struct TouchProcessor {
    stats: TouchStats,
    buf: Vec<u8>,
    logs: Vec<String>,
    notices: Vec<(u16, String)>,
    double_click_ms: u64,
    last_click: Option<ClickRecord>,
    press: PressState,
    snap: Option<(u16, u16)>,
    notice_hook: Option<NoticeHook>,
}

impl TouchProcessor {
    /// Create a processor with the 0.5 s fallback double-click window.
    #[must_use]
    pub fn new() -> Self {
        let fallback_ms = (DOUBLE_CLICK_FALLBACK_S * 1000.0) as u64;
        Self::with_double_click_ms(fallback_ms)
    }

    /// Create a processor with an explicit double-click time window in ms.
    #[must_use]
    pub fn with_double_click_ms(double_click_ms: u64) -> Self {
        Self {
            stats: TouchStats::default(),
            buf: Vec::new(),
            logs: Vec::new(),
            notices: Vec::new(),
            double_click_ms,
            last_click: None,
            press: PressState::Idle,
            snap: None,
            notice_hook: None,
        }
    }

    /// Install the notice callback (panics inside it are swallowed).
    pub fn set_notice_hook(&mut self, hook: NoticeHook) {
        self.notice_hook = Some(hook);
    }

    /// Current counters.
    #[must_use]
    pub fn stats(&self) -> TouchStats {
        self.stats
    }

    /// Log lines produced so far (notice texts and the disconnect line).
    #[must_use]
    pub fn logs(&self) -> &[String] {
        &self.logs
    }

    /// Notices received so far as `(code, text)`.
    #[must_use]
    pub fn notices(&self) -> &[(u16, String)] {
        &self.notices
    }

    /// Buffered bytes that do not yet form a complete record.
    #[must_use]
    pub fn leftover(&self) -> &[u8] {
        &self.buf
    }

    /// Account for a newly accepted touch connection (`stats.clients += 1`).
    pub fn on_client_connected(&mut self) {
        self.stats.clients += 1;
    }

    /// Append `chunk` to the reassembly buffer and apply all complete records.
    pub fn feed(&mut self, chunk: &[u8], now_ms: u64, sink: &mut dyn TouchSink) {
        self.buf.extend_from_slice(chunk);
        let mut records = Vec::new();
        while self.buf.len() >= TOUCH_RECORD_LEN {
            let raw: [u8; TOUCH_RECORD_LEN] = self.buf[..TOUCH_RECORD_LEN]
                .try_into()
                .unwrap_or([0u8; TOUCH_RECORD_LEN]);
            records.push(TouchRecord::from_le_bytes(&raw));
            self.buf.drain(..TOUCH_RECORD_LEN);
        }
        if !records.is_empty() {
            self.apply_batch(&records, now_ms, sink);
        }
    }

    /// Apply one decoded batch, collapsing each consecutive run of MOVE records
    /// to its newest record.
    pub fn apply_batch(&mut self, recs: &[TouchRecord], now_ms: u64, sink: &mut dyn TouchSink) {
        self.stats.received += recs.len() as u64;
        let mut keep: Vec<TouchRecord> = Vec::with_capacity(recs.len());
        for rec in recs {
            if rec.action == MOVE && matches!(keep.last(), Some(last) if last.action == MOVE) {
                if let Some(last) = keep.last_mut() {
                    *last = *rec;
                }
                continue;
            }
            keep.push(*rec);
        }
        self.stats.merged += (recs.len() - keep.len()) as u64;
        for rec in &keep {
            self.apply_record(*rec, now_ms, sink);
        }
    }

    /// Apply one record: update counters, run gesture/double-click state and
    /// call the sink. Unknown action codes only increment `stats.events`.
    pub fn apply_record(&mut self, rec: TouchRecord, now_ms: u64, sink: &mut dyn TouchSink) {
        self.stats.events += 1;
        match rec.action {
            DOWN => self.on_down(rec.x, rec.y, now_ms, sink),
            MOVE => self.on_move(rec.x, rec.y, sink),
            UP => self.on_up(rec.x, rec.y, now_ms, sink),
            RCLICK => {
                self.forget_click();
                sink.right_click(rec.x, rec.y);
            }
            NOTICE => {
                self.forget_click();
                self.on_notice(rec.x);
            }
            SCROLL => {
                self.forget_click();
                let (dx, dy) = decode_scroll(rec.z);
                sink.scroll(dx, dy);
            }
            _ => {}
        }
    }

    /// Run the host `_read` loop over scripted chunks, then disconnect.
    ///
    /// `Timeout` chunks are ignored, `Eof`/`Error` end the read loop, and
    /// [`TouchProcessor::disconnect`] runs afterwards in all cases (the host
    /// `finally` block).
    pub fn process_stream_chunks(
        &mut self,
        chunks: &[StreamChunk<'_>],
        now_ms: u64,
        sink: &mut dyn TouchSink,
    ) {
        for chunk in chunks {
            match *chunk {
                StreamChunk::Data(bytes) => self.feed(bytes, now_ms, sink),
                StreamChunk::Timeout => {}
                StreamChunk::Eof | StreamChunk::Error => break,
            }
        }
        self.disconnect(sink);
    }

    /// Forget any pending click pairing and clear the press state, then call
    /// `sink.release(why)` (`TouchServer.release`).
    pub fn release(&mut self, why: &str, sink: &mut dyn TouchSink) -> bool {
        self.forget_click();
        self.press = PressState::Idle;
        sink.release(why)
    }

    /// End the touch connection: release a held button with
    /// [`DISCONNECT_RELEASE_REASON`], then log [`TOUCH_DISCONNECTED_LOG`].
    pub fn disconnect(&mut self, sink: &mut dyn TouchSink) {
        let _ = self.release(DISCONNECT_RELEASE_REASON, sink);
        self.logs.push(TOUCH_DISCONNECTED_LOG.to_string());
    }

    fn forget_click(&mut self) {
        self.last_click = None;
        self.snap = None;
    }

    fn on_down(&mut self, x: u16, y: u16, now_ms: u64, sink: &mut dyn TouchSink) {
        self.press = PressState::Clean;
        self.snap = None;
        if let Some(prev) = self.last_click {
            let dt = now_ms.saturating_sub(prev.at_ms);
            let close = (f64::from(prev.x) - f64::from(x)).abs() <= CLICK_SLOP_TICKS
                && (f64::from(prev.y) - f64::from(y)).abs() <= CLICK_SLOP_TICKS;
            if dt <= self.double_click_ms && close {
                self.snap = Some((prev.x, prev.y));
            }
        }
        let (px, py) = self.snap.unwrap_or((x, y));
        sink.down(px, py);
    }

    fn on_move(&mut self, x: u16, y: u16, sink: &mut dyn TouchSink) {
        if self.press != PressState::Idle {
            self.press = PressState::Moved;
            self.snap = None;
        }
        self.last_click = None;
        sink.move_to(x, y);
    }

    fn on_up(&mut self, mut x: u16, mut y: u16, now_ms: u64, sink: &mut dyn TouchSink) {
        if let Some((sx, sy)) = self.snap {
            x = sx;
            y = sy;
            self.stats.double += 1;
        }
        if self.press == PressState::Clean {
            self.last_click = Some(ClickRecord {
                at_ms: now_ms,
                x,
                y,
            });
        } else {
            self.last_click = None;
        }
        self.press = PressState::Idle;
        self.snap = None;
        sink.up(x, y);
    }

    fn on_notice(&mut self, code: u16) {
        self.stats.notices += 1;
        let text = notice_text(code);
        self.logs.push(text.clone());
        self.notices.push((code, text.clone()));
        if let Some(hook) = self.notice_hook.as_mut() {
            let result =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| hook(code, &text)));
            let _ = result;
        }
    }
}

impl Default for TouchProcessor {
    fn default() -> Self {
        Self::new()
    }
}

/// Phone-side `InputQueue` state machine (`android/.../InputQueue.java`).
///
/// Positions (MOVE) never take a queue slot: they collapse into a single
/// pending move that remembers where in the event order it belongs, while
/// events (DOWN, UP, SCROLL, RCLICK, NOTICE) are queued in order. When the
/// event queue is full (`MAX_EVENTS` = 256) the whole backlog is dropped and
/// one repair UP at the last coordinates is owed to the host before the next
/// gesture. `drain` emits due records as one batch: optionally the repair UP,
/// the queued events with the pending MOVE written at its sequence position,
/// and finally the MOVE alone if due (16 ms pacing) or riding along with a
/// batch.
#[derive(Debug, Clone, Default)]
pub struct InputQueue {
    events: VecDeque<TouchRecord>,
    move_rec: Option<TouchRecord>,
    move_seq: i64,
    seq_in: i64,
    seq_out: i64,
    last_x: u16,
    last_y: u16,
    last_move_at: i64,
    pressed: bool,
    release_wanted: bool,
    dropped: u64,
    merged: u64,
}

impl InputQueue {
    /// Create an empty queue with zero counters.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Enqueue one record (phone UI thread).
    pub fn add(&mut self, action: u8, x: u16, y: u16, z: u32) {
        self.last_x = x;
        self.last_y = y;
        let rec = TouchRecord::new(action, x, y, z);
        if action == MOVE {
            if self.move_rec.is_some() {
                self.merged += 1;
            }
            self.move_rec = Some(rec);
            self.move_seq = self.seq_in;
            return;
        }
        if self.events.len() >= MAX_EVENTS {
            self.dropped += self.events.len() as u64;
            self.events.clear();
            self.release_wanted = true;
            self.pressed = false;
        }
        self.events.push_back(rec);
        self.seq_in += 1;
        if action == DOWN {
            self.pressed = true;
        } else if action == UP {
            self.pressed = false;
        }
    }

    /// Records currently held (queued events + pending move + pending release).
    #[must_use]
    pub fn size(&self) -> usize {
        self.events.len() + usize::from(self.move_rec.is_some()) + usize::from(self.release_wanted)
    }

    /// Whether the queue has nothing to send.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.events.is_empty() && self.move_rec.is_none() && !self.release_wanted
    }

    /// Whether the host may still believe a finger is down.
    #[must_use]
    pub fn pressed(&self) -> bool {
        self.pressed
    }

    /// Whether a repair UP (`release_pending`) is owed before the next gesture.
    #[must_use]
    pub fn release_pending(&self) -> bool {
        self.release_wanted
    }

    /// Events dropped by overflows since the queue was created.
    #[must_use]
    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    /// Positions overwritten before they could be sent.
    #[must_use]
    pub fn merged(&self) -> u64 {
        self.merged
    }

    /// Read and reset the overflow drop counter (`InputQueue.takeDropped`).
    pub fn take_dropped(&mut self) -> u64 {
        std::mem::take(&mut self.dropped)
    }

    /// Read and reset the merged-move counter (`InputQueue.takeMergedMoves`).
    pub fn take_merged_moves(&mut self) -> u64 {
        std::mem::take(&mut self.merged)
    }

    /// Milliseconds the phone worker may sleep before anything is due
    /// (`InputQueue.waitMs`).
    #[must_use]
    pub fn wait_ms(&self, now: i64, move_interval_ms: i64) -> i64 {
        if self.release_wanted || !self.events.is_empty() {
            return 0;
        }
        if self.move_rec.is_none() {
            return 400;
        }
        let left = move_interval_ms - (now - self.last_move_at);
        if left < 1 {
            1
        } else {
            left
        }
    }

    /// Take everything that is due as one ordered batch (`InputQueue.drain`).
    ///
    /// Returns `None` when neither events, the repair UP, nor a due MOVE is
    /// waiting.
    pub fn drain(&mut self, now: i64, move_interval_ms: i64) -> Option<Vec<TouchRecord>> {
        let move_due = self.move_rec.is_some() && now - self.last_move_at >= move_interval_ms;
        if self.events.is_empty() && !move_due && !self.release_wanted {
            return None;
        }
        let mut out = Vec::new();
        if self.release_wanted {
            out.push(TouchRecord::new(UP, self.last_x, self.last_y, 0));
            self.release_wanted = false;
            self.pressed = false;
        }
        while let Some(rec) = self.events.pop_front() {
            if self.move_rec.is_some() && self.move_seq <= self.seq_out {
                if let Some(m) = self.move_rec.take() {
                    out.push(m);
                    self.last_move_at = now;
                }
            }
            out.push(rec);
            self.seq_out += 1;
        }
        if self.move_rec.is_some() && (move_due || !out.is_empty()) {
            if let Some(m) = self.move_rec.take() {
                out.push(m);
                self.last_move_at = now;
            }
        }
        if out.is_empty() {
            None
        } else {
            Some(out)
        }
    }

    /// Drop everything without telling the host (`InputQueue.clear`).
    pub fn clear(&mut self) {
        self.events.clear();
        self.move_rec = None;
        self.release_wanted = false;
        self.pressed = false;
    }
}
