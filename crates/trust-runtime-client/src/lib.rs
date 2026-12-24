//! The runtime's control endpoint: one JSON object per line each way (runtime protocol annex,
//! E0.1). Inline values and Control Studio share this client.
//!
//! # Example
//!
//! Ask a running runtime for its status. A `tcp://` endpoint needs the runtime's control token,
//! which this reads from `TRUST_CTL_TOKEN` as `trust-dev` does (specification 22). The example
//! needs a runtime, so its test compiles it and does not run it:
//!
//! ```no_run
//! use std::time::Duration;
//!
//! use trust_runtime_client::{ControlClient, ControlEndpoint};
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let endpoint = ControlEndpoint::parse("tcp://127.0.0.1:9000").ok_or("not an endpoint")?;
//! let token = std::env::var("TRUST_CTL_TOKEN").ok();
//! let mut client = ControlClient::connect(&endpoint, token.as_deref(), Duration::from_secs(2))?;
//! let status = client.request("status", None)?;
//! println!("{status:#}");
//! # Ok(())
//! # }
//! ```

use std::cell::Cell;
use std::fmt;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
#[cfg(unix)]
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;
use serde_json::Value;

mod connection;
mod data_folder;
mod lent_link;
mod long_reply;
mod serial_access;
mod serial_port;
mod target_status;
mod tls;
mod transport;

pub use connection::{
    ConnectFailed, LOCAL_CONNECT_WAIT, LOCAL_REPLY_WAIT, RELOAD_REPLY_WAIT, REMOTE_WAIT,
};
pub use data_folder::data_folder;
pub use lent_link::Lender;
pub use serial_port::{SerialLine, SerialStream, SERIAL_FRAME_BYTES};
pub use target_status::{probe, ProbeTimeouts, TargetProbe, UnknownCertificate};
pub use tls::{certificate_sha256, parse_certificate_sha256};
pub use transport::ByteStream;

pub mod device;
pub mod diagnose;
pub mod known_runtimes;
pub mod project_files;
pub mod replay;
pub mod trace;
pub mod traffic;
pub mod version;
pub use version::VersionAdvice;

#[cfg(test)]
mod client_tests;
#[cfg(test)]
mod connection_tests;
#[cfg(test)]
mod device_tests;
#[cfg(test)]
mod diagnose_tests;
#[cfg(test)]
mod fake_chip;
#[cfg(test)]
mod fake_runtime;
#[cfg(test)]
mod framed_link_tests;
#[cfg(test)]
mod lent_link_tests;
#[cfg(test)]
mod project_files_tests;
#[cfg(test)]
mod replay_tests;
#[cfg(test)]
mod serial_port_tests;
#[cfg(test)]
mod tls_tests;
#[cfg(test)]
mod trace_tests;
#[cfg(test)]
mod traffic_tests;

/// The longest response line, newline included, that the command line and the Devices panel
/// read: 1 MiB (specification 11, 6.8.1). A client that reads bulk results, such as a test run's
/// samples, sets its own limit or none.
pub const RESPONSE_LINE_LIMIT: usize = 1024 * 1024;

/// The most text that a client skips on a chip's port while it waits for a reply (specification
/// 34, PORT-05, "The client: one request in flight"): 64 KiB.
const SKIPPED_TEXT_LIMIT: usize = 64 * 1024;

/// The start of every reply line, which the runtime writes with its `id` first.
const REPLY_START: &[u8] = br#"{"id":"#;

/// Where a runtime listens for control requests: `tcp://host:port`, `tls://host:port` for a
/// runtime on another computer, `unix:///absolute/path`, or, for a chip on a cable,
/// `serial:///dev/ttyACM0` (`serial://COM5` on Windows).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ControlEndpoint {
    /// A TCP address.
    Tcp(String),
    /// A host name or an address and a port, reached over TLS (specification 11, 6.8.0b).
    Tls(String),
    /// A Unix socket.
    #[cfg(unix)]
    Unix(std::path::PathBuf),
    /// A serial port by the name the operating system gives it: a chip's USB serial port
    /// (specification 34, PORT-05).
    Serial(String),
}

