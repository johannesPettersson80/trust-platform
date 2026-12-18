//! The kernel's walk of the program's instances (specification 44 NX-24), read in place for NX-34's
//! check that each family's instances are those that the walk finds. It is the walk of
//! today's engines (`reflect::walk_instances`): the program instances' own variables in the order of
//! their symbols, then the globals, each by area and then by offset; within a variable the members
//! of structures and instances in the order of the type table, depth first, and the elements of
//! arrays in row-major order, down to 32 nested levels. It allocates nothing (§10.2): the variables
//! it starts from are found by scans of the symbol table, and a path is compared with a text step by
//! step.

use super::{record, type_kind, Image, ImageError, SectionId, SymbolRecord, TypeRecord, NONE};
use super::{Table, SYMBOL_PROGRAM};
use crate::native::reflect::MAX_DEPTH;
use crate::native::values::Types;

/// A step of a path below its variable: a member, or the element at its place in an array.
#[derive(Clone, Copy)]
enum Step<'i> {
    Member(&'i str),
    Element { array: TypeRecord, position: u32 },
}

/// What the walk does past an instance that it visits.
pub(super) enum Next {
    /// Goes on into the instance's members.
    Descend,
    /// Leaves the instance's members unvisited.
    Skip,
}

/// A function block or class instance that the walk visits: its type as declared, its area and
/// offset, and its path.
pub(super) struct Visited<'s, 'i> {
    pub type_index: u32,
    pub area: u8,
    pub offset: u32,
    variable: &'i str,
    steps: &'s [Step<'i>],
}

impl Visited<'_, '_> {
    /// Whether `text` is this instance's path: its variable's name, then `.` and the member's name
    /// for each member, and `[i,j]` for each element, its indices in decimal (NX-24: `Main.Client`,
    /// `Main.Clients[2]`).
    pub(super) fn path_is(&self, types: &Types<'_>, text: &str) -> Result<bool, ImageError> {
        let Some(mut rest) = text.strip_prefix(self.variable) else {
            return Ok(false);
        };
        for step in self.steps {
            let after = match *step {
                Step::Member(name) => rest
                    .strip_prefix('.')
                    .and_then(|rest| rest.strip_prefix(name)),
                Step::Element { array, position } => past_element(types, &array, position, rest)?,
            };
            let Some(after) = after else {
                return Ok(false);
            };
            rest = after;
        }
        Ok(rest.is_empty())
    }
}

/// `text` past `[i,j]`, the indices of the element at row-major `position` of `array`; `None` when
/// `text` does not begin with them.
fn past_element<'t>(
    types: &Types<'_>,
    array: &TypeRecord,
    position: u32,
    text: &'t str,
) -> Result<Option<&'t str>, ImageError> {
    let unreadable = |_| ImageError::Table(SectionId::Types);
    let (_, dimensions) = types.array(array).map_err(unreadable)?;
    let Some(mut rest) = text.strip_prefix('[') else {
        return Ok(None);
    };
    let length = |(lower, upper): (i64, i64)| upper.abs_diff(lower).saturating_add(1);
    for (at, bounds) in dimensions.clone().enumerate() {
        if at > 0 {
            let Some(after) = rest.strip_prefix(',') else {
                return Ok(None);
            };
            rest = after;
        }
        // The last dimension moves fastest.
        let stride = dimensions
            .clone()
            .skip(at + 1)
            .fold(1u64, |stride, bounds| stride.saturating_mul(length(bounds)));
        let step = (u64::from(position) / stride) % length(bounds);
        let index = bounds.0.saturating_add_unsigned(step);
        let mut digits = [0; 20];
        let Some(after) = rest.strip_prefix(decimal(index, &mut digits)) else {
            return Ok(None);
        };
        rest = after;
    }
    Ok(rest.strip_prefix(']'))
}

