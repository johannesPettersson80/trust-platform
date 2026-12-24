//! One connection to a CPU on a computer: the TCP connection with its keep-alive, the ISO and S7
//! connections that S7 communication needs, and the requests and answers after them (specification
//! 51 §5 item 1 and §10). It is written in the blocking way a thread of its own needs (§11 item 1):
//! the caller owns the thread, the time and the retries, and this module only reads and writes
//! within the times it is given, in slices short enough that closing the connection ends a wait at
//! once. The protocol's bytes are `trust-s7`'s.

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, SocketAddrV4, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use socket2::{SockRef, TcpKeepalive};
use trust_runtime_core::sockets::cause::Failure as SocketFailure;
use trust_runtime_core::sockets::traffic::Direction;
use trust_runtime_core::sockets::{AddressCheck, NameCheck, SocketAllowList};
use trust_s7::cotp::{self, DATA_PACKET_HEADER};
use trust_s7::{pdu, tpkt, Cause, Error, Item};

use super::config::S7Connection;
use super::failure::{Doing, Failure};

/// The keep-alive of a connection (§5 item 1, specification 49 §8 item 6): a connection idle for
/// 30 s is probed every 5 s, 3 times, so that a dead connection shows within 45 s.
const KEEP_ALIVE: Duration = Duration::from_secs(30);
const PROBE_INTERVAL: Duration = Duration::from_secs(5);
const PROBES: u32 = 3;
/// How long a peer may answer nothing before the connection is lost (§8 item 6): the keep-alive
/// and its probes.
pub(crate) const SILENCE: Duration = Duration::from_secs(45);
/// The longest wait of one read, and of one look at the stop while a connection is being opened,
/// so that closing the connection ends it at once.
const SLICE: Duration = Duration::from_millis(100);
/// The most bytes of one PDU: a TPKT packet's length is 16 bits.
const MOST_PDU: usize = 65_535;
/// Windows' code for a connection whose keep-alive probes went unanswered.
const KEEP_ALIVE_RESET: i32 = 10_052;
/// Windows' code for an option it does not know, `WSAENOPROTOOPT`.
const UNKNOWN_OPTION: i32 = 10_042;
/// A socket option's `EINVAL` (`WSAEINVAL` on Windows).
const INVALID_ARGUMENT: i32 = if cfg!(windows) { 10_022 } else { 22 };

/// A packet that crossed the connection, as the counters and the traffic keep it (§8 items 3 and
/// 7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Piece {
    /// Which way it went.
    pub direction: Direction,
    /// When, in microseconds since 1970 (UTC).
    pub time_us: u64,
    /// Its bytes, the TPKT header included.
    pub bytes: Vec<u8>,
}

/// Why an attempt or a request did not go on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Interrupt {
    /// The program stops: the connection is closed.
    Closing,
    /// The attempt or the connection failed.
    Failed(Failure),
}

impl From<Failure> for Interrupt {
    fn from(failure: Failure) -> Self {
        Self::Failed(failure)
    }
}

/// Why a request failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SessionError {
    /// The CPU refused the request as a whole, with an error class and code: the connection stays
    /// open (§7 item 1).
    Refused(Failure),
    /// The connection ended or cannot go on: no answer, a bad answer, a closed or lost connection
    /// (§8 item 2, `closed`).
    Ended(Failure),
    /// The program stops.
    Closing,
}

impl From<Interrupt> for SessionError {
    fn from(interrupt: Interrupt) -> Self {
        match interrupt {
            Interrupt::Closing => Self::Closing,
            Interrupt::Failed(failure) => Self::Ended(failure),
        }
    }
}

/// The answer of a read request to one item: its bytes, or the return code with which the CPU
/// refused it (§7 item 2).
pub(crate) type ReadAnswer = Result<Vec<u8>, u8>;
/// The answer of a write request to one item: success, or the return code with which the CPU
/// refused it.
pub(crate) type WriteAnswer = Result<(), u8>;

/// An open connection with its S7 communication set up.
pub(crate) struct Session {
    stream: TcpStream,
    host: String,
    port: u16,
    timeout: Duration,
    pdu_size: u16,
    /// The number of the next request (§10 item 4).
    reference: u16,
    /// Whether a block or a point sent a request in this turn of the worker.
    pub(super) exchanged: bool,
    pieces: Vec<Piece>,
    local: SocketAddrV4,
    peer: SocketAddrV4,
    stop: Arc<AtomicBool>,
}

