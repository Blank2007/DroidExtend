//! Application icon loading for the window, taskbar and notification area.
//!
//! The Rust rewrite shipped without an icon: tao created the window without one
//! and the tray fell back to `IDI_APPLICATION`, so 3.0+ showed the generic
//! Windows icon. The icon file travels next to the executable
//! (`DroidExtend.ico`, installed by Setup); the same bytes are embedded here as
//! a fallback so the icon still works if the file is missing. Each ICO image is
//! turned into an `HICON` with `CreateIconFromResourceEx` at runtime, so no
//! resource compiler or `.rc` toolchain is needed.

#![allow(unsafe_code)]

use std::path::Path;

/// ICO bytes embedded at compile time (fallback for a missing on-disk file).
pub const EMBEDDED_ICO: &[u8] = include_bytes!("../../../DroidExtend.ico");

const WM_SETICON: u32 = 0x0080;
const ICON_SMALL: usize = 0;
const ICON_BIG: usize = 1;
const SM_CXICON: i32 = 11;
const SM_CXSMICON: i32 = 49;
const LR_DEFAULTCOLOR: u32 = 0;
const RT_ICON_VERSION: u32 = 0x0003_0000;
const IDI_APPLICATION: usize = 32512;

/// One image inside an `.ico` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconEntry {
    /// Edge length in pixels (`256` for the 0-byte 256px entry).
    pub width: u32,
    /// Edge length in pixels.
    pub height: u32,
    /// Bits per pixel recorded in the directory entry.
    pub bit_count: u16,
    /// Raw image payload (PNG bytes or a DIB without a file header).
    pub data: Vec<u8>,
}

/// Parses an ICO container into its individual images.
///
/// Malformed headers or truncated entries are skipped instead of panicking so a
/// damaged icon file can never prevent the app from starting.
#[must_use]
pub fn parse_ico(data: &[u8]) -> Vec<IconEntry> {
    if data.len() < 6 || data[0] != 0 || data[1] != 0 || data[2] != 1 || data[3] != 0 {
        return Vec::new();
    }
    let count = usize::from(u16::from_le_bytes([data[4], data[5]]));
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let off = 6 + i * 16;
        if off + 16 > data.len() {
            break;
        }
        let w = u32::from(data[off]);
        let h = u32::from(data[off + 1]);
        let bit_count = u16::from_le_bytes([data[off + 6], data[off + 7]]);
        let size =
            u32::from_le_bytes([data[off + 8], data[off + 9], data[off + 10], data[off + 11]])
                as usize;
        let image_off = u32::from_le_bytes([
            data[off + 12],
            data[off + 13],
            data[off + 14],
            data[off + 15],
        ]) as usize;
        let Some(end) = image_off.checked_add(size) else {
            continue;
        };
        if image_off < 6 || end > data.len() {
            continue;
        }
        out.push(IconEntry {
            width: if w == 0 { 256 } else { w },
            height: if h == 0 { 256 } else { h },
            bit_count,
            data: data[image_off..end].to_vec(),
        });
    }
    out
}

/// Picks the entry whose edge length is closest to `target`.
///
/// Ties prefer the smaller image so a 100% DPI display never gets a 32px
/// bitmap when 16px was asked for.
#[must_use]
pub fn pick_entry(entries: &[IconEntry], target: u32) -> Option<&IconEntry> {
    entries
        .iter()
        .min_by_key(|e| (e.width.abs_diff(target), e.width))
}

#[link(name = "user32")]
extern "system" {
    fn CreateIconFromResourceEx(
        res_bits: *const u8,
        res_size: u32,
        icon: i32,
        version: u32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> isize;
    fn DestroyIcon(icon: isize) -> i32;
    fn GetSystemMetrics(index: i32) -> i32;
    fn SendMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn LoadIconW(instance: isize, name: *const u16) -> isize;
}

fn icon_from_entry(entry: &IconEntry) -> isize {
    let Ok(size) = u32::try_from(entry.data.len()) else {
        return 0;
    };
    // SAFETY: the slice pointer is valid for `size` bytes during the call; the
    // returned handle is owned by the caller and destroyed on drop.
    unsafe {
        CreateIconFromResourceEx(
            entry.data.as_ptr(),
            size,
            1,
            RT_ICON_VERSION,
            0,
            0,
            LR_DEFAULTCOLOR,
        )
    }
}

/// Reads `DroidExtend.ico` next to the executable, falling back to the embedded
/// copy when the file is missing or unreadable.
fn ico_bytes() -> Vec<u8> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            if let Some(bytes) = read_ico_file(&dir.join("DroidExtend.ico")) {
                return bytes;
            }
        }
    }
    EMBEDDED_ICO.to_vec()
}

fn read_ico_file(path: &Path) -> Option<Vec<u8>> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() > 6 {
        Some(bytes)
    } else {
        None
    }
}

/// Icons for the main window; handles are destroyed on drop.
#[derive(Debug)]
pub struct AppIcons {
    small: isize,
    big: isize,
}

