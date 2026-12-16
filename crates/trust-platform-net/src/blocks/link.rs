//! One block's connection on the chip's network: what its attempts, its listening and its open
//! connection do between the scans (specification 49 §4, §5, §8 and §10 item 2). The block's rules
//! are the portable core's; this runs them on a smoltcp socket that the program's pool lent the
//! block, as the computer's connection runs them on an operating system's.

use alloc::collections::VecDeque;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::net::{Ipv4Addr, SocketAddrV4};
use core::time::Duration;

use smoltcp::iface::SocketHandle;
use smoltcp::socket::tcp;
use smoltcp::time::Duration as StackDuration;
use smoltcp::wire::{IpAddress, IpListenEndpoint};
use trust_runtime_core::sockets::cause::Failure;
use trust_runtime_core::sockets::client::{Carried, Ends, Event};
use trust_runtime_core::sockets::link::{Happened, Last, Timing};
use trust_runtime_core::sockets::traffic::{Bytes, Direction};
use trust_runtime_core::sockets::{AddressCheck, NameCheck};

use super::lookup::{Looked, Lookup};
use super::{v4, Pass, SetView, SocketKind, Stage, BLOCK_BYTES, FIRST_PORT};

/// How long a connection that its block switched off closes, so that the bytes already handed to
/// the network go before its end, and what arrives meanwhile is dropped until the peer closes too:
/// the socket is reset after that (§4 item 1).
const LINGER_US: u64 = 5_000_000;

/// What a block asks its connection for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// Connect to `host` and `port`.
    Connect {
        /// The block's `Host`.
        host: String,
        /// The block's `Port`.
        port: u16,
    },
    /// Serve a client on `local_host`, empty for every interface, and `port`.
    Listen {
        /// The block's `LocalHost`.
        local_host: String,
        /// The block's `Port`.
        port: u16,
    },
}

/// Where the connection is.
enum Phase {
    /// Nothing is under way: the next attempt, or the next listening, is due at `due_us`.
    Idle { due_us: u64 },
    /// The host's name is being looked up, which waits for the network's one query while another
    /// block's runs.
    Resolving { lookup: Lookup, check: NameCheck },
    /// The connection to `to` is being made from `local_port`; `rest` are the addresses to try
    /// when it fails.
    Connecting {
        to: SocketAddrV4,
        local_port: u16,
        rest: Vec<Ipv4Addr>,
    },
    /// A server's socket listens.
    Listening,
    /// The connection is open.
    Open { ends: Ends },
}

/// A send the connection took: its number, its bytes and how many went.
struct Sending {
    id: u32,
    bytes: Vec<u8>,
    sent: usize,
}

/// A block's connection.
#[allow(
    clippy::struct_excessive_bools,
    reason = "each flag is one independent fact of the connection, which the phase does not give"
)]
pub(super) struct Link {
    pub(super) target: Option<Target>,
    timing: Timing,
    /// What waits for the scan holds at most these bytes and pieces (§8 item 3).
    limit_bytes: usize,
    limit_pieces: usize,
    phase: Phase,
    /// The pool's socket the connection uses, kept while the block is switched on (§10 item 2).
    pub(super) slot: Option<usize>,
    /// When the attempt in progress gives up, a name's lookup included.
    deadline_us: u64,
    /// The socket holds a connection of an earlier order, or the block was switched off: that
    /// connection closes before the link goes on.
    ending: bool,
    /// When the closing connection is reset if its peer has not closed too.
    linger_until: Option<u64>,
    /// Whether the server's `Listening` event has been noted since it last failed or was ordered.
    announced: bool,
    outgoing: Option<Sending>,
    incoming: VecDeque<u8>,
    carried: Carried,
    happened: Vec<Happened>,
    open: bool,
    /// When the open connection opened, in microseconds since 1970, or since the chip started
    /// while its clock is not set (§8 item 4).
    opened_us: u64,
    /// A diagnosis holds the block's turn: no attempt starts until it gives the turn back (§8
    /// item 4).
    turned: bool,
    /// The chip's clock at the last step, which the time until the next attempt counts from.
    stepped_us: u64,
}

/// A length of time in microseconds.
fn micros(time: Duration) -> u64 {
    u64::try_from(time.as_micros()).unwrap_or(u64::MAX)
}

