//! A socket block's link's counters (specification 49 §8 item 7): its connections, its failures,
//! the bytes each way, the datagrams a UDP socket dropped, and when bytes last went each way,
//! from the program's start. The link counts
//! the events as it notes them, so that it counts each, also those it does not record (§8 item 2).
//! These rules are the same on every runtime (§10 item 3).

use super::History;
use crate::sockets::traffic::Direction;

/// A link's counters (§8 item 7), from the program's start.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    /// The connections that opened; a server's are its clients' connections, a UDP socket's the
    /// times its socket opened.
    pub connections: u64,
    /// What made the link `Failed` (§9): the attempts that failed, refused addresses among them,
    /// and the ends of a client's connections that neither the block nor the runtime made.
    pub failures: u64,
    /// The datagrams a UDP socket with `LocalPort` 0 dropped, from a host and port that `connect`
    /// does not allow (§6 item 2); the TCP blocks drop none.
    pub dropped: u64,
    /// The bytes that arrived.
    pub bytes_in: u64,
    /// The bytes handed to the network.
    pub bytes_out: u64,
    /// When bytes last arrived, in microseconds since 1970 (UTC); none before the first piece in.
    pub last_in_us: Option<u64>,
    /// When bytes last went out, in microseconds since 1970 (UTC); none before the first piece out.
    pub last_out_us: Option<u64>,
}

impl History {
    /// The link's counters (§8 item 7).
    #[must_use]
    pub const fn counts(&self) -> Counts {
        self.counts
    }

    /// Counts a piece of `len` bytes that went `direction` at `time_us`, in microseconds since
    /// 1970 (UTC), as the block's traffic gets it (§8 item 3). Nothing that went is no piece.
    pub fn piece(&mut self, direction: Direction, len: usize, time_us: u64) {
        if len == 0 {
            return;
        }
        let len = u64::try_from(len).unwrap_or(u64::MAX);
        let counts = &mut self.counts;
        let (bytes, last) = match direction {
            Direction::In => (&mut counts.bytes_in, &mut counts.last_in_us),
            Direction::Out => (&mut counts.bytes_out, &mut counts.last_out_us),
        };
        *bytes = bytes.saturating_add(len);
        *last = Some(time_us);
    }

    /// Counts a connection that opened.
    pub(super) fn count_connection(&mut self) {
        self.counts.connections = self.counts.connections.saturating_add(1);
    }

    /// Counts a failure.
    pub(super) fn count_failure(&mut self) {
        self.counts.failures = self.counts.failures.saturating_add(1);
    }

    /// Counts a datagram that a UDP socket dropped.
    pub(super) fn count_dropped(&mut self) {
        self.counts.dropped = self.counts.dropped.saturating_add(1);
    }
}

#[cfg(test)]
#[path = "counts_tests.rs"]
mod tests;
