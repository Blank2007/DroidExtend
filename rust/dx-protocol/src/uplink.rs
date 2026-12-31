//! Uplink line parsing and reader state for the phone-to-host control channel.
//!
//! The phone sends newline-terminated ASCII/UTF-8 lines over the same TCP
//! connection as the video stream: `DXH1 <hz>` (panel refresh rate, repeated
//! after the handshake too), `DXU1 <recv_fps> <shown_fps> <kbps> <latency_ms>`
//! (statistics), `DXL1 <text>` (log text), `DXP1 <0|1>` (screen orientation)
//! and `DXK1...` (keyframe request). The rules below port the old
//! `host/server.py` implementation (`_read_hello`, `_parse_hello`,
//! `_read_uplink`, `_handle_uplink_line`).
//!
//! Python's `OverflowError` (`int(float("inf"))`, `int(float("1e309"))`) is
//! represented explicitly instead of panicking: the `*_line` parse helpers
//! return `Overflow`, and [`UplinkState::handle_line`] / [`UplinkReader::feed`]
//! treat it as an ignored line (the old server lost its uplink thread there).

use std::time::Duration;

use crate::{
    EVENT_MAGIC, HELLO_LATE_MS, HELLO_MAGIC, KEYFRAME_MAGIC, PORTRAIT_MAGIC, UPLINK_LINE_MAX,
    UPLINK_MAGIC, UPLINK_POLL_MS,
};

/// Maximum number of Unicode scalar values kept from a `DXL1` text (`text[:200]`).
pub const EVENT_LOG_MAX_CHARS: usize = 200;

/// Prefix the server prepends to an accepted `DXL1` text when logging it.
pub const PHONE_LOG_PREFIX: &str = "手机: ";

/// Parsed `DXU1` statistics values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UplinkStats {
    /// Frames per second the phone received.
    pub recv_fps: i64,
    /// Frames per second the phone actually displayed.
    pub shown_fps: i64,
    /// Bitrate reported by the phone, in kbps.
    pub kbps: i64,
    /// Latency reported by the phone, in milliseconds.
    pub latency_ms: i64,
}

/// Result of parsing a `DXH1` hello line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelloParse {
    /// Malformed line, out-of-range value (`1..=1000` is valid), or NaN.
    Invalid,
    /// A valid panel refresh rate.
    Hz(u32),
    /// `int(float(...))` would raise Python's `OverflowError` (`inf`/`-inf`/`1e309`).
    Overflow,
}

/// Detailed result of parsing a `DXU1` statistics line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatsParse {
    /// A valid statistics line.
    Stats(UplinkStats),
    /// Malformed field, NaN, missing fields, negative value, or i64 range overflow.
    Invalid,
    /// `int(float(...))` would raise Python's `OverflowError` (`inf`/`-inf`).
    Overflow,
}

/// Result of parsing a `DXP1` orientation line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortraitParse {
    /// A valid orientation value (`true` = portrait/upright).
    Upright(bool),
    /// Malformed field or NaN (old code returns without changing state).
    Invalid,
    /// `int(float(...))` would raise Python's `OverflowError` (`inf`/`-inf`).
    Overflow,
}

/// An effect produced by one uplink line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UplinkEvent {
    /// Valid `DXU1`; `state.stats` and `state.stats_at_ms` were updated.
    Stats(UplinkStats),
    /// Accepted non-empty `DXL1` text (already stripped and truncated to 200 chars).
    Log(String),
    /// `DXP1` whose orientation differs from the previous known value (`true` = 竖屏).
    Portrait(bool),
    /// Line starting with `DXK1` (prefix match); `state.keyframe_requests` was incremented.
    KeyframeRequest,
    /// Valid `DXH1` received while `state.client_hz == 0`; `state.client_hz` was updated.
    PanelHzLate(u32),
    /// Empty, unknown, malformed, overflow, or no-op line.
    Ignored,
}

