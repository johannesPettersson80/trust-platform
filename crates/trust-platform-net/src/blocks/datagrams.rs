//! One `Comm.UdpSocket`'s socket on the chip's network: what its opening, its receiving and its
//! sends do between the scans (specification 49 §6, §8 and §10 item 2). The block's rules are the
//! portable core's; this runs them on a smoltcp UDP socket that the program's pool lent the block,
//! as a computer's socket runs them on an operating system's. It opens the socket when the block
//! is enabled and again `RetryTime` after it could not or after an error closed it, keeps the
//! datagrams that arrive for the block, drops those that a socket with `LocalPort` 0 may not take,
//! and sends each request as one datagram after it resolved a name and checked the address against
//! the lists.

use alloc::collections::VecDeque;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::net::{Ipv4Addr, SocketAddrV4};
use core::time::Duration;

use smoltcp::socket::{udp, Socket};
use smoltcp::wire::{IpAddress, IpEndpoint, IpListenEndpoint};
use trust_runtime_core::sockets::cause::{listening_on, peer, Failure};
use trust_runtime_core::sockets::client::{Carried, Ends, Event};
use trust_runtime_core::sockets::link::{Happened, Last, Timing};
use trust_runtime_core::sockets::traffic::{Bytes, Direction};
use trust_runtime_core::sockets::udp::{check_open, Sources};
use trust_runtime_core::sockets::{AddressCheck, NameCheck};

use super::lookup::{Looked, Lookup};
use super::{v4, Pass, SetView, SocketKind, BLOCK_BYTES};

/// The most datagrams a socket keeps that its block has not taken. With [`RECEIVE_LIMIT`] it bounds
/// what the socket reads, so that the network's own buffer holds what comes meanwhile (§6 item 2).
const MAX_DATAGRAMS: usize = 8;

/// The bytes of datagrams a socket keeps for its block before it reads no more.
const RECEIVE_LIMIT: usize = BLOCK_BYTES;

/// The most bytes of a datagram: an Ethernet payload of 1,500 less IPv4's 20 and UDP's 8. The
/// chip's network neither fragments nor reassembles IPv4 packets (§10 item 3).
pub const DATAGRAM_LIMIT: usize = 1_472;

/// The packets the buffers of a socket hold each way: eight received and four to send, within
/// [`BLOCK_BYTES`] bytes (§10 item 2).
pub(super) const RECEIVED_PACKETS: usize = 8;
pub(super) const SENT_PACKETS: usize = 4;

/// A length of time in microseconds.
fn micros(time: Duration) -> u64 {
    u64::try_from(time.as_micros()).unwrap_or(u64::MAX)
}

/// A count of bytes as the counters of a connection keep it.
fn bytes_in(count: usize) -> u64 {
    u64::try_from(count).unwrap_or(u64::MAX)
}

/// Where the socket is.
enum Phase {
    /// No socket is open: the next opening is due at `due_us`.
    Idle { due_us: u64 },
    /// The socket is open, receiving on `local`.
    Open { local: SocketAddrV4 },
}

/// A datagram that arrived and that the block has not taken (§6 item 2).
struct Datagram {
    from: SocketAddrV4,
    data: Vec<u8>,
}

/// How far a send is: its destination is found, and the datagram goes to the network.
enum Stage {
    /// Not looked at yet: its address is checked against the lists, or its name is looked up.
    Fresh,
    /// The name is being looked up.
    Looking { lookup: Lookup, check: NameCheck },
    /// The destination is found; the datagram waits for room in the socket.
    Ready { to: SocketAddrV4 },
}

/// A send the socket took, to the `RemoteHost` and `RemotePort` as the block read them (§6 item 3).
struct Sending {
    id: u32,
    bytes: Vec<u8>,
    host: String,
    port: u16,
    /// When the destination's lookup gives up: the block's `Timeout` after the socket took the send.
    deadline_us: Option<u64>,
    stage: Stage,
}

/// A block's UDP socket.
pub(super) struct UdpLink {
    /// The block's `LocalHost`, empty for every interface, and `LocalPort` while it is switched on.
    pub(super) target: Option<(String, u16)>,
    timing: Timing,
    /// What waits for the scan holds at most these bytes and pieces (§8 item 3).
    limit_bytes: usize,
    limit_pieces: usize,
    phase: Phase,
    /// The pool's socket the block uses, kept while it is switched on (§10 item 2).
    pub(super) slot: Option<usize>,
    /// The socket holds a socket of an earlier order, or the block was switched off: it closes
    /// before the link goes on.
    ending: bool,
    queue: VecDeque<Datagram>,
    queued_bytes: usize,
    sources: Sources,
    sending: Option<Sending>,
    carried: Carried,
    happened: Vec<Happened>,
    open: bool,
    /// The chip's clock at the last step, which the time until the next opening counts from.
    stepped_us: u64,
}

