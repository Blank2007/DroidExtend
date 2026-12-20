//! Virtual Display Driver (MttVDD) lifecycle.
//!
//! Ownership is always decided from PnP hardware ids through SetupAPI
//! in-process, never from instance numbers or friendly names (ADR-006).
//! Device node enable/disable/restart prefers pnputil (hidden, no console
//! window) and falls back to a hidden PowerShell (`Enable-PnpDevice` /
//! `Disable-PnpDevice`) when pnputil refuses, e.g. exit code 1167 "device is
//! not connected" for a node that was disabled before a reboot.  The shipped
//! install/uninstall scripts run hidden too.  The process is expected to be
//! elevated already; nothing here ever prompts for UAC.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use dx_core::paths::PathResolver;

use crate::ownership;
use crate::types::{AdapterInfo, ForeignAdapter, PnpNode, VddOperation, VddState, VddStatus};
use crate::win32;

/// Default install directory created by the driver package.
pub const DEFAULT_SETTINGS_DIR: &str = r"C:\VirtualDisplayDriver";
/// Settings file inside the install directory.
pub const SETTINGS_FILE: &str = "vdd_settings.xml";
/// Installer script relative to the program directory.
pub const INSTALL_SCRIPT_REL: &str = "tools/vdd_install.ps1";
/// Uninstaller script relative to the program directory.
pub const UNINSTALL_SCRIPT_REL: &str = "tools/vdd_uninstall.ps1";
/// Staged driver sources relative to the program directory.
pub const VDD_SRC_REL: &str = "tools/vdd/vdd25/VirtualDisplayDriver";
/// Bundled nefcon binary relative to the program directory.
pub const NEFCON_REL: &str = "tools/vdd/nefcon/x64/nefconw.exe";
/// Marker printed as the last line of a successful install.
pub const INSTALL_DONE: &str = "=== VDD install done ===";
/// Marker printed as the last line of a successful uninstall.
pub const UNINSTALL_DONE: &str = "=== VDD uninstall done ===";
/// Legacy Win32 ERROR_CANCELLED exit code (declined UAC prompt).  Kept for
/// old scripts and log/message compatibility; nothing in this module prompts
/// for UAC any more.
pub const UAC_CANCELLED: i32 = 1223;
/// Exit code returned when an operation needs administrator rights.
pub const EXIT_ADMIN_REQUIRED: i32 = 2;
/// Install script exit code: no owned device node exists.
pub const EXIT_NO_NODE: i32 = 4;
/// Install script exit code: owned node exists but is not healthy / nefcon failed.
pub const EXIT_NODE_NOT_OK: i32 = 5;
/// Error message when toggling a device node without administrator rights.
pub const ADMIN_REQUIRED_MESSAGE: &str =
    "需要管理员权限才能切换虚拟显示器设备，请以管理员身份启动 DroidExtend。";
/// Error message when restarting the device without administrator rights.
pub const RESTART_ADMIN_REQUIRED_MESSAGE: &str =
    "需要管理员权限才能重启虚拟显示器设备，请以管理员身份启动 DroidExtend。";
/// Error message when installing the driver without administrator rights.
pub const INSTALL_ADMIN_REQUIRED_MESSAGE: &str =
    "需要管理员权限才能安装虚拟显示器驱动，请以管理员身份启动 DroidExtend。";
/// Error message when uninstalling the driver without administrator rights.
pub const UNINSTALL_ADMIN_REQUIRED_MESSAGE: &str =
    "需要管理员权限才能卸载虚拟显示器驱动，请以管理员身份启动 DroidExtend。";

static SCRIPT_SEQ: AtomicU64 = AtomicU64::new(0);

fn unique_token() -> String {
    let n = SCRIPT_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{}_{}", std::process::id(), n)
}

