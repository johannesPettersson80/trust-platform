//! Step 5's check of the type table `TYPES` (specification 44 §5.8 and §10.2): each record with its
//! detail, once and without allocating, so that what reads an admitted image's types afterwards
//! meets no record that it cannot read.

use super::records::u32_at;
use super::{
    record, type_kind, Image, ImageError, MemberDetail, SectionId, TypeRecord, MEMBER_BYTES, NONE,
};
use crate::native::values::{width, Types};

/// The bounds of each dimension of an open array, `ARRAY[*]`.
const OPEN: (i64, i64) = (0, i64::MAX);

/// The reason for a record whose detail does not lie whole in the table.
const OUTSIDE: &str = "detail outside TYPES";

impl Image<'_> {
    /// Every record of `TYPES` as §5.8 has it; returns the number of types.
    pub(super) fn check_types(&self) -> Result<u32, ImageError> {
        let records = self.table::<TypeRecord>()?;
        let types = Types::of(self).map_err(|_| ImageError::Table(SectionId::Types))?;
        for (index, ty) in (0u32..).zip(records.iter()) {
            types
                .check(index, &ty)
                .map_err(|reason| record(SectionId::Types, index, reason))?;
        }
        Ok(records.len())
    }
}

/// Whether a type of kind `from` may extend one of kind `to`: a function block a function block or a
/// class, a class a class (specification 04 §5; IEC 61131-3 Tables 40 and 48).
fn may_extend(from: u32, to: u32) -> bool {
    matches!(
        (from, to),
        (
            type_kind::FUNCTION_BLOCK,
            type_kind::FUNCTION_BLOCK | type_kind::CLASS
        ) | (type_kind::CLASS, type_kind::CLASS)
    )
}

