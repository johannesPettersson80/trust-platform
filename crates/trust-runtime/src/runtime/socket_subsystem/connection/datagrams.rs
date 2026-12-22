//! One `Comm.UdpSocket`'s socket, a task of the runtime's network thread (specification 49 §6, §10
//! item 1). It checks the block's `LocalHost` and `LocalPort` against `[runtime.sockets] listen`
//! and opens the socket, and opens it again `RetryTime` after it could not or after an error
//! closed it (§6 item 1). While it is open it keeps the datagrams that arrive for the block, drops
//! those that a socket with `LocalPort` 0 may not take (§6 item 2), and sends each request as one
//! datagram, after it resolved a name and checked the address against `connect`, or as the answer
//! to the sender of a datagram it took, which needs no entry (§6 item 3). The scan gives it its
//! orders and takes what it did, and never waits for the network.

use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::Arc;

use tokio::net::UdpSocket;
use tokio::time::Instant;
use trust_runtime_core::sockets::cause::Failure;
use trust_runtime_core::sockets::client::{Carried, Ends, Event};
use trust_runtime_core::sockets::traffic::{Bytes, Direction};
use trust_runtime_core::sockets::udp::check_open;
use trust_runtime_core::sockets::SocketAllowList;

use super::super::os_errors;
use super::super::traffic::{utc_us, Happened};
use super::{
    addresses, bytes, AllowList, Connection, Lookup, Network, Shared, State, Timing, Waiting,
    RECEIVE_LIMIT,
};

/// The most datagrams a socket keeps that its block has not taken. With [`RECEIVE_LIMIT`] it
/// bounds what a socket reads, so the operating system's buffer holds what comes meanwhile (§6
/// item 2).
const MAX_DATAGRAMS: usize = 4_096;

/// A datagram that arrived and that the block has not taken (§6 item 2).
pub(in crate::runtime::socket_subsystem) struct Datagram {
    /// The address and port it came from.
    pub(in crate::runtime::socket_subsystem) from: SocketAddrV4,
    /// Its bytes, whole.
    pub(in crate::runtime::socket_subsystem) data: Vec<u8>,
}

/// A send the scan handed over, with where it goes as the runtime read `RemoteHost` and
/// `RemotePort` when it took the request (§6 item 3).
pub(super) struct Outgoing {
    id: u32,
    bytes: Vec<u8>,
    host: String,
    port: u16,
}

/// A send the socket took: its destination resolves and is checked within `deadline`, unless it
/// answers a sender that the socket keeps, `answers` (§6 item 3).
struct Sending {
    outgoing: Outgoing,
    deadline: Option<Instant>,
    answers: Option<SocketAddrV4>,
}

impl State {
    /// Whether an open socket reads one more datagram: the block has not taken fewer than
    /// [`MAX_DATAGRAMS`] or [`RECEIVE_LIMIT`] bytes of them, and what the socket did since the scan
    /// last took it has room for more (§6 item 2, §8 item 3).
    fn reads_more(&self) -> bool {
        self.datagrams.len() < MAX_DATAGRAMS
            && self.datagram_bytes < RECEIVE_LIMIT
            && !self.waiting_full()
    }

    /// Notes `data`, a datagram of `from` that the block takes: it waits for the block, and the
    /// socket's traffic keeps it (§8 item 3).
    fn arrived(&mut self, ends: Ends, data: &[u8], cycle: u64) {
        self.carried.bytes_in = self.carried.bytes_in.saturating_add(bytes(data.len()));
        self.datagram_bytes += data.len();
        self.datagrams.push_back(Datagram {
            from: ends.peer,
            data: data.to_vec(),
        });
        self.datagram(Direction::In, ends, data, cycle);
    }

    /// Notes `data`, a datagram that went `direction` between `ends`, in `cycle`, as a piece of the
    /// socket's traffic, also one without bytes (§8 item 3).
    fn datagram(&mut self, direction: Direction, ends: Ends, data: &[u8], cycle: u64) {
        self.happened.push(Happened::Bytes(
            Bytes {
                direction,
                cycle,
                ends,
                data: data.to_vec(),
                datagram: true,
            },
            utc_us(),
        ));
    }
}

impl Connection {
    /// Starts opening a UDP socket on `local_host` and `port`, as `allow` allows, with `timing`, as
    /// a task of the network thread (§6 item 1).
    pub(in crate::runtime::socket_subsystem) fn socket(
        network: &mut Network,
        local_host: &str,
        port: u16,
        timing: Timing,
        allow: &Arc<AllowList>,
    ) -> Self {
        let mut connection = Self {
            shared: Arc::new(Shared::new(timing, Arc::clone(&network.counts))),
            waiting: Some(Waiting {
                host: local_host.to_string(),
                port,
                from: std::time::Instant::now(),
                turn: Arc::default(),
                socket: true,
            }),
        };
        connection.start(network, allow);
        connection
    }