/// Locate a PowerShell executable: Windows PowerShell 5.1 first, then pwsh.
pub fn powershell_exe() -> Option<PathBuf> {
    let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
    let winps = PathBuf::from(&system_root)
        .join("System32")
        .join("WindowsPowerShell")
        .join("v1.0")
        .join("powershell.exe");
    if winps.is_file() {
        return Some(winps);
    }
    for name in ["pwsh.exe", "powershell.exe"] {
        for dir in std::env::var("PATH").unwrap_or_default().split(';') {
            let cand = PathBuf::from(dir.trim()).join(name);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

/// Find pnputil.exe under the Windows directory.
pub fn pnputil_exe() -> PathBuf {
    let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
    PathBuf::from(system_root)
        .join("System32")
        .join("pnputil.exe")
}

/// A PnP node counts as enabled only when its status string is exactly "OK".
fn node_enabled(status: &str) -> bool {
    status.eq_ignore_ascii_case("ok")
}

fn read_text_lossy(path: &Path) -> String {
    match fs::read(path) {
        Ok(bytes) => {
            let bytes = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
                &bytes[3..]
            } else {
                &bytes[..]
            };
            String::from_utf8_lossy(bytes).into_owned()
        }
        Err(_) => String::new(),
    }
}

/// Handle to the virtual display driver installation and its device node.
#[derive(Debug, Clone)]
pub struct Vdd {
    root: PathBuf,
    data_dir: PathBuf,
    settings: PathBuf,
    install_script: PathBuf,
    uninstall_script: PathBuf,
    src_dir: PathBuf,
    nefcon: PathBuf,
}

impl Vdd {
    /// Build a handle rooted at the program directory and data directory.
    #[must_use]
    pub fn new(root: &Path, data_dir: &Path) -> Self {
        Self::with_settings(root, data_dir, &PathBuf::from(DEFAULT_SETTINGS_DIR))
    }

    /// Build a handle with a custom settings directory (tests).
    #[must_use]
    pub fn with_settings(root: &Path, data_dir: &Path, settings_dir: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            data_dir: data_dir.to_path_buf(),
            settings: settings_dir.join(SETTINGS_FILE),
            install_script: root.join(INSTALL_SCRIPT_REL),
            uninstall_script: root.join(UNINSTALL_SCRIPT_REL),
            src_dir: root.join(VDD_SRC_REL),
            nefcon: root.join(NEFCON_REL),
        }
    }

    /// Build a handle from the process resolver.
    #[must_use]
    pub fn from_resolver(resolver: &PathResolver) -> Self {
        Self::new(resolver.root(), &resolver.data_dir())
    }

    /// Settings XML path (C:\VirtualDisplayDriver\vdd_settings.xml).
    #[must_use]
    pub fn settings_path(&self) -> &Path {
        &self.settings
    }

    /// Program directory.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Installer script path.
    #[must_use]
    pub fn install_script(&self) -> &Path {
        &self.install_script
    }

    /// Uninstaller script path.
    #[must_use]
    pub fn uninstall_script(&self) -> &Path {
        &self.uninstall_script
    }

    /// Staged driver source directory.
    #[must_use]
    pub fn src_dir(&self) -> &Path {
        &self.src_dir
    }

    /// Staged nefcon executable.
    #[must_use]
    pub fn nefcon(&self) -> &Path {
        &self.nefcon
    }

    /// True when the install directory and settings XML both exist.
    #[must_use]
    pub fn driver_files_present(&self) -> bool {
        self.settings.is_file()
    }

    /// True when the driver sources are staged inside the program directory.
    #[must_use]
    pub fn stage_present(&self) -> bool {
        self.src_dir.is_dir() && self.install_script.is_file() && self.nefcon.is_file()
    }

    /// Our PnP device nodes, matched strictly by hardware id Root\MttVDD.
    #[must_use]
    pub fn device_nodes(&self) -> Vec<PnpNode> {
        match win32::enumerate_display_nodes() {
            Ok(nodes) => nodes.into_iter().filter(ownership::is_our_node).collect(),
            Err(_) => Vec::new(),
        }
    }

    /// Our display adapter, when enumerated.
    #[must_use]
    pub fn adapter(&self) -> Option<AdapterInfo> {
        let adapters = win32::enum_adapters();
        ownership::find_our_adapter(&adapters).cloned()
    }

    /// Look-alike virtual adapters that are not ours.
    #[must_use]
    pub fn foreign_adapters(&self) -> Vec<ForeignAdapter> {
        let adapters = win32::enum_adapters();
        ownership::foreign_adapters(&adapters)
    }

    /// True when our first device node is started, false when disabled,
    /// None when there is no node.
    #[must_use]
    pub fn device_enabled(&self) -> Option<bool> {
        let nodes = self.device_nodes();
        let first = nodes.first()?;
        Some(node_enabled(&first.status))
    }

    /// Snapshot of the driver state.
    #[must_use]
    pub fn status(&self) -> VddStatus {
        let nodes = self.device_nodes();
        let adapters = win32::enum_adapters();
        let adapter = ownership::find_our_adapter(&adapters).cloned();
        let foreign = ownership::foreign_adapters(&adapters);
        let files = self.driver_files_present();
        let enabled = nodes.first().map(|n| node_enabled(&n.status));
        let state = if adapter.is_some() {
            VddState::Ready
        } else if !nodes.is_empty() {
            VddState::Node
        } else if files {
            VddState::Staged
        } else if self.stage_present() {
            VddState::Download
        } else {
            VddState::Missing
        };
        VddStatus {
            admin: win32::is_admin(),
            state,
            node: nodes,
            enabled,
            adapter,
            files,
            foreign,
        }
    }

    /// Poll until our adapter enumerates again.
    #[must_use]
    pub fn wait_adapter(&self, timeout: Duration) -> Option<AdapterInfo> {
        let end = Instant::now() + timeout;
        loop {
            if let Some(adapter) = self.adapter() {
                return Some(adapter);
            }
            if Instant::now() >= end {
                return None;
            }
            thread::sleep(Duration::from_millis(300));
        }
    }

    /// Poll until our adapter disappears.  Returns (gone, elapsed seconds).
    #[must_use]
    pub fn wait_gone(&self, timeout: Duration) -> (bool, f64) {
        let start = Instant::now();
        loop {
            if self.adapter().is_none() {
                return (true, start.elapsed().as_secs_f64());
            }
            if start.elapsed() >= timeout {
                return (false, start.elapsed().as_secs_f64());
            }
            thread::sleep(Duration::from_millis(300));
        }
    }
}

// ---------------------------------------------------------------------------
// Process helpers
// ---------------------------------------------------------------------------

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Run an executable with a timeout, capturing stdout and stderr separately on
/// their own threads (so a chatty child can never block on a full pipe).
/// Returns (exit code, combined raw bytes, timed_out).  The exit code is None
/// when the process could not be started or had to be killed.
fn run_capture(exe: &Path, args: &[String], timeout: Duration) -> (Option<i32>, Vec<u8>, bool) {
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(err) => {
            return (
                None,
                format!("cannot start {}: {err}", exe.display()).into_bytes(),
                false,
            )
        }
    };
    let stdout_reader = child.stdout.take().map(|mut pipe| {
        thread::spawn(move || {
            use std::io::Read;
            let mut buf = Vec::new();
            let _ = pipe.read_to_end(&mut buf);
            buf
        })
    });
    let stderr_reader = child.stderr.take().map(|mut pipe| {
        thread::spawn(move || {
            use std::io::Read;
            let mut buf = Vec::new();
            let _ = pipe.read_to_end(&mut buf);
            buf
        })
    });
    let start = Instant::now();
    let mut timed_out = false;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    timed_out = true;
                    break;
                }
                thread::sleep(Duration::from_millis(40));
            }
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                return (None, format!("wait failed: {err}").into_bytes(), false);
            }
        }
    }
    let mut bytes = stdout_reader
        .and_then(|handle| handle.join().ok())
        .unwrap_or_default();
    if let Some(handle) = stderr_reader {
        if let Ok(err_bytes) = handle.join() {
            if !err_bytes.is_empty() {
                if !bytes.is_empty() && !bytes.ends_with(b"\n") {
                    bytes.push(b'\n');
                }
                bytes.extend_from_slice(&err_bytes);
            }
        }
    }
    let code = child
        .try_wait()
        .ok()
        .flatten()
        .and_then(|status| status.code());
    (code, bytes, timed_out)
}

/// Run an executable and decode its output with the system OEM code page.
/// pnputil prints localised text in the OEM code page (GBK on Chinese
/// Windows), never UTF-8.
fn run_direct(exe: &Path, args: &[String], timeout: Duration) -> (Option<i32>, String, bool) {
    let (code, bytes, timed_out) = run_capture(exe, args, timeout);
    (code, win32::decode_oem(&bytes), timed_out)
}

/// Run a PowerShell `-Command` body hidden.  The body switches the console
/// output encoding to UTF-8, so the captured bytes are decoded as UTF-8, with
/// the OEM code page as fallback.
fn run_ps_body(exe: &Path, body: &str, timeout: Duration) -> (i32, String) {
    let args = vec![
        "-NoProfile".to_string(),
        "-NonInteractive".to_string(),
        "-ExecutionPolicy".to_string(),
        "Bypass".to_string(),
        "-WindowStyle".to_string(),
        "Hidden".to_string(),
        "-Command".to_string(),
        body.to_string(),
    ];
    let (code, bytes, timed_out) = run_capture(exe, &args, timeout);
    if timed_out {
        return (1, "PowerShell 执行超时".to_string());
    }
    let text = match std::str::from_utf8(&bytes) {
        Ok(text) => text.to_string(),
        Err(_) => win32::decode_oem(&bytes),
    };
    (code.unwrap_or(1), text)
}

fn remove_quiet(path: &Path) {
    let _ = fs::remove_file(path);
}

/// Device node action executed by pnputil.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PnpAction {
    Enable,
    Disable,
    Restart,
}

impl PnpAction {
    /// Action that switches a node on or off.
    fn toggle(on: bool) -> Self {
        if on {
            Self::Enable
        } else {
            Self::Disable
        }
    }

    /// pnputil switch for this action.
    fn flag(self) -> &'static str {
        match self {
            Self::Enable => "/enable-device",
            Self::Disable => "/disable-device",
            Self::Restart => "/restart-device",
        }
    }

    /// Failure prefix used when pnputil gives no output of its own.
    fn failure_prefix(self) -> &'static str {
        match self {
            Self::Enable | Self::Disable => "切换设备状态失败",
            Self::Restart => "重启虚拟显示器设备失败",
        }
    }
}

/// Build the pnputil arguments for one device instance id.
fn pnputil_args(action: PnpAction, id: &str) -> Vec<String> {
    vec![action.flag().to_string(), id.to_string()]
}

/// Strip pnputil's banner and blank lines, joining the remaining text into one
/// readable line, e.g. "无法启用设备:  ROOT\DISPLAY\0001 设备没有连接。".
fn clean_pnputil_output(text: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if line.eq_ignore_ascii_case("Microsoft PnP 工具")
            || line.eq_ignore_ascii_case("Microsoft PnP Utility")
        {
            continue;
        }
        parts.push(line);
    }
    parts.join(" ")
}

/// Build the user-facing failure message for a failed pnputil action.
fn pnputil_failure_message(action: PnpAction, code: i32, text: &str) -> String {
    let cleaned = clean_pnputil_output(text);
    if cleaned.is_empty() {
        format!("{}（退出码 {code}）", action.failure_prefix())
    } else {
        cleaned
    }
}