/// State tracked from the phone's uplink lines.
#[derive(Debug, Clone, Default)]
pub struct UplinkState {
    /// Phone panel refresh rate; `0` means unknown.
    pub client_hz: u32,
    /// Last reported orientation; `None` means unknown, `true` = portrait/upright.
    pub client_portrait: Option<bool>,
    /// Number of accepted `DXK1` requests.
    pub keyframe_requests: u64,
    /// Most recent valid `DXU1` statistics.
    pub stats: Option<UplinkStats>,
    /// Monotonic `now_ms` of the most recent valid `DXU1`.
    pub stats_at_ms: Option<u64>,
    /// Accepted `DXL1` texts (stripped, truncated to 200 chars, without `手机: ` prefix).
    pub logs: Vec<String>,
}

impl UplinkState {
    /// Creates an empty state (unknown refresh rate and orientation).
    pub fn new() -> Self {
        Self::default()
    }

    /// Applies one already-stripped uplink line (without the terminating LF).
    ///
    /// Dispatch order matches the old server: `DXU1` -> `DXL1` -> `DXP1` ->
    /// `DXK1` -> `DXH1`. `now_ms` is stored as `stats_at_ms` for valid `DXU1`.
    pub fn handle_line(&mut self, line: &str, now_ms: u64) -> UplinkEvent {
        if line.is_empty() {
            return UplinkEvent::Ignored;
        }
        if line.starts_with(UPLINK_MAGIC) {
            return match parse_stats_line_detailed(line) {
                StatsParse::Stats(stats) => {
                    self.stats = Some(stats);
                    self.stats_at_ms = Some(now_ms);
                    UplinkEvent::Stats(stats)
                }
                StatsParse::Invalid | StatsParse::Overflow => UplinkEvent::Ignored,
            };
        }
        if let Some(rest) = line.strip_prefix(EVENT_MAGIC) {
            let text = trim_ascii_str(rest);
            if text.is_empty() {
                return UplinkEvent::Ignored;
            }
            let text: String = text.chars().take(EVENT_LOG_MAX_CHARS).collect();
            self.logs.push(text.clone());
            return UplinkEvent::Log(text);
        }
        if line.starts_with(PORTRAIT_MAGIC) {
            return match parse_portrait_line(line) {
                PortraitParse::Upright(upright) => {
                    if self.client_portrait == Some(upright) {
                        UplinkEvent::Ignored
                    } else {
                        self.client_portrait = Some(upright);
                        UplinkEvent::Portrait(upright)
                    }
                }
                PortraitParse::Invalid | PortraitParse::Overflow => UplinkEvent::Ignored,
            };
        }
        if line.starts_with(KEYFRAME_MAGIC) {
            self.keyframe_requests = self.keyframe_requests.saturating_add(1);
            return UplinkEvent::KeyframeRequest;
        }
        if line.starts_with(HELLO_MAGIC) {
            if self.client_hz > 0 {
                return UplinkEvent::Ignored;
            }
            if let HelloParse::Hz(hz) = parse_hello_bytes(line.as_bytes()) {
                self.client_hz = hz;
                return UplinkEvent::PanelHzLate(hz);
            }
        }
        UplinkEvent::Ignored
    }
}

/// Result of parsing a `DXH1` hello line (or raw hello buffer) with Python semantics.
pub fn parse_hello_line(line: &str) -> HelloParse {
    parse_hello_bytes(line.as_bytes())
}

/// Parses the first line of a raw hello buffer (`_parse_hello`).
///
/// Splits at the first LF, trims ASCII whitespace, requires the case-sensitive
/// `DXH1` prefix, then evaluates `int(float(rest or 0))`: finite values whose
/// truncated integer lies in `1..=1000` yield [`HelloParse::Hz`]; NaN and
/// malformed values yield [`HelloParse::Invalid`]; infinite values yield
/// [`HelloParse::Overflow`].
pub fn parse_hello_bytes(buf: &[u8]) -> HelloParse {
    parse_hello_with_magic(buf, HELLO_MAGIC.as_bytes())
}

/// Parses the first line of a v2 wireless hello buffer (`DXH2 <hz>`).
/// The refresh-rate rules are identical to [`parse_hello_bytes`].
pub fn parse_hello_v2_bytes(buf: &[u8]) -> HelloParse {
    parse_hello_with_magic(buf, crate::secure::HELLO_V2_MAGIC.as_bytes())
}

