//! The connection of a simulator journey to the simulator's HMI web server (specification 43,
//! AT-08): TCP for an `http` address, and TLS over TCP with the certificates the system trusts for
//! `https`, as the extension's transport reached the simulator. The TLS is rustls with the
//! aws-lc-rs provider (specification 11, 6.9.6). It holds no rule of the journey.
//!
//! A journey reaches only this computer, so no host name is looked up: `localhost` is tried as
//! 127.0.0.1, then as [::1]. Connecting, the TLS handshake and every socket read and write are
//! bounded by one deadline per exchange: TLS reads and writes through [`Bounded`], so that one TLS
//! read made of several socket reads ends at that deadline too, or at the journey's cancel.
//!
//! The socket is non-blocking, and no read or write on it waits with a time limit: on Windows a
//! connection whose blocking receive or send ran out of time is in an indeterminate state and
//! should be closed (Microsoft, `SO_RCVTIMEO` and `SO_SNDTIMEO`), while a journey keeps its
//! connection from one exchange to the next (specification 11 §6.5, "Connections that wait for
//! bytes"; checklist G507).

use std::fmt::Display;
use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, StreamOwned};
use tower_lsp::lsp_types::Url;

/// The longest one socket read waits before the deadline is checked again.
const SLICE: Duration = Duration::from_millis(100);

/// The pause before the socket is looked at again when the bytes that a read or a write waits for
/// did not move: a message is read at most this long after it arrived.
const LOOK: Duration = Duration::from_millis(1);

/// A connection to the simulator: TCP for `http`, TLS over TCP for `https`, its socket reads and
/// writes bounded by a deadline.
pub(super) trait Connection: Read + Write + Send {
    /// Lets every socket read and write end by `deadline`.
    fn until(&mut self, deadline: Instant);
}

impl Connection for Bounded {
    fn until(&mut self, deadline: Instant) {
        self.deadline = deadline;
    }
}

impl Connection for StreamOwned<ClientConnection, Bounded> {
    fn until(&mut self, deadline: Instant) {
        self.sock.deadline = deadline;
    }
}

/// A TCP connection whose socket reads and writes end by a deadline. A read waits at most a slice,
/// and none after the deadline or once the journey is cancelled; a read or write that runs out of
/// time is `WouldBlock`, which a TLS stream takes for "try again" and keeps its state, and its
/// caller then checks the deadline and the cancel. So a TLS read that waits on several socket reads,
/// one record arriving a few bytes at a time, ends at the deadline or the cancel too. The socket is
/// non-blocking: a read or a write waits by looking at it again every [`LOOK`].
pub(super) struct Bounded {
    tcp: TcpStream,
    deadline: Instant,
    cancelled: Arc<AtomicBool>,
}

impl Bounded {
    /// `tcp`, made non-blocking, with its reads and writes ending by `deadline` or at `cancelled`.
    ///
    /// # Errors
    ///
    /// The socket refuses to be made non-blocking.
    pub(super) fn new(
        tcp: TcpStream,
        deadline: Instant,
        cancelled: Arc<AtomicBool>,
    ) -> io::Result<Self> {
        tcp.set_nonblocking(true)?;
        Ok(Self {
            tcp,
            deadline,
            cancelled,
        })
    }
}

impl Read for Bounded {
    /// Reads what came, looking at the socket again every [`LOOK`] for at most a slice, not past
    /// the deadline nor once the journey is cancelled; then `WouldBlock`, without a read once the
    /// deadline passed or the journey was cancelled.
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let until = self.deadline.min(Instant::now() + SLICE);
        loop {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() || self.cancelled.load(Ordering::SeqCst) {
                return Err(io::ErrorKind::WouldBlock.into());
            }
            match self.tcp.read(buffer) {
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    thread::sleep(left.min(LOOK));
                }
                read => return read,
            }
        }
    }
}

impl Write for Bounded {
    /// Writes what the socket takes, looking at it again every [`LOOK`] while it takes nothing,
    /// until the deadline; then `WouldBlock`. A write after the deadline is still tried once, so
    /// that a stream's close can go out.
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        loop {
            match self.tcp.write(bytes) {
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    let left = self.deadline.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        return Err(error);
                    }
                    thread::sleep(left.min(LOOK));
                }
                written => return written,
            }
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        self.tcp.flush()
    }
}

