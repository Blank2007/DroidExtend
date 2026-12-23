#![allow(unsafe_code)]
//! Diagnostics tools ported from the old Python host: the system cursor report
//! (`cursorCheck`), the USB link speed probe (`linkspeed`) and the bundled USB
//! driver installer (`installUsbDriver`).

use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use dx_device::adb::Adb;
use dx_device::transport::CancelToken;

use crate::app::Ctx;

#[cfg(windows)]
use std::os::windows::io::RawSocket;
#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

// ---------------------------------------------------------------------------
// Cursor analysis (ported from host_cursor_fix.py)
// ---------------------------------------------------------------------------

/// Cursor shape needs no change.
pub const MODE_KEEP: u8 = 0;
/// Cursor slab was removed and the glyph kept.
pub const MODE_FIXED: u8 = 1;
/// Cursor shape has no glyph left and must not be drawn.
pub const MODE_DROP: u8 = 2;

const SLAB_SIZE_RATIO: f64 = 0.45;
const SLAB_FILL_RATIO: f64 = 0.85;
const OPAQUE: u8 = 200;
const CLEAR: u8 = 8;
const BG_TOLERANCE: i32 = 32;

/// Verdict for one BGRA cursor shape.
#[derive(Debug, Clone, PartialEq)]
pub struct CursorAnalysis {
    /// Shape width in pixels.
    pub width: usize,
    /// Shape height in pixels.
    pub height: usize,
    /// One of [`MODE_KEEP`], [`MODE_FIXED`] or [`MODE_DROP`].
    pub mode: u8,
    /// Number of pixels with alpha at least 200.
    pub opaque: usize,
    /// Number of pixels with alpha at most 8.
    pub empty: usize,
    /// True when at least 99% of the pixels had no coverage.
    pub noalpha: bool,
    /// Bounding box of the opaque pixels as `(minx, miny, maxx, maxy)`.
    pub bbox: Option<(usize, usize, usize, usize)>,
    /// Bounding box area divided by the shape area, rounded to 3 decimals.
    pub size_ratio: f64,
    /// Opaque pixel count divided by the bounding box area, rounded to 3 decimals.
    pub fill_ratio: f64,
    /// Slab colour as `#BBGGRR`, or empty when none was chosen.
    pub bg: String,
    /// Pixels cleared while flooding the slab away.
    pub cleared: usize,
    /// Pixels still non-transparent after the fixer ran.
    pub kept: usize,
    /// True when the kept glyph was colour-inverted (dark slab).
    pub inverted: bool,
    /// Human-readable explanation, identical to the old Python strings.
    pub why: String,
}

/// Python-compatible round-half-even for a non-negative value.
fn round_py(x: f64, digits: i32) -> f64 {
    let m = 10f64.powi(digits);
    let y = x * m;
    let floor = y.floor();
    let frac = y - floor;
    let rounded = if frac > 0.5 {
        floor + 1.0
    } else if frac < 0.5 || (floor as i64) % 2 == 0 {
        floor
    } else {
        floor + 1.0
    };
    rounded / m
}

fn painted(a: &[u8], i: usize, bg_b: u8, bg_g: u8, bg_r: u8) -> bool {
    let p = i * 4;
    a[p + 3] >= CLEAR
        && (i32::from(a[p]) - i32::from(bg_b)).abs() <= BG_TOLERANCE
        && (i32::from(a[p + 1]) - i32::from(bg_g)).abs() <= BG_TOLERANCE
        && (i32::from(a[p + 2]) - i32::from(bg_r)).abs() <= BG_TOLERANCE
}

fn seed_pixel(a: &[u8], seen: &mut [u8], stack: &mut Vec<usize>, i: usize) {
    if seen[i] != 0 || a[i * 4 + 3] < CLEAR {
        return;
    }
    seen[i] = 1;
    stack.push(i);
}

fn analyse_buf(w: usize, h: usize, a: &mut [u8]) -> CursorAnalysis {
    let n = w * h;
    let mut res = CursorAnalysis {
        width: w,
        height: h,
        mode: MODE_KEEP,
        opaque: 0,
        empty: 0,
        noalpha: false,
        bbox: None,
        size_ratio: 0.0,
        fill_ratio: 0.0,
        bg: String::new(),
        cleared: 0,
        kept: 0,
        inverted: false,
        why: String::new(),
    };

    let mut empty = 0usize;
    for i in 0..n {
        if a[i * 4 + 3] <= CLEAR {
            empty += 1;
        }
    }
    let noalpha = empty * 100 >= n * 99;
    res.empty = empty;
    res.noalpha = noalpha;
    if noalpha {
        for i in 0..n {
            a[i * 4 + 3] = 255;
        }
    }

    let mut opaque = 0usize;
    let mut minx = w;
    let mut miny = h;
    let mut maxx = 0usize;
    let mut maxy = 0usize;
    for i in 0..n {
        if a[i * 4 + 3] < OPAQUE {
            continue;
        }
        opaque += 1;
        let x = i % w;
        let y = i / w;
        if x < minx {
            minx = x;
        }
        if x > maxx {
            maxx = x;
        }
        if y < miny {
            miny = y;
        }
        if y > maxy {
            maxy = y;
        }
    }
    res.opaque = opaque;
    if opaque == 0 {
        res.why = "not one opaque pixel in it".to_string();
        return res;
    }

    let bbox_area = (maxx - minx + 1) * (maxy - miny + 1);
    let fill = opaque as f64 / bbox_area as f64;
    let size = bbox_area as f64 / n as f64;
    res.bbox = Some((minx, miny, maxx, maxy));
    res.size_ratio = round_py(size, 3);
    res.fill_ratio = round_py(fill, 3);
    if !(size >= SLAB_SIZE_RATIO && fill >= SLAB_FILL_RATIO) {
        res.why = "an ordinary cursor: thin, so drawn as it is".to_string();
        return res;
    }

    // Slab colour: most common 5-bit bucket among opaque pixels; ties keep
    // the bucket encountered first in pixel scan order (old dict order).
    let mut counts: HashMap<(u8, u8, u8), (usize, usize)> = HashMap::new();
    for i in 0..n {
        if a[i * 4 + 3] < OPAQUE {
            continue;
        }
        let key = (a[i * 4] >> 3, a[i * 4 + 1] >> 3, a[i * 4 + 2] >> 3);
        counts.entry(key).and_modify(|e| e.0 += 1).or_insert((1, i));
    }
    let mut best: Option<((u8, u8, u8), usize, usize)> = None;
    for (key, (count, first)) in &counts {
        let replace = match best {
            None => true,
            Some((_, best_count, best_first)) => {
                *count > best_count || (*count == best_count && *first < best_first)
            }
        };
        if replace {
            best = Some((*key, *count, *first));
        }
    }
    let Some((key, _, _)) = best else {
        res.why = "no colour to remove".to_string();
        return res;
    };
    let bg_b = key.0 << 3;
    let bg_g = key.1 << 3;
    let bg_r = key.2 << 3;
    res.bg = format!("#{bg_b:02X}{bg_g:02X}{bg_r:02X}");

    let mut seen = vec![0u8; n];
    let mut stack: Vec<usize> = Vec::new();
    for x in minx..=maxx {
        seed_pixel(a, &mut seen, &mut stack, miny * w + x);
        seed_pixel(a, &mut seen, &mut stack, maxy * w + x);
    }
    for y in miny..=maxy {
        seed_pixel(a, &mut seen, &mut stack, y * w + minx);
        seed_pixel(a, &mut seen, &mut stack, y * w + maxx);
    }
    let mut cleared = 0usize;
    while let Some(i) = stack.pop() {
        a[i * 4] = 0;
        a[i * 4 + 1] = 0;
        a[i * 4 + 2] = 0;
        a[i * 4 + 3] = 0;
        cleared += 1;
        let y = i / w;
        let x = i % w;
        if x > 0 {
            let k = i - 1;
            if seen[k] == 0 && painted(a, k, bg_b, bg_g, bg_r) {
                seen[k] = 1;
                stack.push(k);
            }
        }
        if x + 1 < w {
            let k = i + 1;
            if seen[k] == 0 && painted(a, k, bg_b, bg_g, bg_r) {
                seen[k] = 1;
                stack.push(k);
            }
        }
        if y > 0 {
            let k = i - w;
            if seen[k] == 0 && painted(a, k, bg_b, bg_g, bg_r) {
                seen[k] = 1;
                stack.push(k);
            }
        }
        if y + 1 < h {
            let k = i + w;
            if seen[k] == 0 && painted(a, k, bg_b, bg_g, bg_r) {
                seen[k] = 1;
                stack.push(k);
            }
        }
    }
    res.cleared = cleared;
    if cleared == 0 {
        res.why = "the slab is sealed off: nothing to remove".to_string();
        return res;
    }

    if noalpha {
        for i in 0..n {
            if seen[i] == 0 {
                a[i * 4 + 3] = 255;
            }
        }
    }
    let mut kept = 0usize;
    for i in 0..n {
        if a[i * 4 + 3] != 0 {
            kept += 1;
        }
    }
    res.kept = kept;
    if kept < 4 {
        for i in 0..n {
            a[i * 4 + 3] = 0;
        }
        res.mode = MODE_DROP;
        res.why = "one solid slab with no glyph in it: not drawn".to_string();
        return res;
    }

    let mut inverted = false;
    if i32::from(bg_b) * 29 + i32::from(bg_g) * 150 + i32::from(bg_r) * 77 < 128 * 256 {
        inverted = true;
        for i in 0..n {
            if seen[i] != 0 || a[i * 4 + 3] == 0 {
                continue;
            }
            a[i * 4] = 255 - a[i * 4];
            a[i * 4 + 1] = 255 - a[i * 4 + 1];
            a[i * 4 + 2] = 255 - a[i * 4 + 2];
        }
    }
    res.mode = MODE_FIXED;
    res.inverted = inverted;
    res.why = "the slab was removed and the glyph kept".to_string();
    res
}

/// Analyse one BGRA shape (`w * h * 4` bytes), the Rust port of
/// `cursor_fix.analyse`.
///
/// With `apply == false` the input buffer is left untouched; with
/// `apply == true` the rewritten pixels are written back into `px`.
pub fn cursor_analyse(w: usize, h: usize, px: &mut [u8], apply: bool) -> CursorAnalysis {
    let n = w.saturating_mul(h);
    if w < 3 || h < 3 || px.len() < n.saturating_mul(4) {
        return CursorAnalysis {
            width: w,
            height: h,
            mode: MODE_KEEP,
            opaque: 0,
            empty: 0,
            noalpha: false,
            bbox: None,
            size_ratio: 0.0,
            fill_ratio: 0.0,
            bg: String::new(),
            cleared: 0,
            kept: 0,
            inverted: false,
            why: "the shape is too small to judge".to_string(),
        };
    }
    let mut work = px[..n * 4].to_vec();
    let res = analyse_buf(w, h, &mut work);
    if apply {
        px[..n * 4].copy_from_slice(&work);
    }
    res
}