fn parse_hello_with_magic(buf: &[u8], magic: &[u8]) -> HelloParse {
    let first_line = match buf.iter().position(|&byte| byte == b'\n') {
        Some(position) => &buf[..position],
        None => buf,
    };
    let line = trim_ascii_bytes(first_line);
    if !line.starts_with(magic) {
        return HelloParse::Invalid;
    }
    let rest = trim_ascii_bytes(&line[magic.len()..]);
    let rest = if rest.is_empty() {
        b"0".as_slice()
    } else {
        rest
    };
    match parse_py_float(rest) {
        FloatParse::Invalid => HelloParse::Invalid,
        FloatParse::Value(value) => {
            if value.is_nan() {
                HelloParse::Invalid
            } else if value.is_infinite() {
                HelloParse::Overflow
            } else if (1.0..1001.0).contains(&value) {
                HelloParse::Hz(value as u32)
            } else {
                HelloParse::Invalid
            }
        }
    }
}

/// Parses a `DXP1` orientation line (`DXP1 <0|1>`).
///
/// Mirrors `int(float(rest or 0)) != 0`: `-1`, `1.9` and huge finite values are
/// upright; `-0.5`, `0` and an empty tail are landscape; `abc`/NaN are invalid;
/// `inf`/`-inf` report [`PortraitParse::Overflow`].
pub fn parse_portrait_line(line: &str) -> PortraitParse {
    if !line.starts_with(PORTRAIT_MAGIC) {
        return PortraitParse::Invalid;
    }
    let rest = trim_ascii_str(&line[PORTRAIT_MAGIC.len()..]);
    let rest = if rest.is_empty() { "0" } else { rest };
    match parse_py_float(rest.as_bytes()) {
        FloatParse::Invalid => PortraitParse::Invalid,
        FloatParse::Value(value) => {
            if value.is_nan() {
                PortraitParse::Invalid
            } else if value.is_infinite() {
                PortraitParse::Overflow
            } else {
                PortraitParse::Upright(value.trunc() != 0.0)
            }
        }
    }
}

/// Parses a `DXU1` statistics line and returns `None` for anything invalid.
pub fn parse_stats_line(line: &str) -> Option<UplinkStats> {
    match parse_stats_line_detailed(line) {
        StatsParse::Stats(stats) => Some(stats),
        StatsParse::Invalid | StatsParse::Overflow => None,
    }
}

/// Parses a `DXU1` statistics line, requiring the case-sensitive `DXU1` prefix.
pub fn parse_stats_line_detailed(line: &str) -> StatsParse {
    if line.starts_with(UPLINK_MAGIC) {
        parse_stats_raw(line)
    } else {
        StatsParse::Invalid
    }
}

/// Low-level statistics parser matching the old `_parse_stats`: it ignores the
/// first 4 bytes without checking the magic prefix (dispatch checks `DXU1`
/// separately via [`parse_stats_line`]).
///
/// Takes the first four whitespace-separated fields after those 4 bytes and
/// applies Python `int(float(token))` (truncation toward zero) to each. Extra
/// fields are ignored. Negative results, NaN, malformed tokens or values
/// outside `i64` yield [`StatsParse::Invalid`]; `inf`/`-inf` yield
/// [`StatsParse::Overflow`].
pub fn parse_stats_raw(line: &str) -> StatsParse {
    let bytes = line.as_bytes();
    let body = bytes.get(4..).unwrap_or(&[]);
    let mut tokens = ascii_words(body);
    let mut values = [0_i64; 4];
    for slot in &mut values {
        let Some(token) = tokens.next() else {
            return StatsParse::Invalid;
        };
        match parse_py_float(token) {
            FloatParse::Invalid => return StatsParse::Invalid,
            FloatParse::Value(value) => {
                if value.is_nan() {
                    return StatsParse::Invalid;
                }
                if value.is_infinite() {
                    return StatsParse::Overflow;
                }
                let truncated = value.trunc();
                if !(-I64_LIMIT..I64_LIMIT).contains(&truncated) {
                    return StatsParse::Invalid;
                }
                *slot = truncated as i64;
            }
        }
    }
    if values.iter().any(|&value| value < 0) {
        return StatsParse::Invalid;
    }
    StatsParse::Stats(UplinkStats {
        recv_fps: values[0],
        shown_fps: values[1],
        kbps: values[2],
        latency_ms: values[3],
    })
}