impl UdpLink {
    pub(super) fn new(timing: Timing, (limit_bytes, limit_pieces): (usize, usize)) -> Self {
        Self {
            target: None,
            timing,
            limit_bytes,
            limit_pieces,
            phase: Phase::Idle { due_us: 0 },
            slot: None,
            ending: false,
            queue: VecDeque::new(),
            queued_bytes: 0,
            sources: Sources::default(),
            sending: None,
            carried: Carried::default(),
            happened: Vec::new(),
            open: false,
            stepped_us: 0,
        }
    }

    /// Asks for a socket on `local_host`, empty for every interface, and `port`, whose sends follow
    /// `timing`. A socket that is open on another address closes first.
    pub(super) fn order(&mut self, local_host: &str, port: u16, timing: Timing) {
        self.timing = timing;
        let target = (local_host.into(), port);
        if self.target.as_ref() != Some(&target) {
            self.target = Some(target);
            self.ending = true;
            self.forget();
        }
    }

    pub(super) fn set_timing(&mut self, timing: Timing) {
        self.timing = timing;
    }

    /// Switches the link off: the socket closes from the next pump, and what it did since the scan
    /// last took it, with the bytes it carried, goes to the scan in the same step, so that nothing
    /// it does after counts (§8 item 2).
    pub(super) fn close(&mut self) -> Last {
        self.target = None;
        self.ending = true;
        self.forget();
        Last {
            happened: core::mem::take(&mut self.happened),
            carried: self.carried,
        }
    }

    /// Drops what the socket held for the block that ended with it.
    fn forget(&mut self) {
        self.open = false;
        self.sending = None;
        self.queue.clear();
        self.queued_bytes = 0;
        self.sources.clear();
    }

    /// Whether the link still holds a socket of the pool, which its pumps give back once it is
    /// closed.
    pub(super) fn holds_socket(&self) -> bool {
        self.slot.is_some()
    }

    pub(super) fn carried(&self) -> Carried {
        self.carried
    }

    pub(super) fn is_open(&self) -> bool {
        self.open
    }

    /// What the socket did since the last call, in order.
    pub(super) fn take_happened(&mut self) -> Vec<Happened> {
        core::mem::take(&mut self.happened)
    }

    /// Whether what waits for the scan holds what the block's traffic keeps (§8 item 3): until the
    /// scan takes it, the socket opens no more and reads no more.
    pub(super) fn waiting_full(&self) -> bool {
        self.happened.len() >= self.limit_pieces
            || self
                .happened
                .iter()
                .map(Happened::byte_count)
                .sum::<usize>()
                >= self.limit_bytes
    }

    /// Whether the socket reads one more datagram: the block has not taken [`MAX_DATAGRAMS`] or
    /// [`RECEIVE_LIMIT`] bytes of them, and what the socket did has room for more (§6 item 2).
    fn reads_more(&self) -> bool {
        self.queue.len() < MAX_DATAGRAMS
            && self.queued_bytes < RECEIVE_LIMIT
            && !self.waiting_full()
    }

    /// When the link next has work of its own, in microseconds on the chip's clock: an opening that
    /// is due, or the end of the lookup of a send's destination.
    pub(super) fn due_us(&self) -> Option<u64> {
        self.target.as_ref()?;
        match self.phase {
            Phase::Idle { due_us } => (!self.waiting_full()).then_some(due_us),
            Phase::Open { .. } => self
                .sending
                .as_ref()
                .filter(|sending| matches!(sending.stage, Stage::Looking { .. }))
                .and_then(|sending| sending.deadline_us),
        }
    }

    /// The microseconds until the next opening, from the last step, while the socket waits to open.
    pub(super) fn next_attempt_us(&self) -> Option<u64> {
        match self.phase {
            Phase::Idle { due_us } if self.target.is_some() => {
                Some(due_us.saturating_sub(self.stepped_us))
            }
            _ => None,
        }
    }

    /// Takes the send `id` of `bytes` to `host` and `port`; nothing happens without an open socket,
    /// whose block notes the end that ended the send (§4 item 4).
    pub(super) fn send_to(&mut self, id: u32, bytes: Vec<u8>, host: String, port: u16) {
        if self.open {
            self.sending = Some(Sending {
                id,
                bytes,
                host,
                port,
                deadline_us: None,
                stage: Stage::Fresh,
            });
        }
    }

