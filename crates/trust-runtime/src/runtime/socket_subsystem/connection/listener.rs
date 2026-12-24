//! The ports the program's `Comm.TcpServer` blocks listen on (specification 49 §5 item 1, §10 item
//! 1). Each address and port is one task of the network thread, however many blocks give it. It
//! checks the port against `[runtime.sockets] listen` and listens, and hands each client to the
//! block the core's rules choose (`trust_runtime_core::sockets::server`), whose connection then
//! runs it as a client's connection runs. A client may wait for a block to take its last bytes. The port
//! tries again `RetryTime` after it could not listen, and stops listening when no block gives it.
//! The task reports to the blocks what the port did; the core decides what each block shows.

use std::io;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use rustc_hash::FxHashMap;
use socket2::SockRef;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{watch, Notify};
use tokio::time::Instant;
use trust_runtime_core::sockets::cause::{listening_on, Failure};
use trust_runtime_core::sockets::client::{Carried, Ends, Event};
use trust_runtime_core::sockets::server::{NewClient, Port};
use trust_runtime_core::sockets::SocketAllowList;

use super::super::{os_errors, tcp_options};
use super::{begin, exchange, AllowList, Begun, Connection, Network, Shared};

/// How often the port asks for a block before it turns a client away, the network thread looking at
/// its connections between, so that a client finds the block of one that left before it came (§5 item
/// 1). The computer has that end by then. The thread needs a look to learn of it and its connection's
/// task a turn to read up to it, and one more of each for a connection that it only just began; the
/// rest is a margin, which costs microseconds.
const LOOKS: u8 = 16;

/// A client that the port accepted: its connection and its address.
type Arrival = (TcpStream, SocketAddrV4);

/// What the port did with a client.
enum Handed {
    /// A block serves it, or the port turned it away.
    Done,
    /// It waits: for a block to take the last bytes of the client that left it, or for the scan to
    /// take what the port's blocks did.
    Waits(Arrival),
    /// The clients of all blocks are connected still.
    Taken(Arrival),
}

/// The ports the program's servers listen on, each by its `LocalHost` and `Port`.
#[derive(Default)]
pub(in crate::runtime::socket_subsystem) struct Listeners(FxHashMap<(String, u16), Listener>);

/// A port the scan keeps. Dropping it stops the listening; the clients' connections stay open
/// until their blocks close them.
struct Listener {
    group: Arc<Group>,
    /// Until its task starts: when to start it.
    waiting: Option<std::time::Instant>,
}

/// A block on a port, named by its connection: a block keeps its connection while it stays on
/// the port (§5 item 5), and one that leaves or moves gets a new one, which has no client.
#[derive(Clone)]
struct Served(Arc<Shared>);

impl PartialEq for Served {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// A block as the port's rules take it: its connection, its `RetryTime` and whether it serves one
/// client only (§14 item 8).
type Member = (Served, Duration, bool);

/// What a port's last attempt to listen did.
#[derive(Clone)]
enum Status {
    /// No attempt yet.
    Starting,
    Listening,
    /// It could not listen, for the failure, at the time given.
    Failed(Failure, std::time::Instant),
}

/// A port as its task and the scan share it.
struct Group {
    state: Mutex<GroupState>,
    /// Wakes the port's task once the scan closed it, changed when it tries again, or took what a
    /// block did that held what its traffic keeps (§8 item 3).
    wake: Arc<Notify>,
}

struct GroupState {
    /// Its blocks, in the order of the walk.
    port: Port<Served>,
    status: Status,
    /// The scan closed the port.
    closing: bool,
}

impl GroupState {
    /// When the port tries again after a failure at `at`: the shortest `RetryTime` of the blocks
    /// on it now after that (§5 item 1).
    fn retry_after(&self, at: std::time::Instant) -> std::time::Instant {
        at + self.port.retry().unwrap_or_default()
    }