/// Outcome of scanning the bytes received so far for the initial hello line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HelloScan {
    /// More bytes are needed; the next socket read should request this many bytes.
    NeedMore(usize),
    /// A newline arrived or `max_len` bytes were reached; the first line was parsed.
    Complete {
        /// Parsed hello result.
        parsed: HelloParse,
        /// All bytes received so far (kept as leftover for the uplink reader).
        buf: Vec<u8>,
    },
}

/// Pure step of the old `_read_hello` loop over the bytes received so far.
///
/// While `buf` contains no LF and is shorter than `max_len` (callers pass
/// `HELLO_MAX`), returns [`HelloScan::NeedMore`] with `max_len - buf.len()`,
/// the size the next `recv` should ask for. Otherwise returns
/// [`HelloScan::Complete`] with the parsed hello and the full buffer; the
/// caller keeps the whole buffer as the uplink leftover.
pub fn scan_hello(buf: &[u8], max_len: usize) -> HelloScan {
    if buf.len() >= max_len || buf.contains(&b'\n') {
        HelloScan::Complete {
            parsed: parse_hello_bytes(buf),
            buf: buf.to_vec(),
        }
    } else {
        HelloScan::NeedMore(max_len.saturating_sub(buf.len()))
    }
}

/// Stateful uplink reader used by the server's uplink thread.
///
/// It splits incoming bytes on LF, strips ASCII whitespace from each line and
/// feeds it to [`UplinkState::handle_line`]. An unfinished line stays buffered;
/// a leftover buffer longer than [`UPLINK_LINE_MAX`] is cleared (matching old
/// `_read_uplink`). Like the old code, buffered leftover bytes are only
/// processed when a non-empty chunk arrives, and an empty chunk (EOF) processes
/// nothing.
#[derive(Debug, Clone)]
pub struct UplinkReader {
    state: UplinkState,
    need_hello: bool,
    buf: Vec<u8>,
}

impl UplinkReader {
    /// Creates a reader with the known panel rate (`0` = unknown).
    ///
    /// `need_hello` is `true` when `initial_hz == 0`, so the first read uses the
    /// late-hello timeout (3 s) instead of the 0.5 s uplink poll.
    pub fn new(initial_hz: u32) -> Self {
        Self::with_leftover(initial_hz, &[])
    }

    /// Creates a reader seeded with the leftover bytes from the hello read.
    pub fn with_leftover(initial_hz: u32, leftover: &[u8]) -> Self {
        let mut state = UplinkState::new();
        state.client_hz = initial_hz;
        let mut buf = Vec::with_capacity(leftover.len());
        buf.extend_from_slice(leftover);
        Self {
            state,
            need_hello: initial_hz == 0,
            buf,
        }
    }

    /// Creates a reader from a complete state snapshot (used by tests and for
    /// exotic server setups).
    pub fn from_state(state: UplinkState, need_hello: bool, leftover: &[u8]) -> Self {
        let mut buf = Vec::with_capacity(leftover.len());
        buf.extend_from_slice(leftover);
        Self {
            state,
            need_hello,
            buf,
        }
    }

    /// Socket read timeout for the next read.
    ///
    /// [`Duration::from_millis`] of `HELLO_LATE_MS` while waiting for a late
    /// hello, otherwise `UPLINK_POLL_MS`.
    pub fn read_timeout(&self) -> Duration {
        Duration::from_millis(if self.need_hello {
            HELLO_LATE_MS
        } else {
            UPLINK_POLL_MS
        })
    }

    /// Records a socket read timeout: ends the late-hello window (`need_hello = false`).
    pub fn on_timeout(&mut self) {
        self.need_hello = false;
    }