/// True when a failed pnputil enable/disable/restart should be retried through
/// PowerShell (`Enable-PnpDevice` / `Disable-PnpDevice`).
///
/// Exit code 1167 ("device is not connected") is the one that matters: a node
/// disabled before a reboot keeps that state across boots, and pnputil refuses
/// to enable it while `Enable-PnpDevice` brings it back.  Exit code 1223 and
/// the install-script "no node" code already name conditions PowerShell cannot
/// fix, so they are not retried.
fn should_fallback_to_powershell(code: i32) -> bool {
    !matches!(code, 0 | UAC_CANCELLED | EXIT_NO_NODE)
}

/// Quote one value for a PowerShell single-quoted string literal.
fn ps_single_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// PowerShell body that enables or disables every given instance id and checks
/// the resulting `Status` (`OK` after enable, not-`OK` after disable).
fn toggle_ps_body(on: bool, ids: &[String]) -> String {
    let list = ids
        .iter()
        .map(|id| ps_single_quote(id))
        .collect::<Vec<_>>()
        .join(", ");
    let action = if on {
        "Enable-PnpDevice"
    } else {
        "Disable-PnpDevice"
    };
    let check = if on {
        "if ($d -and $st -eq 'OK') { $ok = $true; break }"
    } else {
        "if (-not $d -or $st -ne 'OK') { $ok = $true; break }"
    };
    let mut s = String::new();
    s.push_str("$ErrorActionPreference = 'Continue'\n");
    s.push_str("[Console]::OutputEncoding = [System.Text.Encoding]::UTF8\n");
    s.push_str("$OutputEncoding = [System.Text.Encoding]::UTF8\n");
    s.push_str(&format!("$ids = @({list})\n"));
    s.push_str("$bad = 0\n");
    s.push_str("foreach ($id in $ids) {\n");
    s.push_str("  try {\n");
    s.push_str(&format!(
        "    {action} -InstanceId $id -Confirm:$false -ErrorAction Stop | Out-Null\n"
    ));
    s.push_str("  } catch {\n");
    s.push_str("    $bad++\n");
    s.push_str("    Write-Output ($id + '|error|' + [string]$_.Exception.Message)\n");
    s.push_str("    continue\n");
    s.push_str("  }\n");
    s.push_str("  $ok = $false\n");
    s.push_str("  $st = 'unknown'\n");
    s.push_str("  for ($i = 0; $i -lt 20; $i++) {\n");
    s.push_str("    Start-Sleep -Milliseconds 250\n");
    s.push_str("    $d = Get-PnpDevice -InstanceId $id -ErrorAction SilentlyContinue\n");
    s.push_str("    $st = if ($d) { [string]$d.Status } else { 'gone' }\n");
    s.push_str(&format!("    {check}\n"));
    s.push_str("  }\n");
    s.push_str("  if (-not $ok) { $bad++ }\n");
    s.push_str("  Write-Output ($id + '|' + $st)\n");
    s.push_str("}\n");
    s.push_str("if ($bad -gt 0) { exit 5 }\n");
    s.push_str("exit 0\n");
    s
}

/// PowerShell body that restarts a device node by disabling and enabling it.
/// Used when pnputil cannot restart the node.
fn restart_ps_body(ids: &[String]) -> String {
    let list = ids
        .iter()
        .map(|id| ps_single_quote(id))
        .collect::<Vec<_>>()
        .join(", ");
    let mut s = String::new();
    s.push_str("$ErrorActionPreference = 'Continue'\n");
    s.push_str("[Console]::OutputEncoding = [System.Text.Encoding]::UTF8\n");
    s.push_str("$OutputEncoding = [System.Text.Encoding]::UTF8\n");
    s.push_str(&format!("$ids = @({list})\n"));
    s.push_str("$bad = 0\n");
    s.push_str("foreach ($id in $ids) {\n");
    s.push_str("  try {\n");
    s.push_str(
        "    Disable-PnpDevice -InstanceId $id -Confirm:$false -ErrorAction Stop | Out-Null\n",
    );
    s.push_str("  } catch {\n");
    s.push_str("    $bad++\n");
    s.push_str("    Write-Output ($id + '|disable-error|' + [string]$_.Exception.Message)\n");
    s.push_str("    continue\n");
    s.push_str("  }\n");
    s.push_str("  Start-Sleep -Milliseconds 700\n");
    s.push_str("  try {\n");
    s.push_str(
        "    Enable-PnpDevice -InstanceId $id -Confirm:$false -ErrorAction Stop | Out-Null\n",
    );
    s.push_str("  } catch {\n");
    s.push_str("    $bad++\n");
    s.push_str("    Write-Output ($id + '|enable-error|' + [string]$_.Exception.Message)\n");
    s.push_str("    continue\n");
    s.push_str("  }\n");
    s.push_str("  $ok = $false\n");
    s.push_str("  $st = 'unknown'\n");
    s.push_str("  for ($i = 0; $i -lt 20; $i++) {\n");
    s.push_str("    Start-Sleep -Milliseconds 250\n");
    s.push_str("    $d = Get-PnpDevice -InstanceId $id -ErrorAction SilentlyContinue\n");
    s.push_str("    $st = if ($d) { [string]$d.Status } else { 'gone' }\n");
    s.push_str("    if ($d -and $st -eq 'OK') { $ok = $true; break }\n");
    s.push_str("  }\n");
    s.push_str("  if (-not $ok) { $bad++ }\n");
    s.push_str("  Write-Output ($id + '|' + $st)\n");
    s.push_str("}\n");
    s.push_str("if ($bad -gt 0) { exit 5 }\n");
    s.push_str("exit 0\n");
    s
}

/// Turn the line-oriented output of a PowerShell fallback into one readable
/// failure detail string.
fn ps_failure_detail(text: &str, code: i32) -> String {
    let mut parts: Vec<String> = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let mut handled = false;
        for marker in ["|disable-error|", "|enable-error|", "|error|"] {
            if let Some((id, rest)) = line.split_once(marker) {
                parts.push(format!("{id} 报错：{rest}"));
                handled = true;
                break;
            }
        }
        if handled {
            continue;
        }
        if let Some((id, status)) = line.split_once('|') {
            parts.push(format!("{id} 状态 {status}"));
        } else {
            parts.push(line.to_string());
        }
    }
    if parts.is_empty() {
        format!("退出码 {code}")
    } else {
        parts.join("；")
    }
}

fn join_outputs(first: &str, second: &str) -> String {
    let a = first.trim();
    let b = second.trim();
    match (a.is_empty(), b.is_empty()) {
        (true, true) => String::new(),
        (false, true) => a.to_string(),
        (true, false) => b.to_string(),
        (false, false) => format!("{a}\n{b}"),
    }
}

/// Failure message for a failed enable/disable attempt.
///
/// The `UAC_CANCELLED` (1223) arm reports a missing elevation for exit codes
/// that arrive from old scripts or external callers; this module never starts UAC.
fn toggle_failure_message(on: bool, code: i32, text: &str) -> String {
    match code {
        UAC_CANCELLED => {
            if on {
                "没有管理员权限 —— 虚拟屏没有重新启用，投屏起不来。".to_string()
            } else {
                "没有管理员权限 —— 虚拟屏没有关掉，它还在系统里。".to_string()
            }
        }
        EXIT_NO_NODE => "找不到虚拟屏的设备节点，可能驱动还没装好。".to_string(),
        _ => pnputil_failure_message(PnpAction::toggle(on), code, text),
    }
}

