//! Command-line dispatch of the UI entry (`DroidExtend.exe`).
//!
//! The UI process keeps only two local paths: the GUI launcher ([`gui`]) and
//! the hidden `notify` helper ([`notify`]). `--fix-display` runs the existing
//! elevation gate at the UI entry (automation flags `--json` / `--no-box` stay
//! in the calling process) and then forwards; everything else is forwarded
//! verbatim to the Engine executable ([`forward`]).

pub mod forward;
pub mod gui;
pub mod notify;

use std::ffi::OsString;

/// Result of one CLI invocation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CliRun {
    /// Process exit code.
    pub code: u8,
    /// Text written to stdout.
    pub stdout: String,
    /// Text written to stderr.
    pub stderr: String,
}

/// Classification of one UI-entry invocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Invocation {
    /// Run the GUI locally (tokens after any `gui` subcommand, or the implicit form).
    Gui(Vec<OsString>),
    /// Run the hidden `notify` helper locally (arguments after `notify`).
    Notify(Vec<OsString>),
    /// `--fix-display`: run the UI-entry elevation gate, then forward verbatim.
    FixDisplay(Vec<OsString>),
    /// Everything else: forward verbatim to the Engine executable.
    Forward(Vec<OsString>),
}

/// Classifies full program arguments (without `argv[0]`) for `exe_name`.
///
/// * `notify ...` is always the local hidden helper.
/// * `gui ...` and `help gui ...` are the local GUI launcher.
/// * an empty command line or one that only carries top-level GUI options is
///   the implicit GUI form, but only when the executable is named
///   `DroidExtend.exe` (the installed name); development builds and tests keep
///   the explicit CLI behaviour.
/// * anything containing `--fix-display` runs the UI-entry elevation gate.
/// * everything else is forwarded to the Engine executable.
#[must_use]
pub fn classify_for_exe(exe_name: &str, args: &[OsString]) -> Invocation {
    if args
        .first()
        .map(|arg| arg.to_string_lossy() == "notify")
        .unwrap_or(false)
    {
        return Invocation::Notify(args[1..].to_vec());
    }
    if let Some(tokens) = gui::find_gui_tokens(args) {
        return Invocation::Gui(tokens);
    }
    if let Some(tokens) = gui::implicit_gui_tokens_for_exe(exe_name, args) {
        return Invocation::Gui(tokens);
    }
    if args
        .iter()
        .any(|arg| arg.to_string_lossy() == "--fix-display")
    {
        return Invocation::FixDisplay(args.to_vec());
    }
    Invocation::Forward(args.to_vec())
}

/// Classifies arguments for the current executable name.
#[must_use]
pub fn classify_os(args: &[OsString]) -> Invocation {
    let exe_name = std::env::current_exe()
        .ok()
        .and_then(|exe| {
            exe.file_name()
                .map(|name| name.to_string_lossy().into_owned())
        })
        .unwrap_or_default();
    classify_for_exe(&exe_name, args)
}

/// Runs one invocation for an explicit executable name (`stdout`/`stderr`
/// are returned for the caller to write).
pub fn run_for(exe_name: &str, args: &[OsString]) -> CliRun {
    match classify_for_exe(exe_name, args) {
        Invocation::Notify(rest) => finish_notify(&rest),
        Invocation::Gui(tokens) => gui::run_gui_entry(&tokens, args),
        Invocation::FixDisplay(all) => {
            if let Some(run) = fix_display_gate(&all) {
                return run;
            }
            forward::forward(&all)
        }
        Invocation::Forward(all) => forward::forward(&all),
    }
}

/// Runs the UI entry with OS arguments (the real binary entry point).
pub fn run_os(args: &[OsString]) -> CliRun {
    match classify_os(args) {
        Invocation::Notify(rest) => finish_notify(&rest),
        Invocation::Gui(tokens) => gui::run_gui_entry(&tokens, args),
        Invocation::FixDisplay(all) => {
            if let Some(run) = fix_display_gate(&all) {
                return run;
            }
            forward::forward(&all)
        }
        Invocation::Forward(all) => forward::forward(&all),
    }
}

/// Runs the local hidden `notify` helper with the arguments after `notify`.
fn finish_notify(rest: &[OsString]) -> CliRun {
    let mut with_command = Vec::with_capacity(rest.len() + 1);
    with_command.push(OsString::from("notify"));
    with_command.extend_from_slice(rest);
    notify::dispatch_tokens_os(&with_command).unwrap_or_else(|| CliRun {
        code: 2,
        stdout: String::new(),
        stderr: "dx-app notify: unexpected arguments\n".to_string(),
    })
}