    /// Whether the reader is still inside the initial late-hello window.
    pub fn need_hello(&self) -> bool {
        self.need_hello
    }

    /// Feeds bytes returned by one successful socket read.
    ///
    /// Returns one [`UplinkEvent`] per complete line, in order (including
    /// [`UplinkEvent::Ignored`]). `now_ms` is passed to
    /// [`UplinkState::handle_line`] for statistics timestamps. A non-empty chunk
    /// first appends to any buffered leftover, processes every complete LF-
    /// terminated line, and finally clears the remaining unterminated buffer if
    /// it is longer than [`UPLINK_LINE_MAX`]. An empty chunk is treated as EOF
    /// and processes nothing.
    pub fn feed(&mut self, chunk: &[u8], now_ms: u64) -> Vec<UplinkEvent> {
        let mut events = Vec::new();
        if chunk.is_empty() {
            return events;
        }
        self.buf.extend_from_slice(chunk);
        while let Some(position) = self.buf.iter().position(|&byte| byte == b'\n') {
            let line: Vec<u8> = self.buf.drain(..=position).collect();
            let line = trim_ascii_bytes(&line[..line.len() - 1]);
            let text = String::from_utf8_lossy(line);
            let event = self.state.handle_line(&text, now_ms);
            events.push(event);
        }
        if self.buf.len() > UPLINK_LINE_MAX {
            self.buf.clear();
        }
        events
    }

    /// Borrows the accumulated uplink state.
    pub fn state(&self) -> &UplinkState {
        &self.state
    }

    /// Mutably borrows the accumulated uplink state.
    pub fn state_mut(&mut self) -> &mut UplinkState {
        &mut self.state
    }

    /// Borrows the buffered bytes of the current unterminated line.
    pub fn leftover(&self) -> &[u8] {
        &self.buf
    }
}

/// Formats the server log line for an accepted `DXL1` text: `手机: <text>`.
pub fn phone_log_line(text: &str) -> String {
    format!("{PHONE_LOG_PREFIX}{text}")
}

/// Formats the server log line for an orientation change (`true` = 竖屏).
pub fn portrait_log_line(upright: bool) -> String {
    if upright {
        "手机方向: 竖屏".to_string()
    } else {
        "手机方向: 横屏".to_string()
    }
}

/// Formats the server log line for a hello read before the handshake.
pub fn hello_log_line(hz: u32) -> String {
    format!("手机面板刷新率 {hz}Hz")
}

/// Formats the server log line for a `DXH1` that arrived after the handshake.
pub fn hello_late_log_line(hz: u32) -> String {
    format!("手机面板刷新率 {hz}Hz（握手之后才到）")
}

const I64_LIMIT: f64 = 9_223_372_036_854_775_808.0;

enum FloatParse {
    Value(f64),
    Invalid,
}