/// The time left before `deadline`; none left is a timeout.
pub(super) fn time_left(deadline: Instant) -> io::Result<Duration> {
    let left = deadline.saturating_duration_since(Instant::now());
    if left.is_zero() {
        return Err(io::ErrorKind::TimedOut.into());
    }
    Ok(left)
}

/// The addresses of a host of this computer: an IP address as it is, and `localhost` as 127.0.0.1,
/// then [::1]. Any other host is refused, since a journey reaches only this computer.
fn addresses(url: &Url) -> io::Result<Vec<SocketAddr>> {
    let port = url
        .port_or_known_default()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no port"))?;
    let host = url.host_str().unwrap_or_default();
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let ips: Vec<IpAddr> = if host.eq_ignore_ascii_case("localhost") {
        vec![Ipv4Addr::LOCALHOST.into(), Ipv6Addr::LOCALHOST.into()]
    } else {
        let ip = host.parse::<IpAddr>().map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "a host other than this computer",
            )
        })?;
        vec![ip]
    };
    Ok(ips
        .into_iter()
        .map(|ip| SocketAddr::new(ip, port))
        .collect())
}

/// Connects to the host of `url` before `deadline`, its reads and writes ending by `deadline` or at
/// `cancelled`: TCP for `http`, TLS for `https`. A refused TLS handshake is an error that names TLS.
pub(super) fn connect(
    url: &Url,
    deadline: Instant,
    cancelled: &Arc<AtomicBool>,
) -> io::Result<Box<dyn Connection>> {
    let mut failure = io::Error::new(io::ErrorKind::NotFound, "no address");
    for address in addresses(url)? {
        let wait = time_left(deadline)?;
        let tcp = match TcpStream::connect_timeout(&address, wait) {
            Ok(tcp) => tcp,
            Err(error) => {
                failure = error;
                continue;
            }
        };
        let bounded = Bounded::new(tcp, deadline, Arc::clone(cancelled))?;
        return match url.scheme() {
            "http" => Ok(Box::new(bounded)),
            "https" => secure(url, bounded, deadline),
            other => Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{other} is neither http nor https"),
            )),
        };
    }
    Err(failure)
}

/// The TLS handshake over `tcp`, continued slice by slice until `deadline`, trusting the
/// certificates that the system trusts.
fn secure(url: &Url, mut tcp: Bounded, deadline: Instant) -> io::Result<Box<dyn Connection>> {
    let tls = |error: &dyn Display| io::Error::other(format!("TLS: {error}"));
    let host = url.host_str().unwrap_or_default();
    let domain = host.trim_start_matches('[').trim_end_matches(']');
    let name = ServerName::try_from(domain.to_owned()).map_err(|error| tls(&error))?;
    let mut session = ClientConnection::new(client_config().map_err(|error| tls(&error))?, name)
        .map_err(|error| tls(&error))?;
    while session.is_handshaking() {
        match session.complete_io(&mut tcp) {
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                time_left(deadline)?;
                if tcp.cancelled.load(Ordering::SeqCst) {
                    return Err(io::ErrorKind::Interrupted.into());
                }
            }
            Err(error) => return Err(tls(&error)),
        }
    }
    Ok(Box::new(StreamOwned::new(session, tcp)))
}

/// The TLS settings of every connection to a simulator, built once: rustls with the aws-lc-rs
/// provider, which offers the hybrid post-quantum key exchange first, and the certificates that
/// the system trusts.
fn client_config() -> Result<Arc<ClientConfig>, rustls::Error> {
    static CONFIG: OnceLock<Result<Arc<ClientConfig>, rustls::Error>> = OnceLock::new();
    CONFIG
        .get_or_init(|| {
            let config =
                ClientConfig::builder_with_provider(trust_runtime::security::tls_crypto_provider())
                    .with_safe_default_protocol_versions()?
                    .with_root_certificates(
                        trust_runtime::security::system_root_certificates().clone(),
                    )
                    .with_no_client_auth();
            Ok(Arc::new(config))
        })
        .clone()
}

#[cfg(test)]
#[path = "simulator_connection_tests.rs"]
mod tests;
