//! What a point's global takes from a sample (specification 11, "OPC UA client configuration, trust,
//! and one-shot operation integrity"): the sample as a value of the global's declared type, the
//! reverse of the projection by which the server publishes a variable ([`super::map_iec_value`]).

use std::fmt::Display;

use trust_runtime_core::io_image::IoEnumBinding;
use trust_runtime_core::native::image::type_kind as kind;
use trust_runtime_core::native::memory::TypeShape;

use crate::value::Value;

/// `sample`, a value as the client reads it from the node, as a value of the type `shape`, whose
/// names and numbers `enumeration` holds for an enumeration. A sample that is a value of the type
/// already stays as it is.
///
/// # Errors
///
/// The reason, for a sample that the type has no value for.
pub(super) fn declared_value(
    sample: Value,
    shape: &TypeShape,
    enumeration: Option<&IoEnumBinding>,
) -> Result<Value, String> {
    let kind = match (shape, sample) {
        (TypeShape::Text { wide: true, .. }, Value::String(text)) => {
            return Ok(Value::WString(text.to_string()));
        }
        (TypeShape::Enumeration { name, .. }, Value::String(text)) => {
            return enumeration
                .and_then(|enumeration| enumeration.value_named(&text))
                .ok_or_else(|| format!("'{}' is no value of {name}", start_of(&text)));
        }
        (TypeShape::Elementary(kind) | TypeShape::Subrange(kind), sample) => (*kind, sample),
        (_, sample) => return Ok(sample),
    };
    match kind {
        (kind::SINT, Value::Int(number)) => narrowed(number, "SINT", Value::SInt),
        (kind::USINT, Value::UInt(number)) => narrowed(number, "USINT", Value::USInt),
        (kind::BYTE, Value::UInt(number)) => narrowed(number, "BYTE", Value::Byte),
        (kind::BYTE, Value::USInt(number)) => Ok(Value::Byte(number)),
        (kind::WORD, Value::UInt(number)) => Ok(Value::Word(number)),
        (kind::DWORD, Value::UDInt(number)) => Ok(Value::DWord(number)),
        (kind::LWORD, Value::ULInt(number)) => Ok(Value::LWord(number)),
        (kind::CHAR, Value::String(text)) => character(&text, "CHAR", Value::Char),
        (kind::WCHAR, Value::String(text)) => character(&text, "WCHAR", Value::WChar),
        (_, sample) => Ok(sample),
    }
}

/// `number` as the value that `value` makes of a number that the type `name` holds.
fn narrowed<N: Copy + Display, T: TryFrom<N>>(
    number: N,
    name: &str,
    value: fn(T) -> Value,
) -> Result<Value, String> {
    T::try_from(number)
        .map(value)
        .map_err(|_| format!("{number} is no value of {name}"))
}

/// The one character of `text` as the value that `value` makes of a code that the type `name`
/// holds.
fn character<T: TryFrom<u32>>(
    text: &str,
    name: &str,
    value: fn(T) -> Value,
) -> Result<Value, String> {
    let mut characters = text.chars();
    match (characters.next(), characters.next()) {
        (Some(one), None) => T::try_from(u32::from(one)).ok().map(value),
        _ => None,
    }
    .ok_or_else(|| format!("'{}' is no value of {name}", start_of(text)))
}

/// The first characters of `text`, as many as a message shows.
fn start_of(text: &str) -> &str {
    text.char_indices()
        .nth(40)
        .map_or(text, |(end, _)| &text[..end])
}

#[cfg(test)]
mod tests;
