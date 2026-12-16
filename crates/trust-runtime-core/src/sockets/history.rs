//! What a socket block's link records in the runtime's event store (specification 49 §8 item 2):
//! its connections' openings and ends and its failed attempts, and a server's listening and the
//! clients it turns away, and a UDP socket's opening, its close and the datagrams it drops (§6),
//! each kind at once and then less and less often while it repeats. The
//! block's traffic keeps each opening and end and the link's other records, at the times the
//! connection did them (§8 item 3). The runtime that runs the block gives the times, the ends of a
//! connection and the bytes it carried; these rules are the same on every runtime (§10 item 3).

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::net::{Ipv4Addr, SocketAddrV4};

use super::cause::{Cause, Failure};
use super::client::{BlockKind, Carried, Ends, Event, Order};

/// How long a link counts the events of a kind after it recorded one, at first: a minute, in
/// milliseconds.
const MINUTE: u64 = 60_000;

/// The longest it counts them: an hour.
const HOUR: u64 = 60 * MINUTE;

/// A kind of event a link records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A connection opened.
    Connected,
    /// A connection ended.
    Closed,
    /// An attempt failed; for a server, listening failed.
    Failed,
    /// A server closed a client that found no free block (§5 item 1); a UDP socket with
    /// `LocalPort` 0 dropped a datagram from a host and port that `connect` does not allow (§6
    /// item 2).
    TurnedAway,
    /// A server's port listens for the block.
    Listening,
}

impl Kind {
    /// Its name, the `event` member of the record.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Connected => "connected",
            Self::Closed => "closed",
            Self::Failed => "failed",
            Self::TurnedAway => "turned_away",
            Self::Listening => "listening",
        }
    }

    /// Whether an event of the kind opens or ends a connection, whose bytes lie between: the
    /// traffic keeps each of them, while the link may count them (§8 item 3).
    const fn opens_or_ends(self) -> bool {
        matches!(self, Self::Connected | Self::Closed)
    }

    const fn index(self) -> usize {
        match self {
            Self::Connected => 0,
            Self::Closed => 1,
            Self::Failed => 2,
            Self::TurnedAway => 3,
            Self::Listening => 4,
        }
    }
}

/// An event a link records, with the members that apply to its kind (§8 item 2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    /// The link's name, for example `tcp:Main.Logix.Client`.
    pub link: String,
    /// Its kind.
    pub kind: Kind,
    /// This runtime's address and port, for an opened or an ended connection.
    pub local: Option<SocketAddrV4>,
    /// The address and port the connection reached, a server's client, or for a failed attempt
    /// the block's `Host` and `Port`; for a server's listening or its failure, where it listens,
    /// for example `every interface, port 2000`; for a UDP socket, where it receives.
    pub peer: String,
    /// For a failed attempt to a host the block names by its name, the address the name resolved
    /// to and the port, that the attempt tried last.
    pub address: Option<SocketAddrV4>,
    /// The cause: of a failed attempt, of a connection's end, or `None` when the block closed it.
    pub error: Option<Cause>,
    /// The cause's text, `LastError`; none when the block closed the connection.
    pub text: Option<String>,
    /// The failed attempts since the link was last up, after a failure.
    pub attempts: Option<u32>,
    /// How long the link was down before the connection opened or a server's port listened, after
    /// a failure.
    pub down_ms: Option<u64>,
    /// How long the ended connection was open.
    pub open_ms: Option<u64>,
    /// The bytes the ended connection carried each way.
    pub carried: Option<Carried>,
    /// How many of its kind came while the link counted them, the record being the last.
    pub repeats: Option<u32>,
}

