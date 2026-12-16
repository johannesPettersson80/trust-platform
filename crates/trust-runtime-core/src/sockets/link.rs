//! What a block's connection and the scan that runs the block's rules share, on every runtime
//! (specification 49 §4, §8 and §10 item 3): the timing of the block's attempts, from its times,
//! and what its connection did since the scan last took it.

use alloc::string::String;
use alloc::vec::Vec;
use core::time::Duration;

use super::client::{Carried, Ends, Event};
use super::traffic::Bytes;

/// The shortest `Timeout` the runtime takes (§4 item 1).
pub const SHORTEST_TIMEOUT: Duration = Duration::from_millis(1);
/// The shortest `RetryTime` the runtime takes (§4 item 1).
pub const SHORTEST_RETRY: Duration = Duration::from_millis(100);
/// The longest `KeepAlive`, in whole seconds (§8 item 6).
pub const LONGEST_KEEP_ALIVE: Duration = Duration::from_secs(32_767);
/// How long a connection waits for the answer to a keep-alive probe before it sends the next
/// (§8 item 6).
pub const PROBE_INTERVAL: Duration = Duration::from_secs(5);
/// How many probes go unanswered before the peer counts as silent (§8 item 6).
pub const PROBES: u32 = 3;
/// How long a peer may answer nothing when the block sends no probes (§8 item 6).
pub const UNPROBED_SILENCE: Duration = Duration::from_secs(45);

/// The timing of a block's attempts, from its inputs (§4 item 1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Timing {
    /// `Timeout`.
    pub timeout: Duration,
    /// `Timeout` as its `TIME` literal, which the texts of `NoAnswer` and `CannotResolve` give.
    pub timeout_text: String,
    /// `RetryTime`.
    pub retry: Duration,
    /// `KeepAlive` in whole seconds; none for no probes (§8 item 6).
    pub keep_alive: Option<Duration>,
}

impl Timing {
    /// The timing of a block whose `Timeout`, `RetryTime` and `KeepAlive` are as given, `timeout`
    /// also as its `TIME` literal: `Timeout` and `RetryTime` each at least the shortest the
    /// runtime takes (§4 item 1); `KeepAlive` in whole seconds, rounded up, at most 32,767 s, and
    /// no probes for `T#0s` (§8 item 6).
    #[must_use]
    pub fn new(
        timeout: Duration,
        timeout_text: String,
        retry: Duration,
        keep_alive: Duration,
    ) -> Self {
        Self {
            timeout: timeout.max(SHORTEST_TIMEOUT),
            timeout_text,
            retry: retry.max(SHORTEST_RETRY),
            keep_alive: (!keep_alive.is_zero()).then(|| {
                let seconds = keep_alive.as_secs() + u64::from(keep_alive.subsec_nanos() > 0);
                Duration::from_secs(seconds).min(LONGEST_KEEP_ALIVE)
            }),
        }
    }

    /// How long a peer may answer nothing before its connection counts as lost: `KeepAlive` and
    /// the probes after it, or 45 s for a block that sends none (§8 item 6).
    #[must_use]
    pub fn silence(&self) -> Duration {
        self.keep_alive
            .map_or(UNPROBED_SILENCE, |idle| idle + PROBE_INTERVAL * PROBES)
    }
}

/// What a connection did, in the order it did it, each with its time in microseconds since 1970
/// (UTC) (§8 items 2 and 3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Happened {
    /// An event, which the block's rules and its link note.
    Event(Event, u64),
    /// Bytes that went one way, read or handed to the network at once.
    Bytes(Bytes, u64),
    /// A client that a server's port turned away, which the link of the port's first block
    /// records (§5 item 1); the block's rules do not see it.
    TurnedAway(Ends, u64),
    /// A datagram that a UDP socket with `LocalPort` 0 dropped because `connect` does not allow its
    /// source (§6 item 2); the link counts it and records it as `turned_away` (§8 items 2 and 7),
    /// and the block's rules do not see it.
    Dropped(Ends, u64),
}

impl Happened {
    /// How many bytes it holds: none for an event or a client turned away.
    #[must_use]
    pub fn byte_count(&self) -> usize {
        match self {
            Self::Bytes(bytes, _) => bytes.data.len(),
            Self::Event(..) | Self::TurnedAway(..) | Self::Dropped(..) => 0,
        }
    }
}

/// What the scan that closes a connection takes with it: what the connection did since the scan
/// last took it, and the bytes it carried (§8 items 2 and 3).
#[derive(Debug, Default)]
pub struct Last {
    /// What the connection did since the scan last took it, in order.
    pub happened: Vec<Happened>,
    /// The bytes it carried each way.
    pub carried: Carried,
}

#[cfg(test)]
mod tests;
