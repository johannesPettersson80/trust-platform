//! The connection that every tool of truST opens to a runtime. truST has one control client, and a
//! tool reaches a runtime's `unix://`, `tcp://`, `tls://` or `serial://` endpoint through
//! [`ControlClient::open`] (specification 11, 6.8.0b, "One control client"): the connection waits
//! as its endpoint's kind gives, its response lines have the limit of 6.8.1, and a `tls://`
//! runtime's certificate is trusted by the client's rules (6.8.0b). [`ControlClient::send`] checks
//! each response as 6.8.1 states.

use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::PathBuf;
use std::time::Duration;

use serde_json::{json, Value};

use crate::{
    certificate_sum, known_runtimes, recorded_sum, ControlClient, ControlEndpoint, ControlError,
    Lender, RESPONSE_LINE_LIMIT,
};

/// How long a connection attempt to a runtime's socket on this computer waits: a `tcp://` endpoint
/// at a loopback address, or a `unix://` socket (specification 11, 6.8.1).
pub const LOCAL_CONNECT_WAIT: Duration = Duration::from_millis(500);

/// How long each read and write on a runtime's socket on this computer waits (specification 11,
/// 6.8.1).
pub const LOCAL_REPLY_WAIT: Duration = Duration::from_millis(750);

/// How long a connection to a chip's serial port, to a `tcp://` endpoint on another computer or to
/// a `tls://` endpoint waits to be made, and each of its reads and writes (specification 11, 6.8.1).
pub const REMOTE_WAIT: Duration = Duration::from_secs(5);

/// How long a client waits for the reply to `bytecode.reload`: 70 seconds for the change, which the
/// runtime answers within 65, five to take the program and sixty to commit it, and 120 more for the
/// install of the committed change on a computer with a program store, as long as a client waits
/// for `program.install` (specification 11, 6.7.1 and 6.8.1; specification 34 §11.3). A client that
/// gave up sooner would leave its user without the outcome of a change that may still apply.
pub const RELOAD_REPLY_WAIT: Duration = Duration::from_secs(190);

/// A connection that [`ControlClient::open`] could not make. It keeps the client's error, whose
/// kind tells a runtime that is not running from another failure (specification 11, 6.8.0a).
#[derive(Debug)]
pub struct ConnectFailed {
    /// The endpoint as it was given: `tcp://<address>`, `tls://<address>`, `unix://<path>` or
    /// `serial://<port>`.
    pub endpoint: String,
    /// Why the connection failed.
    pub error: ControlError,
}

impl fmt::Display for ConnectFailed {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "connect control endpoint {}: {}",
            self.endpoint, self.error
        )
    }
}

impl std::error::Error for ConnectFailed {}

impl ControlEndpoint {
    /// Whether the endpoint is a runtime's socket on this computer: a `unix://` socket, or a
    /// `tcp://` endpoint at a loopback address. A host name is not resolved to tell.
    #[must_use]
    pub fn is_local_socket(&self) -> bool {
        match self {
            Self::Tcp(address) => address
                .parse::<SocketAddr>()
                .is_ok_and(|address| address.ip().is_loopback()),
            #[cfg(unix)]
            Self::Unix(_) => true,
            Self::Tls(_) | Self::Serial(_) => false,
        }
    }

    /// How long a connection to the endpoint waits to be made, and then for each read and write:
    /// [`LOCAL_CONNECT_WAIT`] and [`LOCAL_REPLY_WAIT`] on a runtime's socket on this computer,
    /// [`REMOTE_WAIT`] for both on every other endpoint (specification 11, 6.8.1).
    #[must_use]
    pub fn waits(&self) -> (Duration, Duration) {
        if self.is_local_socket() {
            (LOCAL_CONNECT_WAIT, LOCAL_REPLY_WAIT)
        } else {
            (REMOTE_WAIT, REMOTE_WAIT)
        }
    }

