//! Binary entry point for the DroidExtend host CLI (`dx-app`).
//!
//! `main` collects the OS arguments as `OsString` (so non-UTF-8 paths survive
//! `--root` and the other path options), calls `dx_app::cli::run_os`, writes
//! the returned stdout and stderr buffers to the real streams, and returns the
//! reported exit code unchanged.
//!
//! `run_os` handles the top-level `--fix-display` shortcut first and then
//! dispatches the `device`, `proto`, `session`, `media` and `display`
//! subcommands (including `help ...` for each of them) to their own CLIs.
//! Everything else
//! goes through the stage 1 startup path: path resolution, legacy migrations,
//! settings loading with corrupt-file quarantine, optional saving and the
//! startup log. The `display` CLI covers the virtual display commands:
//! `status`, `scan`, `extend`, `mirror`, `retarget`, `attach`, `detach`,
//! `stop`, `topology`, `release`, `vdd`, `xml`, `self-heal`, `power-off` and
//! `fix-display`.

use std::env;
use std::ffi::OsString;
use std::io::Write as _;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<OsString> = env::args_os().skip(1).collect();
    let run = dx_app::cli::run_os(&args);
    if !run.stdout.is_empty() {
        let mut stdout = std::io::stdout().lock();
        let _ = stdout.write_all(run.stdout.as_bytes());
        let _ = stdout.flush();
    }
    if !run.stderr.is_empty() {
        let mut stderr = std::io::stderr().lock();
        let _ = stderr.write_all(run.stderr.as_bytes());
        let _ = stderr.flush();
    }
    ExitCode::from(run.code)
}
