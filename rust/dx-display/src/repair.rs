//! Letting go of the virtual screen: on shutdown, on start-up, and on demand.
//!
//! Port of `host/webui/repair.py`. The one state this program can leave behind
//! is the one issue #6 describes: the machine was switched off without quitting
//! first, so the virtual screen stayed attached to the desktop and the driver
//! stayed enabled. Windows remembers that topology, puts the screen back at the
//! same place the next time the driver starts, and the computer comes up in
//! "extend" mode onto a screen nothing is streaming to.
//!
//! Getting out of it is the same two steps wherever it happens -- disconnect
//! the screen from the desktop, then disable the device node so it is not
//! started at the next boot -- so they live here once:
//!
//! * [`release_display`] -- the steps themselves: used by the shutdown hook, by
//!   the start-up clean-up, and by the repair shortcut;
//! * [`fix_display`] -- the repair shortcut: the same, reported in a message box.
//!
//! The fixed `ROOT\\DISPLAY\\0001` instance id of the Python version is gone:
//! the device node is resolved through the shared ownership predicates in
//! [`crate::ownership`] and enabled/disabled through [`Vdd::set_enabled_fast`].

use std::time::Duration;

use crate::ownership;
use crate::types::{FixDisplayResult, ReleaseResult};
use crate::vdd::Vdd;
use crate::win32;

/// Window title used to detect a copy of DroidExtend that is already running.
pub const FIX_TITLE: &str = "DroidExtend";

/// Caption of the message boxes shown by the repair shortcut.
pub const FIX_CAPTION: &str = "DroidExtend —— 屏幕修复";

/// Message shown when another copy of DroidExtend is still running.
pub const FIX_RUNNING_MESSAGE: &str =
    "DroidExtend 正在运行，先把它完全退出（托盘图标右键 → 完全退出），再运行一次这个修复。";

/// Closing paragraph appended when every release step succeeded.
pub const FIX_OK_MESSAGE: &str =
    "现在桌面应该已经回到一块屏。如果画面还停在「扩展」模式，按 Win+P，选「仅电脑屏幕」。\n\n\
下次点「开始投屏」会自动重新启用虚拟显示器。";

/// Closing paragraph appended when at least one release step failed.
pub const FIX_FAIL_MESSAGE: &str =
    "没能全部做完（见上面几行）。也可以直接去设备管理器，把「显示适配器」里的 Virtual Display Driver 右键禁用；那等于同样的事。";

/// How long to wait for the virtual screen to disappear after disabling the node
/// on the normal path (full repair and start-up clean-up).
const FULL_DISABLE_WAIT: Duration = Duration::from_secs(20);

/// How long to wait for the virtual screen to disappear after disabling the node
/// on the shutdown fast path (ADR-006 two-second budget).
const FAST_DISABLE_WAIT: Duration = Duration::from_secs(2);

/// Log line emitted before a full repair starts running.
const FIX_START_LOG: &str = "开始修复屏幕（摘掉残留的虚拟屏并禁用设备节点）。";

/// The message shown when another copy is already running.
pub fn fix_running_message() -> &'static str {
    FIX_RUNNING_MESSAGE
}

/// Build the message-box body of the repair shortcut from a release result.
///
/// Notes are dropped when empty, a blank line separates them from the closing
/// paragraph, and the paragraph depends on [`ReleaseResult::ok`].
pub fn fix_body(release: &ReleaseResult) -> String {
    let notes: Vec<&str> = release
        .notes
        .iter()
        .map(String::as_str)
        .filter(|note| !note.is_empty())
        .collect();
    let closing = if release.ok {
        FIX_OK_MESSAGE
    } else {
        FIX_FAIL_MESSAGE
    };
    if notes.is_empty() {
        closing.to_string()
    } else {
        format!("{}\n\n{}", notes.join("\n"), closing)
    }
}

/// True when `DX_NO_BOX` is set to a non-empty value.
fn box_suppressed() -> bool {
    match std::env::var_os("DX_NO_BOX") {
        Some(value) => !value.is_empty(),
        None => false,
    }
}

/// Disconnect our virtual screens from the desktop and optionally disable the
/// virtual display device node.
///
/// Mirrors `repair.py:release_display`. Every line that goes to `log` is also
/// returned in [`ReleaseResult::notes`], in the same order. Nothing in here
/// returns an error: a failed step flips `ok` and adds an explanation.
pub fn release_display(
    vdd: &Vdd,
    disable_node: bool,
    fast: bool,
    log: &mut dyn FnMut(&str),
) -> ReleaseResult {
    let mut notes: Vec<String> = Vec::new();
    let mut detached: Vec<String> = Vec::new();
    let mut ok = true;
    let mut node_disabled = false;

    let mut say = |msg: &str| {
        notes.push(msg.to_string());
        log(msg);
    };

    win32::set_dpi_aware();
    let adapters = win32::enum_adapters();
    let live = win32::live_monitors();

    let left: Vec<String> = ownership::active_our_monitors(&adapters, &live)
        .into_iter()
        .map(|monitor| monitor.name)
        .filter(|name| !name.is_empty())
        .collect();
    if !left.is_empty() {
        say(&format!(
            "桌面上挂着 {} 块虚拟屏：{}",
            left.len(),
            left.join("、")
        ));
    }

    let targets = ownership::orphan_detach_targets(&adapters, &live);
    for target in &targets {
        match win32::ccd_detach(&target.name) {
            Ok(true) => {
                detached.push(target.name.clone());
                say(&format!("已关闭残留的虚拟屏 {}", target.name));
            }
            Ok(false) => {}
            Err(err) => {
                ok = false;
                say(&format!("把虚拟屏从桌面上摘下来失败：{err}"));
            }
        }
    }
    if !left.is_empty() && detached.is_empty() {
        // Never take away the last screen: a desktop with no display at all is
        // worse than one nobody is streaming to.
        say("桌面上只剩虚拟屏，没有动它（摘掉就没有显示器了）。");
    }

    if disable_node {
        let should_disable = fast || ownership::find_our_adapter(&adapters).is_some();
        if should_disable {
            let wait = if fast {
                FAST_DISABLE_WAIT
            } else {
                FULL_DISABLE_WAIT
            };
            let op = vdd.set_enabled_fast(false, wait, &mut say);
            if op.ok {
                node_disabled = true;
                say("虚拟显示器的设备节点已禁用，下次开机不会被启动。");
            } else {
                ok = false;
                let detail = if !op.message.trim().is_empty() {
                    op.message.trim().to_string()
                } else if let Some(code) = op.code {
                    code.to_string()
                } else {
                    "?".to_string()
                };
                say(&format!("禁用虚拟显示器的设备节点失败：{detail}"));
            }
        }
    }

    ReleaseResult {
        ok,
        notes,
        detached,
        node_disabled,
    }
}

