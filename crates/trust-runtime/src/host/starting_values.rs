//! The value that a variable of a declared type holds as a compiled program starts, as the program
//! reads it. The language server hands it, for each variable that it expects the compiled program
//! to have, to the OPC UA server's own rule, `trust_runtime::opcua::publishable_names`, which
//! decides by a variable's value whether it publishes it (specification 11), so that hovering an
//! `expose` pattern lists what the server publishes (specification 25 §12.6); the ADS server's
//! rule decides by the declared type, which `trust_runtime::native::declared_shape` gives. It
//! also hands each variable's value with every element of an array to the historian's rule,
//! `trust_runtime::historian::recordable_names`, which names each element (specification 11), so
//! that hovering an `include` entry lists what the historian records.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use indexmap::IndexMap;
use smol_str::SmolStr;
use trust_hir::types::TypeRegistry;
use trust_hir::{Type, TypeId};

use crate::value::{
    default_value_for_type_id, ArrayValue, DateTimeProfile, EnumValue, StructValue, Value,
};

/// The value that a variable of the type `type_id` of `registry` holds as the program starts, as
/// the compiled program reads it (trust-runtime-core `native::values::read_value`): an
/// enumeration's, a type of named values' too, as an enumeration value; an array's with one element
/// in each dimension, which stands for its elements, since each holds its element type's starting
/// value, so that no array is built whole, however large; a structure's and a union's with each
/// member's; another type's its default. `None` for a type whose variable holds no value of its
/// own, an instance's, and for a type that holds itself, which a program being written can declare.
#[must_use]
pub fn starting_value(registry: &TypeRegistry, type_id: TypeId) -> Option<Value> {
    if !finite(registry, type_id) {
        return None;
    }
    value(registry, type_id, Elements::One)
}

/// The value that a variable of the type `type_id` of `registry` holds as the program starts, as
/// [`starting_value`] gives it, but with every element of an array, each holding its element
/// type's starting value, in the order that the compiled program lays them out. It is as large as
/// the variable: [`value_count`] tells how many values it holds before it is built.
#[must_use]
pub fn whole_starting_value(registry: &TypeRegistry, type_id: TypeId) -> Option<Value> {
    if !finite(registry, type_id) {
        return None;
    }
    value(registry, type_id, Elements::Every)
}

/// How many single values [`whole_starting_value`] gives a variable of the type `type_id` of
/// `registry`: one for a value of an elementary type, an enumeration or a reference; each
/// element's for an array, each element counting one at least, so that an array of elements that
/// hold no value, such as structures without members, empty arrays or instances, counts its
/// elements, which are built or held all the same; each member's for a structure or a union; none
/// for an instance's, which holds no value of its own, nor for a type that `registry` does not
/// hold. A type that holds itself counts as many as can be counted, `u64::MAX`, as does a count
/// beyond, so that a caller can refuse a variable too large to build before it builds it.
#[must_use]
pub fn value_count(registry: &TypeRegistry, type_id: TypeId) -> u64 {
    if !finite(registry, type_id) {
        return u64::MAX;
    }
    count(registry, type_id, &mut HashMap::new())
}

/// How many elements of an array a starting value holds.
#[derive(Debug, Clone, Copy)]
enum Elements {
    /// One in each dimension, which stands for its elements.
    One,
    /// Every element.
    Every,
}

/// [`starting_value`] or [`whole_starting_value`], by `elements`, of a type that holds no type that
/// holds itself.
fn value(registry: &TypeRegistry, type_id: TypeId, elements: Elements) -> Option<Value> {
    match registry.get(type_id)? {
        Type::Alias { target, .. } => value(registry, *target, elements),
        Type::Enum { name, values, .. } => {
            let (first, number) = values.first()?;
            Some(Value::Enum(Box::new(EnumValue::from_canonical_parts(
                name.clone(),
                first.clone(),
                *number,
            ))))
        }
        Type::Array {
            element,
            dimensions,
        } => {
            let element = value(registry, *element, elements)?;
            let (values, dimensions) = match elements {
                Elements::One => (
                    vec![element],
                    dimensions
                        .iter()
                        .map(|(lower, _)| (*lower, *lower))
                        .collect(),
                ),
                Elements::Every => (vec![element; length(dimensions)?], dimensions.clone()),
            };
            Some(Value::Array(Box::new(ArrayValue::from_canonical_parts(
                values, dimensions,
            ))))
        }
        Type::Struct { name, fields } => members(
            registry,
            name,
            fields.iter().map(|field| (&field.name, field.type_id)),
            elements,
        ),
        Type::Union { name, variants } => members(
            registry,
            name,
            variants
                .iter()
                .map(|variant| (&variant.name, variant.type_id)),
            elements,
        ),
        _ => default_value_for_type_id(type_id, registry, &DateTimeProfile::default()).ok(),
    }
}

