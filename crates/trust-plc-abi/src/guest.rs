//! The process-image copy a WebAssembly guest runs each cycle (specification 44 §5.6.1).
//!
//! The host and the compiled module exchange one storage slice: the process image and the typed
//! places lie in it at absolute zero-based offsets. [`sample`] copies the input and marker bindings
//! into the typed places before the tasks run; [`publish`] copies the output and marker bindings
//! back after them. A [`Binding`] names both offsets, so a module needs no second table.

use crate::{FaultCode, AREA_INPUTS, AREA_MARKERS, AREA_OUTPUTS};

/// One variable bound to a byte or bit of the process image (specification 44 §5.6, §5.6.1).
///
/// `byte` and `variable` are absolute offsets into the slice; `image` is [`AREA_INPUTS`],
/// [`AREA_OUTPUTS`] or [`AREA_MARKERS`] and gives the direction. The three process
/// images precede the globals, retained variables and instances.
#[derive(Clone, Copy, Debug)]
pub struct Binding {
    /// The image the binding belongs to: `AREA_INPUTS`, `AREA_OUTPUTS` or `AREA_MARKERS`.
    pub image: u8,
    /// The absolute offset of the image byte or bit.
    pub byte: u32,
    /// The absolute offset of the variable's bytes.
    pub variable: u32,
    /// Zero for a packed bit, else 1, 2, 4 or 8 bytes.
    pub width: u8,
    /// The bit of a packed bit, 0 to 7; zero for every other width.
    pub bit: u8,
    /// Whether the binding is the `TIME` codec: four milliseconds in, eight nanoseconds out.
    pub millis: bool,
}

/// The shape of one copy.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// One bit of an image byte, and the variable's 0 or 1 byte.
    Bit,
    /// The binding's 1, 2, 4 or 8 little-endian bytes.
    Raw,
    /// Four unsigned milliseconds bytes and eight signed nanoseconds bytes.
    Millis,
}

/// A binding that passed every check, with the ranges it copies between.
#[derive(Clone, Copy)]
struct Plan {
    source: usize,
    source_end: usize,
    destination: usize,
    destination_end: usize,
    kind: Kind,
    bit: u8,
    sampling: bool,
}

/// The checked `start..end` of `length` bytes at `offset`, or `ModuleInternal` when it leaves
/// `len`.
fn span(offset: u32, length: usize, len: usize) -> Result<(usize, usize), FaultCode> {
    let start = usize::try_from(offset).map_err(|_| FaultCode::ModuleInternal)?;
    let end = start.checked_add(length).ok_or(FaultCode::ModuleInternal)?;
    if end > len {
        return Err(FaultCode::ModuleInternal);
    }
    Ok((start, end))
}

/// The whole milliseconds in the eight signed nanoseconds bytes, truncated towards zero; `Overflow`
/// for a negative duration or a result above `u32::MAX`.
fn millis_of(bytes: &[u8]) -> Result<u32, FaultCode> {
    let nanos: [u8; 8] = bytes.try_into().map_err(|_| FaultCode::ModuleInternal)?;
    let nanos = u64::try_from(i64::from_le_bytes(nanos)).map_err(|_| FaultCode::Overflow)?;
    u32::try_from(nanos / 1_000_000).map_err(|_| FaultCode::Overflow)
}

/// Checks the whole binding before any byte moves: direction, width, bit, range, overlap and, for
/// a published duration, its overflow.
fn plan(binding: Binding, sampling: bool, data: &[u8]) -> Result<Plan, FaultCode> {
    let direction = if sampling {
        binding.image == AREA_INPUTS || binding.image == AREA_MARKERS
    } else {
        binding.image == AREA_OUTPUTS || binding.image == AREA_MARKERS
    };
    if !direction || (binding.millis && binding.width != 4) {
        return Err(FaultCode::ModuleInternal);
    }
    let (kind, image_len, variable_len) = if binding.width == 0 {
        if binding.bit > 7 {
            return Err(FaultCode::ModuleInternal);
        }
        (Kind::Bit, 1, 1)
    } else {
        if binding.bit != 0 || !matches!(binding.width, 1 | 2 | 4 | 8) {
            return Err(FaultCode::ModuleInternal);
        }
        let width = usize::from(binding.width);
        if binding.millis {
            (Kind::Millis, 4, 8)
        } else {
            (Kind::Raw, width, width)
        }
    };
    let (source_offset, source_len, destination_offset, destination_len) = if sampling {
        (binding.byte, image_len, binding.variable, variable_len)
    } else {
        (binding.variable, variable_len, binding.byte, image_len)
    };
    let (source, source_end) = span(source_offset, source_len, data.len())?;
    let (destination, destination_end) = span(destination_offset, destination_len, data.len())?;
    if kind == Kind::Millis && !sampling {
        millis_of(&data[source..source_end])?;
    }
    Ok(Plan {
        source,
        source_end,
        destination,
        destination_end,
        kind,
        bit: binding.bit,
        sampling,
    })
}

