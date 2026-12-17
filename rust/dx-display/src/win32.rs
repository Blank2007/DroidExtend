//! Win32 FFI used by `dx-display`.
//!
//! Every `unsafe` block in the crate lives here.  The rest of `dx-display` is
//! safe Rust built on these thin, documented wrappers: GDI display enumeration
//! and modes, CCD path queries/topology, DPI awareness, SetupAPI + Configuration
//! Manager PnP device nodes (no PowerShell, no admin needed to enumerate),
//! elevation checks and the `ShellExecuteExW` fallback used when PowerShell
//! cannot start.
//!
//! Struct layouts mirror the Win32 headers (and the Python `ctypes` layouts the
//! old host validated on real machines); compile-time assertions below guard
//! the sizes that matter.

#![allow(unsafe_code)]

use std::ffi::{c_void, OsStr, OsString};
use std::mem::{size_of, zeroed};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::ptr::{null, null_mut};

use dx_core::{DxError, Result};

use crate::types::{
    AdapterInfo, Bounds, CurrentMode, DesktopRect, DisplayMode, MonitorInfo, MonitorRow, PathRow,
    PnpNode,
};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// `QDC_ONLY_ACTIVE_PATHS`: only paths currently driving a source.
pub(crate) const QDC_ONLY_ACTIVE_PATHS: u32 = 0x0000_0002;

const SDC_TOPOLOGY_EXTEND: u32 = 0x0000_0004;
const SDC_USE_SUPPLIED_DISPLAY_CONFIG: u32 = 0x0000_0020;
const SDC_VALIDATE: u32 = 0x0000_0040;
const SDC_APPLY: u32 = 0x0000_0080;
const SDC_SAVE_TO_DATABASE: u32 = 0x0000_0200;
const SDC_ALLOW_CHANGES: u32 = 0x0000_0400;

const ENUM_CURRENT_SETTINGS: u32 = 0xFFFF_FFFF;
const ENUM_REGISTRY_SETTINGS: u32 = 0xFFFF_FFFE;
const CDS_UPDATEREGISTRY: u32 = 0x0000_0001;
const CDS_TEST: u32 = 0x0000_0002;
const CDS_GLOBAL: u32 = 0x0000_0008;

const DM_POSITION: u32 = 0x0000_0020;
const DM_PELSWIDTH: u32 = 0x0008_0000;
const DM_PELSHEIGHT: u32 = 0x0010_0000;
const DM_DISPLAYFREQUENCY: u32 = 0x0040_0000;

const DISPLAY_DEVICE_ATTACHED_TO_DESKTOP: u32 = 0x0000_0001;
const DISPLAY_DEVICE_PRIMARY_DEVICE: u32 = 0x0000_0004;

const PATH_ACTIVE: u32 = 0x0000_0001;
const GET_SOURCE_NAME: u32 = 1;
const GET_TARGET_NAME: u32 = 2;
const MODE_INFO_TYPE_SOURCE: u32 = 1;
const MODE_INFO_TYPE_TARGET: u32 = 2;

const DIGCF_PRESENT: u32 = 0x0000_0002;
const CR_SUCCESS: u32 = 0;
const CR_BUFFER_SMALL: u32 = 26;
const DN_STARTED: u32 = 0x0000_0008;
const DEVPROP_TYPE_STRING: u32 = 0x0000_0012;
const DEVPROP_TYPE_STRING_LIST: u32 = 0x0000_2012;

const SEE_MASK_NOCLOSEPROCESS: u32 = 0x0000_0040;
const SW_SHOWNORMAL: i32 = 1;
const SW_RESTORE: i32 = 9;
const WAIT_OBJECT_0: u32 = 0;
const WAIT_TIMEOUT: u32 = 0x0000_0102;

const MB_ICONINFORMATION: u32 = 0x0000_0040;
const MB_ICONWARNING: u32 = 0x0000_0030;
const MB_SETFOREGROUND: u32 = 0x0001_0000;
const MB_TOPMOST: u32 = 0x0004_0000;

// ---------------------------------------------------------------------------
// Win32 structure layouts
// ---------------------------------------------------------------------------

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

/// `GUID_DEVCLASS_DISPLAY` = {4d36e968-e325-11ce-bfc1-08002be10318}.
const GUID_DEVCLASS_DISPLAY: Guid = Guid {
    data1: 0x4d36_e968,
    data2: 0xe325,
    data3: 0x11ce,
    data4: [0xbf, 0xc1, 0x08, 0x00, 0x2b, 0xe1, 0x03, 0x18],
};

/// `DEVPKEY_Device_HardwareIds`: fmtid {a45c254e-df1c-4efd-8020-67d146a850e0}, pid 3.
const DEVPKEY_DEVICE_HARDWARE_IDS: DevPropKey = DevPropKey {
    fmtid: Guid {
        data1: 0xa45c_254e,
        data2: 0xdf1c,
        data3: 0x4efd,
        data4: [0x80, 0x20, 0x67, 0xd1, 0x46, 0xa8, 0x50, 0xe0],
    },
    pid: 3,
};

/// `DEVPKEY_Device_FriendlyName`: same fmtid, pid 14.
const DEVPKEY_DEVICE_FRIENDLY_NAME: DevPropKey = DevPropKey {
    pid: 14,
    ..DEVPKEY_DEVICE_HARDWARE_IDS
};

