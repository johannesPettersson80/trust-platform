//! A point's value between the program and the CPU's bytes (specification 51 §4 item 4): the
//! program's global of the point's type, and the bytes S7 keeps big-endian. The layout is
//! `trust-s7`'s; this module only turns the runtime's `Value` into the crate's scalar and back.

use smol_str::SmolStr;
use trust_runtime_core::native::image::type_kind;
use trust_runtime_core::native::memory::TypeShape;
use trust_s7::point::{PointType, Scalar};

use crate::value::{Duration, Value};

/// The bytes that the CPU holds for `value`, the value of a global of `ty`; none for a value of
/// another kind than the type's.
pub(crate) fn encode(ty: PointType, value: &Value) -> Option<Vec<u8>> {
    let characters;
    let scalar = match (ty, value) {
        (PointType::Bool, Value::Bool(bit)) => Scalar::Bool(*bit),
        (PointType::Byte, Value::Byte(number)) | (PointType::USInt, Value::USInt(number)) => {
            Scalar::Unsigned(u64::from(*number))
        }
        (PointType::Char, Value::Char(character)) => Scalar::Unsigned(u64::from(*character)),
        (PointType::SInt, Value::SInt(number)) => Scalar::Signed(i64::from(*number)),
        (PointType::Word, Value::Word(number)) | (PointType::UInt, Value::UInt(number)) => {
            Scalar::Unsigned(u64::from(*number))
        }
        (PointType::Int, Value::Int(number)) => Scalar::Signed(i64::from(*number)),
        (PointType::DWord, Value::DWord(number)) | (PointType::UDInt, Value::UDInt(number)) => {
            Scalar::Unsigned(u64::from(*number))
        }
        (PointType::DInt, Value::DInt(number)) => Scalar::Signed(i64::from(*number)),
        (PointType::Real, Value::Real(number)) => Scalar::Real(*number),
        (PointType::Time, Value::Time(time)) => Scalar::Signed(time.as_millis()),
        (PointType::LWord, Value::LWord(number)) | (PointType::ULInt, Value::ULInt(number)) => {
            Scalar::Unsigned(*number)
        }
        (PointType::LInt, Value::LInt(number)) => Scalar::Signed(*number),
        (PointType::LReal, Value::LReal(number)) => Scalar::LReal(*number),
        (PointType::String(_), Value::String(text)) => {
            characters = latin1(text);
            Scalar::Text(&characters)
        }
        _ => return None,
    };
    let mut bytes = vec![0; usize::from(ty.size())];
    ty.encode(scalar, &mut bytes).ok()?;
    Some(bytes)
}

/// The value of a global of `ty` that the CPU's `bytes` hold; none for another number of bytes
/// than the type's.
pub(crate) fn decode(ty: PointType, bytes: &[u8]) -> Option<Value> {
    Some(match (ty, ty.decode(bytes)?) {
        (PointType::Bool, Scalar::Bool(bit)) => Value::Bool(bit),
        (PointType::Byte, Scalar::Unsigned(number)) => Value::Byte(u8::try_from(number).ok()?),
        (PointType::USInt, Scalar::Unsigned(number)) => Value::USInt(u8::try_from(number).ok()?),
        (PointType::Char, Scalar::Unsigned(number)) => Value::Char(u8::try_from(number).ok()?),
        (PointType::SInt, Scalar::Signed(number)) => Value::SInt(i8::try_from(number).ok()?),
        (PointType::Word, Scalar::Unsigned(number)) => Value::Word(u16::try_from(number).ok()?),
        (PointType::UInt, Scalar::Unsigned(number)) => Value::UInt(u16::try_from(number).ok()?),
        (PointType::Int, Scalar::Signed(number)) => Value::Int(i16::try_from(number).ok()?),
        (PointType::DWord, Scalar::Unsigned(number)) => Value::DWord(u32::try_from(number).ok()?),
        (PointType::UDInt, Scalar::Unsigned(number)) => Value::UDInt(u32::try_from(number).ok()?),
        (PointType::DInt, Scalar::Signed(number)) => Value::DInt(i32::try_from(number).ok()?),
        (PointType::Real, Scalar::Real(number)) => Value::Real(number),
        (PointType::Time, Scalar::Signed(milliseconds)) => {
            Value::Time(Duration::from_millis(milliseconds))
        }
        (PointType::LWord, Scalar::Unsigned(number)) => Value::LWord(number),
        (PointType::ULInt, Scalar::Unsigned(number)) => Value::ULInt(number),
        (PointType::LInt, Scalar::Signed(number)) => Value::LInt(number),
        (PointType::LReal, Scalar::LReal(number)) => Value::LReal(number),
        (PointType::String(_), Scalar::Text(characters)) => Value::String(SmolStr::new(
            characters
                .iter()
                .map(|byte| char::from(*byte))
                .collect::<String>(),
        )),
        _ => return None,
    })
}

/// A string's characters as the CPU holds them, one byte each: those of Latin-1, ISO 8859-1,
/// which the first 256 characters of Unicode are, and `?` for any other character.
fn latin1(text: &str) -> Vec<u8> {
    text.chars()
        .map(|character| u8::try_from(u32::from(character)).unwrap_or(b'?'))
        .collect()
}

/// Whether a global of `shape` is a global of `ty` (§4 item 6): the same elementary type, or the
/// same `STRING[n]`.
pub(crate) fn matches_shape(ty: PointType, shape: &TypeShape) -> bool {
    match (ty, shape) {
        (
            PointType::String(capacity),
            TypeShape::Text {
                wide: false,
                capacity: declared,
            },
        ) => u32::from(capacity) == *declared,
        (_, TypeShape::Elementary(kind)) => kind_of(ty) == Some(*kind),
        _ => false,
    }
}

/// The kind of the type table (specification 44 §5.8) of the elementary type `ty` is; none for
/// `STRING[n]`, which has a shape of its own.
const fn kind_of(ty: PointType) -> Option<u32> {
    Some(match ty {
        PointType::Bool => type_kind::BOOL,
        PointType::Byte => type_kind::BYTE,
        PointType::SInt => type_kind::SINT,
        PointType::USInt => type_kind::USINT,
        PointType::Char => type_kind::CHAR,
        PointType::Word => type_kind::WORD,
        PointType::Int => type_kind::INT,
        PointType::UInt => type_kind::UINT,
        PointType::DWord => type_kind::DWORD,
        PointType::DInt => type_kind::DINT,
        PointType::UDInt => type_kind::UDINT,
        PointType::Real => type_kind::REAL,
        PointType::Time => type_kind::TIME,
        PointType::LWord => type_kind::LWORD,
        PointType::LInt => type_kind::LINT,
        PointType::ULInt => type_kind::ULINT,
        PointType::LReal => type_kind::LREAL,
        PointType::String(_) => return None,
    })
}

#[cfg(test)]
mod tests;