/// Run *action* for every owned instance id, one hidden pnputil call each.
///
/// Returns the first non-zero exit code (0 when every call succeeded) and the
/// combined process output.  A pnputil call that cannot start or times out
/// counts as exit code 1.
fn run_pnputil_nodes_with(
    exe: &Path,
    ids: &[String],
    action: PnpAction,
    timeout: Duration,
) -> (i32, String) {
    let mut code = 0;
    let mut text = String::new();
    for id in ids {
        let args = pnputil_args(action, id);
        let (node_code, out, timed_out) = run_direct(exe, &args, timeout);
        let node_code = node_code.unwrap_or(1);
        let out = if timed_out { "" } else { out.trim() };
        if !out.is_empty() {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(out);
        }
        if node_code != 0 {
            if code == 0 {
                code = node_code;
            }
            if timed_out {
                if !text.is_empty() {
                    text.push('\n');
                }
                text.push_str(&format!("pnputil {} {id} 超时", action.flag()));
            }
        }
    }
    (code, text)
}

/// Enable or disable every owned node: pnputil first, then the hidden
/// PowerShell fallback when pnputil refuses (see `should_fallback_to_powershell`).
fn run_toggle_nodes(ids: &[String], on: bool, log: &mut dyn FnMut(&str)) -> (i32, String) {
    run_toggle_nodes_with(ids, on, log, &pnputil_exe(), powershell_exe().as_deref())
}

fn run_toggle_nodes_with(
    ids: &[String],
    on: bool,
    log: &mut dyn FnMut(&str),
    pnputil: &Path,
    powershell: Option<&Path>,
) -> (i32, String) {
    let action = PnpAction::toggle(on);
    let (code, pnp_text) = run_pnputil_nodes_with(pnputil, ids, action, PNPUTIL_TIMEOUT);
    if !should_fallback_to_powershell(code) {
        return (code, pnp_text);
    }
    let Some(ps) = powershell else {
        let detail = format!(
            "{}（找不到 PowerShell，无法回退重试）",
            pnputil_failure_message(action, code, &pnp_text)
        );
        return (code, detail);
    };
    log("pnputil 没能切换设备状态，改用 PowerShell 再试一次。");
    let (ps_code, ps_text) = run_ps_body(ps, &toggle_ps_body(on, ids), PS_TOGGLE_TIMEOUT);
    if ps_code == 0 {
        return (0, join_outputs(&pnp_text, &ps_text));
    }
    let text = format!(
        "pnputil 失败（退出码 {code}）：{}；PowerShell 回退也失败（退出码 {ps_code}）：{}",
        pnputil_failure_message(action, code, &pnp_text),
        ps_failure_detail(&ps_text, ps_code)
    );
    (ps_code, text)
}

/// Restart every owned node: pnputil first, then PowerShell disable+enable
/// when pnputil refuses (e.g. a disabled node).
fn run_restart_nodes(ids: &[String], log: &mut dyn FnMut(&str)) -> (i32, String) {
    run_restart_nodes_with(ids, log, &pnputil_exe(), powershell_exe().as_deref())
}

fn run_restart_nodes_with(
    ids: &[String],
    log: &mut dyn FnMut(&str),
    pnputil: &Path,
    powershell: Option<&Path>,
) -> (i32, String) {
    let (code, pnp_text) =
        run_pnputil_nodes_with(pnputil, ids, PnpAction::Restart, PNPUTIL_TIMEOUT);
    if !should_fallback_to_powershell(code) {
        return (code, pnp_text);
    }
    let Some(ps) = powershell else {
        let detail = format!(
            "{}（找不到 PowerShell，无法回退重试）",
            pnputil_failure_message(PnpAction::Restart, code, &pnp_text)
        );
        return (code, detail);
    };
    log("pnputil 没能重启设备，改用 PowerShell 再试一次。");
    let (ps_code, ps_text) = run_ps_body(ps, &restart_ps_body(ids), PS_RESTART_TIMEOUT);
    if ps_code == 0 {
        return (0, join_outputs(&pnp_text, &ps_text));
    }
    let text = format!(
        "pnputil 失败（退出码 {code}）：{}；PowerShell 回退也失败（退出码 {ps_code}）：{}",
        pnputil_failure_message(PnpAction::Restart, code, &pnp_text),
        ps_failure_detail(&ps_text, ps_code)
    );
    (ps_code, text)
}

/// Default timeout for one pnputil device operation.
const PNPUTIL_TIMEOUT: Duration = Duration::from_secs(20);
/// Timeout for one PowerShell toggle fallback (up to ~5 s status polling per
/// node plus cmdlet startup).
const PS_TOGGLE_TIMEOUT: Duration = Duration::from_secs(30);
/// Timeout for one PowerShell disable+enable restart fallback.
const PS_RESTART_TIMEOUT: Duration = Duration::from_secs(40);

impl Vdd {
    /// Run one of the shipped PowerShell scripts (install / uninstall) hidden.
    ///
    /// The caller has already verified that the script exists, PowerShell is
    /// available and the process is elevated.  The log file the script writes
    /// is read back and cleaned up.
    fn run_ps_file(
        &self,
        exe: &Path,
        script: &Path,
        extra_args: &[String],
        log_path: &Path,
        timeout: Duration,
    ) -> (i32, String) {
        remove_quiet(log_path);
        let mut args = vec![
            "-NoProfile".to_string(),
            "-WindowStyle".to_string(),
            "Hidden".to_string(),
            "-ExecutionPolicy".to_string(),
            "Bypass".to_string(),
            "-File".to_string(),
            script.to_string_lossy().into_owned(),
        ];
        args.extend(extra_args.iter().cloned());
        let (code, output, _timed_out) = run_direct(exe, &args, timeout);
        let log_text = read_text_lossy(log_path);
        remove_quiet(log_path);
        let text = if !log_text.trim().is_empty() {
            log_text
        } else {
            output
        };
        (code.unwrap_or(1), text)
    }
}

// ---------------------------------------------------------------------------
// Device node operations
// ---------------------------------------------------------------------------

impl Vdd {
    fn node_ids(&self) -> Vec<String> {
        self.device_nodes().into_iter().map(|n| n.id).collect()
    }

    /// Failure result when the process lacks administrator rights.
    fn admin_required(&self, message: &str) -> VddOperation {
        VddOperation {
            ok: false,
            code: Some(EXIT_ADMIN_REQUIRED),
            message: message.to_string(),
            log: String::new(),
            status: Some(self.status()),
        }
    }

    /// Failure result when no owned device node exists.
    fn no_node(&self, message: &str) -> VddOperation {
        VddOperation {
            ok: false,
            code: Some(EXIT_NO_NODE),
            message: message.to_string(),
            log: String::new(),
            status: Some(self.status()),
        }
    }

    /// Enable or disable our device node through pnputil, then verify the
    /// observable outcome (adapter back / adapter gone).
    pub fn set_enabled(&self, on: bool, log: &mut dyn FnMut(&str)) -> VddOperation {
        self.set_enabled_impl(on, win32::is_admin(), log)
    }

