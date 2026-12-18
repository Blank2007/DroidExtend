//! Close / exit state machine.
//!
//! Pure logic shared by the window close button, the tray menu, `win("close")`
//! and the `quit` act. The machine is idempotent: repeated close requests while
//! an ask dialog is open never stack another dialog, and an ask that times out
//! falls back to hiding to the tray instead of hanging the application.

/// Default timeout for the in-page close ask dialog (milliseconds).
pub const DEFAULT_ASK_TIMEOUT_MS: u64 = 15_000;

/// What the X button (or `win("close")`) should do, from settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CloseAction {
    /// Quit the application immediately.
    Quit,
    /// Hide the window to the tray.
    Tray,
    /// Ask the page (see [`CloseMachine`]).
    #[default]
    Ask,
}

impl CloseAction {
    /// Parses `settings.close_action`; unknown strings fall back to `Ask`.
    #[must_use]
    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "quit" => Self::Quit,
            "tray" => Self::Tray,
            _ => Self::Ask,
        }
    }

    /// Canonical settings string.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Quit => "quit",
            Self::Tray => "tray",
            Self::Ask => "ask",
        }
    }
}

/// Current state of the close flow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CloseState {
    /// Nothing pending.
    #[default]
    Idle,
    /// The page is showing the ask dialog since the given monotonic time.
    Asking {
        /// Monotonic timestamp (ms) when the dialog was requested.
        since_ms: u64,
    },
    /// The shutdown sequence has been started and must not run twice.
    Quitting,
    /// Shutdown finished; the event loop is exiting.
    Done,
}

/// What the shell should do after feeding an event to the machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseDecision {
    /// Hide the window, run `HostBackend::shutdown`, then exit the loop.
    RunShutdown,
    /// Hide the window to the tray and stay alive.
    HideToTray,
    /// Ask the page (`window.askClose()`); the timeout is armed.
    Ask,
    /// Nothing to do (already asking, already quitting, or timeout not reached).
    Ignore,
}

/// Close/exit state machine.
#[derive(Debug, Clone)]
pub struct CloseMachine {
    state: CloseState,
    timeout_ms: u64,
}

impl CloseMachine {
    /// Creates a machine in the `Idle` state with the given ask timeout.
    #[must_use]
    pub fn new(timeout_ms: u64) -> Self {
        Self {
            state: CloseState::Idle,
            timeout_ms,
        }
    }

    /// Current state.
    #[must_use]
    pub fn state(&self) -> CloseState {
        self.state
    }

    /// Configured ask timeout in milliseconds.
    #[must_use]
    pub fn timeout_ms(&self) -> u64 {
        self.timeout_ms
    }

    /// Deadline (ms) of the pending ask dialog, if any.
    #[must_use]
    pub fn deadline_ms(&self) -> Option<u64> {
        match self.state {
            CloseState::Asking { since_ms } => Some(since_ms.saturating_add(self.timeout_ms)),
            _ => None,
        }
    }

    /// Handles a close request (X button or `win("close")`).
    pub fn on_close_request(&mut self, now_ms: u64, action: CloseAction) -> CloseDecision {
        match self.state {
            CloseState::Quitting | CloseState::Done => CloseDecision::Ignore,
            CloseState::Asking { since_ms } => {
                if now_ms >= since_ms.saturating_add(self.timeout_ms) {
                    // The dialog timed out before the watchdog noticed: tray fallback.
                    self.state = CloseState::Idle;
                    CloseDecision::HideToTray
                } else {
                    // Already asking: never stack a second dialog.
                    CloseDecision::Ignore
                }
            }
            CloseState::Idle => match action {
                CloseAction::Quit => {
                    self.state = CloseState::Quitting;
                    CloseDecision::RunShutdown
                }
                CloseAction::Tray => CloseDecision::HideToTray,
                CloseAction::Ask => {
                    self.state = CloseState::Asking { since_ms: now_ms };
                    CloseDecision::Ask
                }
            },
        }
    }

    /// Handles the ask timeout watchdog.
    pub fn on_ask_timeout(&mut self, now_ms: u64) -> CloseDecision {
        match self.state {
            CloseState::Asking { since_ms }
                if now_ms >= since_ms.saturating_add(self.timeout_ms) =>
            {
                self.state = CloseState::Idle;
                CloseDecision::HideToTray
            }
            _ => CloseDecision::Ignore,
        }
    }

    /// The page chose "quit" (or the `quit` act / tray menu "exit" fired).
    pub fn on_quit_chosen(&mut self) -> CloseDecision {
        match self.state {
            CloseState::Idle | CloseState::Asking { .. } => {
                self.state = CloseState::Quitting;
                CloseDecision::RunShutdown
            }
            CloseState::Quitting | CloseState::Done => CloseDecision::Ignore,
        }
    }

    /// The page chose "hide to tray" (or the dialog was dismissed).
    pub fn on_tray_chosen(&mut self) -> CloseDecision {
        match self.state {
            CloseState::Asking { .. } => {
                self.state = CloseState::Idle;
                CloseDecision::HideToTray
            }
            CloseState::Idle => CloseDecision::HideToTray,
            CloseState::Quitting | CloseState::Done => CloseDecision::Ignore,
        }
    }

    /// The user cancelled the ask dialog (only the card was closed).
    /// Returns to `Idle` only while asking, so a late cancel cannot undo a
    /// quit or tray choice that already moved the machine on.
    pub fn on_ask_cancelled(&mut self) {
        if matches!(self.state, CloseState::Asking { .. }) {
            self.state = CloseState::Idle;
        }
    }

