//! Hidden PowerShell handoff that applies the downloaded installer after the app exits.
//!
//! The installer cannot replace `DroidExtend.exe` while it is running, and the app
//! cannot wait for an installer that is waiting for the app.  A tiny PowerShell
//! script breaks the deadlock: it polls until this process is gone, runs Inno Setup
//! silently (`/SILENT /NORESTART /DIR=<install_dir>`), restarts the new build when
//! asked, removes the installer and finally deletes itself.  Everything it does
//! lands in `apply_update.log` next to the script.  This mirrors legacy
//! `host/update.py` (`APPLY_PS1`, `run_installer`) including the PowerShell quoting
//! rules and the UTF-8 BOM + CRLF encoding PowerShell 5.1 needs to read non-ASCII
//! paths correctly.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// `CREATE_NO_WINDOW`: hidden console.  Never `DETACHED_PROCESS`, which made the
/// child exit 0 without running anything on the measured Windows 10 image.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// `CREATE_NEW_PROCESS_GROUP`: own group so console events aimed at us miss it.
#[cfg(windows)]
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
/// `CREATE_BREAKAWAY_FROM_JOB`: survive when our process sits in a job object;
/// only permitted by jobs that allow breakaway, so it is tried then dropped.
#[cfg(windows)]
const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;

/// PowerShell source of `apply_update.ps1` (before placeholder substitution).
const APPLY_PS1: &str = r#"$ErrorActionPreference = 'Continue'
$log = @LOG@
function Say($m) {
    try { Add-Content -LiteralPath $log -Value ((Get-Date).ToString('HH:mm:ss') + '  ' + $m) -Encoding UTF8 } catch { }
}
Say 'started; waiting for the running app to exit'
$deadline = (Get-Date).AddSeconds(180)
while ($true) {
    if (-not (Get-Process -Id @PID@ -ErrorAction SilentlyContinue)) { break }
    if ((Get-Date) -gt $deadline) { Say 'timed out waiting for the app; continuing anyway'; break }
    Start-Sleep -Milliseconds 250
}
Say 'app is gone; running the installer'
try {
    $p = Start-Process -FilePath @INSTALLER@ -ArgumentList @(@ARGS@) -Wait -PassThru
    Say ('installer exit code ' + $p.ExitCode)
} catch {
    Say ('could not run the installer: ' + $_.Exception.Message)
}
@RESTART@
@CLEANUP@
Say 'done'
Remove-Item -LiteralPath $MyInvocation.MyCommand.Path -Force -ErrorAction SilentlyContinue
"#;

/// One-line message shown when no PowerShell candidate works on this machine
/// (the same wording as legacy `host/ps.py::hint`).
const NO_POWERSHELL_HINT: &str =
    "这台机器上没有可用的 PowerShell（powershell.exe 启动失败，也没装 pwsh）。\
驱动安装、虚拟屏开关、USB 模式检查、程序自带更新都依赖它 —— \
请在管理员命令提示符里运行 sfc /scannow 与 \
DISM /Online /Cleanup-Image /RestoreHealth 修好组件，\
或安装 PowerShell 7（https://aka.ms/powershell）后再试。";

/// Quote one string literal for PowerShell (single quotes, doubled inside).
fn ps_quote(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('\'');
    quoted.push_str(&text.replace('\'', "''"));
    quoted.push('\'');
    quoted
}

/// Quote one element of `Start-Process -ArgumentList` when it contains spaces.
///
/// PowerShell 5.1 joins the array with single spaces without adding quotes, so
/// `/DIR=C:\Program Files\DroidExtend` would reach the installer as three
/// arguments and the install would land in the wrong folder.  Embedding double
/// quotes keeps it one argument; a trailing backslash is escaped so the closing
/// quote is not treated as a literal quote by the Windows command line parser.
fn start_process_arg(arg: &str) -> String {
    if !arg.contains([' ', '\t']) {
        return arg.to_string();
    }
    let mut inner = arg.replace('"', "\\\"");
    if inner.ends_with('\\') {
        inner.push('\\');
    }
    format!("\"{inner}\"")
}

