//! Event hub: one bounded queue per IPC subscriber.
//!
//! Each subscriber (one UI connection) owns a queue of protocol events. The
//! queue follows the protocol delivery classes (`MustDeliver`, `Coalesce`,
//! `Droppable`):
//!
//! * `MustDeliver` events (state changes, terminal task updates, asks) are
//!   never dropped while the queue is below the hard cap; past the hard cap the
//!   oldest entry is evicted and the drop is reported with the next log batch
//!   or counted in `dropped`.
//! * `Coalesce` events keep the newest value per key (`Metrics`, task progress,
//!   logs). A coalesced entry takes the place of the previous one, so a slow UI
//!   never accumulates metric spam.
//! * `Droppable` events are discarded when the soft cap is reached.
//!
//! A dropped counter is attached to the next `Logs` batch so the UI can show
//! that it fell behind.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::time::{Duration, Instant};

use dx_engine_protocol::{CoalesceKey, Event, EventDelivery};

/// Soft capacity of one subscriber queue (droppable events are rejected).
pub const SUBSCRIBER_CAPACITY: usize = 256;

/// Hard capacity of one subscriber queue (must-deliver events evict the oldest).
pub const SUBSCRIBER_HARD_CAPACITY: usize = 2048;

/// Maximum number of log entries merged into one coalesced batch.
const LOG_MERGE_MAX: usize = 200;

struct Queue {
    events: VecDeque<Event>,
    dropped: u64,
    closed: bool,
}

struct Subscriber {
    queue: Mutex<Queue>,
    ready: Condvar,
}

impl Subscriber {
    fn new() -> Self {
        Self {
            queue: Mutex::new(Queue {
                events: VecDeque::new(),
                dropped: 0,
                closed: false,
            }),
            ready: Condvar::new(),
        }
    }

    fn push(&self, event: Event) {
        let delivery = event.delivery();
        let mut guard = self.queue.lock().unwrap_or_else(|p| p.into_inner());
        if guard.closed {
            return;
        }
        match delivery {
            EventDelivery::MustDeliver => {
                if guard.events.len() >= SUBSCRIBER_HARD_CAPACITY {
                    guard.events.pop_front();
                    guard.dropped = guard.dropped.saturating_add(1);
                }
                guard.events.push_back(event);
            }
            EventDelivery::Droppable => {
                if guard.events.len() >= SUBSCRIBER_CAPACITY {
                    guard.dropped = guard.dropped.saturating_add(1);
                    return;
                }
                guard.events.push_back(event);
            }
            EventDelivery::Coalesce(_) => {
                let position = guard
                    .events
                    .iter()
                    .position(|queued| queued.delivery() == delivery);
                match position {
                    Some(index) => match (&mut guard.events[index], event) {
                        (Event::Logs(existing), Event::Logs(new_batch)) => {
                            existing.entries.extend(new_batch.entries);
                            existing.dropped = existing.dropped.saturating_add(new_batch.dropped);
                            if existing.entries.len() > LOG_MERGE_MAX {
                                let overflow = existing.entries.len() - LOG_MERGE_MAX;
                                existing.entries.drain(..overflow);
                                existing.dropped = existing.dropped.saturating_add(overflow as u32);
                            }
                        }
                        (slot, new_event) => *slot = new_event,
                    },
                    None => {
                        if guard.events.len() >= SUBSCRIBER_HARD_CAPACITY {
                            guard.dropped = guard.dropped.saturating_add(1);
                            return;
                        }
                        guard.events.push_back(event);
                    }
                }
            }
        }
        drop(guard);
        self.ready.notify_one();
    }

    fn close(&self) {
        let mut guard = self.queue.lock().unwrap_or_else(|p| p.into_inner());
        guard.closed = true;
        drop(guard);
        self.ready.notify_all();
    }

    fn is_closed(&self) -> bool {
        self.queue.lock().unwrap_or_else(|p| p.into_inner()).closed
    }