fn is_ascii_ws(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

fn trim_ascii_bytes(mut bytes: &[u8]) -> &[u8] {
    while let Some((&first, rest)) = bytes.split_first() {
        if is_ascii_ws(first) {
            bytes = rest;
        } else {
            break;
        }
    }
    while let Some((&last, rest)) = bytes.split_last() {
        if is_ascii_ws(last) {
            bytes = rest;
        } else {
            break;
        }
    }
    bytes
}

fn trim_ascii_str(text: &str) -> &str {
    let bytes = text.as_bytes();
    let mut start = 0;
    while start < bytes.len() && is_ascii_ws(bytes[start]) {
        start += 1;
    }
    let mut end = bytes.len();
    while end > start && is_ascii_ws(bytes[end - 1]) {
        end -= 1;
    }
    &text[start..end]
}

fn ascii_words(bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    bytes
        .split(|byte| is_ascii_ws(*byte))
        .filter(|word| !word.is_empty())
}

/// Parses a Python `float()` literal limited to ASCII input.
///
/// Supports signs, decimal/exponent forms, ASCII digits/underscores between
/// digits, and the case-insensitive `inf`/`infinity`/`nan` spellings. Returns
/// `Invalid` for everything Python's `float()` would reject with `ValueError`.
fn parse_py_float(token: &[u8]) -> FloatParse {
    let trimmed = trim_ascii_bytes(token);
    if trimmed.is_empty() || !trimmed.is_ascii() {
        return FloatParse::Invalid;
    }
    let lower: Vec<u8> = trimmed.iter().map(u8::to_ascii_lowercase).collect();
    let (negative, body) = match lower.first() {
        Some(b'+') => (false, &lower[1..]),
        Some(b'-') => (true, &lower[1..]),
        _ => (false, &lower[..]),
    };
    match body {
        b"inf" | b"infinity" => {
            return FloatParse::Value(if negative {
                f64::NEG_INFINITY
            } else {
                f64::INFINITY
            });
        }
        b"nan" => return FloatParse::Value(f64::NAN),
        _ => {}
    }
    let mut normalized = Vec::with_capacity(trimmed.len());
    let mut has_digit = false;
    for (index, &byte) in trimmed.iter().enumerate() {
        if byte == b'_' {
            let previous_digit = index > 0 && trimmed[index - 1].is_ascii_digit();
            let next_digit = index + 1 < trimmed.len() && trimmed[index + 1].is_ascii_digit();
            if !previous_digit || !next_digit {
                return FloatParse::Invalid;
            }
            continue;
        }
        if byte.is_ascii_digit() {
            has_digit = true;
            normalized.push(byte);
        } else if matches!(byte, b'.' | b'+' | b'-' | b'e' | b'E') {
            normalized.push(byte);
        } else {
            return FloatParse::Invalid;
        }
    }
    if !has_digit {
        return FloatParse::Invalid;
    }
    let Ok(text) = std::str::from_utf8(&normalized) else {
        return FloatParse::Invalid;
    };
    match text.parse::<f64>() {
        Ok(value) => FloatParse::Value(value),
        Err(_) => FloatParse::Invalid,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn python_float_accepts_underscores_and_specials() {
        assert_eq!(parse_hello_line("DXH1 1_20"), HelloParse::Hz(120));
        assert_eq!(parse_hello_line("DXH1 1e2"), HelloParse::Hz(100));
        assert_eq!(parse_hello_line("DXH1 +120"), HelloParse::Hz(120));
        assert_eq!(parse_hello_line("DXH1 0.99"), HelloParse::Invalid);
        assert_eq!(parse_hello_line("DXH1 1000.99"), HelloParse::Hz(1000));
        assert_eq!(parse_hello_line("DXH1 1001"), HelloParse::Invalid);
        assert_eq!(parse_hello_line("DXH1 inf"), HelloParse::Overflow);
        assert_eq!(parse_hello_line("DXH1 -inf"), HelloParse::Overflow);
        assert_eq!(parse_hello_line("DXH1 1e309"), HelloParse::Overflow);
        assert_eq!(parse_hello_line("DXH1 nan"), HelloParse::Invalid);
        assert_eq!(parse_hello_line("DXH1 1_.2"), HelloParse::Invalid);
    }

    #[test]
    fn scan_hello_requests_remaining_bytes_and_stops_on_newline() {
        assert_eq!(
            scan_hello(b"DXH", crate::HELLO_MAX),
            HelloScan::NeedMore(29)
        );
        assert_eq!(
            scan_hello(b"DXH1 120\n", crate::HELLO_MAX),
            HelloScan::Complete {
                parsed: HelloParse::Hz(120),
                buf: b"DXH1 120\n".to_vec(),
            }
        );
    }

    #[test]
    fn reader_quirk_keeps_leftover_until_data_arrives() {
        let mut reader = UplinkReader::with_leftover(0, b"DXP1 1\n");
        assert!(reader.feed(&[], 1).is_empty());
        assert_eq!(reader.state().client_portrait, None);
        assert_eq!(reader.leftover(), b"DXP1 1\n");
        let events = reader.feed(b"DXK1\n", 2);
        assert_eq!(
            events,
            vec![UplinkEvent::Portrait(true), UplinkEvent::KeyframeRequest]
        );
        assert_eq!(reader.leftover(), b"");
    }
}
