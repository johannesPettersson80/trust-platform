//! What a connection's link records in the runtime's event store (specification 51 §8 item 2): the
//! openings and ends of its connection, its failed attempts, the points the CPU refuses and the
//! requests of the blocks that fail, each kind at once and then less and less often while it
//! repeats, exactly as specification 49 §8 item 2 says for a socket block's link. The worker gives
//! the times, in milliseconds from a clock of its own that only goes forward, and these rules do
//! not depend on the operating system (§11 item 3).

use std::collections::HashMap;

use trust_runtime_core::sockets::client::{Carried, Ends};
use trust_runtime_core::sockets::history::{bytes, time};
use trust_runtime_core::sockets::traffic::Direction;
use trust_runtime_services::events::S7Record;
use trust_s7::Cause;

use super::failure::Failure;

/// How long a link counts the events of a kind after it recorded one, at first: a minute, in
/// milliseconds.
const MINUTE: u64 = 60_000;
/// The longest it counts them: an hour.
const HOUR: u64 = 60 * MINUTE;

/// The kinds of event, by the `event` member that names them.
const CONNECTED: &str = "connected";
const CLOSED: &str = "closed";
const FAILED: &str = "failed";
const POINT_FAILED: &str = "point_failed";
const REQUEST_FAILED: &str = "request_failed";

/// What a connection did, in the order it did it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Event {
    /// The S7 connection opened, its ISO and S7 connections included, with this PDU size.
    Connected(Ends, u16),
    /// An attempt to open it failed.
    Failed(Failure),
    /// An open connection ended, with what it carried (§8 item 2, `closed`).
    Ended(Failure, Carried),
    /// The CPU refused a point: its global, its address and why (§7 items 1 and 2).
    PointFailed {
        point: String,
        address: String,
        failure: Failure,
    },
    /// The point's global is `Good` again.
    PointGood(String),
    /// A block's request failed after the runtime took it (§6 items 4 and 5).
    RequestFailed {
        block: String,
        address: String,
        failure: Failure,
    },
}

/// A link's counters (§8 item 7), from the program's start.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    /// The connections that opened.
    pub connections: u64,
    /// What made the link `Failed` (§9): the attempts that failed and the ends of an open
    /// connection that the runtime did not make.
    pub failures: u64,
    /// The requests sent.
    pub requests: u64,
    /// The bytes that arrived.
    pub bytes_in: u64,
    /// The bytes handed to the network.
    pub bytes_out: u64,
    /// When bytes last arrived, in microseconds since 1970 (UTC).
    pub last_in_us: Option<u64>,
    /// When bytes last went out, in microseconds since 1970 (UTC).
    pub last_out_us: Option<u64>,
}

/// The events of one connection's link, between the scans.
#[derive(Debug, Clone)]
pub(crate) struct History {
    link: String,
    /// The connection's `host:port`, which a failed attempt gives as its `peer`.
    place: String,
    /// The open connection's ends, and since when it is open.
    open: Option<(Ends, u64)>,
    /// The failed attempts since the connection was last open.
    attempts: u32,
    /// Since when the link is down: since its connection ended or the program started.
    down_since: u64,
    /// The cause of the latest failed attempt since then.
    failed: Option<Cause>,
    /// The cause that each point in `Error` was last recorded with.
    points: HashMap<String, Cause>,
    throttles: [Throttle; 5],
    /// What the link recorded since the runtime last took it.
    due: Vec<S7Record>,
    counts: Counts,
}

impl History {
    /// The history of the link named `link`, whose connection goes to `host` and `port`, from
    /// `now`.
    pub(crate) fn new(link: String, host: &str, port: u16, now: u64) -> Self {
        Self {
            link,
            place: format!("{host}:{port}"),
            open: None,
            attempts: 0,
            down_since: now,
            failed: None,
            points: HashMap::new(),
            throttles: Default::default(),
            due: Vec::new(),
            counts: Counts::default(),
        }
    }

    /// The link's counters (§8 item 7).
    pub(crate) const fn counts(&self) -> Counts {
        self.counts
    }

    /// Counts a piece of `len` bytes that went `direction` at `time_us`, in microseconds since
    /// 1970 (UTC), as the connection's traffic gets it.
    pub(crate) fn piece(&mut self, direction: Direction, len: usize, time_us: u64) {
        if len == 0 {
            return;
        }
        let len = u64::try_from(len).unwrap_or(u64::MAX);
        let (total, last) = match direction {
            Direction::In => (&mut self.counts.bytes_in, &mut self.counts.last_in_us),
            Direction::Out => (&mut self.counts.bytes_out, &mut self.counts.last_out_us),
        };
        *total = total.saturating_add(len);
        *last = Some(time_us);
    }