impl Session {
    /// Opens the connection `connection` names: checks it against `allow`, resolves the host,
    /// connects within the connection's `timeout_ms`, and asks the CPU for the ISO connection and
    /// for S7 communication with the connection's PDU size (§5 item 1). The packets of the
    /// attempt, a failed one too, are added to `pieces`. `stop` ends the attempt when it is set.
    ///
    /// # Errors
    ///
    /// [`Interrupt::Failed`] with the cause of a failed attempt, and [`Interrupt::Closing`] when
    /// `stop` was set.
    pub(crate) fn open(
        connection: &S7Connection,
        allow: &SocketAllowList,
        lookup: &mut Lookup,
        stop: &Arc<AtomicBool>,
        pieces: &mut Vec<Piece>,
    ) -> Result<Self, Interrupt> {
        let deadline = Instant::now() + connection.timeout();
        let (stream, peer) = connect(connection, allow, lookup, stop, deadline)?;
        let local = match stream.local_addr() {
            Ok(SocketAddr::V4(local)) => local,
            _ => SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0),
        };
        let mut session = Self {
            stream,
            host: connection.host.clone(),
            port: connection.port,
            timeout: connection.timeout(),
            pdu_size: connection.pdu_size,
            reference: 1,
            exchanged: false,
            pieces: Vec::new(),
            local,
            peer,
            stop: Arc::clone(stop),
        };
        let opened = session
            .iso_connect(connection, deadline)
            .and_then(|()| session.setup(connection.pdu_size, deadline));
        pieces.append(&mut session.pieces);
        opened.map(|()| session)
    }

    /// The PDU size the CPU took, which the connection uses until it ends (§5 item 1).
    pub(crate) const fn pdu_size(&self) -> u16 {
        self.pdu_size
    }

    /// This runtime's address and port of the connection, and the CPU's.
    pub(crate) const fn ends(&self) -> (SocketAddrV4, SocketAddrV4) {
        (self.local, self.peer)
    }

    /// The packets that crossed the connection since the last call, oldest first.
    pub(crate) fn take_pieces(&mut self) -> Vec<Piece> {
        std::mem::take(&mut self.pieces)
    }

    /// A turn without a request still notices a CPU that closed the connection (§5 item 1).
    pub(super) fn check_idle(&self) -> Result<(), Interrupt> {
        if !self.exchanged {
            peek_idle(&self.stream, &self.host, self.port)
                .map_err(|error| Failure::from_socket(&error))?;
        }
        Ok(())
    }

    /// Reads the items `items` in one request (§10 item 6): each item's bytes, or its return code.
    ///
    /// # Errors
    ///
    /// [`SessionError::Refused`] for a request the CPU refused as a whole, and the connection's
    /// failure when it ended.
    pub(crate) fn read(&mut self, items: &[Item]) -> Result<Vec<ReadAnswer>, SessionError> {
        let reference = self.next_reference();
        let mut request = vec![0; DATA_PACKET_HEADER + 10 + 2 + 12 * items.len()];
        let length = pdu::encode_read(reference, items, &mut request)
            .map_err(|error| self.bad_request(&error))?;
        let answer = self.exchange(&request[..length], reference)?;
        let answers = pdu::decode_read(&answer, reference, items)
            .map_err(|error| self.answer_error(&error))?;
        Ok(answers.map(|answer| answer.map(<[u8]>::to_vec)).collect())
    }

    /// Writes the items `items`, each with its bytes, in one request (§10 item 6): each item's
    /// success, or its return code.
    ///
    /// # Errors
    ///
    /// As [`Self::read`].
    pub(crate) fn write(
        &mut self,
        items: &[(Item, &[u8])],
    ) -> Result<Vec<WriteAnswer>, SessionError> {
        let reference = self.next_reference();
        let data: usize = items.iter().map(|(_, bytes)| 4 + bytes.len() + 1).sum();
        let mut request = vec![0; DATA_PACKET_HEADER + 10 + 2 + 12 * items.len() + data];
        let length = pdu::encode_write(reference, items, &mut request)
            .map_err(|error| self.bad_request(&error))?;
        let answer = self.exchange(&request[..length], reference)?;
        let codes = pdu::decode_write(&answer, reference, items.len())
            .map_err(|error| self.answer_error(&error))?;
        Ok(codes.collect())
    }

    /// The request number to use next: 1 first, then one more each time, and 0 after 65,535 (§10
    /// item 4).
    fn next_reference(&mut self) -> u16 {
        let reference = self.reference;
        self.reference = self.reference.wrapping_add(1);
        reference
    }

    /// Sends `request`, the whole packet of the request numbered `reference`, and reads the PDU
    /// that answers it, within the connection's `timeout_ms`.
    fn exchange(&mut self, request: &[u8], reference: u16) -> Result<Vec<u8>, SessionError> {
        let deadline = Instant::now() + self.timeout;
        self.send(request)?;
        self.exchanged = true;
        Ok(self.receive(deadline, Some(reference))?)
    }

    /// The failure of a request that could not be written: a fault of the runtime's own, which
    /// ends the request and not the connection.
    fn bad_request(&self, error: &Error) -> SessionError {
        SessionError::Refused(Failure::new(
            Cause::Other,
            &format!("write an S7 request: {error}"),
        ))
    }

    /// The failure of an answer that `error` says does not answer its request.
    fn answer_error(&self, error: &Error) -> SessionError {
        match *error {
            Error::Refused { class, code } => {
                SessionError::Refused(Failure::refused(&self.host, class, code))
            }
            ref other => SessionError::Ended(Failure::bad_answer(
                &self.host,
                self.port,
                &other.to_string(),
            )),
        }
    }

    /// Hands `packet` to the network, whole.
    fn send(&mut self, packet: &[u8]) -> Result<(), Interrupt> {
        if self.stop.load(Ordering::Relaxed) {
            return Err(Interrupt::Closing);
        }
        let sent = self
            .stream
            .write_all(packet)
            .and_then(|()| self.stream.flush());
        if let Err(error) = sent {
            // A send that the peer does not take within the timeout is a peer that went silent.
            let error = if error.kind() == io::ErrorKind::WouldBlock {
                io::Error::from(io::ErrorKind::TimedOut)
            } else {
                error
            };
            return Err(
                Failure::lost(&error, &self.host, self.port, Doing::Sending, self.timeout).into(),
            );
        }
        self.note(Direction::Out, packet);
        Ok(())
    }

    /// Reads packets until they make a whole PDU, which is the answer to the request numbered
    /// `reference`, when one is given: waits until `deadline` at most (§5 item 2).
    fn receive(&mut self, deadline: Instant, reference: Option<u16>) -> Result<Vec<u8>, Interrupt> {
        let mut joined = Vec::new();
        loop {
            let packet = self.read_packet(deadline, reference)?;
            self.note(Direction::In, &packet);
            let (part, last) = cotp::data(&packet)
                .map_err(|error| Failure::bad_answer(&self.host, self.port, &error.to_string()))?;
            joined.extend_from_slice(part);
            if joined.len() > MOST_PDU {
                return Err(Failure::bad_answer(
                    &self.host,
                    self.port,
                    "a PDU longer than a packet can hold",
                )
                .into());
            }
            if last {
                return Ok(joined);
            }
        }
    }

    /// Reads one packet, whole: its TPKT header, which gives its length, and the rest.
    fn read_packet(
        &mut self,
        deadline: Instant,
        reference: Option<u16>,
    ) -> Result<Vec<u8>, Interrupt> {
        let mut header = [0; tpkt::HEADER];
        self.fill(&mut header, deadline, reference)?;
        let length = tpkt::packet_length(header)
            .map_err(|error| Failure::bad_answer(&self.host, self.port, &error.to_string()))?;
        let mut packet = vec![0; length];
        packet[..tpkt::HEADER].copy_from_slice(&header);
        self.fill(&mut packet[tpkt::HEADER..], deadline, reference)?;
        Ok(packet)
    }

    /// Fills `buffer` from the connection before `deadline`, in slices that look at `stop`. A
    /// deadline that passes is `NoAnswer`, naming the request when `reference` is given; the end of
    /// the stream is the CPU closing the connection; the operating system's own timeout, which its
    /// keep-alive and its limit for unacknowledged bytes bring, is a peer that went silent (§8
    /// item 6).
    fn fill(
        &mut self,
        buffer: &mut [u8],
        deadline: Instant,
        reference: Option<u16>,
    ) -> Result<(), Interrupt> {
        let mut filled = 0;
        while filled < buffer.len() {
            if self.stop.load(Ordering::Relaxed) {
                return Err(Interrupt::Closing);
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(self.unanswered(reference).into());
            }
            let wait = remaining.min(SLICE);
            // macOS refuses a timeout update with EINVAL after a reset. Keep the finite
            // timeout already on the stream and let the read report how it ended (§8 item 6).
            let read = match self.stream.set_read_timeout(Some(wait)) {
                Err(error) if error.raw_os_error() != Some(INVALID_ARGUMENT) => Err(error),
                _ => self.stream.read(&mut buffer[filled..]),
            };
            match read {
                Ok(0) => return Err(Failure::closed_by_peer(&self.host, self.port).into()),
                Ok(count) => filled += count,
                Err(error) if slice_ended(&error) => {}
                Err(error) => {
                    return Err(Failure::lost(
                        &error,
                        &self.host,
                        self.port,
                        Doing::Receiving,
                        SILENCE,
                    )
                    .into());
                }
            }
        }
        Ok(())
    }

    /// The failure of a deadline that passed with the answer still to come.
    fn unanswered(&self, reference: Option<u16>) -> Failure {
        match reference {
            Some(reference) => {
                Failure::no_answer_to(reference, &self.host, self.port, self.timeout)
            }
            None => Failure::connect(
                &io::Error::from(io::ErrorKind::TimedOut),
                &self.host,
                self.port,
                self.timeout,
            ),
        }
    }

    /// Notes a packet that crossed the connection.
    fn note(&mut self, direction: Direction, packet: &[u8]) {
        self.pieces.push(Piece {
            direction,
            time_us: utc_us(),
            bytes: packet.to_vec(),
        });
    }

    /// Asks for the ISO connection with the connection's TSAPs (§10 item 2): a confirm accepts it,
    /// and a disconnect request or a closed connection refuses it.
    fn iso_connect(
        &mut self,
        connection: &S7Connection,
        deadline: Instant,
    ) -> Result<(), Interrupt> {
        let rejected = || Failure::connection_rejected(&connection.host, &connection.route_text());
        let mut request = [0; cotp::CONNECTION_REQUEST_LENGTH];
        let length = cotp::encode_connection_request(connection.tsaps, &mut request)
            .map_err(|error| Failure::bad_answer(&self.host, self.port, &error.to_string()))?;
        let reply = self
            .send(&request[..length])
            .and_then(|()| self.read_packet(deadline, None));
        let packet = match reply {
            Ok(packet) => packet,
            // A CPU without a free connection closes or resets it instead of refusing it.
            Err(Interrupt::Failed(failure))
                if matches!(failure.cause(), Cause::ClosedByPeer | Cause::ConnectionLost) =>
            {
                return Err(rejected().into());
            }
            Err(other) => return Err(other),
        };
        self.note(Direction::In, &packet);
        match cotp::decode_connection_reply(&packet) {
            Ok(()) => Ok(()),
            Err(Error::ConnectionRefused) => Err(rejected().into()),
            Err(error) => {
                Err(Failure::bad_answer(&self.host, self.port, &error.to_string()).into())
            }
        }
    }

    /// Sets up S7 communication with `asked` for the PDU size (§10 item 5): the size the CPU
    /// answers is used from then on.
    fn setup(&mut self, asked: u16, deadline: Instant) -> Result<(), Interrupt> {
        let reference = self.next_reference();
        let mut request = [0; 32];
        let length = pdu::encode_setup(reference, asked, &mut request)
            .map_err(|error| Failure::bad_answer(&self.host, self.port, &error.to_string()))?;
        self.send(&request[..length])?;
        let answer = self.receive(deadline, Some(reference))?;
        self.pdu_size =
            pdu::decode_setup(&answer, reference, asked).map_err(|error| match error {
                Error::Refused { class, code } => Failure::refused(&self.host, class, code),
                other => Failure::bad_answer(&self.host, self.port, &other.to_string()),
            })?;
        Ok(())
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}