// ---------------------------------------------------------------------------
// Cursor report (ported from host_cursor_learn.py)
// ---------------------------------------------------------------------------

const CURSOR_CATALOG: [(u32, &str); 15] = [
    (32512, "arrow"),
    (32513, "ibeam"),
    (32649, "hand"),
    (32514, "wait"),
    (32650, "appstarting"),
    (32515, "cross"),
    (32646, "move"),
    (32645, "size_ns"),
    (32644, "size_we"),
    (32642, "size_nwse"),
    (32643, "size_nesw"),
    (32648, "no"),
    (32651, "help"),
    (32671, "pen"),
    (32672, "location"),
];

const NOTE_LINE: &str = "本报告由「光标绘制检测」按钮生成；只读取系统光标位图，不会改动系统设置。";

fn verdict_text(mode: u8) -> &'static str {
    match mode {
        MODE_FIXED => "底板已抠掉，只留笔画 (backdrop removed)",
        MODE_DROP => "整块没有笔画，不画 (nothing left, not drawn)",
        _ => "普通光标，原样显示 (passes through)",
    }
}

fn format_cursor_row(
    kind: &str,
    w: usize,
    h: usize,
    hot: (u32, u32),
    mono: bool,
    fixed: &CursorAnalysis,
) -> String {
    let mut verdict = verdict_text(fixed.mode).to_string();
    if fixed.mode != MODE_KEEP && !fixed.why.is_empty() {
        verdict.push('，');
        verdict.push_str(&fixed.why);
    }
    let color = if fixed.bg.is_empty() {
        String::new()
    } else {
        format!("rgb{}", fixed.bg)
    };
    let bitmap_type = if mono { "单色位图" } else { "彩色位图" };
    format!(
        "{kind:<12} {w:>2}x{h:<2} hotspot {},{}  {bitmap_type}  {color}  判定={verdict}",
        hot.0, hot.1
    )
}

#[allow(clippy::too_many_arguments)]
fn render_report(
    generated: &str,
    version: &str,
    streaming: bool,
    system: &[String],
    rows: &[String],
) -> String {
    let mut lines: Vec<String> = Vec::new();
    lines.push("DroidExtend 光标绘制报告 / cursor report".to_string());
    lines.push(format!("生成时间 generated: {generated}"));
    lines.push(format!("DroidExtend: {version}"));
    lines.push(String::new());
    lines.extend(system.iter().cloned());
    lines.push(format!(
        "streaming: {}",
        if streaming { "yes" } else { "no" }
    ));
    lines.push(format!("note: {NOTE_LINE}"));
    lines.push(String::new());
    lines.push("每种系统光标（原始 / 处理之后两张图在 shapes/ 里）:".to_string());
    lines.push(String::new());
    lines.extend(rows.iter().cloned());
    lines.push(String::new());
    lines.push("读数说明：".to_string());
    lines.push(
        "  底板已抠掉 = 采集器认出这一块实心颜色是底板，把它去掉，只画光标本身。".to_string(),
    );
    lines.push(
        "  整块没有笔画 = 抠完之后一个像素都不剩，判定它不是光标，不画到平板上。".to_string(),
    );
    lines.push("  普通光标 = 没有底板，原样送出。".to_string());
    lines.push("  如果某个光标在平板上的样子仍然不对，请附一张手机拍的屏幕照片。".to_string());
    let mut out = lines.join("\r\n");
    out.push_str("\r\n");
    out
}

/// One cursor bitmap as Windows hands it over, rows top to bottom.
struct CursorSample {
    w: usize,
    h: usize,
    hot: (u32, u32),
    mono: bool,
    px: Vec<u8>,
}

fn cursor_report_full(
    data_dir: &Path,
    log_tail: &str,
    streaming: bool,
    version: &str,
    lang: &str,
) -> Result<PathBuf, String> {
    let en = lang == "en";
    let out_dir = data_dir.join("diagnostics");
    if let Err(e) = fs::create_dir_all(&out_dir) {
        return Err(if en {
            format!("  cannot create {}: {e}", out_dir.display())
        } else {
            format!("  建不了目录 {}：{e}", out_dir.display())
        });
    }
    platform::make_dpi_aware();
    let now = dx_core::clock::now_unix_ms();
    let generated = dx_core::clock::format_local_log_timestamp(now);
    let stamp = local_stamp(&generated);
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    let mut rows: Vec<String> = Vec::new();
    for (id, kind) in CURSOR_CATALOG {
        match platform::learn_cursor(id) {
            Ok(Some(sample)) => {
                let mut work = sample.px.clone();
                let fixed = cursor_analyse(sample.w, sample.h, &mut work, true);
                let stem = format!("shapes/{kind}-{}x{}", sample.w, sample.h);
                entries.push((format!("{stem}.bgra"), sample.px.clone()));
                entries.push((
                    format!("{stem}-raw.bmp"),
                    bmp24(sample.w, sample.h, &sample.px),
                ));
                entries.push((
                    format!("{stem}-fixed.bmp"),
                    bmp24(sample.w, sample.h, &work),
                ));
                rows.push(format_cursor_row(
                    kind,
                    sample.w,
                    sample.h,
                    sample.hot,
                    sample.mono,
                    &fixed,
                ));
            }
            Ok(None) => {
                rows.push(format!("{kind:<12} 这台机器上没有这个光标"));
            }
            Err(e) => {
                rows.push(format!("{kind:<12} 读不出来 ({e})"));
            }
        }
    }
    let system = platform::system_lines();
    let report = render_report(&generated, version, streaming, &system, &rows);
    entries.push(("report.txt".to_string(), report.into_bytes()));
    if let Ok(bytes) = fs::read(data_dir.join("cursor-profile.json")) {
        entries.push(("profile.json".to_string(), bytes));
    }
    if !log_tail.is_empty() {
        entries.push(("log.txt".to_string(), log_tail.as_bytes().to_vec()));
    }
    let zip_path = out_dir.join(format!("cursor-report-{}.zip", stamp.stamp));
    let data = build_zip(&entries, stamp.dos_time, stamp.dos_date);
    if let Err(e) = fs::write(&zip_path, &data) {
        return Err(if en {
            format!("  cannot write {}: {e}", zip_path.display())
        } else {
            format!("  写不了 {}：{e}", zip_path.display())
        });
    }
    Ok(zip_path)
}

/// Write the cursor report zip under `<data_dir>/diagnostics` and return its path.
///
/// The function is silent; the caller logs progress and the resulting path.
pub fn cursor_report(data_dir: &Path, log_tail: &str, streaming: bool) -> Result<PathBuf, String> {
    cursor_report_full(data_dir, log_tail, streaming, dx_core::VERSION, "zh")
}

/// Lead wiring entry point: same report, with explicit log lines, version and language.
pub fn generate_cursor_report(
    data_dir: &Path,
    log_lines: &[String],
    streaming: bool,
    version: &str,
    lang: &str,
) -> Result<PathBuf, String> {
    let log_tail = log_lines.join("\n");
    cursor_report_full(data_dir, &log_tail, streaming, version, lang)
}

// ---------------------------------------------------------------------------
// BMP, ZIP and timestamp helpers
// ---------------------------------------------------------------------------

struct LocalStamp {
    stamp: String,
    dos_time: u16,
    dos_date: u16,
}

fn local_stamp(generated: &str) -> LocalStamp {
    let b = generated.as_bytes();
    let digits: Vec<u8> = b.iter().copied().filter(u8::is_ascii_digit).collect();
    let stamp = if digits.len() >= 14 {
        format!(
            "{}-{}",
            String::from_utf8_lossy(&digits[..8]),
            String::from_utf8_lossy(&digits[8..14])
        )
    } else {
        "00000000-000000".to_string()
    };
    let year: u16 = String::from_utf8_lossy(&digits[0..4])
        .parse()
        .unwrap_or(1980);
    let month: u16 = String::from_utf8_lossy(&digits[4..6]).parse().unwrap_or(1);
    let day: u16 = String::from_utf8_lossy(&digits[6..8]).parse().unwrap_or(1);
    let hour: u16 = String::from_utf8_lossy(&digits[8..10]).parse().unwrap_or(0);
    let minute: u16 = String::from_utf8_lossy(&digits[10..12])
        .parse()
        .unwrap_or(0);
    let second: u16 = String::from_utf8_lossy(&digits[12..14])
        .parse()
        .unwrap_or(0);
    let year = if year < 1980 { 1980 } else { year };
    let dos_time = ((hour & 0x1f) << 11) | ((minute & 0x3f) << 5) | ((second >> 1) & 0x1f);
    let dos_date = (((year - 1980) & 0x7f) << 9) | ((month & 0x0f) << 5) | (day & 0x1f);
    let _ = b;
    LocalStamp {
        stamp,
        dos_time,
        dos_date,
    }
}

fn push_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

/// Store-only ZIP with UTF-8 names (general purpose flag bit 11).
fn build_zip(entries: &[(String, Vec<u8>)], dos_time: u16, dos_date: u16) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let mut central: Vec<u8> = Vec::new();
    let mut count: u16 = 0;
    for (name, data) in entries {
        let offset = out.len() as u32;
        let crc = crc32(data);
        let size = data.len() as u32;
        let name_bytes = name.as_bytes();
        let name_len = name_bytes.len() as u16;
        out.extend_from_slice(b"PK\x03\x04");
        push_u16(&mut out, 20);
        push_u16(&mut out, 0x0800);
        push_u16(&mut out, 0);
        push_u16(&mut out, dos_time);
        push_u16(&mut out, dos_date);
        push_u32(&mut out, crc);
        push_u32(&mut out, size);
        push_u32(&mut out, size);
        push_u16(&mut out, name_len);
        push_u16(&mut out, 0);
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(data);
        central.extend_from_slice(b"PK\x01\x02");
        push_u16(&mut central, 20);
        push_u16(&mut central, 20);
        push_u16(&mut central, 0x0800);
        push_u16(&mut central, 0);
        push_u16(&mut central, dos_time);
        push_u16(&mut central, dos_date);
        push_u32(&mut central, crc);
        push_u32(&mut central, size);
        push_u32(&mut central, size);
        push_u16(&mut central, name_len);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u32(&mut central, 0);
        push_u32(&mut central, offset);
        central.extend_from_slice(name_bytes);
        count = count.saturating_add(1);
    }
    let cd_offset = out.len() as u32;
    let cd_size = central.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(b"PK\x05\x06");
    push_u16(&mut out, 0);
    push_u16(&mut out, 0);
    push_u16(&mut out, count);
    push_u16(&mut out, count);
    push_u32(&mut out, cd_size);
    push_u32(&mut out, cd_offset);
    push_u16(&mut out, 0);
    out
}

