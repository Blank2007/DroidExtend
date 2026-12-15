//! Cancellation token, adb command description and the transport abstraction.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use dx_core::{DxError, Result};

/// Cooperative cancellation flag shared between callers and running adb work.
///
/// Clones share the same flag; calling [`CancelToken::cancel`] on one clone is
/// observed by every other clone.
#[derive(Clone, Debug, Default)]
pub struct CancelToken {
    inner: Arc<AtomicBool>,
}

impl CancelToken {
    /// Create a fresh, not-yet-cancelled token.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Request cancellation.
    pub fn cancel(&self) {
        self.inner.store(true, Ordering::SeqCst);
    }

    /// Returns `true` once [`CancelToken::cancel`] has been called.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.inner.load(Ordering::SeqCst)
    }
}

/// Result of running one adb command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdbOutput {
    /// Process exit code; `None` when no numeric exit code could be obtained
    /// (for example when the process was terminated without one).
    pub code: Option<i32>,
    /// Combined stdout and stderr, decoded as lossy UTF-8.
    pub text: String,
}

/// Fully resolved adb invocation handed to an [`AdbTransport`].
#[derive(Debug, Clone)]
pub struct AdbCommand {
    /// Executable to launch.
    pub program: PathBuf,
    /// Arguments passed verbatim to the executable, never through a shell.
    pub args: Vec<OsString>,
    /// Deadline for the command.
    pub timeout: Duration,
    /// Writable directory used for `TMP`/`TEMP` and the output capture file.
    pub temp_dir: Option<PathBuf>,
}

/// Execution backend for adb commands.
pub trait AdbTransport: Send + Sync {
    /// Run `cmd` and return its combined output.
    ///
    /// A non-zero exit code is success at the transport level and is reported
    /// in [`AdbOutput::code`]. Launch/I/O failures, timeouts and cancellation
    /// are reported as errors.
    fn run(&self, cmd: &AdbCommand, cancel: &CancelToken) -> Result<AdbOutput>;
}

/// Canned reply of [`FakeTransport`].
#[derive(Debug, Clone)]
pub enum FakeReply {
    /// Return a normal exit code and output.
    Output {
        /// Exit code to report.
        code: Option<i32>,
        /// Combined output text to report.
        text: String,
    },
    /// Return [`DxError::Cancelled`].
    Cancelled,
    /// Return a timeout error using the command's timeout.
    Timeout,
    /// Return an I/O error with the given context message.
    Io(String),
    /// Return an adb error with the given message.
    Adb(String),
}

#[derive(Debug, Default)]
struct FakeState {
    replies: VecDeque<FakeReply>,
    calls: Vec<AdbCommand>,
}

/// Scripted, thread-safe [`AdbTransport`] for tests.
///
/// Each call to [`AdbTransport::run`] records the command and consumes the next
/// queued reply. When the queue is empty the call succeeds with exit code `0`
/// and empty output. A token that is already cancelled returns
/// [`DxError::Cancelled`] without consuming a reply.
#[derive(Debug, Clone)]
pub struct FakeTransport {
    inner: Arc<Mutex<FakeState>>,
}

impl FakeTransport {
    /// Create a transport that replies with `replies` in order.
    #[must_use]
    pub fn new(replies: Vec<FakeReply>) -> Self {
        Self {
            inner: Arc::new(Mutex::new(FakeState {
                replies: VecDeque::from(replies),
                calls: Vec::new(),
            })),
        }
    }

    /// Queue one more reply at the end.
    pub fn push(&self, reply: FakeReply) {
        self.lock_state().replies.push_back(reply);
    }

    /// Queue a normal output reply.
    pub fn push_output(&self, code: Option<i32>, text: impl Into<String>) {
        self.push(FakeReply::Output {
            code,
            text: text.into(),
        });
    }

    /// Every command recorded so far, in call order.
    #[must_use]
    pub fn calls(&self) -> Vec<AdbCommand> {
        self.lock_state().calls.clone()
    }

    /// Arguments of every recorded command (lossy strings, program excluded).
    #[must_use]
    pub fn call_args(&self) -> Vec<Vec<String>> {
        self.lock_state()
            .calls
            .iter()
            .map(|call| {
                call.args
                    .iter()
                    .map(|arg| arg.to_string_lossy().into_owned())
                    .collect()
            })
            .collect()
    }

    /// Number of replies still queued.
    #[must_use]
    pub fn remaining(&self) -> usize {
        self.lock_state().replies.len()
    }