/// Whether `error` is the end of the wait that was set, not the connection's: Unix reports it as
/// `WouldBlock`, Windows as `TimedOut`; a `TimedOut` of Unix is the operating system's own
/// timeout of a peer that acknowledges nothing.
fn slice_ended(error: &io::Error) -> bool {
    match error.kind() {
        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted => true,
        io::ErrorKind::TimedOut => cfg!(windows) && error.raw_os_error() != Some(KEEP_ALIVE_RESET),
        _ => false,
    }
}

/// The current time in microseconds since 1970 (UTC), which the counters and the traffic note.
pub(crate) fn utc_us() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            u64::try_from(elapsed.as_micros()).unwrap_or(u64::MAX)
        })
}

/// Opens the TCP connection to the connection's host and port, which the list allows (§3), before
/// `deadline`, with its keep-alive set (§8 item 6).
fn connect(
    connection: &S7Connection,
    allow: &SocketAllowList,
    lookup: &mut Lookup,
    stop: &AtomicBool,
    deadline: Instant,
) -> Result<(TcpStream, SocketAddrV4), Interrupt> {
    let host = connection.host.as_str();
    let port = connection.port;
    let timeout = connection.timeout();
    let mut failure = None;
    for address in addresses(connection, allow, lookup, stop, deadline)? {
        let to = SocketAddrV4::new(address, port);
        match open_stream(to, stop, deadline) {
            Ok(stream) => {
                // Bound both directions before the first packet. Only the read slice changes.
                stream
                    .set_read_timeout(Some(timeout.min(SLICE)))
                    .and_then(|()| stream.set_write_timeout(Some(timeout.max(SLICE))))
                    .and_then(|()| stream.set_nodelay(true))
                    .and_then(|()| keep_alive(&stream))
                    .map_err(|error| Failure::other("set the connection's options", &error))?;
                return Ok((stream, to));
            }
            Err(Opening::Closing) => return Err(Interrupt::Closing),
            Err(Opening::Failed(error)) if error.kind() == io::ErrorKind::TimedOut => {
                return Err(Failure::connect(&error, host, port, timeout).into());
            }
            Err(Opening::Failed(error)) => {
                failure = Some(Failure::connect(&error, host, port, timeout));
            }
        }
    }
    Err(failure
        .unwrap_or_else(|| Failure::cannot_resolve(host, None))
        .into())
}