    /// Pops the next event, waiting up to `timeout` while the queue is empty
    /// and not closed. The `cancel` predicate is polled every 200 ms so a
    /// shutdown request can end the wait early.
    fn next(&self, timeout: Duration, cancel: &(dyn Fn() -> bool + Send + Sync)) -> Option<Event> {
        let deadline = Instant::now() + timeout;
        let mut guard = self.queue.lock().unwrap_or_else(|p| p.into_inner());
        loop {
            if let Some(mut event) = guard.events.pop_front() {
                if guard.dropped > 0 {
                    if let Event::Logs(batch) = &mut event {
                        let add = guard.dropped.min(u64::from(u32::MAX)) as u32;
                        batch.dropped = batch.dropped.saturating_add(add);
                        guard.dropped = 0;
                    }
                }
                return Some(event);
            }
            if guard.closed || cancel() {
                return None;
            }
            let now = Instant::now();
            if now >= deadline {
                return None;
            }
            let wait = (deadline - now).min(Duration::from_millis(200));
            guard = self
                .ready
                .wait_timeout(guard, wait)
                .unwrap_or_else(|p| p.into_inner())
                .0;
        }
    }
}

/// Broadcast hub; clones share the same subscriber list.
#[derive(Default)]
pub struct EventHub {
    subscribers: Mutex<Vec<Weak<Subscriber>>>,
    next_id: AtomicU64,
}

impl EventHub {
    /// Creates an empty hub with no subscribers.
    #[must_use]
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Registers a new subscriber with an empty queue.
    pub fn subscribe(self: &Arc<Self>) -> Subscription {
        let subscriber = Arc::new(Subscriber::new());
        self.next_id.fetch_add(1, Ordering::SeqCst);
        self.subscribers
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(Arc::downgrade(&subscriber));
        Subscription {
            hub: Arc::clone(self),
            subscriber,
        }
    }

    /// Number of live subscribers (for status and tests).
    #[must_use]
    pub fn subscriber_count(&self) -> usize {
        let mut list = self.subscribers.lock().unwrap_or_else(|p| p.into_inner());
        list.retain(|weak| weak.strong_count() > 0);
        list.len()
    }

    /// Publishes one event to every live subscriber.
    pub fn publish(&self, event: Event) {
        let list: Vec<Arc<Subscriber>> = {
            let mut guard = self.subscribers.lock().unwrap_or_else(|p| p.into_inner());
            guard.retain(|weak| weak.strong_count() > 0);
            guard.iter().filter_map(Weak::upgrade).collect()
        };
        for subscriber in list {
            subscriber.push(event.clone());
        }
    }

    /// Closes every subscriber queue (engine shutdown).
    pub fn close_all(&self) {
        let list: Vec<Arc<Subscriber>> = {
            let guard = self.subscribers.lock().unwrap_or_else(|p| p.into_inner());
            guard.iter().filter_map(Weak::upgrade).collect()
        };
        for subscriber in list {
            subscriber.close();
        }
    }
}

/// Handle to one subscriber queue. Dropping it removes the subscriber from the
/// hub and wakes any `next_event` waiter.
pub struct Subscription {
    hub: Arc<EventHub>,
    subscriber: Arc<Subscriber>,
}

impl Subscription {
    /// Pops the next event, waiting up to `timeout`; `None` means timeout,
    /// closure or cancel.
    #[must_use]
    pub fn next_event(
        &self,
        timeout: Duration,
        cancel: &(dyn Fn() -> bool + Send + Sync),
    ) -> Option<Event> {
        self.subscriber.next(timeout, cancel)
    }

    /// True after the hub closed all queues during shutdown.
    #[must_use]
    pub fn is_closed(&self) -> bool {
        self.subscriber.is_closed()
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        let mut guard = self
            .hub
            .subscribers
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        guard.retain(|weak| match weak.upgrade() {
            Some(existing) => !Arc::ptr_eq(&existing, &self.subscriber),
            None => false,
        });
    }
}

/// Maps an event delivery class to a printable name (diagnostics and tests).
#[must_use]
pub fn delivery_name(delivery: &EventDelivery) -> &'static str {
    match delivery {
        EventDelivery::MustDeliver => "must_deliver",
        EventDelivery::Droppable => "droppable",
        EventDelivery::Coalesce(CoalesceKey::Metrics) => "coalesce_metrics",
        EventDelivery::Coalesce(CoalesceKey::TaskProgress) => "coalesce_task",
        EventDelivery::Coalesce(CoalesceKey::Logs) => "coalesce_logs",
    }
}
