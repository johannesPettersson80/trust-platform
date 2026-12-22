//! How a running program lays out a value's bytes, as `SIZEOF` gives them (specification 02 §3.5.2
//! and §3.6; specification 29 §1): the size and the alignment of a type, and where a structure's
//! field or a union's variant starts in it. A running program holds each variant of a union, so
//! that a union takes more bytes there than its `SIZEOF`, its largest variant's (specification 02
//! §3.7; specification 44 §5.8). The editor tells apart two paths into the backing of a `STRUCT
//! OVERLAP` by the layout that the program holds, as the build does (specification 25 §12.6).

use super::table::SymbolTable;
use crate::types::{
    overlap_alignment, pack_alignment, packed_layout, relative_address_bit_interval, Type, TypeId,
    NATURAL_PACK_MODE, POINTER_REFERENCE_HANDLE_SIZE_BYTES,
};

impl SymbolTable {
    /// The bytes that a value of type `ty` takes, as `SIZEOF` gives them (specification 29 §1): a
    /// structure with relative addresses up to the end of its last field, any other at its pack
    /// mode's layout with its padding, an array its element's size for each element. `None` for a
    /// type without a fixed size, such as a function block, an open array or a string without a
    /// length, and for a type that holds itself.
    pub fn size_in_bytes(&self, ty: TypeId) -> Option<u64> {
        self.size_in_bytes_within(ty, &mut Vec::new(), false)
    }

    /// The bytes that a running program holds for a value of type `ty`, in its storage and in the
    /// backing of a `STRUCT OVERLAP`: its `SIZEOF`, except that a union holds each of its
    /// variants, one after another where a structure of them would hold them, at natural
    /// alignment, and so takes more than its largest variant (specification 02 §3.7;
    /// specification 44 §5.8); a structure or an array that holds a union holds it so too. `None`
    /// where [`Self::size_in_bytes`] gives none.
    pub fn held_size_in_bytes(&self, ty: TypeId) -> Option<u64> {
        self.size_in_bytes_within(ty, &mut Vec::new(), true)
    }

    /// The alignment that a member of type `ty` keeps in a structure (specification 02 §3.5.2,
    /// specification 29 §1): an elementary value's size, 1 for a `STRING`, 2 for a `WSTRING`, the
    /// address width for a reference or a pointer, an array's element's, a structure's largest
    /// member alignment, at most its own pack mode's, and 1 for a `STRUCT OVERLAP`.
    pub fn alignment_in_bytes(&self, ty: TypeId) -> Option<u64> {
        self.alignment_in_bytes_within(ty, &mut Vec::new())
    }

    /// Where the member `index` of the structure or union `ty` starts in the bytes that a running
    /// program holds for it, in bits (specification 02 §3.5.2, §3.6 and §3.7; specification 44
    /// §5.8): a structure's field at its relative address in a structure whose fields have them,
    /// and else where the structure's pack mode lays it out, at natural alignment without the
    /// attribute; a union's variant where a structure of its variants would hold it, at natural
    /// alignment. Each member before it takes the bytes of [`Self::held_size_in_bytes`]. `None`
    /// for a type that is neither, a member that it does not have, and a type whose size is not
    /// fixed.
    pub fn field_bit_offset(&self, ty: TypeId, index: usize) -> Option<u128> {
        let resolved = self.resolve_alias_type(ty);
        let (types, mode): (Vec<TypeId>, _) = match self.type_by_id(resolved)? {
            Type::Struct { fields, .. } => {
                let field = fields.get(index)?;
                if fields.iter().any(|field| field.address.is_some()) {
                    let address = field.address.as_deref()?;
                    return relative_address_bit_interval(address, 0)
                        .map(|(first_bit, _)| first_bit);
                }
                (
                    fields.iter().map(|field| field.type_id).collect(),
                    self.struct_pack(resolved).unwrap_or(NATURAL_PACK_MODE),
                )
            }
            Type::Union { variants, .. } => (
                variants.iter().map(|variant| variant.type_id).collect(),
                NATURAL_PACK_MODE,
            ),
            _ => return None,
        };
        let mut members = Vec::with_capacity(types.len());
        for ty in types {
            members.push((self.held_size_in_bytes(ty)?, self.alignment_in_bytes(ty)?));
        }
        let offset = *packed_layout(&members, mode)?.offsets.get(index)?;
        u128::from(offset).checked_mul(8)
    }

