//! Type system for IEC 61131-3 Structured Text.
//!
//! This module defines all types in the ST type system, including elementary
//! types, compound types, and user-defined types.

mod builtins;
mod compat;
mod defs;
mod pack;
mod registry;
mod relative_address;
mod strings;

#[cfg(test)]
#[path = "types/contract_tests.rs"]
mod contract_tests;

pub(crate) use compat::is_accuracy_preserving_implicit_conversion;
pub use defs::{
    ArrayDimensionExt, InitializerCatalog, InitializerId, InitializerRecord, ReferenceSpelling,
    StructField, Type, TypeId, UnionVariant,
};
pub use pack::{
    overlap_alignment, pack_alignment, packed_layout, parse_pack_mode, PackedLayout,
    NATURAL_PACK_MODE,
};
pub use registry::TypeRegistry;
pub use relative_address::relative_address_bit_interval;
pub use strings::{
    checked_string_length, StringLengthError, DEFAULT_STRING_LENGTH, MAX_STRING_LENGTH,
};

/// User-visible `SIZEOF` result for `POINTER TO` / `REF_TO` storage operands.
///
/// This follows platform pointer width (`usize`) rather than truST's internal
/// runtime handle layout so migrations match common ST/CODESYS expectations.
pub const POINTER_REFERENCE_HANDLE_SIZE_BYTES: u64 = std::mem::size_of::<usize>() as u64;
