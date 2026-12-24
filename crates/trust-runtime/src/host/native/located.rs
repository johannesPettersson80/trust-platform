//! Located variables in the process images (specification 10 §2.5; IEC §6.5.5): each part of a
//! variable that a declaration puts at an address ([`super::addresses`]) spread into its leaves, an
//! array's and a structure's each at its own place on the wire: a `BOOL` a bit, the 8- to 64-bit
//! elementary types a byte, a word, a double word or a long word, a `TIME` a double word of unsigned
//! whole milliseconds, consecutively, or at the relative addresses of a relatively located structure,
//! whose extent is its greatest leaf end rounded to bytes and an array's stride.

use smol_str::SmolStr;
use trust_runtime_core::io_address::{IoAddress, IoSize};
use trust_runtime_core::native::image::{BIND_RAW, BIND_TIME_MILLIS};

use super::addresses::Located;
use super::model::Binding;
use super::types::{Elem, Kind, Ty, Types};
use super::NativeError;

/// The bindings of `declared`, each spread into the leaves of its type.
///
/// # Errors
///
/// [`NativeError`] for a type that a process image does not hold, and for a leaf too far from its
/// address or in its variable.
pub(super) fn bindings(
    types: &Types<'_>,
    declared: &[Located],
) -> Result<Vec<Binding>, NativeError> {
    let mut bindings = Vec::new();
    for Located { part, address } in declared {
        let name = &part.name;
        let mut leaves = Vec::new();
        walk(types, part.ty, 0, part.offset, &mut leaves, name)?;
        // A hierarchical address (`%IX1.2.3`, IEC §6.5.5.2) binds one elementary variable, whose
        // value lies in a slot of the kernel's hierarchical image, not in a flat image
        // (specification 44 §5.6).
        if address.path.len() > 1 {
            let [leaf] = leaves.as_slice() else {
                return Err(NativeError::unsupported(format!(
                    "the located variable {name} at a hierarchical address, which is no elementary \
                     value"
                )));
            };
            bindings.push(Binding {
                part: part.clone(),
                leaf_path: leaf.name.clone(),
                address: address.clone(),
                leaf: leaf.offset,
                codec: leaf.codec,
                initial: false,
            });
            continue;
        }
        for leaf in leaves {
            let bits = u64::from(address.byte) * 8 + u64::from(address.bit) + leaf.wire_bit;
            let byte = u32::try_from(bits / 8).map_err(|_| too_far(name))?;
            let leaf_address = IoAddress {
                area: address.area,
                size: leaf.size,
                byte,
                bit: u8::try_from(bits % 8).unwrap_or(0),
                path: vec![byte],
                wildcard: false,
            };
            if leaf.offset >= 1 << 24 {
                return Err(NativeError::unsupported(format!(
                    "the located variable {name}, a leaf of which lies 16 MiB into {}",
                    part.symbol.join(".")
                )));
            }
            bindings.push(Binding {
                part: part.clone(),
                leaf_path: leaf.name,
                address: leaf_address,
                leaf: leaf.offset,
                codec: leaf.codec,
                initial: false,
            });
        }
    }
    Ok(bindings)
}

/// One leaf on the wire: its bit from the binding's address, its size and codec, and its offset
/// within the variable.
struct Leaf {
    name: SmolStr,
    wire_bit: u64,
    size: IoSize,
    codec: u32,
    offset: u32,
}

