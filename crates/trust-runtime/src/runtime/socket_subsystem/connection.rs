//! One `Comm.TcpClient`'s connection, run on worker threads of the runtime (specification 49 §4,
//! §10 item 1). It checks the block's address against `[runtime.sockets]` and resolves a name
//! (§3), connects within `Timeout`, and connects again `RetryTime` after a failed attempt or a lost
//! connection. It hands each send to the network and keeps the bytes that arrive for the block.
//! The scan gives it its orders and takes what it did, and never waits for the network.

use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, SocketAddrV4, TcpStream, ToSocketAddrs};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use trust_runtime_core::sockets::cause::Failure;
use trust_runtime_core::sockets::client::Event;
use trust_runtime_core::sockets::{AddressCheck, NameCheck, SocketAllowList};

use super::os_errors::{self, Doing};

/// The most received bytes a connection keeps that its block has not taken. Past it the connection
/// reads no more, so TCP's flow control slows a peer that sends faster than the program reads (§4
/// item 3).
const RECEIVE_LIMIT: usize = 64 * 1024;
/// How often a waiting reader looks whether its connection is closing.
const POLL: Duration = Duration::from_millis(200);
/// How long a closed connection reads on, so that the bytes already handed to the network go before
/// its socket closes (§4 item 1).
const LINGER: Duration = Duration::from_secs(5);

/// The timing of a block's attempts, from its inputs (§4 item 1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Timing {
    /// `Timeout`.
    pub(super) timeout: Duration,
    /// `Timeout` as its `TIME` literal, which the text of `NoAnswer` gives.
    pub(super) timeout_text: String,
    /// `RetryTime`.
    pub(super) retry: Duration,
}

/// A block's connection: what its worker threads share with the scan. Dropping it closes the
/// connection; the bytes already handed to the network still go.
pub(super) struct Connection {
    shared: Arc<Shared>,
}

struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

struct State {
    timing: Timing,
    /// The scan closed the connection.
    closing: bool,
    /// The send the scan handed over, with its number, until the connection takes it.
    outgoing: Option<(u32, Vec<u8>)>,
    /// What the connection did since the scan last took it, in order.
    events: Vec<Event>,
    /// The bytes that arrived, in order, which the block has not taken.
    incoming: VecDeque<u8>,
    /// Why the open connection ended, as its reader found.
    ended: Option<Failure>,
    /// The number of the open connection, counted from 1: the reader of an earlier one reports
    /// nothing more.
    opened: u64,
    /// A handle of the open connection, which closing shuts for sending.
    stream: Option<TcpStream>,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wait<'a>(&self, state: MutexGuard<'a, State>) -> MutexGuard<'a, State> {
        self.changed
            .wait(state)
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn wait_for<'a>(&self, state: MutexGuard<'a, State>, time: Duration) -> MutexGuard<'a, State> {
        self.changed
            .wait_timeout(state, time)
            .map_or_else(|error| error.into_inner().0, |(state, _)| state)
    }

    fn push(&self, event: Event) {
        self.lock().events.push(event);
    }

    /// Notes why open connection `which` ended, unless it ended already or a later one opened,
    /// and wakes its sending thread.
    fn end(&self, which: u64, failure: Failure) {
        let mut state = self.lock();
        if state.opened == which {
            state.ended.get_or_insert(failure);
        }
        drop(state);
        self.changed.notify_all();
    }

    /// Waits `time` unless the scan closes the connection first: true when it did. A time past
    /// what the clock counts waits for the closing alone.
    fn closed_within(&self, time: Duration) -> bool {
        let until = Instant::now().checked_add(time);
        let mut state = self.lock();
        while !state.closing {
            state = match until {
                Some(until) => {
                    let now = Instant::now();
                    if now >= until {
                        return false;
                    }
                    self.wait_for(state, until - now)
                }
                None => self.wait(state),
            };
        }
        true
    }
}