/// A count of bytes as the counters of a connection keep it.
fn bytes_in(count: usize) -> u64 {
    u64::try_from(count).unwrap_or(u64::MAX)
}

/// The stack's time for a length of time.
fn stack_time(time: Duration) -> StackDuration {
    StackDuration::from_micros(micros(time))
}

impl Link {
    pub(super) fn new(timing: Timing, (limit_bytes, limit_pieces): (usize, usize)) -> Self {
        Self {
            target: None,
            timing,
            limit_bytes,
            limit_pieces,
            phase: Phase::Idle { due_us: 0 },
            slot: None,
            deadline_us: 0,
            ending: false,
            linger_until: None,
            announced: false,
            outgoing: None,
            incoming: VecDeque::new(),
            carried: Carried::default(),
            happened: Vec::new(),
            open: false,
            opened_us: 0,
            turned: false,
            stepped_us: 0,
        }
    }

    /// Asks for the connection `target`, whose attempts follow `timing`. A link that is connected
    /// or connecting to another target ends that first.
    pub(super) fn order(&mut self, target: Target, timing: Timing) {
        self.timing = timing;
        if self.target.as_ref() != Some(&target) {
            self.target = Some(target);
            self.ending = true;
            self.announced = false;
            self.open = false;
            self.outgoing = None;
            self.incoming.clear();
        }
    }

    pub(super) fn set_timing(&mut self, timing: Timing) {
        self.timing = timing;
    }

    /// Switches the link off: the connection closes from the next pump, and what it did since the
    /// scan last took it, with the bytes it carried, goes to the scan in the same step, so that
    /// nothing it does after counts (§8 item 2).
    pub(super) fn close(&mut self) -> Last {
        self.target = None;
        self.ending = true;
        self.open = false;
        self.outgoing = None;
        self.incoming.clear();
        Last {
            happened: core::mem::take(&mut self.happened),
            carried: self.carried,
        }
    }

    /// Whether the link still holds a socket of the pool, which its pumps give back once its
    /// connection is closed.
    pub(super) fn holds_socket(&self) -> bool {
        self.slot.is_some()
    }

    /// A send that the open connection takes, with its number: its bytes go to the network over
    /// the next pumps. Nothing happens without an open connection.
    pub(super) fn send(&mut self, id: u32, bytes: Vec<u8>) {
        if self.open {
            self.outgoing = Some(Sending { id, bytes, sent: 0 });
        }
    }

    /// Notes `ends`, a client that the server's port turned away at `utc_us`, which this block's
    /// link records (§5 item 1).
    pub(super) fn turned_away(&mut self, ends: Ends, utc_us: u64) {
        self.happened.push(Happened::TurnedAway(ends, utc_us));
    }

    pub(super) fn carried(&self) -> Carried {
        self.carried
    }

    pub(super) fn is_open(&self) -> bool {
        self.open
    }

    /// Takes the block's turn for a diagnosis, once no attempt is under way (§8 item 4).
    pub(super) fn take_turn(&mut self) -> bool {
        let attempting = self.target.is_some()
            && matches!(
                self.phase,
                Phase::Resolving { .. } | Phase::Connecting { .. }
            );
        if attempting {
            return false;
        }
        self.turned = true;
        true
    }

    /// Gives the turn back: the next attempt may start.
    pub(super) fn give_turn(&mut self) {
        self.turned = false;
    }

    /// The address and port the open connection reached, and since when (§8 item 4).
    pub(super) fn opened_since(&self) -> Option<(SocketAddrV4, u64)> {
        match self.phase {
            Phase::Open { ends } if self.open => Some((ends.peer, self.opened_us)),
            _ => None,
        }
    }

    /// The microseconds until the next attempt, from the last step, while the link waits to make
    /// it.
    pub(super) fn next_attempt_us(&self) -> Option<u64> {
        match self.phase {
            Phase::Idle { due_us } if self.target.is_some() => {
                Some(due_us.saturating_sub(self.stepped_us))
            }
            _ => None,
        }
    }

    /// What the connection did since the last call, in order.
    pub(super) fn take_happened(&mut self) -> Vec<Happened> {
        core::mem::take(&mut self.happened)
    }

