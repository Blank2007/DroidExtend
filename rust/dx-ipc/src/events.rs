//! Bounded client-side event queue with per-class overflow policy.
//!
//! The reader thread pushes decoded event envelopes; the UI drains them with
//! [`EventQueue::pop`]. Overflow behaviour follows the protocol's delivery
//! policy:
//!
//! - `MustDeliver` events are never dropped: the producer waits for space
//!   (backpressure) unless a `Droppable` entry can be evicted first.
//! - `Coalesce(key)` events replace the newest queued event of the same class
//!   when the queue is full; otherwise they behave like `MustDeliver`.
//! - `Droppable` events are dropped when the queue is full.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use dx_engine_protocol::{Envelope, Event, EventDelivery};

use crate::error::IpcError;

/// One sequenced event delivered to the UI.
#[derive(Debug, Clone, PartialEq)]
pub struct EventFrame {
    /// Per-connection monotonic sequence number.
    pub seq: u64,
    /// Decoded event payload.
    pub event: Event,
}

/// Result of offering an event to a bounded queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushOutcome {
    /// The event was appended to the queue.
    Enqueued,
    /// An older queued event of the same coalescing class was replaced.
    Coalesced,
    /// The event was dropped because the queue was full and the event is
    /// `Droppable`.
    Dropped,
}

/// Counters describing how a queue handled its events.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EventQueueStats {
    /// Events accepted into the queue (including coalesced replacements).
    pub enqueued: u64,
    /// Events that replaced an older queued event of the same class.
    pub coalesced: u64,
    /// Events dropped (incoming droppable events or evicted droppable events).
    pub dropped: u64,
}

#[derive(Debug)]
struct QueuedEvent {
    envelope: Envelope,
    delivery: EventDelivery,
}

#[derive(Debug)]
struct QueueState {
    queue: VecDeque<QueuedEvent>,
    closed: bool,
    enqueued: u64,
    coalesced: u64,
    dropped: u64,
}

/// Bounded, thread-safe event queue with a condition variable for both
/// "not empty" and "not full" waiting.
#[derive(Debug)]
pub struct EventQueue {
    capacity: usize,
    state: Mutex<QueueState>,
    space: Condvar,
    total_enqueued: AtomicU64,
    total_coalesced: AtomicU64,
    total_dropped: AtomicU64,
}