/// The value of the structure or union `name` whose members are `members`, each by its name and
/// type, each holding its starting value with `elements` of each array.
fn members<'t>(
    registry: &TypeRegistry,
    name: &SmolStr,
    members: impl Iterator<Item = (&'t SmolStr, TypeId)>,
    elements: Elements,
) -> Option<Value> {
    let values = members
        .map(|(member, type_id)| Some((member.clone(), value(registry, type_id, elements)?)))
        .collect::<Option<IndexMap<SmolStr, Value>>>()?;
    Some(Value::Struct(Arc::new(StructValue::from_canonical_parts(
        name.clone(),
        values,
    ))))
}

/// The number of elements of an array of `dimensions`, each a lower and an upper bound; none for
/// a count beyond `usize::MAX` or a bound below its lower bound.
fn length(dimensions: &[(i64, i64)]) -> Option<usize> {
    dimensions
        .iter()
        .try_fold(1_usize, |count, (lower, upper)| {
            let span = upper.checked_sub(*lower)?.checked_add(1)?;
            count.checked_mul(usize::try_from(span).ok()?)
        })
}

/// [`value_count`] of a type that holds no type that holds itself; `known` keeps each type's
/// count once counted, so that types that hold each other many times are each counted once.
fn count(registry: &TypeRegistry, type_id: TypeId, known: &mut HashMap<TypeId, u64>) -> u64 {
    if let Some(count) = known.get(&type_id) {
        return *count;
    }
    let total = match registry.get(type_id) {
        Some(Type::Alias { target, .. }) => count(registry, *target, known),
        Some(Type::Array {
            element,
            dimensions,
        }) => {
            let elements = dimensions.iter().fold(1_u64, |elements, (lower, upper)| {
                let span = upper.saturating_sub(*lower).saturating_add(1).max(0);
                elements.saturating_mul(u64::try_from(span).unwrap_or(0))
            });
            elements.saturating_mul(count(registry, *element, known).max(1))
        }
        Some(Type::Struct { fields, .. }) => fields
            .iter()
            .map(|field| count(registry, field.type_id, known))
            .fold(0, u64::saturating_add),
        Some(Type::Union { variants, .. }) => variants
            .iter()
            .map(|variant| count(registry, variant.type_id, known))
            .fold(0, u64::saturating_add),
        Some(Type::FunctionBlock { .. } | Type::Class { .. }) | None => 0,
        Some(_) => 1,
    };
    known.insert(type_id, total);
    total
}

/// Whether a value of the type `type_id` of `registry` ends: whether no type holds itself in it,
/// through an alias, an array's element, a structure's member or a union's variant. A program
/// being written can declare one (`TYPE Node : STRUCT Next : Node; END_STRUCT
/// END_TYPE`), which no program that runs holds, and the language server asks for its starting
/// value as for any other; a reference to its own type, `Next : REF_TO Node`, holds no value of the
/// type and is no such nesting.
fn finite(registry: &TypeRegistry, type_id: TypeId) -> bool {
    fn walk(
        registry: &TypeRegistry,
        type_id: TypeId,
        open: &mut Vec<TypeId>,
        done: &mut HashSet<TypeId>,
    ) -> bool {
        if done.contains(&type_id) {
            return true;
        }
        if open.contains(&type_id) {
            return false;
        }
        let inner: Vec<TypeId> = match registry.get(type_id) {
            Some(Type::Alias { target, .. }) => vec![*target],
            Some(Type::Array { element, .. }) => vec![*element],
            Some(Type::Struct { fields, .. }) => fields.iter().map(|field| field.type_id).collect(),
            Some(Type::Union { variants, .. }) => {
                variants.iter().map(|variant| variant.type_id).collect()
            }
            _ => Vec::new(),
        };
        open.push(type_id);
        let finite = inner
            .into_iter()
            .all(|inner| walk(registry, inner, open, done));
        open.pop();
        if finite {
            done.insert(type_id);
        }
        finite
    }
    walk(registry, type_id, &mut Vec::new(), &mut HashSet::new())
}

// The tests ask both servers' rules, the ADS server's among them.
#[cfg(all(test, feature = "ads-server"))]
#[path = "starting_values_tests.rs"]
mod tests;
