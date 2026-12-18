//! Minimal Win32 FFI used by `dx-input`: display geometry, mouse injection,
//! cursor queries, double-click time and cryptographic randomness.
//!
//! This is the only module in the crate that allows `unsafe`; every layout
//! that Windows writes into is checked with a compile-time size assertion.
#![allow(unsafe_code)]

use std::ffi::{c_void, OsStr};
use std::mem::{size_of, zeroed};
use std::os::windows::ffi::OsStrExt;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use dx_protocol::touch::ScreenRect;

const INPUT_MOUSE: u32 = 0;
const ENUM_CURRENT_SETTINGS: u32 = 0xFFFF_FFFF;
const SM_XVIRTUALSCREEN: i32 = 76;
const SM_YVIRTUALSCREEN: i32 = 77;
const SM_CXVIRTUALSCREEN: i32 = 78;
const SM_CYVIRTUALSCREEN: i32 = 79;
const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 2;
const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: isize = -4;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

/// `MOUSEINPUT` from `winapi`: 32 bytes on x64, 24 bytes on x86.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct MouseInput {
    dx: i32,
    dy: i32,
    mouse_data: u32,
    dw_flags: u32,
    time: u32,
    dw_extra_info: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
union InputUnion {
    mi: MouseInput,
}

/// `INPUT` from `winapi`: 40 bytes on x64, 28 bytes on x86.
#[repr(C)]
#[derive(Clone, Copy)]
struct Input {
    type_: u32,
    u: InputUnion,
}

/// `DEVMODEW` (same layout as `dx-display`'s copy; 220 bytes).
#[repr(C)]
#[derive(Clone, Copy)]
struct DevModeW {
    dm_device_name: [u16; 32],
    dm_spec_version: u16,
    dm_driver_version: u16,
    dm_size: u16,
    dm_driver_extra: u16,
    dm_fields: u32,
    dm_position_x: i32,
    dm_position_y: i32,
    dm_display_orientation: u32,
    dm_display_fixed_output: u32,
    dm_color: i16,
    dm_duplex: i16,
    dm_y_resolution: i16,
    dm_tto_option: i16,
    dm_collate: i16,
    dm_form_name: [u16; 32],
    dm_log_pixels: u16,
    dm_bits_per_pel: u32,
    dm_pels_width: u32,
    dm_pels_height: u32,
    dm_display_flags: u32,
    dm_display_frequency: u32,
    dm_icm_method: u32,
    dm_icm_intent: u32,
    dm_media_type: u32,
    dm_dither_type: u32,
    dm_reserved1: u32,
    dm_reserved2: u32,
    dm_panning_width: u32,
    dm_panning_height: u32,
}

// Sizes that Windows writes to; a mismatch corrupts memory instead of failing.
#[cfg(target_pointer_width = "64")]
const _: () = assert!(size_of::<MouseInput>() == 32);
#[cfg(target_pointer_width = "64")]
const _: () = assert!(size_of::<Input>() == 40);
#[cfg(target_pointer_width = "32")]
const _: () = assert!(size_of::<MouseInput>() == 24);
#[cfg(target_pointer_width = "32")]
const _: () = assert!(size_of::<Input>() == 28);
const _: () = assert!(size_of::<DevModeW>() == 220);
const _: () = assert!(size_of::<Point>() == 8);
const _: () = assert!(size_of::<Rect>() == 16);

#[link(name = "user32")]
extern "system" {
    fn SendInput(c_inputs: u32, p_inputs: *const Input, cb_size: i32) -> u32;
    fn GetCursorPos(lp_point: *mut Point) -> i32;
    fn GetDoubleClickTime() -> u32;
    fn GetSystemMetrics(n_index: i32) -> i32;
    fn EnumDisplayMonitors(
        hdc: *mut c_void,
        lprc_clip: *const Rect,
        lpfn_enum: Option<
            unsafe extern "system" fn(*mut c_void, *mut c_void, *mut Rect, isize) -> i32,
        >,
        dw_data: isize,
    ) -> i32;
    fn EnumDisplaySettingsW(
        lpsz_device_name: *const u16,
        i_mode_num: u32,
        lp_dev_mode: *mut DevModeW,
    ) -> i32;
    fn SetProcessDpiAwarenessContext(value: *mut c_void) -> i32;
    fn SetProcessDPIAware() -> i32;
}