impl EventQueue {
    /// Creates a queue holding at most `capacity` events (must be at least 1).
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            state: Mutex::new(QueueState {
                queue: VecDeque::with_capacity(capacity.min(1024)),
                closed: false,
                enqueued: 0,
                coalesced: 0,
                dropped: 0,
            }),
            space: Condvar::new(),
            total_enqueued: AtomicU64::new(0),
            total_coalesced: AtomicU64::new(0),
            total_dropped: AtomicU64::new(0),
        }
    }

    /// Offers an event to the queue.
    ///
    /// May block for `MustDeliver` (or unmatched `Coalesce`) events when the
    /// queue is full and no droppable entry can be evicted; the wait ends when
    /// the consumer pops an event or the queue is closed.
    pub fn push(
        &self,
        envelope: Envelope,
        delivery: EventDelivery,
    ) -> Result<PushOutcome, IpcError> {
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        loop {
            if state.closed {
                return Err(IpcError::Disconnected);
            }
            if matches!(delivery, EventDelivery::Droppable) && state.queue.len() >= self.capacity {
                state.dropped += 1;
                self.total_dropped.fetch_add(1, Ordering::Relaxed);
                return Ok(PushOutcome::Dropped);
            }
            if let EventDelivery::Coalesce(key) = delivery {
                if let Some(position) = state
                    .queue
                    .iter()
                    .position(|queued| queued.delivery == EventDelivery::Coalesce(key))
                {
                    state.queue.remove(position);
                    state.queue.push_back(QueuedEvent { envelope, delivery });
                    state.enqueued += 1;
                    state.coalesced += 1;
                    self.total_enqueued.fetch_add(1, Ordering::Relaxed);
                    self.total_coalesced.fetch_add(1, Ordering::Relaxed);
                    self.space.notify_all();
                    return Ok(PushOutcome::Coalesced);
                }
            }
            if state.queue.len() >= self.capacity {
                // Make room by evicting the oldest droppable event, if any.
                if let Some(position) = state
                    .queue
                    .iter()
                    .position(|queued| matches!(queued.delivery, EventDelivery::Droppable))
                {
                    state.queue.remove(position);
                    state.dropped += 1;
                    self.total_dropped.fetch_add(1, Ordering::Relaxed);
                } else {
                    // Backpressure: wait until the consumer frees a slot.
                    state = self.space.wait(state).unwrap_or_else(|p| p.into_inner());
                    continue;
                }
            }
            state.queue.push_back(QueuedEvent { envelope, delivery });
            state.enqueued += 1;
            self.total_enqueued.fetch_add(1, Ordering::Relaxed);
            self.space.notify_all();
            return Ok(PushOutcome::Enqueued);
        }
    }

    /// Pops the oldest event, waiting up to `timeout`.
    ///
    /// - `Ok(Some(envelope))`: an event was available (or arrived in time).
    /// - `Ok(None)`: the timeout elapsed with no event.
    /// - `Err(Disconnected)`: the queue is closed and drained.
    pub fn pop(&self, timeout: Option<Duration>) -> Result<Option<Envelope>, IpcError> {
        let deadline = timeout.and_then(|t| Instant::now().checked_add(t));
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        loop {
            if let Some(queued) = state.queue.pop_front() {
                self.space.notify_all();
                return Ok(Some(queued.envelope));
            }
            if state.closed {
                return Err(IpcError::Disconnected);
            }
            match deadline {
                None => {
                    state = self.space.wait(state).unwrap_or_else(|p| p.into_inner());
                }
                Some(deadline) => {
                    let now = Instant::now();
                    if now >= deadline {
                        return Ok(None);
                    }
                    let (next, _) = self
                        .space
                        .wait_timeout(state, deadline - now)
                        .unwrap_or_else(|p| p.into_inner());
                    state = next;
                }
            }
        }
    }

    /// Pops immediately, never blocking.
    pub fn try_pop(&self) -> Result<Option<Envelope>, IpcError> {
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(queued) = state.queue.pop_front() {
            self.space.notify_all();
            return Ok(Some(queued.envelope));
        }
        if state.closed {
            return Err(IpcError::Disconnected);
        }
        Ok(None)
    }

    /// Closes the queue: waiting producers and consumers wake up and receive
    /// [`IpcError::Disconnected`]; already queued events stay readable.
    pub fn close(&self) {
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        state.closed = true;
        self.space.notify_all();
    }

    /// Number of queued events.
    #[must_use]
    pub fn len(&self) -> usize {
        self.state
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .queue
            .len()
    }

    /// Whether the queue currently holds no events.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Configured capacity.
    #[must_use]
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Whether the queue has been closed.
    #[must_use]
    pub fn is_closed(&self) -> bool {
        self.state.lock().unwrap_or_else(|p| p.into_inner()).closed
    }

    /// Cumulative counters.
    #[must_use]
    pub fn stats(&self) -> EventQueueStats {
        EventQueueStats {
            enqueued: self.total_enqueued.load(Ordering::Relaxed),
            coalesced: self.total_coalesced.load(Ordering::Relaxed),
            dropped: self.total_dropped.load(Ordering::Relaxed),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dx_engine_protocol::{Envelope, Event, MetricsEvent, SessionStats};
    use std::sync::Arc;
    use std::thread;

    fn metrics_event(seq: u64) -> (Envelope, EventDelivery) {
        let event = Event::Metrics(MetricsEvent {
            session: SessionStats {
                fps: seq as f64,
                ..SessionStats::default()
            },
            snapshot_rev: seq,
            timestamp_ms: seq,
        });
        let envelope = Envelope::event(seq, &event).expect("event");
        (envelope, event.delivery())
    }

    fn state_event(seq: u64) -> (Envelope, EventDelivery) {
        let event = Event::DeviceChanged(Box::new(dx_engine_protocol::DeviceList {
            devices: vec![],
            updated_at_ms: seq,
        }));
        let envelope = Envelope::event(seq, &event).expect("event");
        (envelope, event.delivery())
    }

    #[test]
    fn coalesce_replaces_same_class_when_full() {
        let queue = EventQueue::new(2);
        let (state_env, state_delivery) = state_event(1);
        let (metric_a, metric_delivery) = metrics_event(2);
        let (metric_b, _) = metrics_event(3);
        // Fill with one must-deliver and one coalescable event.
        assert_eq!(
            queue.push(state_env, state_delivery).expect("push"),
            PushOutcome::Enqueued
        );
        assert_eq!(
            queue.push(metric_a, metric_delivery).expect("push"),
            PushOutcome::Enqueued
        );
        // Full: a newer metrics value replaces the queued one.
        assert_eq!(
            queue.push(metric_b, metric_delivery).expect("push"),
            PushOutcome::Coalesced
        );
        assert_eq!(queue.len(), 2);
        let stats = queue.stats();
        assert_eq!(stats.coalesced, 1);
        assert_eq!(stats.dropped, 0);
        // Order preserved: state event first, latest metrics last.
        let first = queue.pop(Some(Duration::from_millis(10))).expect("pop");
        assert_eq!(first.expect("event").seq, Some(1));
        let second = queue.pop(Some(Duration::from_millis(10))).expect("pop");
        assert_eq!(second.expect("event").seq, Some(3));
        assert!(queue.try_pop().expect("empty").is_none());
    }

    #[test]
    fn droppable_is_dropped_when_full_and_evicted_for_must_deliver() {
        let queue = EventQueue::new(1);
        let logs = Event::Logs(dx_engine_protocol::LogBatch {
            entries: vec![],
            dropped: 0,
        });
        // The protocol currently maps logs to `Coalesce(Logs)`; the queue's
        // `Droppable` policy is exercised directly here so future droppable
        // classes stay covered.
        let log_delivery = EventDelivery::Droppable;
        let log_a = Envelope::event(1, &logs).expect("event");
        let log_b = Envelope::event(2, &logs).expect("event");
        assert_eq!(
            queue.push(log_a, log_delivery).expect("push"),
            PushOutcome::Enqueued
        );
        assert_eq!(
            queue.push(log_b, log_delivery).expect("push"),
            PushOutcome::Dropped
        );
        // A must-deliver event evicts the queued droppable event instead of blocking.
        let (state_env, state_delivery) = state_event(3);
        assert_eq!(
            queue.push(state_env, state_delivery).expect("push"),
            PushOutcome::Enqueued
        );
        let stats = queue.stats();
        assert_eq!(stats.dropped, 2);
        let popped = queue.pop(Some(Duration::from_millis(10))).expect("pop");
        assert_eq!(popped.expect("event").seq, Some(3));
    }

    #[test]
    fn must_deliver_applies_backpressure_until_consumer_drains() {
        let queue = Arc::new(EventQueue::new(1));
        let (first, first_delivery) = state_event(1);
        assert_eq!(
            queue.push(first, first_delivery).expect("push"),
            PushOutcome::Enqueued
        );
        let producer = {
            let queue = Arc::clone(&queue);
            thread::spawn(move || {
                let (second, delivery) = state_event(2);
                queue.push(second, delivery)
            })
        };
        // The producer must be blocked while the queue is full.
        thread::sleep(Duration::from_millis(80));
        assert!(!producer.is_finished());
        let popped = queue.pop(Some(Duration::from_millis(100))).expect("pop");
        assert_eq!(popped.expect("event").seq, Some(1));
        let outcome = producer.join().expect("join").expect("push result");
        assert_eq!(outcome, PushOutcome::Enqueued);
        // Both must-deliver events were eventually delivered in order.
        let second = queue.pop(Some(Duration::from_millis(100))).expect("pop");
        assert_eq!(second.expect("event").seq, Some(2));
    }

    #[test]
    fn closing_wakes_blocked_producer_and_consumer() {
        let queue = Arc::new(EventQueue::new(1));
        let (first, delivery) = state_event(1);
        assert_eq!(
            queue.push(first, delivery).expect("push"),
            PushOutcome::Enqueued
        );
        let producer = {
            let queue = Arc::clone(&queue);
            thread::spawn(move || {
                let (second, delivery) = state_event(2);
                queue.push(second, delivery)
            })
        };
        thread::sleep(Duration::from_millis(60));
        queue.close();
        // Closing wakes the blocked producer, which fails with Disconnected.
        assert!(matches!(
            producer.join().expect("join"),
            Err(IpcError::Disconnected)
        ));
        // A consumer first drains the already queued event, then sees Disconnected.
        assert_eq!(queue.pop(None).expect("pop").expect("event").seq, Some(1));
        assert!(matches!(
            queue.pop(Some(Duration::from_millis(10))),
            Err(IpcError::Disconnected)
        ));
        assert!(queue.is_closed());
    }

    #[test]
    fn pop_returns_none_on_timeout() {
        let queue = EventQueue::new(4);
        assert!(queue
            .pop(Some(Duration::from_millis(20)))
            .expect("timeout")
            .is_none());
        assert!(queue.try_pop().expect("empty").is_none());
        assert_eq!(queue.capacity(), 4);
    }
}