/// Render the PowerShell source for `apply_update.ps1`.
///
/// `exe`, `install_dir` and `installer` are raw paths; an empty `exe` keeps the
/// legacy `dev run: nothing to restart` branch, an empty `install_dir` omits
/// `/DIR=`, and `delete_installer == false` keeps the downloaded installer.
fn render_ps_script(
    log_path: &str,
    pid: u32,
    installer: &str,
    install_dir: &str,
    exe: &str,
    delete_installer: bool,
) -> String {
    let mut args = vec!["/SILENT".to_string(), "/NORESTART".to_string()];
    if !install_dir.is_empty() {
        args.push(format!("/DIR={install_dir}"));
    }
    let args_ps = args
        .iter()
        .map(|arg| ps_quote(&start_process_arg(arg)))
        .collect::<Vec<_>>()
        .join(", ");
    let restart = if exe.is_empty() {
        "Say 'dev run: nothing to restart'".to_string()
    } else {
        let quoted = ps_quote(exe);
        format!("if (Test-Path {quoted}) {{ Say 'starting the new build'; Start-Process -FilePath {quoted} }}")
    };
    let cleanup = if delete_installer {
        let quoted = ps_quote(installer);
        format!("if (Test-Path {quoted}) {{ Remove-Item -LiteralPath {quoted} -Force; Say 'installer removed' }}")
    } else {
        "Say 'keeping the installer'".to_string()
    };
    APPLY_PS1
        .replace("@LOG@", &ps_quote(log_path))
        .replace("@PID@", &pid.to_string())
        .replace("@INSTALLER@", &ps_quote(installer))
        .replace("@ARGS@", &args_ps)
        .replace("@RESTART@", &restart)
        .replace("@CLEANUP@", &cleanup)
}

/// Encode the script as UTF-8 with BOM and CRLF line endings.
///
/// PowerShell 5.1 reads a BOM-less file as ANSI and would mangle a download
/// folder with Chinese characters in its path; legacy `host/update.py` wrote
/// `utf-8-sig` with `newline='\r\n'` for exactly that reason.
fn encode_ps_script(source: &str) -> Vec<u8> {
    let crlf = source.replace('\n', "\r\n");
    let mut bytes = Vec::with_capacity(crlf.len() + 3);
    bytes.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
    bytes.extend_from_slice(crlf.as_bytes());
    bytes
}

/// Write `source` to `script` as UTF-8 BOM + CRLF.
fn write_ps_script(script: &Path, source: &str) -> std::io::Result<()> {
    fs::write(script, encode_ps_script(source))
}