    /// Marks shutdown as finished.
    pub fn finish(&mut self) {
        self.state = CloseState::Done;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quit_action_shuts_down_once() {
        let mut m = CloseMachine::new(DEFAULT_ASK_TIMEOUT_MS);
        assert_eq!(
            m.on_close_request(1_000, CloseAction::Quit),
            CloseDecision::RunShutdown
        );
        assert_eq!(m.state(), CloseState::Quitting);
        assert_eq!(
            m.on_close_request(1_100, CloseAction::Quit),
            CloseDecision::Ignore
        );
        assert_eq!(m.on_quit_chosen(), CloseDecision::Ignore);
    }

    #[test]
    fn tray_action_hides_without_changing_state() {
        let mut m = CloseMachine::new(DEFAULT_ASK_TIMEOUT_MS);
        assert_eq!(
            m.on_close_request(10, CloseAction::Tray),
            CloseDecision::HideToTray
        );
        assert_eq!(m.state(), CloseState::Idle);
        assert_eq!(
            m.on_close_request(20, CloseAction::Tray),
            CloseDecision::HideToTray
        );
    }

    #[test]
    fn ask_is_singleton_and_times_out_to_tray() {
        let mut m = CloseMachine::new(15_000);
        assert_eq!(
            m.on_close_request(1_000, CloseAction::Ask),
            CloseDecision::Ask
        );
        assert_eq!(m.deadline_ms(), Some(16_000));
        assert_eq!(
            m.on_close_request(1_500, CloseAction::Ask),
            CloseDecision::Ignore
        );
        assert_eq!(m.on_ask_timeout(15_999), CloseDecision::Ignore);
        assert_eq!(m.on_ask_timeout(16_000), CloseDecision::HideToTray);
        assert_eq!(m.state(), CloseState::Idle);
    }

    #[test]
    fn ask_then_quit_runs_shutdown() {
        let mut m = CloseMachine::new(15_000);
        assert_eq!(m.on_close_request(0, CloseAction::Ask), CloseDecision::Ask);
        assert_eq!(m.on_quit_chosen(), CloseDecision::RunShutdown);
        assert_eq!(m.state(), CloseState::Quitting);
        m.finish();
        assert_eq!(m.state(), CloseState::Done);
    }

    #[test]
    fn ask_then_tray_returns_to_idle() {
        let mut m = CloseMachine::new(15_000);
        assert_eq!(m.on_close_request(0, CloseAction::Ask), CloseDecision::Ask);
        assert_eq!(m.on_tray_chosen(), CloseDecision::HideToTray);
        assert_eq!(m.state(), CloseState::Idle);
        assert_eq!(m.deadline_ms(), None);
    }

    #[test]
    fn quit_act_works_from_idle() {
        let mut m = CloseMachine::new(15_000);
        assert_eq!(m.on_quit_chosen(), CloseDecision::RunShutdown);
        assert_eq!(m.state(), CloseState::Quitting);
    }

    #[test]
    fn close_request_after_deadline_falls_back_to_tray() {
        let mut m = CloseMachine::new(100);
        assert_eq!(m.on_close_request(0, CloseAction::Ask), CloseDecision::Ask);
        assert_eq!(
            m.on_close_request(100, CloseAction::Ask),
            CloseDecision::HideToTray
        );
        assert_eq!(m.state(), CloseState::Idle);
    }

    #[test]
    fn cancelled_ask_returns_to_idle_and_can_ask_again() {
        let mut m = CloseMachine::new(15_000);
        assert_eq!(m.on_close_request(0, CloseAction::Ask), CloseDecision::Ask);
        m.on_ask_cancelled();
        assert_eq!(m.state(), CloseState::Idle);
        assert_eq!(m.deadline_ms(), None);
        assert_eq!(m.on_ask_timeout(20_000), CloseDecision::Ignore);
        assert_eq!(
            m.on_close_request(21_000, CloseAction::Ask),
            CloseDecision::Ask
        );
        assert_eq!(m.deadline_ms(), Some(36_000));
    }

    #[test]
    fn cancel_does_not_undo_quit_or_tray() {
        let mut m = CloseMachine::new(15_000);
        assert_eq!(m.on_close_request(0, CloseAction::Ask), CloseDecision::Ask);
        assert_eq!(m.on_quit_chosen(), CloseDecision::RunShutdown);
        m.on_ask_cancelled();
        assert_eq!(m.state(), CloseState::Quitting);
        let mut t = CloseMachine::new(15_000);
        assert_eq!(t.on_close_request(0, CloseAction::Ask), CloseDecision::Ask);
        assert_eq!(t.on_tray_chosen(), CloseDecision::HideToTray);
        t.on_ask_cancelled();
        assert_eq!(t.state(), CloseState::Idle);
    }

    #[test]
    fn parses_close_actions() {
        assert_eq!(CloseAction::parse("quit"), CloseAction::Quit);
        assert_eq!(CloseAction::parse("TRAY"), CloseAction::Tray);
        assert_eq!(CloseAction::parse("ask"), CloseAction::Ask);
        assert_eq!(CloseAction::parse("garbage"), CloseAction::Ask);
        assert_eq!(CloseAction::Quit.as_str(), "quit");
        assert_eq!(CloseAction::Tray.as_str(), "tray");
        assert_eq!(CloseAction::Ask.as_str(), "ask");
    }
}