/// `value` in decimal, written at the end of `digits`, as `{value}` writes it.
fn decimal(value: i64, digits: &mut [u8; 20]) -> &str {
    let mut at = digits.len();
    let mut rest = value.unsigned_abs();
    loop {
        at -= 1;
        digits[at] = b'0' + u8::try_from(rest % 10).unwrap_or(0);
        rest /= 10;
        if rest == 0 {
            break;
        }
    }
    if value < 0 {
        at -= 1;
        digits[at] = b'-';
    }
    core::str::from_utf8(&digits[at..]).unwrap_or_default()
}

impl<'a> Image<'a> {
    /// Walks the program's instances in NX-24's order and visits each function block and class
    /// instance, past which `visit` descends or not; its error ends the walk.
    pub(super) fn walk(
        &self,
        types: &Types<'a>,
        visit: &mut dyn FnMut(&Visited<'_, 'a>) -> Result<Next, ImageError>,
    ) -> Result<(), ImageError> {
        let symbols = self.table::<SymbolRecord>()?;
        let mut walker = Walker {
            types,
            steps: [Step::Member(""); MAX_DEPTH],
            visit,
        };
        let mut last = None;
        while let Some((key, symbol)) = next_variable(&symbols, last) {
            last = Some(key);
            let index = key.3;
            let name = self
                .string(symbol.display)
                .ok_or_else(|| record(SectionId::Symbols, index, "display name outside STRINGS"))?;
            if symbol.type_index == NONE {
                return Err(record(SectionId::Symbols, index, "variable without a type"));
            }
            walker.value(name, symbol.type_index, symbol.area, symbol.offset, 0)?;
        }
        Ok(())
    }
}

/// The variable that the walk starts from after the one at `last`: a program instance's own
/// variable or a global, in areas 1 to 6, the program instances' in the order of their symbols and
/// the globals after them, each by area and then by offset, and then by its own symbol.
fn next_variable(
    symbols: &Table<'_, SymbolRecord>,
    last: Option<(u32, u8, u32, u32)>,
) -> Option<((u32, u8, u32, u32), SymbolRecord)> {
    let starts = |symbol: &SymbolRecord| {
        (1..=6).contains(&symbol.area)
            && symbol.flags & SYMBOL_PROGRAM == 0
            && (symbol.parent == NONE
                || symbols.get(symbol.parent).is_some_and(|parent| {
                    parent.flags & SYMBOL_PROGRAM != 0 && parent.parent == NONE
                }))
    };
    (0u32..)
        .zip(symbols.iter())
        .filter(|(_, symbol)| starts(symbol))
        .map(|(index, symbol)| {
            let owner = if symbol.parent == NONE {
                u32::MAX
            } else {
                symbol.parent
            };
            ((owner, symbol.area, symbol.offset, index), symbol)
        })
        .filter(|(key, _)| last.is_none_or(|last| *key > last))
        .min_by_key(|(key, _)| *key)
}

/// The walk's state: the steps from the variable to the value at hand, one per level.
struct Walker<'w, 'i> {
    types: &'w Types<'i>,
    steps: [Step<'i>; MAX_DEPTH],
    visit: &'w mut dyn FnMut(&Visited<'_, 'i>) -> Result<Next, ImageError>,
}

impl<'i> Walker<'_, 'i> {
    /// The value of type `type_index` at `offset` of `area`, `level` steps below `variable`.
    fn value(
        &mut self,
        variable: &'i str,
        type_index: u32,
        area: u8,
        offset: u32,
        level: usize,
    ) -> Result<(), ImageError> {
        if level > MAX_DEPTH {
            return Ok(());
        }
        // Through as many aliases as the engines' walk reads (`reflect`'s `unaliased`).
        let (_, ty) = self
            .types
            .resolved_within(type_index, MAX_DEPTH)
            .ok_or_else(|| record(SectionId::Types, type_index, "type does not resolve"))?;
        match ty.kind {
            type_kind::FUNCTION_BLOCK | type_kind::CLASS => {
                let visited = Visited {
                    type_index,
                    area,
                    offset,
                    variable,
                    steps: &self.steps[..level],
                };
                if let Next::Descend = (self.visit)(&visited)? {
                    self.members(variable, type_index, &ty, area, offset, level)?;
                }
            }
            type_kind::STRUCT | type_kind::UNION | type_kind::PROGRAM => {
                self.members(variable, type_index, &ty, area, offset, level)?;
            }
            type_kind::ARRAY => self.elements(variable, type_index, &ty, area, offset, level)?,
            _ => {}
        }
        Ok(())
    }