    /// Offers the bytes that arrived, at most `limit`, in order, to `deliver`, and drops those it
    /// took, all of them when it gives true: how many.
    pub(super) fn receive(&mut self, limit: usize, deliver: impl FnOnce(&[u8]) -> bool) -> usize {
        let count = self.incoming.len().min(limit);
        if count == 0 || !deliver(&self.incoming.make_contiguous()[..count]) {
            return 0;
        }
        self.incoming.drain(..count);
        count
    }

    /// Whether what waits for the scan holds what the block's traffic keeps (§8 item 3): until the
    /// scan takes it, the connection makes no new attempt and reads no more.
    pub(super) fn waiting_full(&self) -> bool {
        self.happened.len() >= self.limit_pieces || self.waiting_bytes() >= self.limit_bytes
    }

    fn waiting_bytes(&self) -> usize {
        self.happened.iter().map(Happened::byte_count).sum()
    }

    /// How many bytes of traffic the connection may add before the scan takes what waits.
    fn traffic_room(&self) -> usize {
        if self.happened.len() >= self.limit_pieces {
            0
        } else {
            self.limit_bytes.saturating_sub(self.waiting_bytes())
        }
    }

    /// When the link next has work of its own, in microseconds on the chip's clock: an attempt or a
    /// listening that is due, or the end of the lookup or the connecting that is under way.
    pub(super) fn due_us(&self) -> Option<u64> {
        if let Some(until) = self.linger_until {
            return Some(until);
        }
        self.target.as_ref()?;
        match self.phase {
            Phase::Idle { due_us } => (!self.waiting_full() && !self.turned).then_some(due_us),
            Phase::Resolving { .. } | Phase::Connecting { .. } => Some(self.deadline_us),
            Phase::Listening | Phase::Open { .. } => None,
        }
    }

    fn note(&mut self, event: Event, pass: &Pass<'_>) {
        self.happened.push(Happened::Event(event, pass.utc_us));
    }

    /// Notes the failure of an attempt, and when the next comes: `RetryTime` from now (§4 item 1).
    fn fail(&mut self, failure: Failure, pass: &Pass<'_>) {
        self.announced = false;
        self.note(Event::Failed(failure), pass);
        self.phase = Phase::Idle {
            due_us: pass.now_us.saturating_add(micros(self.timing.retry)),
        };
    }

    /// Ends the lookup of a name that is under way, which frees the network's one query.
    fn cancel_lookup(&mut self, pass: &mut Pass<'_>) {
        if let Phase::Resolving { lookup, .. } = &mut self.phase {
            lookup.cancel(pass.sockets, pass.resolver);
        }
        self.phase = Phase::Idle { due_us: 0 };
    }

    /// Closes the connection the link's socket holds, if one is left, the way a computer does: the
    /// bytes already handed to the network go before its end, what arrives is dropped until the
    /// peer closes too, for at most [`LINGER_US`], and the connection is reset after that
    /// (§4 item 1). `true` once the socket is free.
    fn settle(&mut self, set: &mut SetView<'_>, pass: &mut Pass<'_>) -> bool {
        let Some(slot) = self.slot else {
            return true;
        };
        let socket = pass.sockets.get_mut::<tcp::Socket>(set.slots[slot].handle);
        if !socket.is_open() {
            self.linger_until = None;
            return true;
        }
        if matches!(
            socket.state(),
            tcp::State::Established
                | tcp::State::CloseWait
                | tcp::State::FinWait1
                | tcp::State::FinWait2
                | tcp::State::Closing
                | tcp::State::LastAck
        ) {
            let until = *self
                .linger_until
                .get_or_insert(pass.now_us.saturating_add(LINGER_US));
            if pass.now_us < until {
                socket.close();
                let _ = socket.recv(|data| (data.len(), ()));
                return false;
            }
        }
        socket.abort();
        self.linger_until = None;
        true
    }

