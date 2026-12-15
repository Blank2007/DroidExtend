//! Minimal stage 1 binary for the DroidExtend host rewrite.
//!
//! Running dx-app executes the stage 1 startup demonstration implemented in
//! dx_app::cli: resolve paths, migrate legacy data, load schema v1 settings,
//! optionally save, and write a startup log. The full startup order, tray/GUI
//! composition and --fix-display mode arrive in later stages; see the audit
//! report (docs/, section 9.1).

use std::env;
use std::io::Write as _;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let run = dx_app::cli::run(&args);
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
