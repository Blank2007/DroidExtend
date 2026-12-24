//! Engine IPC server: accepts UI connections over the named pipe and serves
//! protocol requests, pushing events from the shared hub to every subscriber.
//!
//! Connection rules (see `docs/ENGINE_PROTOCOL.md`):
//!
//! - the first request on a connection must be `hello`;
//! - an incompatible `hello` receives a `version_incompatible` error and the
//!   connection is closed;
//! - after a shutdown request the connection rejects new work with `busy`
//!   while the Engine drains.

use std::sync::Arc;
use std::thread;
use std::time::Duration;

use dx_engine_protocol::{EngineLifecycle, Envelope, ErrorCode, ProtocolError, Request, Response};
use dx_ipc::{Connection, IpcError, IpcServer, ServerConfig};

use crate::engine::Engine;

/// Poll interval for the accept loop and per-connection request loops.
const POLL_INTERVAL: Duration = Duration::from_millis(100);

/// Returns `true` when another process is already accepting connections on
/// `pipe`.
///
/// Used by the Engine at startup to detect a live instance (for example one
/// serving the pipe under a different mutex) before binding. The probe only
/// opens the pipe and closes it again: it never sends `hello`, so it does not
/// register as a UI connection on the other Engine.
#[must_use]
pub fn engine_alive_on_pipe(pipe: &str) -> bool {
    let limits = dx_ipc::IpcLimits {
        connect_timeout: Duration::from_millis(400),
        ..dx_ipc::IpcLimits::default()
    };
    match dx_ipc::IpcClient::connect(dx_ipc::ClientConfig::at(pipe).with_limits(limits)) {
        Ok(client) => {
            client.close();
            true
        }
        Err(_) => false,
    }
}

/// Configuration for [`EngineServer::bind`].
#[derive(Debug, Clone, Default)]
pub struct EngineServerConfig {
    /// Explicit pipe name; `None` uses [`dx_ipc::transport::default_pipe_name`].
    pipe_name: Option<String>,
}

impl EngineServerConfig {
    /// Default configuration: the per-user default pipe name.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Configuration bound to an explicit pipe name (tests and previews).
    #[must_use]
    pub fn at(pipe_name: impl Into<String>) -> Self {
        Self {
            pipe_name: Some(pipe_name.into()),
        }
    }

    /// Explicit pipe name, if any.
    #[must_use]
    pub fn pipe_name(&self) -> Option<&str> {
        self.pipe_name.as_deref()
    }
}

/// Engine-side IPC server bound to one pipe.
pub struct EngineServer {
    engine: Arc<Engine>,
    server: IpcServer,
}

impl EngineServer {
    /// Binds the server on the default per-user pipe for `engine`.
    ///
    /// # Errors
    ///
    /// Returns an [`IpcError`] when the pipe cannot be created or its name is
    /// invalid.
    pub fn bind(engine: Arc<Engine>) -> Result<Arc<Self>, IpcError> {
        Self::bind_with(engine, EngineServerConfig::new())
    }

    /// Binds the server using an explicit configuration.
    ///
    /// # Errors
    ///
    /// Returns an [`IpcError`] when the pipe cannot be created or its name is
    /// invalid.
    pub fn bind_with(
        engine: Arc<Engine>,
        config: EngineServerConfig,
    ) -> Result<Arc<Self>, IpcError> {
        let server_config = match config.pipe_name {
            Some(pipe) => ServerConfig::at(pipe),
            None => ServerConfig::new()?,
        };
        let logs = Arc::clone(engine.core().logs());
        let server_config = server_config.with_log(move |line| {
            logs.debug(line);
        });
        let server = IpcServer::bind(server_config)?;
        Ok(Arc::new(Self { engine, server }))
    }

    /// Pipe name this server is bound to.
    #[must_use]
    pub fn pipe_name(&self) -> &str {
        self.server.pipe_name()
    }

    /// Engine behind the server.
    #[must_use]
    pub fn engine(&self) -> &Arc<Engine> {
        &self.engine
    }

    /// Runs the blocking accept loop until shutdown is requested.
    ///
    /// Each accepted connection is served on its own thread; the loop returns
    /// after the Engine shutdown flag is set and the listener is closed.
    ///
    /// # Errors
    ///
    /// Returns an [`IpcError`] when the listener fails to accept a connection.
    pub fn run(self: &Arc<Self>) -> Result<(), IpcError> {
        let core = Arc::clone(self.engine.core());
        let mut handles: Vec<thread::JoinHandle<()>> = Vec::new();
        loop {
            if core.shutdown_requested() {
                break;
            }
            // Idle-quit watchdog (D5) and backend-initiated quit requests.
            self.engine.tick();
            // Reap finished connection threads so long-lived Engines do not
            // accumulate handles.
            handles.retain(|handle| !handle.is_finished());
            match self.server.accept(Some(POLL_INTERVAL)) {
                Ok(Some(connection)) => {
                    let engine = Arc::clone(&self.engine);
                    let logs = Arc::clone(core.logs());
                    let spawned = thread::Builder::new()
                        .name("dx-engine-conn".into())
                        .spawn(move || serve_connection(engine, connection));
                    match spawned {
                        Ok(handle) => handles.push(handle),
                        Err(err) => logs.warn(&format!("failed to spawn connection thread: {err}")),
                    }
                }
                Ok(None) => {}
                Err(err) => {
                    if core.shutdown_requested() {
                        break;
                    }
                    core.logs().warn(&format!("ipc accept failed: {err}"));
                    return Err(err);
                }
            }
        }
        self.server.shutdown();
        for handle in handles {
            let _ = handle.join();
        }
        Ok(())
    }

