//! A point's value and the CPU's bytes (specification 51 §4 item 4), worked out by hand.

use trust_runtime_core::native::image::type_kind;
use trust_runtime_core::native::memory::TypeShape;

use super::*;

/// Each value turns into the bytes the CPU holds and back: 100.0 as a REAL is `42 C8 00 00` (sign 0,
/// exponent 133 = 0x85, mantissa 0x480000: 0x42C80000), -2 as an INT `FF FE`, 1.5 s as a TIME
/// 1,500 ms `00 00 05 DC`, and a BOOL one byte, 1. Catches a little-endian value, which would
/// write the bytes the other way round, and a TIME in nanoseconds.
#[test]
fn a_value_is_the_cpus_big_endian_bytes() {
    let cases = [
        (
            PointType::Real,
            Value::Real(100.0),
            vec![0x42, 0xC8, 0x00, 0x00],
        ),
        (PointType::Int, Value::Int(-2), vec![0xFF, 0xFE]),
        (
            PointType::Time,
            Value::Time(Duration::from_millis(1_500)),
            vec![0x00, 0x00, 0x05, 0xDC],
        ),
        (PointType::Bool, Value::Bool(true), vec![0x01]),
        (PointType::Bool, Value::Bool(false), vec![0x00]),
        (PointType::Word, Value::Word(0xBEEF), vec![0xBE, 0xEF]),
        (PointType::DInt, Value::DInt(-1), vec![0xFF; 4]),
        (
            PointType::LReal,
            Value::LReal(1.5),
            vec![0x3F, 0xF8, 0, 0, 0, 0, 0, 0],
        ),
        (PointType::SInt, Value::SInt(-128), vec![0x80]),
        (PointType::Char, Value::Char(b'A'), vec![0x41]),
        (PointType::ULInt, Value::ULInt(u64::MAX), vec![0xFF; 8]),
    ];
    for (ty, value, bytes) in cases {
        assert_eq!(
            encode(ty, &value).as_deref(),
            Some(bytes.as_slice()),
            "{ty}"
        );
        assert_eq!(decode(ty, &bytes), Some(value), "{ty}");
    }
}

/// S7's `STRING[8]` holds its declared length, its current length and the characters, then zeros:
/// "Pump" is `08 04 'P' 'u' 'm' 'p' 00 00 00 00`. A character beyond Latin-1 is written as `?`,
/// and one of Latin-1 as its one byte, so the CPU never receives UTF-8's two bytes for it.
#[test]
fn a_string_is_the_cpus_string_in_latin_1() {
    let ty = PointType::String(8);
    let pump = Value::String("Pump".into());
    let bytes = [8, 4, b'P', b'u', b'm', b'p', 0, 0, 0, 0];
    assert_eq!(encode(ty, &pump).as_deref(), Some(&bytes[..]));
    assert_eq!(decode(ty, &bytes), Some(pump));
    let accented = encode(ty, &Value::String("Ä€".into())).unwrap();
    assert_eq!(&accented[..4], &[8, 2, 0xC4, b'?']);
    assert_eq!(
        decode(ty, &accented),
        Some(Value::String(SmolStr::new("Ä?")))
    );
}

/// A value of another kind than the point's type is none, and so are bytes of another count: a
/// global of another type must never reach the CPU as bytes of the wrong width.
#[test]
fn a_value_of_another_kind_or_length_is_none() {
    assert_eq!(encode(PointType::Real, &Value::Int(1)), None);
    assert_eq!(encode(PointType::Int, &Value::UInt(1)), None);
    assert_eq!(encode(PointType::Bool, &Value::Byte(1)), None);
    assert_eq!(decode(PointType::Real, &[0, 0, 0]), None);
    assert_eq!(decode(PointType::Int, &[0, 0, 0]), None);
    assert_eq!(decode(PointType::String(4), &[4, 1, b'a']), None);
}

/// §4 item 6: a global fits the point when its type is the point's, and a `STRING[n]` when its
/// capacity is n.
#[test]
fn a_global_fits_a_point_of_its_own_type() {
    let elementary = |kind| TypeShape::Elementary(kind);
    assert!(matches_shape(PointType::Real, &elementary(type_kind::REAL)));
    assert!(!matches_shape(
        PointType::Real,
        &elementary(type_kind::LREAL)
    ));
    assert!(!matches_shape(PointType::Int, &elementary(type_kind::UINT)));
    assert!(matches_shape(PointType::Time, &elementary(type_kind::TIME)));
    assert!(matches_shape(PointType::Char, &elementary(type_kind::CHAR)));
    let text = |capacity| TypeShape::Text {
        wide: false,
        capacity,
    };
    assert!(matches_shape(PointType::String(40), &text(40)));
    assert!(!matches_shape(PointType::String(40), &text(80)));
    assert!(!matches_shape(PointType::Byte, &text(40)));
    assert!(!matches_shape(
        PointType::String(8),
        &TypeShape::Text {
            wide: true,
            capacity: 8
        }
    ));
    assert!(!matches_shape(PointType::Real, &TypeShape::Other));
}
