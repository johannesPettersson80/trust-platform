//! The traffic of the program's socket blocks on a computer (specification 49 §8 item 3). Each
//! connection notes what it did, its events and its bytes, in the order it did it; before each
//! scan the scan adds that to the block's traffic, the link's records of the events in their
//! place. The blocks' traffic sits in one store, which the control requests read and which
//! outlives a stop and a restart, so that the bytes of a fault can still be read. Beside each
//! block's traffic, the store keeps the block's link, which the fleet topology lists: as the scans
//! last showed it, and once the program stopped, as the stop left it, reading stopped
//! (specification 11 §6.8.1a, "Program socket blocks").

use std::net::SocketAddrV4;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use rustc_hash::FxHashMap;
use smol_str::SmolStr;
use trust_runtime_core::sockets::cause::Cause;
use trust_runtime_core::sockets::client::{BlockKind, Ends, Event, LinkState};
use trust_runtime_core::sockets::diagnose::Block;
use trust_runtime_core::sockets::history::{Counts, LastUse, Record};
use trust_runtime_core::sockets::traffic::{Bytes, Limits, Part, Piece, Traffic};

use super::turn::Turn;
use super::{timing, Times};
use crate::value::{format_user_value, Value};

/// The traffic of the program's socket blocks, shared by the scan, which keeps it, and the control
/// requests, which read it.
pub type SharedTraffic = Arc<TrafficStore>;

/// A new, empty store.
#[must_use]
pub fn new_traffic() -> SharedTraffic {
    Arc::default()
}

/// What a connection did, in the order it did it, each with its time in microseconds since 1970
/// (UTC) (§8 items 2 and 3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Happened {
    /// An event, which the block's rules and its link note.
    Event(Event, u64),
    /// Bytes that went one way, read or handed to the network at once.
    Bytes(Bytes, u64),
    /// A client that a server's port turned away, which the link of the port's first block
    /// records (§5 item 1); the block's rules do not see it.
    TurnedAway(Ends, u64),
    /// A datagram that a UDP socket with `LocalPort` 0 dropped, from a host and port that
    /// `connect` does not allow, which its link counts and records (§6 item 2); the block's rules
    /// do not see it.
    Dropped(Ends, u64),
}

impl Happened {
    /// How many bytes it holds: none for an event or a client turned away.
    pub(super) fn byte_count(&self) -> usize {
        match self {
            Self::Bytes(bytes, _) => bytes.data.len(),
            Self::Event(..) | Self::TurnedAway(..) | Self::Dropped(..) => 0,
        }
    }
}

/// What the scan adds to a block's traffic, in order, each with its time.
#[derive(Debug, Clone)]
pub(super) enum Kept {
    Bytes(Bytes, u64),
    /// A record of the block's link, at its time.
    Event(Record, u64),
}

/// A socket block's link as the fleet topology lists it (specification 11 §6.8.1a, "Program
/// socket blocks"): as the program's scans last showed it, or as the program's stop left it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkView {
    /// The link's name: `tcp:` for a client, `tcp_server:` for a server or `udp:` for a UDP
    /// socket, and the block's instance path (specification 42 §2).
    pub link: SmolStr,
    /// The block's instance path.
    pub path: SmolStr,
    /// Which block it is (§2).
    pub kind: BlockKind,
    /// Whether it is one of the SysSocket layer's own blocks, which stands for a socket that the
    /// program creates (§14 item 3).
    pub of_layer: bool,
    /// Where the block connects, its `Host` and `Port`, or where a server listens or a UDP socket
    /// receives, its `LocalHost` (empty for every interface) and its port; none while the block is
    /// switched off.
    pub target: Option<(String, u16)>,
    /// Where the block was switched on last, while it is switched off; none before its first use.
    pub last_use: Option<LastUse>,
    /// A UDP socket's `RemoteHost` and `RemotePort` as the program's last scan left them, while it
    /// has a `RemoteHost`; none for a TCP block (§8 item 4).
    pub remote: Option<(String, u16)>,
    /// Whether that `RemoteHost` and `RemotePort` are a sender that the socket took a datagram from
    /// and keeps, which its sends answer without an entry of `connect` (§6 item 3).
    pub answers: bool,
    /// The link's state; none once the program stopped.
    pub state: Option<LinkState>,
    /// The block's `LastError`.
    pub last_error: String,
    /// The cause of its `LastError`, kept after the block recovers; `None` before its first
    /// failure (specification 49 §7).
    pub cause: Cause,
    /// The link's `Detail` (§9).
    pub detail: String,
    /// The link's counters, from the program's start (specification 49 §8 item 7).
    pub counts: Counts,
    /// The block's `Timeout` and `KeepAlive`, as its connection was last given them; none before
    /// it first connected or listened (§4 item 1, §8 item 6).
    pub times: Option<LinkTimes>,
    /// Its open connection: the address and port it reached, a server's client, or where a UDP
    /// socket receives, and since when, in microseconds since 1970 (UTC); none once the program
    /// stopped.
    pub open: Option<(SocketAddrV4, u64)>,
}