    /// Offers the oldest datagram that arrived to `deliver`, and drops it when that gives true;
    /// whether it did (§6 item 2).
    pub(super) fn receive_datagram(
        &mut self,
        deliver: impl FnOnce(SocketAddrV4, &[u8]) -> bool,
    ) -> bool {
        let Some(front) = self.queue.front() else {
            return false;
        };
        if !deliver(front.from, &front.data) {
            return false;
        }
        if let Some(taken) = self.queue.pop_front() {
            self.queued_bytes = self.queued_bytes.saturating_sub(taken.data.len());
        }
        true
    }

    fn note(&mut self, event: Event, pass: &Pass<'_>) {
        self.happened.push(Happened::Event(event, pass.utc_us));
    }

    /// Notes the failure of an opening, and when the next comes: `RetryTime` from now (§6 item 1).
    fn fail(&mut self, failure: Failure, pass: &Pass<'_>) {
        self.note(Event::Failed(failure), pass);
        self.phase = Phase::Idle {
            due_us: pass.now_us.saturating_add(micros(self.timing.retry)),
        };
    }

    /// Steps the socket once: what it does between two scans.
    pub(super) fn step(&mut self, set: &mut SetView<'_>, pass: &mut Pass<'_>) {
        self.stepped_us = pass.now_us;
        if self.ending {
            self.shut(set, pass);
            self.ending = false;
        }
        let Some((local_host, port)) = self.target.clone() else {
            // Switched off, and the socket is closed: it goes back to the pool.
            if let Some(slot) = self.slot.take() {
                set.release(slot);
            }
            return;
        };
        match self.phase {
            Phase::Idle { due_us } => {
                if pass.now_us >= due_us && !self.waiting_full() {
                    self.open_socket(&local_host, port, set, pass);
                }
            }
            Phase::Open { local } => self.exchange(local, (&local_host, port), set, pass),
        }
    }

    /// Closes the socket the link holds, and ends the lookup of a send's destination.
    fn shut(&mut self, set: &mut SetView<'_>, pass: &mut Pass<'_>) {
        if let Some(Sending {
            stage: Stage::Looking { mut lookup, .. },
            ..
        }) = self.sending.take()
        {
            lookup.cancel(pass.sockets, pass.resolver);
        }
        if let Some(slot) = self.slot {
            pass.sockets
                .get_mut::<udp::Socket>(set.slots[slot].handle)
                .close();
        }
        self.phase = Phase::Idle { due_us: 0 };
    }

    /// Opens the socket on `local_host` and `port`, if the lists allow it (§3 item 3, §6 item 1).
    fn open_socket(
        &mut self,
        local_host: &str,
        port: u16,
        set: &mut SetView<'_>,
        pass: &mut Pass<'_>,
    ) {
        let local = match check_open(set.allow, local_host, port) {
            Ok(local) => local,
            Err(failure) => return self.fail(failure, pass),
        };
        let Some(slot) = self.slot.or_else(|| set.acquire(SocketKind::Udp)) else {
            return self.fail(Failure::no_free_socket(set.device_sockets), pass);
        };
        self.slot = Some(slot);
        let what = format!("open a socket on {}", listening_on(local_host, port));
        if let Some(address) = local
            && pass.address.is_none_or(|own| own.address() != address)
        {
            return self.fail(
                Failure::other(&what, "Cannot assign requested address"),
                pass,
            );
        }
        let handle = set.slots[slot].handle;
        // A port of 0 is one that the network chooses, from the dynamic ports.
        let bound = if port == 0 {
            free_port(pass)
        } else {
            Some(port).filter(|port| !port_in_use(pass, *port, handle))
        };
        let Some(bound) = bound else {
            return self.fail(Failure::port_in_use(port), pass);
        };
        let socket = pass.sockets.get_mut::<udp::Socket>(handle);
        socket.close();
        let endpoint = IpListenEndpoint {
            addr: local.map(IpAddress::Ipv4),
            port: bound,
        };
        if socket.bind(endpoint).is_err() {
            return self.fail(Failure::other(&what, "Invalid argument"), pass);
        }
        let local = SocketAddrV4::new(local.unwrap_or(Ipv4Addr::UNSPECIFIED), bound);
        self.open = true;
        // A write never gives the datagrams of two sockets (§6 item 2).
        self.queue.clear();
        self.queued_bytes = 0;
        self.sources.clear();
        self.carried = Carried::default();
        self.note(Event::Opened(local), pass);
        self.phase = Phase::Open { local };
    }

