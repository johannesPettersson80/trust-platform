//! What a service's write gives as one value (specification 48 RU-63; specification 44 §5.14),
//! told of a type that the program's sources declare, for the editor (specification 25 §12.6).
//! The build's check refuses a path of a service's `writes` whose value's type, through any alias,
//! is a structure, a union, an array, a reference, a pointer or an interface
//! (`trust_runtime_core::native::reflect::resolve_writable`, of the image's type table);
//! [`not_elementary`] tells the same of the declared type, so that the editor underlines the paths
//! that the build refuses.

use trust_hir::types::TypeRegistry;
use trust_hir::{Type, TypeId};

/// The most aliases followed from one type, past which a chain of aliases names no type.
const MAX_ALIASES: usize = 32;

/// What a value is whose type a service's write cannot give as one value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotElementary {
    /// An array.
    Array,
    /// A structure.
    Structure,
    /// A union.
    Union,
    /// A reference, `REF_TO` or `REFERENCE TO`.
    Reference,
    /// A pointer, `POINTER TO`.
    Pointer,
    /// An interface.
    Interface,
}

/// What a variable of the type `type_id` of `registry` holds, through any alias, where a
/// service's write cannot give it as one value, so that the build refuses a path to it; `None`
/// where a write gives it as one: a value of an elementary type, a string included, of an
/// enumeration or of a subrange; and for an instance of a function block or a class, which holds no
/// value of its own and is refused as such, and a type that `registry` does not hold.
#[must_use]
pub fn not_elementary(registry: &TypeRegistry, type_id: TypeId) -> Option<NotElementary> {
    let mut id = type_id;
    for _ in 0..=MAX_ALIASES {
        match registry.get(id)? {
            Type::Alias { target, .. } => id = *target,
            Type::Array { .. } => return Some(NotElementary::Array),
            Type::Struct { .. } => return Some(NotElementary::Structure),
            Type::Union { .. } => return Some(NotElementary::Union),
            Type::Reference { .. } => return Some(NotElementary::Reference),
            Type::Pointer { .. } => return Some(NotElementary::Pointer),
            Type::Interface { .. } => return Some(NotElementary::Interface),
            _ => return None,
        }
    }
    None
}

#[cfg(test)]
#[path = "service_values_tests.rs"]
mod tests;