    /// Hands `bytes` to the socket that the scan has seen open as send `id`, to `host` and `port`,
    /// behind the sends it has. A socket that closed before the send reached it takes nothing, and
    /// neither does one that opened since: its block notes the end, which ends the send with its
    /// cause (§4 item 4).
    pub(in crate::runtime::socket_subsystem) fn send_to(
        &self,
        id: u32,
        bytes: Vec<u8>,
        host: String,
        port: u16,
    ) {
        let mut state = self.shared.lock();
        if state.open && state.number == state.seen {
            state.outgoing_datagrams.push_back(Outgoing {
                id,
                bytes,
                host,
                port,
            });
            drop(state);
            self.shared.wake.notify_one();
        }
    }

    /// Whether `host` and `port` are the address and port of a sender that the socket took a
    /// datagram from and keeps, which its sends answer without an entry of `connect` (§6 item 3).
    pub(in crate::runtime::socket_subsystem) fn answers(&self, host: &str, port: u16) -> bool {
        host.parse::<Ipv4Addr>().is_ok_and(|address| {
            let to = SocketAddrV4::new(address, port);
            self.shared.lock().sources.keeps(to)
        })
    }

    /// Offers the oldest datagram that arrived to `deliver`, and drops it when that gives true;
    /// whether it did (§6 item 2). The datagrams of a socket that the scan has not seen open wait
    /// ([`Self::take_happened`]).
    pub(in crate::runtime::socket_subsystem) fn receive_datagram(
        &self,
        deliver: impl FnOnce(&Datagram) -> bool,
    ) -> bool {
        let mut state = self.shared.lock();
        if state.number != state.seen {
            return false;
        }
        let Some(datagram) = state.datagrams.front() else {
            return false;
        };
        if !deliver(datagram) {
            return false;
        }
        if let Some(taken) = state.datagrams.pop_front() {
            state.datagram_bytes -= taken.data.len();
        }
        drop(state);
        // A socket that waits for room reads on.
        self.shared.wake.notify_one();
        true
    }
}

/// The socket's task: opening it, the exchange while it is open, and `RetryTime` before the next
/// opening, until the scan closes it. The next opening comes when the failed one or the end said it
/// would (§9).
pub(super) async fn run(shared: Arc<Shared>, host: String, port: u16, allow: Arc<AllowList>) {
    let mut lookup = Lookup::default();
    loop {
        // While what the socket did waits for the scan, and holds what the block's traffic keeps,
        // the next opening waits for that scan (§8 item 3).
        if !shared.room().await {
            return;
        }
        let allowed = allow.current();
        let next = match open(&host, port, &allowed).await {
            Ok(socket) => match exchange(&shared, socket, (&host, port), &allow, &mut lookup).await
            {
                Some(next) => next,
                None => return,
            },
            Err(failure) => shared.lock().down(Event::Failed(failure)),
        };
        tokio::select! {
            () = shared.closed() => return,
            () = tokio::time::sleep_until(Instant::from_std(next)) => {}
        }
    }
}

/// The socket on `local_host`, empty for every interface, and `port`, which `allow` lets the block
/// open (§6 item 1). It may send to a broadcast address, which only an address entry of `connect`
/// allows (§3 item 1).
async fn open(local_host: &str, port: u16, allow: &SocketAllowList) -> Result<UdpSocket, Failure> {
    let local = check_open(allow, local_host, port)?;
    let address = SocketAddrV4::new(local.unwrap_or(Ipv4Addr::UNSPECIFIED), port);
    let socket = UdpSocket::bind(address)
        .await
        .map_err(|error| os_errors::open_failure(&error, local_host, port))?;
    socket
        .set_broadcast(true)
        .map_err(|error| os_errors::other("set the socket's options", &error))?;
    Ok(socket)
}