/// String flavour of [`run_for`] for tests (`exe_name` is explicit so the
/// result does not depend on how the test binary happens to be called).
pub fn run_for_strings(exe_name: &str, args: &[String]) -> CliRun {
    let os: Vec<OsString> = args.iter().map(OsString::from).collect();
    run_for(exe_name, &os)
}

/// `--fix-display` gate: elevate at the UI entry unless the caller is
/// automation (`--json` / `--no-box`) or the build is a debug/test build.
fn fix_display_gate(args: &[OsString]) -> Option<CliRun> {
    let scripted = args
        .iter()
        .any(|arg| matches!(arg.to_string_lossy().as_ref(), "--json" | "--no-box"));
    if scripted {
        return None;
    }
    elevate_early(args, "dx-app --fix-display")
}

/// Requests administrator rights once for a release build.
#[cfg(all(windows, not(debug_assertions)))]
fn elevate_early(args: &[OsString], label: &str) -> Option<CliRun> {
    match dx_core::win::ensure_elevated(args) {
        dx_core::win::ElevateResult::AlreadyAdmin | dx_core::win::ElevateResult::Skipped => None,
        dx_core::win::ElevateResult::Relaunched => Some(CliRun {
            code: 0,
            stdout: String::new(),
            stderr: String::new(),
        }),
        dx_core::win::ElevateResult::Cancelled => Some(CliRun {
            code: 1,
            stdout: String::new(),
            stderr: format!("{label}: 未获得管理员授权，程序已退出。\n"),
        }),
        dx_core::win::ElevateResult::Failed(err) => Some(CliRun {
            code: 1,
            stdout: String::new(),
            stderr: format!("{label}: 请求管理员权限失败: {err}\n"),
        }),
    }
}

#[cfg(not(all(windows, not(debug_assertions))))]
fn elevate_early(args: &[OsString], label: &str) -> Option<CliRun> {
    let _ = (args, label);
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(items: &[&str]) -> Vec<OsString> {
        items.iter().map(OsString::from).collect()
    }

    #[test]
    fn explicit_gui_and_help_are_gui() {
        assert_eq!(
            classify_for_exe("dx-app.exe", &os(&["gui", "--stream"])),
            Invocation::Gui(os(&["--stream"]))
        );
        assert_eq!(
            classify_for_exe("DroidExtend.exe", &os(&["help", "gui"])),
            Invocation::Gui(os(&["--help"]))
        );
    }

    #[test]
    fn implicit_gui_only_for_installed_exe_name() {
        assert_eq!(
            classify_for_exe("DroidExtend.exe", &[]),
            Invocation::Gui(Vec::new())
        );
        assert_eq!(
            classify_for_exe("DroidExtend.exe", &os(&["--minimized", "--stream"])),
            Invocation::Gui(os(&["--minimized", "--stream"]))
        );
        assert_eq!(
            classify_for_exe("dx-app.exe", &[]),
            Invocation::Forward(Vec::new())
        );
        assert_eq!(
            classify_for_exe("dx-app.exe", &os(&["--minimized"])),
            Invocation::Forward(os(&["--minimized"]))
        );
    }

    #[test]
    fn notify_is_local_and_takes_priority() {
        assert_eq!(
            classify_for_exe(
                "DroidExtend.exe",
                &os(&["notify", "--title", "T", "--body", "B"])
            ),
            Invocation::Notify(os(&["--title", "T", "--body", "B"]))
        );
    }

    #[test]
    fn fix_display_is_gated_then_forwarded() {
        assert_eq!(
            classify_for_exe("DroidExtend.exe", &os(&["--fix-display", "--json"])),
            Invocation::FixDisplay(os(&["--fix-display", "--json"]))
        );
        assert_eq!(
            classify_for_exe("dx-app.exe", &os(&["--root", "C:\\x", "--fix-display"])),
            Invocation::FixDisplay(os(&["--root", "C:\\x", "--fix-display"]))
        );
    }

    #[test]
    fn business_cli_is_forwarded_verbatim() {
        for args in [
            vec!["device", "list"],
            vec!["proto", "status"],
            vec!["session", "stop"],
            vec!["display", "status"],
            vec!["media", "probe"],
            vec!["input", "probe"],
            vec!["--help"],
            vec!["--version"],
            vec!["--json"],
            vec!["bogus-subcommand"],
        ] {
            assert_eq!(
                classify_for_exe("DroidExtend.exe", &os(&args)),
                Invocation::Forward(os(&args)),
                "args: {args:?}"
            );
        }
    }

    #[test]
    fn gui_options_before_subcommand_are_kept() {
        assert_eq!(
            classify_for_exe(
                "DroidExtend.exe",
                &os(&["--data-dir", "D", "gui", "--minimized"])
            ),
            Invocation::Gui(os(&["--data-dir", "D", "--minimized"]))
        );
    }
}
