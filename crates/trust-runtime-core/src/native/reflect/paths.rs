//! The paths of a compiled program's places (specification 44 §5.7, §5.8): the variable, member or
//! element at a place, named as the debugger names it, and the array of bytes that an
//! `ARRAY[*] OF BYTE` reference names (specification 49 §11).

use alloc::string::String;
use alloc::vec::Vec;

use super::{indices_text, kind, unaliased, ArrayShape, Located, MAX_DEPTH};
use crate::error::RuntimeError;
use crate::native::image::{Image, SymbolRecord, NONE};
use crate::native::memory::Place;
use crate::native::values::{damaged, Types};

/// The path of the variable, member or element at `at`, which
/// [`resolve_path`](super::resolve_path) resolves back to `at`: the display name of the symbol
/// whose variable holds it, then the names of the members and the indices of the elements down to
/// it (specification 44 §5.7, §5.8). `None` for a place that no symbol's variable holds, a frame
/// variable's among them, which lies in a held scan's frame and has no path (§13.2).
///
/// # Errors
///
/// [`RuntimeError::InvalidBundle`] for tables that do not read.
pub fn path_of(image: &Image<'_>, at: &Located) -> Result<Option<String>, RuntimeError> {
    let types = Types::of(image)?;
    let same = |node: &Located| same_type(&types, node.type_index, at.type_index);
    Ok(first_at(image, &types, at.place, &same)?.map(|(path, _)| path))
}

/// The array of `BYTE` elements that starts at `offset` of area `area` and holds `extent` bytes,
/// with its path as [`path_of`] names a place: the variable that an `ARRAY[*] OF BYTE` reference to
/// that place and extent names, a socket block's buffer (specification 49 §11). `None` when no
/// such array lies there.
///
/// # Errors
///
/// [`RuntimeError::InvalidBundle`] for tables that do not read.
pub fn byte_array_at(
    image: &Image<'_>,
    area: u8,
    offset: u32,
    extent: u32,
) -> Result<Option<(String, Located)>, RuntimeError> {
    let types = Types::of(image)?;
    let bytes = |node: &Located| -> Result<bool, RuntimeError> {
        let (_, record) = unaliased(&types, node.type_index)?;
        if record.kind != kind::ARRAY || record.size != extent {
            return Ok(false);
        }
        let (element, _) = types.array(&record)?;
        Ok(unaliased(&types, element)?.1.kind == kind::BYTE)
    };
    first_at(image, &types, Place::Area { area, offset }, &bytes)
}

/// The first variable, member or element at `place` that `wanted` takes, with its path, searched
/// from the symbols whose variables hold the place, the innermost first: a member's own symbol
/// before its instance's and its program's.
fn first_at(
    image: &Image<'_>,
    types: &Types<'_>,
    place: Place,
    wanted: &dyn Fn(&Located) -> Result<bool, RuntimeError>,
) -> Result<Option<(String, Located)>, RuntimeError> {
    let Place::Area { area, offset } = place else {
        return Ok(None);
    };
    if !(1..=6).contains(&area) {
        return Ok(None);
    }
    let symbols = image
        .table::<SymbolRecord>()
        .map_err(|_| damaged("symbol table"))?;
    let mut holders: Vec<SymbolRecord> = symbols
        .iter()
        .filter(|symbol| {
            symbol.area == area
                && symbol.type_index != NONE
                && offset >= symbol.offset
                && offset - symbol.offset < symbol.size.max(1)
        })
        .collect();
    holders.sort_by_key(|symbol| symbol.size);
    for symbol in holders {
        let Some(name) = image.string(symbol.display) else {
            continue;
        };
        let start = Located {
            place: Place::Area {
                area,
                offset: symbol.offset,
            },
            type_index: symbol.type_index,
        };
        if let Some(found) = descend(types, start, String::from(name), place, wanted, 0)? {
            return Ok(Some(found));
        }
    }
    Ok(None)
}

/// The path from `current`, named `path`, down to the first variable at `target` that `wanted`
/// takes, through the members and elements that hold the place, with where it lies; `None` when
/// none reaches it.
fn descend(
    types: &Types<'_>,
    current: Located,
    path: String,
    target: Place,
    wanted: &dyn Fn(&Located) -> Result<bool, RuntimeError>,
    depth: usize,
) -> Result<Option<(String, Located)>, RuntimeError> {
    if depth > MAX_DEPTH {
        return Ok(None);
    }
    if current.place == target && wanted(&current)? {
        return Ok(Some((path, current)));
    }
    let (Place::Area { offset: from, .. }, Place::Area { offset: to, .. }) =
        (current.place, target)
    else {
        return Ok(None);
    };
    let Some(within) = to.checked_sub(from) else {
        return Ok(None);
    };
    let (_, record) = unaliased(types, current.type_index)?;
    match record.kind {
        kind::STRUCT | kind::UNION | kind::FUNCTION_BLOCK | kind::CLASS | kind::PROGRAM => {
            for detail in types.members(&record)? {
                let name = types.string(detail.name)?;
                let width = types.get(detail.type_index)?.size;
                if name.starts_with("__")
                    || within < detail.offset
                    || within - detail.offset >= width.max(1)
                {
                    continue;
                }
                let member = Located {
                    place: current.place.at(detail.offset),
                    type_index: detail.type_index,
                };
                let mut named = path.clone();
                named.push('.');
                named.push_str(name);
                if let Some(found) = descend(types, member, named, target, wanted, depth + 1)? {
                    return Ok(Some(found));
                }
            }
            Ok(None)
        }
        kind::ARRAY => {
            let (element, dimensions) = types.array(&record)?;
            let shape = ArrayShape {
                element,
                dimensions: dimensions.collect(),
                stride: types.get(element)?.size,
            };
            if shape.stride == 0 {
                return Ok(None);
            }
            let position =
                usize::try_from(within / shape.stride).map_err(|_| RuntimeError::Overflow)?;
            if position >= shape.count() {
                return Ok(None);
            }
            let item = Located {
                place: current.place.at(within / shape.stride * shape.stride),
                type_index: element,
            };
            let mut named = path;
            named.push('[');
            named.push_str(&indices_text(&shape.indices(position)));
            named.push(']');
            descend(types, item, named, target, wanted, depth + 1)
        }
        _ => Ok(None),
    }
}

/// Whether the types `left` and `right` are one type, through their aliases.
fn same_type(types: &Types<'_>, left: u32, right: u32) -> Result<bool, RuntimeError> {
    if left == right {
        return Ok(true);
    }
    Ok(unaliased(types, left)?.0 == unaliased(types, right)?.0)
}
