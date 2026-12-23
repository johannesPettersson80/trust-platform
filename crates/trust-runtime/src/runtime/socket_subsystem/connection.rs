//! One `Comm.TcpClient`'s connection, a task of the runtime's network thread (specification 49 §4,
//! §10 item 1); a `Comm.UdpSocket`'s socket is one too (`datagrams`). It checks the block's address against `[runtime.sockets]` and resolves a name
//! (§3), connects within `Timeout`, and connects again `RetryTime` after a failed attempt or a lost
//! connection. It hands each send to the network and keeps the bytes that arrive for the block.
//! The scan gives it its orders and takes what it did, and never waits for the network. Closing it
//! ends an attempt at once, the resolution of a name included.

use std::collections::VecDeque;
use std::future::Future;
use std::io;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, ToSocketAddrs};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use socket2::SockRef;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::TcpStream;
use tokio::runtime::{Builder, Runtime};
use tokio::sync::{watch, Notify};
use tokio::task::JoinHandle;
use tokio::time::Instant;
use trust_runtime_core::sockets::cause::Failure;
use trust_runtime_core::sockets::client::{Carried, Ends, Event};
use trust_runtime_core::sockets::traffic::{Bytes, Direction, Limits};
use trust_runtime_core::sockets::udp::Sources;
use trust_runtime_core::sockets::{AddressCheck, NameCheck, SocketAllowList};

use super::os_errors::{self, Doing};
use super::tcp_options;
use super::traffic::{utc_us, Happened};
use super::turn::{Attempt, Open, Turn};

mod datagrams;
mod listener;
#[cfg(test)]
mod tests;

use self::datagrams::{Datagram, Outgoing};
pub(super) use self::listener::Listeners;

/// The most received bytes a connection keeps that its block has not taken. Past it the connection
/// reads no more, so TCP's flow control slows a peer that sends faster than the program reads (§4
/// item 3).
const RECEIVE_LIMIT: usize = 64 * 1024;
/// The most bytes one read takes, and the most of a send that one write hands to the network (§4
/// item 4).
const CHUNK: usize = 16 * 1024;
/// How long a closed connection reads on, so that the bytes already handed to the network go before
/// its socket closes (§4 item 1).
const LINGER: Duration = Duration::from_secs(5);

/// The timing of a block's attempts, from its inputs (§4 item 1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Timing {
    /// `Timeout`.
    pub(super) timeout: Duration,
    /// `Timeout` as its `TIME` literal, which the texts of `NoAnswer` and `CannotResolve` give.
    pub(super) timeout_text: String,
    /// `RetryTime`.
    pub(super) retry: Duration,
    /// `KeepAlive` in whole seconds; none for no probes (§8 item 6).
    pub(super) keep_alive: Option<Duration>,
}

/// `[runtime.sockets]` as the attempts read it: a changed list reaches each connection's next
/// attempt, and each listening port at once (§3 item 5).
pub(super) struct AllowList(watch::Sender<Arc<SocketAllowList>>);

impl Default for AllowList {
    fn default() -> Self {
        Self(watch::Sender::new(Arc::default()))
    }
}

impl AllowList {
    /// Takes `allow` for the attempts that follow.
    pub(super) fn set(&self, allow: SocketAllowList) {
        self.0.send_replace(Arc::new(allow));
    }

    fn current(&self) -> Arc<SocketAllowList> {
        Arc::clone(&self.0.borrow())
    }

    /// The list as it changes from now on.
    fn changes(&self) -> watch::Receiver<Arc<SocketAllowList>> {
        self.0.subscribe()
    }
}

/// The runtime's network thread (§10 item 1), started with the first connection: every connection
/// of the program's blocks is one of its tasks.
#[derive(Default)]
pub(super) struct Network {
    runtime: Option<Runtime>,
    counts: Arc<Counts>,
}

/// What the scans and the tasks of the network thread count for each other.
#[derive(Default)]
struct Counts {
    /// The cycle the scans are at, which each piece of a connection's traffic takes (§8 item 3).
    cycle: AtomicU64,
    /// How many connections and UDP sockets of the program's blocks have opened, which gives each
    /// its number (§14 item 2).
    opened: AtomicU64,
}

