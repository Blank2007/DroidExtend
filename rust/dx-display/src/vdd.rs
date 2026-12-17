//! Virtual Display Driver (MttVDD) lifecycle.
//!
//! Ownership is always decided from PnP hardware ids through SetupAPI
//! in-process, never from instance numbers or friendly names (ADR-006).
//! Everything that needs elevation is either a direct pnputil call (when
//! already elevated) or a short PowerShell body launched through
//! ShellExecuteExW with the runas verb.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use dx_core::paths::PathResolver;

use crate::ownership;
use crate::types::{AdapterInfo, ForeignAdapter, PnpNode, VddOperation, VddState, VddStatus};
use crate::win32::{self, ElevatedRun};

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
/// Win32 ERROR_CANCELLED, used for a declined UAC prompt.
pub const UAC_CANCELLED: i32 = 1223;
/// Install script exit code: no owned device node exists.
pub const EXIT_NO_NODE: i32 = 4;
/// Install script exit code: owned node exists but is not healthy / nefcon failed.
pub const EXIT_NODE_NOT_OK: i32 = 5;

static SCRIPT_SEQ: AtomicU64 = AtomicU64::new(0);

fn unique_token() -> String {
    let n = SCRIPT_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{}_{}", std::process::id(), n)
}

/// Quote a string as a PowerShell single-quoted literal.
pub fn ps_single(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

fn ps_id_array(ids: &[String]) -> String {
    let mut out = String::from("@(");
    for (i, id) in ids.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&ps_single(id));
    }
    out.push(')');
    out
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
        Some(first.status.eq_ignore_ascii_case("ok"))
    }

    /// Snapshot of the driver state.
    #[must_use]
    pub fn status(&self) -> VddStatus {
        let nodes = self.device_nodes();
        let adapters = win32::enum_adapters();
        let adapter = ownership::find_our_adapter(&adapters).cloned();
        let foreign = ownership::foreign_adapters(&adapters);
        let files = self.driver_files_present();
        let enabled = nodes.first().map(|n| n.status.eq_ignore_ascii_case("ok"));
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

fn read_pipe_text<R: std::io::Read>(mut r: R) -> String {
    let mut buf = Vec::new();
    let _ = r.read_to_end(&mut buf);
    String::from_utf8_lossy(&buf).into_owned()
}

/// Run an executable directly with a timeout.  Returns (exit code, output,
/// timed_out).  The exit code is None when the process could not be started
/// or had to be killed.
fn run_direct(exe: &Path, args: &[String], timeout: Duration) -> (Option<i32>, String, bool) {
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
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
                format!("cannot start {}: {err}", exe.display()),
                false,
            )
        }
    };
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return (None, "timeout".to_string(), true);
                }
                thread::sleep(Duration::from_millis(40));
            }
            Err(err) => return (None, format!("wait failed: {err}"), false),
        }
    }
    let output = child.stdout.take().map(read_pipe_text).unwrap_or_default();
    let code = child
        .try_wait()
        .ok()
        .flatten()
        .and_then(|status| status.code());
    (code, output, false)
}

fn quote_win_arg(value: &str) -> String {
    format!("\"{}\"", value.replace('"', "\\\""))
}

fn write_ps_script(dir: &Path, tag: &str, body: &str) -> std::io::Result<(PathBuf, PathBuf)> {
    let tmp = dir.join("tmp");
    fs::create_dir_all(&tmp)?;
    let token = unique_token();
    let script = tmp.join(format!("droidextend_vdd_{tag}_{token}.ps1"));
    let log = tmp.join(format!("vdd_{tag}_{token}.log"));
    let expanded = body.replace("__LOG__", &ps_single(&log.to_string_lossy()));
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(expanded.as_bytes());
    fs::write(&script, bytes)?;
    Ok((script, log))
}

fn remove_quiet(path: &Path) {
    let _ = fs::remove_file(path);
}