    /// Whether a running program holds a value of type `ty` in the bytes that `SIZEOF` counts, each
    /// where `SIZEOF` counts it, so that a pointer to bytes reaches the value's own (specification
    /// 02 §4.4). A text has its length beside it, a union each of its variants, and a structure its
    /// fields at their alignments in the storage, whatever its pack mode or their relative addresses
    /// say (specification 34 MEM-12); a reference and an instance are no value of bytes.
    pub fn held_as_counted(&self, ty: TypeId) -> bool {
        self.counted_storage(ty).is_some()
    }

    /// The bytes of a value of type `ty` and their alignment in a running program's storage, when
    /// the program holds them as [`Self::held_as_counted`] says.
    fn counted_storage(&self, ty: TypeId) -> Option<(u64, u64)> {
        let ty = self.resolve_alias_type(ty);
        let size = self.size_in_bytes(ty)?;
        let align = match self.type_by_id(ty)? {
            Type::Subrange { base, .. } | Type::Enum { base, .. } => self.counted_storage(*base)?.1,
            Type::Array { element, .. } => self.counted_storage(*element)?.1,
            Type::Struct { .. } if self.is_overlapping_struct_type(ty) => {
                if self.holds_union(ty) {
                    return None;
                }
                overlap_alignment(size)
            }
            Type::Struct { fields, .. } => {
                let members = fields
                    .iter()
                    .map(|field| self.counted_storage(field.type_id))
                    .collect::<Option<Vec<_>>>()?;
                let held = packed_layout(&members, NATURAL_PACK_MODE)?;
                let counted = held.offsets.iter().enumerate().all(|(index, offset)| {
                    self.field_bit_offset(ty, index) == Some(u128::from(*offset) * 8)
                });
                if !counted || held.size != size {
                    return None;
                }
                held.align
            }
            Type::String { .. } | Type::WString { .. } => return None,
            elementary if elementary.is_elementary() => size,
            _ => return None,
        };
        Some((size, align))
    }

    /// Whether a value of type `ty`, a type of a fixed size, holds a union, at any depth.
    fn holds_union(&self, ty: TypeId) -> bool {
        match self.type_by_id(self.resolve_alias_type(ty)) {
            Some(Type::Union { .. }) => true,
            Some(Type::Array { element, .. }) => self.holds_union(*element),
            Some(Type::Struct { fields, .. }) => {
                fields.iter().any(|field| self.holds_union(field.type_id))
            }
            _ => false,
        }
    }

