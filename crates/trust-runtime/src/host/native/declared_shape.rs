//! The shape of a declared type as a compiled program lays it out, for a tool that has the
//! program's declarations but no program image. The language server lists by it what the ADS
//! server publishes (specification 25 §12.6), as the server publishes a compiled program's globals
//! by the shape that the program's type table gives (specification 11, "ADS server runtime
//! publication and lifecycle"; specification 44 §5.8).

use std::collections::HashSet;

use trust_hir::types::{TypeRegistry, DEFAULT_STRING_LENGTH};
use trust_hir::{Type, TypeId};
use trust_runtime_core::native::memory::TypeShape;

use super::types::Elem;

/// The deepest nesting of arrays that a shape follows, as the type table's reader follows it
/// (trust-runtime-core `native::memory::type_shape`). The table holds no alias, since the compiler
/// lays an alias out as the type that it names (`Types::make`), so an alias counts toward none.
const DEPTH: u8 = 8;

/// The shape of the type `type_id` of `registry` as the compiled program's type table gives it
/// (trust-runtime-core `native::memory::type_shape`): an alias has its target's; a `STRING` or a
/// `WSTRING` declared without a length holds 80 characters; an enumeration has the bytes of its
/// integer base; an array has its element's shape and its declared bounds. `None` for a type that
/// `registry` does not hold and for one that the program cannot lay out: an enumeration without an
/// integer base, a subrange without an elementary base, or an array of no elements.
#[must_use]
pub fn declared_shape(registry: &TypeRegistry, type_id: TypeId) -> Option<TypeShape> {
    shape(registry, type_id, 0)
}

fn shape(registry: &TypeRegistry, type_id: TypeId, depth: u8) -> Option<TypeShape> {
    if depth >= DEPTH {
        return None;
    }
    let ty = unaliased(registry, type_id)?;
    if let Some(elem) = Elem::of(ty) {
        return Some(TypeShape::Elementary(elem.kind()));
    }
    Some(match ty {
        Type::String { max_len } => TypeShape::Text {
            wide: false,
            capacity: max_len.unwrap_or(DEFAULT_STRING_LENGTH),
        },
        Type::WString { max_len } => TypeShape::Text {
            wide: true,
            capacity: max_len.unwrap_or(DEFAULT_STRING_LENGTH),
        },
        Type::Enum { name, base, .. } => TypeShape::Enumeration {
            name: name.clone(),
            size: scalar(registry, *base)
                .filter(|elem| elem.is_integer())?
                .size(),
        },
        Type::Subrange { base, .. } => TypeShape::Subrange(scalar(registry, *base)?.kind()),
        // `ARRAY[*]`, whose bounds a caller supplies: no variable holds one itself.
        Type::Array { dimensions, .. }
            if dimensions
                .iter()
                .any(|(lower, upper)| *lower == 0 && *upper == i64::MAX) =>
        {
            TypeShape::Other
        }
        Type::Array {
            element,
            dimensions,
        } => {
            if dimensions.iter().any(|(lower, upper)| upper < lower) {
                return None;
            }
            TypeShape::Array {
                element: Box::new(shape(registry, *element, depth + 1)?),
                dimensions: dimensions.clone(),
            }
        }
        _ => TypeShape::Other,
    })
}

/// The type that `type_id` of `registry` names through its aliases, however many: the compiler
/// follows each to its target (`Types::make`). `None` for a type that `registry` does not hold and
/// for aliases that lead back to one of themselves, which a program being written can declare.
fn unaliased(registry: &TypeRegistry, type_id: TypeId) -> Option<&Type> {
    let mut followed = HashSet::new();
    let mut current = type_id;
    while followed.insert(current) {
        match registry.get(current)? {
            Type::Alias { target, .. } => current = *target,
            ty => return Some(ty),
        }
    }
    None
}

/// The elementary type of the values of the type `type_id` of `registry`: its own, an alias's
/// target's, an enumeration's or a subrange's base's, as the compiler takes a base type, through
/// any number of them; `None` where they lead back to one of themselves.
fn scalar(registry: &TypeRegistry, type_id: TypeId) -> Option<Elem> {
    let mut followed = HashSet::new();
    let mut current = type_id;
    while followed.insert(current) {
        let ty = registry.get(current)?;
        if let Some(elem) = Elem::of(ty) {
            return Some(elem);
        }
        match ty {
            Type::Alias { target: base, .. }
            | Type::Enum { base, .. }
            | Type::Subrange { base, .. } => current = *base,
            _ => return None,
        }
    }
    None
}

#[cfg(test)]
#[path = "declared_shape_tests.rs"]
mod tests;