impl ControlEndpoint {
    /// Reads an endpoint; the scheme is exact and the address is not empty. A serial port is an
    /// absolute path on Unix, and any name that is not empty elsewhere (`COM5`).
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        if let Some(rest) = text.strip_prefix("tcp://") {
            let rest = rest.trim();
            return (!rest.is_empty()).then(|| Self::Tcp(rest.to_string()));
        }
        if let Some(rest) = text.strip_prefix("tls://") {
            let rest = rest.trim();
            return (!rest.is_empty()).then(|| Self::Tls(rest.to_string()));
        }
        #[cfg(unix)]
        if let Some(rest) = text.strip_prefix("unix://") {
            let path = std::path::Path::new(rest.trim());
            return (!path.as_os_str().is_empty() && path.is_absolute())
                .then(|| Self::Unix(path.to_path_buf()));
        }
        if let Some(rest) = text.strip_prefix("serial://") {
            let name = rest.trim();
            #[cfg(unix)]
            let valid = std::path::Path::new(name).is_absolute();
            #[cfg(not(unix))]
            let valid = !name.is_empty();
            return valid.then(|| Self::Serial(name.to_string()));
        }
        None
    }
}

impl fmt::Display for ControlEndpoint {
    /// The endpoint as [`ControlEndpoint::parse`] reads it: `tcp://<address>`,
    /// `tls://<address>`, `unix://<path>` or `serial://<port>`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Tcp(address) => write!(f, "tcp://{address}"),
            Self::Tls(address) => write!(f, "tls://{address}"),
            #[cfg(unix)]
            Self::Unix(path) => write!(f, "unix://{}", path.display()),
            Self::Serial(name) => write!(f, "serial://{name}"),
        }
    }
}

/// Why a control request has no result.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ControlError {
    /// The endpoint could not be reached, or the connection failed.
    #[error("{message}")]
    Transport {
        /// What failed, as the operating system or the client words it.
        message: String,
        /// The kind of the operating system's error when an I/O call failed, so that a caller can
        /// tell a connection that broke off, which it may ask again, from one that was never made.
        kind: Option<std::io::ErrorKind>,
    },
    /// The runtime refused the request (annex E0.4).
    #[error("{error}")]
    Refused {
        /// The runtime's text, naming the failed check.
        error: String,
        /// The refusal code; absent for a refused `config.set`.
        code: Option<String>,
        /// What the refusal names for a tool, such as the points of `links_unfit`
        /// (specification 11 §6.7.1).
        result: Option<Value>,
    },
    /// The answer is not a control response.
    #[error("the runtime's answer is not a control response: {0}")]
    Malformed(String),
}

impl ControlError {
    /// A transport failure that the client words itself, without an operating-system error.
    #[must_use]
    pub fn transport(message: impl Into<String>) -> Self {
        Self::Transport {
            message: message.into(),
            kind: None,
        }
    }

    /// The transport failure of an I/O call that failed with `error`, keeping its kind.
    #[must_use]
    pub fn io(error: &std::io::Error) -> Self {
        Self::Transport {
            message: error.to_string(),
            kind: Some(error.kind()),
        }
    }

    /// The kind of the operating system's error of a transport failure, when an I/O call failed.
    #[must_use]
    pub fn io_kind(&self) -> Option<std::io::ErrorKind> {
        match self {
            Self::Transport { kind, .. } => *kind,
            Self::Refused { .. } | Self::Malformed(_) => None,
        }
    }

    /// Whether the connection broke off, or nobody takes a new one, as when the runtime stops or starts at
    /// that moment. A wait that ran out does not say so: the runtime can be there and need longer.
    #[must_use]
    pub fn broke_off(&self) -> bool {
        use std::io::ErrorKind::{
            BrokenPipe, ConnectionAborted, ConnectionRefused, ConnectionReset, NotConnected,
            NotFound, UnexpectedEof,
        };
        // A local socket is a file, which goes with its runtime.
        matches!(
            self.io_kind(),
            Some(
                BrokenPipe
                    | ConnectionAborted
                    | ConnectionRefused
                    | ConnectionReset
                    | NotConnected
                    | NotFound
                    | UnexpectedEof
            )
        )
    }

    /// Whether the runtime does not know the request, as a chip or one with an older truST does not
    /// know them all: it refuses an `unsupported request`, some with the request's name behind these
    /// words. Every other refusal says that something is wrong with this one.
    #[must_use]
    pub fn is_unsupported(&self) -> bool {
        matches!(self, Self::Refused { error, .. } if error.trim_start().starts_with("unsupported request"))
    }

    /// The credential failure that a refusal names by its code (specification 11, 6.9.6):
    /// `missing_auth_token` or `invalid_auth_token`. Every other refusal and every other error
    /// give `None`; the runtime's text is never read.
    #[must_use]
    pub fn auth_failure(&self) -> Option<AuthFailure> {
        let Self::Refused {
            code: Some(code), ..
        } = self
        else {
            return None;
        };
        match code.as_str() {
            "missing_auth_token" => Some(AuthFailure::Missing),
            "invalid_auth_token" => Some(AuthFailure::Rejected),
            _ => None,
        }
    }
}