    /// The endpoint as this computer reaches it (specification 11, 6.8.0b): a `tls://` endpoint on
    /// the unspecified address, a runtime's own endpoint that listens on every interface, at the
    /// loopback address of its family, `127.0.0.1` for `0.0.0.0` and `[::1]` for `[::]`; every
    /// other endpoint as it is written.
    #[must_use]
    pub fn reached_from_this_computer(&self) -> Self {
        if let Self::Tls(address) = self
            && let Some(loopback) = loopback_of_unspecified(address)
        {
            return Self::Tls(loopback.to_string());
        }
        self.clone()
    }

    /// The host and the port of a `tcp://` or `tls://` endpoint, the host without the brackets of
    /// an IPv6 address, which may also be written without them; `None` for another endpoint, or
    /// when the address names no host or no port (specification 11, 6.8.1).
    #[must_use]
    pub fn host_and_port(&self) -> Option<(&str, u16)> {
        let (Self::Tcp(address) | Self::Tls(address)) = self else {
            return None;
        };
        let (host, port) = match address.strip_prefix('[') {
            Some(bracketed) => {
                let (host, after) = bracketed.split_once(']')?;
                (host, after.strip_prefix(':')?)
            }
            None => address.rsplit_once(':')?,
        };
        let port = port.parse::<u16>().ok()?;
        (!host.is_empty()).then_some((host, port))
    }
}

/// The loopback address of the family of `address`, when `address` is a literal address on the
/// unspecified address, `0.0.0.0:<port>` or `[::]:<port>`: a runtime that listens on every
/// interface, which this computer reaches at loopback (specification 11, 6.8.0b).
pub(crate) fn loopback_of_unspecified(address: &str) -> Option<SocketAddr> {
    let socket = address.parse::<SocketAddr>().ok()?;
    let loopback = match socket.ip() {
        IpAddr::V4(ip) if ip.is_unspecified() => IpAddr::V4(Ipv4Addr::LOCALHOST),
        IpAddr::V6(ip) if ip.is_unspecified() => IpAddr::V6(Ipv6Addr::LOCALHOST),
        _ => return None,
    };
    Some(SocketAddr::new(loopback, socket.port()))
}

impl ControlClient {
    /// Opens a tool's connection to the runtime at `endpoint`; every request of the connection
    /// carries `auth`. The connection waits as long as [`ControlEndpoint::waits`] gives, and a
    /// response line may not be longer than [`RESPONSE_LINE_LIMIT`] (specification 11, 6.8.1).
    ///
    /// A `tls://` runtime's certificate is trusted by the client's rules (specification 11,
    /// 6.8.0b): the certificate whose SHA-256 sum is `cert_sha256`, the sum that the tool was given
    /// or that the runtime's endpoint file names; without one, the certificate whose sum truST's
    /// known runtimes record for the endpoint; else a certificate that the computer's trusted root
    /// certificates and the host name verify.
    ///
    /// # Errors
    /// The connection could not be made, or `cert_sha256` is given for an endpoint that is not a
    /// `tls://` one ([`ConnectFailed`]).
    pub fn open(
        endpoint: &ControlEndpoint,
        auth: Option<&str>,
        cert_sha256: Option<&str>,
    ) -> Result<Self, ConnectFailed> {
        Self::open_through(endpoint, auth, cert_sha256, Lender::folder())
    }

    /// [`Self::open`] for a tool that keeps the connection and lends it ([`Lender`]). It never
    /// borrows another program's connection (specification 34, PORT-05, "The client: a link that
    /// another program holds").
    ///
    /// # Errors
    /// As [`Self::open`].
    pub fn open_to_lend(
        endpoint: &ControlEndpoint,
        auth: Option<&str>,
        cert_sha256: Option<&str>,
    ) -> Result<Self, ConnectFailed> {
        Self::open_through(endpoint, auth, cert_sha256, None)
    }