/// A block's `Timeout` and `KeepAlive`, which its diagnosis takes (specification 49 §8 item 4).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LinkTimes {
    /// `Timeout` as an attempt counts it, in milliseconds.
    pub timeout_ms: u64,
    /// `Timeout` as the program gave it, for example `T#3s`.
    pub timeout: String,
    /// `KeepAlive` as the program gave it; none when the block sends no probes.
    pub keep_alive: Option<String>,
}

impl LinkTimes {
    /// A block's `Timeout` as its attempts count it and as the program gave it, and its
    /// `KeepAlive` as the program gave it, none when it sends no probes, from its `times`. A UDP
    /// socket has the `Timeout` of its sends' name resolution (§6 item 3) and no `KeepAlive`.
    pub(super) fn of(times: Times, kind: BlockKind) -> Self {
        let timing = timing(times);
        Self {
            timeout_ms: u64::try_from(timing.timeout.as_millis()).unwrap_or(u64::MAX),
            timeout: timing.timeout_text,
            keep_alive: timing
                .keep_alive
                .filter(|_| kind != BlockKind::UdpSocket)
                .map(|_| format_user_value(&Value::Time(times.keep_alive))),
        }
    }
}

impl LinkView {
    /// The block as its diagnosis tests it (specification 49 §8 item 4).
    #[must_use]
    pub fn diagnosed(&self) -> Block {
        let times = self.times.clone().unwrap_or_default();
        Block {
            kind: self.kind,
            target: self.target.clone(),
            remote: self.remote.clone(),
            answers: self.answers,
            state: self.state,
            detail: self.detail.clone(),
            last_error: self.last_error.clone(),
            timeout_ms: times.timeout_ms,
            timeout: times.timeout,
            keep_alive: times.keep_alive,
            open: self.open,
            counts: self.counts,
        }
    }
}

/// The traffic of every socket block the program has, or had before it stopped, by its link's
/// name, and each block's link as the scans last showed it.
#[derive(Debug, Default)]
pub struct TrafficStore(Mutex<Store>);

#[derive(Debug, Default)]
struct Store {
    links: FxHashMap<SmolStr, Traffic>,
    /// The number of the last piece kept, from one count for every block (§8 item 3).
    last: u64,
    /// The blocks' links as the scans last showed them, in the program's order.
    views: Vec<LinkView>,
    /// Each block's turn on the network, by its link's name, which its diagnoses take (§8 item 4).
    turns: FxHashMap<SmolStr, Arc<Turn>>,
    /// The latest capture of a block's traffic as a pcapng file, with its id: the runtime keeps its
    /// latest capture only (§8 item 3).
    capture: Option<(u64, Vec<u8>)>,
}

impl TrafficStore {
    fn lock(&self) -> MutexGuard<'_, Store> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The part of the traffic of the block whose link is `link` that follows piece `after`, or
    /// that starts with its oldest piece; none when no block has that link (`comm.traffic`).
    #[must_use]
    pub fn part(&self, link: &str, after: Option<u64>) -> Option<Part> {
        self.lock()
            .links
            .get(link)
            .map(|traffic| traffic.part(after))
    }

    /// Every piece of the traffic of the block whose link is `link`, oldest first; none when no
    /// block has that link (`comm.traffic` with `"format": "pcapng"`).
    #[must_use]
    pub fn pieces(&self, link: &str) -> Option<Vec<Piece>> {
        self.lock()
            .links
            .get(link)
            .map(|traffic| traffic.pieces().cloned().collect())
    }

