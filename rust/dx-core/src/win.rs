//! Windows integration helpers and the process-wide Bridge contract shared by
//! the UI host and the Engine: one-time UAC self-elevation, the notification
//! helper launched with Explorer's token, console attach for the GUI-subsystem
//! release binary, and shell-open without spawning cmd.exe.
//!
//! The GUI host is compiled as a Windows GUI-subsystem binary so launching
//! DroidExtend never opens a black terminal window. Console-bound commands
//! (`--version`, `--help`, `session`, ...) attach to the parent console and
//! fall back to writing CONOUT$/CONERR$ when the standard handles are absent.

#![allow(unsafe_code)]

use std::ffi::{c_void, OsString};
use std::path::Path;
use std::ptr;

/// Command-line flag that skips UAC self-elevation (tests, CI and mirror-only
/// automation).
pub const NO_ELEVATE_FLAG: &str = "--no-elevate";
/// Environment override equivalent to [`NO_ELEVATE_FLAG`].
pub const NO_ELEVATE_ENV: &str = "DX_NO_ELEVATE";

const ERROR_CANCELLED: u32 = 1223;
const SEE_MASK_NOCLOSEPROCESS: u32 = 0x0000_0040;
const SW_SHOWNORMAL: i32 = 1;
const ATTACH_PARENT_PROCESS: u32 = 0xFFFF_FFFF;
const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
const STD_ERROR_HANDLE: u32 = -12i32 as u32;
const FILE_TYPE_UNKNOWN: u32 = 0x0000;
const INVALID_HANDLE_VALUE: isize = -1;

const PROCESS_QUERY_INFORMATION: u32 = 0x0400;
const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
const TOKEN_ASSIGN_PRIMARY: u32 = 0x0001;
const TOKEN_DUPLICATE: u32 = 0x0002;
const TOKEN_QUERY: u32 = 0x0008;
const MAXIMUM_ALLOWED: u32 = 0x0200_0000;
const SECURITY_IMPERSONATION: i32 = 2;
const TOKEN_PRIMARY: i32 = 1;
const LOGON_WITH_PROFILE: u32 = 0x0000_0001;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const CREATE_UNICODE_ENVIRONMENT: u32 = 0x0000_0400;

#[repr(C)]
struct ShellExecuteInfoW {
    cb_size: u32,
    f_mask: u32,
    hwnd: isize,
    lp_verb: *const u16,
    lp_file: *const u16,
    lp_parameters: *const u16,
    lp_directory: *const u16,
    n_show: i32,
    h_inst_app: isize,
    lp_id_list: *mut c_void,
    lp_class: *const u16,
    hkey_class: isize,
    dw_hot_key: u32,
    h_icon_or_monitor: isize,
    h_process: isize,
}

#[repr(C)]
struct StartupInfoW {
    cb: u32,
    lp_reserved: *const u16,
    lp_desktop: *const u16,
    lp_title: *const u16,
    dw_x: u32,
    dw_y: u32,
    dw_x_size: u32,
    dw_y_size: u32,
    dw_x_count_chars: u32,
    dw_y_count_chars: u32,
    dw_fill_attribute: u32,
    dw_flags: u32,
    w_show_window: u16,
    cb_reserved2: u16,
    lp_reserved2: *const u8,
    h_std_input: isize,
    h_std_output: isize,
    h_std_error: isize,
}

#[repr(C)]
struct ProcessInformation {
    h_process: isize,
    h_thread: isize,
    dw_process_id: u32,
    dw_thread_id: u32,
}

#[link(name = "shell32")]
extern "system" {
    fn IsUserAnAdmin() -> i32;
    fn ShellExecuteExW(info: *mut ShellExecuteInfoW) -> i32;
    fn ShellExecuteW(
        hwnd: isize,
        verb: *const u16,
        file: *const u16,
        parameters: *const u16,
        directory: *const u16,
        show: i32,
    ) -> isize;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetLastError() -> u32;
    fn CloseHandle(handle: isize) -> i32;
    fn AttachConsole(pid: u32) -> i32;
    fn GetStdHandle(which: u32) -> isize;
    fn GetFileType(handle: isize) -> u32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
}