    /// [`Self::open`], borrowing the connection of a program that lends it through a file in the
    /// folder `links`, when there is a folder.
    pub(crate) fn open_through(
        endpoint: &ControlEndpoint,
        auth: Option<&str>,
        cert_sha256: Option<&str>,
        links: Option<PathBuf>,
    ) -> Result<Self, ConnectFailed> {
        let failed = |error| ConnectFailed {
            endpoint: endpoint.to_string(),
            error,
        };
        let (connect_wait, reply_wait) = endpoint.waits();
        let pinned = match cert_sha256 {
            Some(sum) => Some(certificate_sum(endpoint, sum).map_err(failed)?),
            None => recorded_sum(endpoint, known_runtimes::path().as_deref()),
        };
        let client =
            Self::connect_through(endpoint, auth, connect_wait, pinned, links).map_err(failed)?;
        client.set_timeout(reply_wait).map_err(failed)?;
        Ok(client.with_response_limit(RESPONSE_LINE_LIMIT))
    }

    /// Sends `request`, a request object with its `type` and, when it has them, `params`, and
    /// returns the whole response object. The reply to `bytecode.reload` is awaited for
    /// [`RELOAD_REPLY_WAIT`], and the connection's own wait holds again for the next request, so
    /// that a connection that a tool keeps waits a reload's time only for a reload. The response
    /// must carry this request's id: a missing, noninteger or other id is a protocol failure
    /// (specification 11, 6.8.1). An `id` or `auth` in `request` is not sent: the client numbers
    /// the requests of its connection and sends the token that it was opened with.
    ///
    /// # Errors
    /// The request has no `type`, the exchange failed, or the response does not carry the
    /// request's id.
    pub fn send(&mut self, request: &Value) -> Result<Value, ControlError> {
        self.send_with_long_replies(request, &["bytecode.reload"])
    }

    /// Sends the `request` of another program, to which this connection is lent ([`Lender`]), with
    /// the `auth` that it carries or none, and returns the whole response object under the
    /// request's own id. The replies to `program.install` and `firmware.install` are awaited as
    /// long as the one to `bytecode.reload`. A request that the client refuses, such as one longer
    /// than the link's frame, is answered with the refusal, as the runtime answers one (specification
    /// 34, PORT-05, "The client: a link that another program holds").
    ///
    /// # Errors
    /// As [`Self::send`].
    pub fn relay(&mut self, request: &Value) -> Result<Value, ControlError> {
        let auth = request.get("auth").and_then(Value::as_str);
        let own = std::mem::replace(&mut self.auth, auth.map(str::to_owned));
        let sent = self.send_with_long_replies(
            request,
            &["bytecode.reload", "program.install", "firmware.install"],
        );
        self.auth = own;
        let mut response = match sent {
            Err(ControlError::Refused { error, .. }) => json!({ "ok": false, "error": error }),
            sent => sent?,
        };
        response["id"] = request.get("id").cloned().unwrap_or_default();
        Ok(response)
    }

    /// [`Self::send`], awaiting the reply to a request of one of the operations `long` for
    /// [`RELOAD_REPLY_WAIT`].
    fn send_with_long_replies(
        &mut self,
        request: &Value,
        long: &[&str],
    ) -> Result<Value, ControlError> {
        let kind = request
            .get("type")
            .and_then(Value::as_str)
            .ok_or_else(|| ControlError::transport("control request missing string 'type'"))?;
        let params = request.get("params").cloned();
        let id = self.next_id();
        let response = if long.contains(&kind) {
            let own_wait = self.timeout.get();
            self.set_timeout(RELOAD_REPLY_WAIT)?;
            let response = self.exchange(kind, params);
            let restored = own_wait.map_or(Ok(()), |wait| self.set_timeout(wait));
            let response = response?;
            restored?;
            response
        } else {
            self.exchange(kind, params)?
        };
        if response.get("id").and_then(Value::as_u64) != Some(id) {
            return Err(ControlError::transport(format!(
                "control response id is missing or does not match request id {id}"
            )));
        }
        Ok(response)
    }
}