/// The events of one block's link, between the scans: what it records, at the times the runtime
/// gives in milliseconds from a clock of its own that only goes forward, and what the block's
/// traffic keeps of them, at the times the runtime gives as the connection did them.
#[derive(Debug, Clone)]
pub struct History {
    link: String,
    /// The block's `Host` and `Port` while it is enabled; a server's `LocalHost` and `Port`.
    target: Option<(String, u16)>,
    /// Which block it is, as its last order said: to connect, to listen or to open a UDP socket
    /// (§4 to §6).
    kind: BlockKind,
    /// Whether a server's port listens for the block, since its last order.
    listening: bool,
    /// The open connection's ends, and since when it is open.
    open: Option<(Ends, u64)>,
    /// The failed attempts since the connection was last open, `Enable` went TRUE or the address
    /// changed.
    attempts: u32,
    /// Since when the link is down: since its connection ended, `Enable` went TRUE or the address
    /// changed.
    down_since: u64,
    /// The cause of the latest failed attempt since then.
    failed: Option<Cause>,
    throttles: [Throttle; 5],
    /// What the link recorded, and what the traffic keeps, since the runtime last took them.
    given: Given,
    /// The link's counters (§8 item 7).
    counts: Counts,
}

impl History {
    /// The history of the link named `link`.
    #[must_use]
    pub fn new(link: String) -> Self {
        Self {
            link,
            target: None,
            kind: BlockKind::TcpClient,
            listening: false,
            open: None,
            attempts: 0,
            down_since: 0,
            failed: None,
            throttles: Default::default(),
            given: Given::default(),
            counts: Counts::default(),
        }
    }

    /// The link's name.
    #[must_use]
    pub fn link(&self) -> &str {
        &self.link
    }

    /// Where the block connects, its `Host` and `Port`, or where a server listens or a UDP socket
    /// receives, its `LocalHost`, empty for every interface, and its port, as its last order gave
    /// them; none while it is switched off.
    #[must_use]
    pub fn target(&self) -> Option<(&str, u16)> {
        self.target
            .as_ref()
            .map(|(host, port)| (host.as_str(), *port))
    }

    /// The open connection: the address and port it reached, a server's client, or where a UDP
    /// socket receives, and since when it is open, at the times the runtime gives (§8 item 4).
    #[must_use]
    pub fn open_connection(&self) -> Option<(SocketAddrV4, u64)> {
        self.open.as_ref().map(|(ends, since)| (ends.peer, *since))
    }

    /// Notes the block's order at `now`, which the runtime noted at `time_us` (§4 item 1),
    /// `carried` being what its connection carried so far: a close or a change of address closes
    /// the open connection with no cause, and the attempts after a change of address or `Enable`
    /// going TRUE are counted anew.
    pub fn order(&mut self, order: &Order, now: u64, time_us: u64, carried: Carried) {
        match order {
            Order::Keep => {}
            Order::Connect { host, port }
            | Order::Listen { host, port }
            | Order::Open { host, port } => {
                self.close(now, time_us, carried);
                self.target = Some((host.clone(), *port));
                self.kind = match order {
                    Order::Listen { .. } => BlockKind::TcpServer,
                    Order::Open { .. } => BlockKind::UdpSocket,
                    _ => BlockKind::TcpClient,
                };
                self.listening = false;
                self.down(now);
            }
            Order::Close => {
                self.close(now, time_us, carried);
                self.target = None;
                self.listening = false;
            }
        }
    }

