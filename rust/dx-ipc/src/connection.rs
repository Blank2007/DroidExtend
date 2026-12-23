//! A framed connection over any byte-stream transport: reader thread,
//! request/response correlation, event delivery, inbound server requests and
//! disconnect handling shared by client and server endpoints.

use std::collections::VecDeque;
use std::io::{self, Read};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use dx_engine_protocol::{Envelope, Event, Message, MessageKind, Request, EVENT_REQUEST_ID};

use crate::error::IpcError;
use crate::events::{EventQueue, PushOutcome};
use crate::framing::{encode_envelope, map_io, FrameReader};
use crate::limits::IpcLimits;
use crate::pending::PendingTable;
use crate::transport::PeerInfo;

/// Byte transport used by a [`Connection`]; implemented for Windows Named
/// Pipes by [`crate::transport::PipeStream`] and by in-memory test transports.
pub trait Transport: Send + Sync + 'static {
    /// Reads up to `buffer.len()` bytes, blocking until at least one byte is
    /// available, the peer closes the pipe (`Ok(0)`) or an error occurs.
    fn read(&self, buffer: &mut [u8]) -> io::Result<usize>;
    /// Writes all bytes; a partial write loops until complete.
    fn write_all(&self, data: &[u8]) -> io::Result<()>;
    /// Cancels any blocked read/write so the reader thread can exit; safe to
    /// call from any thread and more than once.
    fn shutdown(&self);
}

/// Log sink used for connection diagnostics.
pub type LogFn = Arc<dyn Fn(&str) + Send + Sync + 'static>;

/// Connection counters, updated by the reader thread and by callers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IpcStats {
    /// Complete frames read from the transport.
    pub frames_in: u64,
    /// Frames written to the transport.
    pub frames_out: u64,
    /// Payload bytes read (excluding the 4-byte length prefix).
    pub bytes_in: u64,
    /// Total bytes written (including the length prefix).
    pub bytes_out: u64,
    /// Responses delivered to a waiting request.
    pub responses_matched: u64,
    /// Responses that matched no pending request (late, duplicate or unknown).
    pub responses_unmatched: u64,
    /// Events accepted by the client event queue.
    pub events_enqueued: u64,
    /// Events dropped because the queue was full.
    pub events_dropped: u64,
    /// Events that replaced an older queued event of the same coalescing class.
    pub events_coalesced: u64,
    /// Requests registered by the client.
    pub requests_sent: u64,
    /// Requests that timed out waiting for a response.
    pub requests_timed_out: u64,
    /// Requests received by the server.
    pub requests_received: u64,
    /// Last disconnect/protocol reason, when any.
    pub last_error: Option<String>,
}

/// One request received on a server connection.
#[derive(Debug, Clone, PartialEq)]
pub struct InboundRequest {
    /// Correlation id to echo in the response envelope.
    pub request_id: u64,
    /// Decoded request.
    pub request: Request,
    /// Optional `task_id` of the request envelope.
    pub task_id: Option<String>,
    /// Optional `idempotency_key` of the request envelope.
    pub idempotency_key: Option<String>,
}

/// Bounded FIFO of inbound requests with backpressure.
#[derive(Debug)]
pub struct InboundQueue {
    capacity: usize,
    state: Mutex<InboundState>,
    ready: Condvar,
    space: Condvar,
}

#[derive(Debug)]
struct InboundState {
    queue: VecDeque<InboundRequest>,
    closed: bool,
}