impl Vdd {
    /// Run a PowerShell body elevated when needed and read back its log.
    ///
    /// The log path is embedded as __LOG__; the script and its log are
    /// removed afterwards, and the script name is unique so two concurrent
    /// calls can never overwrite each other.
    fn run_ps_body(
        &self,
        body: &str,
        tag: &str,
        timeout: Duration,
        elevate: bool,
    ) -> (i32, String) {
        let (script, log_path) = match write_ps_script(&self.data_dir, tag, body) {
            Ok(pair) => pair,
            Err(err) => return (1, format!("cannot write the PowerShell script: {err}")),
        };
        let Some(exe) = powershell_exe() else {
            remove_quiet(&script);
            return (
                1,
                "找不到 PowerShell（powershell.exe / pwsh.exe），无法操作设备节点。".to_string(),
            );
        };
        let script_arg = script.to_string_lossy().into_owned();
        let mut code: Option<i32> = None;
        let mut output = String::new();
        if elevate && !win32::is_admin() {
            let params = format!(
                "-NoProfile -WindowStyle Hidden -ExecutionPolicy Bypass -File {}",
                quote_win_arg(&script_arg)
            );
            let cwd = self.root.to_string_lossy().into_owned();
            let ms = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX);
            match win32::shell_exec_runas(&exe.to_string_lossy(), &params, &cwd, ms) {
                ElevatedRun::Exited(c) => code = Some(c),
                ElevatedRun::Cancelled => code = Some(UAC_CANCELLED),
                ElevatedRun::TimedOut => code = None,
                ElevatedRun::Failed(msg) => output = msg,
            }
        } else {
            let args = vec![
                "-NoProfile".to_string(),
                "-ExecutionPolicy".to_string(),
                "Bypass".to_string(),
                "-File".to_string(),
                script_arg,
            ];
            let (c, out, _timed_out) = run_direct(&exe, &args, timeout);
            code = c;
            output = out;
        }
        let log_text = read_text_lossy(&log_path);
        let text = if !log_text.trim().is_empty() {
            log_text
        } else {
            output
        };
        remove_quiet(&script);
        remove_quiet(&log_path);
        let exit = code.unwrap_or(1);
        (exit, text)
    }

    /// Run one of the shipped PowerShell scripts (install / uninstall).
    ///
    /// The scripts always run elevated so their own admin check passes; the
    /// log file they write is read back and cleaned up.
    fn run_ps_file(
        &self,
        script: &Path,
        extra_args: &[String],
        log_path: &Path,
        timeout: Duration,
    ) -> Option<(i32, String)> {
        if !script.is_file() {
            return None;
        }
        let exe = powershell_exe()?;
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
        let mut code: Option<i32> = None;
        let mut output = String::new();
        let mut timed_out = false;
        if win32::is_admin() {
            let (c, out, to) = run_direct(&exe, &args, timeout);
            code = c;
            output = out;
            timed_out = to;
        } else {
            let params = args
                .iter()
                .map(|a| quote_win_arg(a))
                .collect::<Vec<_>>()
                .join(" ");
            let cwd = self.root.to_string_lossy().into_owned();
            let ms = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX);
            match win32::shell_exec_runas(&exe.to_string_lossy(), &params, &cwd, ms) {
                ElevatedRun::Exited(c) => code = Some(c),
                ElevatedRun::Cancelled => code = Some(UAC_CANCELLED),
                ElevatedRun::TimedOut => timed_out = true,
                ElevatedRun::Failed(msg) => output = msg,
            }
        }
        let log_text = read_text_lossy(log_path);
        remove_quiet(log_path);
        let text = if !log_text.trim().is_empty() {
            log_text
        } else {
            output
        };
        let _ = timed_out;
        Some((code.unwrap_or(1), text))
    }
}

// ---------------------------------------------------------------------------
// Device node operations
// ---------------------------------------------------------------------------

const TOGGLE_BODY: &str = r#"$ErrorActionPreference = 'Continue'
$log = __LOG__
function Say($m) { if ($log) { try { Add-Content -LiteralPath $log -Value $m -Encoding UTF8 } catch { } } }
Say 'begin'
$ids = __IDS__
if (-not $ids) { Say 'no-node'; exit 4 }
$bad = 0
foreach ($id in $ids) {
    if ('__ACTION__' -eq 'disable') {
        Disable-PnpDevice -InstanceId $id -Confirm:$false -ErrorAction SilentlyContinue
    } else {
        Enable-PnpDevice -InstanceId $id -Confirm:$false -ErrorAction SilentlyContinue
    }
    Start-Sleep -Milliseconds 500
    $d = Get-PnpDevice -InstanceId $id -ErrorAction SilentlyContinue
    if ('__ACTION__' -eq 'disable') {
        if ($d -and $d.Status -eq 'OK') { $bad++ }
    } else {
        if (-not $d -or $d.Status -ne 'OK') { $bad++ }
    }
    if ($d) { Say ($id + '|' + $d.Status) } else { Say ($id + '|gone') }
}
if ($bad -gt 0) { Say 'not-ok'; exit 5 }
Say 'done'
exit 0
"#;