    /// Notes what the block's connection did at `time_us`, as the runtime took it at `now`, and
    /// counts it (§8 item 7): a connection that opened, a failed attempt, and the end of a client's
    /// connection, which makes its link `Failed` (§9).
    pub fn note(&mut self, event: &Event, now: u64, time_us: u64) {
        if self.target.is_none() {
            return;
        }
        match event {
            Event::Connected(ends) => {
                self.count_connection();
                let after_failures = self.attempts > 0;
                let record = Record {
                    local: ends.local,
                    attempts: after_failures.then_some(self.attempts),
                    down_ms: after_failures.then(|| now.saturating_sub(self.down_since)),
                    ..self.record(Kind::Connected, ends.peer.to_string())
                };
                self.offer(record, now, time_us);
                self.open = Some((*ends, now));
                self.attempts = 0;
                self.failed = None;
            }
            // A UDP socket opened (§6 item 1): recorded as a connection that opened, where it
            // receives, with the port the network chose for `LocalPort` 0.
            Event::Opened(local) => {
                self.count_connection();
                let after_failures = self.attempts > 0;
                let record = Record {
                    local: Some(*local),
                    attempts: after_failures.then_some(self.attempts),
                    down_ms: after_failures.then(|| now.saturating_sub(self.down_since)),
                    ..self.record(Kind::Connected, self.place_at(local.port()))
                };
                self.offer(record, now, time_us);
                let ends = Ends {
                    local: Some(*local),
                    peer: *local,
                };
                self.open = Some((ends, now));
                self.attempts = 0;
                self.failed = None;
            }
            // A block that serves a client shows no failure of its port's listening (§5 item 1).
            Event::Failed(_) if self.listens() && self.open.is_some() => {}
            Event::Failed(failure) => {
                self.count_failure();
                if self.listening {
                    // The server's port stopped listening: its link is down from now.
                    self.listening = false;
                    self.down_since = now;
                }
                self.attempts = self.attempts.saturating_add(1);
                if self.failed != Some(failure.cause()) {
                    self.failed = Some(failure.cause());
                    let peer = self.place();
                    let record = Record {
                        address: self.resolved(failure),
                        attempts: Some(self.attempts),
                        ..self.with_cause(Kind::Failed, peer, failure)
                    };
                    self.offer(record, now, time_us);
                }
            }
            Event::Ended(failure, carried) => {
                // A server's client that leaves returns it to listening, which is no failure (§5
                // item 2).
                if !self.listens() {
                    self.count_failure();
                }
                if let Some((ends, since)) = self.open.take() {
                    let record = Record {
                        local: ends.local,
                        open_ms: Some(now.saturating_sub(since)),
                        carried: Some(*carried),
                        ..self.with_cause(Kind::Closed, self.peer_of(&ends), failure)
                    };
                    self.offer(record, now, time_us);
                }
                self.down(now);
            }
            // A server's port listens for a block without a client: recorded once, after
            // failures with their attempts and how long the link was down, which are then
            // counted anew.
            Event::Listening if self.listens() && self.open.is_none() && !self.listening => {
                let after_failures = self.attempts > 0;
                let record = Record {
                    attempts: after_failures.then_some(self.attempts),
                    down_ms: after_failures.then(|| now.saturating_sub(self.down_since)),
                    ..self.record(Kind::Listening, self.place())
                };
                self.offer(record, now, time_us);
                self.listening = true;
                self.attempts = 0;
                self.failed = None;
            }
            Event::Listening | Event::Sent(_) | Event::SendFailed(..) => {}
        }
    }

    /// Notes that the server closed a client at `ends` at `time_us`, as the runtime took it at
    /// `now`, as no block was free for it (§5 item 1, §8 item 2): `turned_away`, with this
    /// runtime's end and the client's.
    pub fn turned_away(&mut self, ends: Ends, now: u64, time_us: u64) {
        if self.target.is_none() {
            return;
        }
        let record = Record {
            local: ends.local,
            ..self.record(Kind::TurnedAway, ends.peer.to_string())
        };
        self.offer(record, now, time_us);
    }

    /// Notes that a UDP socket with `LocalPort` 0 dropped a datagram from `ends.peer`, which
    /// reached it at `ends.local`, at `time_us`, as the runtime took it at `now` (§6 item 2): the
    /// link counts it, and records it as `turned_away` (§8 items 2 and 7).
    pub fn dropped(&mut self, ends: Ends, now: u64, time_us: u64) {
        if self.target.is_none() {
            return;
        }
        self.count_dropped();
        self.turned_away(ends, now, time_us);
    }

    /// Whether the block serves: its last order was to listen (§5).
    fn listens(&self) -> bool {
        self.kind == BlockKind::TcpServer
    }

    /// Where the block connects, `<Host>:<Port>`, or where a server listens or a UDP socket
    /// receives: `every interface, port <Port>`, or `<LocalHost>, port <Port>`; empty while it is
    /// switched off.
    fn place(&self) -> String {
        match &self.target {
            None => String::new(),
            Some((host, port)) if self.kind == BlockKind::TcpClient => format!("{host}:{port}"),
            Some((_, port)) => self.place_at(*port),
        }
    }

    /// Where a server listens or a UDP socket receives, at `port`: `every interface, port <port>`
    /// or `<LocalHost>, port <port>`.
    fn place_at(&self, port: u16) -> String {
        match &self.target {
            Some((host, _)) if !host.is_empty() => format!("{host}, port {port}"),
            _ => format!("every interface, port {port}"),
        }
    }

