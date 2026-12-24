//! A socket block's link summed up in words, the `Detail` that `Comm.Link` shows (specification
//! 49 §9): the open connection with how long it has been open and the bytes it carried, the
//! address the block tries with its failed attempts and when the next comes, where a server
//! listens, or where a UDP socket receives. These words are the same on every runtime (§10 item
//! 3).

use alloc::format;
use alloc::string::String;

use super::History;
use crate::sockets::client::{BlockKind, Carried, LinkState};

/// The units of a time, each with its milliseconds, the largest first.
const TIME_UNITS: [(u64, &str); 4] = [
    (86_400_000, "d"),
    (3_600_000, "h"),
    (60_000, "min"),
    (1_000, "s"),
];

/// The units of a count of bytes from 1,000 up, each with its bytes, the largest first.
const BYTE_UNITS: [(u64, &str); 3] = [(1_000_000_000, "GB"), (1_000_000, "MB"), (1_000, "kB")];

impl History {
    /// The link summed up at `now` (§9), the block being in `state`, its connection having carried
    /// `carried` so far, and its next attempt coming at `next`: empty while the block is switched
    /// off. A failing block gives its `Host` and `Port`, the attempts that failed since the link
    /// was last up, left out before the first, and the time until the next attempt, or `trying
    /// again` once it is due. A server gives where it listens in their place, and without a
    /// client `listening on` it (§5 item 3). While the next connection waits for the program to take
    /// the `left` bytes of the last one (§4 item 3), it says so, in place of `trying again` for one
    /// that connects. A UDP socket gives where it receives in their place,
    /// and while it is open how long, the bytes of its datagrams and the datagrams the link
    /// dropped (§6 item 2).
    #[must_use]
    pub fn detail(
        &self,
        state: LinkState,
        now: u64,
        carried: Carried,
        next: Option<u64>,
        left: usize,
    ) -> String {
        let target = self.place();
        let left = (left > 0).then(|| {
            let left = bytes(u64::try_from(left).unwrap_or(u64::MAX));
            format!(", {left} of the last connection wait for the program")
        });
        match (state, &self.open) {
            (LinkState::Disabled, _) => String::new(),
            (LinkState::Connected, Some((ends, since, _))) if self.kind == BlockKind::UdpSocket => {
                let dropped = match self.counts.dropped {
                    0 => String::new(),
                    1 => String::from(", 1 datagram dropped"),
                    count => format!(", {count} datagrams dropped"),
                };
                format!(
                    "{}, open {}, {} in, {} out{dropped}",
                    self.place_at(ends.peer.port()),
                    time(now.saturating_sub(*since)),
                    bytes(carried.bytes_in),
                    bytes(carried.bytes_out),
                )
            }
            (LinkState::Connected, Some((ends, since, _))) => format!(
                "{}, open {}, {} in, {} out",
                ends.peer,
                time(now.saturating_sub(*since)),
                bytes(carried.bytes_in),
                bytes(carried.bytes_out),
            ),
            (LinkState::Connected | LinkState::Connecting, _) if self.listens() => {
                format!("listening on {target}{}", left.unwrap_or_default())
            }
            (LinkState::Connected | LinkState::Connecting, _) => target,
            (LinkState::Failed, _) => {
                let attempts = if self.attempts > 0 {
                    format!(", attempt {}", self.attempts)
                } else {
                    String::new()
                };
                let next = match next {
                    Some(next) if next > now => {
                        format!(
                            ", next in {}",
                            time((next - now).div_ceil(1_000).saturating_mul(1_000))
                        )
                    }
                    _ => left
                        .filter(|_| !self.listens())
                        .unwrap_or_else(|| String::from(", trying again")),
                };
                format!("{target}{attempts}{next}")
            }
        }
    }
}

/// `ms` in its two largest units, rounded down, without the smaller of the two when that is 0:
/// `0 s`, `45 s`, `12 min 5 s`, `2 h 13 min`, `3 d`.
#[must_use]
pub fn time(ms: u64) -> String {
    let mut units = TIME_UNITS.iter().skip_while(|(unit, _)| ms < *unit);
    let Some(&(unit, name)) = units.next() else {
        return String::from("0 s");
    };
    let rest = ms % unit;
    match units.next() {
        Some(&(smaller, smaller_name)) if rest >= smaller => {
            format!("{} {name} {} {smaller_name}", ms / unit, rest / smaller)
        }
        _ => format!("{} {name}", ms / unit),
    }
}

/// `count` bytes in whole `B` below 1,000, and otherwise in the largest unit of which there is at
/// least 1, rounded down, with one decimal below 10: `999 B`, `1.0 kB`, `9.9 kB`, `380 kB` (§9).
/// Devices & Connections gives a link's counted bytes so too (§8 item 7).
#[must_use]
pub fn bytes(count: u64) -> String {
    for (unit, name) in BYTE_UNITS {
        if count >= unit {
            let tenths = count / (unit / 10);
            return if tenths < 100 {
                format!("{}.{} {name}", tenths / 10, tenths % 10)
            } else {
                format!("{} {name}", count / unit)
            };
        }
    }
    format!("{count} B")
}

#[cfg(test)]
mod tests;