#[link(name = "bcrypt")]
extern "system" {
    fn BCryptGenRandom(
        h_algorithm: *mut c_void,
        pb_buffer: *mut u8,
        cb_buffer: u32,
        dw_flags: u32,
    ) -> i32;
}

fn wide(text: &str) -> Vec<u16> {
    OsStr::new(text)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// Opt the process into per-monitor-v2 DPI awareness once.
///
/// Tries `SetProcessDpiAwarenessContext(-4)` first, then falls back to
/// `SetProcessDPIAware()`.  Returns `"per-monitor-v2"`, `"system"` or
/// `"none"` when both calls fail (for example when the host already set a
/// different mode).  Failures are ignored by the rest of the crate.
pub fn set_dpi_aware() -> &'static str {
    static MODE: OnceLock<&'static str> = OnceLock::new();
    MODE.get_or_init(|| {
        let context = DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2 as *mut c_void;
        if unsafe { SetProcessDpiAwarenessContext(context) } != 0 {
            return "per-monitor-v2";
        }
        if unsafe { SetProcessDPIAware() } != 0 {
            return "system";
        }
        "none"
    })
}

struct EnumMonitorsData {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    count: usize,
}

unsafe extern "system" fn enum_monitor_proc(
    _monitor: *mut c_void,
    _hdc: *mut c_void,
    rect: *mut Rect,
    lparam: isize,
) -> i32 {
    if rect.is_null() || lparam == 0 {
        return 1;
    }
    let data = unsafe { &mut *(lparam as *mut EnumMonitorsData) };
    let r = unsafe { *rect };
    if r.right > r.left && r.bottom > r.top {
        if data.count == 0 {
            data.left = r.left;
            data.top = r.top;
            data.right = r.right;
            data.bottom = r.bottom;
        } else {
            data.left = data.left.min(r.left);
            data.top = data.top.min(r.top);
            data.right = data.right.max(r.right);
            data.bottom = data.bottom.max(r.bottom);
        }
        data.count += 1;
    }
    1
}

/// Virtual desktop rectangle (`SM_XVIRTUALSCREEN` ... `SM_CYVIRTUALSCREEN`).
#[must_use]
pub fn virtual_desktop() -> ScreenRect {
    let _ = set_dpi_aware();
    let left = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
    let top = unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) };
    let width = unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) };
    let height = unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) };
    if width <= 0 || height <= 0 {
        return ScreenRect::new(0, 0, 1920, 1080);
    }
    ScreenRect::new(left, top, width, height)
}

/// Union of all monitor rectangles reported by `EnumDisplayMonitors`,
/// falling back to [`virtual_desktop`] when no monitor is reported.
#[must_use]
pub fn physical_desktop() -> ScreenRect {
    let _ = set_dpi_aware();
    let mut data = EnumMonitorsData {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
        count: 0,
    };
    let ok = unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(enum_monitor_proc),
            (&mut data as *mut EnumMonitorsData) as isize,
        )
    };
    if ok != 0 && data.count > 0 && data.right > data.left && data.bottom > data.top {
        return ScreenRect::new(
            data.left,
            data.top,
            data.right - data.left,
            data.bottom - data.top,
        );
    }
    virtual_desktop()
}

/// Live rectangle of a display device (for example `\\.\DISPLAY31`) from
/// `EnumDisplaySettingsW(ENUM_CURRENT_SETTINGS)`; `None` when the device is
/// unknown or reports a non-positive size.
#[must_use]
pub fn device_rect(device: &str) -> Option<ScreenRect> {
    let _ = set_dpi_aware();
    let name = wide(device);
    let mut dm: DevModeW = unsafe { zeroed() };
    dm.dm_size = size_of::<DevModeW>() as u16;
    let ok = unsafe { EnumDisplaySettingsW(name.as_ptr(), ENUM_CURRENT_SETTINGS, &mut dm) };
    if ok == 0 {
        return None;
    }
    let width = dm.dm_pels_width as i32;
    let height = dm.dm_pels_height as i32;
    if width <= 0 || height <= 0 {
        return None;
    }
    Some(ScreenRect::new(
        dm.dm_position_x,
        dm.dm_position_y,
        width,
        height,
    ))
}

/// `GetDoubleClickTime()` in milliseconds, clamped to `100..=1000` with a
/// 500 ms fallback when Windows reports 0.  The value is cached for the
/// lifetime of the process.
#[must_use]
pub fn get_double_click_time() -> u32 {
    static CACHED: OnceLock<u32> = OnceLock::new();
    *CACHED.get_or_init(|| {
        let ms = unsafe { GetDoubleClickTime() };
        if ms == 0 {
            500
        } else {
            ms.clamp(100, 1000)
        }
    })
}

