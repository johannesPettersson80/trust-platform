//! A socket block's buffers (specification 49 §2 item 5): the arrays the program's calls pass as
//! `RxBuffer` and `TxBuffer`, whose references the block's in-out members keep, and the checks of
//! a dereference that a reference passes before the runtime reaches the bytes.

use trust_plc_abi::module::GENERATION;
use trust_plc_abi::{RefValue, AREA_GLOBALS, AREA_INSTANCES, AREA_MARKERS, AREA_RETAIN};

/// The bytes of an in-out member of type `ARRAY[*] OF BYTE`: the reference, then the lower and the
/// upper bound of its one dimension (specification 44 §7.3).
pub const IN_OUT_SIZE: usize = 32;

/// Where a buffer's elements lie: their area, the offset of the first and their number, one byte
/// an element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Buffer {
    /// The area's id (specification 44 §7.1).
    pub area: u8,
    /// The first element's offset in the area.
    pub offset: usize,
    /// The number of elements.
    pub len: usize,
}

/// Why a buffer is out of reach (§4 item 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutOfReach {
    /// The reference is `NULL`.
    Null,
    /// The reference names no variable.
    NotAVariable,
    /// The variable lies in an area whose variables keep no value between the scans.
    AreaKeepsNothing,
    /// The reference was taken by another installation of the program.
    OtherProgram,
    /// The reference's extent does not lie inside its area.
    OutsideArea,
}

impl OutOfReach {
    /// The words `NoBuffer`'s text gives after the buffer's name (§7).
    #[must_use]
    pub const fn why(self) -> &'static str {
        match self {
            Self::Null => "its reference is NULL",
            Self::NotAVariable => "its reference names no variable",
            Self::AreaKeepsNothing => "its variable keeps no value between the scans",
            Self::OtherProgram => "its reference was taken by another program",
            Self::OutsideArea => "its reference lies outside its area",
        }
    }
}

/// The buffer that `member`, the bytes of a block's in-out member, names once its reference passes
/// the checks of a dereference (§2 item 5): it is not `NULL`, it names a variable of this program's
/// generation, in `M`, `G`, `R` or `P`, whose variables keep their values between the scans, and
/// `inside` finds its extent inside that area.
///
/// # Errors
///
/// The check it fails.
pub fn buffer(
    member: &[u8; IN_OUT_SIZE],
    inside: impl FnOnce(&Buffer) -> bool,
) -> Result<Buffer, OutOfReach> {
    let reference = reference_of(member);
    if reference.kind == RefValue::NULL {
        return Err(OutOfReach::Null);
    }
    if reference.kind != RefValue::VARIABLE {
        return Err(OutOfReach::NotAVariable);
    }
    if reference.generation != GENERATION {
        return Err(OutOfReach::OtherProgram);
    }
    if !matches!(
        reference.area,
        AREA_MARKERS | AREA_GLOBALS | AREA_RETAIN | AREA_INSTANCES
    ) {
        return Err(OutOfReach::AreaKeepsNothing);
    }
    let found = Buffer {
        area: reference.area,
        offset: usize::try_from(reference.offset).map_err(|_| OutOfReach::OutsideArea)?,
        len: usize::try_from(reference.extent).map_err(|_| OutOfReach::OutsideArea)?,
    };
    if found.offset.checked_add(found.len).is_none() || !inside(&found) {
        return Err(OutOfReach::OutsideArea);
    }
    Ok(found)
}

/// The reference at the start of `member`, laid out as `RefValue` is (specification 44 §7.3).
fn reference_of(member: &[u8; IN_OUT_SIZE]) -> RefValue {
    let word = |at: usize| {
        u32::from_le_bytes([member[at], member[at + 1], member[at + 2], member[at + 3]])
    };
    RefValue {
        area: member[0],
        kind: member[1],
        char_index: u16::from_le_bytes([member[2], member[3]]),
        offset: word(4),
        extent: word(8),
        generation: word(12),
    }
}

#[cfg(test)]
mod tests;