/// Write `apply_update.ps1` into `work_dir` and launch it hidden.
///
/// The script waits for process `pid` to exit (up to 180 s), runs `installer`
/// with `/SILENT /NORESTART` and, when `install_dir` is non-empty,
/// `/DIR=<install_dir>`, then starts `exe` again when it is non-empty, removes
/// the installer and finally deletes itself.  It logs to `apply_update.log`
/// next to the script.  `work_dir` is the folder returned by [`crate::update_dir`]
/// (created when missing).
///
/// The PowerShell process is started with `CREATE_NO_WINDOW`,
/// `CREATE_NEW_PROCESS_GROUP` and, when the surrounding job object allows it,
/// `CREATE_BREAKAWAY_FROM_JOB`; the breakaway flag is retried without on
/// failure.  `cmd /c` is never involved and no console window appears.
///
/// Returns the path of the written `apply_update.ps1`, or a human-readable
/// Chinese error when PowerShell is unavailable, the script cannot be written or
/// the process cannot be started.
pub fn run_installer(
    installer: &Path,
    exe: &Path,
    pid: u32,
    install_dir: &Path,
    work_dir: &Path,
) -> Result<PathBuf, String> {
    fs::create_dir_all(work_dir)
        .map_err(|e| format!("创建更新目录失败（{}）：{e}", work_dir.display()))?;
    let Some(powershell) = dx_device::powershell::PowerShellRunner::powershell_path() else {
        return Err(NO_POWERSHELL_HINT.to_string());
    };
    let script = work_dir.join("apply_update.ps1");
    let log = work_dir.join("apply_update.log");
    let source = render_ps_script(
        &log.to_string_lossy(),
        pid,
        &installer.to_string_lossy(),
        &install_dir.to_string_lossy(),
        &exe.to_string_lossy(),
        true,
    );
    write_ps_script(&script, &source)
        .map_err(|e| format!("写入更新脚本失败（{}）：{e}", script.display()))?;

    let mut command = Command::new(&powershell);
    command
        .arg("-NoProfile")
        .arg("-NonInteractive")
        .arg("-ExecutionPolicy")
        .arg("Bypass")
        .arg("-WindowStyle")
        .arg("Hidden")
        .arg("-File")
        .arg(&script)
        .current_dir(work_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let base = CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP;
        command.creation_flags(base | CREATE_BREAKAWAY_FROM_JOB);
        if command.spawn().is_err() {
            // Jobs that forbid breakaway reject the flag with access denied;
            // retry without it, exactly like the legacy Python implementation.
            command.creation_flags(base);
            command
                .spawn()
                .map_err(|e| format!("启动更新脚本失败：{e}"))?;
        }
    }
    #[cfg(not(windows))]
    {
        command
            .spawn()
            .map_err(|e| format!("启动更新脚本失败：{e}"))?;
    }
    Ok(script)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    fn temp_dir(tag: &str) -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "dx-update-install-test-{tag}-{}-{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn ps_quote_doubles_single_quotes() {
        assert_eq!(ps_quote("plain"), "'plain'");
        assert_eq!(ps_quote("it's"), "'it''s'");
        assert_eq!(ps_quote("a'b'c"), "'a''b''c'");
        assert_eq!(ps_quote(""), "''");
    }

    #[test]
    fn render_ps_script_quotes_paths_with_spaces_and_apostrophes() {
        let installer = r"C:\Users\O'Brien\My Downloads\DroidExtend-Setup-3.2.0.exe";
        let install_dir = r"C:\Program Files\DroidExtend's App";
        let exe = r"C:\Program Files\DroidExtend's App\DroidExtend.exe";
        let log = r"C:\Users\O'Brien\My Downloads\apply_update.log";
        let script = render_ps_script(log, 4321, installer, install_dir, exe, true);

        assert!(
            script.contains("$ErrorActionPreference = 'Continue'"),
            "{script}"
        );
        assert!(
            script.contains(r"$log = 'C:\Users\O''Brien\My Downloads\apply_update.log'"),
            "{script}"
        );
        assert!(
            script.contains("Get-Process -Id 4321 -ErrorAction SilentlyContinue"),
            "{script}"
        );
        assert!(
            script.contains(
                r#"$p = Start-Process -FilePath 'C:\Users\O''Brien\My Downloads\DroidExtend-Setup-3.2.0.exe' -ArgumentList @('/SILENT', '/NORESTART', '"/DIR=C:\Program Files\DroidExtend''s App"') -Wait -PassThru"#
            ),
            "{script}"
        );
        assert!(
            script.contains(
                r"if (Test-Path 'C:\Program Files\DroidExtend''s App\DroidExtend.exe') { Say 'starting the new build'; Start-Process -FilePath 'C:\Program Files\DroidExtend''s App\DroidExtend.exe' }"
            ),
            "{script}"
        );
        assert!(
            script.contains(
                r"if (Test-Path 'C:\Users\O''Brien\My Downloads\DroidExtend-Setup-3.2.0.exe') { Remove-Item -LiteralPath 'C:\Users\O''Brien\My Downloads\DroidExtend-Setup-3.2.0.exe' -Force; Say 'installer removed' }"
            ),
            "{script}"
        );
        assert!(
            script.contains("$deadline = (Get-Date).AddSeconds(180)"),
            "{script}"
        );
        assert!(script.contains("Start-Sleep -Milliseconds 250"), "{script}");
        assert!(
            script.contains("Remove-Item -LiteralPath $MyInvocation.MyCommand.Path -Force -ErrorAction SilentlyContinue"),
            "{script}"
        );
        for placeholder in [
            "@LOG@",
            "@PID@",
            "@INSTALLER@",
            "@ARGS@",
            "@RESTART@",
            "@CLEANUP@",
        ] {
            assert!(
                !script.contains(placeholder),
                "leftover {placeholder}: {script}"
            );
        }
        assert!(
            script.ends_with("-ErrorAction SilentlyContinue\n"),
            "{script}"
        );
    }

    #[test]
    fn render_ps_script_dev_run_and_keep_installer_variants() {
        let script = render_ps_script(
            r"C:\upd\apply_update.log",
            7,
            r"C:\upd\setup.exe",
            "",
            "",
            false,
        );
        assert!(
            script.contains("Say 'dev run: nothing to restart'"),
            "{script}"
        );
        assert!(script.contains("Say 'keeping the installer'"), "{script}");
        assert!(
            script.contains("-ArgumentList @('/SILENT', '/NORESTART') -Wait"),
            "{script}"
        );
        assert!(!script.contains("/DIR="), "{script}");
        assert!(
            script.contains("Get-Process -Id 7 -ErrorAction SilentlyContinue"),
            "{script}"
        );
        assert!(
            !script.contains("@RESTART@") && !script.contains("@CLEANUP@"),
            "{script}"
        );
        assert!(script.contains("Say 'done'"), "{script}");
    }

    #[test]
    fn render_ps_script_keeps_the_legacy_template_layout() {
        let script = render_ps_script("L", 1, "I", "D", "E", true);
        let lines: Vec<&str> = script.lines().collect();
        assert_eq!(lines[0], "$ErrorActionPreference = 'Continue'");
        assert_eq!(lines[1], "$log = 'L'");
        assert_eq!(lines[2], "function Say($m) {");
        assert_eq!(
            lines[3],
            "    try { Add-Content -LiteralPath $log -Value ((Get-Date).ToString('HH:mm:ss') + '  ' + $m) -Encoding UTF8 } catch { }"
        );
        assert_eq!(lines[4], "}");
        assert_eq!(
            lines[5],
            "Say 'started; waiting for the running app to exit'"
        );
        assert_eq!(lines[6], "$deadline = (Get-Date).AddSeconds(180)");
        assert_eq!(lines[7], "while ($true) {");
        assert_eq!(
            lines[8],
            "    if (-not (Get-Process -Id 1 -ErrorAction SilentlyContinue)) { break }"
        );
        assert_eq!(lines[9], "    if ((Get-Date) -gt $deadline) { Say 'timed out waiting for the app; continuing anyway'; break }");
        assert_eq!(lines[10], "    Start-Sleep -Milliseconds 250");
        assert_eq!(lines[11], "}");
        assert_eq!(lines[12], "Say 'app is gone; running the installer'");
        assert_eq!(lines[13], "try {");
        assert_eq!(lines[14], "    $p = Start-Process -FilePath 'I' -ArgumentList @('/SILENT', '/NORESTART', '/DIR=D') -Wait -PassThru");
        assert_eq!(lines[15], "    Say ('installer exit code ' + $p.ExitCode)");
        assert_eq!(lines[16], "} catch {");
        assert_eq!(
            lines[17],
            "    Say ('could not run the installer: ' + $_.Exception.Message)"
        );
        assert_eq!(lines[18], "}");
        assert_eq!(
            lines[19],
            "if (Test-Path 'E') { Say 'starting the new build'; Start-Process -FilePath 'E' }"
        );
        assert_eq!(
            lines[20],
            "if (Test-Path 'I') { Remove-Item -LiteralPath 'I' -Force; Say 'installer removed' }"
        );
        assert_eq!(lines[21], "Say 'done'");
        assert_eq!(lines[22], "Remove-Item -LiteralPath $MyInvocation.MyCommand.Path -Force -ErrorAction SilentlyContinue");
        assert_eq!(lines.len(), 23);
        assert!(script.ends_with('\n'));
    }

    #[test]
    fn encode_ps_script_writes_bom_and_crlf() {
        let bytes = encode_ps_script("a\nb\n");
        assert_eq!(&bytes[..3], &[0xEF, 0xBB, 0xBF]);
        assert_eq!(&bytes[3..], b"a\r\nb\r\n");
        assert!(!bytes[3..].windows(2).any(|w| w == b"\n\r"));
        let text = String::from_utf8(bytes[3..].to_vec()).unwrap();
        for line in text.split("\r\n") {
            assert!(!line.contains('\n'));
        }
    }

    #[test]
    fn write_ps_script_writes_utf8_bom_with_crlf_and_chinese_paths() {
        let dir = temp_dir("write");
        let script = dir.join("apply_update.ps1");
        let source = render_ps_script(
            r"C:\Users\张三\更新\apply_update.log",
            99,
            r"C:\Users\张三\更新\DroidExtend-Setup-3.2.0.exe",
            r"C:\Program Files\DroidExtend",
            r"C:\Program Files\DroidExtend\DroidExtend.exe",
            true,
        );
        write_ps_script(&script, &source).expect("write script");
        let bytes = fs::read(&script).expect("read script");
        assert_eq!(&bytes[..3], &[0xEF, 0xBB, 0xBF]);
        let text = std::str::from_utf8(&bytes[3..]).expect("utf-8");
        assert!(
            text.contains(r"'C:\Users\张三\更新\apply_update.log'"),
            "{text}"
        );
        assert!(text.contains("\r\n"));
        let without_crlf = text.replace("\r\n", "");
        assert!(!without_crlf.contains('\n'), "bare LF present");
        assert_eq!(text, source.replace('\n', "\r\n"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn run_installer_waits_for_pid_runs_installer_with_args_restarts_and_cleans_up() {
        use std::time::{Duration, Instant};

        let root = std::env::temp_dir().join(format!("dx update apply {}", std::process::id()));
        let work = root.join("work dir");
        let install = root.join("new app");
        fs::create_dir_all(&work).expect("create work dir");
        fs::create_dir_all(&install).expect("create install dir");

        let source = work.join("mock_update.rs");
        fs::write(&source, include_str!("../tests/fixtures/mock_update.rs"))
            .expect("write fixture");
        let installer = root.join("DroidExtend-Setup-mock.exe");
        let compiled = Command::new("rustc")
            .arg("--edition")
            .arg("2021")
            .arg("-O")
            .arg("-o")
            .arg(&installer)
            .arg(&source)
            .output();
        let Ok(output) = compiled else {
            eprintln!("skipping: rustc not available to build the mock installer");
            let _ = fs::remove_dir_all(&root);
            return;
        };
        assert!(
            output.status.success(),
            "rustc failed: {}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let exe = install.join("DroidExtend.exe");
        fs::copy(&installer, &exe).expect("copy mock exe");

        // A short-lived stand-in for the running app: the script must wait until
        // this pid is gone before starting the installer.
        let mut sleeper = Command::new("cmd")
            .args(["/C", "ping", "-n", "3", "127.0.0.1"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn sleeper");
        let app_pid = sleeper.id();

        let script =
            run_installer(&installer, &exe, app_pid, &install, &work).expect("run_installer");
        assert_eq!(script, work.join("apply_update.ps1"));

        let deadline = Instant::now() + Duration::from_secs(40);
        let log_path = work.join("apply_update.log");
        let mut log = String::new();
        while Instant::now() < deadline {
            if let Ok(text) = fs::read_to_string(&log_path) {
                if text.contains("done") {
                    log = text;
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(150));
        }
        let _ = sleeper.wait();
        assert!(
            log.contains("started; waiting for the running app to exit"),
            "{log}"
        );
        assert!(log.contains("app is gone; running the installer"), "{log}");
        assert!(log.contains("installer exit code 0"), "{log}");
        assert!(log.contains("starting the new build"), "{log}");
        assert!(log.contains("installer removed"), "{log}");
        assert!(log.trim_end().ends_with("done"), "{log}");
        assert!(!log.contains("timed out"), "{log}");

        let args =
            fs::read_to_string(work.join("mock-installer-args.txt")).expect("installer args");
        let args: Vec<&str> = args.lines().collect();
        assert_eq!(args[0], "/SILENT");
        assert_eq!(args[1], "/NORESTART");
        assert_eq!(args.len(), 3, "{args:?}");
        assert_eq!(args[2], format!("/DIR={}", install.display()));

        let restart_deadline = Instant::now() + Duration::from_secs(15);
        while !work.join("mock-restart-marker.txt").exists() && Instant::now() < restart_deadline {
            std::thread::sleep(Duration::from_millis(100));
        }
        assert_eq!(
            fs::read_to_string(work.join("mock-restart-marker.txt")).expect("restart marker"),
            "restarted"
        );
        assert!(!installer.exists(), "installer should be removed");
        // "done" is logged just before PowerShell deletes the script itself, so
        // give the script a moment to finish removing its own file.
        let script_deadline = Instant::now() + Duration::from_secs(15);
        while script.exists() && Instant::now() < script_deadline {
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(!script.exists(), "script should delete itself");
        assert!(exe.exists(), "new build must survive cleanup");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn run_installer_reports_unusable_work_dir_without_spawning_powershell() {
        let dir = temp_dir("blocked");
        let blocker = dir.join("not-a-directory");
        fs::write(&blocker, b"x").expect("write blocker file");
        let err = run_installer(
            Path::new(r"C:\upd\DroidExtend-Setup-3.2.0.exe"),
            Path::new(r"C:\Program Files\DroidExtend\DroidExtend.exe"),
            1234,
            Path::new(r"C:\Program Files\DroidExtend"),
            &blocker,
        )
        .expect_err("work_dir that is a file must fail");
        assert!(err.contains("创建更新目录失败"), "{err}");
        let _ = fs::remove_dir_all(&dir);
    }
}
