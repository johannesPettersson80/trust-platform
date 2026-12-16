//! What the runtime wrote into the program's blocks, for a cycle trace (specification 49 §11, and
//! specification 50 §10 for the EtherNet/IP driver): each output whose value it changed, and the
//! bytes it wrote into a block's buffer, by the variable that the buffer names.

use smol_str::SmolStr;
use trust_runtime_core::native::memory::type_name;
use trust_runtime_core::native::reflect::byte_array_at;
use trust_runtime_core::sockets::buffer::Buffer;

use super::super::program_access::ProgramRead;

/// A write of the runtime into the program that a cycle trace keeps as a change from a link, of
/// the cycle it precedes (specification 49 §11).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::runtime) enum Written {
    /// An output whose value the runtime changed, by its path: a change of kind 1, a variable's
    /// write.
    Output(SmolStr),
    /// The bytes the runtime wrote into a buffer from its first element: a change of kind 8, a
    /// write of part of the variable that the buffer names, at the offset 0.
    Bytes {
        /// The variable's path.
        path: SmolStr,
        /// Its type's name.
        type_name: SmolStr,
        /// The bytes written.
        bytes: Vec<u8>,
    },
}

/// The variable that `buffer` names, by its path and its type's name: the array of bytes that
/// starts at the buffer's place and holds its extent. `None` for a place that no such array holds.
pub(in crate::runtime) fn buffer_variable<P: ProgramRead + ?Sized>(
    program: &P,
    buffer: Buffer,
) -> Option<(SmolStr, SmolStr)> {
    let image = program.program_image();
    let offset = u32::try_from(buffer.offset).ok()?;
    let extent = u32::try_from(buffer.len).ok()?;
    let (path, at) = byte_array_at(&image, buffer.area, offset, extent).ok()??;
    Some((SmolStr::new(path), type_name(&image, at.type_index)))
}
