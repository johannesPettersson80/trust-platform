//! The control server's `tls://` endpoint (specification 11, 6.8.0b): the listener, the TLS
//! handshake, and the hand-over of each connection whose handshake completed to the control
//! protocol that every other endpoint runs ([`serve_connection`]).
//!
//! Nothing a peer sends is read as a request before its handshake has completed, and a connection
//! whose handshake fails or does not finish in time is closed at once. The endpoint serves only a
//! state that requires the control token for every request, so that the role that rule 4 of 6.9.6
//! gives a network client without credentials never applies to it.

use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use rustls::{ServerConfig, ServerConnection, StreamOwned};
use trust_runtime_services::access::tls_client;

use crate::error::RuntimeError;

use super::transport::serve_connection;
use super::ControlState;

/// The longest that a peer may take to complete its handshake. A connection that is silent, or
/// that does not speak TLS, then holds no thread. A handshake takes one or two round trips.
const HANDSHAKE_WAIT: Duration = Duration::from_secs(10);

/// The wait after the listener failed to accept a connection, for example when the process has no
/// file descriptor left for it, before it accepts again.
const ACCEPT_RETRY_WAIT: Duration = Duration::from_millis(100);

fn control_error(message: &str) -> RuntimeError {
    RuntimeError::ControlError(message.into())
}

/// Binds `addr` and serves it with `tls`, and returns the address that is bound, with the port
/// that the operating system chose for port 0.
///
/// # Errors
/// There is no TLS, or `state` does not require the control token for every request, or the
/// address cannot be bound. A runtime whose configuration was loaded never gets the first two: the
/// configuration refuses a `tls://` endpoint without `[runtime.tls]` and `auth_token`.
pub(super) fn spawn(
    addr: &SocketAddr,
    tls: Option<Arc<ServerConfig>>,
    state: Arc<ControlState>,
) -> Result<SocketAddr, RuntimeError> {
    let config = tls.ok_or_else(|| {
        control_error("a tls:// control endpoint needs [runtime.tls] with a certificate and a key")
    })?;
    require_credentials(&state)?;
    let listener = TcpListener::bind(addr)
        .map_err(|err| RuntimeError::ControlError(format!("bind {addr}: {err}").into()))?;
    let bound = listener.local_addr().map_err(|err| {
        RuntimeError::ControlError(format!("bound address of {addr}: {err}").into())
    })?;
    thread::Builder::new()
        .name("control-tls".into())
        .spawn(move || accept_connections(&listener, &config, &state))
        .map_err(|err| {
            RuntimeError::ControlError(format!("start the control server of {addr}: {err}").into())
        })?;
    Ok(bound)
}

/// Fails closed: a `tls://` endpoint is served only while every request must carry the control
/// token or a pairing token. The state holds a control token, and `control_requires_auth` keeps
/// `config.set` from clearing it while the server runs.
fn require_credentials(state: &ControlState) -> Result<(), RuntimeError> {
    let has_token = state
        .auth_token
        .lock()
        .is_ok_and(|token| token.as_ref().is_some_and(|token| !token.is_empty()));
    if !has_token {
        return Err(control_error(
            "a tls:// control endpoint needs [runtime.control] auth_token",
        ));
    }
    if !state.control_requires_auth {
        return Err(control_error(
            "a tls:// control endpoint is served only where every request needs a credential",
        ));
    }
    Ok(())
}

fn accept_connections(
    listener: &TcpListener,
    config: &Arc<ServerConfig>,
    state: &Arc<ControlState>,
) {
    for connection in listener.incoming() {
        let Ok(stream) = connection else {
            thread::sleep(ACCEPT_RETRY_WAIT);
            continue;
        };
        let config = config.clone();
        let state = state.clone();
        // A thread that cannot be started drops its connection; the listener serves on.
        let _ = thread::Builder::new()
            .name("control-tls-client".into())
            .spawn(move || serve_client(stream, &config, &state));
    }
}

/// Serves one client, whose identity for the credential decision is `tls:<socket address>`: a loopback
/// address is this computer, and another is `trusted_tls_admin` for a request that acts as Admin
/// (specification 11, §6.9.5). The control protocol starts only when the handshake has completed.
fn serve_client(tcp: TcpStream, config: &Arc<ServerConfig>, state: &ControlState) {
    // A peer that is already gone has no address to name; no request of it can be served.
    let Ok(peer) = tcp.peer_addr() else {
        return;
    };
    let Some(stream) = complete_handshake(tcp, config) else {
        return;
    };
    serve_connection(stream, state, Some(&tls_client(peer)));
}

/// Completes the TLS handshake with the peer. A handshake that fails, or that does not complete
/// within [`HANDSHAKE_WAIT`], gives `None`, and its connection is closed when it is dropped, with
/// no request read. The stream that is returned waits for requests without a limit, as `tcp://`
/// does.
fn complete_handshake(
    mut tcp: TcpStream,
    config: &Arc<ServerConfig>,
) -> Option<StreamOwned<ServerConnection, TcpStream>> {
    tcp.set_read_timeout(Some(HANDSHAKE_WAIT)).ok()?;
    tcp.set_write_timeout(Some(HANDSHAKE_WAIT)).ok()?;
    let mut connection = ServerConnection::new(config.clone()).ok()?;
    while connection.is_handshaking() {
        connection.complete_io(&mut tcp).ok()?;
    }
    tcp.set_read_timeout(None).ok()?;
    tcp.set_write_timeout(None).ok()?;
    Some(StreamOwned::new(connection, tcp))
}