    /// The bytes of `type_id`, as `SIZEOF` gives them, or as a running program holds them where
    /// `held` ([`Self::held_size_in_bytes`]).
    fn size_in_bytes_within(
        &self,
        type_id: TypeId,
        stack: &mut Vec<TypeId>,
        held: bool,
    ) -> Option<u64> {
        if stack.contains(&type_id) {
            return None;
        }
        stack.push(type_id);

        let ty = self.type_by_id(type_id)?;
        let result = match ty {
            Type::Alias { target, .. } => self.size_in_bytes_within(*target, stack, held),
            Type::Subrange { base, .. } => self.size_in_bytes_within(*base, stack, held),
            Type::Enum { base, .. } => self.size_in_bytes_within(*base, stack, held),
            Type::Array {
                element,
                dimensions,
            } => {
                if dimensions
                    .iter()
                    .any(|(lower, upper)| *lower == 0 && *upper == i64::MAX)
                {
                    None
                } else {
                    let element_size = self.size_in_bytes_within(*element, stack, held)?;
                    let len = dimensions.iter().try_fold(1u64, |total, (lower, upper)| {
                        let len = upper.checked_sub(*lower)?.checked_add(1)?;
                        let len = u64::try_from(len).ok()?;
                        total.checked_mul(len)
                    })?;
                    element_size.checked_mul(len)
                }
            }
            Type::Struct { fields, .. } => {
                if fields.iter().any(|field| field.address.is_some()) {
                    let mut end = 0u128;
                    for field in fields {
                        let address = field.address.as_deref()?;
                        let resolved = self.resolve_alias_type(field.type_id);
                        let width = if matches!(self.type_by_id(resolved), Some(Type::Bool)) {
                            1
                        } else {
                            u128::from(self.size_in_bytes_within(field.type_id, stack, held)?)
                                .checked_mul(8)?
                        };
                        let (_, field_end) = relative_address_bit_interval(address, width)?;
                        end = end.max(field_end);
                    }
                    u64::try_from(end.div_ceil(8)).ok()
                } else {
                    // A packed structure is laid out by its pack mode (specification 02 §3.5.2),
                    // and any other at natural alignment, its padding included (specification 29
                    // §1).
                    let mode = self.struct_pack(type_id).unwrap_or(NATURAL_PACK_MODE);
                    let mut members = Vec::with_capacity(fields.len());
                    for field in fields {
                        members.push((
                            self.size_in_bytes_within(field.type_id, stack, held)?,
                            self.alignment_in_bytes(field.type_id)?,
                        ));
                    }
                    packed_layout(&members, mode).map(|layout| layout.size)
                }
            }
            // A running program holds each variant, as a structure of them at natural alignment
            // (specification 44 §5.8); `SIZEOF` reserves the largest (specification 02 §3.7).
            Type::Union { variants, .. } if held => {
                let mut members = Vec::with_capacity(variants.len());
                for variant in variants {
                    members.push((
                        self.size_in_bytes_within(variant.type_id, stack, held)?,
                        self.alignment_in_bytes(variant.type_id)?,
                    ));
                }
                packed_layout(&members, NATURAL_PACK_MODE).map(|layout| layout.size)
            }
            Type::Union { variants, .. } => {
                let mut max = 0u64;
                for variant in variants {
                    max = max.max(self.size_in_bytes_within(variant.type_id, stack, held)?);
                }
                Some(max)
            }
            Type::String {
                max_len: Some(max_len),
            } => Some(u64::from(*max_len)),
            Type::WString {
                max_len: Some(max_len),
            } => u64::from(*max_len).checked_mul(2),
            Type::Pointer { .. } | Type::Reference { .. } => {
                Some(POINTER_REFERENCE_HANDLE_SIZE_BYTES)
            }
            Type::FunctionBlock { .. }
            | Type::Class { .. }
            | Type::Interface { .. }
            | Type::String { max_len: None }
            | Type::WString { max_len: None } => None,
            _ => ty.bit_size().map(|bits| u64::from(bits.div_ceil(8))),
        };

        let _ = stack.pop();
        result
    }

    fn alignment_in_bytes_within(&self, type_id: TypeId, stack: &mut Vec<TypeId>) -> Option<u64> {
        if stack.contains(&type_id) {
            return None;
        }
        stack.push(type_id);

        let result = match self.type_by_id(type_id)? {
            Type::Alias { target, .. } => self.alignment_in_bytes_within(*target, stack),
            Type::Subrange { base, .. } | Type::Enum { base, .. } => {
                self.alignment_in_bytes_within(*base, stack)
            }
            Type::Array { element, .. } => self.alignment_in_bytes_within(*element, stack),
            // An overlap is held as the bytes of its backing, where its members' relative
            // addresses place them, so it lies at the next byte wherever it is held
            // (specification 29 §1; specification 34 MEM-12).
            Type::Struct { .. } if self.is_overlapping_struct_type(type_id) => Some(1),
            Type::Struct { fields, .. } => {
                let mut align = 1;
                for field in fields {
                    align = align.max(self.alignment_in_bytes_within(field.type_id, stack)?);
                }
                Some(match self.struct_pack(type_id) {
                    Some(mode) => align.min(pack_alignment(mode)),
                    None => align,
                })
            }
            Type::Union { variants, .. } => {
                let mut align = 1;
                for variant in variants {
                    align = align.max(self.alignment_in_bytes_within(variant.type_id, stack)?);
                }
                Some(align)
            }
            Type::String { .. } => Some(1),
            Type::WString { .. } => Some(2),
            _ => self.size_in_bytes(type_id),
        };

        let _ = stack.pop();
        result
    }
}