    /// When the port tries again after it could not listen; none while it has not failed.
    fn next_attempt(&self) -> Option<std::time::Instant> {
        match &self.status {
            Status::Failed(_, at) => Some(self.retry_after(*at)),
            Status::Starting | Status::Listening => None,
        }
    }

    /// Whether what each of the port's blocks did since the scan last took it has room for more
    /// (`State::waiting_full`), so that the port may take a client or try to listen again.
    fn has_room(&self) -> bool {
        !self
            .port
            .blocks()
            .any(|served| served.0.lock().waiting_full())
    }
}

impl Listeners {
    /// Sets the blocks enabled on each port, in the order of the walk, each by its connection,
    /// with its `RetryTime` (§5 item 1) and whether it serves one client only (§14 item 8). A port
    /// that no block gives stops listening, and a new one listens once [`Self::start`] starts it. A
    /// block new to a port shows what the port did: its listening, or why it could not listen (§8
    /// item 2).
    pub(in crate::runtime::socket_subsystem) fn set<'a>(
        &mut self,
        blocks: impl IntoIterator<Item = (&'a str, u16, &'a Connection, Duration, bool)>,
    ) {
        let mut ports: FxHashMap<(String, u16), Vec<Member>> = FxHashMap::default();
        for (host, port, connection, retry, once) in blocks {
            ports.entry((host.to_string(), port)).or_default().push((
                Served(Arc::clone(&connection.shared)),
                retry,
                once,
            ));
        }
        self.0.retain(|key, _| ports.contains_key(key));
        for (key, blocks) in ports {
            let listener = self.0.entry(key).or_insert_with(Listener::new);
            let next = listener.group.set(blocks);
            // A port whose task could not start yet tries again when its blocks now give.
            if let (Some(waiting), Some(next)) = (&mut listener.waiting, next) {
                *waiting = next;
            }
        }
    }

    /// Starts the task of each port that has none, unless its next try is not due. A computer that
    /// cannot start the network thread, out of threads, fails the attempt, and the next try comes
    /// after the port's `RetryTime` (§5 item 1).
    pub(in crate::runtime::socket_subsystem) fn start(
        &mut self,
        network: &mut Network,
        allow: &Arc<AllowList>,
    ) {
        let now = std::time::Instant::now();
        for ((host, port), listener) in &mut self.0 {
            if listener.waiting.take_if(|from| *from <= now).is_none() {
                continue;
            }
            match network.runtime() {
                Ok(runtime) => {
                    runtime.spawn(listen(
                        Arc::clone(&listener.group),
                        host.clone(),
                        *port,
                        Arc::clone(allow),
                    ));
                }
                Err(error) => {
                    let failure = os_errors::other("start the network thread", &error);
                    listener.waiting = Some(listener.group.failed(failure));
                }
            }
        }
    }

    /// Stops listening on every port: the resource stopped or restarted (§4 item 7).
    pub(in crate::runtime::socket_subsystem) fn clear(&mut self) {
        self.0.clear();
    }
}

impl Listener {
    fn new() -> Self {
        Self {
            group: Arc::new(Group {
                state: Mutex::new(GroupState {
                    port: Port::default(),
                    status: Status::Starting,
                    closing: false,
                }),
                wake: Arc::new(Notify::new()),
            }),
            waiting: Some(std::time::Instant::now()),
        }
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.group.lock().closing = true;
        self.group.wake.notify_one();
    }
}

impl Group {
    fn lock(&self) -> MutexGuard<'_, GroupState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits until what each of the port's blocks did since the scan last took it has room for
    /// more ([`GroupState::has_room`]): true, or false once the scan closed the port.
    async fn room(&self) -> bool {
        loop {
            {
                let state = self.lock();
                if state.closing {
                    return false;
                }
                if state.has_room() {
                    return true;
                }
            }
            // A wake between the read and this wait is kept for it (`Notify::notify_one`).
            self.wake.notified().await;
        }
    }

