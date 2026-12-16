//! The socket blocks of a program on a device that has its own network (specification 49 §2, §4 to
//! §6, §8 and §10 item 2). The rules, the events and the traffic are the portable core's, as on a
//! computer; the device gives the connections, which its network steps between the scans, and
//! this module runs each block's rules once a scan, after the inputs are read. A device runs the
//! TCP blocks over its network; a `UdpSocket` fails with the reason its connection gives
//! ([`BlockConnection::open`]).

mod block;
mod members;
mod no_network;
mod program;

use alloc::boxed::Box;
use alloc::format;
use alloc::vec::Vec;

use trust_runtime_core::sockets::cause::{self, Failure};
use trust_runtime_core::sockets::client::Carried;
use trust_runtime_core::sockets::history::Record;
use trust_runtime_core::sockets::link::{Happened, Last, Timing};
use trust_runtime_core::sockets::traffic::{Limits, Part, Piece};
use trust_runtime_core::sockets::SocketAllowList;

use self::block::Block;
pub use self::no_network::NoNetwork;
pub use self::program::{block_count, BlockCount, BlockProgram, BlockStructure};

/// A block's connection, which the device's network keeps (specification 49 §3 to §5). It does not
/// wait: the network steps it between the scans, and what it did waits in it for the scan to take.
pub trait BlockConnection {
    /// Connects to `host` and `port`, as a `TcpClient` does, closing the connection to another
    /// address first; each attempt follows `timing`.
    fn connect(&mut self, host: &str, port: u16, timing: Timing);

    /// Serves one client on `local_host` and `port`, as a `TcpServer` does, closing its client's
    /// connection on another address first. An empty `local_host` is every interface.
    fn listen(&mut self, local_host: &str, port: u16, timing: Timing);

    /// Opens a UDP socket on `local_host`, empty for every interface, and `port`, as a `UdpSocket`
    /// does, closing the socket on another address first (§6 item 1). A device that cannot open
    /// the socket at all gives its reason, which the block reports as its failure; a device that
    /// runs no UDP socket yet says so, which this default does.
    ///
    /// # Errors
    ///
    /// The failure of a device that cannot open the socket.
    fn open(&mut self, local_host: &str, port: u16, _timing: Timing) -> Result<(), Failure> {
        let place = cause::listening_on(local_host, port);
        Err(Failure::other(
            &format!("open a socket on {place}"),
            "this device does not run UDP sockets yet",
        ))
    }

    /// Gives the times the attempts and the connection follow from now on.
    fn set_timing(&mut self, timing: Timing);

    /// Closes the connection and gives what happened on it since it was last taken, and the bytes
    /// it carried (specification 49 §8 item 2).
    fn close(&mut self) -> Last;

    /// Hands `bytes` to the connection as send `id`, which it answers with an event when they are
    /// all in the network's hands or the connection ends first (§4 item 4).
    fn send(&mut self, id: u32, bytes: Vec<u8>);

    /// The bytes the connection carried since it opened.
    fn carried(&self) -> Carried;

    /// What happened on the connection since the scan took it last, in the order it happened.
    fn take_happened(&mut self) -> Vec<Happened>;

    /// Gives `deliver` the bytes that arrived, at most `limit`, and takes as many as it accepts;
    /// how many it took (§4 item 3).
    fn receive(&mut self, limit: usize, deliver: &mut dyn FnMut(&[u8]) -> bool) -> usize;
}

/// The device's network as a program's blocks see it: it gives each block its connection.
pub trait BlockNetwork {
    /// The connection of the next block of the program, idle until the block asks for one.
    fn connection(&mut self, timing: Timing) -> Box<dyn BlockConnection>;

    /// Gives the lists of what the blocks may reach and serve, which each attempt reads
    /// (specification 49 §3).
    fn set_allow(&mut self, allow: &SocketAllowList);

    /// Now, in microseconds since 1970, or since the device started while its clock is not set: the
    /// time the program's own orders carry in the traffic (§8 item 3).
    fn utc_us(&self) -> u64;

    /// Sets the number of the scan whose bytes the traffic keeps from now on (§8 item 3).
    fn set_scan(&mut self, scan: u64);
}

/// The blocks of one program, which the device runs once a scan, and the traffic they keep.
pub struct DeviceBlocks {
    network: Box<dyn BlockNetwork>,
    limits: Limits,
    /// The program's blocks in the order of its walk, once the first scan found them.
    blocks: Option<Vec<Block>>,
    /// The number of the last piece of traffic kept, from one count for every block (§8 item 3).
    last_piece: u64,
    /// The latest capture of a block's traffic as a pcapng file, with its id: the runtime keeps its
    /// latest capture only (§8 item 3).
    capture: Option<(u64, Vec<u8>)>,
    /// The time of the last scan, in milliseconds, which the program's end is noted at.
    now_ms: u64,
    /// Whether the program ended: its connections are closed, and the next scan finds the blocks
    /// anew.
    ended: bool,
    /// What the links recorded last as the program ended, which the runtime takes (§8 item 2).
    last_records: Vec<Record>,
}

