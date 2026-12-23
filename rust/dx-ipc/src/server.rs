//! Server endpoint: bind the per-user pipe, accept local verified clients up
//! to the configured connection limit and hand out server-side connections.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex, Weak};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::connection::{Connection, InboundQueue, LogFn, Transport};
use crate::error::IpcError;
use crate::limits::IpcLimits;
use crate::transport::{server_peer, PipeListener};

/// Configuration for [`IpcServer::bind`].
#[derive(Clone)]
pub struct ServerConfig {
    /// Full pipe path (`\\.\pipe\...`).
    pub pipe_name: String,
    /// Frame/connection/queue limits and timeouts.
    pub limits: IpcLimits,
    /// Optional diagnostic log sink.
    pub log: Option<LogFn>,
}

impl std::fmt::Debug for ServerConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServerConfig")
            .field("pipe_name", &self.pipe_name)
            .field("limits", &self.limits)
            .finish_non_exhaustive()
    }
}

impl ServerConfig {
    /// Configuration for the default per-user pipe name.
    pub fn new() -> Result<Self, IpcError> {
        Ok(Self::at(crate::transport::default_pipe_name()?))
    }

    /// Configuration for an explicit pipe name.
    pub fn at(pipe_name: impl Into<String>) -> Self {
        Self {
            pipe_name: pipe_name.into(),
            limits: IpcLimits::default(),
            log: None,
        }
    }

    /// Replaces the limits.
    #[must_use]
    pub fn with_limits(mut self, limits: IpcLimits) -> Self {
        self.limits = limits;
        self
    }

    /// Attaches a diagnostic log sink.
    #[must_use]
    pub fn with_log(mut self, log: impl Fn(&str) + Send + Sync + 'static) -> Self {
        self.log = Some(Arc::new(log));
        self
    }
}

/// Counters of the accept loop.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ServerStats {
    /// Connections accepted (same-user peers).
    pub accepted: u64,
    /// Connections rejected because the peer was not verified as the same user.
    pub rejected_peer: u64,
}

struct AcceptState {
    /// Weak references to accepted connections, used to count live slots.
    connections: Vec<Weak<Connection>>,
    stats: ServerStats,
}

/// Engine-side IPC listener.
pub struct IpcServer {
    listener: Arc<PipeListener>,
    limits: IpcLimits,
    state: Arc<Mutex<AcceptState>>,
    receiver: Mutex<Receiver<Arc<Connection>>>,
    accept_thread: Mutex<Option<JoinHandle<()>>>,
}

impl std::fmt::Debug for IpcServer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IpcServer")
            .field("pipe_name", &self.listener.pipe_name())
            .field("stats", &self.stats())
            .finish_non_exhaustive()
    }
}

impl IpcServer {
    /// Binds the pipe name, creates the first listen instance and starts the
    /// accept thread.
    ///
    /// Fails with [`IpcError::Pipe`] when the pipe name is already owned by
    /// another server process.
    pub fn bind(config: ServerConfig) -> Result<Self, IpcError> {
        config.limits.validate()?;
        let listener = Arc::new(PipeListener::bind(&config.pipe_name, config.limits)?);
        let limits = config.limits;
        let thread_log = config.log.clone();
        let (sender, receiver) = mpsc::sync_channel::<Arc<Connection>>(limits.max_connections);
        let state = Arc::new(Mutex::new(AcceptState {
            connections: Vec::new(),
            stats: ServerStats::default(),
        }));
        let thread_state = Arc::clone(&state);
        let thread_listener = Arc::clone(&listener);
        let handle = thread::Builder::new()
            .name("dx-ipc-accept".into())
            .spawn(move || {
                accept_loop(thread_listener, limits, thread_log, thread_state, sender);
            })
            .map_err(|error| IpcError::Io {
                context: "spawn accept thread",
                message: error.to_string(),
            })?;
        Ok(Self {
            listener,
            limits,
            state,
            receiver: Mutex::new(receiver),
            accept_thread: Mutex::new(Some(handle)),
        })
    }