/// Runs an open `socket` on `local_host` and `port` until it ends: its receives and its sends,
/// side by side, counting the bytes of the datagrams each way (§8 item 2). None when the scan
/// closed it; when it ended otherwise, the time of the next opening.
async fn exchange(
    shared: &Shared,
    socket: UdpSocket,
    (local_host, port): (&str, u16),
    allow: &AllowList,
    lookup: &mut Lookup,
) -> Option<std::time::Instant> {
    let local = match socket.local_addr() {
        Ok(SocketAddr::V4(local)) => local,
        _ => SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, port),
    };
    {
        let mut state = shared.lock();
        if state.closing {
            return None;
        }
        state.open = true;
        // A write never gives the datagrams of two sockets: those of the last one that the block
        // has not taken are dropped (§6 item 2).
        state.datagrams.clear();
        state.datagram_bytes = 0;
        state.carried = Carried::default();
        shared.opened(&mut state, Event::Opened(local));
    }
    let mut changes = allow.changes();
    let mut buffer = vec![0u8; usize::from(u16::MAX) + 1];
    let mut sending: Option<Sending> = None;
    let ended = loop {
        let reads = {
            let mut state = shared.lock();
            if state.closing {
                state.open = false;
                None
            } else {
                if sending.is_none()
                    && let Some(outgoing) = state.outgoing_datagrams.pop_front()
                {
                    let answers =
                        state
                            .sources
                            .answer(&allow.current(), &outgoing.host, outgoing.port);
                    sending = Some(Sending {
                        deadline: Instant::now().checked_add(state.timing.timeout),
                        outgoing,
                        answers,
                    });
                }
                Some(state.reads_more())
            }
        };
        let reads = reads?;
        let timing = shared.lock().timing.clone();
        // Reads and sends are cancel-safe: the branch that does not complete loses no datagram.
        tokio::select! {
            received = socket.recv_from(&mut buffer), if reads => match received {
                Ok((count, SocketAddr::V4(from))) => {
                    let allowed = allow.current();
                    let cycle = shared.cycle();
                    let ends = Ends { local: Some(local), peer: from };
                    let mut state = shared.lock();
                    if state.sources.takes(&allowed, port, from) {
                        // Its sender is one that the socket's sends may answer (§6 item 3).
                        state.sources.took(from);
                        state.arrived(ends, &buffer[..count], cycle);
                    } else {
                        state.happened.push(Happened::Dropped(ends, utc_us()));
                    }
                }
                Ok(_) => {}
                Err(error) if os_errors::is_refusal_report(&error) => {}
                Err(error) => break os_errors::receive_failure(&error, local_host, port),
            },
            sent = send(&socket, sending.as_ref(), allow, &timing, lookup), if sending.is_some() => {
                if let Some(Sending { outgoing, .. }) = sending.take() {
                    let cycle = shared.cycle();
                    let mut state = shared.lock();
                    match sent {
                        Ok(to) => {
                            let ends = Ends { local: Some(local), peer: to };
                            state.carried.bytes_out =
                                state.carried.bytes_out.saturating_add(bytes(outgoing.bytes.len()));
                            state.datagram(Direction::Out, ends, &outgoing.bytes, cycle);
                            state.event(Event::Sent(outgoing.id));
                            state.sources.sent(&outgoing.host, to);
                        }
                        Err(failure) => state.event(Event::SendFailed(outgoing.id, failure)),
                    }
                }
            },
            // A list that no longer allows the socket's port closes it at once (§6 item 1).
            changed = changes.changed() => {
                if changed.is_ok()
                    && let Err(failure) = check_open(&allow.current(), local_host, port)
                {
                    break failure;
                }
            },
            () = shared.wake.notified() => {}
        }
    };
    let mut state = shared.lock();
    state.open = false;
    state.outgoing_datagrams.clear();
    // A closed socket answers no one, and its next opening only the senders that it takes (§6
    // item 3). A socket that the scan closes goes with its connection.
    state.sources.clear();
    let carried = state.carried;
    Some(state.down(Event::Ended(ended, carried)))
}

/// The send's datagram, handed to the network after its destination was resolved and checked
/// within the send's time, or at once to the sender it answers (§6 item 3): where it went, which
/// the destination's first allowed address gives.
async fn send(
    socket: &UdpSocket,
    send: Option<&Sending>,
    allow: &AllowList,
    timing: &Timing,
    lookup: &mut Lookup,
) -> Result<SocketAddrV4, Failure> {
    let Some(Sending {
        outgoing,
        deadline,
        answers,
    }) = send
    else {
        return std::future::pending().await;
    };
    let to = match answers {
        // An answer to a sender that the socket keeps needs no entry (§6 item 3).
        Some(sender) => *sender,
        None => {
            let reachable = addresses(
                &outgoing.host,
                outgoing.port,
                &allow.current(),
                *deadline,
                timing,
                lookup,
            )
            .await?;
            // The datagram goes to the first address the lists allow (§6 item 3).
            SocketAddrV4::new(reachable[0], outgoing.port)
        }
    };
    match socket.send_to(&outgoing.bytes, SocketAddr::V4(to)).await {
        Ok(_) => Ok(to),
        Err(error) => Err(os_errors::send_failure(
            &error,
            &outgoing.host,
            outgoing.port,
        )),
    }
}

#[cfg(test)]
mod option_tests;

#[cfg(all(test, target_os = "linux"))]
mod tests;