impl InboundQueue {
    /// Creates a queue holding at most `capacity` requests.
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            state: Mutex::new(InboundState {
                queue: VecDeque::new(),
                closed: false,
            }),
            ready: Condvar::new(),
            space: Condvar::new(),
        }
    }

    /// Appends a request, blocking while the queue is full (backpressure) and
    /// failing with [`IpcError::Disconnected`] when the queue is closed.
    pub fn push(&self, request: InboundRequest) -> Result<(), IpcError> {
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        while state.queue.len() >= self.capacity && !state.closed {
            state = self.space.wait(state).unwrap_or_else(|p| p.into_inner());
        }
        if state.closed {
            return Err(IpcError::Disconnected);
        }
        state.queue.push_back(request);
        self.ready.notify_one();
        Ok(())
    }

    /// Pops the oldest request; `Ok(None)` on timeout, `Err(Disconnected)`
    /// when closed and drained.
    pub fn pop(&self, timeout: Option<Duration>) -> Result<Option<InboundRequest>, IpcError> {
        let deadline = timeout.and_then(|t| Instant::now().checked_add(t));
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        loop {
            if let Some(request) = state.queue.pop_front() {
                self.space.notify_one();
                return Ok(Some(request));
            }
            if state.closed {
                return Err(IpcError::Disconnected);
            }
            match deadline {
                None => {
                    state = self.ready.wait(state).unwrap_or_else(|p| p.into_inner());
                }
                Some(deadline) => {
                    let now = Instant::now();
                    if now >= deadline {
                        return Ok(None);
                    }
                    let (next, _) = self
                        .ready
                        .wait_timeout(state, deadline - now)
                        .unwrap_or_else(|p| p.into_inner());
                    state = next;
                }
            }
        }
    }

    /// Closes the queue and wakes blocked producers/consumers.
    pub fn close(&self) {
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        state.closed = true;
        self.ready.notify_all();
        self.space.notify_all();
    }

    /// Number of queued requests.
    #[must_use]
    pub fn len(&self) -> usize {
        self.state
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .queue
            .len()
    }

    /// Whether no request is queued.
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
}

#[derive(Debug)]
enum Mode {
    Client {
        pending: Arc<PendingTable>,
        events: Arc<EventQueue>,
    },
    Server {
        inbound: Arc<InboundQueue>,
    },
}

/// State shared with the reader thread (kept separate from the join handle so
/// the reader does not keep the `Connection` alive).
struct Core {
    transport: Arc<dyn Transport>,
    mode: Mode,
    closed: AtomicBool,
    stats: Mutex<IpcStats>,
    limits: IpcLimits,
    log: Option<LogFn>,
}

fn log_line(log: &Option<LogFn>, line: &str) {
    if let Some(log) = log {
        log(line);
    }
}

fn bump(core: &Core, update: impl FnOnce(&mut IpcStats)) {
    let mut stats = core.stats.lock().unwrap_or_else(|p| p.into_inner());
    update(&mut stats);
}

fn fail(core: &Core, reason: &str) {
    // Record the first failure reason before waking anyone: a waiter that
    // reacts to being woken by calling `close()` must not overwrite the real
    // cause with "closed locally".
    let first = !core.closed.swap(true, Ordering::SeqCst);
    if first {
        let mut stats = core.stats.lock().unwrap_or_else(|p| p.into_inner());
        stats.last_error = Some(reason.to_owned());
    }
    // Wake waiters even when another caller already set `closed`: the reader
    // thread exits through this same path and fail-all must be idempotent.
    match &core.mode {
        Mode::Client { pending, events } => {
            pending.fail_all();
            events.close();
        }
        Mode::Server { inbound } => inbound.close(),
    }
    core.transport.shutdown();
    if first {
        let line = format!("dx-ipc: connection closed: {reason}");
        log_line(&core.log, &line);
    }
}

fn dispatch(core: &Core, envelope: &Envelope) -> Result<(), String> {
    match &core.mode {
        Mode::Client { pending, events } => match envelope.kind {
            MessageKind::Response => match envelope.decode() {
                Ok(Message::Response(response)) => {
                    if pending.complete(envelope.request_id, response) {
                        bump(core, |s| s.responses_matched += 1);
                    } else {
                        bump(core, |s| s.responses_unmatched += 1);
                        log_line(
                            &core.log,
                            &format!(
                                "dx-ipc: response for unknown request {} (late or duplicate)",
                                envelope.request_id
                            ),
                        );
                    }
                    Ok(())
                }
                Ok(_) => Err("response envelope decoded to a non-response message".into()),
                Err(error) => Err(format!("invalid response envelope: {}", error.message)),
            },
            MessageKind::Event => {
                if envelope.request_id != EVENT_REQUEST_ID {
                    return Err(format!(
                        "event envelope must carry request_id {EVENT_REQUEST_ID}, got {}",
                        envelope.request_id
                    ));
                }
                match envelope.decode() {
                    Ok(Message::Event(event)) => {
                        let delivery = event.delivery();
                        let outcome = events
                            .push(envelope.clone(), delivery)
                            .map_err(|error| format!("event queue closed: {error}"))?;
                        bump(core, |s| match outcome {
                            PushOutcome::Enqueued => s.events_enqueued += 1,
                            PushOutcome::Coalesced => {
                                s.events_enqueued += 1;
                                s.events_coalesced += 1;
                            }
                            PushOutcome::Dropped => s.events_dropped += 1,
                        });
                        Ok(())
                    }
                    Ok(_) => Err("event envelope decoded to a non-event message".into()),
                    Err(error) => Err(format!("invalid event envelope: {}", error.message)),
                }
            }
            MessageKind::Request => Err("a client connection received a request".into()),
        },
        Mode::Server { inbound } => match envelope.kind {
            MessageKind::Request => match envelope.decode() {
                Ok(Message::Request(request)) => {
                    let item = InboundRequest {
                        request_id: envelope.request_id,
                        request,
                        task_id: envelope.task_id.clone(),
                        idempotency_key: envelope.idempotency_key.clone(),
                    };
                    inbound
                        .push(item)
                        .map_err(|error| format!("inbound queue closed: {error}"))?;
                    bump(core, |s| s.requests_received += 1);
                    Ok(())
                }
                Ok(_) => Err("request envelope decoded to a non-request message".into()),
                Err(error) => Err(format!("invalid request envelope: {}", error.message)),
            },
            other => Err(format!(
                "a server connection received a non-request message ({other:?})"
            )),
        },
    }
}