/// 24bpp bottom-up BMP of a BGRA shape composited over a light grey card.
fn bmp24(w: usize, h: usize, px: &[u8]) -> Vec<u8> {
    let back = [206u8, 208u8, 212u8];
    let stride = (w * 3 + 3) & !3;
    let pad = stride - w * 3;
    let mut data: Vec<u8> = Vec::with_capacity(stride * h);
    for y in (0..h).rev() {
        for x in 0..w {
            let i = (y * w + x) * 4;
            let (b, g, r, a) = (px[i], px[i + 1], px[i + 2], px[i + 3]);
            let f = f64::from(a) / 255.0;
            data.push((f64::from(b) * f + f64::from(back[2]) * (1.0 - f)) as u8);
            data.push((f64::from(g) * f + f64::from(back[1]) * (1.0 - f)) as u8);
            data.push((f64::from(r) * f + f64::from(back[0]) * (1.0 - f)) as u8);
        }
        data.extend(std::iter::repeat(0u8).take(pad));
    }
    let file_size = 14u32 + 40 + data.len() as u32;
    let mut out: Vec<u8> = Vec::with_capacity(file_size as usize);
    out.extend_from_slice(b"BM");
    push_u32(&mut out, file_size);
    push_u32(&mut out, 0);
    push_u32(&mut out, 54);
    push_u32(&mut out, 40);
    push_u32(&mut out, w as u32);
    push_u32(&mut out, h as u32);
    push_u16(&mut out, 1);
    push_u16(&mut out, 24);
    push_u32(&mut out, 0);
    push_u32(&mut out, data.len() as u32);
    push_u32(&mut out, 0);
    push_u32(&mut out, 0);
    push_u32(&mut out, 0);
    push_u32(&mut out, 0);
    out.extend_from_slice(&data);
    out
}

// ---------------------------------------------------------------------------
// Win32 FFI (kept in this module only)
// ---------------------------------------------------------------------------

#[cfg(windows)]
#[allow(unreachable_pub)]
mod winapi {
    use std::ffi::c_void;

    #[repr(C)]
    pub struct IconInfo {
        pub icon: i32,
        pub x_hotspot: u32,
        pub y_hotspot: u32,
        pub hbm_mask: *mut c_void,
        pub hbm_color: *mut c_void,
    }

    #[repr(C)]
    pub struct Bitmap {
        pub bm_type: i32,
        pub bm_width: i32,
        pub bm_height: i32,
        pub bm_width_bytes: i32,
        pub bm_planes: u16,
        pub bm_bits_pixel: u16,
        pub bm_bits: *mut c_void,
    }

    #[repr(C)]
    pub struct BitmapInfoHeader {
        pub bi_size: u32,
        pub bi_width: i32,
        pub bi_height: i32,
        pub bi_planes: u16,
        pub bi_bit_count: u16,
        pub bi_compression: u32,
        pub bi_size_image: u32,
        pub bi_x_pels_per_meter: i32,
        pub bi_y_pels_per_meter: i32,
        pub bi_clr_used: u32,
        pub bi_clr_important: u32,
    }

    #[repr(C)]
    pub struct OsVersionInfoExW {
        pub size: u32,
        pub major: u32,
        pub minor: u32,
        pub build: u32,
        pub platform_id: u32,
        pub csd_version: [u16; 128],
        pub service_pack_major: u16,
        pub service_pack_minor: u16,
        pub suite_mask: u16,
        pub product_type: u8,
        pub reserved: u8,
    }

    #[link(name = "user32")]
    extern "system" {
        pub fn LoadCursorW(hinst: *mut c_void, name: *const u16) -> *mut c_void;
        pub fn GetIconInfo(icon: *mut c_void, info: *mut IconInfo) -> i32;
        pub fn GetDC(hwnd: *mut c_void) -> *mut c_void;
        pub fn ReleaseDC(hwnd: *mut c_void, hdc: *mut c_void) -> i32;
        pub fn GetSystemMetrics(index: i32) -> i32;
        pub fn SetProcessDPIAware() -> i32;
    }

    #[link(name = "gdi32")]
    extern "system" {
        pub fn GetObjectW(obj: *mut c_void, size: i32, out: *mut c_void) -> i32;
        pub fn GetBitmapBits(hbm: *mut c_void, count: i32, bits: *mut c_void) -> i32;
        pub fn CreateCompatibleDC(hdc: *mut c_void) -> *mut c_void;
        pub fn GetDIBits(
            hdc: *mut c_void,
            hbm: *mut c_void,
            start: u32,
            lines: u32,
            bits: *mut c_void,
            bmi: *mut BitmapInfoHeader,
            usage: u32,
        ) -> i32;
        pub fn DeleteDC(hdc: *mut c_void) -> i32;
        pub fn DeleteObject(obj: *mut c_void) -> i32;
        pub fn GetDeviceCaps(hdc: *mut c_void, index: i32) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        pub fn GetComputerNameW(buf: *mut u16, size: *mut u32) -> i32;
        pub fn LoadLibraryW(name: *const u16) -> *mut c_void;
        pub fn GetProcAddress(lib: *mut c_void, name: *const u8) -> *mut c_void;
    }

    #[link(name = "ntdll")]
    extern "system" {
        pub fn RtlGetVersion(info: *mut OsVersionInfoExW) -> i32;
    }
}

#[cfg(windows)]
#[allow(unreachable_pub)]
mod platform {
    use super::winapi::*;
    use super::CursorSample;
    use std::ffi::c_void;

    pub fn make_dpi_aware() {
        unsafe {
            let proc = load_proc("user32.dll", "SetProcessDpiAwarenessContext");
            if !proc.is_null() {
                let f: unsafe extern "system" fn(*mut c_void) -> i32 = std::mem::transmute(proc);
                let _ = f((-4isize) as *mut c_void);
                return;
            }
            let proc = load_proc("shcore.dll", "SetProcessDpiAwareness");
            if !proc.is_null() {
                let f: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(proc);
                let _ = f(2);
                return;
            }
            let _ = SetProcessDPIAware();
        }
    }

    unsafe fn load_proc(module: &str, name: &str) -> *mut c_void {
        let module_w: Vec<u16> = module.encode_utf16().chain(std::iter::once(0)).collect();
        let lib = LoadLibraryW(module_w.as_ptr());
        if lib.is_null() {
            return std::ptr::null_mut();
        }
        let mut name_b: Vec<u8> = name.as_bytes().to_vec();
        name_b.push(0);
        GetProcAddress(lib, name_b.as_ptr())
    }

    pub fn system_lines() -> Vec<String> {
        unsafe {
            let mut ver: OsVersionInfoExW = std::mem::zeroed();
            ver.size = std::mem::size_of::<OsVersionInfoExW>() as u32;
            let (major, minor, build, sp) = if RtlGetVersion(&mut ver) == 0 {
                (ver.major, ver.minor, ver.build, ver.service_pack_major)
            } else {
                (10, 0, 0, 0)
            };
            let release = if major == 10 && build >= 22000 {
                "11".to_string()
            } else if major == 10 {
                "10".to_string()
            } else if major == 6 && minor == 1 {
                "7".to_string()
            } else if major == 6 && minor == 2 {
                "8".to_string()
            } else if major == 6 && minor == 3 {
                "8.1".to_string()
            } else {
                format!("{major}.{minor}")
            };
            let mut lines = Vec::new();
            lines.push(format!(
                "Windows: Windows-{release}-{major}.{minor}.{build}-SP{sp}"
            ));
            lines.push(format!("build: {major}.{minor}.{build}"));
            let mut name_buf = [0u16; 256];
            let mut name_len = name_buf.len() as u32;
            let name = if GetComputerNameW(name_buf.as_mut_ptr(), &mut name_len) != 0 {
                let s = String::from_utf16_lossy(&name_buf[..name_len as usize]);
                if s.is_empty() {
                    "?".to_string()
                } else {
                    s
                }
            } else {
                "?".to_string()
            };
            let cx = GetSystemMetrics(0);
            let cy = GetSystemMetrics(1);
            lines.push(format!("machine: {name}|{cx}x{cy}"));
            let hdc = GetDC(std::ptr::null_mut());
            if !hdc.is_null() {
                let dpi = GetDeviceCaps(hdc, 88);
                ReleaseDC(std::ptr::null_mut(), hdc);
                let pct = super::round_py(f64::from(dpi) * 100.0 / 96.0, 0) as i32;
                lines.push(format!("dpi: {dpi} ({pct}%)"));
            }
            lines
        }
    }

    pub fn learn_cursor(id: u32) -> Result<Option<CursorSample>, String> {
        unsafe {
            let handle = LoadCursorW(std::ptr::null_mut(), id as usize as *const u16);
            if handle.is_null() {
                return Ok(None);
            }
            let mut info: IconInfo = std::mem::zeroed();
            if GetIconInfo(handle, &mut info) == 0 {
                return Ok(None);
            }
            let result = decode_cursor(&info);
            if !info.hbm_mask.is_null() {
                DeleteObject(info.hbm_mask);
            }
            if !info.hbm_color.is_null() {
                DeleteObject(info.hbm_color);
            }
            result
        }
    }

    unsafe fn decode_cursor(info: &IconInfo) -> Result<Option<CursorSample>, String> {
        if info.hbm_mask.is_null() {
            return Ok(None);
        }
        let mut bm: Bitmap = std::mem::zeroed();
        let got = GetObjectW(
            info.hbm_mask,
            std::mem::size_of::<Bitmap>() as i32,
            (&mut bm as *mut Bitmap).cast::<c_void>(),
        );
        if got == 0 {
            return Ok(None);
        }
        let w_i = i64::from(bm.bm_width);
        let total_i = i64::from(bm.bm_height).abs();
        if w_i <= 0 || total_i <= 0 || w_i > 512 || total_i > 1024 {
            return Ok(None);
        }
        let w = w_i as usize;
        let total_h = total_i as usize;
        let mut hh = total_h / 2;
        if hh == 0 {
            hh = total_h;
        }
        if hh > 512 {
            return Ok(None);
        }
        let mono = info.hbm_color.is_null();
        let px = if mono {
            let mask = match bitmap_rows(info.hbm_mask, w, total_h) {
                Some(m) => m,
                None => return Err("GetBitmapBits failed".to_string()),
            };
            if mask.len() < hh * 2 {
                return Err("monochrome cursor mask too short".to_string());
            }
            mono_bgra(&mask, w, hh)
        } else {
            match color_bgra(info.hbm_color, w, hh) {
                Some(px) => px,
                None => return Err("GetDIBits failed".to_string()),
            }
        };
        Ok(Some(CursorSample {
            w,
            h: hh,
            hot: (info.x_hotspot, info.y_hotspot),
            mono,
            px,
        }))
    }

