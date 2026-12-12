//! The value that a variable of a declared type holds as a compiled program starts, as the program
//! reads it. The language server hands it, for each variable that it expects the compiled program
//! to have, to the servers' own rules, `trust_runtime::opcua::publishable_names` and
//! `trust_runtime::ads::server::publishable_globals`, which decide by a variable's value whether
//! they publish it (specification 11), so that hovering an `expose` pattern lists what the server
//! publishes (specification 25 §12.6).

use trust_hir::types::TypeRegistry;
use trust_hir::{Type, TypeId};

use crate::value::{default_value_for_type_id, ArrayValue, DateTimeProfile, EnumValue, Value};

/// The value that a variable of the type `type_id` of `registry` holds as the program starts, as
/// the compiled program reads it (trust-runtime-core `native::values::read_value`): an
/// enumeration's, a type of named values' too, as an enumeration value; an array's with one element
/// in each dimension, which stands for its elements, since each holds its element type's starting
/// value; another type's its default. `None` for a type whose variable holds no value of its own,
/// an instance's.
#[must_use]
pub fn starting_value(registry: &TypeRegistry, type_id: TypeId) -> Option<Value> {
    match registry.get(type_id)? {
        Type::Alias { target, .. } => starting_value(registry, *target),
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
            let element = starting_value(registry, *element)?;
            let one_each = dimensions
                .iter()
                .map(|(lower, _)| (*lower, *lower))
                .collect();
            Some(Value::Array(Box::new(ArrayValue::from_canonical_parts(
                vec![element],
                one_each,
            ))))
        }
        _ => default_value_for_type_id(type_id, registry, &DateTimeProfile::default()).ok(),
    }
}

// The tests ask both servers' rules, the ADS server's among them.
#[cfg(all(test, feature = "ads-server"))]
#[path = "starting_values_tests.rs"]
mod tests;