    /// Moves the datagrams of the open socket both ways, and closes it when the lists no longer
    /// allow it or the address it received on went (§6 item 1).
    fn exchange(
        &mut self,
        local: SocketAddrV4,
        (local_host, port): (&str, u16),
        set: &mut SetView<'_>,
        pass: &mut Pass<'_>,
    ) {
        let gone = !local.ip().is_unspecified()
            && pass.address.is_none_or(|own| own.address() != *local.ip());
        let ended = if let Err(failure) = check_open(set.allow, local_host, port) {
            Some(failure)
        } else if gone {
            let what = format!("receive on {}", listening_on(local_host, port));
            Some(Failure::other(&what, "the address of the device changed"))
        } else {
            None
        };
        if let Some(failure) = ended {
            self.shut(set, pass);
            self.forget();
            let carried = self.carried;
            self.note(Event::Ended(failure, carried), pass);
            self.phase = Phase::Idle {
                due_us: pass.now_us.saturating_add(micros(self.timing.retry)),
            };
            return;
        }
        self.receive_into(local, port, set, pass);
        self.send_on(local, set, pass);
    }

    /// Reads the datagrams the network received into the ones that wait for the block, and into the
    /// traffic, as many as the block may leave untaken (§6 item 2) and its traffic keeps (§8 item
    /// 3); those that a socket with `LocalPort` 0 may not take are dropped and counted.
    fn receive_into(
        &mut self,
        local: SocketAddrV4,
        port: u16,
        set: &SetView<'_>,
        pass: &mut Pass<'_>,
    ) {
        let Some(slot) = self.slot else {
            return;
        };
        let handle = set.slots[slot].handle;
        while self.reads_more() {
            let socket = pass.sockets.get_mut::<udp::Socket>(handle);
            let Ok((payload, meta)) = socket.recv() else {
                return;
            };
            let data = payload.to_vec();
            let Some(from) = v4(meta.endpoint) else {
                continue;
            };
            let ends = Ends {
                local: Some(local),
                peer: from,
            };
            if self.sources.takes(set.allow, port, from) {
                self.carried.bytes_in = self.carried.bytes_in.saturating_add(bytes_in(data.len()));
                self.queued_bytes += data.len();
                self.record(Direction::In, ends, data.clone(), set.cycle, pass);
                self.queue.push_back(Datagram { from, data });
            } else {
                self.happened.push(Happened::Dropped(ends, pass.utc_us));
            }
        }
    }

    /// Goes on with the send the socket took: its destination is looked up and checked, and the
    /// datagram goes to the network (§6 item 3).
    fn send_on(&mut self, local: SocketAddrV4, set: &mut SetView<'_>, pass: &mut Pass<'_>) {
        let Some(mut sending) = self.sending.take() else {
            return;
        };
        let deadline = *sending
            .deadline_us
            .get_or_insert_with(|| pass.now_us.saturating_add(micros(self.timing.timeout)));
        loop {
            match core::mem::replace(&mut sending.stage, Stage::Fresh) {
                Stage::Fresh => match first_look(&sending, set) {
                    Ok(stage) => sending.stage = stage,
                    Err(failure) => return self.send_failed(sending.id, failure, pass),
                },
                Stage::Looking { mut lookup, check } => {
                    if pass.now_us >= deadline {
                        lookup.cancel(pass.sockets, pass.resolver);
                        let failure = Failure::cannot_resolve_within(
                            &sending.host,
                            &self.timing.timeout_text,
                        );
                        return self.send_failed(sending.id, failure, pass);
                    }
                    match lookup.poll(&sending.host, pass) {
                        Looked::Pending => {
                            sending.stage = Stage::Looking { lookup, check };
                            self.sending = Some(sending);
                            return;
                        }
                        Looked::Failed(_) => {
                            let failure = Failure::cannot_resolve(&sending.host);
                            return self.send_failed(sending.id, failure, pass);
                        }
                        Looked::Found(found) => {
                            let port = sending.port;
                            let allowed = found
                                .into_iter()
                                .find(|address| set.allow.allows_resolved(check, *address, port));
                            let Some(address) = allowed else {
                                let failure = Failure::not_in_connect(&sending.host, port);
                                return self.send_failed(sending.id, failure, pass);
                            };
                            sending.stage = Stage::Ready {
                                to: SocketAddrV4::new(address, port),
                            };
                        }
                    }
                }
                Stage::Ready { to } => return self.dispatch(sending, to, local, set, pass),
            }
        }
    }