/// How a runtime refused a request's credentials.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthFailure {
    /// The runtime requires a token, and the request carried none.
    Missing,
    /// The runtime does not accept the token that the request carried.
    Rejected,
}

/// A connection to a runtime's control endpoint.
#[derive(Debug)]
pub struct ControlClient {
    seq: u64,
    reader: BufReader<Box<dyn ByteStream>>,
    // Drop after the reader closes its OS handle, including on a failed request.
    _serial_access: Option<serial_access::Access>,
    auth: Option<String>,
    response_limit: Option<usize>,
    /// Where the client connected and how long it waits, so that it connects again when a device
    /// answers the first request that another client holds its connection; none for a stream that
    /// the caller connected.
    endpoint: Option<(ControlEndpoint, Duration)>,
    /// The SHA-256 sum of the one certificate that a `tls://` endpoint is trusted to present: 64
    /// lowercase hexadecimal digits; none for a client that verifies the certificate against the
    /// computer's roots, and for every other endpoint.
    pinned_certificate: Option<String>,
    /// The folder with the files of the links that other programs lend ([`Lender`]), where the
    /// client asks when another program has the device; none for a client that never borrows one.
    links: Option<PathBuf>,
    /// The endpoint as the client's errors name it: the one it connected to, or the one that the
    /// caller who connected the stream gave ([`Self::with_endpoint_name`]).
    endpoint_name: Option<String>,
    /// Whether a request has been written on the connection: only its first request is sent again
    /// to a busy device.
    sent: bool,
    /// Whether [`Self::version_check`] runs: its requests take [`VERSION_CHECK_ID`] and leave the
    /// numbering as it is.
    checking_version: bool,
    /// How long each read and write waits, when the client set it: named when the wait runs out.
    timeout: Cell<Option<Duration>>,
}

/// The id of the version check, the `status` request with which a tool reads the runtime's truST
/// version before the requests it was asked for (specification 34 TARGET-05). The requests after it
/// are numbered from 1, as on any connection, so that a command's request keeps `id = 1`
/// (specification 11, 6.8.1).
pub const VERSION_CHECK_ID: u64 = 0;

/// The `error_code` of a device that serves one control connection at a time while another client
/// holds it (specification 34 PORT-06).
const SERVER_BUSY: &str = "server_busy";

/// The waits before the client connects again after a first request answered [`SERVER_BUSY`]: a
/// device frees its connection a moment after its client closes it, later while it stops a program
/// and saves its retained values, so the client tries again for about a second and a half before it
/// reports the busy device (specification 34 PORT-06).
const BUSY_WAITS: [Duration; 5] = [
    Duration::from_millis(50),
    Duration::from_millis(100),
    Duration::from_millis(200),
    Duration::from_millis(400),
    Duration::from_millis(800),
];

impl ControlClient {
    /// Connects to `endpoint`; every read and write waits at most `timeout`. A blank `auth` is
    /// never sent as a credential.
    ///
    /// A serial endpoint opens the port without resetting the chip (specification 34, PORT-05,
    /// "The client: opening the port").
    ///
    /// A `tls://` endpoint is reached over TLS (specification 11, 6.8.0b). When truST's known
    /// runtimes record a certificate sum for the endpoint ([`known_runtimes`]), the client trusts
    /// exactly that certificate, as [`Self::connect_pinned`] does; otherwise it verifies the
    /// certificate against the computer's root certificates and the host name, as HTTPS does.
    ///
    /// # Errors
    /// The endpoint cannot be reached, or the connection failed.
    pub fn connect(
        endpoint: &ControlEndpoint,
        auth: Option<&str>,
        timeout: Duration,
    ) -> Result<Self, ControlError> {
        Self::connect_known(endpoint, auth, timeout, known_runtimes::path().as_deref())
    }

    /// [`Self::connect`] with the known runtimes of the file `known`, or none.
    fn connect_known(
        endpoint: &ControlEndpoint,
        auth: Option<&str>,
        timeout: Duration,
        known: Option<&Path>,
    ) -> Result<Self, ControlError> {
        let pinned = recorded_sum(endpoint, known);
        Self::connect_through(endpoint, auth, timeout, pinned, Lender::folder())
    }