    /// Steps the connection once: what it does between two scans.
    pub(super) fn step(&mut self, set: &mut SetView<'_>, pass: &mut Pass<'_>) {
        self.stepped_us = pass.now_us;
        if self.ending {
            self.cancel_lookup(pass);
            if !self.settle(set, pass) {
                return;
            }
            self.ending = false;
        }
        let Some(target) = self.target.clone() else {
            // Switched off, and the connection is closed: the socket goes back to the pool.
            if let Some(slot) = self.slot.take() {
                set.release(slot);
            }
            return;
        };
        match core::mem::replace(&mut self.phase, Phase::Idle { due_us: 0 }) {
            Phase::Idle { due_us } => {
                self.phase = Phase::Idle { due_us };
                if pass.now_us >= due_us && !self.waiting_full() && !self.turned {
                    self.begin(&target, set, pass);
                }
            }
            Phase::Resolving { lookup, check } => self.resolving(lookup, check, &target, set, pass),
            Phase::Connecting {
                to,
                local_port,
                rest,
            } => self.connecting(to, local_port, rest, &target, set, pass),
            Phase::Listening => self.listening(&target, set, pass),
            Phase::Open { ends } => self.exchange(ends, &target, set, pass),
        }
    }

    /// Starts an attempt, or the listening, with a socket of the pool.
    fn begin(&mut self, target: &Target, set: &mut SetView<'_>, pass: &mut Pass<'_>) {
        self.deadline_us = pass.now_us.saturating_add(micros(self.timing.timeout));
        let Some(slot) = self.slot.or_else(|| set.acquire(SocketKind::Tcp)) else {
            return self.fail(Failure::no_free_socket(set.device_sockets), pass);
        };
        self.slot = Some(slot);
        if !self.settle(set, pass) {
            // The connection of the attempt before still closes.
            return;
        }
        match target {
            Target::Listen { local_host, port } => self.listen(slot, local_host, *port, set, pass),
            Target::Connect { host, port } => self.attempt(host, *port, set, pass),
        }
    }

    /// A server's socket starts listening on `port`, if the lists allow it (§3 item 3).
    fn listen(
        &mut self,
        slot: usize,
        local_host: &str,
        port: u16,
        set: &mut SetView<'_>,
        pass: &mut Pass<'_>,
    ) {
        let local = match set.allow.check_listen(local_host, port) {
            Ok(local) => local,
            Err(failure) => return self.fail(failure, pass),
        };
        if let Some(local) = local
            && pass.address.is_none_or(|own| own.address() != local)
        {
            let what = format!("listen on {local}, port {port}");
            return self.fail(
                Failure::other(&what, "Cannot assign requested address"),
                pass,
            );
        }
        let socket = pass.sockets.get_mut::<tcp::Socket>(set.slots[slot].handle);
        self.configure(socket, false);
        let endpoint = IpListenEndpoint {
            addr: local.map(IpAddress::Ipv4),
            port,
        };
        match socket.listen(endpoint) {
            Ok(()) => {
                if !self.announced {
                    self.announced = true;
                    self.note(Event::Listening, pass);
                }
                self.phase = Phase::Listening;
            }
            Err(_) => self.fail(Failure::port_denied(port), pass),
        }
    }

    /// Starts the attempt to `host`: the address it names, if the lists allow it, or the lookup of
    /// the name, if some entry can allow it (§3 items 1 and 2).
    fn attempt(&mut self, host: &str, port: u16, set: &mut SetView<'_>, pass: &mut Pass<'_>) {
        if let Ok(address) = host.parse::<Ipv4Addr>() {
            return match set.allow.check_address(address, port) {
                AddressCheck::Allowed => {
                    self.connect_to(address, host, port, Vec::new(), set, pass);
                }
                AddressCheck::NotListed => self.fail(Failure::not_in_connect(host, port), pass),
                AddressCheck::Broadcast => self.fail(Failure::broadcast(address), pass),
                AddressCheck::NoDestination => self.fail(Failure::no_destination(address), pass),
            };
        }
        match set.allow.check_name(host, port) {
            NameCheck::Refused => self.fail(Failure::not_in_connect(host, port), pass),
            check => {
                self.phase = Phase::Resolving {
                    lookup: Lookup::default(),
                    check,
                };
            }
        }
    }