impl Types<'_> {
    fn check(&self, index: u32, ty: &TypeRecord) -> Result<(), &'static str> {
        if ty.name != 0 && self.find_string(ty.name).is_none() {
            return Err("name outside STRINGS");
        }
        let (size, count) = (u64::from(ty.size), u64::from(ty.count));
        let is_width_of = |kind| width(kind).is_some_and(|width| width as u64 == size);
        let has_its_kinds_bytes = match ty.kind {
            type_kind::BOOL => size == 1 && count <= 8,
            type_kind::SINT..=type_kind::WCHAR => is_width_of(ty.kind),
            type_kind::STRING => size >= 2 + count,
            type_kind::WSTRING => size >= 2 + 2 * count,
            type_kind::INTERFACE => size == 16,
            type_kind::ENUM => {
                self.check_values(ty)?;
                matches!(size, 1 | 2 | 4 | 8)
            }
            type_kind::SUBRANGE => {
                let base = u32_at(self.find_detail(ty, 0, 1, 24).ok_or(OUTSIDE)?, 0);
                is_width_of(base)
            }
            type_kind::REFERENCE | type_kind::POINTER => {
                let target = u32_at(self.find_detail(ty, 0, 1, 4).ok_or(OUTSIDE)?, 0);
                self.find(target).ok_or("target outside TYPES")?;
                size == 16 + 16 * self.open_rank(target)
            }
            // The bytes of these are their members' or elements', or their base's.
            type_kind::ARRAY => return self.check_array(ty),
            type_kind::STRUCT | type_kind::UNION | type_kind::PROGRAM => {
                return self.check_members(ty)
            }
            type_kind::FUNCTION_BLOCK | type_kind::CLASS => return self.check_class(index, ty),
            type_kind::ALIAS => return self.check_alias(index, ty),
            _ => return Err("unknown kind"),
        };
        has_its_kinds_bytes
            .then_some(())
            .ok_or("bytes that its kind does not take")
    }

    /// The number of dimensions of type `index`, its aliases resolved, when it is an open array,
    /// which has no bytes for a value; 0 for any other type.
    pub(super) fn open_rank(&self, index: u32) -> u64 {
        self.resolved(index)
            .filter(|(_, ty)| ty.kind == type_kind::ARRAY)
            .and_then(|(_, array)| {
                let (_, mut bounds) = self.find_array(&array)?;
                let rank = bounds.len() as u64;
                (bounds.next() == Some(OPEN)).then_some(rank)
            })
            .unwrap_or(0)
    }

    /// The type `index` of a member or an element: one of the table, and no open array, which has no
    /// bytes for a value.
    fn held(&self, index: u32) -> Result<TypeRecord, &'static str> {
        let ty = self
            .find(index)
            .ok_or("member's or element's type outside TYPES")?;
        if self.open_rank(index) > 0 {
            return Err("member or element of an open array's type");
        }
        Ok(ty)
    }

    fn check_values(&self, ty: &TypeRecord) -> Result<(), &'static str> {
        let values = self.find_detail(ty, 0, ty.count, 16).ok_or(OUTSIDE)?;
        let mut names = values
            .as_chunks::<16>()
            .0
            .iter()
            .map(|value| u32_at(value, 0));
        if names.any(|name| self.find_string(name).is_none()) {
            return Err("value's name outside STRINGS");
        }
        Ok(())
    }

    fn check_array(&self, ty: &TypeRecord) -> Result<(), &'static str> {
        let (element, bounds) = self.find_array(ty).ok_or(OUTSIDE)?;
        let element = self.held(element)?;
        if bounds.len() == 0 {
            return Err("array without a dimension");
        }
        if bounds
            .clone()
            .any(|(lower, upper)| upper.checked_sub(lower).is_none_or(|span| span < 0))
        {
            return Err("array bounds out of order or too wide");
        }
        if bounds.clone().any(|bounds| bounds == OPEN) {
            let is_open = ty.size == 0 && bounds.clone().all(|bounds| bounds == OPEN);
            return is_open
                .then_some(())
                .ok_or("open array with bounds of its own or with bytes");
        }
        let elements = bounds
            .clone()
            .try_fold(1u32, |elements, (lower, upper)| {
                let length = u32::try_from(upper.abs_diff(lower)).ok()?.checked_add(1)?;
                elements.checked_mul(length)
            })
            .ok_or("array of 2^32 or more elements")?;
        if u64::from(elements) * u64::from(element.size) > u64::from(ty.size) {
            return Err("elements outside the array's bytes");
        }
        Ok(())
    }

    /// The members of `ty` and the aliases of its properties, which follow them.
    fn check_members(&self, ty: &TypeRecord) -> Result<(), &'static str> {
        let members = self
            .find_detail(ty, 0, ty.count, MEMBER_BYTES)
            .ok_or(OUTSIDE)?;
        for member in members.as_chunks::<MEMBER_BYTES>().0 {
            let member = MemberDetail::read(member);
            if self.find_string(member.name).is_none() {
                return Err("member's name outside STRINGS");
            }
            let size = self.held(member.type_index)?.size;
            if u64::from(member.offset) + u64::from(size) > u64::from(ty.size) {
                return Err("member outside its type's bytes");
            }
        }
        Ok(())
    }

    fn check_alias(&self, index: u32, ty: &TypeRecord) -> Result<(), &'static str> {
        let base = u32_at(self.find_detail(ty, 0, 1, 4).ok_or(OUTSIDE)?, 0);
        let base = self.find(base).ok_or("alias's base outside TYPES")?;
        if base.size != ty.size {
            return Err("alias of other bytes than its base's");
        }
        self.resolved(index)
            .map(|_| ())
            .ok_or("more than 64 aliases, or aliases that do not end")
    }

    /// The function block or class of type `index`: its members, the type that it extends and the
    /// names of its interfaces, which follow each other in its detail.
    fn check_class(&self, index: u32, ty: &TypeRecord) -> Result<(), &'static str> {
        self.check_members(ty)?;
        let members = usize::try_from(ty.count)
            .ok()
            .and_then(|count| count.checked_mul(MEMBER_BYTES));
        let after = members.ok_or(OUTSIDE)?;
        let head = self.find_detail(ty, after, 1, 8).ok_or(OUTSIDE)?;
        let (base, interfaces) = (u32_at(head, 0), u32_at(head, 4));
        let names = after
            .checked_add(8)
            .and_then(|after| self.find_detail(ty, after, interfaces, 4))
            .ok_or(OUTSIDE)?;
        let mut names = names.as_chunks::<4>().0.iter().copied();
        if names.any(|name| self.find_string(u32::from_le_bytes(name)).is_none()) {
            return Err("interface's name outside STRINGS");
        }
        if base == NONE {
            return Ok(());
        }
        let (base, extended) = self
            .resolved(base)
            .ok_or("extended type outside TYPES, or its aliases do not end")?;
        if !may_extend(ty.kind, extended.kind) {
            return Err("type extends a type that it may not");
        }
        if base >= index {
            return Err("type extends a type that does not come before it");
        }
        if extended.size > ty.size {
            return Err("type extends a type of more bytes");
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "type_table_tests.rs"]
mod tests;