const RESTART_BODY: &str = r#"$ErrorActionPreference = 'Continue'
$log = __LOG__
function Say($m) { if ($log) { try { Add-Content -LiteralPath $log -Value $m -Encoding UTF8 } catch { } } }
Say 'begin'
$ids = __IDS__
if (-not $ids) { Say 'no-node'; exit 4 }
$bad = 0
foreach ($id in $ids) {
    Say ('node ' + $id)
    $out = & pnputil /restart-device $id 2>&1
    Say ('pnputil rc=' + $LASTEXITCODE + ' ' + ($out -join ' '))
    if ($LASTEXITCODE -ne 0) {
        Say 'fallback disable/enable'
        Disable-PnpDevice -InstanceId $id -Confirm:$false -ErrorAction SilentlyContinue
        Start-Sleep -Milliseconds 700
        Enable-PnpDevice -InstanceId $id -Confirm:$false -ErrorAction SilentlyContinue
    }
    $d = Get-PnpDevice -InstanceId $id -ErrorAction SilentlyContinue
    if (-not $d -or $d.Status -ne 'OK') { $bad = 1; Say 'node not OK afterwards' }
}
if ($bad) { Say 'failed'; exit 5 }
Say 'done'
exit 0
"#;

impl Vdd {
    fn node_ids(&self) -> Vec<String> {
        self.device_nodes().into_iter().map(|n| n.id).collect()
    }