    /// Connects the pool's socket to `address`, the first of the addresses `host` names that the
    /// lists allow, from the next local port; `rest` are the others, for when it fails.
    fn connect_to(
        &mut self,
        address: Ipv4Addr,
        host: &str,
        port: u16,
        rest: Vec<Ipv4Addr>,
        set: &mut SetView<'_>,
        pass: &mut Pass<'_>,
    ) {
        let Some(own) = pass.address else {
            return self.fail(Failure::network_unreachable(host), pass);
        };
        // An address that no route reaches fails at once, as a router's report would fail it
        // (§10 item 2).
        if !own.contains_addr(&address) && !pass.gateway {
            return self.fail(Failure::network_unreachable(host), pass);
        }
        let Some(slot) = self.slot else {
            return;
        };
        let local_port = *pass.next_port;
        *pass.next_port = local_port.checked_add(1).unwrap_or(FIRST_PORT);
        let socket = pass.sockets.get_mut::<tcp::Socket>(set.slots[slot].handle);
        if socket.is_open() {
            socket.abort();
        }
        self.configure(socket, false);
        match socket.connect(&mut *pass.context, (address, port), local_port) {
            Ok(()) => {
                self.phase = Phase::Connecting {
                    to: SocketAddrV4::new(address, port),
                    local_port,
                    rest,
                };
            }
            Err(_) => self.fail(Failure::no_route(host), pass),
        }
    }

    /// The options of the block's socket: no waiting to gather bytes, and, once the connection
    /// is open, the keep-alive and the timeout of the block's `KeepAlive` (§8 item 6): the
    /// network's keep-alive interval is `KeepAlive` and its timeout `KeepAlive` plus 15 s, which
    /// bounds both a silent peer and bytes that nobody acknowledges. A block without probes sets
    /// the timeout, 45 s, only while sent bytes wait for their acknowledgement ([`Self::exchange`]).
    fn configure(&self, socket: &mut tcp::Socket<'static>, open: bool) {
        socket.set_nagle_enabled(false);
        socket.set_ack_delay(None);
        if open {
            socket.set_keep_alive(self.timing.keep_alive.map(stack_time));
            let limit = self
                .timing
                .keep_alive
                .map(|_| stack_time(self.timing.silence()));
            socket.set_timeout(limit);
        } else {
            // The attempt's own deadline is the block's `Timeout`.
            socket.set_keep_alive(None);
            socket.set_timeout(None);
        }
    }

    /// Goes on with the lookup of the host's name.
    fn resolving(
        &mut self,
        mut lookup: Lookup,
        check: NameCheck,
        target: &Target,
        set: &mut SetView<'_>,
        pass: &mut Pass<'_>,
    ) {
        let Target::Connect { host, port } = target else {
            return;
        };
        if pass.now_us >= self.deadline_us {
            lookup.cancel(pass.sockets, pass.resolver);
            let failure = Failure::cannot_resolve_within(host, &self.timing.timeout_text);
            return self.fail(failure, pass);
        }
        match lookup.poll(host, pass) {
            Looked::Pending => self.phase = Phase::Resolving { lookup, check },
            Looked::Failed(_) => self.fail(Failure::cannot_resolve(host), pass),
            Looked::Found(addresses) => {
                let mut allowed: Vec<Ipv4Addr> = addresses
                    .into_iter()
                    .filter(|address| set.allow.allows_resolved(check, *address, *port))
                    .collect();
                if allowed.is_empty() {
                    return self.fail(Failure::not_in_connect(host, *port), pass);
                }
                let first = allowed.remove(0);
                self.connect_to(first, host, *port, allowed, set, pass);
            }
        }
    }

    /// Goes on with the connection that is being made.
    fn connecting(
        &mut self,
        to: SocketAddrV4,
        local_port: u16,
        rest: Vec<Ipv4Addr>,
        target: &Target,
        set: &mut SetView<'_>,
        pass: &mut Pass<'_>,
    ) {
        let (Target::Connect { host, port }, Some(slot)) = (target, self.slot) else {
            return;
        };
        let handle = set.slots[slot].handle;
        let reported = pass.unreachable.iter().find(|report| {
            report.remote == *to.ip()
                && report.remote_port == to.port()
                && report.local_port == local_port
                && report.code <= 1
        });
        let socket = pass.sockets.get_mut::<tcp::Socket>(handle);
        if pass.address.is_none() {
            // The chip lost its address: the network resets what it had begun.
            socket.abort();
            return self.fail(Failure::network_unreachable(host), pass);
        }
        if let Some(report) = reported {
            socket.abort();
            let failure = if report.code == 0 {
                Failure::network_unreachable(host)
            } else {
                Failure::no_route(host)
            };
            return self.next_address(failure, rest, host, *port, set, pass);
        }
        match socket.state() {
            tcp::State::Established | tcp::State::CloseWait => {
                let ends = Ends {
                    local: socket.local_endpoint().and_then(v4),
                    peer: to,
                };
                self.opened(ends, handle, pass);
            }
            tcp::State::Closed => {
                // Nothing listens: the host answered the request with a reset.
                self.next_address(Failure::refused(host, *port), rest, host, *port, set, pass);
            }
            _ if pass.now_us >= self.deadline_us => {
                socket.abort();
                let failure = Failure::no_answer(host, *port, &self.timing.timeout_text);
                self.fail(failure, pass);
            }
            _ => {
                self.phase = Phase::Connecting {
                    to,
                    local_port,
                    rest,
                };
            }
        }
    }