    /// Hands the datagram of `sending` to the network, for the destination `to` the lists allow: a
    /// destination that no route reaches, or a datagram larger than the network carries, ends the
    /// send; a socket without room for it waits.
    fn dispatch(
        &mut self,
        mut sending: Sending,
        to: SocketAddrV4,
        local: SocketAddrV4,
        set: &SetView<'_>,
        pass: &mut Pass<'_>,
    ) {
        let host = sending.host.clone();
        let Some(own) = pass.address else {
            return self.send_failed(sending.id, Failure::network_unreachable(&host), pass);
        };
        if !own.contains_addr(to.ip()) && !pass.gateway && !to.ip().is_broadcast() {
            return self.send_failed(sending.id, Failure::network_unreachable(&host), pass);
        }
        let what = format!("send to {}", peer(&host, sending.port));
        if sending.bytes.len() > DATAGRAM_LIMIT {
            let failure = Failure::other(&what, "Message too long");
            return self.send_failed(sending.id, failure, pass);
        }
        let Some(slot) = self.slot else {
            return;
        };
        let socket = pass.sockets.get_mut::<udp::Socket>(set.slots[slot].handle);
        let destination = IpEndpoint::new(IpAddress::Ipv4(*to.ip()), to.port());
        match socket.send_slice(&sending.bytes, destination) {
            Ok(()) => {
                let ends = Ends {
                    local: Some(local),
                    peer: to,
                };
                let count = sending.bytes.len();
                self.carried.bytes_out = self.carried.bytes_out.saturating_add(bytes_in(count));
                self.record(
                    Direction::Out,
                    ends,
                    core::mem::take(&mut sending.bytes),
                    set.cycle,
                    pass,
                );
                self.note(Event::Sent(sending.id), pass);
                self.sources.sent(&sending.host, to);
            }
            Err(udp::SendError::BufferFull) => {
                // The datagrams before it have not left yet: it waits for room.
                sending.stage = Stage::Ready { to };
                self.sending = Some(sending);
            }
            Err(udp::SendError::Unaddressable) => {
                let failure = Failure::other(&what, "Invalid argument");
                self.send_failed(sending.id, failure, pass);
            }
        }
    }

    fn send_failed(&mut self, id: u32, failure: Failure, pass: &Pass<'_>) {
        self.note(Event::SendFailed(id, failure), pass);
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
            datagram: true,
        };
        self.happened.push(Happened::Bytes(bytes, pass.utc_us));
    }
}

/// How the send's destination is found: an address the lists allow is the destination, and a name
/// they could allow is looked up (§3 items 1 and 2).
fn first_look(sending: &Sending, set: &SetView<'_>) -> Result<Stage, Failure> {
    let (host, port) = (&sending.host, sending.port);
    if let Ok(address) = host.parse::<Ipv4Addr>() {
        return match set.allow.check_address(address, port) {
            AddressCheck::Allowed => Ok(Stage::Ready {
                to: SocketAddrV4::new(address, port),
            }),
            AddressCheck::NotListed => Err(Failure::not_in_connect(host, port)),
            AddressCheck::Broadcast => Err(Failure::broadcast(address)),
            AddressCheck::NoDestination => Err(Failure::no_destination(address)),
        };
    }
    match set.allow.check_name(host, port) {
        NameCheck::Refused => Err(Failure::not_in_connect(host, port)),
        check => Ok(Stage::Looking {
            lookup: Lookup::default(),
            check,
        }),
    }
}

/// Whether a UDP socket of the set other than `own` is open on `port`: the socket of another block
/// of the program, or one of the network's own.
fn port_in_use(pass: &Pass<'_>, port: u16, own: smoltcp::iface::SocketHandle) -> bool {
    pass.sockets.iter().any(|(handle, socket)| {
        handle != own
            && matches!(socket, Socket::Udp(socket) if socket.is_open() && socket.endpoint().port == port)
    })
}

/// The next local port, from the dynamic ports, that no UDP socket of the set holds; none when
/// every one is held.
fn free_port(pass: &mut Pass<'_>) -> Option<u16> {
    for _ in 0..=(u16::MAX - super::FIRST_PORT) {
        let candidate = *pass.next_port;
        *pass.next_port = candidate.checked_add(1).unwrap_or(super::FIRST_PORT);
        if !pass.sockets.iter().any(|(_, socket)| {
            matches!(socket, Socket::Udp(socket) if socket.is_open() && socket.endpoint().port == candidate)
        }) {
            return Some(candidate);
        }
    }
    None
}