    /// The `peer` of the record of an opened or an ended connection between `ends`: the address
    /// and port it reached, or for a UDP socket where it receives (§8 item 2).
    fn peer_of(&self, ends: &Ends) -> String {
        if self.kind == BlockKind::UdpSocket {
            self.place_at(ends.peer.port())
        } else {
            ends.peer.to_string()
        }
    }

    /// What the link recorded by `now`, oldest first: the events it recorded at once, and the last
    /// of those it counted whose wait has ended, with how many came.
    pub fn take(&mut self, now: u64) -> Vec<Record> {
        self.flush(now);
        core::mem::take(&mut self.given.recorded)
    }

    /// The events that the block's traffic keeps by `now`, oldest first, each with the time the
    /// runtime gave as the connection did it (§8 item 3): each opening and end of a connection,
    /// and the link's other records, one that counts repeated events at the time of the last of
    /// them.
    pub fn take_traffic(&mut self, now: u64) -> Vec<(Record, u64)> {
        self.flush(now);
        core::mem::take(&mut self.given.shown)
    }

    /// The link's last records, when the runtime closes the block's connection at `now`, noted at
    /// `time_us`, because the program stops or restarts or an online change removes the block,
    /// `carried` being what the connection carried: what the link recorded and has not been taken,
    /// the last event of each kind that it counted so far, with how many came, and `closed` with
    /// no cause for the open connection, which the traffic keeps too. The link records nothing
    /// after them.
    pub fn finish(&mut self, now: u64, time_us: u64, carried: Carried) -> Vec<Record> {
        for throttle in &mut self.throttles {
            throttle.flush(now, &mut self.given);
            throttle.finish(&mut self.given);
        }
        if let Some(record) = self.closing(now, carried) {
            self.given.shown.push((record.clone(), time_us));
            self.given.recorded.push(record);
        }
        self.target = None;
        core::mem::take(&mut self.given.recorded)
    }

    /// Ends each wait that has ended by `now`, recording the last event it counted.
    fn flush(&mut self, now: u64) {
        for throttle in &mut self.throttles {
            throttle.flush(now, &mut self.given);
        }
    }

    /// The block closed its open connection at `now`, noted at `time_us`: `closed`, with no cause.
    fn close(&mut self, now: u64, time_us: u64, carried: Carried) {
        if let Some(record) = self.closing(now, carried) {
            self.offer(record, now, time_us);
        }
    }

    /// `closed` with no cause for the open connection, which closes at `now`; none when no
    /// connection is open.
    fn closing(&mut self, now: u64, carried: Carried) -> Option<Record> {
        let (ends, since) = self.open.take()?;
        Some(Record {
            local: ends.local,
            error: Some(Cause::None),
            open_ms: Some(now.saturating_sub(since)),
            carried: Some(carried),
            ..self.record(Kind::Closed, self.peer_of(&ends))
        })
    }

    /// The link is down from `now`: its attempts are counted anew.
    fn down(&mut self, now: u64) {
        self.attempts = 0;
        self.down_since = now;
        self.failed = None;
    }

    /// A record of `kind` with `peer` and no other member.
    fn record(&self, kind: Kind, peer: String) -> Record {
        Record {
            link: self.link.clone(),
            kind,
            local: None,
            peer,
            address: None,
            error: None,
            text: None,
            attempts: None,
            down_ms: None,
            open_ms: None,
            carried: None,
            repeats: None,
        }
    }

    /// A record of `kind` with `peer` and the cause and text of `failure`.
    fn with_cause(&self, kind: Kind, peer: String, failure: &Failure) -> Record {
        Record {
            error: Some(failure.cause()),
            text: Some(failure.text().to_string()),
            ..self.record(kind, peer)
        }
    }

    /// The address a name resolved to that a failed attempt tried last, when the block names its
    /// host by its name (§8 item 2); its `peer` gives an address itself.
    fn resolved(&self, failure: &Failure) -> Option<SocketAddrV4> {
        match &self.target {
            Some((host, _))
                if self.kind == BlockKind::TcpClient && host.parse::<Ipv4Addr>().is_err() =>
            {
                failure.address()
            }
            _ => None,
        }
    }