    /// The attempt to one address failed with `failure`: the next address of the name, if the
    /// attempt has time left, else the attempt's failure (§4 item 1).
    fn next_address(
        &mut self,
        failure: Failure,
        mut rest: Vec<Ipv4Addr>,
        host: &str,
        port: u16,
        set: &mut SetView<'_>,
        pass: &mut Pass<'_>,
    ) {
        if rest.is_empty() || pass.now_us >= self.deadline_us {
            return self.fail(failure, pass);
        }
        let next = rest.remove(0);
        self.connect_to(next, host, port, rest, set, pass);
    }

    /// The connection opened, between `ends`.
    fn opened(&mut self, ends: Ends, handle: SocketHandle, pass: &mut Pass<'_>) {
        let socket = pass.sockets.get_mut::<tcp::Socket>(handle);
        self.configure(socket, true);
        self.open = true;
        self.opened_us = pass.utc_us;
        self.incoming.clear();
        self.carried = Carried::default();
        self.note(Event::Connected(ends), pass);
        self.phase = Phase::Open { ends };
    }

    /// A server's socket waits for a client.
    fn listening(&mut self, target: &Target, set: &mut SetView<'_>, pass: &mut Pass<'_>) {
        let (Target::Listen { .. }, Some(slot)) = (target, self.slot) else {
            return;
        };
        let handle = set.slots[slot].handle;
        let socket = pass.sockets.get_mut::<tcp::Socket>(handle);
        match socket.state() {
            tcp::State::Established | tcp::State::CloseWait => {
                let (Some(local), Some(peer)) = (
                    socket.local_endpoint().and_then(v4),
                    socket.remote_endpoint().and_then(v4),
                ) else {
                    socket.abort();
                    self.phase = Phase::Idle {
                        due_us: pass.now_us,
                    };
                    return;
                };
                let ends = Ends {
                    local: Some(local),
                    peer,
                };
                self.opened(ends, handle, pass);
            }
            tcp::State::Closed => {
                // The socket stopped listening: it listens again.
                self.phase = Phase::Idle {
                    due_us: pass.now_us,
                };
            }
            _ => self.phase = Phase::Listening,
        }
    }

    /// Moves the bytes of the open connection both ways, and ends it when its peer ended it.
    fn exchange(
        &mut self,
        ends: Ends,
        target: &Target,
        set: &mut SetView<'_>,
        pass: &mut Pass<'_>,
    ) {
        let (host, port) = match target {
            Target::Connect { host, port } => (host.clone(), *port),
            Target::Listen { .. } => (ends.peer.ip().to_string(), ends.peer.port()),
        };
        let Some(slot) = self.slot else {
            return;
        };
        let handle = set.slots[slot].handle;
        // What arrived goes to the block before the end that follows it (§4 item 3).
        self.receive_from(handle, ends, set.cycle, pass);
        self.send_to(handle, ends, set.cycle, pass);
        let socket = pass.sockets.get_mut::<tcp::Socket>(handle);
        let state = socket.state();
        if state == tcp::State::Closed {
            // The network reset the connection because the chip's address went, or the peer or a
            // device between reset it, which an ingress shows, or the network gave it up for a
            // peer that acknowledged nothing within the silence, which the egress that sends the
            // next probe or segment shows (§8 item 6).
            let gone = ends
                .local
                .is_some_and(|local| pass.address.is_none_or(|own| own.address() != *local.ip()));
            let failure = if gone {
                Failure::connection_lost(&host, port, "the address of the device changed")
            } else if pass.stage == Stage::Ingress {
                Failure::connection_lost(&host, port, "connection reset by peer")
            } else {
                Failure::peer_silent(&host, port, self.timing.silence().as_secs())
            };
            return self.ended(failure, pass);
        }
        if self.timing.keep_alive.is_none() {
            // Without probes the network's limit binds only the bytes that nobody acknowledged: an
            // idle connection to a peer that says nothing stays (§8 item 6).
            let limit = (socket.send_queue() > 0).then(|| stack_time(self.timing.silence()));
            socket.set_timeout(limit);
        }
        let finished = !socket.may_recv() && !socket.can_recv() && self.incoming.is_empty();
        if finished
            && matches!(
                state,
                tcp::State::CloseWait | tcp::State::LastAck | tcp::State::Closing
            )
        {
            socket.close();
            return self.ended(Failure::closed_by_peer(&host, port), pass);
        }
        self.phase = Phase::Open { ends };
    }