/// Repair shortcut: put the desktop back to one screen and say what happened.
///
/// Mirrors `repair.py:fix_display`. When a copy of DroidExtend is still open the
/// running window is brought to the foreground and nothing is touched. Otherwise
/// [`release_display`] runs in full mode and the outcome is shown in a message
/// box (unless `no_box` is set or `DX_NO_BOX` is set to a non-empty value).
pub fn fix_display(vdd: &Vdd, no_box: bool, log: &mut dyn FnMut(&str)) -> FixDisplayResult {
    if let Some(hwnd) = win32::find_window(FIX_TITLE) {
        win32::show_and_foreground(hwnd);
        log(FIX_RUNNING_MESSAGE);
        if !no_box && !box_suppressed() {
            win32::message_box(FIX_RUNNING_MESSAGE, FIX_CAPTION, true);
        }
        return FixDisplayResult {
            code: 1,
            running: true,
            release: ReleaseResult::default(),
            message: FIX_RUNNING_MESSAGE.to_string(),
        };
    }

    log(FIX_START_LOG);
    let release = release_display(vdd, true, false, log);
    let body = fix_body(&release);
    if !no_box && !box_suppressed() {
        win32::message_box(&body, FIX_CAPTION, !release.ok);
    }
    FixDisplayResult {
        code: if release.ok { 0 } else { 1 },
        running: false,
        release,
        message: body,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constants_match_the_python_shortcut() {
        assert_eq!(FIX_TITLE, "DroidExtend");
        assert_eq!(FIX_CAPTION, "DroidExtend —— 屏幕修复");
        assert_eq!(fix_running_message(), FIX_RUNNING_MESSAGE);
        assert_eq!(
            FIX_RUNNING_MESSAGE,
            "DroidExtend 正在运行，先把它完全退出（托盘图标右键 → 完全退出），再运行一次这个修复。"
        );
    }

    #[test]
    fn fix_body_uses_only_the_closing_paragraph_without_notes() {
        let ok = ReleaseResult {
            ok: true,
            ..ReleaseResult::default()
        };
        assert_eq!(fix_body(&ok), FIX_OK_MESSAGE);
        assert_eq!(
            fix_body(&ok),
            "现在桌面应该已经回到一块屏。如果画面还停在「扩展」模式，按 Win+P，选「仅电脑屏幕」。\n\n下次点「开始投屏」会自动重新启用虚拟显示器。"
        );

        let failed = ReleaseResult::default();
        assert_eq!(fix_body(&failed), FIX_FAIL_MESSAGE);
        assert_eq!(
            fix_body(&failed),
            "没能全部做完（见上面几行）。也可以直接去设备管理器，把「显示适配器」里的 Virtual Display Driver 右键禁用；那等于同样的事。"
        );
    }

    #[test]
    fn fix_body_separates_notes_with_a_blank_line() {
        let release = ReleaseResult {
            ok: true,
            notes: vec![
                "桌面上挂着 1 块虚拟屏：DISPLAY1".to_string(),
                String::new(),
                "已关闭残留的虚拟屏 DISPLAY1".to_string(),
            ],
            ..ReleaseResult::default()
        };
        assert_eq!(
            fix_body(&release),
            format!(
                "桌面上挂着 1 块虚拟屏：DISPLAY1\n已关闭残留的虚拟屏 DISPLAY1\n\n{}",
                FIX_OK_MESSAGE
            )
        );
    }

    #[test]
    fn fix_body_failure_lists_notes_then_failure_paragraph() {
        let release = ReleaseResult {
            ok: false,
            notes: vec!["把虚拟屏从桌面上摘下来失败：boom".to_string()],
            ..ReleaseResult::default()
        };
        assert_eq!(
            fix_body(&release),
            format!("把虚拟屏从桌面上摘下来失败：boom\n\n{}", FIX_FAIL_MESSAGE)
        );
    }

    #[test]
    fn wait_budgets_follow_the_full_and_fast_modes() {
        assert_eq!(FULL_DISABLE_WAIT, Duration::from_secs(20));
        assert_eq!(FAST_DISABLE_WAIT, Duration::from_secs(2));
    }
}