impl Connection {
    /// Starts connecting to `host` and `port` with `timing`, as `allow` allows, on a worker thread.
    pub(super) fn open(host: &str, port: u16, timing: Timing, allow: Arc<SocketAllowList>) -> Self {
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                timing,
                closing: false,
                outgoing: None,
                events: Vec::new(),
                incoming: VecDeque::new(),
                ended: None,
                opened: 0,
                stream: None,
            }),
            changed: Condvar::new(),
        });
        let worker = Arc::clone(&shared);
        let target = (host.to_string(), port);
        let started = thread::Builder::new()
            .name(format!("trust-tcp {host}:{port}"))
            .spawn(move || run(&worker, &target.0, target.1, &allow));
        if let Err(error) = started {
            shared.push(Event::Failed(os_errors::other(
                "start the connection's thread",
                &error,
            )));
        }
        Self { shared }
    }

    /// Takes `timing` for the attempts that follow.
    pub(super) fn set_timing(&self, timing: Timing) {
        self.shared.lock().timing = timing;
    }

    /// Hands `bytes` to the network as send `id`.
    pub(super) fn send(&self, id: u32, bytes: Vec<u8>) {
        self.shared.lock().outgoing = Some((id, bytes));
        self.shared.changed.notify_all();
    }

    /// What the connection did since the last call, in order.
    pub(super) fn take_events(&self) -> Vec<Event> {
        std::mem::take(&mut self.shared.lock().events)
    }

    /// Offers the bytes that arrived, at most `limit`, in order, to `deliver`, and drops those it
    /// took, all of them when it gives true: how many.
    pub(super) fn receive(&self, limit: usize, deliver: impl FnOnce(&[u8]) -> bool) -> usize {
        let mut state = self.shared.lock();
        let count = state.incoming.len().min(limit);
        if count == 0 || !deliver(&state.incoming.make_contiguous()[..count]) {
            return 0;
        }
        state.incoming.drain(..count);
        drop(state);
        // A reader that waits for room reads on.
        self.shared.changed.notify_all();
        count
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        let mut state = self.shared.lock();
        state.closing = true;
        if let Some(stream) = state.stream.take() {
            // The bytes already handed to the network go before the connection's end; a send
            // blocked in the middle ends at once.
            let _ = stream.shutdown(Shutdown::Write);
        }
        drop(state);
        self.shared.changed.notify_all();
    }
}

/// The connection's thread: an attempt, the exchange while it is open, and `RetryTime` before the
/// next attempt, until the scan closes it.
fn run(shared: &Arc<Shared>, host: &str, port: u16, allow: &SocketAllowList) {
    loop {
        let timing = {
            let state = shared.lock();
            if state.closing {
                return;
            }
            state.timing.clone()
        };
        match connect(host, port, &timing, allow) {
            Ok(stream) => {
                if !exchange(shared, stream, host, port) {
                    return;
                }
            }
            Err(failure) => shared.push(Event::Failed(failure)),
        }
        let retry = shared.lock().timing.retry;
        if shared.closed_within(retry) {
            return;
        }
    }
}

/// One attempt: the addresses `allow` lets the block reach, each tried in turn within `Timeout`.
fn connect(
    host: &str,
    port: u16,
    timing: &Timing,
    allow: &SocketAllowList,
) -> Result<TcpStream, Failure> {
    let mut failure = None;
    for address in addresses(host, port, allow)? {
        let to = SocketAddr::V4(SocketAddrV4::new(address, port));
        match TcpStream::connect_timeout(&to, timing.timeout) {
            Ok(stream) => return Ok(stream),
            Err(error) => {
                failure = Some(os_errors::connect_failure(
                    &error,
                    host,
                    port,
                    &timing.timeout_text,
                ));
            }
        }
    }
    Err(failure.unwrap_or_else(|| Failure::cannot_resolve(host)))
}

/// The addresses the block may reach for `host` at `port` (§3 items 1 and 2): an IPv4 address the
/// lists allow, or those a name resolves to that they allow; a name that cannot be allowed is
/// refused without being resolved.
fn addresses(host: &str, port: u16, allow: &SocketAllowList) -> Result<Vec<Ipv4Addr>, Failure> {
    if let Ok(address) = host.parse::<Ipv4Addr>() {
        return match allow.check_address(address, port) {
            AddressCheck::Allowed => Ok(vec![address]),
            AddressCheck::NotListed => Err(Failure::not_in_connect(host, port)),
            AddressCheck::Broadcast => Err(Failure::broadcast(address)),
            AddressCheck::NoDestination => Err(Failure::no_destination(address)),
        };
    }
    let check = allow.check_name(host, port);
    if check == NameCheck::Refused {
        return Err(Failure::not_in_connect(host, port));
    }
    let resolved: Vec<Ipv4Addr> = (host, port)
        .to_socket_addrs()
        .map_err(|_| Failure::cannot_resolve(host))?
        .filter_map(|address| match address {
            SocketAddr::V4(address) => Some(*address.ip()),
            SocketAddr::V6(_) => None,
        })
        .collect();
    if resolved.is_empty() {
        return Err(Failure::cannot_resolve(host));
    }
    let allowed: Vec<Ipv4Addr> = resolved
        .into_iter()
        .filter(|address| allow.allows_resolved(check, *address, port))
        .collect();
    if allowed.is_empty() {
        return Err(Failure::not_in_connect(host, port));
    }
    Ok(allowed)
}