    /// Reads what the socket received into the bytes that wait for the block, and into the
    /// traffic, as much as the block may leave untaken (§4 item 3) and its traffic keeps
    /// (§8 item 3).
    fn receive_from(&mut self, handle: SocketHandle, ends: Ends, cycle: u64, pass: &mut Pass<'_>) {
        let socket = pass.sockets.get_mut::<tcp::Socket>(handle);
        let room = self
            .traffic_room()
            .min(BLOCK_BYTES.saturating_sub(self.incoming.len()))
            .min(socket.recv_queue());
        if room == 0 || !socket.can_recv() {
            return;
        }
        let mut data = vec![0; room];
        let Ok(count) = socket.recv_slice(&mut data) else {
            return;
        };
        data.truncate(count);
        if count == 0 {
            return;
        }
        self.incoming.extend(&data);
        self.carried.bytes_in = self.carried.bytes_in.saturating_add(bytes_in(count));
        self.record(Direction::In, ends, data, cycle, pass);
    }

    /// Hands what the block asked to send to the socket, as much as it takes and the traffic keeps.
    fn send_to(&mut self, handle: SocketHandle, ends: Ends, cycle: u64, pass: &mut Pass<'_>) {
        let Some(mut send) = self.outgoing.take() else {
            return;
        };
        let socket = pass.sockets.get_mut::<tcp::Socket>(handle);
        let room = socket.send_capacity().saturating_sub(socket.send_queue());
        let count = (send.bytes.len() - send.sent)
            .min(room)
            .min(self.traffic_room());
        if count > 0
            && socket.may_send()
            && let Ok(taken) = socket.send_slice(&send.bytes[send.sent..send.sent + count])
            && taken > 0
        {
            let data = send.bytes[send.sent..send.sent + taken].to_vec();
            send.sent += taken;
            socket.set_timeout(Some(stack_time(self.timing.silence())));
            self.carried.bytes_out = self.carried.bytes_out.saturating_add(bytes_in(taken));
            self.record(Direction::Out, ends, data, cycle, pass);
        }
        if send.sent >= send.bytes.len() {
            self.note(Event::Sent(send.id), pass);
        } else {
            self.outgoing = Some(send);
        }
    }

    fn record(
        &mut self,
        direction: Direction,
        ends: Ends,
        data: Vec<u8>,
        cycle: u64,
        pass: &Pass<'_>,
    ) {
        let bytes = Bytes {
            direction,
            cycle,
            ends,
            data,
            datagram: false,
        };
        self.happened.push(Happened::Bytes(bytes, pass.utc_us));
    }

    /// The open connection ended, for `failure`: the send it had not finished ends with it (§4
    /// item 4), and the next attempt comes `RetryTime` later; a server's socket listens again at
    /// once, its block being free for the next client (§5 item 2).
    fn ended(&mut self, failure: Failure, pass: &mut Pass<'_>) {
        self.open = false;
        if let Some(send) = self.outgoing.take() {
            self.note(Event::SendFailed(send.id, failure.clone()), pass);
        }
        let carried = self.carried;
        self.note(Event::Ended(failure, carried), pass);
        let wait = if matches!(self.target, Some(Target::Listen { .. })) {
            0
        } else {
            micros(self.timing.retry)
        };
        self.phase = Phase::Idle {
            due_us: pass.now_us.saturating_add(wait),
        };
    }
}