/// Why [`open_stream`] gave no connection.
#[derive(Debug)]
enum Opening {
    /// The worker is to stop.
    Closing,
    /// The attempt failed, or `TimedOut`: the deadline passed first.
    Failed(io::Error),
}

/// Opens a TCP connection to `to` before `deadline`, with `stop` looked at every slice. It is one
/// attempt, whose handshake goes on until it ends or the deadline passes, so that a CPU whose
/// handshake takes longer than a slice is reached within `timeout_ms` (§5 item 1): a new attempt
/// each slice would start the handshake again and never reach it.
fn open_stream(
    to: SocketAddrV4,
    stop: &AtomicBool,
    deadline: Instant,
) -> Result<TcpStream, Opening> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .enable_time()
        .build()
        .map_err(Opening::Failed)?;
    let opened = runtime.block_on(async {
        let attempt = tokio::net::TcpStream::connect(SocketAddr::V4(to));
        tokio::pin!(attempt);
        loop {
            if stop.load(Ordering::Relaxed) {
                return Err(Opening::Closing);
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(Opening::Failed(io::ErrorKind::TimedOut.into()));
            }
            tokio::select! {
                result = &mut attempt => {
                    return result
                        .and_then(tokio::net::TcpStream::into_std)
                        .map_err(Opening::Failed);
                }
                () = tokio::time::sleep(remaining.min(SLICE)) => {}
            }
        }
    })?;
    // The reads and writes of a session wait, each with its own timeout.
    opened.set_nonblocking(false).map_err(Opening::Failed)?;
    Ok(opened)
}

