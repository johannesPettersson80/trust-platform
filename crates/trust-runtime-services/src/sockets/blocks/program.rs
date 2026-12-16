//! A program's values as the socket blocks reach them (specification 49 §2 and §4 item 2): the
//! instances of the program, a block's members, their values, and the bytes of the buffers its
//! in-out members name. A runtime reaches them at the access point after the inputs, through the
//! symbol and type tables of the program's image.

use alloc::vec::Vec;

use smol_str::SmolStr;
use trust_runtime_core::error::RuntimeError;
use trust_runtime_core::native::image::Image;
use trust_runtime_core::native::reflect::{member_of, type_is_a, walk_instances};
pub use trust_runtime_core::native::reflect::{Located, Walk};
use trust_runtime_core::native::variables::CompiledVariables;
use trust_runtime_core::sockets::client::BlockKind;
use trust_runtime_core::value::Value;

/// The library's names of the three blocks (specification 49 §4 to §6).
const CLIENT_BLOCK: &str = "Comm.TcpClient";
const SERVER_BLOCK: &str = "Comm.TcpServer";
const UDP_BLOCK: &str = "Comm.UdpSocket";

/// The most blocks of a program that the device runs.
const MAX_BLOCKS: usize = 1_000;

/// The structure of a program as its image's tables give it.
pub trait BlockStructure {
    /// Visits every function block and class instance of the program where it is declared, with
    /// its path, in declaration order.
    fn instances(&self, visit: &mut dyn FnMut(&str, Located) -> Walk);

    /// Whether the instance at `at` is of the function block or class `name` or of one derived
    /// from it, compared without case.
    fn is_a(&self, at: &Located, name: &str) -> bool;

    /// The member `name` of the value at `at`, compared without case.
    fn member(&self, at: &Located, name: &str) -> Option<Located>;
}

impl BlockStructure for Image<'_> {
    fn instances(&self, visit: &mut dyn FnMut(&str, Located) -> Walk) {
        // A table that does not read has no instances to visit.
        let _ = walk_instances(self, visit);
    }

    fn is_a(&self, at: &Located, name: &str) -> bool {
        type_is_a(self, at.type_index, name).unwrap_or(false)
    }

    fn member(&self, at: &Located, name: &str) -> Option<Located> {
        member_of(self, at, name).ok().flatten()
    }
}

/// Every `Comm.TcpClient`, `Comm.TcpServer` and `Comm.UdpSocket` of the program, or of a block
/// derived from one, at any depth, with its path and its kind, in declaration order and at most
/// 1,000.
pub(super) fn blocks_of<S: BlockStructure + ?Sized>(
    program: &S,
) -> Vec<(SmolStr, Located, BlockKind)> {
    let mut found = Vec::new();
    program.instances(&mut |path, at| {
        let kind = [
            (SERVER_BLOCK, BlockKind::TcpServer),
            (CLIENT_BLOCK, BlockKind::TcpClient),
            (UDP_BLOCK, BlockKind::UdpSocket),
        ]
        .into_iter()
        .find(|(name, _)| program.is_a(&at, name))
        .map(|(_, kind)| kind);
        let Some(kind) = kind else {
            return Walk::Descend;
        };
        found.push((SmolStr::new(path), at, kind));
        if found.len() >= MAX_BLOCKS {
            Walk::Stop
        } else {
            Walk::Skip
        }
    });
    found
}

/// The blocks of a program that use the device's sockets: the number of its blocks, how many of them
/// are `UdpSocket`s, and whether it has a `TcpServer`, which the load takes the program's sockets
/// from (specification 49 §10 item 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockCount {
    /// Every block, the servers' and the `UdpSocket`s' among them.
    pub blocks: usize,
    /// How many of them are `UdpSocket`s.
    pub udp: usize,
    /// Whether one of them is a `TcpServer`.
    pub serves: bool,
}

/// The blocks of the program whose image is `program`.
#[must_use]
pub fn block_count<S: BlockStructure + ?Sized>(program: &S) -> BlockCount {
    let found = blocks_of(program);
    BlockCount {
        blocks: found.len(),
        udp: found
            .iter()
            .filter(|(_, _, kind)| *kind == BlockKind::UdpSocket)
            .count(),
        serves: found
            .iter()
            .any(|(_, _, kind)| *kind == BlockKind::TcpServer),
    }
}

/// What the blocks read and write of the program at an access point.
pub trait BlockProgram: BlockStructure {
    /// The value at `at`.
    ///
    /// # Errors
    ///
    /// The error of a place that holds no value, an instance.
    fn read_at(&self, at: &Located) -> Result<Value, RuntimeError>;

    /// Writes `value` at `at`, converted to the place's type; the place keeps its value when the
    /// write is refused.
    ///
    /// # Errors
    ///
    /// The error of a value the place's type refuses.
    fn write_at(&mut self, at: &Located, value: &Value) -> Result<(), RuntimeError>;

    /// Copies the bytes at `offset` of area `area` (specification 44 §7.1) into `out`, as many as
    /// `out` holds. False outside the area, and nothing copied.
    fn read_bytes(&self, area: u8, offset: usize, out: &mut [u8]) -> bool;

    /// Writes `data` at `offset` of area `area`: the bytes a block received, into its buffer.
    /// False outside the area, and nothing written.
    fn write_bytes(&mut self, area: u8, offset: usize, data: &[u8]) -> bool;
}

impl BlockStructure for dyn CompiledVariables + '_ {
    fn instances(&self, visit: &mut dyn FnMut(&str, Located) -> Walk) {
        self.program_image().instances(visit);
    }

    fn is_a(&self, at: &Located, name: &str) -> bool {
        self.program_image().is_a(at, name)
    }

    fn member(&self, at: &Located, name: &str) -> Option<Located> {
        self.program_image().member(at, name)
    }
}

impl BlockProgram for dyn CompiledVariables + '_ {
    fn read_at(&self, at: &Located) -> Result<Value, RuntimeError> {
        self.read_located(at)
    }

    fn write_at(&mut self, at: &Located, value: &Value) -> Result<(), RuntimeError> {
        self.write_located(at, value)
    }

    fn read_bytes(&self, area: u8, offset: usize, out: &mut [u8]) -> bool {
        self.read_area_bytes(area, offset, out)
    }

    fn write_bytes(&mut self, area: u8, offset: usize, data: &[u8]) -> bool {
        self.write_area_bytes(area, offset, data)
    }
}