    unsafe fn bitmap_rows(hbm: *mut c_void, w: usize, total_h: usize) -> Option<Vec<Vec<u8>>> {
        let width_bytes = w.div_ceil(32) * 4;
        let size = width_bytes * total_h;
        let mut raw = vec![0u8; size];
        let got = GetBitmapBits(hbm, size as i32, raw.as_mut_ptr().cast());
        if got <= 0 {
            return None;
        }
        let mut out = Vec::with_capacity(total_h);
        for y in 0..total_h {
            let line = &raw[y * width_bytes..(y + 1) * width_bytes];
            let mut row = Vec::with_capacity(w);
            for x in 0..w {
                row.push((line[x >> 3] >> (7 - (x & 7))) & 1);
            }
            out.push(row);
        }
        Some(out)
    }

    fn mono_bgra(mask: &[Vec<u8>], w: usize, h: usize) -> Vec<u8> {
        let mut px = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let and_bit = mask[y][x];
                let xor_bit = mask[y + h][x];
                let i = (y * w + x) * 4;
                match (and_bit, xor_bit) {
                    (0, 1) => {
                        px[i] = 255;
                        px[i + 1] = 255;
                        px[i + 2] = 255;
                        px[i + 3] = 255;
                    }
                    (0, 0) => px[i + 3] = 255,
                    _ => {}
                }
            }
        }
        px
    }

    unsafe fn color_bgra(hbm: *mut c_void, w: usize, h: usize) -> Option<Vec<u8>> {
        let hdc = CreateCompatibleDC(std::ptr::null_mut());
        if hdc.is_null() {
            return None;
        }
        let mut header: BitmapInfoHeader = std::mem::zeroed();
        header.bi_size = std::mem::size_of::<BitmapInfoHeader>() as u32;
        header.bi_width = w as i32;
        header.bi_height = -(h as i32);
        header.bi_planes = 1;
        header.bi_bit_count = 32;
        header.bi_compression = 0;
        let mut buf = vec![0u8; w * h * 4];
        let got = GetDIBits(
            hdc,
            hbm,
            0,
            h as u32,
            buf.as_mut_ptr().cast(),
            &mut header,
            0,
        );
        DeleteDC(hdc);
        if got <= 0 {
            None
        } else {
            Some(buf)
        }
    }
}

#[cfg(not(windows))]
#[allow(unreachable_pub)]
mod platform {
    use super::CursorSample;
    pub fn make_dpi_aware() {}
    pub fn learn_cursor(_id: u32) -> Result<Option<CursorSample>, String> {
        Ok(None)
    }
    pub fn system_lines() -> Vec<String> {
        Vec::new()
    }
}

// ---------------------------------------------------------------------------
// USB link speed (ported from host_linkspeed.py)
// ---------------------------------------------------------------------------

const PROBE_PORT: u16 = 27199;
const MAX_SEND_BYTES: u64 = 256 << 20;
const ACCEPT_TIMEOUT: Duration = Duration::from_secs(20);
const DRAIN_LIMIT: Duration = Duration::from_secs(60);
const CHUNK_SIZE: usize = 65536;
const PROBE_TIMEOUT: Duration = Duration::from_secs(15);
const SEND_BUFFER_BYTES: i32 = 4 << 20;

/// Raw outcome of one link speed measurement.
#[derive(Debug, Clone, Default)]
pub struct LinkResult {
    /// True when the measurement verified and produced a speed.
    pub ok: bool,
    /// Measured throughput in megabits per second.
    pub mbps: f64,
    /// Measured throughput in MiB per second.
    pub mb_per_s: f64,
    /// Bytes the device reported receiving via `wc -c`.
    pub bytes: u64,
    /// Seconds spent sending and draining.
    pub seconds: f64,
    /// Human-readable failure reason, empty on success.
    pub error: String,
    /// Bytes pushed into the socket before the send loop stopped.
    pub sent: u64,
    /// True when the device reported a non-zero received byte count.
    pub verified: bool,
}

/// Verified link speed, as the GUI shows it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LinkspeedResult {
    /// Measured throughput in megabits per second.
    pub mbps: f64,
    /// Measured throughput in MiB per second.
    pub mb_per_s: f64,
    /// Bytes the device reported receiving via `wc -c`.
    pub bytes: u64,
    /// Seconds spent sending and draining.
    pub seconds: f64,
    /// True when the device reported a non-zero received byte count.
    pub verified: bool,
}

fn parse_count(data: &[u8]) -> Option<u64> {
    let text = String::from_utf8_lossy(data);
    let token = text
        .split_whitespace()
        .rev()
        .find(|t| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit()))?;
    token.parse::<u64>().ok()
}

struct ChildGuard(Option<Child>);

impl ChildGuard {
    fn kill_now(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        self.kill_now();
    }
}

#[cfg(windows)]
fn spawn_sender(exe: &Path, serial: &str, port: u16) -> std::io::Result<Child> {
    let script = format!("toybox nc 127.0.0.1 {port} | wc -c");
    Command::new(exe)
        .arg("-s")
        .arg(serial)
        .arg("shell")
        .arg(script)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
}

#[cfg(windows)]
fn bind_listener(port: u16) -> std::io::Result<TcpListener> {
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::os::windows::io::FromRawSocket;
    #[repr(C)]
    struct SockAddrIn {
        family: u16,
        port: u16,
        addr: u32,
        zero: [u8; 8],
    }
    const AF_INET: i32 = 2;
    const SOCK_STREAM: i32 = 1;
    const SOL_SOCKET: i32 = 0xffff;
    const SO_REUSEADDR: i32 = 4;
    #[link(name = "ws2_32")]
    extern "system" {
        fn WSAStartup(version: u16, data: *mut u64) -> i32;
        fn socket(af: i32, ty: i32, protocol: i32) -> usize;
        fn setsockopt(
            s: usize,
            level: i32,
            optname: i32,
            optval: *const c_void,
            optlen: i32,
        ) -> i32;
        fn bind(s: usize, name: *const c_void, namelen: i32) -> i32;
        fn listen(s: usize, backlog: i32) -> i32;
        fn closesocket(s: usize) -> i32;
        fn WSAGetLastError() -> i32;
    }
    unsafe {
        // Rust's std networking initialises Winsock lazily, but this raw
        // socket path bypasses it; without WSAStartup `socket()` fails with
        // WSAStartup not called (os error 10093).
        static WSA_INIT: std::sync::Once = std::sync::Once::new();
        WSA_INIT.call_once(|| {
            let mut data = [0u64; 64];
            let _ = WSAStartup(0x0202, data.as_mut_ptr());
        });
        let raw = socket(AF_INET, SOCK_STREAM, 0);
        if raw == usize::MAX {
            return Err(std::io::Error::from_raw_os_error(WSAGetLastError()));
        }
        let enable: i32 = 1;
        let _ = setsockopt(
            raw,
            SOL_SOCKET,
            SO_REUSEADDR,
            (&enable as *const i32).cast(),
            size_of::<i32>() as i32,
        );
        let addr = SockAddrIn {
            family: AF_INET as u16,
            port: port.to_be(),
            addr: u32::from_ne_bytes([127, 0, 0, 1]),
            zero: [0; 8],
        };
        if bind(
            raw,
            (&addr as *const SockAddrIn).cast(),
            size_of::<SockAddrIn>() as i32,
        ) != 0
        {
            let err = WSAGetLastError();
            closesocket(raw);
            return Err(std::io::Error::from_raw_os_error(err));
        }
        if listen(raw, 1) != 0 {
            let err = WSAGetLastError();
            closesocket(raw);
            return Err(std::io::Error::from_raw_os_error(err));
        }
        let listener = TcpListener::from_raw_socket(raw as RawSocket);
        listener.set_nonblocking(true)?;
        Ok(listener)
    }
}

#[cfg(windows)]
fn accept_timeout(listener: &TcpListener) -> std::io::Result<(TcpStream, std::net::SocketAddr)> {
    let deadline = Instant::now() + ACCEPT_TIMEOUT;
    loop {
        match listener.accept() {
            Ok(pair) => {
                pair.0.set_nonblocking(false)?;
                return Ok(pair);
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                if Instant::now() >= deadline {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::TimedOut,
                        "accept timed out",
                    ));
                }
                thread::sleep(Duration::from_millis(10));
            }
            Err(e) => return Err(e),
        }
    }
}