    /// Counts a request that the connection sent.
    pub(crate) fn request(&mut self) {
        self.counts.requests = self.counts.requests.saturating_add(1);
    }

    /// Notes what the connection did, as the runtime took it at `now`, and counts it (§8 item 7).
    pub(crate) fn note(&mut self, event: &Event, now: u64) {
        match event {
            Event::Connected(ends, pdu) => {
                self.counts.connections = self.counts.connections.saturating_add(1);
                let after_failures = self.attempts > 0;
                let record = S7Record {
                    local: ends.local.map(|local| local.to_string()),
                    pdu: Some(*pdu),
                    attempts: after_failures.then_some(self.attempts),
                    down_ms: after_failures.then(|| now.saturating_sub(self.down_since)),
                    ..self.record(CONNECTED, ends.peer.to_string())
                };
                self.offer(Kind::Connected, record, now);
                self.open = Some((*ends, now));
                self.attempts = 0;
                self.failed = None;
            }
            Event::Failed(failure) => {
                self.counts.failures = self.counts.failures.saturating_add(1);
                self.attempts = self.attempts.saturating_add(1);
                if self.failed != Some(failure.cause()) {
                    self.failed = Some(failure.cause());
                    let record = S7Record {
                        attempts: Some(self.attempts),
                        ..self.with_cause(FAILED, self.place.clone(), failure)
                    };
                    self.offer(Kind::Failed, record, now);
                }
            }
            Event::Ended(failure, carried) => {
                self.counts.failures = self.counts.failures.saturating_add(1);
                if let Some((ends, since)) = self.open.take() {
                    let record = S7Record {
                        local: ends.local.map(|local| local.to_string()),
                        open_ms: Some(now.saturating_sub(since)),
                        bytes_in: Some(carried.bytes_in),
                        bytes_out: Some(carried.bytes_out),
                        ..self.with_cause(CLOSED, ends.peer.to_string(), failure)
                    };
                    self.offer(Kind::Closed, record, now);
                }
                self.down(now);
            }
            Event::PointFailed {
                point,
                address,
                failure,
            } => {
                if self.points.get(point) != Some(&failure.cause()) {
                    self.points.insert(point.clone(), failure.cause());
                    let record = S7Record {
                        point: Some(point.clone()),
                        address: Some(address.clone()),
                        ..self.with_cause(POINT_FAILED, self.peer(), failure)
                    };
                    self.offer(Kind::PointFailed, record, now);
                }
            }
            Event::PointGood(point) => {
                self.points.remove(point);
            }
            Event::RequestFailed {
                block,
                address,
                failure,
            } => {
                let record = S7Record {
                    block: Some(block.clone()),
                    address: Some(address.clone()),
                    ..self.with_cause(REQUEST_FAILED, self.peer(), failure)
                };
                self.offer(Kind::RequestFailed, record, now);
            }
        }
    }

    /// What the link recorded by `now`, oldest first: the events it recorded at once, and the last
    /// of those it counted whose wait has ended, with how many came.
    pub(crate) fn take(&mut self, now: u64) -> Vec<S7Record> {
        for throttle in &mut self.throttles {
            throttle.flush(now, &mut self.due);
        }
        std::mem::take(&mut self.due)
    }

    /// The link's last records, when the runtime closes the connection at `now` because the
    /// program stops or restarts, `carried` being what it carried: what the link recorded and has
    /// not been taken, the last event of each kind that it counted so far with how many came, and
    /// `closed` with the cause `None` for the open connection.
    pub(crate) fn finish(&mut self, now: u64, carried: Carried) -> Vec<S7Record> {
        for throttle in &mut self.throttles {
            throttle.flush(now, &mut self.due);
            throttle.finish(&mut self.due);
        }
        if let Some((ends, since)) = self.open.take() {
            self.due.push(S7Record {
                local: ends.local.map(|local| local.to_string()),
                error: Some(Cause::None.name()),
                open_ms: Some(now.saturating_sub(since)),
                bytes_in: Some(carried.bytes_in),
                bytes_out: Some(carried.bytes_out),
                ..self.record(CLOSED, ends.peer.to_string())
            });
        }
        std::mem::take(&mut self.due)
    }

