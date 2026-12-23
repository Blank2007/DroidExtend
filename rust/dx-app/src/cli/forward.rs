//! Transparent forwarding of CLI invocations to the Engine executable.
//!
//! `DroidExtend.exe` keeps every CLI subcommand working by running the
//! same-directory Engine binary with identical arguments, inheriting stdio,
//! waiting for it to exit and passing its exit code through.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::CliRun;

/// Environment variable that overrides the Engine executable location
/// (tests and development builds).
pub const ENV_ENGINE_EXE: &str = "DX_ENGINE_EXE";

/// Engine executable names tried next to the UI executable, in order.
pub const ENGINE_EXE_NAMES: [&str; 2] = ["DroidExtend.Engine.exe", "dx-engine.exe"];

/// Locates the Engine executable: `DX_ENGINE_EXE` when set, else
/// `DroidExtend.Engine.exe` next to this executable, else `dx-engine.exe`
/// next to it.
pub fn find_engine_exe() -> Result<PathBuf, String> {
    if let Some(exe) = std::env::var_os(ENV_ENGINE_EXE) {
        let exe = PathBuf::from(exe);
        if exe.is_file() {
            return Ok(exe);
        }
        return Err(format!(
            "{ENV_ENGINE_EXE} 指向的引擎不存在：{}",
            exe.display()
        ));
    }
    let dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(PathBuf::from))
        .ok_or_else(|| "无法确定当前程序目录".to_string())?;
    for name in ENGINE_EXE_NAMES {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Ok(candidate);
        }
    }
    Err(format!(
        "找不到引擎程序（{} 同目录下应有 DroidExtend.Engine.exe）",
        dir.display()
    ))
}

/// Runs the Engine executable with `args`, inheriting stdio, and waits.
pub fn forward(args: &[OsString]) -> CliRun {
    let exe = match find_engine_exe() {
        Ok(exe) => exe,
        Err(message) => {
            return CliRun {
                code: 1,
                stdout: String::new(),
                stderr: format!("dx-app: {message}\n"),
            };
        }
    };
    forward_to(&exe, args)
}

/// Testable core of [`forward`]: runs `exe` with `args`, waits for it and
/// maps the exit code (non-zero / killed → 1).
pub fn forward_to(exe: &Path, args: &[OsString]) -> CliRun {
    match Command::new(exe).args(args).status() {
        Ok(status) => CliRun {
            code: exit_code_of(status),
            stdout: String::new(),
            stderr: String::new(),
        },
        Err(err) => CliRun {
            code: 1,
            stdout: String::new(),
            stderr: format!("dx-app: 无法运行引擎 {}：{err}\n", exe.display()),
        },
    }
}

fn exit_code_of(status: std::process::ExitStatus) -> u8 {
    status
        .code()
        .and_then(|code| u8::try_from(code).ok())
        .unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_names_cover_installed_and_dev_builds() {
        assert_eq!(ENGINE_EXE_NAMES[0], "DroidExtend.Engine.exe");
        assert_eq!(ENGINE_EXE_NAMES[1], "dx-engine.exe");
    }

    #[cfg(windows)]
    #[test]
    fn missing_exe_maps_to_exit_code_one() {
        let out = forward_to(
            Path::new(r"C:\definitely-not-here\dx-engine-missing.exe"),
            &[OsString::from("--version")],
        );
        assert_eq!(out.code, 1);
        assert!(out.stderr.contains("无法运行引擎"));
    }

    #[cfg(windows)]
    #[test]
    fn exit_code_passes_through() {
        let cmd = Path::new(r"C:\Windows\System32\cmd.exe");
        if !cmd.is_file() {
            return;
        }
        let args: Vec<OsString> = ["/c", "exit", "7"].iter().map(OsString::from).collect();
        let out = forward_to(cmd, &args);
        assert_eq!(out.code, 7);
    }
}
