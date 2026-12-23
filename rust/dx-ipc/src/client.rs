//! Client endpoint: connect to the Engine pipe, correlate requests with
//! responses, deliver sequenced events and support reconnect.

use std::sync::Arc;
use std::time::Duration;

use dx_engine_protocol::{Event, Request, Response, ResponseData};

use crate::connection::{event_from_envelope, Connection, IpcStats, LogFn};
use crate::error::IpcError;
use crate::events::{EventFrame, EventQueue};
use crate::limits::IpcLimits;
use crate::pending::PendingTable;
use crate::transport::{client_peer, connect_named_pipe, default_pipe_name, PeerInfo};

/// Configuration for [`IpcClient::connect`].
#[derive(Clone)]
pub struct ClientConfig {
    /// Full pipe path (`\\.\pipe\...`).
    pub pipe_name: String,
    /// Frame/pending/queue limits and timeouts.
    pub limits: IpcLimits,
    /// Optional diagnostic log sink.
    pub log: Option<LogFn>,
}

impl std::fmt::Debug for ClientConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClientConfig")
            .field("pipe_name", &self.pipe_name)
            .field("limits", &self.limits)
            .finish_non_exhaustive()
    }
}

impl ClientConfig {
    /// Configuration for the default per-user pipe name.
    pub fn new() -> Result<Self, IpcError> {
        Ok(Self::at(default_pipe_name()?))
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

/// UI-side IPC endpoint.
pub struct IpcClient {
    config: ClientConfig,
    pending: Arc<PendingTable>,
    events: Arc<EventQueue>,
    connection: Option<Arc<Connection>>,
}

impl std::fmt::Debug for IpcClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IpcClient")
            .field("pipe_name", &self.config.pipe_name)
            .field("connected", &self.is_connected())
            .finish_non_exhaustive()
    }
}

impl IpcClient {
    /// Connects to the configured pipe, verifies the server runs under the
    /// current user and starts the reader thread.
    pub fn connect(config: ClientConfig) -> Result<Self, IpcError> {
        config.limits.validate()?;
        let mut client = Self {
            pending: Arc::new(PendingTable::new(config.limits.max_pending_requests)),
            events: Arc::new(EventQueue::new(config.limits.max_event_queue)),
            connection: None,
            config,
        };
        client.open()?;
        Ok(client)
    }

    /// Connects to the default per-user pipe.
    pub fn connect_default() -> Result<Self, IpcError> {
        Self::connect(ClientConfig::new()?)
    }

    fn open(&mut self) -> Result<(), IpcError> {
        let stream =
            connect_named_pipe(&self.config.pipe_name, self.config.limits.connect_timeout)?;
        let peer = client_peer(stream.raw_handle())?;
        if !peer.same_user {
            return Err(IpcError::PeerRejected(format!(
                "server process {} runs under another user (SID {})",
                peer.pid, peer.sid
            )));
        }
        let transport: Arc<dyn crate::connection::Transport> = Arc::new(stream);
        let connection = Connection::start_client(
            transport,
            Arc::clone(&self.pending),
            Arc::clone(&self.events),
            self.config.limits,
            Some(peer),
            self.config.log.clone(),
        );
        self.connection = Some(connection);
        Ok(())
    }

    /// Sends `request` and waits up to the configured request timeout.
    pub fn call(&self, request: Request) -> Result<Response, IpcError> {
        self.call_timeout(request, self.config.limits.request_timeout)
    }

    /// Sends `request` and waits up to `timeout` for its response.
    pub fn call_timeout(&self, request: Request, timeout: Duration) -> Result<Response, IpcError> {
        let connection = self.connection.clone().ok_or(IpcError::Disconnected)?;
        if connection.is_closed() {
            return Err(IpcError::Disconnected);
        }
        let (request_id, waiter) = self.pending.register()?;
        let envelope = match dx_engine_protocol::Envelope::request(request_id, &request) {
            Ok(envelope) => envelope,
            Err(error) => {
                self.pending.remove(request_id);
                return Err(IpcError::Protocol(error));
            }
        };
        connection.record_request_sent();
        if let Err(error) = connection.send(&envelope) {
            self.pending.remove(request_id);
            return Err(error);
        }
        match waiter.wait(timeout) {
            Ok(response) => Ok(response),
            Err(IpcError::Timeout {
                request_id: timed_out,
                after_ms,
            }) => {
                self.pending.remove(timed_out);
                connection.record_request_timeout();
                Err(IpcError::Timeout {
                    request_id: timed_out,
                    after_ms,
                })
            }
            Err(other) => Err(other),
        }
    }

