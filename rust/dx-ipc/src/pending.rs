//! In-flight request table: request id allocation, bounded registration,
//! response delivery and fail-all on disconnect.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Mutex;
use std::time::Duration;

use dx_engine_protocol::Response;

use crate::error::IpcError;

#[derive(Debug)]
struct PendingEntry {
    sender: Sender<Response>,
}

#[derive(Debug)]
struct PendingState {
    entries: HashMap<u64, PendingEntry>,
    closed: bool,
}

/// One pending request waiting for its response.
#[derive(Debug)]
pub struct PendingWaiter {
    request_id: u64,
    receiver: Receiver<Response>,
}

impl PendingWaiter {
    /// Request id used for correlation.
    #[must_use]
    pub fn request_id(&self) -> u64 {
        self.request_id
    }

    /// Waits for the response up to `timeout`.
    pub fn wait(self, timeout: Duration) -> Result<Response, IpcError> {
        match self.receiver.recv_timeout(timeout) {
            Ok(response) => Ok(response),
            Err(RecvTimeoutError::Timeout) => Err(IpcError::Timeout {
                request_id: self.request_id,
                after_ms: timeout.as_millis().min(u128::from(u64::MAX)) as u64,
            }),
            Err(RecvTimeoutError::Disconnected) => Err(IpcError::Disconnected),
        }
    }
}

/// Bounded table of in-flight requests keyed by `request_id`.
#[derive(Debug)]
pub struct PendingTable {
    state: Mutex<PendingState>,
    next_id: AtomicU64,
    max: usize,
}

impl PendingTable {
    /// Creates a table holding at most `max` pending requests.
    pub fn new(max: usize) -> Self {
        Self {
            state: Mutex::new(PendingState {
                entries: HashMap::new(),
                closed: false,
            }),
            next_id: AtomicU64::new(1),
            max: max.max(1),
        }
    }

    /// Registers a new request and returns its non-zero id plus a waiter.
    ///
    /// Fails with [`IpcError::PendingFull`] when the table is full and with
    /// [`IpcError::Disconnected`] after [`Self::fail_all`] or without a live
    /// connection.
    pub fn register(&self) -> Result<(u64, PendingWaiter), IpcError> {
        let (sender, receiver) = mpsc::channel();
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        if state.closed {
            return Err(IpcError::Disconnected);
        }
        if state.entries.len() >= self.max {
            return Err(IpcError::PendingFull { max: self.max });
        }
        let request_id = loop {
            let id = self.next_id.fetch_add(1, Ordering::Relaxed);
            if id != 0 {
                break id;
            }
        };
        state.entries.insert(request_id, PendingEntry { sender });
        drop(state);
        Ok((
            request_id,
            PendingWaiter {
                request_id,
                receiver,
            },
        ))
    }

    /// Delivers a response to the waiter registered under `request_id`.
    ///
    /// Returns `false` when no pending request matches (late response after a
    /// timeout, duplicate response or unknown id); callers count such
    /// mismatches instead of treating them as a transport failure.
    pub fn complete(&self, request_id: u64, response: Response) -> bool {
        let entry = {
            let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
            state.entries.remove(&request_id)
        };
        match entry {
            Some(entry) => entry.sender.send(response).is_ok(),
            None => false,
        }
    }

    /// Removes a pending request (used after a timeout or send failure).
    pub fn remove(&self, request_id: u64) -> bool {
        self.state
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .entries
            .remove(&request_id)
            .is_some()
    }

    /// Fails every pending request with [`IpcError::Disconnected`], marks the
    /// table closed and refuses further registrations.
    ///
    /// Returns the number of waiters that were failed.
    pub fn fail_all(&self) -> usize {
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        state.closed = true;
        let entries: Vec<PendingEntry> = state.entries.drain().map(|(_, entry)| entry).collect();
        let count = entries.len();
        drop(state);
        // Senders are dropped without a value: waiters observe `Disconnected`.
        for entry in entries {
            drop(entry.sender);
        }
        count
    }

    /// Number of pending requests.
    #[must_use]
    pub fn len(&self) -> usize {
        self.state
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .entries
            .len()
    }

    /// Whether no request is pending.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Configured maximum.
    #[must_use]
    pub fn max(&self) -> usize {
        self.max
    }

    /// Whether the table is closed.
    #[must_use]
    pub fn is_closed(&self) -> bool {
        self.state.lock().unwrap_or_else(|p| p.into_inner()).closed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dx_engine_protocol::{Response, ResponseData};

    #[test]
    fn register_complete_and_unknown_id() {
        let table = PendingTable::new(4);
        let (id, waiter) = table.register().expect("register");
        assert_eq!(id, 1);
        assert_eq!(table.len(), 1);
        assert!(table.complete(id, Response::ok(ResponseData::Done)));
        let response = waiter.wait(Duration::from_millis(50)).expect("response");
        assert!(response.is_ok());
        // Unknown/duplicate id is reported as unmatched, not delivered.
        assert!(!table.complete(id, Response::ok(ResponseData::Done)));
        assert_eq!(table.len(), 0);
    }

    #[test]
    fn full_table_refuses_registration() {
        let table = PendingTable::new(1);
        let (id, _waiter) = table.register().expect("first");
        assert!(matches!(
            table.register(),
            Err(IpcError::PendingFull { max: 1 })
        ));
        assert!(table.remove(id));
        let (_id2, waiter) = table.register().expect("after remove");
        table.fail_all();
        assert!(matches!(
            waiter.wait(Duration::from_millis(50)),
            Err(IpcError::Disconnected)
        ));
    }

    #[test]
    fn waiter_times_out_with_request_id() {
        let table = PendingTable::new(4);
        let (id, waiter) = table.register().expect("register");
        let error = waiter.wait(Duration::from_millis(10)).expect_err("timeout");
        match error {
            IpcError::Timeout {
                request_id,
                after_ms,
            } => {
                assert_eq!(request_id, id);
                assert_eq!(after_ms, 10);
            }
            other => panic!("unexpected error: {other:?}"),
        }
        assert!(table.remove(id));
    }

    #[test]
    fn fail_all_marks_closed_and_rejects_new_requests() {
        let table = PendingTable::new(4);
        let (_id_a, waiter_a) = table.register().expect("a");
        let (_id_b, waiter_b) = table.register().expect("b");
        assert_eq!(table.fail_all(), 2);
        assert!(table.is_closed());
        assert!(table.is_empty());
        assert!(matches!(
            waiter_a.wait(Duration::from_millis(50)),
            Err(IpcError::Disconnected)
        ));
        assert!(matches!(
            waiter_b.wait(Duration::from_millis(50)),
            Err(IpcError::Disconnected)
        ));
        assert!(matches!(table.register(), Err(IpcError::Disconnected)));
        assert_eq!(table.fail_all(), 0);
        assert_eq!(table.max(), 4);
    }
}