    fn lock_state(&self) -> MutexGuard<'_, FakeState> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl AdbTransport for FakeTransport {
    fn run(&self, cmd: &AdbCommand, cancel: &CancelToken) -> Result<AdbOutput> {
        let cancelled_before = cancel.is_cancelled();
        let reply = {
            let mut state = self.lock_state();
            state.calls.push(cmd.clone());
            if cancelled_before {
                None
            } else {
                state.replies.pop_front()
            }
        };
        if cancelled_before {
            return Err(DxError::cancelled());
        }
        match reply {
            None => Ok(AdbOutput {
                code: Some(0),
                text: String::new(),
            }),
            Some(FakeReply::Output { code, text }) => Ok(AdbOutput { code, text }),
            Some(FakeReply::Cancelled) => Err(DxError::cancelled()),
            Some(FakeReply::Timeout) => {
                Err(DxError::timeout("adb", cmd.timeout.as_millis() as u64))
            }
            Some(FakeReply::Io(message)) => Err(DxError::io(
                message,
                std::io::Error::other("injected fake transport I/O failure"),
            )),
            Some(FakeReply::Adb(message)) => Err(DxError::adb(None, message)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(timeout: Duration) -> AdbCommand {
        AdbCommand {
            program: PathBuf::from("adb.exe"),
            args: vec![OsString::from("version")],
            timeout,
            temp_dir: None,
        }
    }

    #[test]
    fn cancel_token_is_shared_between_clones() {
        let token = CancelToken::new();
        let clone = token.clone();
        assert!(!token.is_cancelled());
        assert!(!clone.is_cancelled());
        clone.cancel();
        assert!(token.is_cancelled());
        assert!(clone.is_cancelled());
        assert!(!CancelToken::default().is_cancelled());
    }

    #[test]
    fn fake_transport_records_calls_and_plays_replies_in_order() {
        let fake = FakeTransport::new(vec![
            FakeReply::Output {
                code: Some(1),
                text: "first".into(),
            },
            FakeReply::Output {
                code: None,
                text: "second".into(),
            },
        ]);
        let token = CancelToken::new();
        let first = fake
            .run(&command(Duration::from_secs(5)), &token)
            .expect("first");
        assert_eq!(
            first,
            AdbOutput {
                code: Some(1),
                text: "first".into()
            }
        );
        assert_eq!(fake.remaining(), 1);
        fake.push_output(Some(0), "third");
        assert_eq!(fake.remaining(), 2);
        let second = fake
            .run(&command(Duration::from_secs(5)), &token)
            .expect("second");
        assert_eq!(second.code, None);
        assert_eq!(second.text, "second");
        let third = fake
            .run(&command(Duration::from_secs(5)), &token)
            .expect("third");
        assert_eq!(third.code, Some(0));
        assert_eq!(third.text, "third");
        assert_eq!(fake.remaining(), 0);
        assert_eq!(fake.calls().len(), 3);
        assert_eq!(fake.call_args(), vec![vec!["version".to_string()]; 3]);
        let first_call = &fake.calls()[0];
        assert_eq!(first_call.program, PathBuf::from("adb.exe"));
        assert_eq!(first_call.timeout, Duration::from_secs(5));
    }

    #[test]
    fn fake_transport_maps_error_replies() {
        let fake = FakeTransport::new(vec![
            FakeReply::Cancelled,
            FakeReply::Timeout,
            FakeReply::Io("spawn failed".into()),
            FakeReply::Adb("device offline".into()),
        ]);
        let token = CancelToken::new();
        let cmd = command(Duration::from_millis(250));
        assert!(matches!(
            fake.run(&cmd, &token).expect_err("cancelled"),
            DxError::Cancelled
        ));
        assert!(matches!(
            fake.run(&cmd, &token).expect_err("timeout"),
            DxError::Timeout {
                what: "adb",
                ms: 250
            }
        ));
        let io_err = fake.run(&cmd, &token).expect_err("io");
        assert!(matches!(&io_err, DxError::Io { context, .. } if context == "spawn failed"));
        let adb_err = fake.run(&cmd, &token).expect_err("adb");
        assert!(matches!(&adb_err, DxError::Adb { code: None, msg } if msg == "device offline"));
    }

    #[test]
    fn pre_cancelled_token_does_not_consume_a_reply() {
        let fake = FakeTransport::new(vec![FakeReply::Output {
            code: Some(0),
            text: "ok".into(),
        }]);
        let token = CancelToken::new();
        token.cancel();
        let err = fake
            .run(&command(Duration::from_secs(5)), &token)
            .expect_err("cancelled");
        assert!(matches!(err, DxError::Cancelled));
        assert_eq!(fake.remaining(), 1);
        assert_eq!(fake.call_args(), vec![vec!["version".to_string()]]);
    }

    #[test]
    fn exhausted_queue_returns_empty_success() {
        let fake = FakeTransport::new(Vec::new());
        let token = CancelToken::new();
        let out = fake
            .run(&command(Duration::from_secs(5)), &token)
            .expect("empty queue");
        assert_eq!(
            out,
            AdbOutput {
                code: Some(0),
                text: String::new()
            }
        );
        assert_eq!(fake.remaining(), 0);
    }
}