/// Sets `stream`'s keep-alive: probes after 30 s idle, every 5 s, 3 times, and, where the system
/// has the setting, a limit of 45 s for bytes the peer does not acknowledge, so that a dead
/// connection shows within 45 s (§5 item 1, specification 49 §8 item 6).
pub(crate) fn keep_alive(stream: &TcpStream) -> io::Result<()> {
    let socket = SockRef::from(stream);
    let probes = TcpKeepalive::new()
        .with_time(KEEP_ALIVE)
        .with_interval(PROBE_INTERVAL)
        .with_retries(PROBES);
    match socket.set_tcp_keepalive(&probes) {
        // A Windows before Windows 10 version 1703 has no setting for the number of probes.
        Err(error) if cfg!(windows) && error.raw_os_error() == Some(UNKNOWN_OPTION) => {}
        other => other?,
    }
    #[cfg(target_os = "linux")]
    socket.set_tcp_user_timeout(Some(SILENCE))?;
    Ok(())
}

/// S7 and EtherNet/IP only answer requests. A byte waiting on an idle connection could be
/// mistaken for the next answer (specifications 50 and 51 §5).
pub(crate) fn peek_idle(stream: &TcpStream, host: &str, port: u16) -> Result<(), SocketFailure> {
    let lost = |error| Failure::socket_error(&error, host, port, Doing::Receiving, SILENCE);
    stream.set_nonblocking(true).map_err(lost)?;
    let peeked = stream.peek(&mut [0]);
    let restored = stream.set_nonblocking(false);
    match peeked {
        Ok(0) => Err(SocketFailure::closed_by_peer(host, port)),
        Ok(_) => Err(SocketFailure::connection_lost(
            host,
            port,
            "data arrived without a request",
        )),
        Err(error) if error.kind() == io::ErrorKind::WouldBlock => restored.map_err(lost),
        Err(error) => Err(lost(error)),
    }
}

