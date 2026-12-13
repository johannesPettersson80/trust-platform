//! The value that a variable of a declared type holds as a compiled program starts, as the program
//! reads it. The language server hands it, for each variable that it expects the compiled program
//! to have, to the servers' own rules, `trust_runtime::opcua::publishable_names` and
//! `trust_runtime::ads::server::publishable_globals`, which decide by a variable's value whether
//! they publish it (specification 11), so that hovering an `expose` pattern lists what the server
//! publishes (specification 25 §12.6).

use std::collections::HashSet;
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
    value(registry, type_id)
}

/// [`starting_value`] of a type that holds no type that holds itself.
fn value(registry: &TypeRegistry, type_id: TypeId) -> Option<Value> {
    match registry.get(type_id)? {
        Type::Alias { target, .. } => value(registry, *target),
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
            let element = value(registry, *element)?;
            let one_each = dimensions
                .iter()
                .map(|(lower, _)| (*lower, *lower))
                .collect();
            Some(Value::Array(Box::new(ArrayValue::from_canonical_parts(
                vec![element],
                one_each,
            ))))
        }
        Type::Struct { name, fields } => members(
            registry,
            name,
            fields.iter().map(|field| (&field.name, field.type_id)),
        ),
        Type::Union { name, variants } => members(
            registry,
            name,
            variants
                .iter()
                .map(|variant| (&variant.name, variant.type_id)),
        ),
        _ => default_value_for_type_id(type_id, registry, &DateTimeProfile::default()).ok(),
    }
}

/// The value of the structure or union `name` whose members are `members`, each by its name and
/// type, each holding its starting value.
fn members<'t>(
    registry: &TypeRegistry,
    name: &SmolStr,
    members: impl Iterator<Item = (&'t SmolStr, TypeId)>,
) -> Option<Value> {
    let values = members
        .map(|(member, type_id)| Some((member.clone(), value(registry, type_id)?)))
        .collect::<Option<IndexMap<SmolStr, Value>>>()?;
    Some(Value::Struct(Arc::new(StructValue::from_canonical_parts(
        name.clone(),
        values,
    ))))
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
