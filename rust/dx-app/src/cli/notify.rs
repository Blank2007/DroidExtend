//! Hidden `notify` subcommand: shows one tray balloon from a short-lived helper
//! process and exits.
//!
//! The GUI host elevates itself at startup, and Windows suppresses tray
//! balloons / toasts for elevated processes. `gui::toast` therefore starts a
//! medium-integrity copy of the executable (`dx-app notify --title T --body B`)
//! which displays the notification through a hidden tray icon (see
//! [`crate::win::spawn_notify_helper`]). The subcommand is dispatched before
//! every other CLI path so it never reads settings, writes logs or elevates.

use std::ffi::OsString;
use std::time::Duration;

use super::CliRun;

/// How long the helper keeps the hidden tray icon alive while the shell shows
/// the balloon.
pub const NOTIFY_HOLD: Duration = Duration::from_secs(10);

/// Usage error text for the hidden subcommand.
fn usage_error(message: &str) -> CliRun {
    CliRun {
        code: 2,
        stdout: String::new(),
        stderr: format!("dx-app notify: {message}\n"),
    }
}

/// Parses the arguments after `notify`: `--title <T> --body <B>`.
pub fn parse_notify_args(args: &[String]) -> Result<(String, String), String> {
    let mut title: Option<String> = None;
    let mut body: Option<String> = None;
    let mut index = 0;
    while index < args.len() {
        let flag = args[index].as_str();
        let value = args.get(index + 1);
        match flag {
            "--title" => {
                let Some(value) = value else {
                    return Err("option --title requires a value".to_string());
                };
                title = Some(value.clone());
            }
            "--body" => {
                let Some(value) = value else {
                    return Err("option --body requires a value".to_string());
                };
                body = Some(value.clone());
            }
            other => return Err(format!("unexpected argument: {other}")),
        }
        index += 2;
    }
    match (title, body) {
        (Some(title), Some(body)) => Ok((title, body)),
        (None, _) => Err("missing option --title".to_string()),
        (_, None) => Err("missing option --body".to_string()),
    }
}

/// Dispatches the hidden `notify` subcommand before every other CLI path.
pub fn dispatch_tokens_os(args: &[OsString]) -> Option<CliRun> {
    if args.first()?.to_string_lossy() != "notify" {
        return None;
    }
    let rest: Vec<String> = args[1..]
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    Some(match parse_notify_args(&rest) {
        Ok((title, body)) => run_notify(&title, &body),
        Err(err) => usage_error(&err),
    })
}

fn run_notify(title: &str, body: &str) -> CliRun {
    #[cfg(windows)]
    {
        if dx_shell::show_transient_balloon(title, body, NOTIFY_HOLD) {
            CliRun {
                code: 0,
                stdout: String::new(),
                stderr: String::new(),
            }
        } else {
            CliRun {
                code: 1,
                stdout: String::new(),
                stderr: "dx-app notify: failed to show balloon\n".to_string(),
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (title, body);
        CliRun {
            code: 1,
            stdout: String::new(),
            stderr: "dx-app notify: requires Windows\n".to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn parses_title_and_body() {
        let parsed = parse_notify_args(&strings(&[
            "--title",
            "DroidExtend",
            "--body",
            "这是一条测试通知。",
        ]));
        assert_eq!(
            parsed,
            Ok(("DroidExtend".to_string(), "这是一条测试通知。".to_string()))
        );
    }

    #[test]
    fn rejects_missing_values_and_unknown_flags() {
        assert!(parse_notify_args(&strings(&["--title"])).is_err());
        assert!(parse_notify_args(&strings(&["--body"])).is_err());
        assert!(parse_notify_args(&strings(&["--title", "t"])).is_err());
        assert!(parse_notify_args(&strings(&["--body", "b"])).is_err());
        assert!(parse_notify_args(&strings(&["--bogus", "x"])).is_err());
    }

    #[test]
    fn dispatch_ignores_other_commands() {
        assert!(dispatch_tokens_os(&[OsString::from("gui")]).is_none());
        assert!(dispatch_tokens_os(&[]).is_none());
    }
}
