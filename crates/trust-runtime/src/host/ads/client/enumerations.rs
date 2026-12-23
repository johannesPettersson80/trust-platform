//! A point on a global of an enumeration, or of an array of one (specification 11, "ADS client
//! configuration and activation"): the device exchanges the number of the enumeration's value in
//! the point's integer type, the program the value itself.

use trust_ads_core::{ads_bytes_from_value, value_from_ads_bytes, AdsDataTypeDescriptor};
use trust_runtime_core::io_image::IoEnumBinding;

use crate::value::{ArrayValue, Value};

/// What the program gets for `number`, which the device gave for a point of the type `point`: the
/// value that `enumeration` declares for it, for an array in each element. The bits of the number
/// decide, since the point's type and the enumeration's base may differ in their sign.
///
/// # Errors
///
/// The reason, for a number that `enumeration` does not declare.
pub(super) fn program_value(
    point: &AdsDataTypeDescriptor,
    enumeration: &IoEnumBinding,
    number: &Value,
) -> Result<Value, String> {
    if let Value::Array(numbers) = number {
        let values = numbers.elements().iter();
        return values
            .map(|number| program_value(point, enumeration, number))
            .collect::<Result<_, _>>()
            .map(|values| array(values, numbers));
    }
    let bytes = ads_bytes_from_value(&scalar(point), number).map_err(|error| error.to_string())?;
    let negative = bytes.last().is_some_and(|byte| *byte >= 0x80);
    let reading = |fill: u8| {
        let mut word = [fill; 8];
        for (to, from) in word.iter_mut().zip(&bytes) {
            *to = *from;
        }
        i64::from_le_bytes(word)
    };
    let (signed, unsigned) = (reading(if negative { 0xFF } else { 0 }), reading(0));
    enumeration
        .value_of(signed)
        .or_else(|| enumeration.value_of(unsigned))
        .ok_or_else(|| {
            let given = match number {
                Value::SInt(_) | Value::Int(_) | Value::DInt(_) | Value::LInt(_) => signed,
                _ => unsigned,
            };
            format!("{given} is no value of {}", enumeration.type_name)
        })
}

/// What the device gets for the program's `value` of a point of the type `point`: the number of an
/// enumeration's value, for an array in each element. A value that the point's type cannot give
/// stays as it is, and the worker refuses it.
pub(super) fn device_value(point: &AdsDataTypeDescriptor, value: &Value) -> Value {
    match value {
        Value::Array(values) => {
            let numbers = values.elements().iter();
            array(
                numbers.map(|value| device_value(point, value)).collect(),
                values,
            )
        }
        Value::Enum(held) => {
            let scalar = scalar(point);
            let bytes = held.numeric_value().to_le_bytes();
            scalar
                .byte_len()
                .and_then(|width| value_from_ads_bytes(&scalar, &bytes[..width.min(bytes.len())]))
                .unwrap_or_else(|_| value.clone())
        }
        other => other.clone(),
    }
}

/// An array of `elements` with the bounds of `like`.
fn array(elements: Vec<Value>, like: &ArrayValue) -> Value {
    Value::Array(Box::new(ArrayValue::from_canonical_parts(
        elements,
        like.dimensions().to_vec(),
    )))
}

/// The type of one element of `point`.
fn scalar(point: &AdsDataTypeDescriptor) -> AdsDataTypeDescriptor {
    AdsDataTypeDescriptor::scalar(point.source_name.as_str(), point.iec_type)
}

#[cfg(test)]
mod tests;
