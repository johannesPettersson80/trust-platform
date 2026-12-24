//! The paths of a compiled program's places (specification 44 §5.7, §5.8): the variable, member or
//! element at a place, named as the debugger names it, and the array of bytes that an
//! `ARRAY[*] OF BYTE` reference names (specification 49 §11).

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::fmt::{self, Write};

use super::{element_count, kind, unaliased, Located, MAX_DEPTH};
use crate::error::RuntimeError;
use crate::native::image::{Image, SymbolRecord, NONE};
use crate::native::memory::{write_type_name, Place};
use crate::native::steps::is_step;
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
    let mut path = String::new();
    let found = first_at(image, &types, at.place, &same, &mut path)?;
    Ok(found.map(|_| path))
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
    let mut path = String::new();
    let found = write_byte_array_path(image, area, offset, extent, &mut path)?;
    Ok(found.map(|at| (path, at)))
}

/// The array that [`byte_array_at`] finds, its path written into `path` in place of what stood
/// there. A `path` with room for the longest one ([`longest_names`]) makes it allocate nothing.
///
/// # Errors
///
/// As [`byte_array_at`].
pub(crate) fn write_byte_array_path(
    image: &Image<'_>,
    area: u8,
    offset: u32,
    extent: u32,
    path: &mut String,
) -> Result<Option<Located>, RuntimeError> {
    let types = Types::of(image)?;
    let bytes = |node: &Located| -> Result<bool, RuntimeError> {
        let (_, record) = unaliased(&types, node.type_index)?;
        if record.kind != kind::ARRAY || record.size != extent {
            return Ok(false);
        }
        let (element, _) = types.array(&record)?;
        Ok(unaliased(&types, element)?.1.kind == kind::BYTE)
    };
    first_at(image, &types, Place::Area { area, offset }, &bytes, path)
}

/// The first variable, member or element at `place` that `wanted` takes, its path written into
/// `path`, searched from the symbols whose variables hold the place, the innermost first: a member's
/// own symbol before its instance's and its program's.
fn first_at(
    image: &Image<'_>,
    types: &Types<'_>,
    place: Place,
    wanted: &dyn Fn(&Located) -> Result<bool, RuntimeError>,
    path: &mut String,
) -> Result<Option<Located>, RuntimeError> {
    let Place::Area { area, offset } = place else {
        return Ok(None);
    };
    if !(1..=6).contains(&area) {
        return Ok(None);
    }
    let symbols = image
        .table::<SymbolRecord>()
        .map_err(|_| damaged("symbol table"))?;
    // A list of the holders would allocate: each next one is looked up in the table.
    let next_holder = |searched: Option<(u32, usize)>| {
        symbols
            .iter()
            .enumerate()
            .filter(|(_, symbol)| {
                symbol.area == area
                    && symbol.type_index != NONE
                    && offset >= symbol.offset
                    && offset - symbol.offset < symbol.size.max(1)
            })
            .map(|(number, symbol)| ((symbol.size, number), symbol))
            .filter(|&(order, _)| Some(order) > searched)
            .min_by_key(|&(order, _)| order)
    };
    let mut searched = None;
    while let Some((order, symbol)) = next_holder(searched) {
        searched = Some(order);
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
        path.clear();
        path.push_str(name);
        if let Some(found) = descend(types, start, path, place, wanted, 0)? {
            return Ok(Some(found));
        }
    }
    Ok(None)
}

/// The first variable at `target` that `wanted` takes, from `current`, named `path`, down through
/// the members and elements that hold the place: `path` is then its path. `None` when none reaches
/// it, with `path` left longer.
fn descend(
    types: &Types<'_>,
    current: Located,
    path: &mut String,
    target: Place,
    wanted: &dyn Fn(&Located) -> Result<bool, RuntimeError>,
    depth: usize,
) -> Result<Option<Located>, RuntimeError> {
    if depth > MAX_DEPTH {
        return Ok(None);
    }
    if current.place == target && wanted(&current)? {
        return Ok(Some(current));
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
            let own = path.len();
            for detail in types.members(&record)? {
                let name = types.string(detail.name)?;
                let width = types.get(detail.type_index)?.size;
                if !is_step(name)
                    || within < detail.offset
                    || within - detail.offset >= width.max(1)
                {
                    continue;
                }
                let member = Located {
                    place: current.place.at(detail.offset),
                    type_index: detail.type_index,
                };
                path.truncate(own);
                path.push('.');
                path.push_str(name);
                if let Some(found) = descend(types, member, path, target, wanted, depth + 1)? {
                    return Ok(Some(found));
                }
            }
            Ok(None)
        }
        kind::ARRAY => {
            let (element, dimensions) = types.array(&record)?;
            let stride = types.get(element)?.size;
            if stride == 0 {
                return Ok(None);
            }
            let position = usize::try_from(within / stride).map_err(|_| RuntimeError::Overflow)?;
            let count = element_count(dimensions.clone());
            if position >= count {
                return Ok(None);
            }
            let item = Located {
                place: current.place.at(within / stride * stride),
                type_index: element,
            };
            // A text in memory takes every write.
            let _ = write_indices(path, dimensions, count, position);
            descend(types, item, path, target, wanted, depth + 1)
        }
        _ => Ok(None),
    }
}