    /// Sets the port's blocks, in the order of the walk, with their `RetryTime` and whether each
    /// serves one client only. A block that did not follow the port before shows what the port did
    /// (§8 item 2), and wakes the port's task once the scan takes what it did (§8 item 3): one new to
    /// the port, or one that served one client only and no longer does. After a failure, the
    /// blocks now on the port give when it tries again (§5 item 1): each block shows that time,
    /// and the port's task waits for it. A client that waits for a block looks for one again. Gives
    /// the time of the next attempt, none while the port has not failed.
    fn set(&self, blocks: Vec<Member>) -> Option<std::time::Instant> {
        let mut state = self.lock();
        let followed: Vec<Served> = state.port.followers().cloned().collect();
        state.port.set(blocks);
        for served in state.port.followers() {
            if followed.contains(served) {
                continue;
            }
            served.0.lock().port_wake = Some(Arc::clone(&self.wake));
            match &state.status {
                Status::Starting => {}
                Status::Listening => served.0.push(Event::Listening),
                Status::Failed(failure, _) => {
                    served.0.lock().event(Event::Failed(failure.clone()));
                }
            }
        }
        let next = state.next_attempt();
        if next.is_some() {
            for served in state.port.followers() {
                served.0.lock().next_attempt = next;
            }
        }
        drop(state);
        self.wake.notify_one();
        next
    }

    /// The port listens: each block that follows it shows it (§5 item 1, §8 item 2).
    fn listening(&self) {
        let mut state = self.lock();
        state.status = Status::Listening;
        for served in state.port.followers() {
            served.0.push(Event::Listening);
        }
    }

    /// The port could not listen, for `failure`: each block that follows it shows it, unless it
    /// serves a client, and the next attempt comes after the shortest `RetryTime` of its blocks (§5
    /// item 1), at the time this gives.
    fn failed(&self, failure: Failure) -> std::time::Instant {
        let mut state = self.lock();
        let at = std::time::Instant::now();
        let next = state.retry_after(at);
        for served in state.port.followers() {
            let mut block = served.0.lock();
            block.event(Event::Failed(failure.clone()));
            block.next_attempt = Some(next);
        }
        state.status = Status::Failed(failure, at);
        next
    }

    /// Waits until the port tries again after it could not listen, at the time its blocks give,
    /// which a change of them may bring forward or put back (§5 item 1). An accepted client can
    /// still take a free block in the meantime. False once the scan closed the port.
    async fn retried(self: &Arc<Self>, waits: &mut Option<Arrival>) -> bool {
        loop {
            let next = {
                let state = self.lock();
                if state.closing {
                    return false;
                }
                match state.next_attempt() {
                    Some(next) => next,
                    None => return true,
                }
            };
            if let Some(arrival) = waits.take() {
                *waits = self.place(arrival).await;
            }
            if std::time::Instant::now() >= next {
                return true;
            }
            // A wake between the read and this wait is kept for it (`Notify::notify_one`).
            tokio::select! {
                () = self.wake.notified() => {}
                () = tokio::time::sleep_until(Instant::from_std(next)) => {}
            }
        }
    }

    /// Gives `arrival` to a block, or turns it away once the clients of all blocks are connected
    /// still when the network thread has looked at them again ([`LOOKS`]). Gives back a client that
    /// waits.
    async fn place(self: &Arc<Self>, mut arrival: Arrival) -> Option<Arrival> {
        for look in 1..=LOOKS {
            match self.hand_over(arrival, look == LOOKS) {
                Handed::Done => return None,
                Handed::Waits(waits) => return Some(waits),
                Handed::Taken(taken) => arrival = taken,
            }
            // The thread polls the network before this task goes on.
            tokio::task::yield_now().await;
        }
        None
    }

