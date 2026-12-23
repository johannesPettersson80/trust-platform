//! Where the instances of the block families lie (specification 44 NX-24 and NX-34): an instance's
//! path, followed from the variable that holds it, and the order of a family's instances. It reads
//! the types on the path and no value of the program, and allocates nothing (§10.2).

use super::families::InstanceRecord;
use super::{
    type_kind, Image, MemberDetail, SymbolRecord, TypeRecord, MEMBER_ALIAS, MEMBER_BYTES, NONE,
    SYMBOL_PROGRAM,
};
use crate::native::steps::{is_step, split_name};
use crate::native::values::Types;

/// The most steps from a variable to an instance in it (NX-24).
const MAX_STEPS: usize = 32;

/// An instance's place, in NX-24's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Place {
    /// The symbol of the program instance whose variable holds it, or [`NONE`], which comes last, in
    /// a global.
    pub owner: u32,
    pub area: u32,
    pub offset: u32,
}

impl Place {
    /// Whether an instance here comes after one of `size` bytes at `before`, and not inside it.
    pub(super) fn follows(&self, before: &Self, size: u32) -> bool {
        let together = (self.owner, self.area) == (before.owner, before.area);
        let end = u64::from(before.offset) + u64::from(size);
        self > before && !(together && u64::from(self.offset) < end)
    }
}

/// A part of a variable: its type, as declared, and its offset in the variable's area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Part {
    pub type_index: u32,
    pub offset: u32,
}

impl Image<'_> {
    /// The place of `instance`, whose own type is `own` with its aliases resolved, when its path
    /// `path` leads there from its variable; the reason when it does not.
    pub(super) fn instance_place(
        &self,
        types: &Types<'_>,
        instance: &InstanceRecord,
        path: &str,
        own: u32,
    ) -> Result<Place, &'static str> {
        let variable = self
            .program_variable(instance.variable)
            .ok_or("variable not a program instance's own or a global")?;
        let part = self
            .string(variable.display)
            .and_then(|name| path.strip_prefix(name))
            .and_then(|steps| part_at(types, &variable, steps, instance.offset))
            .ok_or("path to no part of its variable")?;
        let found = types.resolved(part.type_index).map(|(index, _)| index);
        if (u32::from(variable.area), part.offset, found)
            != (instance.area, instance.offset, Some(own))
        {
            return Err("path to another place or type");
        }
        Ok(Place {
            owner: variable.parent,
            area: instance.area,
            offset: instance.offset,
        })
    }

    /// The symbol `index` when it is a program instance's own variable or a global.
    fn program_variable(&self, index: u32) -> Option<SymbolRecord> {
        let symbols = self.table::<SymbolRecord>().ok()?;
        let symbol = symbols.get(index)?;
        let declared_there = symbol.parent == NONE
            || symbols
                .get(symbol.parent)
                .is_some_and(|parent| parent.flags & SYMBOL_PROGRAM != 0 && parent.parent == NONE);
        (symbol.flags & SYMBOL_PROGRAM == 0 && declared_there).then_some(symbol)
    }
}

/// The part of `variable` to which `steps` lead, the text of a path after the variable's name, on the
/// way to the byte at `target` of its area.
fn part_at(types: &Types<'_>, variable: &SymbolRecord, steps: &str, target: u32) -> Option<Part> {
    let mut part = Part {
        type_index: variable.type_index,
        offset: variable.offset,
    };
    let mut rest = steps;
    for _ in 0..=MAX_STEPS {
        if rest.is_empty() {
            return Some(part);
        }
        let (_, ty) = types.resolved(part.type_index)?;
        let inner;
        (inner, rest) = match rest.strip_prefix('.') {
            Some(rest) => member(types, &ty, rest, target.checked_sub(part.offset)?)?,
            None => element(types, &ty, rest.strip_prefix('[')?)?,
        };
        part = Part {
            type_index: inner.type_index,
            offset: part.offset.checked_add(inner.offset)?,
        };
    }
    None
}

/// The member of the structure or block `ty` whose name `text` begins with and whose bytes hold the
/// one at `target` of `ty`, at its offset in `ty`, and the text after the name: a derived block may
/// have two of one name, its own and a private one of its base. The compiler's own members and a
/// property's alias are none.
fn member<'t>(
    types: &Types<'_>,
    ty: &TypeRecord,
    text: &'t str,
    target: u32,
) -> Option<(Part, &'t str)> {
    let has_members = matches!(
        ty.kind,
        type_kind::STRUCT | type_kind::UNION | type_kind::FUNCTION_BLOCK | type_kind::CLASS
    );
    let (name, rest) = split_name(text);
    if !has_members || !is_step(name) {
        return None;
    }
    let member = types
        .find_detail(ty, 0, ty.count, MEMBER_BYTES)?
        .as_chunks::<MEMBER_BYTES>()
        .0
        .iter()
        .map(|member| MemberDetail::read(member))
        .find(|member| {
            let size = types.find(member.type_index).map_or(0, |ty| ty.size);
            let at = target.checked_sub(member.offset);
            member.flags & MEMBER_ALIAS == 0
                && types.find_string(member.name) == Some(name)
                && at.is_some_and(|at| at < size)
        })?;
    let part = Part {
        type_index: member.type_index,
        offset: member.offset,
    };
    Some((part, rest))
}

/// The element of the array `ty` whose indices `text` begins with, `1,2]`, at its offset in `ty`,
/// and the text after them.
fn element<'t>(types: &Types<'_>, ty: &TypeRecord, text: &'t str) -> Option<(Part, &'t str)> {
    if ty.kind != type_kind::ARRAY {
        return None;
    }
    let (indices, rest) = text.split_once(']')?;
    let (type_index, dimensions) = types.find_array(ty)?;
    let mut indices = indices.split(',');
    let mut position = 0u32;
    for (lower, upper) in dimensions {
        let index = index(indices.next()?).filter(|index| (lower..=upper).contains(index))?;
        let length = u32::try_from(upper.abs_diff(lower)).ok()?.checked_add(1)?;
        let step = u32::try_from(index.abs_diff(lower)).ok()?;
        // The last dimension moves fastest.
        position = position.checked_mul(length)?.checked_add(step)?;
    }
    if indices.next().is_some() {
        return None;
    }
    let offset = position.checked_mul(types.find(type_index)?.size)?;
    Some((Part { type_index, offset }, rest))
}

/// The number that `text` writes in decimal as a path does: no plus sign and no leading zeros.
fn index(text: &str) -> Option<i64> {
    let digits = text.strip_prefix('-').unwrap_or(text);
    if text != "0" && !digits.starts_with(|digit: char| matches!(digit, '1'..='9')) {
        return None;
    }
    text.parse().ok()
}

#[cfg(test)]
#[path = "places_tests.rs"]
mod tests;