    /// Connects to a `tls://` endpoint and trusts exactly the certificate whose DER bytes have the
    /// SHA-256 sum `cert_sha256`, 64 hexadecimal digits compared without case, and checks nothing
    /// else of it, as a self-signed certificate needs. The handshake signature is still verified
    /// against that certificate's key. Any other certificate is refused with `the runtime's
    /// certificate is <sum>, not the expected <sum>; check the computer before you trust it`
    /// (specification 11, 6.8.0b). The sum is kept for the connections that the client makes again.
    ///
    /// # Errors
    /// `cert_sha256` is not 64 hexadecimal digits, `endpoint` is not a `tls://` endpoint (a sum
    /// pins nothing on another one, and a connection without TLS that looked pinned would deceive
    /// its caller), or as [`Self::connect`].
    pub fn connect_pinned(
        endpoint: &ControlEndpoint,
        auth: Option<&str>,
        timeout: Duration,
        cert_sha256: &str,
    ) -> Result<Self, ControlError> {
        let sum = certificate_sum(endpoint, cert_sha256)?;
        Self::connect_through(endpoint, auth, timeout, Some(sum), Lender::folder())
    }

    /// Connects to `endpoint`, trusting exactly the certificate with the sum `pinned_certificate`
    /// when there is one, and borrowing the connection of a program that lends it through a file in
    /// the folder `links` when another program has the device.
    fn connect_through(
        endpoint: &ControlEndpoint,
        auth: Option<&str>,
        timeout: Duration,
        pinned_certificate: Option<String>,
        links: Option<PathBuf>,
    ) -> Result<Self, ControlError> {
        let access = match endpoint {
            ControlEndpoint::Serial(name) => Some(
                serial_access::Access::acquire(name, timeout)
                    .map_err(|error| ControlError::io(&error))?,
            ),
            _ => None,
        };
        let pin = pinned_certificate.as_deref();
        let stream = open_stream(endpoint, timeout, pin, links.as_deref())?;
        let mut client = Self::with_stream(stream, auth, access);
        client.endpoint = Some((endpoint.clone(), timeout));
        client.pinned_certificate = pinned_certificate;
        client.links = links;
        client.endpoint_name = Some(endpoint.to_string());
        client.timeout.set(Some(timeout));
        Ok(client)
    }

    /// A client over `stream`, any [`ByteStream`]: a socket that the caller connected, a serial
    /// port set up by [`SerialStream::new`], or a test's. A blank `auth` is never sent as a
    /// credential.
    #[must_use]
    pub fn from_stream(stream: impl ByteStream + 'static, auth: Option<&str>) -> Self {
        Self::with_stream(Box::new(stream), auth, None)
    }