#[cfg(windows)]
fn measure_over_tunnel(adb: &Adb, serial: &str, seconds: f64, out: &mut LinkResult) {
    let listener = match bind_listener(PROBE_PORT) {
        Ok(l) => l,
        Err(e) => {
            out.error = format!("监听端口 {PROBE_PORT} 失败: {e}");
            return;
        }
    };
    let child = match spawn_sender(adb.exe(), serial, PROBE_PORT) {
        Ok(c) => c,
        Err(e) => {
            out.error = format!("启动 adb shell 失败: {e}");
            return;
        }
    };
    let mut child = ChildGuard(Some(child));
    let accepted = accept_timeout(&listener);
    drop(listener);
    let (stream, _addr) = match accepted {
        Ok(pair) => pair,
        Err(e) => {
            out.error = if e.kind() == std::io::ErrorKind::TimedOut {
                "手机没有回连（reverse 隧道不通）".to_string()
            } else {
                format!("接受回连失败: {e}")
            };
            child.kill_now();
            return;
        }
    };
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawSocket;
        const IPPROTO_TCP: i32 = 6;
        const TCP_NODELAY: i32 = 1;
        const SOL_SOCKET: i32 = 0xffff;
        const SO_SNDBUF: i32 = 0x1001;
        #[link(name = "ws2_32")]
        extern "system" {
            fn setsockopt(
                s: usize,
                level: i32,
                optname: i32,
                optval: *const std::ffi::c_void,
                optlen: i32,
            ) -> i32;
        }
        unsafe {
            let s = stream.as_raw_socket() as usize;
            let flag: i32 = 1;
            let _ = setsockopt(
                s,
                IPPROTO_TCP,
                TCP_NODELAY,
                (&flag as *const i32).cast(),
                std::mem::size_of::<i32>() as i32,
            );
            let buf: i32 = SEND_BUFFER_BYTES;
            let _ = setsockopt(
                s,
                SOL_SOCKET,
                SO_SNDBUF,
                (&buf as *const i32).cast(),
                std::mem::size_of::<i32>() as i32,
            );
        }
    }
    let mut writer = stream;
    let chunk = vec![0x5au8; CHUNK_SIZE];
    let start = Instant::now();
    let mut sent: u64 = 0;
    while start.elapsed().as_secs_f64() < seconds && sent < MAX_SEND_BYTES {
        if let Err(e) = writer.write_all(&chunk) {
            out.error = format!("链路中断: {e}");
            break;
        }
        sent += CHUNK_SIZE as u64;
    }
    out.sent = sent;
    let _ = writer.shutdown(Shutdown::Write);
    drop(writer);

    // The phone reports its byte count as `wc -c` output on the adb shell's
    // stdout, NOT over the probe socket.  The old Python host read it through
    // `proc.communicate()`; reading the socket here always came up empty.
    let mut child = match child.0.take() {
        Some(c) => c,
        None => {
            out.error = "adb shell 进程意外退出".to_string();
            return;
        }
    };
    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    let mut stdout = child.stdout.take();
    let pump = thread::spawn(move || {
        let mut acc: Vec<u8> = Vec::new();
        if let Some(s) = stdout.as_mut() {
            let _ = s.read_to_end(&mut acc);
        }
        let _ = tx.send(acc);
    });
    let recv = match rx.recv_timeout(DRAIN_LIMIT) {
        Ok(data) => Some(data),
        Err(_) => {
            let _ = child.kill();
            let _ = child.wait();
            rx.recv_timeout(Duration::from_secs(5)).ok()
        }
    };
    let _ = child.kill();
    let _ = child.wait();
    drop(pump);
    let elapsed = start.elapsed().as_secs_f64().max(1e-6);
    match recv.as_deref().and_then(parse_count) {
        Some(n) if n > 0 => {
            out.verified = true;
            out.bytes = n;
            out.seconds = elapsed;
            out.mb_per_s = n as f64 / 1048576.0 / elapsed;
            out.mbps = (n as f64 * 8.0) / 1048576.0 / elapsed;
        }
        _ => {
            out.error =
                "手机没有回报收到多少字节（链路拥塞或隧道中断），本次测速不可信".to_string();
        }
    }
}

#[cfg(not(windows))]
fn measure_over_tunnel(_adb: &Adb, _serial: &str, _seconds: f64, out: &mut LinkResult) {
    out.error = "仅支持 Windows".to_string();
}

/// Measure the USB link to `serial` over a reverse port tunnel.
///
/// Mirrors `host_linkspeed.measure`: requires toybox `nc` on the device, sets
/// up `adb reverse tcp:27199`, streams 64 KiB chunks of 0x5a for `seconds`,
/// then reads the device-side `wc -c` count. Never logs; expects `adb` to
/// resolve its own executable (the caller builds it from the program root).
pub fn linkspeed_measure(adb: &Adb, serial: &str, seconds: f64) -> LinkResult {
    let mut out = LinkResult::default();
    let cancel = CancelToken::new();
    let probe = adb.run(
        serial,
        vec![
            OsString::from("shell"),
            OsString::from("toybox"),
            OsString::from("nc"),
            OsString::from("--help"),
        ],
        PROBE_TIMEOUT,
        &cancel,
    );
    match probe {
        Ok(o) => {
            if o.code != Some(0) && !o.text.to_lowercase().contains("usage") {
                out.error = "手机上没有 toybox nc，无法测速".to_string();
                return out;
            }
        }
        Err(e) => {
            out.error = format!("adb 执行失败: {e}");
            return out;
        }
    }
    if let Err(e) = adb.reverse(serial, PROBE_PORT, PROBE_PORT, &cancel) {
        let _ = adb.reverse_remove(serial, PROBE_PORT, &cancel);
        out.error = format!("adb reverse 失败: {e}");
        return out;
    }
    measure_over_tunnel(adb, serial, seconds, &mut out);
    let _ = adb.reverse_remove(serial, PROBE_PORT, &cancel);
    out.ok = out.error.is_empty() && out.verified;
    out
}

/// Measure, log the old summary lines through `log`, and return the verified result or the error.
pub fn measure(
    adb: &Adb,
    serial: &str,
    seconds: f64,
    log: &dyn Fn(&str),
) -> Result<LinkspeedResult, String> {
    let r = linkspeed_measure(adb, serial, seconds);
    if r.ok {
        log(&format!(
            "链路实测: {:.2} MB/s = {:.1} Mbps（手机收到 {:.1} MB / {:.1}s）",
            r.mb_per_s,
            r.mbps,
            r.bytes as f64 / 1048576.0,
            r.seconds
        ));
        Ok(LinkspeedResult {
            mbps: r.mbps,
            mb_per_s: r.mb_per_s,
            bytes: r.bytes,
            seconds: r.seconds,
            verified: r.verified,
        })
    } else {
        if !r.verified && r.sent > 0 {
            log(&format!(
                "测速失败: 发出 {:.1} MB，手机未回报接收量",
                r.sent as f64 / 1048576.0
            ));
        }
        Err(r.error)
    }
}

/// Old i18n verdict text for a measured speed (`lang` is `"zh"` or `"en"`).
pub fn verdict(lang: &str, mbps: f64) -> &'static str {
    let en = lang == "en";
    if mbps.is_nan() || mbps <= 0.0 {
        return if en { "Unknown" } else { "未知" };
    }
    if mbps < 15.0 {
        return if en {
            "USB 1.1 full-speed cable (a different cable is much faster)"
        } else {
            "USB 1.1 全速线缆（换一根数据线可大幅提速）"
        };
    }
    if mbps < 60.0 {
        return if en {
            "USB 1.1/2.0 full speed (low -- a better cable or port helps)"
        } else {
            "USB 1.1/2.0 全速（偏低，换线或换口更好）"
        };
    }
    if mbps < 400.0 {
        return if en {
            "USB 2.0 high speed"
        } else {
            "USB 2.0 高速"
        };
    }
    if en {
        "USB 3.x class"
    } else {
        "USB 3.x 级别"
    }
}

/// Task-brief signature: `linkspeed_verdict(mbps, lang)`.
pub fn linkspeed_verdict(mbps: f64, lang: &str) -> String {
    verdict(lang, mbps).to_string()
}

/// Suggested bitrate cap from a measured link speed: `max(2, int(mbps * 0.75))`.
pub fn suggested_cap(mbps: f64) -> u32 {
    let cap = (mbps * 0.75).floor();
    if cap.is_nan() || cap <= 2.0 {
        2
    } else if cap > f64::from(u32::MAX) {
        u32::MAX
    } else {
        cap as u32
    }
}

// ---------------------------------------------------------------------------
// Bundled USB driver installer (ported from host_adb.install_usb_driver)
// ---------------------------------------------------------------------------

/// Where to get the Google USB driver when this build does not bundle it.
pub const DRIVER_URL: &str = "https://developer.android.com/studio/run/win-usb";

#[cfg(windows)]
fn pnputil_path() -> PathBuf {
    let root = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:\\Windows"));
    let full = root.join("System32").join("pnputil.exe");
    if full.is_file() {
        full
    } else {
        PathBuf::from("pnputil.exe")
    }
}

#[cfg(not(windows))]
fn pnputil_path() -> PathBuf {
    PathBuf::from("pnputil.exe")
}

/// Run pnputil hidden; returns (exit code, spawn/timeout detail).
fn run_pnputil(inf: &Path) -> (Option<i32>, Option<String>) {
    let mut cmd = Command::new(pnputil_path());
    cmd.arg("/add-driver").arg(inf).arg("/install");
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return (None, Some(e.to_string())),
    };
    let deadline = Instant::now() + Duration::from_secs(120);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return (status.code(), None),
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return (None, Some("timed out after 120s".to_string()));
                }
                thread::sleep(Duration::from_millis(50));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return (None, Some(e.to_string()));
            }
        }
    }
}

/// Install the bundled USB driver from `<root>/tools/usb_driver` via pnputil.
///
/// Returns `(true, message)` when Windows accepted it (exit 0 or 3010), or
/// `(false, message)` with an honest reason (including `DRIVER_URL` when the
/// driver is not bundled). No UAC elevation is attempted: the app is elevated.
pub fn usb_driver_install(root: &Path, lang: &str) -> (bool, String) {
    let en = lang == "en";
    let dir = root.join("tools").join("usb_driver");
    if !dir.is_dir() {
        return (
            false,
            if en {
                format!("This build does not bundle the USB driver (licensing), so download and install it from here: {DRIVER_URL}")
            } else {
                format!("本程序没有随包提供 USB 驱动（授权原因），请从这里下载安装：{DRIVER_URL}")
            },
        );
    }
    let inf = dir.join("android_winusb.inf");
    if !inf.is_file() {
        return (
            false,
            if en {
                format!(
                    "The bundled driver folder has no android_winusb.inf: {}",
                    dir.display()
                )
            } else {
                format!("随包驱动目录里没有 android_winusb.inf：{}", dir.display())
            },
        );
    }
    match run_pnputil(&inf) {
        (Some(0), _) | (Some(3010), _) => (
            true,
            if en {
                "Installed the bundled USB driver -- unplug and replug the cable when it finishes"
                    .to_string()
            } else {
                "已安装随包 USB 驱动，装完请重新插拔数据线".to_string()
            },
        ),
        (Some(n), _) => (
            false,
            if en {
                format!("The driver was not installed (pnputil exit code {n})")
            } else {
                format!("驱动没有安装（pnputil 退出码 {n}）")
            },
        ),
        (None, detail) => {
            let detail = detail.unwrap_or_else(|| "unknown error".to_string());
            (
                false,
                if en {
                    format!("The driver was not installed (could not run pnputil: {detail})")
                } else {
                    format!("驱动没有安装（pnputil 没能运行：{detail}）")
                },
            )
        }
    }
}

/// Lead wiring helper: Chinese success message as `Ok`, failure message as `Err`.
pub fn install_usb_driver(root: &Path) -> Result<String, String> {
    let (ok, msg) = usb_driver_install(root, "zh");
    if ok {
        Ok(msg)
    } else {
        Err(msg)
    }
}

// ---------------------------------------------------------------------------
// Shell helpers and GUI worker entry points
// ---------------------------------------------------------------------------