    /// Gives a new client, its connection and its address, to the first block on the port that is
    /// free, which runs it as a client's connection (§5 item 1). The client takes its number and its
    /// block shows it at once, before the connection's task runs and before the next client comes,
    /// so that a scan that shows a client shows those before it (§5 item 1, §14 item 2). While what
    /// a block did waits for the scan, the client waits too (§8 item 3). When the clients of all
    /// blocks are connected still, and with `turn_away`, the connection closes at once, and the
    /// port's first block records the client as turned away.
    fn hand_over(self: &Arc<Self>, (stream, client): Arrival, turn_away: bool) -> Handed {
        let mut state = self.lock();
        if !state.has_room() {
            return Handed::Waits((stream, client));
        }
        let served = loop {
            match state.port.hand_over() {
                // A block the scan switched off or moved since it last set the port, which its
                // next setting removes: the client goes to the next block.
                NewClient::Served(served) if served.0.closing() => {}
                NewClient::Served(served) => break Some(served.clone()),
                NewClient::Waits => return Handed::Waits((stream, client)),
                NewClient::TurnedAway => break None,
            }
        };
        if let Some(served) = served {
            drop(state);
            let begun = start(&served, stream, client);
            tokio::spawn(serve(Arc::clone(self), served, begun, client));
            return Handed::Done;
        }
        if !turn_away {
            return Handed::Taken((stream, client));
        }
        if let Some(recorder) = state.port.recorder() {
            // In its place among what the recorder's own connection did (§8 item 3).
            let local = local_address(&stream);
            recorder.0.lock().turned_away(Ends {
                local,
                peer: client,
            });
        }
        Handed::Done
    }

    /// The client of `served` has left. A block that follows the port again while it cannot listen
    /// then shows why, as the port's other blocks do (§5 item 1).
    fn left(&self, served: &Served) {
        let mut state = self.lock();
        if !state.port.left(served) {
            return;
        }
        let next = state.next_attempt();
        if let Status::Failed(failure, _) = &state.status {
            let mut block = served.0.lock();
            block.event(Event::Failed(failure.clone()));
            block.next_attempt = next;
        }
    }

    /// The block `served` has taken the last bytes of the client that left: it serves the next one,
    /// which may wait for it (§5 item 1).
    fn free(&self, served: &Served) {
        self.lock().port.free(served);
        self.wake.notify_one();
    }
}

/// The port's task: an attempt to listen, the clients while it listens, and the shortest
/// `RetryTime` of its blocks after it could not listen, until the scan closes it (§5 item 1).
async fn listen(group: Arc<Group>, host: String, port: u16, allow: Arc<AllowList>) {
    let mut changes = allow.changes();
    // A client we have accepted stays connected even if a changed list closes the listener.
    let mut waits = None;
    // While the debugger holds the program, what the port's blocks did waits for the scan after
    // it; once a block's holds what its traffic keeps, the next attempt to listen waits for that
    // scan too (§8 item 3).
    while group.room().await {
        let allowed = Arc::clone(&changes.borrow_and_update());
        let failure = match bind(&allowed, &host, port).await {
            Ok(listener) => {
                group.listening();
                match accept(&group, &listener, (&host, port), &mut changes, &mut waits).await {
                    Some(failure) => failure,
                    None => return,
                }
            }
            Err(failure) => failure,
        };
        group.failed(failure);
        if !group.retried(&mut waits).await {
            return;
        }
    }
}

/// Listens on `host`, empty for every interface, and `port`, as `allow` allows (§3, §5 item 1).
async fn bind(allow: &SocketAllowList, host: &str, port: u16) -> Result<TcpListener, Failure> {
    let local = allow.check_listen(host, port)?;
    let address = SocketAddrV4::new(local.unwrap_or(Ipv4Addr::UNSPECIFIED), port);
    TcpListener::bind(SocketAddr::V4(address))
        .await
        .map_err(|error| os_errors::listen_failure(&error, host, port))
}