    fn with_stream(
        stream: Box<dyn ByteStream>,
        auth: Option<&str>,
        access: Option<serial_access::Access>,
    ) -> Self {
        Self {
            seq: 1,
            reader: BufReader::new(stream),
            _serial_access: access,
            auth: auth
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string),
            response_limit: None,
            endpoint: None,
            pinned_certificate: None,
            links: None,
            endpoint_name: None,
            sent: false,
            checking_version: false,
            timeout: Cell::new(None),
        }
    }

    /// Names `endpoint`, as it was given (`tcp://127.0.0.1:5500`), in the errors of a client over a
    /// stream that the caller connected, as [`Self::connect`] names its own (specification 11
    /// §6.8.1). The client still connects no second time.
    #[must_use]
    pub fn with_endpoint_name(mut self, endpoint: impl Into<String>) -> Self {
        self.endpoint_name = Some(endpoint.into());
        self
    }

    /// Refuses as malformed every following response line longer than `bytes`, newline included,
    /// and every reply that the runtime holds whole (specification 34, PORT-05) and that would be
    /// longer as a line. Without it a response line has no length limit.
    #[must_use]
    pub fn with_response_limit(mut self, bytes: usize) -> Self {
        self.response_limit = Some(bytes);
        self
    }

    /// Waits at most `timeout` for each read and write of the following requests.
    ///
    /// # Errors
    /// The connection refuses the setting, for example for a zero `timeout`.
    pub fn set_timeout(&self, timeout: Duration) -> Result<(), ControlError> {
        self.reader
            .get_ref()
            .set_timeout(timeout)
            .map_err(|error| ControlError::io(&error))?;
        self.timeout.set(Some(timeout));
        Ok(())
    }

    /// The id of the next request: the client numbers the requests of its connection from 1.
    #[must_use]
    pub fn next_id(&self) -> u64 {
        self.seq
    }

    /// Sends one request of operation `kind` and waits for its answer.
    ///
    /// # Errors
    /// The connection failed, the runtime refused, or the answer is malformed.
    pub fn request(&mut self, kind: &str, params: Option<Value>) -> Result<Value, ControlError> {
        let response = self.exchange(kind, params)?;
        result_of(response, kind)
    }

    /// Sends one request of operation `kind` and returns the whole response object: `id`, `ok`
    /// and, as the runtime wrote them, `result`, `error`, `error_code` and `audit_id`. A refusal
    /// is a response here, not an error; [`Self::request`] turns it into one.
    ///
    /// A reply that the runtime holds whole because it is longer than the link's frame is read
    /// with `transfer.get`, checked against its SHA-256 and returned as if it had come in one line
    /// (specification 34, PORT-05, "The client: a reply longer than the frame").
    ///
    /// # Errors
    /// The connection failed, the request is longer than the link's frame, or the answer is not a
    /// response object of this request.
    pub fn exchange(&mut self, kind: &str, params: Option<Value>) -> Result<Value, ControlError> {
        let id = self.request_id();
        let response = self.round_trip(kind, params)?;
        let Some(head) = long_reply::head_of(&response)? else {
            return Ok(response);
        };
        let reply = self.read_held(kind, &head)?;
        check_id(&reply, kind, id)?;
        Ok(reply)
    }

    /// Asks for the runtime's `status`, from which a tool reads the runtime's truST version
    /// (specification 34 TARGET-05), as request [`VERSION_CHECK_ID`], and returns the whole
    /// response object as [`Self::exchange`] does. The requests after it are numbered from 1 as on
    /// any connection, so that a command's request keeps `id = 1` (specification 11, 6.8.1); the
    /// `transfer.get` requests that read a reply the runtime holds whole take
    /// [`VERSION_CHECK_ID`] too.
    ///
    /// # Errors
    /// As [`Self::exchange`].
    pub fn version_check(&mut self) -> Result<Value, ControlError> {
        self.checking_version = true;
        let status = self.exchange("status", None);
        self.checking_version = false;
        status
    }

    /// The id of the request about to be written: [`VERSION_CHECK_ID`] while the version check
    /// runs, else the connection's next number.
    fn request_id(&self) -> u64 {
        if self.checking_version {
            VERSION_CHECK_ID
        } else {
            self.seq
        }
    }

    /// Writes one request and reads the line that answers it, and checks that the answer is this
    /// request's. One request is in flight at a time. A device that another client holds answers a
    /// connection's first request [`SERVER_BUSY`] and closes the connection: the client sends the
    /// request again on the connection of a program that lends it, else on a new one after each of
    /// the [`BUSY_WAITS`], and returns the busy answer when the device stays busy.
    fn round_trip(&mut self, kind: &str, params: Option<Value>) -> Result<Value, ControlError> {
        let id = self.request_id();
        let line = self.request_line(id, kind, params)?;
        if !self.checking_version {
            self.seq = self.seq.saturating_add(1);
        }
        let first_on_connection = !self.sent;
        self.sent = true;
        let mut response = self.send_line(&line, kind)?;
        check_id(&response, kind, id)?;
        if first_on_connection && let Some((endpoint, timeout)) = self.endpoint.clone() {
            for wait in BUSY_WAITS {
                if !refused_as_busy(&response) {
                    break;
                }
                let links = self.links.as_deref();
                let stream = if let Some(lent) = lent_link::borrowed(links, &endpoint, timeout) {
                    lent
                } else {
                    std::thread::sleep(wait);
                    let pin = self.pinned_certificate.as_deref();
                    open_stream(&endpoint, timeout, pin, links)?
                };
                self.reader = BufReader::new(stream);
                // The new connection waits as long as the one that it replaces, for a reply that
                // is awaited longer than the connection is opened (specification 11, 6.8.1).
                if let Some(wait) = self.timeout.get() {
                    self.reader
                        .get_ref()
                        .set_timeout(wait)
                        .map_err(|error| ControlError::io(&error))?;
                }
                response = self.send_line(&line, kind)?;
                check_id(&response, kind, id)?;
            }
        }
        Ok(response)
    }

    /// Writes the request `line` and reads the response to it.
    fn send_line(&mut self, line: &str, kind: &str) -> Result<Value, ControlError> {
        let written = {
            let stream = self.reader.get_mut();
            stream
                .write_all(line.as_bytes())
                .and_then(|()| stream.flush())
        };
        written.map_err(|error| self.link_error(&error))?;
        self.read_response(kind)
    }

    /// The error of a read or write that failed with `error`. A wait that ran out is named with the
    /// endpoint and the wait on every system, as a serial port names its own (specification 11
    /// §6.8.1): the operating system's words differ, and Unix gives `Resource temporarily
    /// unavailable`. A serial port's error already names its wait and is kept as it is.
    fn link_error(&self, error: &std::io::Error) -> ControlError {
        let ran_out = matches!(
            error.kind(),
            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
        );
        if !ran_out || error.get_ref().is_some() {
            return ControlError::io(error);
        }
        let from = self
            .endpoint_name
            .as_ref()
            .map(|endpoint| format!(" from {endpoint}"))
            .unwrap_or_default();
        let within = self
            .timeout
            .get()
            .map(|timeout| format!(" within {} ms", timeout.as_millis()))
            .unwrap_or_default();
        ControlError::Transport {
            message: format!("no response{from}{within}"),
            kind: Some(std::io::ErrorKind::TimedOut),
        }
    }

    /// The request as one line with its line end. A request longer than the link's frame is
    /// refused here, before any byte is written (specification 34, PORT-05).
    fn request_line(
        &self,
        id: u64,
        kind: &str,
        params: Option<Value>,
    ) -> Result<String, ControlError> {
        let mut payload = serde_json::Map::new();
        payload.insert("id".to_string(), Value::from(id));
        payload.insert("type".to_string(), Value::from(kind));
        if let Some(params) = params {
            payload.insert("params".to_string(), params);
        }
        if let Some(auth) = &self.auth {
            payload.insert("auth".to_string(), Value::from(auth.clone()));
        }
        let mut line = Value::Object(payload).to_string();
        if let Some(frame) = self.reader.get_ref().frame_bytes()
            && line.len() > frame
        {
            return Err(ControlError::Refused {
                error: format!("invalid request: request longer than {frame} bytes"),
                code: None,
                result: None,
            });
        }
        line.push('\n');
        Ok(line)
    }

    /// Reads the response object. On a link with a frame, the first line that holds a response
    /// is it; the text before it on the port is skipped (specification 34, PORT-05, "The client:
    /// one request in flight").
    fn read_response(&mut self, kind: &str) -> Result<Value, ControlError> {
        let framed = self.reader.get_ref().frame_bytes().is_some();
        let mut skipped = 0_usize;
        loop {
            let line = self.read_line(kind)?;
            if !framed {
                let response: Value = serde_json::from_slice(&line)
                    .map_err(|error| ControlError::Malformed(error.to_string()))?;
                return if response.is_object() {
                    Ok(response)
                } else {
                    Err(ControlError::Malformed(format!(
                        "the answer to {kind} is not a JSON object"
                    )))
                };
            }
            if let Some(response) = response_in(&line) {
                return Ok(response);
            }
            skipped += line.len();
            if skipped >= SKIPPED_TEXT_LIMIT {
                return Err(ControlError::Malformed(format!(
                    "the port does not speak the control protocol: {SKIPPED_TEXT_LIMIT} bytes \
                     of text came before any answer to {kind}"
                )));
            }
        }
    }

    /// Reads one line with its line end, no longer than the limits allow. A line that the end of
    /// the connection cuts before its line end is no answer (specification 11 §6.8.1: the response
    /// ends with a newline).
    fn read_line(&mut self, kind: &str) -> Result<Vec<u8>, ControlError> {
        let limit = self.line_limit();
        let mut line = Vec::new();
        let read = match limit {
            // Reading one byte past the limit shows that the line is longer.
            Some(limit) => (&mut self.reader)
                .take(u64::try_from(limit).unwrap_or(u64::MAX).saturating_add(1))
                .read_until(b'\n', &mut line),
            None => self.reader.read_until(b'\n', &mut line),
        }
        .map_err(|error| self.link_error(&error))?;
        if read == 0 {
            return Err(ControlError::Transport {
                message: "the runtime closed the connection".into(),
                kind: Some(std::io::ErrorKind::UnexpectedEof),
            });
        }
        if let Some(limit) = limit
            && line.len() > limit
        {
            return Err(ControlError::Malformed(format!(
                "the answer to {kind} is longer than {limit} bytes"
            )));
        }
        if line.last() != Some(&b'\n') {
            return Err(ControlError::Malformed(format!(
                "the answer to {kind} ends before its line end"
            )));
        }
        Ok(line)
    }

    /// The longest line to read, newline included: the caller's limit, and a link's frame with its
    /// line end.
    fn line_limit(&self) -> Option<usize> {
        let frame = self
            .reader
            .get_ref()
            .frame_bytes()
            .map(|frame| frame.saturating_add(1));
        match (self.response_limit, frame) {
            (Some(limit), Some(frame)) => Some(limit.min(frame)),
            (limit, frame) => limit.or(frame),
        }
    }
}