#[link(name = "advapi32")]
extern "system" {
    fn OpenProcessToken(process: isize, access: u32, token: *mut isize) -> i32;
    fn DuplicateTokenEx(
        existing: isize,
        access: u32,
        attributes: *const c_void,
        level: i32,
        kind: i32,
        new_token: *mut isize,
    ) -> i32;
    fn CreateProcessWithTokenW(
        token: isize,
        logon_flags: u32,
        application: *const u16,
        command_line: *mut u16,
        creation_flags: u32,
        environment: *const c_void,
        current_directory: *const u16,
        startup_info: *const StartupInfoW,
        process_info: *mut ProcessInformation,
    ) -> i32;
}

#[link(name = "user32")]
extern "system" {
    fn MessageBoxW(hwnd: isize, text: *const u16, caption: *const u16, flags: u32) -> i32;
    fn GetShellWindow() -> isize;
    fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
}

const MB_OK: u32 = 0x0000_0000;
const MB_ICONWARNING: u32 = 0x0000_0030;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Show a blocking native message box (used when the launch gate has no
/// console to report a cancelled or failed UAC request to).
pub fn message_box(title: &str, text: &str) {
    let text = wide(text);
    let title = wide(title);
    // SAFETY: both strings are NUL-terminated UTF-16 buffers that outlive the call.
    unsafe {
        MessageBoxW(0, text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONWARNING);
    }
}

/// Returns true when the current process already runs with administrator
/// privileges.
#[must_use]
pub fn is_admin() -> bool {
    // SAFETY: IsUserAnAdmin takes no arguments and only queries the token.
    unsafe { IsUserAnAdmin() != 0 }
}

/// Outcome of the GUI startup elevation attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ElevateResult {
    /// The process already runs elevated; continue normally.
    AlreadyAdmin,
    /// A new elevated copy was launched; the current process should exit.
    Relaunched,
    /// Elevation was disabled (flag or environment).
    Skipped,
    /// The user declined the UAC prompt.
    Cancelled,
    /// Launching the elevated copy failed.
    Failed(String),
}

/// True when `args` or the environment request skipping elevation.
#[must_use]
pub fn elevation_disabled(args: &[OsString]) -> bool {
    if args.iter().any(|a| a.to_string_lossy() == NO_ELEVATE_FLAG) {
        return true;
    }
    matches!(
        std::env::var(NO_ELEVATE_ENV).ok().as_deref(),
        Some("1" | "true" | "TRUE" | "yes" | "on")
    )
}

/// Returns the arguments with [`NO_ELEVATE_FLAG`] removed, ready to forward
/// to the elevated copy.
#[must_use]
pub fn relaunch_args(args: &[OsString]) -> Vec<OsString> {
    args.iter()
        .filter(|a| a.to_string_lossy() != NO_ELEVATE_FLAG)
        .cloned()
        .collect()
}

