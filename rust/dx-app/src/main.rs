//! Binary entry point for the DroidExtend host rewrite (stage 2: device-management).
//!
//! Plain invocations run the stage 1 startup demonstration implemented in
//! dx_app::cli (resolve paths, migrate legacy data, load schema v1 settings,
//! optionally save, write a startup log); `dx-app device ...` and
//! `dx-app help device` are dispatched to the stage 2 device CLI. OS arguments
//! are kept as OsString so non-UTF-8 paths survive `--root`. The full startup
//! order, tray/GUI composition and --fix-display mode arrive in later stages.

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
