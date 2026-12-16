//! Specification 50 §4 item 2: which globals take which tags, and how a value lies over bytes.

use smol_str::SmolStr;
use trust_enip::logix::{code, DataType};
use trust_runtime_core::native::image::type_kind;
use trust_runtime_core::native::memory::TypeShape;

use super::super::layout::{is_finite, Layout};
use crate::value::{ArrayValue, Value};

fn scalar(kind: u32) -> Layout {
    Layout::of(&TypeShape::Elementary(kind)).expect("a type a point takes")
}

fn array_of(kind: u32, low: i64, high: i64) -> Layout {
    Layout::of(&TypeShape::Array {
        element: Box::new(TypeShape::Elementary(kind)),
        dimensions: vec![(low, high)],
    })
    .expect("an array a point takes")
}

fn text(capacity: u32) -> Layout {
    Layout::of(&TypeShape::Text {
        wide: false,
        capacity,
    })
    .expect("a string a point takes")
}

fn atomic(code: u16) -> DataType {
    DataType::Atomic(code)
}

/// Catches a match that is too loose: the table says a signed and an unsigned type never match,
/// and neither do two widths, so a `DINT` global takes a `DINT` tag and nothing else, and says the
/// controller's type in words.
#[test]
fn a_signed_and_an_unsigned_type_and_two_widths_never_match() {
    let dint = scalar(type_kind::DINT);
    assert!(dint.check(atomic(code::DINT), 4).is_ok());
    for (found, bytes, words) in [
        (code::UDINT, 4, "UDINT"),
        (code::LINT, 8, "LINT"),
        (code::INT, 2, "INT"),
        (code::REAL, 4, "REAL"),
        (code::DWORD, 4, "DWORD"),
    ] {
        let mismatch = dint.check(atomic(found), bytes).expect_err(words);
        assert_eq!(mismatch.controller, words);
    }
    // A real is no integer, and an integer is no real, at the same width.
    let real = scalar(type_kind::REAL);
    assert!(real.check(atomic(code::REAL), 4).is_ok());
    assert!(real.check(atomic(code::DINT), 4).is_err());
    assert!(real.check(atomic(code::LREAL), 8).is_err());
}

/// Catches a bit string that takes only its own code: the table says the bit string of the same
/// width, or a signed or an unsigned integer of that width, the bits unchanged. A `WORD` takes
/// `WORD` `0xD2`, `INT` `0xC3` and `UINT` `0xC7`; not the width of a `DWORD`.
#[test]
fn a_bit_string_takes_the_integers_of_its_width_with_the_bits_unchanged() {
    let word = scalar(type_kind::WORD);
    for found in [code::WORD, code::INT, code::UINT] {
        assert!(word.check(atomic(found), 2).is_ok(), "{found:#x}");
    }
    assert!(word.check(atomic(code::DWORD), 4).is_err());
    assert!(word.check(atomic(code::DINT), 4).is_err());
    // INT -1 is the bits 16#FFFF, which a WORD global holds as they are.
    let wire = word.check(atomic(code::INT), 2).expect("takes");
    let value = word.decode(&wire, &[0xFF, 0xFF]).expect("decodes");
    assert!(matches!(value, Value::Word(0xFFFF)), "{value:?}");
    // and writes them back as the INT's two bytes.
    assert_eq!(
        word.encode(&wire, &Value::Word(0x8001)).unwrap(),
        [0x01, 0x80]
    );
}

/// Catches little-endian read the wrong way round, or a sign lost: hand-worked values. `DINT`
/// bytes `FE FF FF FF` are -2; `UDINT` `FF FF FF FF` is 4,294,967,295; the `REAL` 1.5 is
/// `16#3FC00000` (exponent 127, fraction .5), so the bytes `00 00 C0 3F`; the `LINT` -1 is eight
/// `FF`.
#[test]
fn values_lie_over_bytes_as_little_endian_numbers() {
    let cases: [(u32, DataType, Vec<u8>, Value); 4] = [
        (
            type_kind::DINT,
            atomic(code::DINT),
            vec![0xFE, 0xFF, 0xFF, 0xFF],
            Value::DInt(-2),
        ),
        (
            type_kind::UDINT,
            atomic(code::UDINT),
            vec![0xFF; 4],
            Value::UDInt(4_294_967_295),
        ),
        (
            type_kind::REAL,
            atomic(code::REAL),
            vec![0x00, 0x00, 0xC0, 0x3F],
            Value::Real(1.5),
        ),
        (
            type_kind::LINT,
            atomic(code::LINT),
            vec![0xFF; 8],
            Value::LInt(-1),
        ),
    ];
    for (kind, ty, bytes, expected) in cases {
        let layout = scalar(kind);
        let wire = layout.check(ty, bytes.len()).expect("takes");
        assert_eq!(layout.decode(&wire, &bytes).unwrap(), expected);
        assert_eq!(layout.encode(&wire, &expected).unwrap(), bytes);
    }
    // A BOOL is written as 16#FF or 0 and read as any byte but 0.
    let layout = scalar(type_kind::BOOL);
    let wire = layout.check(atomic(code::BOOL), 1).expect("takes");
    assert_eq!(layout.encode(&wire, &Value::Bool(true)).unwrap(), [0xFF]);
    assert_eq!(layout.encode(&wire, &Value::Bool(false)).unwrap(), [0x00]);
    assert_eq!(layout.decode(&wire, &[0x01]).unwrap(), Value::Bool(true));
    assert_eq!(layout.decode(&wire, &[0x00]).unwrap(), Value::Bool(false));
}