impl AppIcons {
    /// Loads the icon file (or the embedded fallback) and builds the small and
    /// big `HICON` handles for the current DPI.
    #[must_use]
    pub fn load() -> Self {
        let bytes = ico_bytes();
        let entries = parse_ico(&bytes);
        // SAFETY: GetSystemMetrics has no preconditions.
        let (cx_small, cx_big) =
            unsafe { (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CXICON)) };
        let mut small =
            pick_entry(&entries, u32::try_from(cx_small).unwrap_or(16)).map_or(0, icon_from_entry);
        let big =
            pick_entry(&entries, u32::try_from(cx_big).unwrap_or(32)).map_or(0, icon_from_entry);
        if small == 0 {
            small = big;
        }
        Self { small, big }
    }

    /// Applies the icons to a top-level window (title bar, taskbar, Alt+Tab).
    pub fn apply(&self, hwnd: isize) {
        // SAFETY: `hwnd` is a live window and the handles stay valid until
        // this value is dropped, after the message loop has ended.
        unsafe {
            if self.small != 0 {
                SendMessageW(hwnd, WM_SETICON, ICON_SMALL, self.small);
            }
            if self.big != 0 {
                SendMessageW(hwnd, WM_SETICON, ICON_BIG, self.big);
            }
        }
    }
}

impl Drop for AppIcons {
    fn drop(&mut self) {
        // SAFETY: handles were created by CreateIconFromResourceEx and are
        // not used after this point.
        unsafe {
            if self.small != 0 {
                DestroyIcon(self.small);
            }
            if self.big != 0 && self.big != self.small {
                DestroyIcon(self.big);
            }
        }
    }
}

/// Notification-area icon; destroys its `HICON` on drop. Falls back to the
/// generic application icon if no ICO image could be loaded.
#[derive(Debug)]
pub struct TrayIcon {
    hicon: isize,
    owned: bool,
}

impl TrayIcon {
    /// Loads the tray icon sized for the current small-icon metric.
    #[must_use]
    pub fn load() -> Self {
        let bytes = ico_bytes();
        let entries = parse_ico(&bytes);
        // SAFETY: GetSystemMetrics has no preconditions.
        let target = u32::try_from(unsafe { GetSystemMetrics(SM_CXSMICON) }).unwrap_or(16);
        let custom = pick_entry(&entries, target).map_or(0, icon_from_entry);
        if custom != 0 {
            return Self {
                hicon: custom,
                owned: true,
            };
        }
        // SAFETY: loading a stock system icon; it must not be destroyed by us.
        let fallback = unsafe { LoadIconW(0, IDI_APPLICATION as *const u16) };
        Self {
            hicon: fallback,
            owned: false,
        }
    }

    /// Raw `HICON` handle for `NOTIFYICONDATAW::h_icon`.
    #[must_use]
    pub fn handle(&self) -> isize {
        self.hicon
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        if self.owned && self.hicon != 0 {
            // SAFETY: handle was created by CreateIconFromResourceEx above.
            unsafe {
                DestroyIcon(self.hicon);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_ico_parses_all_images() {
        let entries = parse_ico(EMBEDDED_ICO);
        let mut sizes: Vec<u32> = entries.iter().map(|e| e.width).collect();
        sizes.sort_unstable();
        assert_eq!(sizes, vec![16, 24, 32, 48, 64, 128, 256]);
        for entry in &entries {
            assert_eq!(entry.width, entry.height);
            assert!(!entry.data.is_empty());
            assert!(entry.bit_count == 32 || entry.data.starts_with(b"\x89PNG"));
        }
    }

    #[test]
    fn parse_ico_rejects_garbage_and_truncated_data() {
        assert!(parse_ico(b"").is_empty());
        assert!(parse_ico(b"not an icon").is_empty());
        assert!(parse_ico(&EMBEDDED_ICO[..40]).is_empty());
    }

    #[test]
    fn pick_entry_finds_closest_size() {
        let entries = parse_ico(EMBEDDED_ICO);
        assert_eq!(pick_entry(&entries, 16).map(|e| e.width), Some(16));
        assert_eq!(pick_entry(&entries, 20).map(|e| e.width), Some(16));
        assert_eq!(pick_entry(&entries, 24).map(|e| e.width), Some(24));
        assert_eq!(pick_entry(&entries, 32).map(|e| e.width), Some(32));
        assert_eq!(pick_entry(&entries, 48).map(|e| e.width), Some(48));
        assert_eq!(pick_entry(&entries, 256).map(|e| e.width), Some(256));
        assert_eq!(pick_entry(&entries, 500).map(|e| e.width), Some(256));
    }

    #[test]
    fn icons_load_and_drop_without_panicking() {
        let icons = AppIcons::load();
        assert!(icons.small != 0);
        assert!(icons.big != 0);
        let tray = TrayIcon::load();
        assert!(tray.handle() != 0);
    }
}