    fn set_enabled_impl(&self, on: bool, admin: bool, log: &mut dyn FnMut(&str)) -> VddOperation {
        if !admin {
            return self.admin_required(ADMIN_REQUIRED_MESSAGE);
        }
        let ids = self.node_ids();
        if ids.is_empty() {
            return self.no_node("找不到虚拟屏的设备节点，可能驱动还没装好。");
        }
        let (code, text) = run_toggle_nodes(&ids, on, log);
        if code != 0 {
            return VddOperation {
                ok: false,
                code: Some(code),
                message: toggle_failure_message(on, code, &text),
                log: text,
                status: Some(self.status()),
            };
        }
        if on {
            if self.wait_adapter(Duration::from_secs(25)).is_none() {
                return VddOperation {
                    ok: false,
                    code: Some(code),
                    message: "设备已启用，但虚拟屏没有重新出现。".to_string(),
                    log: text,
                    status: Some(self.status()),
                };
            }
            log("虚拟屏已重新启用");
            VddOperation {
                ok: true,
                code: Some(code),
                message: String::new(),
                log: text,
                status: Some(self.status()),
            }
        } else {
            let (gone, secs) = self.wait_gone(Duration::from_secs(20));
            if !gone {
                if self.device_enabled() == Some(false) {
                    log("虚拟屏的设备节点已禁用；这块屏要等系统松手（或下次开机）才从列表里消失");
                    return VddOperation {
                        ok: true,
                        code: Some(code),
                        message: String::new(),
                        log: text,
                        status: Some(self.status()),
                    };
                }
                return VddOperation {
                    ok: false,
                    code: Some(code),
                    message: format!("设备已禁用，但虚拟屏还在（{secs:.0} 秒内没消失）。"),
                    log: text,
                    status: Some(self.status()),
                };
            }
            log(&format!(
                "虚拟屏已彻底关闭（{secs:.1} 秒）：设备节点已禁用，重启也不会自己回来"
            ));
            VddOperation {
                ok: true,
                code: Some(code),
                message: String::new(),
                log: text,
                status: Some(self.status()),
            }
        }
    }

    /// Switch the device node with pnputil for paths where seconds count.
    pub fn set_enabled_fast(
        &self,
        on: bool,
        wait: Duration,
        log: &mut dyn FnMut(&str),
    ) -> VddOperation {
        self.set_enabled_fast_impl(on, wait, win32::is_admin(), log)
    }

    fn set_enabled_fast_impl(
        &self,
        on: bool,
        wait: Duration,
        admin: bool,
        log: &mut dyn FnMut(&str),
    ) -> VddOperation {
        if !admin {
            return self.admin_required(ADMIN_REQUIRED_MESSAGE);
        }
        let ids = self.node_ids();
        if ids.is_empty() {
            return self.set_enabled_impl(on, admin, log);
        }
        let (code, text) = run_toggle_nodes(&ids, on, log);
        if code != 0 {
            return VddOperation {
                ok: false,
                code: Some(code),
                message: toggle_failure_message(on, code, &text),
                log: text,
                status: Some(self.status()),
            };
        }
        if !wait.is_zero() {
            if on {
                if self.wait_adapter(wait).is_none() {
                    return VddOperation {
                        ok: false,
                        code: Some(0),
                        message: "设备已启用，但虚拟屏没有重新出现。".to_string(),
                        log: text,
                        status: Some(self.status()),
                    };
                }
            } else {
                let (gone, _secs) = self.wait_gone(wait);
                if !gone && self.device_enabled() != Some(false) {
                    return VddOperation {
                        ok: false,
                        code: Some(0),
                        message: "设备已禁用，但虚拟屏还在。".to_string(),
                        log: text,
                        status: Some(self.status()),
                    };
                }
            }
        }
        VddOperation {
            ok: true,
            code: Some(0),
            message: String::new(),
            log: text.trim().to_string(),
            status: Some(self.status()),
        }
    }

    /// Restart our device node so the driver re-reads vdd_settings.xml.
    pub fn restart_device(&self, log: &mut dyn FnMut(&str)) -> VddOperation {
        self.restart_device_impl(win32::is_admin(), log)
    }

    fn restart_device_impl(&self, admin: bool, log: &mut dyn FnMut(&str)) -> VddOperation {
        if !admin {
            return self.admin_required(RESTART_ADMIN_REQUIRED_MESSAGE);
        }
        let ids = self.node_ids();
        if ids.is_empty() {
            return self.no_node("找不到虚拟屏的设备节点，驱动可能没装好。");
        }
        let (code, text) = run_restart_nodes(&ids, log);
        if code == 0 {
            log("设备已重启");
            return VddOperation {
                ok: true,
                code: Some(0),
                message: String::new(),
                log: text,
                status: Some(self.status()),
            };
        }
        let message = if code == UAC_CANCELLED {
            "没有管理员权限 —— 设备没有重启，改过的设置要等下次开机才生效。".to_string()
        } else if code == EXIT_NO_NODE {
            "找不到虚拟屏的设备节点，驱动可能没装好。".to_string()
        } else {
            pnputil_failure_message(PnpAction::Restart, code, &text)
        };
        VddOperation {
            ok: false,
            code: Some(code),
            message,
            log: text,
            status: Some(self.status()),
        }
    }

    /// Restart the device so it re-reads the mode table, then wait for the
    /// adapter (and, when *want* is given, for that size to be enumerable).
    ///
    /// Returns (ok, display name).  A restart always hands out a new
    /// \\.\DISPLAYnn number, so callers must use the returned name.
    ///
    /// A failed restart is a failure even if the old adapter is still
    /// enumerated, and the old adapter is never accepted as proof that the new
    /// mode table was read: success requires an owned adapter instance whose
    /// display name differs from the one seen before the restart (and, when
    /// *want* is set, that actually offers the requested size).
    pub fn reload_modes(
        &self,
        want: Option<(u32, u32)>,
        timeout: Duration,
        log: &mut dyn FnMut(&str),
    ) -> (bool, Option<String>) {
        let t0 = Instant::now();
        let before = self.adapter().map(|a| a.name);
        let op = self.restart_device(log);
        if !op.ok {
            if op.code == Some(EXIT_NO_NODE) {
                log("找不到虚拟屏的设备节点，驱动可能没装好");
                return (false, before);
            }
            let detail = if op.message.trim().is_empty() {
                format!("退出码 {}", op.code.unwrap_or(-1))
            } else {
                op.message.trim().to_string()
            };
            log(&format!("重启虚拟显示器设备失败：{detail}"));
            return (false, self.adapter().map(|a| a.name).or(before));
        }
        let deadline = t0 + timeout;
        loop {
            let adapters = win32::enum_adapters();
            let mut ready: Option<String> = None;
            for adapter in ownership::find_our_adapters(&adapters) {
                let changed = before
                    .as_deref()
                    .map_or(true, |old| !old.eq_ignore_ascii_case(&adapter.name));
                if !changed {
                    continue;
                }
                let modes_ok = match want {
                    None => true,
                    Some((w, h)) => win32::available_modes(&adapter.name)
                        .iter()
                        .any(|m| m.width == w && m.height == h),
                };
                if modes_ok {
                    ready = Some(adapter.name.clone());
                    break;
                }
            }
            if let Some(name) = ready {
                match want {
                    None => log(&format!(
                        "驱动已重启，模式表重新读过了（{:.1} 秒）",
                        t0.elapsed().as_secs_f64()
                    )),
                    Some((w, h)) => log(&format!(
                        "驱动已重启，现在真的能给出 {w}x{h}（{:.1} 秒）",
                        t0.elapsed().as_secs_f64()
                    )),
                }
                return (true, Some(name));
            }
            if Instant::now() >= deadline {
                let current = self.adapter().map(|a| a.name).or(before);
                let detail = match (&current, want) {
                    (Some(name), Some((w, h))) => {
                        format!("{name} 仍没有 {w}x{h}（模式表可能还没重新读取）")
                    }
                    (Some(name), None) => {
                        format!("没有出现新的显示器实例（仍是 {name}），模式表可能还没重新读取")
                    }
                    (None, _) => "没有等到虚拟显示器适配器".to_string(),
                };
                log(&format!("驱动重启未确认成功：{detail}"));
                return (false, current);
            }
            thread::sleep(Duration::from_millis(300));
        }
    }