#[repr(C)]
#[derive(Clone, Copy)]
struct DevPropKey {
    fmtid: Guid,
    pid: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Luid {
    low_part: u32,
    high_part: i32,
}

impl Luid {
    fn display(self) -> String {
        format!("{:08X}:{:08X}", self.high_part as u32, self.low_part)
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct PointL {
    x: i32,
    y: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct RectL {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Rational {
    numerator: u32,
    denominator: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Region2D {
    cx: u32,
    cy: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct VideoSignalInfo {
    pixel_rate: u64,
    h_sync_freq: Rational,
    v_sync_freq: Rational,
    active_size: Region2D,
    total_size: Region2D,
    video_standard: u32,
    scan_line_ordering: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct TargetMode {
    target_video_signal_info: VideoSignalInfo,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct SourceMode {
    width: u32,
    height: u32,
    pixel_format: u32,
    position: PointL,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct DesktopImageInfo {
    path_source_size: PointL,
    desktop_image_region: RectL,
    desktop_image_clip: RectL,
}

#[repr(C)]
#[derive(Clone, Copy)]
union ModeInfoUnion {
    target_mode: TargetMode,
    source_mode: SourceMode,
    desktop_image_info: DesktopImageInfo,
    bytes: [u8; 48],
}

/// `DISPLAYCONFIG_MODE_INFO`: 4 + 4 + 8 + 48 = 64 bytes.
#[repr(C)]
#[derive(Clone, Copy)]
struct ModeInfo {
    info_type: u32,
    id: u32,
    adapter_id: Luid,
    u: ModeInfoUnion,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct PathSourceInfo {
    adapter_id: Luid,
    id: u32,
    mode_info_idx: u32,
    status_flags: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct PathTargetInfo {
    adapter_id: Luid,
    id: u32,
    mode_info_idx: u32,
    output_technology: u32,
    rotation: u32,
    scaling: u32,
    refresh_rate: Rational,
    scan_line_ordering: u32,
    target_available: i32,
    status_flags: u32,
}

/// `DISPLAYCONFIG_PATH_INFO`: 20 + 48 + 4 tail padding = 72 bytes.  The tail
/// padding must be declared or `QueryDisplayConfig` corrupts the heap.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct PathInfo {
    source_info: PathSourceInfo,
    target_info: PathTargetInfo,
    tail_padding: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct DeviceInfoHeader {
    type_: u32,
    size: u32,
    adapter_id: Luid,
    id: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct TargetDeviceName {
    header: DeviceInfoHeader,
    flags: u32,
    output_technology: u32,
    edid_manufacture_id: u16,
    edid_product_code_id: u16,
    connector_instance: u32,
    monitor_friendly_device_name: [u16; 64],
    monitor_device_path: [u16; 128],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SourceDeviceName {
    header: DeviceInfoHeader,
    view_gdi_device_name: [u16; 32],
}

#[repr(C)]
struct DisplayDeviceW {
    cb: u32,
    device_name: [u16; 32],
    device_string: [u16; 128],
    state_flags: u32,
    device_id: [u16; 128],
    device_key: [u16; 128],
}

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

#[repr(C)]
struct SpDevInfoData {
    cb_size: u32,
    class_guid: Guid,
    dev_inst: u32,
    reserved: usize,
}

#[repr(C)]
struct ShellExecuteInfoW {
    cb_size: u32,
    f_mask: u32,
    hwnd: *mut c_void,
    lp_verb: *const u16,
    lp_file: *const u16,
    lp_parameters: *const u16,
    lp_directory: *const u16,
    n_show: i32,
    h_inst_app: *mut c_void,
    lp_id_list: *mut c_void,
    lp_class: *const u16,
    hkey_class: *mut c_void,
    dw_hot_key: u32,
    h_icon_or_monitor: *mut c_void,
    h_process: *mut c_void,
}

// Sizes that Win32 writes to; a mismatch corrupts memory instead of failing.
const _: () = assert!(size_of::<DisplayDeviceW>() == 840);
const _: () = assert!(size_of::<DevModeW>() == 220);
const _: () = assert!(size_of::<PathSourceInfo>() == 20);
const _: () = assert!(size_of::<PathTargetInfo>() == 48);
const _: () = assert!(size_of::<PathInfo>() == 72);
const _: () = assert!(size_of::<ModeInfo>() == 64);
const _: () = assert!(size_of::<SourceMode>() == 20);
const _: () = assert!(size_of::<TargetDeviceName>() == 420);
const _: () = assert!(size_of::<SourceDeviceName>() == 84);
const _: () = assert!(size_of::<SpDevInfoData>() == 32);
const _: () = assert!(size_of::<ShellExecuteInfoW>() == 112);

// ---------------------------------------------------------------------------
// DLL imports
// ---------------------------------------------------------------------------

#[link(name = "user32")]
extern "system" {
    fn EnumDisplayDevicesW(
        lp_device: *const u16,
        i_dev_num: u32,
        lp_display_device: *mut DisplayDeviceW,
        dw_flags: u32,
    ) -> i32;
    fn EnumDisplaySettingsExW(
        lpsz_device_name: *const u16,
        i_mode_num: u32,
        lp_dev_mode: *mut DevModeW,
        dw_flags: u32,
    ) -> i32;
    fn ChangeDisplaySettingsExW(
        lpsz_device_name: *const u16,
        lp_dev_mode: *const DevModeW,
        hwnd: *mut c_void,
        dw_flags: u32,
        l_param: *mut c_void,
    ) -> i32;
    fn GetDisplayConfigBufferSizes(
        flags: u32,
        num_path_array_elements: *mut u32,
        num_mode_info_array_elements: *mut u32,
    ) -> i32;
    fn QueryDisplayConfig(
        flags: u32,
        num_path_array_elements: *mut u32,
        path_array: *mut PathInfo,
        num_mode_info_array_elements: *mut u32,
        mode_info_array: *mut ModeInfo,
        current_topology_id: *mut u32,
    ) -> i32;
    fn SetDisplayConfig(
        num_path_array_elements: u32,
        path_array: *const PathInfo,
        num_mode_info_array_elements: u32,
        mode_info_array: *const ModeInfo,
        flags: u32,
    ) -> i32;
    fn DisplayConfigGetDeviceInfo(request_packet: *mut DeviceInfoHeader) -> i32;
    fn SetProcessDpiAwarenessContext(value: *mut c_void) -> i32;
    fn SetProcessDPIAware() -> i32;
    fn FindWindowW(lp_class_name: *const u16, lp_window_name: *const u16) -> *mut c_void;
    fn ShowWindow(hwnd: *mut c_void, n_cmd_show: i32) -> i32;
    fn SetForegroundWindow(hwnd: *mut c_void) -> i32;
    fn MessageBoxW(
        hwnd: *mut c_void,
        lp_text: *const u16,
        lp_caption: *const u16,
        u_type: u32,
    ) -> i32;
}

#[link(name = "shcore")]
extern "system" {
    fn SetProcessDpiAwareness(value: i32) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    fn IsUserAnAdmin() -> i32;
    fn ShellExecuteExW(exec_info: *mut ShellExecuteInfoW) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn WaitForSingleObject(handle: *mut c_void, milliseconds: u32) -> u32;
    fn GetExitCodeProcess(process: *mut c_void, exit_code: *mut u32) -> i32;
    fn CloseHandle(object: *mut c_void) -> i32;
    fn GetLastError() -> u32;
}

#[link(name = "setupapi")]
extern "system" {
    fn SetupDiGetClassDevsW(
        class_guid: *const Guid,
        enumerator: *const u16,
        hwnd_parent: *mut c_void,
        flags: u32,
    ) -> *mut c_void;
    fn SetupDiEnumDeviceInfo(
        device_info_set: *mut c_void,
        member_index: u32,
        device_info_data: *mut SpDevInfoData,
    ) -> i32;
    fn SetupDiGetDeviceInstanceIdW(
        device_info_set: *mut c_void,
        device_info_data: *mut SpDevInfoData,
        device_instance_id: *mut u16,
        device_instance_id_size: u32,
        required_size: *mut u32,
    ) -> i32;
    fn SetupDiDestroyDeviceInfoList(device_info_set: *mut c_void) -> i32;
}

#[link(name = "cfgmgr32")]
extern "system" {
    fn CM_Get_DevNode_PropertyW(
        dn_dev_inst: u32,
        property_key: *const DevPropKey,
        property_type: *mut u32,
        property_buffer: *mut u8,
        property_buffer_size: *mut u32,
        ul_flags: u32,
    ) -> u32;
    fn CM_Get_DevNode_Status(
        pul_status: *mut u32,
        pul_problem_number: *mut u32,
        dn_dev_inst: u32,
        ul_flags: u32,
    ) -> u32;
}

// ---------------------------------------------------------------------------
// String helpers
// ---------------------------------------------------------------------------

fn wide(text: &str) -> Vec<u16> {
    OsStr::new(text)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn from_wide(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    OsString::from_wide(&buf[..len])
        .to_string_lossy()
        .into_owned()
}

// ---------------------------------------------------------------------------
// DPI awareness, admin check, windows and message boxes
// ---------------------------------------------------------------------------

/// Make this process DPI aware so coordinates are real pixels, not scaled ones.
pub(crate) fn set_dpi_aware() -> &'static str {
    // PER_MONITOR_AWARE_V2 = -4
    if unsafe { SetProcessDpiAwarenessContext((-4isize) as *mut c_void) } != 0 {
        return "per-monitor-v2";
    }
    if unsafe { SetProcessDpiAwareness(2) } == 0 {
        return "per-monitor";
    }
    if unsafe { SetProcessDPIAware() } != 0 {
        return "system";
    }
    "none"
}

/// True when the current process runs elevated.
pub(crate) fn is_admin() -> bool {
    unsafe { IsUserAnAdmin() != 0 }
}

/// Find a top-level window by exact title; returns its handle as an integer.
pub(crate) fn find_window(title: &str) -> Option<isize> {
    let w = wide(title);
    let hwnd = unsafe { FindWindowW(null(), w.as_ptr()) };
    if hwnd.is_null() {
        None
    } else {
        Some(hwnd as isize)
    }
}

/// Restore and focus a window (best effort).
pub(crate) fn show_and_foreground(hwnd: isize) {
    let h = hwnd as *mut c_void;
    unsafe {
        ShowWindow(h, SW_RESTORE);
        SetForegroundWindow(h);
    }
}

/// Show a modal message box; returns immediately when `DX_NO_BOX` is set.
pub(crate) fn message_box(text: &str, caption: &str, warn: bool) -> i32 {
    if std::env::var_os("DX_NO_BOX").is_some() {
        return 0;
    }
    let body = wide(text);
    let title = wide(caption);
    let icon = if warn {
        MB_ICONWARNING
    } else {
        MB_ICONINFORMATION
    };
    unsafe {
        MessageBoxW(
            null_mut(),
            body.as_ptr(),
            title.as_ptr(),
            icon | MB_SETFOREGROUND | MB_TOPMOST,
        )
    }
}

// ---------------------------------------------------------------------------
// GDI: adapters, modes, attach/set_mode
// ---------------------------------------------------------------------------

/// Enumerate every display adapter Windows knows about, active or not.
pub(crate) fn enum_adapters() -> Vec<AdapterInfo> {
    let mut out = Vec::new();
    let mut i = 0u32;
    loop {
        let mut d: DisplayDeviceW = unsafe { zeroed() };
        d.cb = size_of::<DisplayDeviceW>() as u32;
        if unsafe { EnumDisplayDevicesW(null(), i, &mut d, 0) } == 0 {
            break;
        }
        let name = from_wide(&d.device_name);
        let wname = wide(&name);
        let mut monitors = Vec::new();
        let mut j = 0u32;
        loop {
            let mut m: DisplayDeviceW = unsafe { zeroed() };
            m.cb = size_of::<DisplayDeviceW>() as u32;
            if unsafe { EnumDisplayDevicesW(wname.as_ptr(), j, &mut m, 0) } == 0 {
                break;
            }
            monitors.push(MonitorInfo {
                name: from_wide(&m.device_name),
                desc: from_wide(&m.device_string),
                id: from_wide(&m.device_id),
            });
            j += 1;
        }
        out.push(AdapterInfo {
            name,
            desc: from_wide(&d.device_string),
            flags: d.state_flags,
            id: from_wide(&d.device_id),
            attached: d.state_flags & DISPLAY_DEVICE_ATTACHED_TO_DESKTOP != 0,
            primary: d.state_flags & DISPLAY_DEVICE_PRIMARY_DEVICE != 0,
            modes: monitors,
        });
        i += 1;
        if i > 1024 {
            break;
        }
    }
    out
}

fn blank_devmode() -> DevModeW {
    let mut dm: DevModeW = unsafe { zeroed() };
    dm.dm_size = size_of::<DevModeW>() as u16;
    dm
}

/// Current mode of a display, or None when it has none (for example detached).
pub(crate) fn current_mode(device: &str) -> Option<CurrentMode> {
    let w = wide(device);
    let mut dm = blank_devmode();
    if unsafe { EnumDisplaySettingsExW(w.as_ptr(), ENUM_CURRENT_SETTINGS, &mut dm, 0) } == 0 {
        return None;
    }
    Some(CurrentMode {
        width: dm.dm_pels_width,
        height: dm.dm_pels_height,
        hz: dm.dm_display_frequency,
        x: dm.dm_position_x,
        y: dm.dm_position_y,
        bpp: dm.dm_bits_per_pel,
    })
}

/// A DEVMODE for a display: live settings first, stored registry settings
/// second (a switched-off display only has the latter).
fn base_devmode(device: &str) -> Option<DevModeW> {
    let w = wide(device);
    for flag in [ENUM_CURRENT_SETTINGS, ENUM_REGISTRY_SETTINGS] {
        let mut dm = blank_devmode();
        if unsafe { EnumDisplaySettingsExW(w.as_ptr(), flag, &mut dm, 0) } != 0 {
            return Some(dm);
        }
    }
    None
}

/// Mode currently stored for a display (live if available, registry otherwise).
pub(crate) fn base_mode(device: &str) -> Option<CurrentMode> {
    let dm = base_devmode(device)?;
    Some(CurrentMode {
        width: dm.dm_pels_width,
        height: dm.dm_pels_height,
        hz: dm.dm_display_frequency,
        x: dm.dm_position_x,
        y: dm.dm_position_y,
        bpp: dm.dm_bits_per_pel,
    })
}

/// Every mode a display advertises, sorted by area descending then refresh rate.
pub(crate) fn available_modes(device: &str) -> Vec<DisplayMode> {
    let w = wide(device);
    let mut seen = std::collections::BTreeSet::new();
    for i in 0..4096u32 {
        let mut dm = blank_devmode();
        if unsafe { EnumDisplaySettingsExW(w.as_ptr(), i, &mut dm, 0) } == 0 {
            break;
        }
        if dm.dm_pels_width == 0 || dm.dm_pels_height == 0 {
            continue;
        }
        seen.insert((dm.dm_pels_width, dm.dm_pels_height, dm.dm_display_frequency));
    }
    let mut modes: Vec<DisplayMode> = seen
        .into_iter()
        .map(|(width, height, hz)| DisplayMode { width, height, hz })
        .collect();
    modes.sort_by_key(|m| {
        (
            std::cmp::Reverse(u64::from(m.width) * u64::from(m.height)),
            std::cmp::Reverse(m.hz),
        )
    });
    modes
}

/// Desktop rectangle of a display, including its position and refresh rate.
pub(crate) fn desktop_rect(device: &str) -> Option<DesktopRect> {
    let m = current_mode(device)?;
    Some(DesktopRect {
        left: m.x,
        top: m.y,
        right: m.x.saturating_add(m.width as i32),
        bottom: m.y.saturating_add(m.height as i32),
        width: m.width,
        height: m.height,
        hz: m.hz,
    })
}

/// Every display currently attached to the desktop, sorted by (left, top).
pub(crate) fn live_monitors() -> Vec<MonitorRow> {
    let mut rows = Vec::new();
    for a in enum_adapters() {
        if !a.attached {
            continue;
        }
        let Some(rect) = desktop_rect(&a.name) else {
            continue;
        };
        rows.push(MonitorRow {
            name: a.name,
            desc: a.desc,
            id: a.id,
            primary: a.primary,
            monitor: a.modes.first().map(|m| m.desc.clone()).unwrap_or_default(),
            rect,
        });
    }
    rows.sort_by_key(|r| (r.rect.left, r.rect.top));
    rows
}

/// Bounding rectangle of all live monitors.
pub(crate) fn desktop_bounds() -> Option<Bounds> {
    let mons = live_monitors();
    let first = mons.first()?;
    let mut b = Bounds {
        left: first.rect.left,
        top: first.rect.top,
        right: first.rect.right,
        bottom: first.rect.bottom,
    };
    for m in &mons[1..] {
        b.left = b.left.min(m.rect.left);
        b.top = b.top.min(m.rect.top);
        b.right = b.right.max(m.rect.right);
        b.bottom = b.bottom.max(m.rect.bottom);
    }
    Some(b)
}

/// Change resolution/refresh (and optionally position) through `ChangeDisplaySettingsExW`.
pub(crate) fn change_mode(
    device: &str,
    width: u32,
    height: u32,
    hz: u32,
    position: Option<(i32, i32)>,
    apply: bool,
) -> Result<i32> {
    let mut dm = base_devmode(device)
        .ok_or_else(|| DxError::display(format!("EnumDisplaySettingsEx failed for {device}")))?;
    dm.dm_pels_width = width;
    dm.dm_pels_height = height;
    dm.dm_fields = DM_PELSWIDTH | DM_PELSHEIGHT;
    if hz > 0 {
        dm.dm_display_frequency = hz;
        dm.dm_fields |= DM_DISPLAYFREQUENCY;
    }
    if let Some((x, y)) = position {
        dm.dm_position_x = x;
        dm.dm_position_y = y;
        dm.dm_fields |= DM_POSITION;
    }
    let flags = if apply {
        CDS_UPDATEREGISTRY | CDS_GLOBAL
    } else {
        CDS_TEST
    };
    let w = wide(device);
    Ok(unsafe { ChangeDisplaySettingsExW(w.as_ptr(), &dm, null_mut(), flags, null_mut()) })
}

/// Enable or disable a display through `ChangeDisplaySettingsExW`.
///
/// Enabling needs a stored mode; callers pick the advertised mode with
/// [`crate::policy::closest_mode`] and pass it as `mode`.  Disabling uses the
/// documented 0x0 DEVMODE (kept for completeness; `detach` is what actually
/// switches an indirect display off).
pub(crate) fn attach_device(device: &str, enable: bool, mode: Option<DisplayMode>) -> Result<i32> {
    let mut dm = if enable {
        let mut dm = base_devmode(device).ok_or_else(|| {
            DxError::display(format!("EnumDisplaySettingsEx failed for {device}"))
        })?;
        dm.dm_fields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY;
        if let Some(m) = mode {
            dm.dm_pels_width = m.width;
            dm.dm_pels_height = m.height;
            dm.dm_display_frequency = m.hz;
        }
        dm
    } else {
        let mut dm = blank_devmode();
        dm.dm_pels_width = 0;
        dm.dm_pels_height = 0;
        dm.dm_fields = DM_PELSWIDTH | DM_PELSHEIGHT;
        dm
    };
    dm.dm_size = size_of::<DevModeW>() as u16;
    let w = wide(device);
    Ok(unsafe {
        ChangeDisplaySettingsExW(
            w.as_ptr(),
            &dm,
            null_mut(),
            CDS_UPDATEREGISTRY | CDS_GLOBAL,
            null_mut(),
        )
    })
}

// ---------------------------------------------------------------------------
// CCD: paths, detach, extend topology
// ---------------------------------------------------------------------------

fn query_raw(flags: u32) -> std::result::Result<(Vec<PathInfo>, Vec<ModeInfo>), String> {
    let mut n_paths: u32 = 0;
    let mut n_modes: u32 = 0;
    let rc = unsafe { GetDisplayConfigBufferSizes(flags, &mut n_paths, &mut n_modes) };
    if rc != 0 {
        return Err(format!("GetDisplayConfigBufferSizes rc={rc}"));
    }
    for _ in 0..6 {
        let pcap = n_paths.max(1) as usize;
        let mcap = n_modes.max(1) as usize;
        let mut paths: Vec<PathInfo> = vec![unsafe { zeroed() }; pcap];
        let mut modes: Vec<ModeInfo> = vec![unsafe { zeroed() }; mcap];
        let mut pn = n_paths;
        let mut mn = n_modes;
        let rc = unsafe {
            QueryDisplayConfig(
                flags,
                &mut pn,
                paths.as_mut_ptr(),
                &mut mn,
                modes.as_mut_ptr(),
                null_mut(),
            )
        };
        if rc == 0 {
            paths.truncate(pn as usize);
            modes.truncate(mn as usize);
            return Ok((paths, modes));
        }
        if rc != 122 {
            return Err(format!("QueryDisplayConfig rc={rc}"));
        }
        n_paths = pn;
        n_modes = mn;
    }
    Err("QueryDisplayConfig kept failing".to_string())
}

fn source_name(path: &PathInfo) -> String {
    let mut s: SourceDeviceName = unsafe { zeroed() };
    s.header.type_ = GET_SOURCE_NAME;
    s.header.size = size_of::<SourceDeviceName>() as u32;
    s.header.adapter_id = path.source_info.adapter_id;
    s.header.id = path.source_info.id;
    if unsafe { DisplayConfigGetDeviceInfo(&mut s.header) } == 0 {
        from_wide(&s.view_gdi_device_name)
    } else {
        String::new()
    }
}

fn target_name(path: &PathInfo) -> String {
    let mut t: TargetDeviceName = unsafe { zeroed() };
    t.header.type_ = GET_TARGET_NAME;
    t.header.size = size_of::<TargetDeviceName>() as u32;
    t.header.adapter_id = path.target_info.adapter_id;
    t.header.id = path.target_info.id;
    if unsafe { DisplayConfigGetDeviceInfo(&mut t.header) } == 0 {
        let friendly = from_wide(&t.monitor_friendly_device_name);
        if friendly.is_empty() {
            from_wide(&t.monitor_device_path)
        } else {
            friendly
        }
    } else {
        String::new()
    }
}

fn tech_name(value: u32) -> String {
    match value {
        0 => "VGA".to_string(),
        1 => "SVIDEO".to_string(),
        2 => "COMPOSITE".to_string(),
        3 => "COMPONENT".to_string(),
        4 => "DVI".to_string(),
        5 => "HDMI".to_string(),
        6 => "LVDS".to_string(),
        8 => "D_JPN".to_string(),
        9 => "SDI".to_string(),
        10 => "DISPLAYPORT_EXTERNAL".to_string(),
        11 => "DISPLAYPORT_EMBEDDED".to_string(),
        12 => "UDI_EXTERNAL".to_string(),
        13 => "UDI_EMBEDDED".to_string(),
        14 => "SDTV_DONGLE".to_string(),
        0x8000_0000 => "INTERNAL".to_string(),
        0x8000_0001 => "FORCE_UINT".to_string(),
        0xFFFF_FFFF => "INDIRECT_WIRED".to_string(),
        0xFFFF_FFFE => "INDIRECT_VIRTUAL".to_string(),
        0xFFFF_FFFD => "DISPLAYPORT_USB_TUNNEL".to_string(),
        other => format!("tech_{other:#x}"),
    }
}

/// Describe every CCD path (active and inactive) with resolved names and modes.
pub(crate) fn ccd_paths(flags: u32) -> std::result::Result<Vec<PathRow>, String> {
    let (paths, modes) = query_raw(flags)?;
    let mut rows = Vec::with_capacity(paths.len());
    for (idx, p) in paths.iter().enumerate() {
        let mut size = None;
        if let Some(m) = modes.get(p.source_info.mode_info_idx as usize) {
            if m.info_type == MODE_INFO_TYPE_SOURCE {
                let sm = unsafe { m.u.source_mode };
                size = Some((sm.width, sm.height));
            }
        }
        let mut hz = None;
        if let Some(m) = modes.get(p.target_info.mode_info_idx as usize) {
            if m.info_type == MODE_INFO_TYPE_TARGET {
                let vs = unsafe { m.u.target_mode.target_video_signal_info.v_sync_freq };
                hz = Some(f64::from(vs.numerator) / f64::from(vs.denominator.max(1)));
            }
        }
        rows.push(PathRow {
            idx,
            active: p.source_info.status_flags & PATH_ACTIVE != 0,
            source: source_name(p),
            target: target_name(p),
            tech: tech_name(p.target_info.output_technology),
            available: p.target_info.target_available != 0,
            size,
            hz,
            adapter_id: p.target_info.adapter_id.display(),
        });
    }
    Ok(rows)
}

/// Take one display off the desktop while leaving all other displays alone.
///
/// Returns `Ok(true)` when the display is gone (or already was).  `SDC_SAVE_TO_DATABASE`
/// is required: without it the switch-off does not survive a reboot.
pub(crate) fn ccd_detach(device: &str) -> std::result::Result<bool, String> {
    let (paths, modes) = query_raw(QDC_ONLY_ACTIVE_PATHS)?;
    let mut keep: Vec<PathInfo> = Vec::new();
    for p in &paths {
        if !source_name(p).eq_ignore_ascii_case(device) {
            keep.push(*p);
        }
    }
    if keep.len() == paths.len() {
        return Ok(true);
    }
    if keep.is_empty() {
        return Err("不能把最后一块屏幕也关掉".to_string());
    }
    let flags =
        SDC_USE_SUPPLIED_DISPLAY_CONFIG | SDC_APPLY | SDC_ALLOW_CHANGES | SDC_SAVE_TO_DATABASE;
    let rc = unsafe {
        if modes.is_empty() {
            SetDisplayConfig(keep.len() as u32, keep.as_ptr(), 0, null(), flags)
        } else {
            SetDisplayConfig(
                keep.len() as u32,
                keep.as_ptr(),
                modes.len() as u32,
                modes.as_ptr(),
                flags,
            )
        }
    };
    if rc == 0 {
        Ok(true)
    } else {
        Err(format!("SetDisplayConfig rc={rc}"))
    }
}

/// Win+P "Extend": switch on every attached display that is not active.
///
/// Never add `SDC_ALLOW_CHANGES` or `SDC_SAVE_TO_DATABASE` here: topology presets
/// reject both with 87 (ERROR_INVALID_PARAMETER).
pub(crate) fn extend_topology() -> i32 {
    unsafe { SetDisplayConfig(0, null(), 0, null(), SDC_TOPOLOGY_EXTEND | SDC_APPLY) }
}

/// Validate a topology change without applying it (used by diagnostics/tests).
pub(crate) fn validate_extend_topology() -> i32 {
    unsafe { SetDisplayConfig(0, null(), 0, null(), SDC_TOPOLOGY_EXTEND | SDC_VALIDATE) }
}

// ---------------------------------------------------------------------------
// SetupAPI + Configuration Manager: PnP display device nodes
// ---------------------------------------------------------------------------

fn read_property(dev_inst: u32, key: &DevPropKey) -> std::result::Result<(u32, Vec<u8>), u32> {
    let mut prop_type: u32 = 0;
    let mut size: u32 = 0;
    let rc = unsafe {
        CM_Get_DevNode_PropertyW(dev_inst, key, &mut prop_type, null_mut(), &mut size, 0)
    };
    if rc != CR_SUCCESS && rc != CR_BUFFER_SMALL {
        return Err(rc);
    }
    if size == 0 {
        return Ok((prop_type, Vec::new()));
    }
    let mut buf = vec![0u8; size as usize];
    let mut got = size;
    let rc = unsafe {
        CM_Get_DevNode_PropertyW(dev_inst, key, &mut prop_type, buf.as_mut_ptr(), &mut got, 0)
    };
    if rc != CR_SUCCESS {
        return Err(rc);
    }
    buf.truncate(got as usize);
    Ok((prop_type, buf))
}

fn utf16_units(bytes: &[u8]) -> Vec<u16> {
    bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect()
}

/// Split a multi-sz property into its non-empty strings.
fn multi_sz(bytes: &[u8]) -> Vec<String> {
    let units = utf16_units(bytes);
    let mut out = Vec::new();
    let mut current: Vec<u16> = Vec::new();
    for &u in &units {
        if u == 0 {
            if !current.is_empty() {
                out.push(OsString::from_wide(&current).to_string_lossy().into_owned());
                current.clear();
            }
        } else {
            current.push(u);
        }
    }
    if !current.is_empty() {
        out.push(OsString::from_wide(&current).to_string_lossy().into_owned());
    }
    out
}

fn node_status(dev_inst: u32) -> (bool, u32) {
    let mut status: u32 = 0;
    let mut problem: u32 = 0;
    let rc = unsafe { CM_Get_DevNode_Status(&mut status, &mut problem, dev_inst, 0) };
    if rc == CR_SUCCESS {
        (status & DN_STARTED != 0, problem)
    } else {
        (false, 0)
    }
}

/// Enumerate present Display-class PnP device nodes using SetupAPI + Configuration
/// Manager.  Works without administrator rights and takes milliseconds.
pub(crate) fn enumerate_display_nodes() -> std::result::Result<Vec<PnpNode>, String> {
    let invalid_handle = (-1isize) as *mut c_void;
    let hdev =
        unsafe { SetupDiGetClassDevsW(&GUID_DEVCLASS_DISPLAY, null(), null_mut(), DIGCF_PRESENT) };
    if hdev.is_null() || hdev == invalid_handle {
        return Err(format!("SetupDiGetClassDevsW failed, error {}", unsafe {
            GetLastError()
        }));
    }
    let mut nodes = Vec::new();
    let mut index = 0u32;
    loop {
        let mut data: SpDevInfoData = unsafe { zeroed() };
        data.cb_size = size_of::<SpDevInfoData>() as u32;
        if unsafe { SetupDiEnumDeviceInfo(hdev, index, &mut data) } == 0 {
            break;
        }
        index += 1;
        let mut id_buf = [0u16; 512];
        let mut required = 0u32;
        let id = if unsafe {
            SetupDiGetDeviceInstanceIdW(
                hdev,
                &mut data,
                id_buf.as_mut_ptr(),
                id_buf.len() as u32,
                &mut required,
            )
        } != 0
        {
            from_wide(&id_buf)
        } else {
            String::new()
        };
        let hardware_ids = read_property(data.dev_inst, &DEVPKEY_DEVICE_HARDWARE_IDS)
            .map(|(_, bytes)| multi_sz(&bytes))
            .unwrap_or_default();
        let name = read_property(data.dev_inst, &DEVPKEY_DEVICE_FRIENDLY_NAME)
            .ok()
            .and_then(|(prop_type, bytes)| {
                if prop_type == DEVPROP_TYPE_STRING || prop_type == DEVPROP_TYPE_STRING_LIST {
                    multi_sz(&bytes).into_iter().next()
                } else {
                    None
                }
            })
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| id.clone());
        let (started, problem) = node_status(data.dev_inst);
        let status = if started && problem == 0 {
            "OK"
        } else {
            "Error"
        }
        .to_string();
        nodes.push(PnpNode {
            id,
            status,
            name,
            hardware_ids,
            started,
            problem,
        });
    }
    unsafe { SetupDiDestroyDeviceInfoList(hdev) };
    Ok(nodes)
}

// ---------------------------------------------------------------------------
// ShellExecuteExW fallback for machines where PowerShell cannot start
// ---------------------------------------------------------------------------

/// Result of launching an elevated batch file through `ShellExecuteExW`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ElevatedRun {
    /// Process exited normally with this code.
    Exited(i32),
    /// The user declined the UAC prompt (error 1223).
    Cancelled,
    /// The process did not exit within the timeout.
    TimedOut,
    /// The process could not be started.
    Failed(String),
}

/// Run a `.bat`/`.cmd` elevated with the `runas` verb and wait for it.
///
/// A `.bat` is wrapped in `cmd.exe /c ""bat" params"` because handing it
/// straight to `runas` drops the arguments.  Non-batch files are launched
/// directly.  `working_dir` becomes the process working directory.
pub(crate) fn shell_exec_runas(
    file: &str,
    params: &str,
    working_dir: &str,
    timeout_ms: u32,
) -> ElevatedRun {
    let (lp_file, lp_params) = if file.to_ascii_lowercase().ends_with(".bat")
        || file.to_ascii_lowercase().ends_with(".cmd")
    {
        let comspec = std::env::var("ComSpec")
            .unwrap_or_else(|_| "C:\\Windows\\System32\\cmd.exe".to_string());
        (comspec, format!("/c \"\"{file}\" {params}\"\""))
    } else {
        (file.to_string(), params.to_string())
    };
    let verb = wide("runas");
    let w_file = wide(&lp_file);
    let w_params = wide(&lp_params);
    let w_dir = wide(working_dir);
    let mut sei: ShellExecuteInfoW = unsafe { zeroed() };
    sei.cb_size = size_of::<ShellExecuteInfoW>() as u32;
    sei.f_mask = SEE_MASK_NOCLOSEPROCESS;
    sei.lp_verb = verb.as_ptr();
    sei.lp_file = w_file.as_ptr();
    sei.lp_parameters = w_params.as_ptr();
    sei.lp_directory = w_dir.as_ptr();
    sei.n_show = SW_SHOWNORMAL;
    if unsafe { ShellExecuteExW(&mut sei) } == 0 {
        let err = unsafe { GetLastError() };
        if err == 1223 {
            return ElevatedRun::Cancelled;
        }
        return ElevatedRun::Failed(format!("ShellExecuteExW failed, error {err}"));
    }
    if sei.h_process.is_null() {
        return ElevatedRun::Failed("no process handle came back".to_string());
    }
    let wait = unsafe { WaitForSingleObject(sei.h_process, timeout_ms) };
    if wait == WAIT_TIMEOUT || wait == 122 {
        unsafe { CloseHandle(sei.h_process) };
        return ElevatedRun::TimedOut;
    }
    let mut code: u32 = 0;
    let ok = unsafe { GetExitCodeProcess(sei.h_process, &mut code) } != 0;
    unsafe { CloseHandle(sei.h_process) };
    if ok {
        ElevatedRun::Exited(code as i32)
    } else {
        ElevatedRun::Failed("could not read the exit code".to_string())
    }
}

// `WAIT_OBJECT_0` is only used by tests/documentation today; keep the constant
// checked so a future wait implementation cannot silently change semantics.
const _: () = assert!(WAIT_OBJECT_0 == 0);
const _: () = assert!(SW_SHOWNORMAL == 1);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layouts_match_win32_contracts() {
        assert_eq!(size_of::<PathInfo>(), 72);
        assert_eq!(size_of::<DevModeW>(), 220);
        assert_eq!(size_of::<DisplayDeviceW>(), 840);
        assert_eq!(size_of::<ModeInfo>(), 64);
    }

    #[test]
    fn tech_names_cover_indirect_outputs() {
        assert_eq!(tech_name(0xFFFF_FFFF), "INDIRECT_WIRED");
        assert_eq!(tech_name(0xFFFF_FFFE), "INDIRECT_VIRTUAL");
        assert_eq!(tech_name(5), "HDMI");
        assert_eq!(tech_name(0x1234), "tech_0x1234");
    }

    #[test]
    fn multi_sz_parses_string_lists() {
        let mut bytes = Vec::new();
        for unit in "Root\\MttVDD".encode_utf16().chain([0, 0]) {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        assert_eq!(multi_sz(&bytes), vec!["Root\\MttVDD".to_string()]);
        let empty: Vec<u8> = vec![0, 0, 0, 0];
        assert!(multi_sz(&empty).is_empty());
    }

    #[test]
    fn dpi_awareness_returns_a_known_mode() {
        let mode = set_dpi_aware();
        assert!(["per-monitor-v2", "per-monitor", "system", "none"].contains(&mode));
    }
}