/// Hands each client to its block until the scan closes the port, which gives none; or until the
/// port cannot go on listening, which gives why: a changed list no longer allows it (§3 item 5), or
/// the computer cannot accept a client. A client waits for a block that has yet to take the last
/// bytes of the client before it (§5 item 1). While the debugger holds the program, what the port's
/// blocks did waits for the scan after it; once a block's holds what its traffic keeps, the port
/// takes no client until that scan (§8 item 3). While one client waits, the others wait behind it in
/// the system's queue. Only the end of the port's task closes a client still waiting.
async fn accept(
    group: &Arc<Group>,
    listener: &TcpListener,
    (host, port): (&str, u16),
    changes: &mut watch::Receiver<Arc<SocketAllowList>>,
    waits: &mut Option<Arrival>,
) -> Option<Failure> {
    loop {
        if let Some(arrival) = waits.take() {
            *waits = group.place(arrival).await;
        }
        let takes = waits.is_none() && group.lock().has_room();
        tokio::select! {
            // The scan closed the port, changed its blocks or took what one did, or a block is free
            // again. A wake before this wait is kept for it (`Notify::notify_one`).
            () = group.wake.notified() => {
                if group.lock().closing {
                    return None;
                }
            }
            Ok(()) = changes.changed() => {
                if let Err(failure) = changes.borrow_and_update().check_listen(host, port) {
                    return Some(failure);
                }
            }
            accepted = listener.accept(), if takes => match accepted {
                Ok((stream, SocketAddr::V4(client))) => *waits = Some((stream, client)),
                // A port of an IPv4 address has IPv4 clients only.
                Ok((_, SocketAddr::V6(_))) => {}
                Err(error) if gone(&error) => {}
                Err(error) => {
                    let what = format!("accept a client on {}", listening_on(host, port));
                    return Some(os_errors::other(&what, &error));
                }
            },
        }
    }
}

/// Whether accepting failed for the one client, which left before the port accepted it: the port
/// goes on with the next.
fn gone(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::ConnectionAborted
            | io::ErrorKind::ConnectionReset
            | io::ErrorKind::ConnectionRefused
            | io::ErrorKind::Interrupted
            | io::ErrorKind::WouldBlock
            | io::ErrorKind::TimedOut
            | io::ErrorKind::HostUnreachable
            | io::ErrorKind::NetworkUnreachable
            | io::ErrorKind::NetworkDown
    )
}

/// Begins the connection of the client from `client` for its block, `served`, which shows it open:
/// the connection sends at once and probes its client as a client's connection does (§4 item 4,
/// §8 item 6), and a server's diagnosis makes no test connection, so it takes no turn. Gives it
/// with the silence that loses it; none when the scan closed the block, or when the connection's
/// options could not be set, which the block shows as a client that came and went, and why.
fn start(
    served: &Served,
    stream: TcpStream,
    client: SocketAddrV4,
) -> Option<(Begun<'static>, Duration)> {
    let keep_alive = served.0.lock().timing.keep_alive;
    let options = stream
        .set_nodelay(true)
        .and_then(|()| tcp_options::set(&SockRef::from(&stream), keep_alive));
    match options {
        Ok(()) => begin(&served.0, stream, client, None)
            .map(|begun| (begun, tcp_options::silence(keep_alive))),
        Err(error) => {
            let local = local_address(&stream);
            let ended = os_errors::other("set the connection's options", &error);
            let mut block = served.0.lock();
            let ends = Ends {
                local,
                peer: client,
            };
            served.0.opened(&mut block, Event::Connected(ends));
            block.event(Event::Ended(ended, Carried::default()));
            None
        }
    }
}

/// Runs the connection that [`start`] began for its block, `served`, until it ends, and frees the
/// block for the next client once it has taken the last of its bytes (§5 item 2).
async fn serve(
    group: Arc<Group>,
    served: Served,
    begun: Option<(Begun<'static>, Duration)>,
    client: SocketAddrV4,
) {
    if let Some((begun, silence)) = begun {
        let host = client.ip().to_string();
        exchange(&served.0, begun, (&host, client.port()), silence).await;
    }
    group.left(&served);
    served.0.emptied().await;
    group.free(&served);
}

/// This runtime's address and port of `stream`, when the operating system gives them.
fn local_address(stream: &TcpStream) -> Option<SocketAddrV4> {
    match stream.local_addr() {
        Ok(SocketAddr::V4(local)) => Some(local),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