    /// Make sure the virtual display is installed, enabled and enumerable.
    pub fn ensure_on(&self, log: &mut dyn FnMut(&str)) -> VddOperation {
        let st = self.status();
        if st.state == VddState::Ready {
            return VddOperation {
                ok: true,
                code: Some(0),
                message: String::new(),
                log: String::new(),
                status: Some(st),
            };
        }
        if st.node.is_empty() {
            let installed = self.install(log);
            if !installed.ok {
                return installed;
            }
        }
        if self.device_enabled() == Some(false) {
            let toggled = self.set_enabled(true, log);
            if !toggled.ok {
                let detail = if toggled.message.trim().is_empty() {
                    format!("退出码 {}", toggled.code.unwrap_or(-1))
                } else {
                    toggled.message.trim().to_string()
                };
                let mut op = toggled;
                op.message = format!("自动启用虚拟屏失败：{detail}");
                return op;
            }
        }
        let ok = self.wait_adapter(Duration::from_secs(25)).is_some();
        VddOperation {
            ok,
            code: Some(if ok { 0 } else { 1 }),
            message: if ok {
                String::new()
            } else {
                "设备已启用，但虚拟屏没有重新出现。".to_string()
            },
            log: String::new(),
            status: Some(self.status()),
        }
    }

    /// Install the driver through tools/vdd_install.ps1.
    pub fn install(&self, log: &mut dyn FnMut(&str)) -> VddOperation {
        self.install_impl(win32::is_admin(), powershell_exe().as_deref(), log)
    }

    fn install_impl(
        &self,
        admin: bool,
        powershell: Option<&Path>,
        log: &mut dyn FnMut(&str),
    ) -> VddOperation {
        let token = unique_token();
        let log_path = self
            .data_dir
            .join("tmp")
            .join(format!("vdd_install_{token}.log"));
        let fail = |code: i32, message: String, text: String| VddOperation {
            ok: false,
            code: Some(code),
            message,
            log: text,
            status: Some(self.status()),
        };
        if !self.install_script.is_file() {
            return fail(
                3,
                format!("安装脚本不存在：{}", self.install_script.display()),
                String::new(),
            );
        }
        if !self.src_dir.is_dir() || !self.nefcon.is_file() {
            return fail(
                3,
                format!(
                    "驱动文件不完整：需要 {} 和 {}",
                    self.src_dir.display(),
                    self.nefcon.display()
                ),
                String::new(),
            );
        }
        let Some(exe) = powershell else {
            return fail(
                1,
                "找不到 PowerShell（powershell.exe / pwsh.exe），无法安装驱动。".to_string(),
                String::new(),
            );
        };
        if !admin {
            return fail(
                EXIT_ADMIN_REQUIRED,
                INSTALL_ADMIN_REQUIRED_MESSAGE.to_string(),
                String::new(),
            );
        }
        let extra = vec![
            "-Src".to_string(),
            self.src_dir.to_string_lossy().into_owned(),
            "-Nef".to_string(),
            self.nefcon.to_string_lossy().into_owned(),
            "-Dest".to_string(),
            DEFAULT_SETTINGS_DIR.to_string(),
            "-Log".to_string(),
            log_path.to_string_lossy().into_owned(),
        ];
        let (code, text) = self.run_ps_file(
            exe,
            &self.install_script,
            &extra,
            &log_path,
            Duration::from_secs(600),
        );
        let ok = code == 0 && text.contains(INSTALL_DONE);
        if ok {
            log("虚拟显示器驱动安装完成。");
            return VddOperation {
                ok: true,
                code: Some(0),
                message: String::new(),
                log: text,
                status: Some(self.status()),
            };
        }
        let message = match code {
            UAC_CANCELLED => "没有管理员权限 —— 驱动没有安装。".to_string(),
            2 => "安装脚本需要管理员权限。".to_string(),
            3 => "驱动文件不完整或缺失。".to_string(),
            EXIT_NO_NODE => {
                "安装后没有找到属于 DroidExtend 的虚拟显示器设备（HardwareIds = Root\\MttVDD）。"
                    .to_string()
            }
            EXIT_NODE_NOT_OK => {
                "虚拟显示器设备节点存在，但状态不正常（或驱动安装程序返回错误）。".to_string()
            }
            _ if text.contains(INSTALL_DONE) => {
                "安装脚本打印了完成标记，但退出码不是 0，按失败处理。".to_string()
            }
            _ => format!("安装虚拟显示器驱动失败（退出码 {code}）。"),
        };
        fail(code, message, text)
    }

    /// Uninstall the driver through tools/vdd_uninstall.ps1.
    pub fn uninstall(&self, log: &mut dyn FnMut(&str)) -> VddOperation {
        self.uninstall_impl(win32::is_admin(), powershell_exe().as_deref(), log)
    }

