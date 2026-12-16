//! What a socket block's link keeps of its traffic (specification 49 §8 item 3): the bytes it sent
//! and received, in the pieces the runtime read and wrote, each with its time, its direction and
//! its cycle, and the link's events in their place among them. It keeps the newest pieces within a
//! limit of bytes and of pieces, and gives them a part at a time to a client that follows them.
//! The runtime that runs the block gives each piece its number, its time and its cycle; these rules
//! are the same on every runtime (§10 item 3).

use alloc::collections::VecDeque;
use alloc::vec::Vec;

use super::client::Ends;
use super::history::Record;

/// The most pieces one part holds (§8 item 3).
pub const PART_PIECES: usize = 256;

/// The most bytes the pieces of one part hold, the part that `trace.read` answers; a longer piece
/// comes alone (§8 item 3).
pub const PART_BYTES: usize = 4_096;

/// Which way a piece went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// The runtime read it from the connection.
    In,
    /// The runtime handed it to the network.
    Out,
}

impl Direction {
    /// Its name, as `comm.traffic` gives it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::In => "in",
            Self::Out => "out",
        }
    }
}

/// Bytes that went one way, read or written at once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bytes {
    /// Which way.
    pub direction: Direction,
    /// The cycle they belong to.
    pub cycle: u64,
    /// The connection they went on: its packets in the pcapng file go between these ends. For a
    /// UDP datagram, the socket's end and where the datagram came from or went to.
    pub ends: Ends,
    /// The bytes.
    pub data: Vec<u8>,
    /// They are a UDP datagram, which is a piece also without bytes (§8 item 3), and whose peer
    /// `comm.traffic` gives.
    pub datagram: bool,
}

/// What a piece holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    /// Bytes that went one way.
    Bytes(Bytes),
    /// An event the link recorded (§8 item 2).
    Event(Record),
}

/// A piece of a block's traffic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    /// Its number: larger than the number of every piece kept before it, those of the runtime's
    /// other blocks included.
    pub seq: u64,
    /// Its time, in microseconds since 1970 (UTC).
    pub time_us: u64,
    /// What it holds.
    pub content: Content,
}

impl Piece {
    /// The bytes it holds; none for an event.
    #[must_use]
    pub fn len(&self) -> usize {
        match &self.content {
            Content::Bytes(bytes) => bytes.data.len(),
            Content::Event(_) => 0,
        }
    }

    /// Whether it holds no bytes: an event, or a UDP datagram without bytes.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// How much traffic a block keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// The most bytes its pieces hold.
    pub bytes: usize,
    /// The most pieces, its events among them.
    pub pieces: usize,
}

impl Limits {
    /// A computer's: the newest 64 KiB of bytes, in at most 4,096 pieces (§8 item 3).
    pub const COMPUTER: Self = Self {
        bytes: 64 * 1024,
        pieces: 4_096,
    };
}

/// A part of a block's traffic, as `comm.traffic` answers it (§8 item 3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    /// The pieces, oldest first.
    pub pieces: Vec<Piece>,
    /// The number of the last piece it holds; when it holds none, the number it followed, or 0.
    pub next: u64,
    /// Pieces after the number it followed were displaced before it was taken.
    pub lost: bool,
}

/// The traffic one block keeps.
#[derive(Debug, Clone)]
pub struct Traffic {
    limits: Limits,
    pieces: VecDeque<Piece>,
    /// The bytes the kept pieces hold.
    bytes: usize,
    /// The number of the newest piece displaced; 0 before one was.
    displaced: u64,
}

impl Traffic {
    /// A block's traffic, kept within `limits`.
    #[must_use]
    pub fn new(limits: Limits) -> Self {
        Self {
            limits,
            pieces: VecDeque::new(),
            bytes: 0,
            displaced: 0,
        }
    }

    /// Keeps `bytes`, which went at `time_us`, as piece `seq`. A UDP datagram without bytes is a
    /// piece too (§8 item 3); nothing else that went without bytes is one.
    pub fn bytes(&mut self, seq: u64, time_us: u64, bytes: Bytes) {
        if bytes.data.is_empty() && !bytes.datagram {
            return;
        }
        self.keep(Piece {
            seq,
            time_us,
            content: Content::Bytes(bytes),
        });
    }

    /// Keeps `record`, an event the link recorded at `time_us`, as piece `seq`.
    pub fn event(&mut self, seq: u64, time_us: u64, record: Record) {
        self.keep(Piece {
            seq,
            time_us,
            content: Content::Event(record),
        });
    }

    /// The pieces it keeps, oldest first.
    pub fn pieces(&self) -> impl Iterator<Item = &Piece> {
        self.pieces.iter()
    }

    /// The part that follows piece `after`, or that starts with the oldest piece without it: at
    /// most [`PART_PIECES`] pieces whose bytes add up to at most [`PART_BYTES`], but the first
    /// piece that follows whatever its length.
    #[must_use]
    pub fn part(&self, after: Option<u64>) -> Part {
        let from = after.unwrap_or(0);
        let first = self.pieces.partition_point(|piece| piece.seq <= from);
        let mut pieces = Vec::new();
        let mut bytes = 0usize;
        for piece in self.pieces.range(first..) {
            let len = piece.len();
            if pieces.len() == PART_PIECES || (!pieces.is_empty() && bytes + len > PART_BYTES) {
                break;
            }
            bytes += len;
            pieces.push(piece.clone());
        }
        Part {
            next: pieces.last().map_or(from, |piece| piece.seq),
            lost: after.is_some_and(|after| after < self.displaced),
            pieces,
        }
    }

    /// Keeps `piece` as the newest, displacing the oldest while the pieces hold more than the
    /// limits allow; a single piece longer than the limit of bytes stays alone.
    fn keep(&mut self, piece: Piece) {
        self.bytes += piece.len();
        self.pieces.push_back(piece);
        while self.pieces.len() > 1
            && (self.bytes > self.limits.bytes || self.pieces.len() > self.limits.pieces)
        {
            if let Some(oldest) = self.pieces.pop_front() {
                self.bytes -= oldest.len();
                self.displaced = oldest.seq;
            }
        }
    }
}

#[cfg(test)]
mod tests;