/// Catches an array that reads in the wrong order, or that loses its bounds: element `i` of
/// `ARRAY[1..3] OF INT` is the `i`th pair of bytes, and the bounds are the global's.
#[test]
fn an_array_reads_its_elements_in_order_with_the_globals_bounds() {
    let layout = array_of(type_kind::INT, 1, 3);
    assert_eq!(layout.request_elements(), 3);
    assert_eq!(layout.declared(), "ARRAY[..] OF INT");
    let wire = layout.check(atomic(code::INT), 6).expect("takes");
    let bytes = [0x01, 0x00, 0x02, 0x00, 0xFD, 0xFF];
    let Value::Array(array) = layout.decode(&wire, &bytes).unwrap() else {
        panic!("an array was due");
    };
    assert_eq!(array.dimensions(), [(1, 3)]);
    assert_eq!(
        array.elements(),
        [Value::Int(1), Value::Int(2), Value::Int(-3)]
    );
    // Too few bytes are refused, and say how many were due.
    let error = layout.decode(&wire, &bytes[..4]).expect_err("short");
    assert_eq!(error, "4 bytes came, 6 were due");
}

/// Catches a packing of `BOOL` arrays other than the specification's: element `i` is bit
/// `i mod 32` of `DWORD` `i / 32`, little-endian. In 64 elements, the bytes `05 00 00 80 | 01 00
/// 00 00` set elements 0 and 2 (bits 0 and 2 of the first), 31 (bit 31) and 32 (bit 0 of the
/// second `DWORD`).
#[test]
fn bool_arrays_are_packed_thirty_two_to_a_dword() {
    let layout = array_of(type_kind::BOOL, 0, 63);
    assert_eq!(layout.request_elements(), 2);
    let wire = layout.check(atomic(code::DWORD), 8).expect("takes");
    let bytes = [0x05, 0x00, 0x00, 0x80, 0x01, 0x00, 0x00, 0x00];
    let Value::Array(array) = layout.decode(&wire, &bytes).unwrap() else {
        panic!("an array was due");
    };
    let set: Vec<usize> = array
        .elements()
        .iter()
        .enumerate()
        .filter(|(_, element)| **element == Value::Bool(true))
        .map(|(index, _)| index)
        .collect();
    assert_eq!(set, [0, 2, 31, 32]);
    assert_eq!(layout.encode(&wire, &Value::Array(array)).unwrap(), bytes);
    // The controller's type must be DWORD: a BOOL array of the controller reads as those.
    assert!(layout.check(atomic(code::BOOL), 64).is_err());
    // 31 elements are no multiple of 32, which the configuration refuses at start.
    let refused = Layout::of(&TypeShape::Array {
        element: Box::new(TypeShape::Elementary(type_kind::BOOL)),
        dimensions: vec![(0, 30)],
    })
    .expect_err("31 booleans");
    assert!(refused.contains("multiple of 32"), "{refused}");
    assert!(refused.contains("holds 31"), "{refused}");
}

/// Catches a string that is not a length and its characters, cut at the wrong place or padded
/// with something else. Logix's `STRING` is 88 bytes: the length (`DINT`), 82 characters and two
/// pad bytes. Reading "Hello" (length 5) into `STRING[10]` gives "Hello"; a controller string of
/// 12 characters is cut to the global's 10; the byte `16#E9` is the character U+00E9 (ISO
/// 8859-1).
#[test]
fn a_string_is_a_length_and_its_characters() {
    let layout = text(10);
    let wire = layout
        .check(DataType::Structure(code::STRING_HANDLE), 88)
        .expect("takes");
    let mut bytes = vec![0u8; 88];
    bytes[..4].copy_from_slice(&5i32.to_le_bytes());
    bytes[4..9].copy_from_slice(b"Hello");
    assert_eq!(
        layout.decode(&wire, &bytes).unwrap(),
        Value::String(SmolStr::new("Hello"))
    );
    bytes[..4].copy_from_slice(&12i32.to_le_bytes());
    bytes[4..16].copy_from_slice(b"ABCDEFGHIJKL");
    assert_eq!(
        layout.decode(&wire, &bytes).unwrap(),
        Value::String(SmolStr::new("ABCDEFGHIJ"))
    );
    bytes[..4].copy_from_slice(&1i32.to_le_bytes());
    bytes[4] = 0xE9;
    assert_eq!(
        layout.decode(&wire, &bytes).unwrap(),
        Value::String(SmolStr::new("\u{e9}"))
    );
}