/// Runs an open connection until it ends: its reader on a thread of its own, its sends on this
/// one. False when the scan closed it; true when it ended otherwise, and the next attempt follows.
fn exchange(shared: &Arc<Shared>, mut stream: TcpStream, host: &str, port: u16) -> bool {
    // A PLC protocol's requests go at once, without waiting to gather more (§4 item 4).
    if let Err(error) = stream.set_nodelay(true) {
        shared.push(Event::Failed(os_errors::other(
            "set the connection's options",
            &error,
        )));
        return true;
    }
    let handles = stream
        .try_clone()
        .and_then(|reader| stream.try_clone().map(|closer| (reader, closer)));
    let (reader, closer) = match handles {
        Ok(handles) => handles,
        Err(error) => {
            shared.push(Event::Failed(os_errors::other(
                "open the connection",
                &error,
            )));
            return true;
        }
    };
    let which = {
        let mut state = shared.lock();
        if state.closing {
            let _ = stream.shutdown(Shutdown::Write);
            return false;
        }
        state.opened += 1;
        state.stream = Some(closer);
        state.ended = None;
        state.events.push(Event::Connected);
        state.opened
    };
    let receiving = Arc::clone(shared);
    let peer = host.to_string();
    let started = thread::Builder::new()
        .name(format!("trust-tcp-read {host}:{port}"))
        .spawn(move || read(&receiving, reader, &peer, port, which));
    if let Err(error) = started {
        shared.end(
            which,
            os_errors::other("start the connection's reader", &error),
        );
    }
    loop {
        let mut state = shared.lock();
        while !state.closing && state.ended.is_none() && state.outgoing.is_none() {
            state = shared.wait(state);
        }
        if state.closing {
            return false;
        }
        if let Some(failure) = state.ended.take() {
            if let Some((id, _)) = state.outgoing.take() {
                state.events.push(Event::SendFailed(id, failure.clone()));
            }
            state.events.push(Event::Failed(failure));
            state.stream = None;
            drop(state);
            let _ = stream.shutdown(Shutdown::Both);
            return true;
        }
        let Some((id, bytes)) = state.outgoing.take() else {
            continue;
        };
        drop(state);
        let written = stream.write_all(&bytes);
        let mut state = shared.lock();
        if state.closing {
            return false;
        }
        match written {
            Ok(()) => state.events.push(Event::Sent(id)),
            Err(error) => {
                let failure = os_errors::lost(&error, host, port, Doing::Sending);
                state.events.push(Event::SendFailed(id, failure.clone()));
                state.ended.get_or_insert(failure);
            }
        }
    }
}

/// The reader of open connection `which`: keeps what arrives, at most [`RECEIVE_LIMIT`] bytes the
/// block has not taken, until the connection ends or a later one opens. Once the scan closed it, it
/// reads on for at most [`LINGER`] and drops what arrives.
fn read(shared: &Shared, mut stream: TcpStream, host: &str, port: u16, which: u64) {
    if let Err(error) = stream.set_read_timeout(Some(POLL)) {
        shared.end(
            which,
            os_errors::other("set the connection's options", &error),
        );
        return;
    }
    let mut buffer = vec![0u8; 16 * 1024];
    let mut closed_at: Option<Instant> = None;
    loop {
        let room = {
            let mut state = shared.lock();
            loop {
                if state.opened != which {
                    return;
                }
                if state.closing {
                    closed_at.get_or_insert_with(Instant::now);
                    break buffer.len();
                }
                let room = RECEIVE_LIMIT.saturating_sub(state.incoming.len());
                if room > 0 {
                    break room.min(buffer.len());
                }
                state = shared.wait_for(state, POLL);
            }
        };
        if closed_at.is_some_and(|at| at.elapsed() >= LINGER) {
            return;
        }
        match stream.read(&mut buffer[..room]) {
            Ok(0) => {
                if closed_at.is_none() {
                    shared.end(which, Failure::closed_by_peer(host, port));
                }
                return;
            }
            Ok(count) => {
                let mut state = shared.lock();
                if closed_at.is_none() && state.opened == which {
                    state.incoming.extend(&buffer[..count]);
                }
            }
            Err(error) if waited(&error) => {}
            Err(error) => {
                if closed_at.is_none() {
                    shared.end(which, os_errors::lost(&error, host, port, Doing::Receiving));
                }
                return;
            }
        }
    }
}

/// Whether this system reports a read that waited past its timeout as `TimedOut`, as Windows does.
/// The other systems report it as a read that would block, and `TimedOut` there is a connection the
/// system gave up on.
const READ_TIMEOUT_IS_TIMED_OUT: bool = cfg!(windows);

/// Whether a read ended only because nothing arrived within [`POLL`].
fn waited(error: &io::Error) -> bool {
    let kind = error.kind();
    kind == io::ErrorKind::WouldBlock
        || kind == io::ErrorKind::Interrupted
        || (READ_TIMEOUT_IS_TIMED_OUT && kind == io::ErrorKind::TimedOut)
}