    /// Offers `record`, of what the connection did at `time_us`, to the link at `now`: the traffic
    /// keeps each opening and end of a connection at once, and the link records it, or counts it
    /// (§8 items 2 and 3).
    fn offer(&mut self, record: Record, now: u64, time_us: u64) {
        if record.kind.opens_or_ends() {
            self.given.shown.push((record.clone(), time_us));
        }
        self.throttles[record.kind.index()].offer(record, now, time_us, &mut self.given);
    }
}

/// What a link gives the runtime, oldest first: what it records in the event store (§8 item 2),
/// and the events that its block's traffic keeps, each with its time (§8 item 3).
#[derive(Debug, Clone, Default)]
struct Given {
    recorded: Vec<Record>,
    shown: Vec<(Record, u64)>,
}

impl Given {
    /// `record`, which the link records, of what the connection did at `time_us`: the traffic keeps
    /// it too, unless it opens or ends a connection, of which the traffic keeps each as it comes.
    fn record(&mut self, record: Record, time_us: u64) {
        if !record.kind.opens_or_ends() {
            self.shown.push((record.clone(), time_us));
        }
        self.recorded.push(record);
    }
}

/// How often a link records the events of one kind: one at once, then, for a wait of a minute,
/// it counts those that follow, and when the wait ends records the last of them with how many
/// came, and waits twice as long, up to an hour. A minute without one ends the doubling: when
/// the last of them came a minute or more before the wait ended, or none came, the next is
/// recorded at once again.
#[derive(Debug, Clone)]
struct Throttle {
    /// How long the current or the next wait is.
    wait: u64,
    /// When the current wait ends; none while the next event is recorded at once.
    until: Option<u64>,
    /// The last event counted in the current wait, when the connection did it, and how many came.
    counted: Option<(Record, u64, u32)>,
    /// When the last event came.
    last: u64,
}

impl Default for Throttle {
    fn default() -> Self {
        Self {
            wait: MINUTE,
            until: None,
            counted: None,
            last: 0,
        }
    }
}

impl Throttle {
    /// Takes `record`, which came at `now`, of what the connection did at `time_us`: recorded into
    /// `given` at once, or counted.
    fn offer(&mut self, record: Record, now: u64, time_us: u64, given: &mut Given) {
        self.flush(now, given);
        self.last = now;
        if self.until.is_some() {
            let count = self.counted.as_ref().map_or(0, |(.., count)| *count);
            self.counted = Some((record, time_us, count.saturating_add(1)));
        } else {
            given.record(record, time_us);
            self.until = Some(now.saturating_add(self.wait));
        }
    }

    /// Ends each wait that has ended by `now`, recording the last event it counted into `given`.
    fn flush(&mut self, now: u64, given: &mut Given) {
        while let Some(until) = self.until
            && now >= until
        {
            match self.counted.take() {
                Some((mut record, time_us, count)) => {
                    record.repeats = Some(count);
                    given.record(record, time_us);
                    if until.saturating_sub(self.last) >= MINUTE {
                        self.end();
                    } else {
                        self.wait = self.wait.saturating_mul(2).min(HOUR);
                        self.until = Some(until.saturating_add(self.wait));
                    }
                }
                None => self.end(),
            }
        }
    }

    /// Records the last event counted in the current wait into `given` before the wait ends, with
    /// how many came: the link records nothing after it.
    fn finish(&mut self, given: &mut Given) {
        if let Some((mut record, time_us, count)) = self.counted.take() {
            record.repeats = Some(count);
            given.record(record, time_us);
        }
        self.end();
    }

    /// Ends the doubling: the next event is recorded at once.
    fn end(&mut self) {
        self.wait = MINUTE;
        self.until = None;
    }
}

/// The time the tests give as the connection did what they note at `ms` on the runtime's clock:
/// microseconds since 1970 (UTC), the clock's start being 1,800,000,000 s after 1970, so that a
/// time on the wrong clock shows.
#[cfg(test)]
fn utc(ms: u64) -> u64 {
    1_800_000_000_000_000 + ms * 1_000
}

mod counts;
mod detail;

pub use counts::Counts;
pub use detail::bytes;

#[cfg(test)]
mod server_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod udp_tests;