/// Catches a write that leaves old characters behind or writes a length that the controller's
/// string cannot hold: "Hi" is the length 2, "Hi" and zeros up to 88 bytes; a character that
/// ISO 8859-1 lacks is written as `?`; and a string of 100 characters is cut to the 82 that
/// Logix's `STRING` holds, never to 84, the bytes after the length.
#[test]
fn a_string_is_written_with_its_length_and_zeros() {
    let layout = text(255);
    let wire = layout
        .check(DataType::Structure(code::STRING_HANDLE), 88)
        .expect("takes");
    let bytes = layout
        .encode(&wire, &Value::String(SmolStr::new("Hi")))
        .unwrap();
    assert_eq!(bytes.len(), 88);
    assert_eq!(&bytes[..6], [2, 0, 0, 0, b'H', b'i']);
    assert!(bytes[6..].iter().all(|byte| *byte == 0));
    let bytes = layout
        .encode(&wire, &Value::String(SmolStr::new("\u{20ac}")))
        .unwrap();
    assert_eq!(&bytes[..5], [1, 0, 0, 0, b'?']);
    let long = "x".repeat(100);
    let bytes = layout
        .encode(&wire, &Value::String(SmolStr::new(long)))
        .unwrap();
    assert_eq!(bytes.len(), 88);
    assert_eq!(&bytes[..4], 82i32.to_le_bytes());
    assert!(bytes[4..86].iter().all(|byte| *byte == b'x'));
    assert_eq!(&bytes[86..], [0, 0]);
}

/// Catches a string type of the user's being refused, and a plain structure being taken for a
/// string: a structure whose bytes are a length and characters (here 24 bytes: a `DINT` and 20
/// characters) passes; one of 4 bytes (a length and no characters) does not; an elementary type
/// is no string.
#[test]
fn a_string_type_of_the_users_is_a_length_and_characters() {
    let layout = text(20);
    assert!(layout.check(DataType::Structure(0x1234), 24).is_ok());
    assert!(layout.check(DataType::Structure(0x1234), 4).is_err());
    assert!(layout.check(atomic(code::DINT), 4).is_err());
    // A global that is no string does not take the structure.
    assert!(scalar(type_kind::DINT)
        .check(DataType::Structure(code::STRING_HANDLE), 88)
        .is_err());
}

/// Catches a type with no Logix type being taken: the specification refuses a `WSTRING`, a
/// structure, an enumeration and an instance at start, naming the point, and an array of
/// arrays has no tag either.
#[test]
fn types_without_a_logix_type_are_refused_in_words() {
    let wide = Layout::of(&TypeShape::Text {
        wide: true,
        capacity: 10,
    })
    .expect_err("a WSTRING");
    assert!(wide.contains("WSTRING"), "{wide}");
    let other = Layout::of(&TypeShape::Other).expect_err("a structure");
    assert!(other.contains("structure"), "{other}");
    assert!(other.contains("each by its own point"), "{other}");
    let enumeration = Layout::of(&TypeShape::Enumeration {
        name: SmolStr::new("Colour"),
        size: 2,
    })
    .expect_err("an enumeration");
    assert!(enumeration.contains("enumeration"), "{enumeration}");
    let nested = Layout::of(&TypeShape::Array {
        element: Box::new(TypeShape::Array {
            element: Box::new(TypeShape::Elementary(type_kind::INT)),
            dimensions: vec![(0, 1)],
        }),
        dimensions: vec![(0, 1)],
    })
    .expect_err("an array of arrays");
    assert!(nested.contains("array of arrays"), "{nested}");
}

/// Catches a non-finite number passing as writable (§5 item 4): `NaN` and both infinities are
/// not finite, in a scalar or anywhere in an array; integers and finite numbers are.
#[test]
fn only_finite_numbers_are_finite() {
    assert!(!is_finite(&Value::Real(f32::NAN)));
    assert!(!is_finite(&Value::LReal(f64::INFINITY)));
    assert!(!is_finite(&Value::LReal(f64::NEG_INFINITY)));
    assert!(is_finite(&Value::Real(-0.5)));
    assert!(is_finite(&Value::DInt(7)));
    let array = |last: f32| {
        Value::Array(Box::new(ArrayValue::from_canonical_parts(
            vec![Value::Real(1.0), Value::Real(last)],
            vec![(0, 1)],
        )))
    };
    assert!(is_finite(&array(2.0)));
    assert!(!is_finite(&array(f32::NAN)));
    assert!(scalar(type_kind::REAL).is_float());
    assert!(!scalar(type_kind::DINT).is_float());
}