/// The response object that `line` holds: the whole line, or, when text comes before it, the line
/// from its first `{"id":` (the boot loader's last line can lack its line end, and the reply
/// follows it). `None` for a line that holds none.
fn response_in(line: &[u8]) -> Option<Value> {
    let object = |bytes: &[u8]| {
        serde_json::from_slice::<Value>(bytes)
            .ok()
            .filter(Value::is_object)
    };
    object(line).or_else(|| {
        let start = line
            .windows(REPLY_START.len())
            .position(|window| window == REPLY_START)?;
        object(&line[start..])
    })
}

/// The sum that the known runtimes of the file `known` record for a `tls://` `endpoint` as it was
/// given; for a runtime on every interface, which is reached at loopback, else the sum that they
/// record for the loopback endpoint (specification 11, 6.8.0b).
fn recorded_sum(endpoint: &ControlEndpoint, known: Option<&Path>) -> Option<String> {
    let (ControlEndpoint::Tls(_), Some(file)) = (endpoint, known) else {
        return None;
    };
    known_runtimes::recorded_in(file, &endpoint.to_string()).or_else(|| {
        let reached = endpoint.reached_from_this_computer();
        (reached != *endpoint)
            .then(|| known_runtimes::recorded_in(file, &reached.to_string()))
            .flatten()
    })
}

