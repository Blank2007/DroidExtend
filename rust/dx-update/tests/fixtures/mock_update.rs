//! Windowless stand-in used by the `run_installer` integration test.
//!
//! When invoked with `/SILENT` it behaves like the downloaded Setup: it records
//! the arguments it received in `mock-installer-args.txt` in the current
//! directory.  When started without arguments it behaves like the freshly
//! installed app and writes `mock-restart-marker.txt` instead.  The binary uses
//! the Windows GUI subsystem so neither role flashes a console window.

#![windows_subsystem = "windows"]

use std::env;
use std::fs;

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let cwd = env::current_dir().unwrap_or_default();
    if args.iter().any(|arg| arg == "/SILENT") {
        let _ = fs::write(cwd.join("mock-installer-args.txt"), args.join("\n"));
        if cwd.join("fail-installer.flag").exists() {
            // Behave like a half-applied, failed install: clobber the installed
            // UI exe, drop the Engine exe and exit with a non-zero code.
            if let Some(dir) = args.iter().find_map(|arg| arg.strip_prefix("/DIR=")) {
                let install = std::path::Path::new(dir);
                let _ = fs::write(install.join("DroidExtend.exe"), b"broken");
                let _ = fs::remove_file(install.join("DroidExtend.Engine.exe"));
            }
            std::process::exit(3);
        }
    } else {
        let _ = fs::write(cwd.join("mock-restart-marker.txt"), "restarted");
    }
}