    /// Enable or disable our device node through PowerShell, then verify the
    /// observable outcome (adapter back / adapter gone).
    pub fn set_enabled(&self, on: bool, log: &mut dyn FnMut(&str)) -> VddOperation {
        let ids = self.node_ids();
        if ids.is_empty() {
            return VddOperation {
                ok: false,
                code: Some(EXIT_NO_NODE),
                message: "找不到虚拟屏的设备节点，可能驱动还没装好。".to_string(),
                log: String::new(),
                status: Some(self.status()),
            };
        }
        let action = if on { "enable" } else { "disable" };
        let body = TOGGLE_BODY
            .replace("__IDS__", &ps_id_array(&ids))
            .replace("__ACTION__", action);
        let (code, text) = self.run_ps_body(&body, "toggle", Duration::from_secs(180), true);
        let fail = |message: String| VddOperation {
            ok: false,
            code: Some(code),
            message,
            log: text.clone(),
            status: Some(self.status()),
        };
        if code == UAC_CANCELLED {
            return fail(if on {
                "UAC 被取消 —— 虚拟屏没有重新启用，投屏起不来。".to_string()
            } else {
                "UAC 被取消 —— 虚拟屏没有关掉，它还在系统里。".to_string()
            });
        }
        if code == EXIT_NO_NODE {
            return fail("找不到虚拟屏的设备节点，可能驱动还没装好。".to_string());
        }
        if code != 0 && code != EXIT_NODE_NOT_OK {
            return fail(if text.trim().is_empty() {
                format!("切换设备状态失败（退出码 {code}）")
            } else {
                text.trim().to_string()
            });
        }
        if on {
            if self.wait_adapter(Duration::from_secs(25)).is_none() {
                return fail("设备已启用，但虚拟屏没有重新出现。".to_string());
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
                return fail(format!(
                    "设备已禁用，但虚拟屏还在（{secs:.0} 秒内没消失）。"
                ));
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
    /// Falls back to set_enabled() when pnputil is unavailable or refuses.
    pub fn set_enabled_fast(
        &self,
        on: bool,
        wait: Duration,
        log: &mut dyn FnMut(&str),
    ) -> VddOperation {
        let ids = self.node_ids();
        if ids.is_empty() {
            return self.set_enabled(on, log);
        }
        let action = if on {
            "/enable-device"
        } else {
            "/disable-device"
        };
        let exe = pnputil_exe();
        let mut ok = true;
        let mut text = String::new();
        for id in &ids {
            let args = vec![action.to_string(), id.clone()];
            let (code, out, _to) = run_direct(&exe, &args, Duration::from_secs(20));
            if out.trim().is_empty() {
                text = out;
            } else {
                text = format!("{text}\n{}", out.trim());
            }
            if code != Some(0) {
                ok = false;
            }
        }
        if !ok {
            log("pnputil 没能切换设备状态，改用 PowerShell 再试一次。");
            return self.set_enabled(on, log);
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
        let ids = self.node_ids();
        if ids.is_empty() {
            return VddOperation {
                ok: false,
                code: Some(EXIT_NO_NODE),
                message: "找不到虚拟屏的设备节点，驱动可能没装好。".to_string(),
                log: String::new(),
                status: Some(self.status()),
            };
        }
        let body = RESTART_BODY.replace("__IDS__", &ps_id_array(&ids));
        let (code, text) = self.run_ps_body(&body, "restart", Duration::from_secs(180), true);
        if code == UAC_CANCELLED {
            return VddOperation {
                ok: false,
                code: Some(code),
                message: "UAC 被取消 —— 设备没有重启，改过的设置要等下次开机才生效。".to_string(),
                log: text,
                status: Some(self.status()),
            };
        }
        if code == 0 {
            let message = if text.trim().is_empty() {
                "设备已重启（退出码 0；提权进程的日志读不到，不影响结果）".to_string()
            } else {
                log("设备已重启");
                String::new()
            };
            return VddOperation {
                ok: true,
                code: Some(0),
                message,
                log: text,
                status: Some(self.status()),
            };
        }
        VddOperation {
            ok: false,
            code: Some(code),
            message: if text.trim().is_empty() {
                format!("重启虚拟显示器设备失败（退出码 {code}）")
            } else {
                text.trim().to_string()
            },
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
                return toggled;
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
        let Some((code, text)) = self.run_ps_file(
            &self.install_script,
            &extra,
            &log_path,
            Duration::from_secs(600),
        ) else {
            return fail(
                1,
                "找不到 PowerShell（powershell.exe / pwsh.exe），无法安装驱动。".to_string(),
                String::new(),
            );
        };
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
            UAC_CANCELLED => "UAC 被取消 —— 驱动没有安装。".to_string(),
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
        let extra = vec![
            "-Nef".to_string(),
            self.nefcon.to_string_lossy().into_owned(),
            "-Log".to_string(),
            log_path.to_string_lossy().into_owned(),
        ];
        let Some((code, text)) = self.run_ps_file(
            &self.uninstall_script,
            &extra,
            &log_path,
            Duration::from_secs(600),
        ) else {
            return fail(
                1,
                "找不到 PowerShell（powershell.exe / pwsh.exe），无法卸载驱动。".to_string(),
                String::new(),
            );
        };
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
            UAC_CANCELLED => "UAC 被取消 —— 驱动没有卸载。".to_string(),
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

    #[test]
    fn ps_single_escapes_quotes() {
        assert_eq!(ps_single("plain"), "'plain'");
        assert_eq!(ps_single("it's"), "'it''s'");
        assert_eq!(ps_single("C:\\a b\\c.ps1"), "'C:\\a b\\c.ps1'");
    }

    #[test]
    fn id_array_is_comma_separated() {
        let ids = vec![
            "ROOT\\DISPLAY\\0001".to_string(),
            "ROOT\\DISPLAY\\0002".to_string(),
        ];
        assert_eq!(
            ps_id_array(&ids),
            "@('ROOT\\DISPLAY\\0001','ROOT\\DISPLAY\\0002')"
        );
        assert_eq!(ps_id_array(&[]), "@()");
    }

    #[test]
    fn quote_win_arg_wraps_and_escapes() {
        assert_eq!(quote_win_arg("a b"), "\"a b\"");
        assert_eq!(quote_win_arg("a\"b"), "\"a\\\"b\"");
    }

    #[test]
    fn read_text_lossy_strips_bom() {
        let name = format!("dx-vdd-{}", unique_token());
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
        let dir = candidates
            .into_iter()
            .find(|p| fs::create_dir_all(p).is_ok())
            .expect("temp dir");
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
}