/// `cert_sha256` as the sum that pins the certificate of `endpoint`, a `tls://` one.
fn certificate_sum(endpoint: &ControlEndpoint, cert_sha256: &str) -> Result<String, ControlError> {
    let sum = parse_certificate_sha256(cert_sha256)
        .ok_or_else(|| ControlError::transport("a certificate sum is 64 hexadecimal digits"))?;
    if !matches!(endpoint, ControlEndpoint::Tls(_)) {
        return Err(ControlError::transport(format!(
            "a certificate sum pins the certificate of a tls:// endpoint, and {endpoint} has none"
        )));
    }
    Ok(sum)
}

/// The stream of a new connection to `endpoint`, whose reads and writes wait at most `timeout`.
/// `pinned_certificate` is the sum that a `tls://` endpoint's certificate must have, when the
/// caller pinned one, and `links` the folder with the files of the links that other programs lend.
fn open_stream(
    endpoint: &ControlEndpoint,
    timeout: Duration,
    pinned_certificate: Option<&str>,
    links: Option<&Path>,
) -> Result<Box<dyn ByteStream>, ControlError> {
    let transport = |error: std::io::Error| ControlError::io(&error);
    Ok(match endpoint {
        ControlEndpoint::Tcp(address) => {
            let socket = resolve_socket_addr(address).ok_or_else(|| {
                ControlError::transport(format!("{address} is not a socket address"))
            })?;
            let stream = TcpStream::connect_timeout(&socket, timeout).map_err(transport)?;
            stream.set_timeout(timeout).map_err(transport)?;
            Box::new(stream)
        }
        ControlEndpoint::Tls(address) => tls::open(address, timeout, pinned_certificate)?,
        #[cfg(unix)]
        ControlEndpoint::Unix(path) => {
            let stream = UnixStream::connect(path).map_err(transport)?;
            stream.set_timeout(timeout).map_err(transport)?;
            Box::new(stream)
        }
        ControlEndpoint::Serial(name) => lent_link::opened(links, endpoint, timeout, || {
            serial_port::open(name, timeout)
        })
        .map_err(|error| ControlError::Transport {
            message: format!("cannot open the serial port {name}: {error}"),
            kind: Some(error.kind()),
        })?,
    })
}

/// Whether `response` refuses its request because another client holds the device: `ok` false and
/// the code `server_busy` (specification 34 PORT-06).
fn refused_as_busy(response: &Value) -> bool {
    response.get("ok") == Some(&Value::Bool(false))
        && response.get("error_code").and_then(Value::as_str) == Some(SERVER_BUSY)
}

/// Checks that `response` answers request `id`. The runtime answers with the request's id (E0.1).
/// An answer with another id belongs to another request, such as one that timed out earlier on
/// this connection. An answer without an id is taken as this one's: a connection carries one
/// request at a time.
fn check_id(response: &Value, kind: &str, id: u64) -> Result<(), ControlError> {
    match response.get("id") {
        None | Some(Value::Null) => Ok(()),
        Some(Value::Number(number)) if number.as_u64() == Some(id) => Ok(()),
        Some(other) => Err(ControlError::Malformed(format!(
            "the answer to {kind} carries id {other} instead of {id}"
        ))),
    }
}