/// Quotes one argument following the MSVC command-line rules.
#[must_use]
pub fn quote_arg(arg: &str) -> String {
    if !arg.is_empty()
        && !arg
            .chars()
            .any(|c| matches!(c, ' ' | '\t' | '"' | '\n' | '\r'))
    {
        return arg.to_string();
    }
    let mut out = String::from('"');
    let mut backslashes = 0usize;
    for ch in arg.chars() {
        match ch {
            '\\' => backslashes += 1,
            '"' => {
                out.push_str(&"\\".repeat(backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            other => {
                out.push_str(&"\\".repeat(backslashes));
                backslashes = 0;
                out.push(other);
            }
        }
    }
    out.push_str(&"\\".repeat(backslashes * 2));
    out.push('"');
    out
}

/// Joins arguments into a Windows command-line parameter string.
#[must_use]
pub fn build_params(args: &[OsString]) -> String {
    args.iter()
        .map(|a| quote_arg(&a.to_string_lossy()))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Ensures the GUI host is elevated. When not elevated and not disabled, it
/// re-launches the current executable elevated via the UAC prompt and reports
/// [`ElevateResult::Relaunched`]; the caller should then exit immediately.
pub fn ensure_elevated(args: &[OsString]) -> ElevateResult {
    if is_admin() {
        return ElevateResult::AlreadyAdmin;
    }
    if elevation_disabled(args) {
        return ElevateResult::Skipped;
    }
    match launch_elevated(&relaunch_args(args)) {
        Ok(()) => ElevateResult::Relaunched,
        Err(err) if err.contains(&format!("(err {ERROR_CANCELLED})")) => ElevateResult::Cancelled,
        Err(err) => ElevateResult::Failed(err),
    }
}

/// Launches the current executable as a non-elevated helper that shows one
/// tray balloon: `dx-app notify --title <title> --body <body>`.
///
/// Windows suppresses tray balloons / toasts raised by elevated processes,
/// while the GUI host elevates itself at startup. The helper therefore runs
/// with the interactive shell's (Explorer's) medium-integrity token, taken
/// from `GetShellWindow()`, so the notification is displayed normally.
pub fn spawn_notify_helper(title: &str, body: &str) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
    spawn_notify_helper_for(&exe, title, body)
}

/// Same as [`spawn_notify_helper`], but launches `exe` (the UI host binary)
/// with `notify --title <title> --body <body>`; the Engine passes the UI
/// executable it resolved, since its own path is not the notification helper.
pub fn spawn_notify_helper_for(exe: &Path, title: &str, body: &str) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    let params = build_params(&[
        OsString::from("notify"),
        OsString::from("--title"),
        OsString::from(title),
        OsString::from("--body"),
        OsString::from(body),
    ]);
    if !is_admin() {
        // A non-elevated process may start the helper directly; the balloon
        // it raises is shown normally because it is not elevated either.
        return Command::new(exe)
            .args([
                OsString::from("notify"),
                OsString::from("--title"),
                OsString::from(title),
                OsString::from("--body"),
                OsString::from(body),
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("notify helper: {e}"));
    }
    let exe_wide = wide(&exe.to_string_lossy());
    let mut command_line = wide(&format!("{} {params}", quote_arg(&exe.to_string_lossy())));
    let cwd = std::env::current_dir().ok();
    let cwd_wide = cwd.as_ref().map(|p| wide(&p.to_string_lossy()));

    // SAFETY: GetShellWindow/GetWindowThreadProcessId only read the shell HWND.
    let shell = unsafe { GetShellWindow() };
    let mut shell_pid = 0u32;
    if shell != 0 {
        // SAFETY: `shell_pid` is a valid out-pointer.
        unsafe { GetWindowThreadProcessId(shell, &mut shell_pid) };
    }
    if shell_pid == 0 {
        return Err("找不到桌面外壳进程".to_string());
    }
    // SAFETY: OpenProcess only opens a handle with query access.
    let mut process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, shell_pid) };
    if process == 0 {
        // SAFETY: OpenProcess only opens a handle with query access.
        process = unsafe { OpenProcess(PROCESS_QUERY_INFORMATION, 0, shell_pid) };
    }
    if process == 0 {
        // SAFETY: GetLastError is valid immediately after the failed call.
        let err = unsafe { GetLastError() };
        return Err(format!("OpenProcess(explorer) failed (err {err})"));
    }
    let mut token = 0isize;
    // SAFETY: `process` is a live process handle and `token` is a valid out-pointer.
    let opened = unsafe {
        OpenProcessToken(
            process,
            TOKEN_DUPLICATE | TOKEN_ASSIGN_PRIMARY | TOKEN_QUERY,
            &mut token,
        )
    };
    // SAFETY: `process` is owned by this function.
    unsafe { CloseHandle(process) };
    if opened == 0 {
        // SAFETY: GetLastError is valid immediately after the failed call.
        let err = unsafe { GetLastError() };
        return Err(format!("OpenProcessToken(explorer) failed (err {err})"));
    }
    let mut primary = 0isize;
    // SAFETY: `token` is a live token handle; null attributes are allowed.
    let duplicated = unsafe {
        DuplicateTokenEx(
            token,
            MAXIMUM_ALLOWED,
            ptr::null(),
            SECURITY_IMPERSONATION,
            TOKEN_PRIMARY,
            &mut primary,
        )
    };
    // SAFETY: `token` is owned by this function.
    unsafe { CloseHandle(token) };
    if duplicated == 0 {
        // SAFETY: GetLastError is valid immediately after the failed call.
        let err = unsafe { GetLastError() };
        return Err(format!("DuplicateTokenEx(explorer) failed (err {err})"));
    }
    let startup = StartupInfoW {
        cb: std::mem::size_of::<StartupInfoW>() as u32,
        lp_reserved: ptr::null(),
        lp_desktop: ptr::null(),
        lp_title: ptr::null(),
        dw_x: 0,
        dw_y: 0,
        dw_x_size: 0,
        dw_y_size: 0,
        dw_x_count_chars: 0,
        dw_y_count_chars: 0,
        dw_fill_attribute: 0,
        dw_flags: 0,
        w_show_window: 0,
        cb_reserved2: 0,
        lp_reserved2: ptr::null(),
        h_std_input: 0,
        h_std_output: 0,
        h_std_error: 0,
    };
    let mut info = ProcessInformation {
        h_process: 0,
        h_thread: 0,
        dw_process_id: 0,
        dw_thread_id: 0,
    };
    // SAFETY: all pointers reference live buffers for the duration of the call.
    let created = unsafe {
        CreateProcessWithTokenW(
            primary,
            LOGON_WITH_PROFILE,
            exe_wide.as_ptr(),
            command_line.as_mut_ptr(),
            CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT,
            ptr::null(),
            cwd_wide.as_ref().map_or(ptr::null(), Vec::as_ptr),
            &startup,
            &mut info,
        )
    };
    // SAFETY: GetLastError is valid immediately after the failed call.
    let err = if created == 0 {
        unsafe { GetLastError() }
    } else {
        0
    };
    // SAFETY: all three handles are owned by this function.
    unsafe {
        CloseHandle(primary);
        if info.h_thread != 0 {
            CloseHandle(info.h_thread);
        }
        if info.h_process != 0 {
            CloseHandle(info.h_process);
        }
    }
    if created == 0 {
        return Err(format!("CreateProcessWithTokenW failed (err {err})"));
    }
    Ok(())
}

fn launch_elevated(args: &[OsString]) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
    let exe_wide = wide(&exe.to_string_lossy());
    let verb = wide("runas");
    let params_text = build_params(args);
    let params_wide = wide(&params_text);
    let cwd = std::env::current_dir().ok();
    let cwd_wide = cwd.as_ref().map(|p| wide(&p.to_string_lossy()));
    let mut info = ShellExecuteInfoW {
        cb_size: std::mem::size_of::<ShellExecuteInfoW>() as u32,
        f_mask: SEE_MASK_NOCLOSEPROCESS,
        hwnd: 0,
        lp_verb: verb.as_ptr(),
        lp_file: exe_wide.as_ptr(),
        lp_parameters: params_wide.as_ptr(),
        lp_directory: cwd_wide.as_ref().map_or(ptr::null(), Vec::as_ptr),
        n_show: SW_SHOWNORMAL,
        h_inst_app: 0,
        lp_id_list: ptr::null_mut(),
        lp_class: ptr::null(),
        hkey_class: 0,
        dw_hot_key: 0,
        h_icon_or_monitor: 0,
        h_process: 0,
    };
    // SAFETY: `info` is initialized with valid NUL-terminated wide strings.
    let ok = unsafe { ShellExecuteExW(&mut info) };
    if ok == 0 {
        // SAFETY: GetLastError is valid immediately after the failed call.
        let err = unsafe { GetLastError() };
        return Err(format!("ShellExecuteExW failed (err {err})"));
    }
    if info.h_process != 0 {
        // SAFETY: handle returned by ShellExecuteExW with SEE_MASK_NOCLOSEPROCESS.
        unsafe { CloseHandle(info.h_process) };
    }
    Ok(())
}