    /// Stops accepting new connections (the Engine shutdown path also does
    /// this when the accept loop exits).
    pub fn shutdown(&self) {
        self.server.shutdown();
    }
}

/// Serves one UI connection until it disconnects or the Engine shuts down.
///
/// Runs on the connection thread and returns when the connection is closed.
/// A separate writer thread forwards events from the Engine hub to the client.
pub fn serve_connection(engine: Arc<Engine>, connection: Arc<Connection>) {
    let subscription = engine.core().events().subscribe();
    let writer_connection = Arc::clone(&connection);
    let writer_cancel = Arc::clone(&connection);
    let writer = thread::Builder::new()
        .name("dx-engine-events".into())
        .spawn(move || {
            let mut seq: u64 = 0;
            loop {
                if writer_connection.is_closed() || subscription.is_closed() {
                    break;
                }
                let cancelled = || writer_cancel.is_closed();
                let Some(event) = subscription.next_event(POLL_INTERVAL, &cancelled) else {
                    continue;
                };
                seq += 1;
                let sent = Envelope::event(seq, &event)
                    .map_err(IpcError::Protocol)
                    .and_then(|envelope| writer_connection.send(&envelope));
                if sent.is_err() {
                    writer_connection.close();
                    break;
                }
            }
        })
        .ok();

    serve_requests(&engine, &connection);
    connection.close();
    if let Some(handle) = writer {
        let _ = handle.join();
    }
}

/// Request loop of one connection; stops on disconnect, protocol violation or
/// after the Engine accepted a shutdown request.
fn serve_requests(engine: &Arc<Engine>, connection: &Arc<Connection>) {
    let core = engine.core();
    let mut handshaken = false;
    let mut ui_attached = false;
    loop {
        if connection.is_closed() || core.shutdown_requested() {
            break;
        }
        match connection.recv_request(Some(POLL_INTERVAL)) {
            Ok(Some(inbound)) => {
                let request = inbound.request;
                let is_hello = matches!(request, Request::Hello(_));
                if !handshaken {
                    if !is_hello {
                        let response = Response::err(ProtocolError::invalid_argument(
                            "first request on a connection must be hello",
                        ));
                        let _ = send_response(connection, inbound.request_id, &response);
                        break;
                    }
                    handshaken = true;
                    let response = engine.handle(&request);
                    let incompatible = matches!(
                        &response.error,
                        Some(error) if error.code == ErrorCode::VersionIncompatible
                    );
                    let sent = send_response(connection, inbound.request_id, &response);
                    if incompatible || sent.is_err() {
                        break;
                    }
                    engine.ui_connected();
                    ui_attached = true;
                    continue;
                }
                if is_hello {
                    let response = Response::err(ProtocolError::invalid_argument(
                        "hello must be the first request on a connection",
                    ));
                    let _ = send_response(connection, inbound.request_id, &response);
                    break;
                }
                let draining = matches!(
                    core.lifecycle(),
                    EngineLifecycle::Draining
                        | EngineLifecycle::Stopping
                        | EngineLifecycle::Stopped
                );
                if draining {
                    let response = Response::err(ProtocolError::busy("engine is shutting down"));
                    if send_response(connection, inbound.request_id, &response).is_err() {
                        break;
                    }
                    continue;
                }
                let is_shutdown = matches!(request, Request::EngineShutdown(_));
                let response = engine.handle(&request);
                let sent = send_response(connection, inbound.request_id, &response);
                if sent.is_err() {
                    break;
                }
                if is_shutdown {
                    // The shutdown ack was sent: the Engine drains and exits,
                    // so this connection is closed. Other connections still
                    // open during the drain receive `busy` from the check
                    // above until the accept loop notices the shutdown.
                    break;
                }
            }
            Ok(None) => {}
            Err(IpcError::Disconnected) => break,
            Err(err) => {
                core.logs().debug(&format!("connection ended: {err}"));
                break;
            }
        }
    }
    if ui_attached {
        engine.ui_disconnected();
    }
}

/// Encodes and sends one response envelope, echoing the request id.
fn send_response(
    connection: &Arc<Connection>,
    request_id: u64,
    response: &Response,
) -> Result<(), IpcError> {
    let envelope = Envelope::response(request_id, response).map_err(IpcError::Protocol)?;
    connection.send(&envelope)
}