    fn uninstall_impl(
        &self,
        admin: bool,
        powershell: Option<&Path>,
        log: &mut dyn FnMut(&str),
    ) -> VddOperation {
        let token = unique_token();
        let log_path = self
            .data_dir
            .join("tmp")
            .join(format!("vdd_uninstall_{token}.log"));
        let fail = |code: i32, message: String, text: String| VddOperation {
            ok: false,
            code: Some(code),
            message,
            log: text,
            status: Some(self.status()),
        };
        if !self.uninstall_script.is_file() {
            return fail(
                3,
                format!("卸载脚本不存在：{}", self.uninstall_script.display()),
                String::new(),
            );
        }
        let Some(exe) = powershell else {
            return fail(
                1,
                "找不到 PowerShell（powershell.exe / pwsh.exe），无法卸载驱动。".to_string(),
                String::new(),
            );
        };
        if !admin {
            return fail(
                EXIT_ADMIN_REQUIRED,
                UNINSTALL_ADMIN_REQUIRED_MESSAGE.to_string(),
                String::new(),
            );
        }
        let extra = vec![
            "-Nef".to_string(),
            self.nefcon.to_string_lossy().into_owned(),
            "-Log".to_string(),
            log_path.to_string_lossy().into_owned(),
        ];
        let (code, text) = self.run_ps_file(
            exe,
            &self.uninstall_script,
            &extra,
            &log_path,
            Duration::from_secs(600),
        );
        let ok = code == 0 && text.contains(UNINSTALL_DONE);
        if ok {
            log("虚拟显示器驱动已卸载。");
            return VddOperation {
                ok: true,
                code: Some(0),
                message: String::new(),
                log: text,
                status: Some(self.status()),
            };
        }
        let message = match code {
            UAC_CANCELLED => "没有管理员权限 —— 驱动没有卸载。".to_string(),
            2 => "卸载脚本参数或环境不符合预期。".to_string(),
            3 => "缺少卸载所需的文件。".to_string(),
            _ if text.contains(UNINSTALL_DONE) => {
                "卸载脚本打印了完成标记，但退出码不是 0，按失败处理。".to_string()
            }
            _ => format!("卸载虚拟显示器驱动失败（退出码 {code}）。"),
        };
        fail(code, message, text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_test_dir(tag: &str) -> PathBuf {
        let name = format!("dx-vdd-{tag}-{}", unique_token());
        // Prefer the OS temp directory, falling back to the workspace target tree
        // when a sandbox denies temp writes to binaries under `target/`.
        let mut candidates = vec![std::env::temp_dir().join(&name)];
        if let Some(workspace) = Path::new(env!("CARGO_MANIFEST_DIR")).parent() {
            candidates.push(
                workspace
                    .join("target")
                    .join("dx-display-test-tmp")
                    .join(&name),
            );
        }
        candidates
            .into_iter()
            .find(|p| fs::create_dir_all(p).is_ok())
            .expect("temp dir")
    }

    fn dummy_vdd() -> Vdd {
        Vdd::with_settings(
            Path::new(r"C:\Program Files\DroidExtend"),
            Path::new(r"C:\Users\x\AppData\Local\DroidExtend"),
            Path::new(r"C:\VirtualDisplayDriver"),
        )
    }

    #[test]
    fn pnputil_args_use_native_device_switches() {
        let id = "ROOT\\DISPLAY\\0001";
        assert_eq!(
            pnputil_args(PnpAction::Enable, id),
            vec!["/enable-device".to_string(), id.to_string()]
        );
        assert_eq!(
            pnputil_args(PnpAction::Disable, id),
            vec!["/disable-device".to_string(), id.to_string()]
        );
        assert_eq!(
            pnputil_args(PnpAction::Restart, "ROOT\\DISPLAY\\0002"),
            vec![
                "/restart-device".to_string(),
                "ROOT\\DISPLAY\\0002".to_string()
            ]
        );
        assert_eq!(PnpAction::toggle(true), PnpAction::Enable);
        assert_eq!(PnpAction::toggle(false), PnpAction::Disable);
        assert_eq!(PnpAction::Enable.flag(), "/enable-device");
        assert_eq!(PnpAction::Disable.flag(), "/disable-device");
        assert_eq!(PnpAction::Restart.flag(), "/restart-device");
    }

    #[test]
    fn pnputil_exe_is_the_system_binary() {
        let exe = pnputil_exe();
        assert!(exe.is_absolute(), "{}", exe.display());
        assert!(
            exe.ends_with(Path::new("System32").join("pnputil.exe")),
            "{}",
            exe.display()
        );
    }

    #[test]
    fn pnputil_failure_message_prefers_output_and_falls_back_to_exit_code() {
        assert_eq!(
            pnputil_failure_message(PnpAction::Enable, 5, "  Access is denied.  "),
            "Access is denied."
        );
        assert_eq!(
            pnputil_failure_message(PnpAction::Disable, 5, "  "),
            "切换设备状态失败（退出码 5）"
        );
        assert_eq!(
            pnputil_failure_message(PnpAction::Restart, 7, ""),
            "重启虚拟显示器设备失败（退出码 7）"
        );
    }

    #[test]
    fn toggle_failure_message_reports_missing_elevation_for_code_1223() {
        assert_eq!(
            toggle_failure_message(true, UAC_CANCELLED, ""),
            "没有管理员权限 —— 虚拟屏没有重新启用，投屏起不来。"
        );
        assert_eq!(
            toggle_failure_message(false, UAC_CANCELLED, ""),
            "没有管理员权限 —— 虚拟屏没有关掉，它还在系统里。"
        );
        assert_eq!(
            toggle_failure_message(true, EXIT_NO_NODE, ""),
            "找不到虚拟屏的设备节点，可能驱动还没装好。"
        );
        assert_eq!(toggle_failure_message(false, 9, "raw error"), "raw error");
    }

    #[test]
    fn node_enabled_only_accepts_ok_status() {
        assert!(node_enabled("OK"));
        assert!(node_enabled("ok"));
        assert!(node_enabled("Ok"));
        assert!(!node_enabled("Error"));
        assert!(!node_enabled("Degraded"));
        assert!(!node_enabled(""));
    }

    #[test]
    fn non_admin_toggle_and_restart_return_clear_errors_without_running_pnputil() {
        let vdd = dummy_vdd();
        let mut logs: Vec<String> = Vec::new();
        let mut log = |line: &str| logs.push(line.to_string());

        let toggle = vdd.set_enabled_impl(true, false, &mut log);
        assert!(!toggle.ok);
        assert_eq!(toggle.code, Some(EXIT_ADMIN_REQUIRED));
        assert_eq!(toggle.message, ADMIN_REQUIRED_MESSAGE);
        assert!(toggle.log.is_empty());
        assert!(toggle.message.contains("需要管理员权限"));

        let fast = vdd.set_enabled_fast_impl(false, Duration::from_secs(2), false, &mut log);
        assert!(!fast.ok);
        assert_eq!(fast.code, Some(EXIT_ADMIN_REQUIRED));
        assert_eq!(fast.message, ADMIN_REQUIRED_MESSAGE);
        assert!(fast.log.is_empty());

        let restart = vdd.restart_device_impl(false, &mut log);
        assert!(!restart.ok);
        assert_eq!(restart.code, Some(EXIT_ADMIN_REQUIRED));
        assert_eq!(restart.message, RESTART_ADMIN_REQUIRED_MESSAGE);
        assert!(restart.log.is_empty());
        assert!(logs.is_empty());
    }

    #[test]
    fn install_checks_script_then_powershell_then_admin_and_never_runs_non_admin() {
        let bare_root = temp_test_dir("install-bare");
        let data = temp_test_dir("install-data");
        let settings = temp_test_dir("install-settings");
        let mut logs: Vec<String> = Vec::new();
        let mut log = |line: &str| logs.push(line.to_string());

        let bare = Vdd::with_settings(&bare_root, &data, &settings);
        let missing_script = bare.install_impl(false, None, &mut log);
        assert!(!missing_script.ok);
        assert_eq!(missing_script.code, Some(3));
        assert!(missing_script.message.contains("安装脚本不存在："));

        let root = temp_test_dir("install-root");
        fs::create_dir_all(root.join("tools")).expect("tools dir");
        fs::write(root.join("tools").join("vdd_install.ps1"), b"exit 77\n").expect("script");
        fs::create_dir_all(root.join("tools/vdd/vdd25/VirtualDisplayDriver")).expect("src dir");
        fs::create_dir_all(root.join("tools/vdd/nefcon/x64")).expect("nefcon dir");
        fs::write(root.join("tools/vdd/nefcon/x64/nefconw.exe"), b"stub").expect("nefcon");
        let vdd = Vdd::with_settings(&root, &data, &settings);

        let no_ps = vdd.install_impl(false, None, &mut log);
        assert!(!no_ps.ok);
        assert_eq!(no_ps.code, Some(1));
        assert_eq!(
            no_ps.message,
            "找不到 PowerShell（powershell.exe / pwsh.exe），无法安装驱动。"
        );
        assert!(no_ps.log.is_empty());

        let no_admin = vdd.install_impl(false, Some(Path::new("powershell.exe")), &mut log);
        assert!(!no_admin.ok);
        assert_eq!(no_admin.code, Some(EXIT_ADMIN_REQUIRED));
        assert_eq!(no_admin.message, INSTALL_ADMIN_REQUIRED_MESSAGE);
        assert!(no_admin.log.is_empty());
        assert!(logs.is_empty());
        assert!(
            !data.join("tmp").exists(),
            "install must not start anything"
        );
        let _ = fs::remove_dir_all(&bare_root);
        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&data);
        let _ = fs::remove_dir_all(&settings);
    }

    #[test]
    fn uninstall_checks_script_then_powershell_then_admin_and_never_runs_non_admin() {
        let bare_root = temp_test_dir("uninstall-bare");
        let data = temp_test_dir("uninstall-data");
        let settings = temp_test_dir("uninstall-settings");
        let mut logs: Vec<String> = Vec::new();
        let mut log = |line: &str| logs.push(line.to_string());

        let bare = Vdd::with_settings(&bare_root, &data, &settings);
        let missing_script = bare.uninstall_impl(false, None, &mut log);
        assert!(!missing_script.ok);
        assert_eq!(missing_script.code, Some(3));
        assert!(missing_script.message.contains("卸载脚本不存在："));

        let root = temp_test_dir("uninstall-root");
        fs::create_dir_all(root.join("tools")).expect("tools dir");
        fs::write(root.join("tools").join("vdd_uninstall.ps1"), b"exit 77\n").expect("script");
        let vdd = Vdd::with_settings(&root, &data, &settings);

        let no_ps = vdd.uninstall_impl(false, None, &mut log);
        assert!(!no_ps.ok);
        assert_eq!(no_ps.code, Some(1));
        assert_eq!(
            no_ps.message,
            "找不到 PowerShell（powershell.exe / pwsh.exe），无法卸载驱动。"
        );
        assert!(no_ps.log.is_empty());

        let no_admin = vdd.uninstall_impl(false, Some(Path::new("powershell.exe")), &mut log);
        assert!(!no_admin.ok);
        assert_eq!(no_admin.code, Some(EXIT_ADMIN_REQUIRED));
        assert_eq!(no_admin.message, UNINSTALL_ADMIN_REQUIRED_MESSAGE);
        assert!(no_admin.log.is_empty());
        assert!(logs.is_empty());
        assert!(
            !data.join("tmp").exists(),
            "uninstall must not start anything"
        );
        let _ = fs::remove_dir_all(&bare_root);
        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&data);
        let _ = fs::remove_dir_all(&settings);
    }