fn open_path(target: &str) {
    let _ = dx_core::win::shell_open(target);
}

/// Cursor drawing diagnostics (`cursorCheck` button).
///
/// Emits the old surrounding log lines and opens the report folder; the report
/// itself is silent.
pub(crate) fn task_cursor_check(ctx: Ctx) {
    ctx.log("info", "—— 光标绘制检测 ——");
    ctx.log(
        "info",
        "  正在读取这台机器上的系统光标（不会换掉你正在用的光标）…",
    );
    let streaming = ctx.streaming();
    let log_lines = ctx.recent_log_lines(400);
    match generate_cursor_report(
        &ctx.data_dir,
        &log_lines,
        streaming,
        dx_core::VERSION,
        ctx.lang,
    ) {
        Ok(path) => {
            if ctx.lang == "en" {
                ctx.log(
                    "info",
                    &format!("  Cursor report written: {}", path.display()),
                );
            } else {
                ctx.log("info", &format!("  光标绘制报告已生成：{}", path.display()));
            }
            ctx.log(
                "ok",
                "  把这个 zip 发给开发者，就能看出光标为什么显示异常。",
            );
            if !ctx.headless {
                if let Some(dir) = path.parent() {
                    open_path(&dir.to_string_lossy());
                }
            }
            ctx.log("info", "—— 检测结束 ——");
        }
        Err(err) => {
            ctx.log("err", &err);
            ctx.log("err", "  报告没写出来，请把上面的提示一起发回。");
        }
    }
}

/// USB link speed probe (`linkspeed` button).
///
/// Logs everything the old webui handler logged, including the measurement
/// summary lines and the automatic bitrate cap adjustment.
pub(crate) fn task_linkspeed(ctx: Ctx) {
    let adb = match ctx.adb() {
        Ok(adb) => adb,
        Err(e) => {
            ctx.log("err", &format!("链路测速失败: {e}"));
            return;
        }
    };
    let cancel = CancelToken::new();
    let listing = match adb.devices(&cancel) {
        Ok(listing) => listing,
        Err(e) => {
            ctx.log("err", &format!("链路测速失败: {e}"));
            return;
        }
    };
    let device = match listing.devices.into_iter().find(|d| d.state == "device") {
        Some(d) => d,
        None => {
            ctx.log("err", "没有可用的安卓设备，先插好数据线");
            return;
        }
    };
    if ctx.streaming() {
        ctx.log("err", "投屏正在进行，测速结果会偏低，建议先停止投屏再测。");
    }
    let serial = device.serial;
    ctx.log(
        "info",
        &format!("正在测量 {serial} 的 USB 链路（约 6 秒）…"),
    );
    let log = |line: &str| ctx.log("info", line);
    match measure(&adb, &serial, 6.0, &log) {
        Ok(r) => {
            let v = verdict(ctx.lang, r.mbps);
            let cap = suggested_cap(r.mbps);
            ctx.log(
                "ok",
                &format!(
                    "链路 {:.1} Mbps（{}）→ 建议码率上限不超过 {} Mbps",
                    r.mbps, v, cap
                ),
            );
            // The GUI thread applies the cap and logs the downgrade once,
            // after settings have been saved (see pump_bitrate_cap).
            let _ = ctx.apply_bitrate_cap(cap);
        }
        Err(e) => {
            ctx.log("err", &format!("链路测速失败: {e}"));
        }
    }
}