/// Appends the indices of the element at `position` of the `count` elements of an array, such as
/// `[1,2]`: the last dimension moves fastest.
fn write_indices(
    path: &mut String,
    dimensions: impl Iterator<Item = (i64, i64)>,
    count: usize,
    position: usize,
) -> fmt::Result {
    // The elements between two indices of the dimension, one after the last.
    let (mut between, mut rest) = (count, position);
    let mut before = '[';
    for (lower, upper) in dimensions {
        between /= element_count([(lower, upper)].into_iter());
        let index = i64::try_from(rest / between).unwrap_or(0);
        rest %= between;
        write!(path, "{before}{}", lower.saturating_add(index))?;
        before = ',';
    }
    path.write_char(']')
}

/// The bytes that the longest path of the program of `image` takes, as [`path_of`] gives one or as a
/// member of an instance has one (specification 44 NX-24), and its longest type name, as
/// [`type_name`](crate::native::memory::type_name) gives one.
///
/// # Errors
///
/// [`RuntimeError::InvalidBundle`] for tables that do not read.
pub(crate) fn longest_names(image: &Image<'_>) -> Result<(usize, usize), RuntimeError> {
    let types = Types::of(image)?;
    let symbols = image
        .table::<SymbolRecord>()
        .map_err(|_| damaged("symbol table"))?;
    let below = longest_below(&types)?;
    let mut path = 0;
    for symbol in symbols.iter().filter(|symbol| symbol.type_index != NONE) {
        let own = image.string(symbol.display).map_or(0, str::len);
        let (index, _) = unaliased(&types, symbol.type_index)?;
        path = path.max(own + below[index as usize]);
    }
    let type_name = |index| written(|to| write_type_name(image, index, to));
    Ok((path, (0..types.len()).map(type_name).max().unwrap_or(0)))
}

/// For each type, the bytes that the longest path of a member or an element of a variable of that type
/// adds to the variable's own: 0 for a type without any. The deepest path has [`MAX_DEPTH`] steps to an
/// instance and one to its member (specification 44 NX-24).
fn longest_below(types: &Types<'_>) -> Result<Vec<usize>, RuntimeError> {
    let mut longest = vec![0; types.len() as usize];
    // Each round adds the paths of one step more, whatever the types' order in the table. The bound ends
    // it for a type that holds itself, which has longer ones in every round.
    for _ in 0..=MAX_DEPTH {
        let one_step_more = (0..types.len()).map(|index| step_below(types, index, &longest));
        let one_step_more = one_step_more.collect::<Result<Vec<_>, _>>()?;
        if one_step_more == longest {
            break;
        }
        longest = one_step_more;
    }
    Ok(longest)
}

/// The bytes that one step from a variable of type `index`, and from there the longest path that
/// `below` has for the member's or element's type, add to the variable's own path.
fn step_below(types: &Types<'_>, index: u32, below: &[usize]) -> Result<usize, RuntimeError> {
    let record = types.get(index)?;
    let of_type = |index| unaliased(types, index).map(|(index, _)| below[index as usize]);
    let mut longest = 0;
    match record.kind {
        kind::STRUCT | kind::UNION | kind::FUNCTION_BLOCK | kind::CLASS | kind::PROGRAM => {
            for detail in types.members(&record)? {
                let name = 1 + types.string(detail.name)?.len();
                longest = longest.max(name + of_type(detail.type_index)?);
            }
        }
        kind::ARRAY => {
            let (element, dimensions) = types.array(&record)?;
            // No index between two bounds takes more digits than both.
            let digits = |index: i64| written(|to| write!(to, "{index}"));
            let indices = dimensions.map(|(lower, upper)| 1 + digits(lower).max(digits(upper)));
            longest = 1 + indices.sum::<usize>() + of_type(element)?;
        }
        _ => {}
    }
    Ok(longest)
}

/// The bytes that `write` writes.
fn written(write: impl FnOnce(&mut dyn fmt::Write) -> fmt::Result) -> usize {
    struct Count(usize);
    impl fmt::Write for Count {
        fn write_str(&mut self, text: &str) -> fmt::Result {
            self.0 += text.len();
            Ok(())
        }
    }
    let mut count = Count(0);
    // A counter takes every write.
    let _ = write(&mut count);
    count.0
}

/// Whether the types `left` and `right` are one type, through their aliases.
fn same_type(types: &Types<'_>, left: u32, right: u32) -> Result<bool, RuntimeError> {
    if left == right {
        return Ok(true);
    }
    Ok(unaliased(types, left)?.0 == unaliased(types, right)?.0)
}