/// The result of `response`, a response object: a refusal is an error, and a successful response
/// has a result (E0.1).
fn result_of(response: Value, kind: &str) -> Result<Value, ControlError> {
    let response: ControlResponse = serde_json::from_value(response)
        .map_err(|error| ControlError::Malformed(error.to_string()))?;
    if !response.ok {
        return Err(ControlError::Refused {
            error: response
                .error
                .unwrap_or_else(|| format!("the runtime refused {kind}")),
            code: response.error_code,
            result: response.result,
        });
    }
    response
        .result
        .ok_or_else(|| ControlError::Malformed(format!("the answer to {kind} has no result")))
}

#[derive(Debug, Deserialize)]
struct ControlResponse {
    ok: bool,
    #[serde(default)]
    result: Option<Value>,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    error_code: Option<String>,
}

fn resolve_socket_addr(address: &str) -> Option<SocketAddr> {
    address
        .parse::<SocketAddr>()
        .ok()
        .or_else(|| address.to_socket_addrs().ok()?.next())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::thread;

    fn tcp_address(endpoint: ControlEndpoint) -> String {
        let ControlEndpoint::Tcp(address) = endpoint else {
            panic!("expected TCP endpoint");
        };
        address
    }

    #[test]
    fn tcp_endpoint_requires_exact_scheme_and_nonempty_address() {
        assert_eq!(
            tcp_address(ControlEndpoint::parse("tcp://127.0.0.1:9000").unwrap()),
            "127.0.0.1:9000"
        );
        assert!(ControlEndpoint::parse("TCP://127.0.0.1:9000").is_none());
        assert!(ControlEndpoint::parse(" tcp://127.0.0.1:9000").is_none());
        assert!(ControlEndpoint::parse("tcp://").is_none());
    }

    #[cfg(unix)]
    #[test]
    fn unix_endpoint_requires_nonempty_absolute_path() {
        match ControlEndpoint::parse("unix:///tmp/trust-runtime.sock").unwrap() {
            ControlEndpoint::Unix(path) => {
                assert_eq!(path, std::path::PathBuf::from("/tmp/trust-runtime.sock"));
            }
            ControlEndpoint::Tcp(_) | ControlEndpoint::Tls(_) | ControlEndpoint::Serial(_) => {
                panic!("expected Unix endpoint")
            }
        }
        assert!(ControlEndpoint::parse("unix://").is_none());
        assert!(ControlEndpoint::parse("unix://relative.sock").is_none());
    }

    #[test]
    fn numeric_socket_addresses_resolve_without_rewriting() {
        assert_eq!(
            resolve_socket_addr("127.0.0.1:9000"),
            Some("127.0.0.1:9000".parse().unwrap())
        );
        assert_eq!(
            resolve_socket_addr("[::1]:9000"),
            Some("[::1]:9000".parse().unwrap())
        );
        assert!(resolve_socket_addr("127.0.0.1").is_none());
    }

    #[test]
    fn a_refusal_keeps_the_runtimes_text_and_code() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        let server = thread::spawn(move || {
            let (stream, _) = listener.accept().expect("accept");
            let mut reader = BufReader::new(stream.try_clone().expect("clone"));
            let mut request = String::new();
            reader.read_line(&mut request).expect("request");
            let mut stream = stream;
            writeln!(stream, r#"{{"id":1,"ok":false,"error":"Recording channels are limited to 32.","error_code":"recording_unavailable"}}"#)
                .expect("answer");
            serde_json::from_str::<Value>(&request).expect("json request")
        });
        let endpoint = ControlEndpoint::parse(&format!("tcp://{address}")).expect("endpoint");
        let mut client =
            ControlClient::connect(&endpoint, Some("  "), Duration::from_secs(2)).expect("connect");
        let refusal = client
            .request("control.recording.start", Some(serde_json::json!({})))
            .expect_err("refused");
        assert_eq!(
            refusal,
            ControlError::Refused {
                error: "Recording channels are limited to 32.".into(),
                code: Some("recording_unavailable".into()),
                result: None,
            }
        );
        let request = server.join().expect("server");
        assert!(request.get("auth").is_none(), "a blank token is never sent");
        assert_eq!(request["type"], "control.recording.start");
    }
}