/// Current cursor position in physical screen pixels.
pub(crate) fn cursor_pos() -> Option<(i32, i32)> {
    let mut point = Point::default();
    let ok = unsafe { GetCursorPos(&mut point) };
    if ok == 0 {
        None
    } else {
        Some((point.x, point.y))
    }
}

/// One `SendInput` mouse event.  Returns the number of events inserted
/// (0 means the system rejected the injection).
pub(crate) fn send_input_mouse(flags: u32, dx: i32, dy: i32, data: u32) -> u32 {
    let input = Input {
        type_: INPUT_MOUSE,
        u: InputUnion {
            mi: MouseInput {
                dx,
                dy,
                mouse_data: data,
                dw_flags: flags,
                time: 0,
                dw_extra_info: 0,
            },
        },
    };
    unsafe { SendInput(1, &input, size_of::<Input>() as i32) }
}

/// `n` cryptographically random bytes from `BCryptGenRandom`.
///
/// Falls back to a time/pid seeded splitmix64 stream if the system RNG
/// cannot be queried (never panics).
#[must_use]
pub fn random_bytes(n: usize) -> Vec<u8> {
    let mut buf = vec![0u8; n];
    if n == 0 {
        return buf;
    }
    let mut offset = 0usize;
    let mut gen_failed = false;
    while offset < n {
        let chunk = (n - offset).min(u32::MAX as usize);
        let status = unsafe {
            BCryptGenRandom(
                std::ptr::null_mut(),
                buf[offset..].as_mut_ptr(),
                chunk as u32,
                BCRYPT_USE_SYSTEM_PREFERRED_RNG,
            )
        };
        if status != 0 {
            gen_failed = true;
            break;
        }
        offset += chunk;
    }
    if !gen_failed {
        return buf;
    }
    // Fallback: splitmix64 seeded from wall clock, process id and a local address.
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E37_79B9_7F4A_7C15);
    let mut state = nanos.rotate_left(17)
        ^ (u64::from(std::process::id()) << 32)
        ^ (buf.as_ptr() as usize as u64);
    for byte in &mut buf {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        *byte = (z & 0xFF) as u8;
    }
    buf
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn process_layout_sizes_match_windows() {
        assert_eq!(size_of::<DevModeW>(), 220);
        assert_eq!(size_of::<Point>(), 8);
        assert_eq!(size_of::<Rect>(), 16);
        #[cfg(target_pointer_width = "64")]
        {
            assert_eq!(size_of::<MouseInput>(), 32);
            assert_eq!(size_of::<Input>(), 40);
        }
        #[cfg(target_pointer_width = "32")]
        {
            assert_eq!(size_of::<MouseInput>(), 24);
            assert_eq!(size_of::<Input>(), 28);
        }
    }

    #[test]
    fn dpi_awareness_call_is_cached_and_named() {
        let mode = set_dpi_aware();
        assert!(matches!(mode, "per-monitor-v2" | "system" | "none"));
        assert_eq!(mode, set_dpi_aware());
    }

    #[test]
    fn desktop_rectangles_are_positive() {
        let physical = physical_desktop();
        assert!(physical.width > 0 && physical.height > 0, "{physical:?}");
        let virtual_desk = virtual_desktop();
        assert!(
            virtual_desk.width > 0 && virtual_desk.height > 0,
            "{virtual_desk:?}"
        );
    }

    #[test]
    fn unknown_device_has_no_rect() {
        assert_eq!(device_rect("\\\\.\\DISPLAY_DX_INPUT_MISSING"), None);
    }

    #[test]
    fn double_click_time_is_clamped() {
        let ms = get_double_click_time();
        assert!((100..=1000).contains(&ms), "{ms}");
        assert_eq!(ms, get_double_click_time());
    }

    #[test]
    fn random_bytes_have_requested_length_and_vary() {
        assert!(random_bytes(0).is_empty());
        let a = random_bytes(32);
        let b = random_bytes(32);
        assert_eq!(a.len(), 32);
        assert_eq!(b.len(), 32);
        assert_ne!(a, b);
        assert!(a.iter().any(|&byte| byte != 0));
        assert_eq!(random_bytes(7).len(), 7);
    }
}