/// Copies one checked plan. The caller validated every plan first, so this cannot fail.
fn apply(data: &mut [u8], plan: Plan) {
    let (source, source_end) = (plan.source, plan.source_end);
    let (destination, destination_end) = (plan.destination, plan.destination_end);
    match plan.kind {
        Kind::Bit => {
            if plan.sampling {
                data[destination] = (data[source] >> plan.bit) & 1;
            } else {
                let mask = 1u8 << plan.bit;
                if data[source] == 0 {
                    data[destination] &= !mask;
                } else {
                    data[destination] |= mask;
                }
            }
        }
        Kind::Raw => data.copy_within(source..source_end, destination),
        Kind::Millis => {
            if plan.sampling {
                let mut millis = [0u8; 4];
                millis.copy_from_slice(&data[source..source_end]);
                let nanos = i64::from(u32::from_le_bytes(millis)) * 1_000_000;
                data[destination..destination_end].copy_from_slice(&nanos.to_le_bytes());
            } else if let Ok(millis) = millis_of(&data[source..source_end]) {
                data[destination..destination_end].copy_from_slice(&millis.to_le_bytes());
            }
        }
    }
}

/// Copies every binding in order, after checking all of them.
fn copy(data: &mut [u8], bindings: &[Binding], sampling: bool) -> Result<(), FaultCode> {
    // Nothing written in the second pass can change an already checked source, including
    // the sign or range of a duration. Multiple packed bits can still share an image byte.
    let mut image_end = 0;
    let mut typed_start = data.len();
    for binding in bindings {
        let checked = plan(*binding, sampling, data)?;
        let (end, start) = if sampling {
            (checked.source_end, checked.destination)
        } else {
            (checked.destination_end, checked.source)
        };
        image_end = image_end.max(end);
        typed_start = typed_start.min(start);
        if image_end > typed_start {
            return Err(FaultCode::ModuleInternal);
        }
    }
    for binding in bindings {
        let operation = plan(*binding, sampling, data)?;
        apply(data, operation);
    }
    Ok(())
}

/// Copies the input and marker bindings into their variables, in binding order, before the tasks
/// run (specification 44 §5.6.1). An output binding is refused.
///
/// All bindings are checked before any byte moves, so a failed call leaves every destination
/// unchanged.
///
/// # Errors
///
/// [`FaultCode::ModuleInternal`] for a malformed binding: an input or output used in the wrong
/// direction, a width other than 0, 1, 2, 4 or 8, a bit outside 0 to 7, a bit set on a scalar, a
/// `TIME` binding of another width, a byte range outside `data`, or a source and destination that
/// overlap or violate the storage order.
pub fn sample(data: &mut [u8], bindings: &[Binding]) -> Result<(), FaultCode> {
    copy(data, bindings, true)
}

/// Copies the variables of the output and marker bindings back into the image, in binding order,
/// after the tasks run (specification 44 §5.6.1). An input binding is refused.
///
/// All bindings are checked before any byte moves, so a failed call leaves every destination
/// unchanged.
///
/// # Errors
///
/// [`FaultCode::ModuleInternal`] for a malformed binding as [`sample`] documents;
/// [`FaultCode::Overflow`] for a `TIME` value that is negative or whose whole milliseconds exceed
/// `u32::MAX`.
pub fn publish(data: &mut [u8], bindings: &[Binding]) -> Result<(), FaultCode> {
    copy(data, bindings, false)
}

#[cfg(test)]
mod tests;