    /// Waits for the next accepted connection.
    ///
    /// - `Ok(Some(connection))`: a verified client connected.
    /// - `Ok(None)`: `timeout` elapsed.
    /// - `Err(Disconnected)`: the server has been shut down.
    pub fn accept(&self, timeout: Option<Duration>) -> Result<Option<Arc<Connection>>, IpcError> {
        let receiver = self.receiver.lock().unwrap_or_else(|p| p.into_inner());
        match timeout {
            Some(timeout) => match receiver.recv_timeout(timeout) {
                Ok(connection) => Ok(Some(connection)),
                Err(RecvTimeoutError::Timeout) => Ok(None),
                Err(RecvTimeoutError::Disconnected) => Err(IpcError::Disconnected),
            },
            None => receiver
                .recv()
                .map(Some)
                .map_err(|_| IpcError::Disconnected),
        }
    }

    /// Stops accepting new connections and joins the accept thread. Accepted
    /// connections stay usable until dropped by their owner.
    pub fn shutdown(&self) {
        self.listener.stop();
        let handle = self
            .accept_thread
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take();
        if let Some(handle) = handle {
            let _ = handle.join();
        }
    }

    /// Full pipe name this server listens on.
    #[must_use]
    pub fn pipe_name(&self) -> &str {
        self.listener.pipe_name()
    }

    /// Accept-loop counters.
    #[must_use]
    pub fn stats(&self) -> ServerStats {
        self.state.lock().unwrap_or_else(|p| p.into_inner()).stats
    }

    /// Limits this server was created with.
    #[must_use]
    pub fn limits(&self) -> &IpcLimits {
        &self.limits
    }

    /// Number of live accepted connections.
    #[must_use]
    pub fn active_connections(&self) -> usize {
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        prune(&mut state.connections);
        state.connections.len()
    }
}

impl Drop for IpcServer {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn prune(connections: &mut Vec<Weak<Connection>>) {
    // A connection that is already closed no longer occupies a slot, even if
    // its owner still keeps the `Arc<Connection>` around.
    connections.retain(|weak| {
        weak.upgrade()
            .is_some_and(|connection| !connection.is_closed())
    });
}

fn log_line(log: &Option<LogFn>, line: &str) {
    if let Some(log) = log {
        log(line);
    }
}

fn accept_loop(
    listener: Arc<PipeListener>,
    limits: IpcLimits,
    log: Option<LogFn>,
    state: Arc<Mutex<AcceptState>>,
    sender: SyncSender<Arc<Connection>>,
) {
    loop {
        if listener.is_stopped() {
            break;
        }
        // Account for live connections; wait (polling) while all slots are used.
        let has_slot = {
            let mut guard = state.lock().unwrap_or_else(|p| p.into_inner());
            prune(&mut guard.connections);
            guard.connections.len() < limits.max_connections
        };
        if !has_slot {
            thread::sleep(Duration::from_millis(20));
            continue;
        }
        match listener.accept() {
            Ok(None) => break,
            Ok(Some(stream)) => {
                let handle = stream.raw_handle();
                match server_peer(handle) {
                    Ok(peer) if peer.same_user => {
                        let transport: Arc<dyn Transport> = Arc::new(stream);
                        let inbound = Arc::new(InboundQueue::new(limits.max_inbound_requests));
                        let connection = Connection::start_server(
                            transport,
                            inbound,
                            limits,
                            Some(peer),
                            log.clone(),
                        );
                        {
                            let mut guard = state.lock().unwrap_or_else(|p| p.into_inner());
                            guard.stats.accepted += 1;
                            guard.connections.push(Arc::downgrade(&connection));
                        }
                        if sender.send(connection).is_err() {
                            break;
                        }
                    }
                    Ok(peer) => {
                        {
                            let mut guard = state.lock().unwrap_or_else(|p| p.into_inner());
                            guard.stats.rejected_peer += 1;
                        }
                        log_line(
                            &log,
                            &format!(
                                "dx-ipc: rejected client pid {} (SID {}, different user)",
                                peer.pid, peer.sid
                            ),
                        );
                        drop(stream);
                    }
                    Err(error) => {
                        {
                            let mut guard = state.lock().unwrap_or_else(|p| p.into_inner());
                            guard.stats.rejected_peer += 1;
                        }
                        log_line(
                            &log,
                            &format!("dx-ipc: rejected client (peer verification failed: {error})"),
                        );
                        drop(stream);
                    }
                }
            }
            Err(error) => {
                if listener.is_stopped() {
                    break;
                }
                log_line(&log, &format!("dx-ipc: accept failed: {error}"));
                // Avoid a hot error loop on transient failures.
                thread::sleep(Duration::from_millis(20));
            }
        }
    }
}