    #[test]
    fn read_text_lossy_strips_bom() {
        let dir = temp_test_dir("bom");
        let p = dir.join("bom.txt");
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice("hello\r\n".as_bytes());
        fs::write(&p, bytes).expect("write");
        assert_eq!(read_text_lossy(&p), "hello\r\n");
        assert_eq!(read_text_lossy(&dir.join("missing.txt")), "");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_path_follows_install_dir() {
        let root = Path::new(r"C:\Program Files\DroidExtend");
        let data = Path::new(r"C:\Users\x\AppData\Local\DroidExtend");
        let vdd = Vdd::new(root, data);
        assert_eq!(
            vdd.settings_path(),
            Path::new(r"C:\VirtualDisplayDriver\vdd_settings.xml")
        );
        assert!(vdd.install_script().ends_with("tools\\vdd_install.ps1"));
        let custom = Vdd::with_settings(root, data, Path::new(r"D:\settings"));
        assert_eq!(
            custom.settings_path(),
            Path::new(r"D:\settings\vdd_settings.xml")
        );
    }

    #[test]
    fn pnputil_failure_message_drops_banner_and_joins_lines() {
        let raw = "Microsoft PnP 工具\n\n无法启用设备:  ROOT\\DISPLAY\\0001\n设备没有连接。\n\n";
        assert_eq!(
            pnputil_failure_message(PnpAction::Enable, 1167, raw),
            "无法启用设备:  ROOT\\DISPLAY\\0001 设备没有连接。"
        );
        assert_eq!(
            clean_pnputil_output("Microsoft PnP Utility\n\nAccess is denied.\n"),
            "Access is denied."
        );
        assert_eq!(clean_pnputil_output("  \n\n"), "");
    }

    #[test]
    fn fallback_is_used_for_pnputil_refusals_but_not_for_clear_conditions() {
        assert!(!should_fallback_to_powershell(0));
        assert!(!should_fallback_to_powershell(UAC_CANCELLED));
        assert!(!should_fallback_to_powershell(EXIT_NO_NODE));
        assert!(should_fallback_to_powershell(1167));
        assert!(should_fallback_to_powershell(1));
        assert!(should_fallback_to_powershell(5));
    }

    #[test]
    fn toggle_ps_script_quotes_ids_and_switches_cmdlets() {
        let ids = vec![
            "ROOT\\DISPLAY\\0001".to_string(),
            "ROOT\\DISPLAY\\O'Brien".to_string(),
        ];
        let on = toggle_ps_body(true, &ids);
        assert!(on.contains("Enable-PnpDevice -InstanceId $id -Confirm:$false -ErrorAction Stop"));
        assert!(on.contains("'ROOT\\DISPLAY\\0001', 'ROOT\\DISPLAY\\O''Brien'"));
        assert!(on.contains("[Console]::OutputEncoding = [System.Text.Encoding]::UTF8"));
        assert!(on.contains("$d -and $st -eq 'OK'"));
        assert!(on.contains("exit 5"));
        let off = toggle_ps_body(false, &ids);
        assert!(off.contains("Disable-PnpDevice -InstanceId $id -Confirm:$false -ErrorAction Stop"));
        assert!(off.contains("$st -ne 'OK'"));
        assert!(!off.contains("Enable-PnpDevice"));
        assert_eq!(ps_single_quote("a'b"), "'a''b'");
    }

    #[test]
    fn restart_ps_script_disables_then_enables_and_checks_status() {
        let body = restart_ps_body(&["ROOT\\DISPLAY\\0001".to_string()]);
        let dis = body.find("Disable-PnpDevice").expect("disable");
        let en = body.find("Enable-PnpDevice").expect("enable");
        assert!(dis < en);
        assert!(body.contains("Start-Sleep -Milliseconds 700"));
        assert!(body.contains("$d -and $st -eq 'OK'"));
        assert!(body.contains("exit 5"));
    }

    #[test]
    fn ps_failure_detail_turns_rows_into_readable_text() {
        assert_eq!(
            ps_failure_detail("ROOT\\DISPLAY\\0001|error|Access is denied.\n", 5),
            "ROOT\\DISPLAY\\0001 报错：Access is denied."
        );
        assert_eq!(
            ps_failure_detail("ROOT\\DISPLAY\\0001|Error\n", 5),
            "ROOT\\DISPLAY\\0001 状态 Error"
        );
        assert_eq!(ps_failure_detail("", 5), "退出码 5");
        assert_eq!(ps_failure_detail("  \n", 3), "退出码 3");
    }

    #[test]
    fn fallback_without_powershell_reports_the_pnputil_error_and_the_missing_retry() {
        let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
        let fake_pnp = PathBuf::from(&system_root)
            .join("System32")
            .join("whoami.exe");
        if !fake_pnp.is_file() {
            return;
        }
        let ids = vec!["ROOT\\DISPLAY\\__probe_missing__".to_string()];
        let mut logs: Vec<String> = Vec::new();
        let mut log = |line: &str| logs.push(line.to_string());
        let (code, text) = run_toggle_nodes_with(&ids, true, &mut log, &fake_pnp, None);
        assert_ne!(code, 0);
        assert!(logs.is_empty(), "logs: {logs:?}");
        assert!(
            text.ends_with("（找不到 PowerShell，无法回退重试）"),
            "text: {text}"
        );
        assert!(
            text.contains("无效参数") || text.contains("Invalid argument"),
            "text: {text}"
        );
    }

    #[test]
    fn fallback_reports_both_failures_when_powershell_cannot_fix_the_node() {
        let Some(ps) = powershell_exe() else {
            return;
        };
        let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
        let fake_pnp = PathBuf::from(&system_root)
            .join("System32")
            .join("whoami.exe");
        if !fake_pnp.is_file() {
            return;
        }
        let ids = vec!["ROOT\\DISPLAY\\__probe_missing__".to_string()];
        let mut logs: Vec<String> = Vec::new();
        let mut log = |line: &str| logs.push(line.to_string());
        let (code, text) = run_toggle_nodes_with(&ids, true, &mut log, &fake_pnp, Some(&ps));
        assert_ne!(code, 0);
        assert!(
            logs.iter()
                .any(|line| line == "pnputil 没能切换设备状态，改用 PowerShell 再试一次。"),
            "logs: {logs:?}"
        );
        assert!(text.contains("pnputil 失败（退出码 1）："), "text: {text}");
        assert!(
            text.contains("PowerShell 回退也失败（退出码 5）："),
            "text: {text}"
        );
        assert!(text.contains("__probe_missing__"), "text: {text}");
    }
}