/// Adds the leaves of a value of type `ty` that lies at `offset` in the variable and starts at
/// `bit` on the wire to `leaves`, and returns the bit after its last leaf.
fn walk(
    types: &Types<'_>,
    ty: Ty,
    bit: u64,
    offset: u32,
    leaves: &mut Vec<Leaf>,
    path: &str,
) -> Result<u64, NativeError> {
    let refused =
        |what: &str| NativeError::unsupported(format!("the located variable {path} of {what}"));
    let info = types.info(ty);
    let elem = match &info.kind {
        Kind::Elem(elem) | Kind::Enum { base: elem, .. } | Kind::Subrange { base: elem, .. } => {
            *elem
        }
        Kind::Array { elem, dims } => {
            let count: u64 = dims
                .iter()
                .map(|(lower, upper)| u64::try_from(upper - lower + 1).unwrap_or(0))
                .product();
            let elem_size = types.info(*elem).size;
            // The stride is the first element's extent: its bits, or its bytes for a structure.
            let mut stride = 0;
            for index in 0..count {
                let start = bit + index * stride;
                let element_offset = u32::try_from(u64::from(elem_size) * index)
                    .ok()
                    .and_then(|element| offset.checked_add(element))
                    .ok_or_else(|| too_far(path))?;
                let position = usize::try_from(index).map_err(|_| too_far(path))?;
                let element = format!("{path}{}", super::init::subscripts(dims, position));
                let end = walk(types, *elem, start, element_offset, leaves, &element)?;
                if index == 0 {
                    stride = if matches!(types.info(*elem).kind, Kind::Struct { .. }) {
                        (end - start).div_ceil(8) * 8
                    } else {
                        end - start
                    };
                }
            }
            return Ok(bit + count * stride);
        }
        Kind::Struct { members } => {
            // A structure starts at a whole byte; its members follow one another, or lie at their
            // relative addresses.
            let start = bit.div_ceil(8) * 8;
            let relative = types.relative.get(&ty);
            let mut end = start;
            let mut at = start;
            for (index, member) in members.iter().enumerate() {
                let member_bit = match relative.and_then(|bits| bits.get(index).copied().flatten())
                {
                    Some(relative) => start + relative,
                    None => at,
                };
                let member_end = walk(
                    types,
                    member.ty,
                    member_bit,
                    offset.saturating_add(member.offset),
                    leaves,
                    &format!("{path}.{}", member.name),
                )?;
                at = member_end;
                end = end.max(member_end);
            }
            // A packed structure's wire extent is its size by its pack mode (specification 10).
            if let Some((size, _)) = types.packed.get(&ty) {
                end = end.max(start + u64::from(*size) * 8);
            }
            return Ok(end.div_ceil(8) * 8);
        }
        // A `STRUCT OVERLAP` lies on the wire as its backing, byte for byte (specification 02
        // §3.6).
        Kind::Overlap { .. } => {
            let start = bit.div_ceil(8) * 8;
            for index in 0..info.size {
                leaves.push(Leaf {
                    name: format!("{path}[%B{index}]").into(),
                    wire_bit: start + u64::from(index) * 8,
                    size: IoSize::Byte,
                    codec: BIND_RAW,
                    offset: offset.checked_add(index).ok_or_else(|| too_far(path))?,
                });
            }
            return Ok(start + u64::from(info.size) * 8);
        }
        Kind::Str(_) => return Err(refused("a STRING")),
        _ => return Err(refused("a type a process image does not hold")),
    };
    let (size, bits, codec) = match elem {
        Elem::Bool => (IoSize::Bit, 1, BIND_RAW),
        Elem::SInt | Elem::USInt | Elem::Byte | Elem::Char => (IoSize::Byte, 8, BIND_RAW),
        Elem::Int | Elem::UInt | Elem::Word | Elem::WChar => (IoSize::Word, 16, BIND_RAW),
        Elem::DInt | Elem::UDInt | Elem::DWord | Elem::Real => (IoSize::DWord, 32, BIND_RAW),
        Elem::Time => (IoSize::DWord, 32, BIND_TIME_MILLIS),
        Elem::LInt
        | Elem::ULInt
        | Elem::LWord
        | Elem::LReal
        | Elem::LTime
        | Elem::LDate
        | Elem::LTod
        | Elem::Ldt => (IoSize::LWord, 64, BIND_RAW),
        // IEC 61131-3 Table 10 gives these types no width, so no image holds them; their long
        // forms are 64 bits of nanoseconds (specification 10 §1.2).
        Elem::Date | Elem::Tod | Elem::Dt => {
            let (name, long) = match elem {
                Elem::Date => ("DATE", "LDATE"),
                Elem::Tod => ("TOD", "LTOD"),
                _ => ("DT", "LDT"),
            };
            return Err(NativeError::Compile(format!(
                "the located variable {path}: {name} has no fixed direct-address width; declare it \
                 {long}"
            )));
        }
    };
    // Every leaf but a bit starts at a whole byte.
    let start = if bits == 1 { bit } else { bit.div_ceil(8) * 8 };
    leaves.push(Leaf {
        name: path.into(),
        wire_bit: start,
        size,
        codec,
        offset,
    });
    Ok(start + bits)
}

/// The error of a located variable whose leaves lie beyond what an image can address.
fn too_far(path: &str) -> NativeError {
    NativeError::unsupported(format!(
        "the located variable {path}, which reaches past 4 GiB"
    ))
}