    /// Keeps `file` as the latest capture, in place of the one before, and gives its id: one more
    /// than the id of the capture before, from 1.
    pub fn keep_capture(&self, file: Vec<u8>) -> u64 {
        let mut store = self.lock();
        let id = store.capture.as_ref().map_or(0, |(id, _)| *id) + 1;
        store.capture = Some((id, file));
        id
    }

    /// The length of the file of the capture `capture`, while it is the latest.
    #[must_use]
    pub fn capture_bytes(&self, capture: u64) -> Option<usize> {
        let store = self.lock();
        let (id, file) = store.capture.as_ref()?;
        (*id == capture).then_some(file.len())
    }

    /// Copies the bytes of the file of the capture `capture` from `offset` into `out`, as many as
    /// `out` holds, and gives how many it copied, while it is the latest capture.
    pub fn capture_part(&self, capture: u64, offset: usize, out: &mut [u8]) -> Option<usize> {
        let store = self.lock();
        let (id, file) = store.capture.as_ref()?;
        let rest = file.get(offset..).filter(|_| *id == capture)?;
        let count = rest.len().min(out.len());
        out[..count].copy_from_slice(&rest[..count]);
        Some(count)
    }

    /// Adds `kept` to the traffic of the block whose link is `link`, in its order, numbering the
    /// pieces from the store's count.
    pub(super) fn keep(&self, link: &str, kept: Vec<Kept>) {
        let mut store = self.lock();
        let Store { links, last, .. } = &mut *store;
        let traffic = links
            .entry(SmolStr::new(link))
            .or_insert_with(|| Traffic::new(Limits::COMPUTER));
        for piece in kept {
            *last += 1;
            match piece {
                Kept::Bytes(bytes, time_us) => traffic.bytes(*last, time_us, bytes),
                Kept::Event(record, time_us) => traffic.event(*last, time_us, record),
            }
        }
    }

    /// Notes that the program's blocks have the links `links`, each with the block's turn on the
    /// network: the traffic and the link of every other block are dropped, as the block is no
    /// longer in the program, and each of them has a traffic from now on, so that `comm.traffic`
    /// answers for a block that has kept nothing yet.
    pub(super) fn retain(&self, links: &FxHashMap<SmolStr, Arc<Turn>>) {
        let mut store = self.lock();
        store.links.retain(|link, _| links.contains_key(link));
        store.views.retain(|view| links.contains_key(&view.link));
        for link in links.keys() {
            store
                .links
                .entry(link.clone())
                .or_insert_with(|| Traffic::new(Limits::COMPUTER));
        }
        store.turns.clone_from(links);
    }

    /// The turn on the network of the block whose link is `link`, which its diagnosis takes (§8
    /// item 4); none when no block has that link.
    pub(super) fn turn(&self, link: &str) -> Option<Arc<Turn>> {
        self.lock().turns.get(link).cloned()
    }

    /// The turn on the network that a block found at `link` takes: the one the link has, which a
    /// diagnosis that still runs holds after the resource restarted, or else a new one (§8 item 4).
    pub(super) fn turn_or_new(&self, link: &str) -> Arc<Turn> {
        self.turn(link).unwrap_or_default()
    }

    /// The links of the program's blocks as its scans last showed them, in the program's order,
    /// or as its stop left them since the program stopped (`fleet.topology`).
    #[must_use]
    pub fn link_views(&self) -> Vec<LinkView> {
        self.lock().views.clone()
    }

    /// The link of the block whose link is `link`, as [`link_views`](Self::link_views) gives it;
    /// none when no block has that link (`comm.diagnose`).
    #[must_use]
    pub fn link_view(&self, link: &str) -> Option<LinkView> {
        self.lock()
            .views
            .iter()
            .find(|view| view.link == link)
            .cloned()
    }

    /// Shows `views`, the links of the program's blocks now, in place of those shown before.
    pub(super) fn show(&self, views: Vec<LinkView>) {
        self.lock().views = views;
    }

    /// Notes that the program stopped: each block's link reads stopped, as the stop showed it
    /// last.
    pub(super) fn stopped(&self) {
        for view in &mut self.lock().views {
            view.state = None;
            // The stop closed its connection.
            view.open = None;
        }
    }
}

/// Now, in microseconds since 1970 (UTC), as the computer's clock reads it.
pub(super) fn utc_us() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_micros()).unwrap_or(u64::MAX)
        })
}

#[cfg(test)]
mod tests;