impl DeviceBlocks {
    /// The blocks of a program over `network`, which may reach what `allow` lists, each keeping its
    /// traffic within `limits`.
    #[must_use]
    pub fn new(
        mut network: Box<dyn BlockNetwork>,
        limits: Limits,
        allow: &SocketAllowList,
    ) -> Self {
        network.set_allow(allow);
        Self {
            network,
            limits,
            blocks: None,
            last_piece: 0,
            capture: None,
            now_ms: 0,
            ended: false,
            last_records: Vec::new(),
        }
    }

    /// Runs every block once at the scan `scan`, `now_ms` milliseconds on the device's clock, after
    /// the inputs were read: `program` holds the program's variables; `record` takes what each
    /// block's link recorded (§8 item 2), in order.
    pub fn run<P: BlockProgram + ?Sized>(
        &mut self,
        program: &mut P,
        now_ms: u64,
        scan: u64,
        record: &mut dyn FnMut(Record),
    ) {
        if self.ended {
            // The program runs again, after a stop or a restart: its blocks start anew.
            self.blocks = None;
            self.ended = false;
            for kept in core::mem::take(&mut self.last_records) {
                record(kept);
            }
        }
        self.now_ms = now_ms;
        self.network.set_scan(scan);
        let utc_us = self.network.utc_us();
        let found = self.blocks.get_or_insert_with(|| {
            program::blocks_of(&*program)
                .into_iter()
                .map(|(path, at, kind)| {
                    Block::new(&*program, &path, &at, kind, self.limits, &mut *self.network)
                })
                .collect()
        });
        for block in found.iter_mut() {
            block.run(program, now_ms, utc_us);
            block.keep_traffic(&mut self.last_piece);
            for kept in block.records.drain(..) {
                record(kept);
            }
        }
    }

    /// Ends the blocks as the program ends, at a stop, a fault or a restart: every connection
    /// closes, the link of each block records its last events (§8 item 2), which
    /// [`take_last_records`](Self::take_last_records) gives, and the traffic stays readable until
    /// the program runs again.
    pub fn finish(&mut self) {
        if self.ended {
            return;
        }
        self.ended = true;
        let utc_us = self.network.utc_us();
        for block in self.blocks.iter_mut().flatten() {
            block.finish(self.now_ms, utc_us);
            block.keep_traffic(&mut self.last_piece);
            self.last_records.append(&mut block.records);
        }
    }

    /// What the links recorded last as the program ended, once.
    pub fn take_last_records(&mut self) -> Vec<Record> {
        core::mem::take(&mut self.last_records)
    }

    /// The part of the traffic of the block whose link is `link` that follows piece `after`, or
    /// that starts with its oldest piece; none when no block has that link (`comm.traffic`).
    #[must_use]
    pub fn traffic_part(&self, link: &str, after: Option<u64>) -> Option<Part> {
        self.block(link).map(|block| block.traffic_part(after))
    }

    /// Every piece of the traffic of the block whose link is `link`, oldest first; none when no
    /// block has that link (`comm.traffic` with `"format": "pcapng"`).
    #[must_use]
    pub fn traffic_pieces(&self, link: &str) -> Option<Vec<Piece>> {
        self.block(link).map(Block::traffic_pieces)
    }

    /// Keeps `file` as the latest capture, in place of the one before, and gives its id: one more
    /// than the id of the capture before, from 1.
    pub fn keep_capture(&mut self, file: Vec<u8>) -> u64 {
        let id = self.capture.as_ref().map_or(0, |(id, _)| *id) + 1;
        self.capture = Some((id, file));
        id
    }

    /// The length of the file of the capture `capture`, while it is the latest.
    #[must_use]
    pub fn capture_bytes(&self, capture: u64) -> Option<usize> {
        let (id, file) = self.capture.as_ref()?;
        (*id == capture).then_some(file.len())
    }

    /// Copies the bytes of the file of the capture `capture` from `offset` into `out`, as many as
    /// `out` holds, and gives how many it copied, while it is the latest capture.
    #[must_use]
    pub fn capture_part(&self, capture: u64, offset: usize, out: &mut [u8]) -> Option<usize> {
        let (id, file) = self.capture.as_ref()?;
        let rest = file.get(offset..).filter(|_| *id == capture)?;
        let count = rest.len().min(out.len());
        out[..count].copy_from_slice(&rest[..count]);
        Some(count)
    }

    /// The bytes of memory the traffic of `blocks` blocks may take, each keeping `limits`: its
    /// bytes and its pieces, which wait for the scan as well as are kept, so twice (specification 34
    /// MEM-12, Appendix D.2).
    #[must_use]
    pub const fn traffic_bytes(blocks: usize, limits: Limits) -> usize {
        blocks * 2 * (limits.bytes + limits.pieces * PIECE_BYTES)
    }

    fn block(&self, link: &str) -> Option<&Block> {
        self.blocks
            .as_ref()?
            .iter()
            .find(|block| block.link() == link)
    }
}

/// The bytes one piece of traffic takes beyond its data: its numbers, its ends and an event's
/// members (specification 34 Appendix D.2).
pub const PIECE_BYTES: usize = 192;

#[cfg(test)]
mod tests;