    /// Like [`Self::call_timeout`] with an idempotency key attached.
    pub fn call_with_key(
        &self,
        request: Request,
        key: &str,
        timeout: Duration,
    ) -> Result<Response, IpcError> {
        let connection = self.connection.clone().ok_or(IpcError::Disconnected)?;
        if connection.is_closed() {
            return Err(IpcError::Disconnected);
        }
        let (request_id, waiter) = self.pending.register()?;
        let envelope = dx_engine_protocol::Envelope::request(request_id, &request)
            .and_then(|envelope| envelope.with_idempotency_key(key));
        let envelope = match envelope {
            Ok(envelope) => envelope,
            Err(error) => {
                self.pending.remove(request_id);
                return Err(IpcError::Protocol(error));
            }
        };
        connection.record_request_sent();
        if let Err(error) = connection.send(&envelope) {
            self.pending.remove(request_id);
            return Err(error);
        }
        match waiter.wait(timeout) {
            Ok(response) => Ok(response),
            Err(IpcError::Timeout {
                request_id: timed_out,
                after_ms,
            }) => {
                self.pending.remove(timed_out);
                connection.record_request_timeout();
                Err(IpcError::Timeout {
                    request_id: timed_out,
                    after_ms,
                })
            }
            Err(other) => Err(other),
        }
    }

    /// Sends `request`, waits up to the configured timeout and unwraps the
    /// payload; a remote protocol error becomes [`IpcError::Remote`].
    pub fn call_data(&self, request: Request) -> Result<ResponseData, IpcError> {
        let response = self.call(request)?;
        response.into_result().map_err(IpcError::Remote)
    }

    /// Waits for the next sequenced event.
    ///
    /// - `Ok(Some(event))`: an event arrived (or was already queued).
    /// - `Ok(None)`: `timeout` elapsed without an event.
    /// - `Err(Disconnected)`: the connection is closed and the queue drained.
    pub fn next_event(&self, timeout: Option<Duration>) -> Result<Option<EventFrame>, IpcError> {
        if self.connection.is_none() {
            return Err(IpcError::Disconnected);
        }
        match self.events.pop(timeout)? {
            None => Ok(None),
            Some(envelope) => {
                let seq = envelope.seq.unwrap_or(0);
                let event: Event = event_from_envelope(&envelope)?;
                Ok(Some(EventFrame { seq, event }))
            }
        }
    }

    /// Closes the current connection and opens a fresh one.
    ///
    /// Pending requests of the old connection fail with `Disconnected`; the
    /// caller is expected to redo the `hello` handshake and fetch a snapshot.
    pub fn reconnect(&mut self) -> Result<(), IpcError> {
        if let Some(connection) = self.connection.take() {
            connection.close();
        }
        self.pending = Arc::new(PendingTable::new(self.config.limits.max_pending_requests));
        self.events = Arc::new(EventQueue::new(self.config.limits.max_event_queue));
        self.open()
    }

    /// Closes the connection, waking pending waits with `Disconnected`.
    pub fn close(&self) {
        if let Some(connection) = &self.connection {
            connection.close();
        }
    }

    /// Whether a live connection is held.
    #[must_use]
    pub fn is_connected(&self) -> bool {
        self.connection
            .as_ref()
            .is_some_and(|connection| !connection.is_closed())
    }

    /// Verified server identity, when connected.
    #[must_use]
    pub fn peer(&self) -> Option<&PeerInfo> {
        self.connection.as_ref().and_then(|c| c.peer())
    }

    /// Connection counters (zeroed when never connected).
    #[must_use]
    pub fn stats(&self) -> IpcStats {
        self.connection
            .as_ref()
            .map_or_else(IpcStats::default, |connection| connection.stats())
    }

    /// Configured pipe name.
    #[must_use]
    pub fn pipe_name(&self) -> &str {
        &self.config.pipe_name
    }

    /// Underlying connection, when connected.
    #[must_use]
    pub fn connection(&self) -> Option<&Arc<Connection>> {
        self.connection.as_ref()
    }
}