    /// The link summed up at `now` (§9), `open` saying whether the connection is open with its PDU
    /// size, `carried` being what it carried so far, `failed_points` the points whose quality is
    /// `Error`, and `next` when its next attempt comes while it is failing.
    pub(crate) fn detail(
        &self,
        open: Option<u16>,
        failing: bool,
        now: u64,
        carried: Carried,
        failed_points: usize,
        next: Option<u64>,
    ) -> String {
        match (&self.open, open) {
            (Some((ends, since)), Some(pdu)) => {
                let mut text = format!(
                    "{}, PDU {pdu}, open {}, {} in, {} out",
                    ends.peer,
                    time(now.saturating_sub(*since)),
                    bytes(carried.bytes_in),
                    bytes(carried.bytes_out),
                );
                match failed_points {
                    0 => {}
                    1 => text.push_str(", 1 point failed"),
                    count => text.push_str(&format!(", {count} points failed")),
                }
                text
            }
            _ if failing => {
                let attempts = if self.attempts > 0 {
                    format!(", attempt {}", self.attempts)
                } else {
                    String::new()
                };
                let next = match next {
                    Some(next) if next > now => format!(
                        ", next in {}",
                        time((next - now).div_ceil(1_000).saturating_mul(1_000))
                    ),
                    _ => String::from(", trying again"),
                };
                format!("{}{attempts}{next}", self.place)
            }
            _ => self.place.clone(),
        }
    }

    /// The address of the link's CPU as events name it for what is not the connection's: its
    /// `host:port` while closed, the address reached while open.
    fn peer(&self) -> String {
        self.open
            .as_ref()
            .map_or_else(|| self.place.clone(), |(ends, _)| ends.peer.to_string())
    }

    /// The link is down from `now`: its attempts are counted anew.
    fn down(&mut self, now: u64) {
        self.attempts = 0;
        self.down_since = now;
        self.failed = None;
    }

    fn offer(&mut self, kind: Kind, record: S7Record, now: u64) {
        self.throttles[kind as usize].offer(record, now, &mut self.due);
    }

    /// A record of `event` with `peer` and no other member.
    fn record(&self, event: &'static str, peer: String) -> S7Record {
        S7Record {
            link: self.link.clone(),
            event,
            local: None,
            peer,
            pdu: None,
            point: None,
            block: None,
            address: None,
            error: None,
            text: None,
            attempts: None,
            down_ms: None,
            open_ms: None,
            bytes_in: None,
            bytes_out: None,
            repeats: None,
        }
    }

    /// A record of `event` with `peer` and the cause and text of `failure`.
    fn with_cause(&self, event: &'static str, peer: String, failure: &Failure) -> S7Record {
        S7Record {
            error: Some(failure.cause().name()),
            text: Some(failure.text().to_string()),
            ..self.record(event, peer)
        }
    }
}

/// The kinds of event a link records, which are throttled each apart.
#[derive(Debug, Clone, Copy)]
enum Kind {
    Connected,
    Closed,
    Failed,
    PointFailed,
    RequestFailed,
}

/// How often a link records the events of one kind: one at once, then, for a wait of a minute,
/// it counts those that follow, and when the wait ends records the last of them with how many
/// came, and waits twice as long, up to an hour. A minute without one ends the doubling: when
/// the last of them came a minute or more before the wait ended, or none came, the next is
/// recorded at once again (specification 49 §8 item 2).
#[derive(Debug, Clone)]
struct Throttle {
    /// How long the current or the next wait is.
    wait: u64,
    /// When the current wait ends; none while the next event is recorded at once.
    until: Option<u64>,
    /// The last event counted in the current wait, and how many came.
    counted: Option<(S7Record, u32)>,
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
    /// Takes `record`, which came at `now`: recorded into `due` at once, or counted.
    fn offer(&mut self, record: S7Record, now: u64, due: &mut Vec<S7Record>) {
        self.flush(now, due);
        self.last = now;
        if self.until.is_some() {
            let count = self.counted.as_ref().map_or(0, |(_, count)| *count);
            self.counted = Some((record, count.saturating_add(1)));
        } else {
            due.push(record);
            self.until = Some(now.saturating_add(self.wait));
        }
    }

    /// Ends each wait that has ended by `now`, recording the last event it counted into `due`.
    fn flush(&mut self, now: u64, due: &mut Vec<S7Record>) {
        while let Some(until) = self.until
            && now >= until
        {
            match self.counted.take() {
                Some((mut record, count)) => {
                    record.repeats = Some(count);
                    due.push(record);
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

    /// Records the last event counted in the current wait into `due` before the wait ends, with
    /// how many came: the link records nothing after it.
    fn finish(&mut self, due: &mut Vec<S7Record>) {
        if let Some((mut record, count)) = self.counted.take() {
            record.repeats = Some(count);
            due.push(record);
        }
        self.end();
    }

    /// Ends the doubling: the next event is recorded at once.
    fn end(&mut self) {
        self.wait = MINUTE;
        self.until = None;
    }
}

#[cfg(test)]
mod tests;