/// Opens a URL or directory with its default shell handler without spawning
/// cmd.exe. Returns true when the shell accepted the request.
#[must_use]
pub fn shell_open(target: &str) -> bool {
    let verb = wide("open");
    let target_wide = wide(target);
    // SAFETY: all pointers refer to live NUL-terminated wide strings.
    let result = unsafe {
        ShellExecuteW(
            0,
            verb.as_ptr(),
            target_wide.as_ptr(),
            ptr::null(),
            ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    result > 32
}

/// Attaches the GUI-subsystem process to the parent console when one exists.
/// Returns true when a console is attached after the call.
pub fn attach_parent_console() -> bool {
    // SAFETY: AttachConsole only affects the calling process console state.
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) != 0 }
}

/// Returns true when the standard stream `which` (STD_OUTPUT_HANDLE or
/// STD_ERROR_HANDLE) refers to a usable pipe, file or console handle.
#[must_use]
pub fn std_stream_valid(which: u32) -> bool {
    // SAFETY: GetStdHandle/GetFileType are simple queries.
    let handle = unsafe { GetStdHandle(which) };
    if handle == 0 || handle == INVALID_HANDLE_VALUE {
        return false;
    }
    // SAFETY: handle was returned by GetStdHandle.
    unsafe { GetFileType(handle) != FILE_TYPE_UNKNOWN }
}