    /// The members of `ty`, but the hidden ones (`__BASE`, `__CLASS`, an edge's trigger). At the
    /// deepest level it reads them without going below them, as the engines' walk reads them there.
    fn members(
        &mut self,
        variable: &'i str,
        type_index: u32,
        ty: &TypeRecord,
        area: u8,
        offset: u32,
        level: usize,
    ) -> Result<(), ImageError> {
        let unreadable = |_| record(SectionId::Types, type_index, "members do not read");
        for member in self.types.members(ty).map_err(unreadable)? {
            let name = self.types.string(member.name).map_err(unreadable)?;
            if name.starts_with("__") || level >= MAX_DEPTH {
                continue;
            }
            self.steps[level] = Step::Member(name);
            let at = offset.saturating_add(member.offset);
            self.value(variable, member.type_index, area, at, level + 1)?;
        }
        Ok(())
    }

    /// The elements of the array `ty` in row-major order, when they are instances, structures or
    /// arrays. Before it visits one it checks that they lie inside the array: each takes the bytes of
    /// its type, their number fits 32 bits, and times those bytes it is at most the array's bytes, so
    /// that the walk steps through no more elements than its array declares bytes for (specification
    /// 34 LOAD-04). At the deepest level it reads and checks them without visiting them, as the
    /// engines' walk reads them there.
    fn elements(
        &mut self,
        variable: &'i str,
        type_index: u32,
        ty: &TypeRecord,
        area: u8,
        offset: u32,
        level: usize,
    ) -> Result<(), ImageError> {
        let fail = |reason| record(SectionId::Types, type_index, reason);
        let (element, mut dimensions) = self
            .types
            .array(ty)
            .map_err(|_| fail("detail does not read"))?;
        let (_, of) = self
            .types
            .resolved_within(element, MAX_DEPTH)
            .ok_or_else(|| fail("type does not resolve"))?;
        let holds_instances = matches!(
            of.kind,
            type_kind::FUNCTION_BLOCK
                | type_kind::CLASS
                | type_kind::STRUCT
                | type_kind::UNION
                | type_kind::ARRAY
        );
        if !holds_instances || dimensions.clone().any(|(lower, upper)| lower > upper) {
            return Ok(());
        }
        let stride = self
            .types
            .get(element)
            .map_err(|_| fail("element outside TYPES"))?
            .size;
        if stride != of.size {
            return Err(fail("element's bytes not its type's"));
        }
        let count = dimensions
            .try_fold(1u32, |count, (lower, upper)| {
                let length = u32::try_from(upper.abs_diff(lower)).ok()?.checked_add(1)?;
                count.checked_mul(length)
            })
            .ok_or_else(|| fail("array of more than 0xFFFF_FFFF elements"))?;
        if u64::from(count) * u64::from(stride) > u64::from(ty.size) {
            return Err(fail("elements past the array's bytes"));
        }
        if level >= MAX_DEPTH {
            return Ok(());
        }
        for position in 0..count {
            self.steps[level] = Step::Element {
                array: *ty,
                position,
            };
            // Inside the array's bytes, which a `u32` counts: no overflow.
            let at = offset.saturating_add(position * stride);
            self.value(variable, element, area, at, level + 1)?;
        }
        Ok(())
    }
}