/// The addresses the connection may reach for its host and port (§3 items 1 and 2): the IPv4
/// address the lists allow, or those that the name resolves to before `deadline` and the lists
/// allow; a name that cannot be allowed is refused without being resolved.
fn addresses(
    connection: &S7Connection,
    allow: &SocketAllowList,
    lookup: &mut Lookup,
    stop: &AtomicBool,
    deadline: Instant,
) -> Result<Vec<Ipv4Addr>, Interrupt> {
    let host = connection.host.as_str();
    let port = connection.port;
    if let Ok(address) = host.parse::<Ipv4Addr>() {
        return match allow.check_address(address, port) {
            AddressCheck::Allowed => Ok(vec![address]),
            AddressCheck::NotListed => Err(Failure::not_allowed(host, port).into()),
            AddressCheck::Broadcast => {
                Err(Failure::from_socket(&SocketFailure::broadcast(address)).into())
            }
            AddressCheck::NoDestination => {
                Err(Failure::from_socket(&SocketFailure::no_destination(address)).into())
            }
        };
    }
    let check = allow.check_name(host, port);
    if check == NameCheck::Refused {
        return Err(Failure::not_allowed(host, port).into());
    }
    let resolved: Vec<Ipv4Addr> = match lookup.answer(host, port, deadline, stop) {
        Looked::Closing => return Err(Interrupt::Closing),
        Looked::TimedOut => {
            return Err(Failure::cannot_resolve(host, Some(connection.timeout())).into());
        }
        Looked::Answer(Err(_)) => return Err(Failure::cannot_resolve(host, None).into()),
        Looked::Answer(Ok(found)) => found
            .into_iter()
            .filter_map(|address| match address {
                SocketAddr::V4(address) => Some(*address.ip()),
                SocketAddr::V6(_) => None,
            })
            .collect(),
    };
    if resolved.is_empty() {
        return Err(Failure::cannot_resolve(host, None).into());
    }
    let allowed: Vec<Ipv4Addr> = resolved
        .into_iter()
        .filter(|address| allow.allows_resolved(check, *address, port))
        .collect();
    if allowed.is_empty() {
        return Err(Failure::not_allowed(host, port).into());
    }
    Ok(allowed)
}

/// The addresses a name resolves to, or why it does not.
type Answer = io::Result<Vec<SocketAddr>>;

/// What a connection's wait for its query to the name servers ended with.
enum Looked {
    Answer(Answer),
    TimedOut,
    Closing,
}

/// A connection's query to the name servers, which may outlast the attempt that asked it: while it
/// is unanswered, the next attempt waits for it rather than asking again, so that name servers
/// that do not answer hold one query of each connection, and one thread, at a time.
#[derive(Default)]
pub(crate) struct Lookup(Option<mpsc::Receiver<Answer>>);

impl Lookup {
    /// The answer to the connection's query for `host` and `port`, unless `deadline` passes first,
    /// or `stop` is set: to the query an earlier attempt asked, while it is unanswered, or else to
    /// the one asked now.
    fn answer(&mut self, host: &str, port: u16, deadline: Instant, stop: &AtomicBool) -> Looked {
        let receiver = self.0.get_or_insert_with(|| {
            let (sender, receiver) = mpsc::channel();
            let name = host.to_string();
            let asking = sender.clone();
            let spawned = std::thread::Builder::new()
                .name("s7-lookup".to_string())
                .spawn(move || {
                    let _ = asking.send(
                        (name.as_str(), port)
                            .to_socket_addrs()
                            .map(Iterator::collect),
                    );
                });
            if let Err(error) = spawned {
                // No thread to ask with: the answer is that error, at once.
                let _ = sender.send(Err(error));
            }
            receiver
        });
        loop {
            if stop.load(Ordering::Relaxed) {
                return Looked::Closing;
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Looked::TimedOut;
            }
            match receiver.recv_timeout(remaining.min(SLICE)) {
                Ok(answer) => {
                    self.0 = None;
                    return Looked::Answer(answer);
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    self.0 = None;
                    return Looked::Answer(Err(io::Error::other(
                        "the name lookup ended without an answer",
                    )));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