/// Writes bytes to the parent console when the normal standard handle is not
/// connected (the common case when a GUI-subsystem exe is started from cmd).
/// Returns true when the bytes could be written to CONOUT$/CONERR$.
#[must_use]
pub fn write_console(data: &[u8], is_err: bool) -> bool {
    use std::io::Write as _;
    let name = if is_err { "CONERR$" } else { "CONOUT$" };
    let Ok(mut file) = std::fs::OpenOptions::new().write(true).open(name) else {
        return false;
    };
    file.write_all(data).is_ok() && file.flush().is_ok()
}

/// Standard stream constants for [`std_stream_valid`].
pub const STD_OUT: u32 = STD_OUTPUT_HANDLE;
/// Standard stream constants for [`std_stream_valid`].
pub const STD_ERR: u32 = STD_ERROR_HANDLE;

/// Opens `path` with the default shell handler (Explorer for directories).
#[must_use]
pub fn shell_open_path(path: &Path) -> bool {
    shell_open(&path.to_string_lossy())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quote_arg_matches_msvc_rules() {
        assert_eq!(quote_arg("plain"), "plain");
        assert_eq!(quote_arg("a b"), "\"a b\"");
        assert_eq!(quote_arg(""), "\"\"");
        assert_eq!(quote_arg("a\"b"), "\"a\\\"b\"");
        assert_eq!(quote_arg("a\\b"), "a\\b");
        assert_eq!(
            quote_arg("C:\\dir with space\\"),
            "\"C:\\dir with space\\\\\""
        );
    }

    #[test]
    fn build_params_quotes_only_when_needed() {
        let args: Vec<OsString> = vec![
            "--data-dir".into(),
            "D:\\my dir".into(),
            "--minimized".into(),
        ];
        assert_eq!(build_params(&args), "--data-dir \"D:\\my dir\" --minimized");
    }

    #[test]
    fn relaunch_args_drops_no_elevate_flag() {
        let args: Vec<OsString> = vec!["gui".into(), NO_ELEVATE_FLAG.into(), "--stream".into()];
        let out = relaunch_args(&args);
        assert_eq!(out, vec![OsString::from("gui"), OsString::from("--stream")]);
    }

    #[test]
    fn elevation_disabled_reads_flag() {
        let with_flag: Vec<OsString> = vec![NO_ELEVATE_FLAG.into()];
        assert!(elevation_disabled(&with_flag));
        assert!(!elevation_disabled(&[OsString::from("--minimized")]));
    }
}