struct TransportReader(Arc<dyn Transport>);

impl Read for TransportReader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.0.read(buffer)
    }
}

fn reader_loop(core: Arc<Core>, transport: Arc<dyn Transport>) {
    let mut reader = FrameReader::new(TransportReader(transport), core.limits.max_frame_bytes);
    let mut previous_bytes = 0u64;
    let reason = loop {
        match reader.read_envelope() {
            Ok(Some(envelope)) => {
                let total_bytes = reader.bytes_read();
                let frame_bytes = total_bytes.saturating_sub(previous_bytes);
                previous_bytes = total_bytes;
                bump(&core, |s| {
                    s.frames_in += 1;
                    s.bytes_in += frame_bytes;
                });
                if let Err(reason) = dispatch(&core, &envelope) {
                    break reason;
                }
            }
            Ok(None) => break "peer closed the pipe".to_owned(),
            Err(IpcError::Disconnected) => break "pipe read failed".to_owned(),
            Err(error) => break error.to_string(),
        }
    };
    let locally_closed = core.closed.load(Ordering::SeqCst);
    fail(
        &core,
        if locally_closed {
            "closed locally"
        } else {
            &reason
        },
    );
}

/// One established connection. Cheap to wrap in `Arc` and share between the
/// caller's threads and the reader thread.
pub struct Connection {
    core: Arc<Core>,
    reader: Mutex<Option<JoinHandle<()>>>,
    peer: Option<PeerInfo>,
}

impl std::fmt::Debug for Connection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Connection")
            .field("closed", &self.is_closed())
            .field("peer", &self.peer)
            .finish_non_exhaustive()
    }
}

impl Connection {
    /// Starts a connection in client mode (responses + events are routed to
    /// `pending` and `events`).
    pub fn start_client(
        transport: Arc<dyn Transport>,
        pending: Arc<PendingTable>,
        events: Arc<EventQueue>,
        limits: IpcLimits,
        peer: Option<PeerInfo>,
        log: Option<LogFn>,
    ) -> Arc<Self> {
        let core = Arc::new(Core {
            transport: Arc::clone(&transport),
            mode: Mode::Client { pending, events },
            closed: AtomicBool::new(false),
            stats: Mutex::new(IpcStats::default()),
            limits,
            log,
        });
        Self::spawn(core, transport, peer)
    }

    /// Starts a connection in server mode (requests are queued for
    /// [`Self::recv_request`]).
    pub fn start_server(
        transport: Arc<dyn Transport>,
        inbound: Arc<InboundQueue>,
        limits: IpcLimits,
        peer: Option<PeerInfo>,
        log: Option<LogFn>,
    ) -> Arc<Self> {
        let core = Arc::new(Core {
            transport: Arc::clone(&transport),
            mode: Mode::Server { inbound },
            closed: AtomicBool::new(false),
            stats: Mutex::new(IpcStats::default()),
            limits,
            log,
        });
        Self::spawn(core, transport, peer)
    }

    fn spawn(core: Arc<Core>, transport: Arc<dyn Transport>, peer: Option<PeerInfo>) -> Arc<Self> {
        let reader_core = Arc::clone(&core);
        let handle = thread::Builder::new()
            .name("dx-ipc-reader".into())
            .spawn(move || reader_loop(reader_core, transport))
            .ok();
        Arc::new(Self {
            core,
            reader: Mutex::new(handle),
            peer,
        })
    }