/// Bundled USB driver installer (`installUsbDriver` button).
pub(crate) fn task_install_usb_driver(ctx: Ctx) {
    let (ok, msg) = usb_driver_install(&ctx.root, ctx.lang);
    if ok {
        ctx.log("info", &msg);
    } else {
        ctx.log("err", &msg);
        ctx.log(
            "info",
            "  先试试这个：手机下拉通知栏，把「USB 用途」改成「传输文件 / MTP」，Windows 多半会自己把驱动装上。",
        );
        if !ctx.headless {
            open_path(DRIVER_URL);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dx_device::adb::AdbConfig;
    use dx_device::transport::{FakeReply, FakeTransport};
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;

    static NEXT_TEMP: AtomicU32 = AtomicU32::new(0);

    struct TempTree {
        path: PathBuf,
    }

    impl TempTree {
        fn new(tag: &str) -> Self {
            let n = NEXT_TEMP.fetch_add(1, Ordering::SeqCst);
            let path =
                std::env::temp_dir().join(format!("dx-tools-{tag}-{}-{n}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            TempTree { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempTree {
        fn drop(&mut self) {
            if std::env::var_os("DX_KEEP_TEMP").is_none() {
                let _ = fs::remove_dir_all(&self.path);
            }
        }
    }

    fn bgra(w: usize, h: usize, b: u8, g: u8, r: u8, a: u8) -> Vec<u8> {
        let mut px = vec![0u8; w * h * 4];
        for i in 0..w * h {
            px[i * 4] = b;
            px[i * 4 + 1] = g;
            px[i * 4 + 2] = r;
            px[i * 4 + 3] = a;
        }
        px
    }

    #[allow(clippy::too_many_arguments)]
    fn fill_rect(
        px: &mut [u8],
        w: usize,
        x0: usize,
        y0: usize,
        x1: usize,
        y1: usize,
        b: u8,
        g: u8,
        r: u8,
        a: u8,
    ) {
        for y in y0..y1 {
            for x in x0..x1 {
                let i = (y * w + x) * 4;
                px[i] = b;
                px[i + 1] = g;
                px[i + 2] = r;
                px[i + 3] = a;
            }
        }
    }

    fn alpha_at(px: &[u8], w: usize, x: usize, y: usize) -> u8 {
        px[(y * w + x) * 4 + 3]
    }

    #[test]
    fn cursor_thin_arrow_is_kept() {
        let (w, h) = (16usize, 16usize);
        let mut px = vec![0u8; w * h * 4];
        for k in 0..10 {
            let i = (k * w + k) * 4;
            px[i] = 255;
            px[i + 1] = 255;
            px[i + 2] = 255;
            px[i + 3] = 255;
        }
        let original = px.clone();
        let res = cursor_analyse(w, h, &mut px, false);
        assert_eq!(res.mode, MODE_KEEP);
        assert_eq!(res.why, "an ordinary cursor: thin, so drawn as it is");
        assert_eq!(res.opaque, 10);
        assert_eq!(res.bbox, Some((0, 0, 9, 9)));
        assert_eq!(px, original);
    }

    #[test]
    fn cursor_light_slab_is_fixed() {
        let (w, h) = (8usize, 8usize);
        let mut px = bgra(w, h, 0xE0, 0xE0, 0xE0, 255);
        fill_rect(&mut px, w, 3, 3, 5, 5, 0, 0, 255, 255);
        let original = px.clone();
        let mut dry = px.clone();
        let dry_res = cursor_analyse(w, h, &mut dry, false);
        assert_eq!(dry, original);
        assert_eq!(dry_res.mode, MODE_FIXED);
        assert_eq!(dry_res.cleared, 60);
        assert_eq!(dry_res.kept, 4);
        assert!(!dry_res.inverted);
        assert_eq!(dry_res.bg, "#E0E0E0");
        assert_eq!(dry_res.why, "the slab was removed and the glyph kept");
        assert_eq!(dry_res.size_ratio, 1.0);
        assert_eq!(dry_res.fill_ratio, 1.0);
        let res = cursor_analyse(w, h, &mut px, true);
        assert_eq!(res.mode, MODE_FIXED);
        assert_eq!(alpha_at(&px, w, 0, 0), 0);
        assert_eq!(alpha_at(&px, w, 3, 3), 255);
        let i = (3 * w + 3) * 4;
        assert_eq!((px[i], px[i + 1], px[i + 2]), (0, 0, 255));
    }

    #[test]
    fn cursor_dark_slab_glyph_is_inverted() {
        let (w, h) = (8usize, 8usize);
        let mut px = bgra(w, h, 0x20, 0x20, 0x20, 255);
        fill_rect(&mut px, w, 2, 2, 4, 4, 255, 255, 255, 255);
        let res = cursor_analyse(w, h, &mut px, true);
        assert_eq!(res.mode, MODE_FIXED);
        assert!(res.inverted);
        assert_eq!(res.bg, "#202020");
        assert_eq!(res.kept, 4);
        assert_eq!(res.cleared, 60);
        assert_eq!(alpha_at(&px, w, 2, 2), 255);
        let i = (2 * w + 2) * 4;
        assert_eq!((px[i], px[i + 1], px[i + 2]), (0, 0, 0));
        assert_eq!(alpha_at(&px, w, 7, 7), 0);
    }

    #[test]
    fn cursor_solid_slab_is_dropped() {
        let (w, h) = (8usize, 8usize);
        let mut px = bgra(w, h, 0x80, 0x80, 0x80, 255);
        let res = cursor_analyse(w, h, &mut px, true);
        assert_eq!(res.mode, MODE_DROP);
        assert_eq!(res.kept, 0);
        assert_eq!(res.cleared, 64);
        assert_eq!(res.why, "one solid slab with no glyph in it: not drawn");
        assert!(px.chunks_exact(4).all(|p| p[3] == 0));
    }

    #[test]
    fn cursor_noalpha_slab_gets_alpha_and_slab_removed() {
        let (w, h) = (8usize, 8usize);
        let mut px = bgra(w, h, 0x20, 0x20, 0x20, 0);
        fill_rect(&mut px, w, 2, 2, 4, 4, 255, 255, 255, 0);
        let res = cursor_analyse(w, h, &mut px, true);
        assert!(res.noalpha);
        assert_eq!(res.opaque, 64);
        assert_eq!(res.mode, MODE_FIXED);
        assert!(res.inverted);
        assert_eq!(res.cleared, 60);
        assert_eq!(res.kept, 4);
        assert_eq!(alpha_at(&px, w, 2, 2), 255);
        assert_eq!(alpha_at(&px, w, 7, 7), 0);
    }

    #[test]
    fn cursor_too_small_is_kept_unanalysed() {
        let mut px = vec![255u8; 2 * 2 * 4];
        let res = cursor_analyse(2, 2, &mut px, true);
        assert_eq!(res.mode, MODE_KEEP);
        assert_eq!(res.why, "the shape is too small to judge");
        assert_eq!(res.bbox, None);
        assert_eq!(res.opaque, 0);
    }

    #[test]
    fn round_py_is_half_even() {
        assert_eq!(round_py(0.5, 0), 0.0);
        assert_eq!(round_py(1.5, 0), 2.0);
        assert_eq!(round_py(2.5, 0), 2.0);
        assert_eq!(round_py(0.375, 2), 0.38);
        assert_eq!(round_py(0.625, 2), 0.62);
        assert_eq!(round_py(0.875, 2), 0.88);
    }

    #[test]
    fn crc32_matches_known_vector() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b""), 0);
    }

    #[test]
    fn local_stamp_formats_zip_name_and_dos_fields() {
        let s = local_stamp("2026-12-20 14:03:27");
        assert_eq!(s.stamp, "20261220-140327");
        assert_eq!(s.dos_time, (14 << 11) | (3 << 5) | 13);
        assert_eq!(s.dos_date, ((2026 - 1980) << 9) | (12 << 5) | 20);
    }

    #[test]
    fn bmp24_is_valid_and_bottom_up() {
        let w = 2usize;
        let h = 2usize;
        let mut px = vec![0u8; w * h * 4];
        px[0] = 10;
        px[1] = 20;
        px[2] = 30;
        px[3] = 255;
        let bmp = bmp24(w, h, &px);
        assert_eq!(&bmp[0..2], b"BM");
        let file_size = u32::from_le_bytes([bmp[2], bmp[3], bmp[4], bmp[5]]);
        assert_eq!(file_size as usize, bmp.len());
        assert_eq!(bmp.len(), 54 + 8 * 2);
        assert_eq!(u32::from_le_bytes([bmp[10], bmp[11], bmp[12], bmp[13]]), 54);
        assert_eq!(u32::from_le_bytes([bmp[14], bmp[15], bmp[16], bmp[17]]), 40);
        assert_eq!(i32::from_le_bytes([bmp[18], bmp[19], bmp[20], bmp[21]]), 2);
        assert_eq!(i32::from_le_bytes([bmp[22], bmp[23], bmp[24], bmp[25]]), 2);
        assert_eq!(u16::from_le_bytes([bmp[26], bmp[27]]), 1);
        assert_eq!(u16::from_le_bytes([bmp[28], bmp[29]]), 24);
        let last_row = 54 + 8;
        assert_eq!(&bmp[last_row..last_row + 3], &[10, 20, 30]);
        assert_eq!(&bmp[54..57], &[212, 208, 206]);
        assert_eq!(&bmp[last_row + 6..last_row + 8], &[0, 0]);
    }

    fn le16(data: &[u8], at: usize) -> usize {
        u16::from_le_bytes([data[at], data[at + 1]]) as usize
    }

    fn le32(data: &[u8], at: usize) -> u32 {
        u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]])
    }

    fn zip_entries(data: &[u8]) -> Vec<(String, Vec<u8>, u32)> {
        assert!(data.len() >= 22);
        let eocd = data.len() - 22;
        assert_eq!(&data[eocd..eocd + 4], b"PK\x05\x06");
        let count = le16(data, eocd + 10);
        let cd_size = le32(data, eocd + 12) as usize;
        let cd_offset = le32(data, eocd + 16) as usize;
        assert_eq!(cd_offset + cd_size, eocd);
        let mut pos = cd_offset;
        let mut out = Vec::new();
        for _ in 0..count {
            assert_eq!(&data[pos..pos + 4], b"PK\x01\x02");
            let crc = le32(data, pos + 16);
            let csize = le32(data, pos + 20) as usize;
            let usize_ = le32(data, pos + 24) as usize;
            let namelen = le16(data, pos + 28);
            let extralen = le16(data, pos + 30);
            let commentlen = le16(data, pos + 32);
            let offset = le32(data, pos + 42) as usize;
            let name = String::from_utf8(data[pos + 46..pos + 46 + namelen].to_vec()).unwrap();
            pos += 46 + namelen + extralen + commentlen;
            assert_eq!(&data[offset..offset + 4], b"PK\x03\x04");
            assert_eq!(le16(data, offset + 6) & 0x0800, 0x0800);
            assert_eq!(le16(data, offset + 8), 0);
            let lcrc = le32(data, offset + 14);
            let lcsize = le32(data, offset + 18) as usize;
            let lusize = le32(data, offset + 22) as usize;
            let lnamelen = le16(data, offset + 26);
            let lextralen = le16(data, offset + 28);
            let lname =
                String::from_utf8(data[offset + 30..offset + 30 + lnamelen].to_vec()).unwrap();
            assert_eq!(lname, name);
            assert_eq!(lcrc, crc);
            assert_eq!(lcsize, csize);
            assert_eq!(lusize, usize_);
            let start = offset + 30 + lnamelen + lextralen;
            let body = data[start..start + csize].to_vec();
            assert_eq!(crc32(&body), crc);
            assert_eq!(body.len(), usize_);
            out.push((name, body, crc));
        }
        out
    }

    fn zip_entry(data: &[u8], wanted: &str) -> Option<Vec<u8>> {
        zip_entries(data)
            .into_iter()
            .find(|(name, _, _)| name == wanted)
            .map(|(_, body, _)| body)
    }

    #[test]
    fn zip_store_archive_is_well_formed() {
        let entries = vec![
            ("report.txt".to_string(), b"hello".to_vec()),
            ("shapes/arrow-32x32.bgra".to_string(), vec![7u8; 10]),
        ];
        let zip = build_zip(&entries, 0x701b, 0x5d94);
        assert_eq!(&zip[0..4], b"PK\x03\x04");
        let parsed = zip_entries(&zip);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].0, "report.txt");
        assert_eq!(parsed[0].1, b"hello");
        assert_eq!(parsed[1].0, "shapes/arrow-32x32.bgra");
        assert_eq!(parsed[1].1, vec![7u8; 10]);
        assert_eq!(le16(&zip, 6), 0x0800);
        assert_eq!(le16(&zip, 8), 0);
        assert_eq!(le16(&zip, 10), 0x701b);
        assert_eq!(le16(&zip, 12), 0x5d94);
    }

    fn sample_analysis(mode: u8) -> CursorAnalysis {
        CursorAnalysis {
            width: 32,
            height: 32,
            mode,
            opaque: 0,
            empty: 0,
            noalpha: false,
            bbox: None,
            size_ratio: 0.0,
            fill_ratio: 0.0,
            bg: String::new(),
            cleared: 0,
            kept: 0,
            inverted: false,
            why: String::new(),
        }
    }

    #[test]
    fn cursor_row_matches_old_layout() {
        let keep = sample_analysis(MODE_KEEP);
        assert_eq!(
            format_cursor_row("arrow", 32, 32, (0, 0), true, &keep),
            "arrow        32x32 hotspot 0,0  单色位图    判定=普通光标，原样显示 (passes through)"
        );
        let mut fixed = sample_analysis(MODE_FIXED);
        fixed.bg = "#E0E0E0".to_string();
        fixed.why = "the slab was removed and the glyph kept".to_string();
        assert_eq!(
            format_cursor_row("pen", 32, 16, (7, 0), false, &fixed),
            "pen          32x16 hotspot 7,0  彩色位图  rgb#E0E0E0  判定=底板已抠掉，只留笔画 (backdrop removed)，the slab was removed and the glyph kept"
        );
        let mut dropped = sample_analysis(MODE_DROP);
        dropped.why = "one solid slab with no glyph in it: not drawn".to_string();
        let row = format_cursor_row("pen", 32, 16, (7, 0), false, &dropped);
        assert!(row.contains("判定=整块没有笔画，不画 (nothing left, not drawn)，one solid slab"));
    }

    #[test]
    fn report_text_is_crlf_with_old_sections() {
        let rows = vec![
            "arrow        32x32 hotspot 0,0  单色位图    判定=普通光标，原样显示 (passes through)"
                .to_string(),
        ];
        let system = vec![
            "Windows: Windows-11-10.0.26100-SP0".to_string(),
            "dpi: 96 (100%)".to_string(),
        ];
        let text = render_report("2026-12-20 14:03:27", "3.1.0", true, &system, &rows);
        assert!(text.ends_with("\r\n"));
        let bytes = text.as_bytes();
        for (i, &b) in bytes.iter().enumerate() {
            if b == 10 {
                assert!(i > 0 && bytes[i - 1] == 13, "bare LF at {i}");
            }
        }
        assert!(text.contains("DroidExtend 光标绘制报告 / cursor report\r\n生成时间 generated: 2026-12-20 14:03:27\r\nDroidExtend: 3.1.0\r\n\r\n"));
        assert!(text.contains("Windows: Windows-11-10.0.26100-SP0\r\ndpi: 96 (100%)\r\nstreaming: yes\r\nnote: 本报告由「光标绘制检测」按钮生成；只读取系统光标位图，不会改动系统设置。\r\n\r\n"));
        assert!(text.contains("每种系统光标（原始 / 处理之后两张图在 shapes/ 里）:\r\n\r\n"));
        assert!(text.contains("读数说明：\r\n  底板已抠掉 = 采集器认出这一块实心颜色是底板，把它去掉，只画光标本身。\r\n"));
        assert!(text.contains("  如果某个光标在平板上的样子仍然不对，请附一张手机拍的屏幕照片。"));
        let quiet = render_report("2026-12-20 14:03:27", "3.1.0", false, &[], &[]);
        assert!(quiet.contains("streaming: no\r\n"));
    }

    #[test]
    fn linkspeed_verdict_thresholds_zh_en() {
        assert_eq!(linkspeed_verdict(0.0, "zh"), "未知");
        assert_eq!(linkspeed_verdict(-3.0, "en"), "Unknown");
        assert_eq!(linkspeed_verdict(f64::NAN, "zh"), "未知");
        assert_eq!(
            linkspeed_verdict(14.99, "zh"),
            "USB 1.1 全速线缆（换一根数据线可大幅提速）"
        );
        assert_eq!(
            linkspeed_verdict(14.99, "en"),
            "USB 1.1 full-speed cable (a different cable is much faster)"
        );
        assert_eq!(
            linkspeed_verdict(15.0, "zh"),
            "USB 1.1/2.0 全速（偏低，换线或换口更好）"
        );
        assert_eq!(
            linkspeed_verdict(15.0, "en"),
            "USB 1.1/2.0 full speed (low -- a better cable or port helps)"
        );
        assert_eq!(
            linkspeed_verdict(59.9, "zh"),
            "USB 1.1/2.0 全速（偏低，换线或换口更好）"
        );
        assert_eq!(linkspeed_verdict(60.0, "zh"), "USB 2.0 高速");
        assert_eq!(linkspeed_verdict(60.0, "en"), "USB 2.0 high speed");
        assert_eq!(linkspeed_verdict(399.9, "zh"), "USB 2.0 高速");
        assert_eq!(linkspeed_verdict(400.0, "zh"), "USB 3.x 级别");
        assert_eq!(linkspeed_verdict(400.0, "en"), "USB 3.x class");
        assert_eq!(verdict("fr", 100.0), "USB 2.0 高速");
    }

    #[test]
    fn suggested_cap_is_max_two_and_75_percent() {
        assert_eq!(suggested_cap(0.0), 2);
        assert_eq!(suggested_cap(1.0), 2);
        assert_eq!(suggested_cap(2.0), 2);
        assert_eq!(suggested_cap(10.0), 7);
        assert_eq!(suggested_cap(100.0), 75);
        assert_eq!(suggested_cap(400.0), 300);
        assert_eq!(suggested_cap(f64::NAN), 2);
    }

    #[test]
    fn parse_count_reads_wc_output() {
        assert_eq!(parse_count(b"12345\n"), Some(12345));
        assert_eq!(parse_count(b"  wc: 4096\r\n"), Some(4096));
        assert_eq!(parse_count(b"12 34\n"), Some(34));
        assert_eq!(parse_count(b"no digits here\n"), None);
        assert_eq!(parse_count(b""), None);
    }

    fn fake_adb(replies: Vec<FakeReply>) -> (Adb, FakeTransport) {
        let transport = FakeTransport::new(replies);
        let adb = Adb::with_transport(
            Arc::new(transport.clone()),
            PathBuf::from("adb.exe"),
            AdbConfig::from_root("C:\\dx-test"),
        );
        (adb, transport)
    }

    fn call_args(call: &dx_device::transport::AdbCommand) -> Vec<String> {
        call.args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn linkspeed_missing_toybox_nc_fails_cleanly() {
        let (adb, transport) = fake_adb(vec![FakeReply::Output {
            code: Some(1),
            text: "toybox: unknown command nc\n".to_string(),
        }]);
        let r = linkspeed_measure(&adb, "SERIAL1", 1.0);
        assert!(!r.ok);
        assert!(!r.verified);
        assert_eq!(r.error, "手机上没有 toybox nc，无法测速");
        assert_eq!(r.sent, 0);
        let calls = transport.calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(
            call_args(&calls[0]),
            vec!["-s", "SERIAL1", "shell", "toybox", "nc", "--help"]
        );
    }

    #[test]
    fn linkspeed_reverse_failure_removes_tunnel_and_reports() {
        let (adb, transport) = fake_adb(vec![
            FakeReply::Output {
                code: Some(0),
                text: "usage: nc [-l] host port\n".to_string(),
            },
            FakeReply::Cancelled,
        ]);
        let r = linkspeed_measure(&adb, "SERIAL1", 0.2);
        assert!(!r.ok);
        assert!(
            r.error.starts_with("adb reverse 失败:"),
            "error was {}",
            r.error
        );
        let calls = transport.calls();
        assert_eq!(calls.len(), 3);
        assert_eq!(
            call_args(&calls[1]),
            vec!["-s", "SERIAL1", "reverse", "tcp:27199", "tcp:27199"]
        );
        assert_eq!(
            call_args(&calls[2]),
            vec!["-s", "SERIAL1", "reverse", "--remove", "tcp:27199"]
        );
    }

    #[test]
    fn measure_logs_nothing_when_probe_fails() {
        let (adb, _transport) = fake_adb(vec![FakeReply::Output {
            code: Some(127),
            text: "nc not found\n".to_string(),
        }]);
        let lines = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let sink = lines.clone();
        let log = move |line: &str| sink.lock().unwrap().push(line.to_string());
        let err = measure(&adb, "S1", 0.1, &log).unwrap_err();
        assert_eq!(err, "手机上没有 toybox nc，无法测速");
        assert!(lines.lock().unwrap().is_empty());
    }

    #[test]
    fn usb_driver_missing_dir_returns_old_message_without_pnputil() {
        let dir = TempTree::new("usb-missing");
        let (ok, msg) = usb_driver_install(dir.path(), "zh");
        assert!(!ok);
        assert_eq!(
            msg,
            format!("本程序没有随包提供 USB 驱动（授权原因），请从这里下载安装：{DRIVER_URL}")
        );
        let (ok, en) = usb_driver_install(dir.path(), "en");
        assert!(!ok);
        assert_eq!(
            en,
            format!("This build does not bundle the USB driver (licensing), so download and install it from here: {DRIVER_URL}")
        );
        assert_eq!(
            DRIVER_URL,
            "https://developer.android.com/studio/run/win-usb"
        );
        assert_eq!(install_usb_driver(dir.path()), Err(msg));
    }

    #[test]
    fn usb_driver_missing_inf_reports_folder() {
        let dir = TempTree::new("usb-noinf");
        let driver_dir = dir.path().join("tools").join("usb_driver");
        fs::create_dir_all(&driver_dir).unwrap();
        let (ok, msg) = usb_driver_install(dir.path(), "zh");
        assert!(!ok);
        assert_eq!(
            msg,
            format!(
                "随包驱动目录里没有 android_winusb.inf：{}",
                driver_dir.display()
            )
        );
        let (ok, en) = usb_driver_install(dir.path(), "en");
        assert!(!ok);
        assert_eq!(
            en,
            format!(
                "The bundled driver folder has no android_winusb.inf: {}",
                driver_dir.display()
            )
        );
    }

    #[test]
    fn cursor_report_error_messages_follow_language() {
        let dir = TempTree::new("report-err");
        let blocker = dir.path().join("blocker");
        fs::write(&blocker, b"x").unwrap();
        let zh = generate_cursor_report(&blocker, &[], false, "3.1.0", "zh").unwrap_err();
        assert!(zh.starts_with("  建不了目录 "), "zh error was {zh}");
        assert!(zh.contains("diagnostics"));
        let en = generate_cursor_report(&blocker, &[], false, "3.1.0", "en").unwrap_err();
        assert!(en.starts_with("  cannot create "), "en error was {en}");
    }

    #[test]
    fn cursor_report_smoke_writes_zip() {
        let dir = TempTree::new("report-smoke");
        let data = dir.path();
        fs::write(data.join("cursor-profile.json"), b"{\"shapes\":[]}").unwrap();
        let log = "[14:00:00] hello\n[14:00:01] world";
        let path = cursor_report(data, log, true).expect("cursor report should be written");
        assert!(path.is_file());
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with("cursor-report-"), "name {name}");
        assert!(name.ends_with(".zip"));
        assert_eq!(path.parent().unwrap(), data.join("diagnostics"));
        let bytes = fs::read(&path).unwrap();
        let entries = zip_entries(&bytes);
        let names: Vec<&str> = entries.iter().map(|(n, _, _)| n.as_str()).collect();
        assert!(names.contains(&"report.txt"));
        assert!(names.contains(&"profile.json"));
        assert!(names.contains(&"log.txt"));
        let report = String::from_utf8(zip_entry(&bytes, "report.txt").unwrap()).unwrap();
        assert!(report.contains("DroidExtend 光标绘制报告 / cursor report\r\n"));
        assert!(report.contains(&format!("DroidExtend: {}\r\n", dx_core::VERSION)));
        assert!(report.contains("streaming: yes\r\n"));
        assert!(report.contains(
            "note: 本报告由「光标绘制检测」按钮生成；只读取系统光标位图，不会改动系统设置。\r\n"
        ));
        assert!(report.contains("Windows: Windows-"));
        assert!(report.contains("build: "));
        assert!(report.contains("machine: "));
        assert!(report.contains("dpi: "));
        assert!(report.contains("读数说明：\r\n"));
        let verdict_rows = report.lines().filter(|l| l.contains("判定=")).count();
        assert_eq!(verdict_rows, 15, "report rows:\n{report}");
        // The live system cursor bitmaps differ between machines (hotspot, colour
        // mask, or even size), so only check the layout contract here; the exact
        // row text is covered by the synthetic tests above.
        let dims_of = |kind: &str| -> (usize, usize) {
            let row = report
                .lines()
                .find(|l| l.starts_with(kind) && l.contains("判定="))
                .unwrap_or_else(|| panic!("no {kind} row in report:\n{report}"));
            assert!(row.contains(" hotspot "), "{kind} row: {row}");
            assert!(row.contains("位图"), "{kind} row: {row}");
            assert!(
                row.contains("判定=普通光标，原样显示 (passes through)")
                    || row.contains("判定=底板已抠掉，只留笔画 (backdrop removed)")
                    || row.contains("判定=整块没有笔画，不画 (nothing left, not drawn)"),
                "{kind} row verdict: {row}"
            );
            let dims = row
                .trim_start_matches(kind)
                .split_whitespace()
                .next()
                .unwrap();
            let (w, h) = dims.split_once('x').unwrap();
            (w.parse().unwrap(), h.parse().unwrap())
        };
        let (aw, ah) = dims_of("arrow");
        assert_eq!(
            zip_entry(&bytes, &format!("shapes/arrow-{aw}x{ah}.bgra"))
                .unwrap()
                .len(),
            aw * ah * 4
        );
        let bmp_len = |w: usize, h: usize| 14 + 40 + (w * 3).div_ceil(4) * 4 * h;
        for suffix in ["-raw.bmp", "-fixed.bmp"] {
            let name = format!("shapes/arrow-{aw}x{ah}{suffix}");
            assert_eq!(
                zip_entry(&bytes, &name).unwrap().len(),
                bmp_len(aw, ah),
                "{name}"
            );
        }
        let (pw, ph) = dims_of("pen");
        let pen_raw = format!("shapes/pen-{pw}x{ph}-raw.bmp");
        assert_eq!(
            zip_entry(&bytes, &pen_raw).unwrap().len(),
            bmp_len(pw, ph),
            "{pen_raw}"
        );
        assert_eq!(
            zip_entry(&bytes, "profile.json").unwrap(),
            b"{\"shapes\":[]}"
        );
        assert_eq!(zip_entry(&bytes, "log.txt").unwrap(), log.as_bytes());
    }

    #[test]
    fn cursor_report_without_extra_files_omits_profile_and_log() {
        let dir = TempTree::new("report-bare");
        let data = dir.path();
        let path = cursor_report(data, "", false).expect("cursor report should be written");
        let bytes = fs::read(&path).unwrap();
        let entries = zip_entries(&bytes);
        let names: Vec<&str> = entries.iter().map(|(n, _, _)| n.as_str()).collect();
        assert!(names.contains(&"report.txt"));
        assert!(!names.contains(&"profile.json"));
        assert!(!names.contains(&"log.txt"));
        let report = String::from_utf8(zip_entry(&bytes, "report.txt").unwrap()).unwrap();
        assert!(report.contains("streaming: no\r\n"));
    }
}