impl Network {
    /// The thread's runtime, started now when it was not.
    fn runtime(&mut self) -> io::Result<&Runtime> {
        let runtime = match self.runtime.take() {
            Some(runtime) => runtime,
            None => Builder::new_multi_thread()
                .worker_threads(1)
                .thread_name("trust-sockets")
                .enable_io()
                .enable_time()
                .build()?,
        };
        Ok(self.runtime.insert(runtime))
    }

    /// Notes that the scans are at `cycle`: the scan that runs, or between two scans the next one
    /// (§8 item 3).
    pub(super) fn set_cycle(&self, cycle: u64) {
        self.counts.cycle.store(cycle, Ordering::Relaxed);
    }

    /// How many connections and UDP sockets of the program's blocks have opened. The blocks written
    /// before a scan show those that had when the first write began (§4 item 3, §5 item 1).
    pub(super) fn opened(&self) -> u64 {
        self.counts.opened.load(Ordering::Acquire)
    }
}

impl Drop for Network {
    fn drop(&mut self) {
        // The runtime's end waits neither for a connection's last bytes nor for a name's
        // resolution.
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

/// A block's connection: what its task shares with the scan. Dropping it closes the connection;
/// the bytes already handed to the network still go.
pub(super) struct Connection {
    shared: Arc<Shared>,
    /// Until its task starts: the address to connect to, and when to start it.
    waiting: Option<Waiting>,
}

/// What a connection did since the scan last took it, as the runtime closes it (§8 items 2 and 3).
#[derive(Default)]
pub(super) struct Last {
    /// What it did, its events and its bytes, and for a server's first block the clients its port
    /// turned away (§5 item 1), in order.
    pub(super) happened: Vec<Happened>,
    /// The bytes it, or the last one, carried each way.
    pub(super) carried: Carried,
}

/// A connection whose task has not started.
struct Waiting {
    host: String,
    port: u16,
    from: std::time::Instant,
    /// The block's turn, which its attempts take (§8 item 4).
    turn: Arc<Turn>,
    /// The task opens a UDP socket on `host`, a `LocalHost`, and `port`, a `LocalPort`, instead of
    /// connecting to them (§6 item 1).
    socket: bool,
}

struct Shared {
    state: Mutex<State>,
    /// Wakes the connection's task: the scan closed it, handed it a send or took received bytes.
    wake: Notify,
    counts: Arc<Counts>,
}

struct State {
    timing: Timing,
    /// The scan closed the connection.
    closing: bool,
    /// A connection is open, which a send can reach.
    open: bool,
    /// The number of the open connection or of the last one, 0 before the first (§14 item 2).
    number: u64,
    /// The number of the connection that the scan has seen open: it takes the bytes of that one
    /// only (§4 item 3), and hands its sends to that one only (§4 item 4).
    seen: u64,
    /// The sends the scan handed over, each with its number, in order, until the connection takes
    /// them.
    outgoing: VecDeque<(u32, Vec<u8>)>,
    /// What the connection did since the scan last took it, its events and its bytes, and for a
    /// server's first block the clients its port turned away, in order (§5 item 1, §8 items 2 and
    /// 3).
    happened: Vec<Happened>,
    /// The bytes that arrived, in order, which the block has not taken.
    incoming: VecDeque<u8>,
    /// A UDP socket: the sends the scan handed over, in order, until the socket takes them.
    outgoing_datagrams: VecDeque<Outgoing>,
    /// A UDP socket: the datagrams that arrived, in order, which the block has not taken, and the
    /// bytes they hold (§6 item 2).
    datagrams: VecDeque<Datagram>,
    datagram_bytes: usize,
    /// A UDP socket: the destinations its sends reached by a name and the senders of the
    /// datagrams it took, from its opening to its close (§6 items 2 and 3).
    sources: Sources,
    /// The bytes the open connection, or the last one, carried each way (§8 item 2).
    carried: Carried,
    /// When the next attempt comes, after a failed attempt or an end (§9).
    next_attempt: Option<std::time::Instant>,
    /// For a server's block: the wake of its port's task, which may wait for the scan to take what
    /// the port's blocks did (§8 item 3).
    port_wake: Option<Arc<Notify>>,
}

impl State {
    /// Notes `event`, which happened now.
    fn event(&mut self, event: Event) {
        self.happened.push(Happened::Event(event, utc_us()));
    }

    /// Notes `ends`, a client that the server's port turned away now, which this block's link
    /// records (§5 item 1).
    fn turned_away(&mut self, ends: Ends) {
        self.happened.push(Happened::TurnedAway(ends, utc_us()));
    }

    /// Whether what the connection did since the scan last took it holds what the block's
    /// traffic keeps, 4,096 pieces or 64 KiB of bytes (§8 item 3). Until the scan takes it, the
    /// connection then makes no attempt, and its port takes no client and makes no attempt to
    /// listen; what an open connection reads meanwhile stays within what its block has not taken
    /// (`RECEIVE_LIMIT`).
    fn waiting_full(&self) -> bool {
        let keeps = Limits::COMPUTER;
        self.happened.len() >= keeps.pieces
            || self
                .happened
                .iter()
                .map(Happened::byte_count)
                .sum::<usize>()
                >= keeps.bytes
    }

    /// Notes `data`, which went `direction` now on the connection between `ends`, in `cycle` (§8
    /// item 3).
    fn bytes(&mut self, direction: Direction, ends: Ends, data: &[u8], cycle: u64) {
        self.happened.push(Happened::Bytes(
            Bytes {
                direction,
                cycle,
                ends,
                data: data.to_vec(),
                datagram: false,
            },
            utc_us(),
        ));
    }

    /// Notes `event`, a failed attempt or an end, and when the next attempt comes: `RetryTime`
    /// from now (§4 item 1, §9).
    fn down(&mut self, event: Event) -> std::time::Instant {
        self.event(event);
        let next = std::time::Instant::now() + self.timing.retry;
        self.next_attempt = Some(next);
        next
    }
}

impl Shared {
    fn new(timing: Timing, counts: Arc<Counts>) -> Self {
        Self {
            state: Mutex::new(State {
                timing,
                closing: false,
                open: false,
                number: 0,
                seen: 0,
                outgoing: VecDeque::new(),
                happened: Vec::new(),
                incoming: VecDeque::new(),
                outgoing_datagrams: VecDeque::new(),
                datagrams: VecDeque::new(),
                datagram_bytes: 0,
                sources: Sources::default(),
                carried: Carried::default(),
                next_attempt: None,
                port_wake: None,
            }),
            wake: Notify::new(),
            counts,
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn push(&self, event: Event) {
        self.lock().event(event);
    }

    /// The cycle the scans are at now (§8 item 3).
    fn cycle(&self) -> u64 {
        self.counts.cycle.load(Ordering::Relaxed)
    }

    /// Notes in `state` `event`, that a connection or a UDP socket opened, with the next number of
    /// all those of the blocks (§14 item 2).
    fn opened(&self, state: &mut State, event: Event) {
        state.number = self.counts.opened.fetch_add(1, Ordering::AcqRel) + 1;
        state.event(event);
    }

    fn closing(&self) -> bool {
        self.lock().closing
    }

    /// The timing of the next attempt, unless the scan closed the connection.
    fn next_timing(&self) -> Option<Timing> {
        let state = self.lock();
        (!state.closing).then(|| state.timing.clone())
    }

    /// Ends once the scan closed the connection.
    async fn closed(&self) {
        while !self.closing() {
            self.wake.notified().await;
        }
    }

    /// Ends once the block has taken the last bytes of the connection that ended, or once the scan
    /// closed the connection: only then does another begin (§4 item 3).
    async fn emptied(&self) {
        loop {
            {
                let state = self.lock();
                if state.closing || state.incoming.is_empty() {
                    return;
                }
            }
            // A wake between the read and this wait is kept for it (`Notify::notify_one`).
            self.wake.notified().await;
        }
    }

    /// Waits until what the connection did since the scan last took it has room for more
    /// ([`State::waiting_full`]): true, or false once the scan closed the connection.
    async fn room(&self) -> bool {
        loop {
            {
                let state = self.lock();
                if state.closing {
                    return false;
                }
                if !state.waiting_full() {
                    return true;
                }
            }
            // A wake between the read and this wait is kept for it (`Notify::notify_one`).
            self.wake.notified().await;
        }
    }
}

impl Connection {
    /// Starts connecting to `host` and `port` with `timing`, as `allow` allows, as a task of the
    /// network thread, whose attempts take the block's `turn` (§8 item 4).
    pub(super) fn open(
        network: &mut Network,
        host: &str,
        port: u16,
        timing: Timing,
        allow: &Arc<AllowList>,
        turn: &Arc<Turn>,
    ) -> Self {
        let mut connection = Self {
            shared: Arc::new(Shared::new(timing, Arc::clone(&network.counts))),
            waiting: Some(Waiting {
                host: host.to_string(),
                port,
                from: std::time::Instant::now(),
                turn: Arc::clone(turn),
                socket: false,
            }),
        };
        connection.start(network, allow);
        connection
    }

    /// A server block's connection on `network`, with `timing`: the listener of its port hands it
    /// each client (§5 item 1), so it has no task of its own until then.
    pub(super) fn serving(network: &Network, timing: Timing) -> Self {
        Self {
            shared: Arc::new(Shared::new(timing, Arc::clone(&network.counts))),
            waiting: None,
        }
    }

    /// Starts the connection's task, unless it runs or its next try is not due. A computer that
    /// cannot start the network thread, out of threads, fails the attempt, and the next try comes
    /// `RetryTime` later (§4 item 1).
    pub(super) fn start(&mut self, network: &mut Network, allow: &Arc<AllowList>) {
        let Some(waiting) = self
            .waiting
            .take_if(|waiting| waiting.from <= std::time::Instant::now())
        else {
            return;
        };
        match network.runtime() {
            Ok(runtime) if waiting.socket => {
                runtime.spawn(datagrams::run(
                    Arc::clone(&self.shared),
                    waiting.host,
                    waiting.port,
                    Arc::clone(allow),
                ));
            }
            Ok(runtime) => {
                runtime.spawn(run(
                    Arc::clone(&self.shared),
                    waiting.host,
                    waiting.port,
                    Arc::clone(allow),
                    waiting.turn,
                ));
            }
            Err(error) => {
                let retry = self.shared.lock().timing.retry;
                self.shared.push(Event::Failed(os_errors::other(
                    "start the network thread",
                    &error,
                )));
                self.waiting = Some(Waiting {
                    from: std::time::Instant::now() + retry,
                    ..waiting
                });
            }
        }
    }

    /// Takes `timing` for the attempts that follow.
    pub(super) fn set_timing(&self, timing: Timing) {
        self.shared.lock().timing = timing;
    }

    /// Hands `bytes` to the connection that the scan has seen open as send `id`, behind the sends it
    /// has. A connection that ended before the send reached it takes nothing, and neither does one
    /// that opened since: the block notes the end, which ends the send with its cause (§4 item 4).
    pub(super) fn send(&self, id: u32, bytes: Vec<u8>) {
        let mut state = self.shared.lock();
        if state.open && state.number == state.seen {
            state.outgoing.push_back((id, bytes));
            drop(state);
            self.shared.wake.notify_one();
        }
    }

    /// The bytes the open connection, or the last one, carried each way so far.
    pub(super) fn carried(&self) -> Carried {
        self.shared.lock().carried
    }

    /// When the next attempt comes, after a failed attempt or an end; none before an attempt
    /// failed (§9).
    pub(super) fn next_attempt(&self) -> Option<std::time::Instant> {
        self.waiting
            .as_ref()
            .map(|waiting| waiting.from)
            .or_else(|| self.shared.lock().next_attempt)
    }

    /// What the connection did since the last call, in order, for a scan whose writes began when
    /// `opened` of the blocks' connections had opened ([`Network::opened`]): nothing while a
    /// connection that opened later is here, which the next scan shows (§4 item 3, §5 item 1). A
    /// connection, or its port, that waited for room for more goes on ([`State::waiting_full`]).
    pub(super) fn take_happened(&self, opened: u64) -> Vec<Happened> {
        let mut state = self.shared.lock();
        if state.number > opened {
            return Vec::new();
        }
        state.seen = state.number;
        let full = state.waiting_full();
        let happened = std::mem::take(&mut state.happened);
        let port_wake = if full { state.port_wake.clone() } else { None };
        drop(state);
        if full {
            self.shared.wake.notify_one();
            if let Some(port_wake) = port_wake {
                port_wake.notify_one();
            }
        }
        happened
    }

    /// The events of what the connection did since the last call, in order; its bytes and the
    /// clients its port turned away are dropped.
    #[cfg(test)]
    pub(super) fn take_events(&self) -> Vec<Event> {
        self.take_happened(u64::MAX)
            .into_iter()
            .filter_map(|happened| match happened {
                Happened::Event(event, _) => Some(event),
                Happened::Bytes(..) | Happened::TurnedAway(..) | Happened::Dropped(..) => None,
            })
            .collect()
    }

    /// How many pieces wait for the scan: what the connection did since the scan last took it.
    #[cfg(test)]
    pub(super) fn waiting(&self) -> usize {
        self.shared.lock().happened.len()
    }

    /// Whether what waits for the scan holds what the block's traffic keeps
    /// ([`State::waiting_full`]).
    #[cfg(test)]
    pub(super) fn waiting_full(&self) -> bool {
        self.shared.lock().waiting_full()
    }

    /// Closes the connection and gives what it did since the scan last took it. That is taken in
    /// the same step as the close, under one lock, so that nothing the connection does after the
    /// close counts (§8 item 2). A port that waited for room on the block goes on (§8 item 3).
    pub(super) fn close(self) -> Last {
        let mut state = self.shared.lock();
        state.closing = true;
        let last = Last {
            happened: std::mem::take(&mut state.happened),
            carried: state.carried,
        };
        let port_wake = state.port_wake.clone();
        drop(state);
        if let Some(port_wake) = port_wake {
            port_wake.notify_one();
        }
        last
    }

    /// The number of the connection that the scan has seen open last, one that has ended included; 0
    /// before the first (§14 item 2).
    pub(super) fn seen(&self) -> u64 {
        self.shared.lock().seen
    }

    /// Offers the bytes that arrived, at most `limit`, in order, to `deliver`, and drops those it
    /// took, all of them when it gives true: how many. The bytes of a connection that the scan has
    /// not seen open wait ([`Self::take_happened`]).
    pub(super) fn receive(&self, limit: usize, deliver: impl FnOnce(&[u8]) -> bool) -> usize {
        let mut state = self.shared.lock();
        if state.number != state.seen {
            return 0;
        }
        let count = state.incoming.len().min(limit);
        if count == 0 || !deliver(&state.incoming.make_contiguous()[..count]) {
            return 0;
        }
        state.incoming.drain(..count);
        drop(state);
        // A connection that waits for room reads on.
        self.shared.wake.notify_one();
        count
    }

    /// How many bytes of the connection that ended the block has not taken, for which the next one
    /// waits (§4 item 3); 0 while a connection is open.
    pub(super) fn left(&self) -> usize {
        let state = self.shared.lock();
        if state.open {
            0
        } else {
            state.incoming.len()
        }
    }

    /// Drops the bytes of the connection that ended, as the block's `RxBuffer` is out of reach: the
    /// next one does not wait for a block that takes none (§4 item 5).
    pub(super) fn drop_left(&self) {
        let mut state = self.shared.lock();
        if !state.open {
            state.incoming.clear();
            drop(state);
            self.shared.wake.notify_one();
        }
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.shared.lock().closing = true;
        self.shared.wake.notify_one();
    }
}

/// The connection's task: an attempt, the exchange while it is open, and `RetryTime` before the
/// next attempt, until the scan closes it. The next attempt comes when the failed attempt or the
/// end said it would (§9). Each attempt takes the block's `turn`, so that it never overlaps the
/// test connection of the block's diagnosis (§8 item 4).
async fn run(shared: Arc<Shared>, host: String, port: u16, allow: Arc<AllowList>, turn: Arc<Turn>) {
    let mut lookup = Lookup::default();
    loop {
        // While the debugger holds the program, what the connection did waits for the scan after
        // it; once that holds what the block's traffic keeps, the next attempt waits for that
        // scan too (§8 item 3).
        if !shared.room().await {
            return;
        }
        // While the block's diagnosis runs, the attempt waits for it to end (§8 item 4).
        let attempt = tokio::select! {
            () = shared.closed() => return,
            attempt = turn.attempt() => attempt,
        };
        let Some(timing) = shared.next_timing() else {
            return;
        };
        let allowed = allow.current();
        let reached = tokio::select! {
            () = shared.closed() => return,
            reached = connect(&host, port, &timing, &allowed, &mut lookup) => reached,
        };
        let next = match reached {
            Ok((stream, reached)) => {
                let silence = tcp_options::silence(timing.keep_alive);
                let Some(begun) = begin(&shared, stream, reached, Some(attempt)) else {
                    return;
                };
                match exchange(&shared, begun, (&host, port), silence).await {
                    Some(next) => next,
                    None => return,
                }
            }
            Err(failure) => {
                drop(attempt);
                shared.lock().down(Event::Failed(failure))
            }
        };
        tokio::select! {
            () = shared.closed() => return,
            () = tokio::time::sleep_until(Instant::from_std(next)) => {}
        }
        shared.emptied().await;
    }
}

/// One attempt, which ends within `Timeout`, a name's resolution included (§4 item 1): the
/// addresses `allow` lets the block reach, each tried in turn until one connects. The connection
/// sends a PLC protocol's requests at once, without waiting to gather more (§4 item 4), and its
/// keep-alive and its limit for unacknowledged bytes make a dead peer show (§8 item 6). The open
/// connection comes with the address and port it reached, a failure with the one it tried last
/// (§8 item 2).
async fn connect(
    host: &str,
    port: u16,
    timing: &Timing,
    allow: &SocketAllowList,
    lookup: &mut Lookup,
) -> Result<(TcpStream, SocketAddrV4), Failure> {
    // A `Timeout` past what the clock counts leaves the attempt to the closing alone.
    let deadline = Instant::now().checked_add(timing.timeout);
    let mut failure = None;
    for address in addresses(host, port, allow, deadline, timing, lookup).await? {
        let to = SocketAddrV4::new(address, port);
        match within(deadline, TcpStream::connect(SocketAddr::V4(to))).await {
            Some(Ok(stream)) => {
                return match stream
                    .set_nodelay(true)
                    .and_then(|()| tcp_options::set(&SockRef::from(&stream), timing.keep_alive))
                {
                    Ok(()) => Ok((stream, to)),
                    Err(error) => Err(os_errors::other("set the connection's options", &error)),
                };
            }
            Some(Err(error)) => {
                let tried = os_errors::connect_failure(&error, host, port, &timing.timeout_text);
                failure = Some(tried.at(to));
            }
            None => return Err(Failure::no_answer(host, port, &timing.timeout_text).at(to)),
        }
    }
    Err(failure.unwrap_or_else(|| Failure::cannot_resolve(host)))
}

/// What `future` gives, unless `deadline` passes first.
async fn within<T>(deadline: Option<Instant>, future: impl Future<Output = T>) -> Option<T> {
    match deadline {
        Some(deadline) => tokio::time::timeout_at(deadline, future).await.ok(),
        None => Some(future.await),
    }
}

/// The addresses a name resolves to, or why it does not.
type Answer = io::Result<Vec<SocketAddr>>;

/// A block's query to the name servers for a host, which may outlast the attempt that asked it (§4
/// item 1): while it is unanswered, the next attempt waits for it rather than asking again, so that
/// name servers that do not answer hold one query of each block, and one thread, at a time.
#[derive(Default)]
struct Lookup(Option<(String, JoinHandle<Answer>)>);

impl Lookup {
    /// The answer to the block's query for `host`, unless `deadline` passes first: to the query an
    /// earlier attempt asked for it, while it is unanswered, or else to the one `ask` asks now. An
    /// answer that came after its attempt failed is not used, nor is the one for another host, which
    /// a UDP socket's earlier send asked for: `host` is asked for after it (§6 item 3).
    async fn answer(
        &mut self,
        host: &str,
        deadline: Option<Instant>,
        ask: impl FnOnce() -> JoinHandle<Answer>,
    ) -> Option<Answer> {
        if let Some((asked, query)) = &mut self.0
            && (query.is_finished() || asked != host)
        {
            let _unused = within(deadline, query).await?;
            self.0 = None;
        }
        let (_, query) = self.0.get_or_insert_with(|| (host.to_string(), ask()));
        let answer = within(deadline, query).await?;
        self.0 = None;
        Some(answer.unwrap_or_else(|error| Err(io::Error::other(error))))
    }
}

/// The addresses the block may reach for `host` at `port` (§3 items 1 and 2): an IPv4 address the
/// lists allow, or those a name resolves to before `deadline` that they allow; a name that cannot
/// be allowed is refused without being resolved.
async fn addresses(
    host: &str,
    port: u16,
    allow: &SocketAllowList,
    deadline: Option<Instant>,
    timing: &Timing,
    lookup: &mut Lookup,
) -> Result<Vec<Ipv4Addr>, Failure> {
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
    // The operating system's resolver blocks, so it runs on a thread of its own.
    let ask = || {
        let name = host.to_string();
        tokio::task::spawn_blocking(move || -> Answer {
            Ok((name.as_str(), port).to_socket_addrs()?.collect())
        })
    };
    let resolved: Vec<Ipv4Addr> = match lookup.answer(host, deadline, ask).await {
        None => return Err(Failure::cannot_resolve_within(host, &timing.timeout_text)),
        Some(Err(_)) => return Err(Failure::cannot_resolve(host)),
        Some(Ok(found)) => found
            .into_iter()
            .filter_map(|address| match address {
                SocketAddr::V4(address) => Some(*address.ip()),
                SocketAddr::V6(_) => None,
            })
            .collect(),
    };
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

/// A send the connection took: its number, its bytes and how many went.
struct Sending {
    id: u32,
    bytes: Vec<u8>,
    sent: usize,
}

/// A connection that has begun for its block, which shows it open: [`exchange`] runs it. A
/// client's connection holds the turn of the attempt that opened it, which its block's turn counts
/// open until it closes (§8 item 4).
struct Begun<'a> {
    ends: Ends,
    opened: Option<Open<'a>>,
    reader: OwnedReadHalf,
    writer: OwnedWriteHalf,
}

/// Begins the connection `stream`, which reached `peer`, for the block of `shared`: the block shows
/// it open at once, and has taken the last bytes of the one before ([`Shared::emptied`]), as a write
/// never gives the bytes of two connections (§4 item 3). A client's connection comes with the
/// `attempt` that opened it. None when the scan closed the block.
fn begin<'a>(
    shared: &Shared,
    stream: TcpStream,
    peer: SocketAddrV4,
    attempt: Option<Attempt<'a>>,
) -> Option<Begun<'a>> {
    let local = match stream.local_addr() {
        Ok(SocketAddr::V4(local)) => Some(local),
        _ => None,
    };
    let ends = Ends { local, peer };
    // A client's diagnosis sees the connection open, and tests no port beside it, until it
    // closes (§8 item 4).
    let opened = attempt.map(|attempt| attempt.opened(peer));
    let (reader, writer) = stream.into_split();
    let mut state = shared.lock();
    if state.closing {
        return None;
    }
    state.open = true;
    state.carried = Carried::default();
    shared.opened(&mut state, Event::Connected(ends));
    drop(state);
    Some(Begun {
        ends,
        opened,
        reader,
        writer,
    })
}

/// Runs the connection that `begun` began to `host` and `port` until it ends: its reads and its
/// sends, side by side, counting the bytes each way (§8 item 2). A peer that answered nothing for
/// `silence` lost it (§8 item 6). None when the scan closed it; when it ended otherwise, the time
/// of the next attempt.
async fn exchange(
    shared: &Shared,
    begun: Begun<'_>,
    (host, port): (&str, u16),
    silence: Duration,
) -> Option<std::time::Instant> {
    let Begun {
        ends,
        opened,
        mut reader,
        mut writer,
    } = begun;
    let mut buffer = vec![0u8; CHUNK];
    let mut sending: Option<Sending> = None;
    let ended = loop {
        let room = {
            let mut state = shared.lock();
            if state.closing {
                state.open = false;
                None
            } else {
                if sending.is_none() {
                    sending = state.outgoing.pop_front().map(|(id, bytes)| Sending {
                        id,
                        bytes,
                        sent: 0,
                    });
                }
                Some(
                    RECEIVE_LIMIT
                        .saturating_sub(state.incoming.len())
                        .min(CHUNK),
                )
            }
        };
        let Some(room) = room else {
            drop(opened);
            linger(reader, writer).await;
            return None;
        };
        // Reads and writes are cancel-safe: the branch that does not complete loses no byte.
        tokio::select! {
            read = reader.read(&mut buffer[..room]), if room > 0 => match read {
                Ok(0) => break Failure::closed_by_peer(host, port),
                Ok(count) => {
                    let cycle = shared.cycle();
                    let mut state = shared.lock();
                    state.incoming.extend(&buffer[..count]);
                    state.carried.bytes_in = state.carried.bytes_in.saturating_add(bytes(count));
                    state.bytes(Direction::In, ends, &buffer[..count], cycle);
                }
                Err(error) => {
                    break os_errors::lost(&error, (host, port), Doing::Receiving, silence);
                }
            },
            written = write_some(&mut writer, sending.as_ref()), if sending.is_some() => {
                match written {
                    Ok(0) => {
                        let error = io::Error::from(io::ErrorKind::WriteZero);
                        break os_errors::lost(&error, (host, port), Doing::Sending, silence);
                    }
                    Ok(count) => {
                        let cycle = shared.cycle();
                        let mut state = shared.lock();
                        state.carried.bytes_out =
                            state.carried.bytes_out.saturating_add(bytes(count));
                        if let Some(send) = sending.as_ref() {
                            state.bytes(Direction::Out, ends, &next_part(send)[..count], cycle);
                        }
                        drop(state);
                        if let Some(send) = sending.as_mut() {
                            send.sent += count;
                            if send.sent >= send.bytes.len() {
                                shared.push(Event::Sent(send.id));
                                sending = None;
                            }
                        }
                    }
                    Err(error) => {
                        break os_errors::lost(&error, (host, port), Doing::Sending, silence);
                    }
                }
            },
            () = shared.wake.notified() => {}
        }
    };
    let mut state = shared.lock();
    state.open = false;
    let waiting = std::mem::take(&mut state.outgoing);
    let unsent = sending.map(|send| send.id).into_iter();
    for id in unsent.chain(waiting.into_iter().map(|(id, _)| id)) {
        state.event(Event::SendFailed(id, ended.clone()));
    }
    let carried = state.carried;
    let next = state.down(Event::Ended(ended, carried));
    drop(state);
    drop(opened);
    Some(next)
}

/// A count of bytes as the counters of a connection keep it.
fn bytes(count: usize) -> u64 {
    u64::try_from(count).unwrap_or(u64::MAX)
}

/// Hands the next part of `send` to the network: how many of its bytes it took.
async fn write_some(writer: &mut OwnedWriteHalf, send: Option<&Sending>) -> io::Result<usize> {
    match send {
        Some(send) => writer.write(next_part(send)).await,
        None => std::future::pending().await,
    }
}

/// The bytes of `send` that the next write hands to the network: those it has not sent, at most
/// [`CHUNK`] of them. Handed a whole large send at once, Windows ended the send at once although
/// its peer read nothing, so `Busy` did not follow the network (§4 item 4).
fn next_part(send: &Sending) -> &[u8] {
    let rest = &send.bytes[send.sent..];
    &rest[..rest.len().min(CHUNK)]
}

/// After the scan closed the connection: the bytes already handed to the network go before its end,
/// and what arrives is dropped until the peer closes too, for at most [`LINGER`], so that the
/// socket closes without resetting the connection (§4 item 1).
async fn linger(mut reader: OwnedReadHalf, mut writer: OwnedWriteHalf) {
    let _ = writer.shutdown().await;
    let mut buffer = [0u8; 4096];
    let _ = tokio::time::timeout(LINGER, async {
        while matches!(reader.read(&mut buffer).await, Ok(count) if count > 0) {}
    })
    .await;
}