    /// Writes one envelope. A transport failure marks the connection closed
    /// and wakes all waiters with [`IpcError::Disconnected`].
    pub fn send(&self, envelope: &Envelope) -> Result<(), IpcError> {
        if self.is_closed() {
            return Err(IpcError::Disconnected);
        }
        envelope.validate().map_err(IpcError::from)?;
        let encoded = encode_envelope(envelope, self.core.limits.max_frame_bytes)?;
        if let Err(error) = self.core.transport.write_all(&encoded) {
            let reason = map_io("write", error);
            fail(&self.core, &reason.to_string());
            return Err(reason);
        }
        let bytes = encoded.len() as u64;
        bump(&self.core, |s| {
            s.frames_out += 1;
            s.bytes_out += bytes;
        });
        Ok(())
    }

    /// Receives the next inbound request on a server connection.
    ///
    /// - `Ok(Some(request))`: a request arrived.
    /// - `Ok(None)`: the timeout elapsed.
    /// - `Err(Disconnected)`: the connection is closed.
    pub fn recv_request(
        &self,
        timeout: Option<Duration>,
    ) -> Result<Option<InboundRequest>, IpcError> {
        match &self.core.mode {
            Mode::Server { inbound } => inbound.pop(timeout),
            Mode::Client { .. } => Err(IpcError::InvalidConfig(
                "recv_request requires a server connection".into(),
            )),
        }
    }

    /// Client-mode event queue, if this is a client connection.
    #[must_use]
    pub fn events(&self) -> Option<Arc<EventQueue>> {
        match &self.core.mode {
            Mode::Client { events, .. } => Some(Arc::clone(events)),
            Mode::Server { .. } => None,
        }
    }

    /// Client-mode pending table, if this is a client connection.
    #[must_use]
    pub fn pending(&self) -> Option<Arc<PendingTable>> {
        match &self.core.mode {
            Mode::Client { pending, .. } => Some(Arc::clone(pending)),
            Mode::Server { .. } => None,
        }
    }

    /// Server-mode inbound queue, if this is a server connection.
    #[must_use]
    pub fn inbound(&self) -> Option<Arc<InboundQueue>> {
        match &self.core.mode {
            Mode::Server { inbound } => Some(Arc::clone(inbound)),
            Mode::Client { .. } => None,
        }
    }

    /// Closes the connection: cancels blocked I/O, wakes waiters with
    /// [`IpcError::Disconnected`] and joins the reader thread.
    pub fn close(&self) {
        fail(&self.core, "closed locally");
        let handle = self.reader.lock().unwrap_or_else(|p| p.into_inner()).take();
        if let Some(handle) = handle {
            if handle.thread().id() != thread::current().id() {
                let _ = handle.join();
            }
        }
    }

    /// Whether the connection has been closed or failed.
    #[must_use]
    pub fn is_closed(&self) -> bool {
        self.core.closed.load(Ordering::SeqCst)
    }

    /// Snapshot of the connection counters.
    #[must_use]
    pub fn stats(&self) -> IpcStats {
        self.core
            .stats
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    /// Verified peer identity, when available.
    #[must_use]
    pub fn peer(&self) -> Option<&PeerInfo> {
        self.peer.as_ref()
    }

    /// Limits this connection was created with.
    #[must_use]
    pub fn limits(&self) -> &IpcLimits {
        &self.core.limits
    }

    /// Convenience: number of events currently queued in client mode.
    #[must_use]
    pub fn queued_events(&self) -> usize {
        match &self.core.mode {
            Mode::Client { events, .. } => events.len(),
            Mode::Server { .. } => 0,
        }
    }

    /// Records that the client sent a request (used by [`crate::IpcClient`]).
    pub(crate) fn record_request_sent(&self) {
        bump(&self.core, |s| s.requests_sent += 1);
    }

    /// Records that a client request timed out waiting for its response.
    pub(crate) fn record_request_timeout(&self) {
        bump(&self.core, |s| s.requests_timed_out += 1);
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.close();
    }
}

/// Extracts the event from an event envelope (used by [`crate::IpcClient`]).
pub(crate) fn event_from_envelope(envelope: &Envelope) -> Result<Event, IpcError> {
    match envelope.decode() {
        Ok(Message::Event(event)) => Ok(event),
        Ok(_) => Err(IpcError::InvalidFrame(
            "event envelope decoded to a non-event message".into(),
        )),
        Err(error) => Err(IpcError::Protocol(error)),
    }
}
