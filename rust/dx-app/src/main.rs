//! Binary entry point for the DroidExtend host CLI (`dx-app`).
//!
//! `main` collects the OS arguments as `OsString` (so non-UTF-8 paths survive
//! `--root` and the other path options), calls `dx_app::cli::run_os`, writes
//! the returned stdout and stderr buffers to the real streams, and returns the
//! reported exit code unchanged.
//!
//! Release builds use the Windows GUI subsystem so launching the GUI never
//! opens a console window; console-bound invocations attach to the parent
//! console and fall back to CONOUT$/CONERR$ when the standard handles are not
//! connected. Debug builds keep the console subsystem for developer ergonomics.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::env;
use std::ffi::OsString;
use std::io::Write as _;
use std::process::ExitCode;

fn write_stream(data: &[u8], is_err: bool) {
    if data.is_empty() {
        return;
    }
    let ok = if is_err {
        let mut stderr = std::io::stderr().lock();
        stderr.write_all(data).is_ok() && stderr.flush().is_ok()
    } else {
        let mut stdout = std::io::stdout().lock();
        stdout.write_all(data).is_ok() && stdout.flush().is_ok()
    };
    #[cfg(all(windows, not(debug_assertions)))]
    {
        if !ok {
            let _ = dx_app::win::write_console(data, is_err);
        }
    }
    #[cfg(not(all(windows, not(debug_assertions))))]
    let _ = ok;
}

fn main() -> ExitCode {
    #[cfg(all(windows, not(debug_assertions)))]
    let _ = dx_app::win::attach_parent_console();
    let args: Vec<OsString> = env::args_os().skip(1).collect();
    let run = dx_app::cli::run_os(&args);
    write_stream(run.stdout.as_bytes(), false);
    write_stream(run.stderr.as_bytes(), true);
    ExitCode::from(run.code)
}

#[cfg(test)]
mod tests {
    #[test]
    fn write_stream_accepts_empty() {
        super::write_stream(b"", false);
        super::write_stream(b"", true);
    }
}
