use super::*;

use std::sync::Arc;

use crate::memory::{InstanceId, MemoryLocation};
use crate::value::{
    ArrayValue, DateTimeValue, DateValue, Duration, EnumValue, LDateTimeValue, LDateValue,
    LTimeOfDayValue, RefPath, StructValue, TimeOfDayValue, ValueRef,
};
use indexmap::IndexMap;

#[test]
fn booleans_use_structured_text_keywords() {
    assert_eq!(format_user_value(&Value::Bool(true)), "TRUE");
    assert_eq!(format_user_value(&Value::Bool(false)), "FALSE");
}

#[test]
fn every_integer_and_bit_string_tag_uses_unprefixed_decimal_text() {
    let cases = [
        (Value::SInt(-8), "-8"),
        (Value::Int(-16), "-16"),
        (Value::DInt(-32), "-32"),
        (Value::LInt(-64), "-64"),
        (Value::USInt(8), "8"),
        (Value::UInt(16), "16"),
        (Value::UDInt(32), "32"),
        (Value::ULInt(64), "64"),
        (Value::Byte(255), "255"),
        (Value::Word(65_535), "65535"),
        (Value::DWord(4_000_000_000), "4000000000"),
        (Value::LWord(9_000_000_000), "9000000000"),
    ];

    for (value, expected) in cases {
        assert_eq!(format_user_value(&value), expected);
    }
}

#[test]
fn real_values_keep_fractional_identity_for_integral_values() {
    let cases = [
        (Value::Real(1.0), "1.0"),
        (Value::Real(-2.0), "-2.0"),
        (Value::Real(1.25), "1.25"),
        (Value::LReal(3.0), "3.0"),
        (Value::LReal(-4.5), "-4.5"),
    ];

    for (value, expected) in cases {
        assert_eq!(format_user_value(&value), expected);
    }
}

#[test]
fn duration_formatter_chooses_shortest_exact_unit_and_preserves_sign() {
    let cases = [
        ("T", 0, "T#0s"),
        ("T", 2_000_000_000, "T#2s"),
        ("T", 1_500_000_000, "T#1500ms"),
        ("T", 1_500_000, "T#1500us"),
        ("T", 1_500, "T#1500ns"),
        ("T", -2_000_000_000, "T#-2s"),
        ("LT", -1_500_000, "LT#-1500us"),
    ];

    for (prefix, nanos, expected) in cases {
        let duration = Duration::from_nanos(nanos);
        let value = match prefix {
            "T" => Value::Time(duration),
            "LT" => Value::LTime(duration),
            _ => panic!("unexpected duration prefix"),
        };
        assert_eq!(format_user_value(&value), expected);
    }
}

#[test]
fn time_and_ltime_use_distinct_prefixes_with_same_exact_unit_policy() {
    assert_eq!(
        format_user_value(&Value::Time(Duration::from_millis(250))),
        "T#250ms"
    );
    assert_eq!(
        format_user_value(&Value::LTime(Duration::from_nanos(250))),
        "LT#250ns"
    );
}

/// Dates and times read as IEC 61131-3 literals (Table 9; specification 07, the assertion messages
/// under Non-IEC Extensions), from ticks worked
/// out by hand: 2026-07-01 is day 20 635 after 1970-01-01 (56 years with 14 leap days to
/// 2026-01-01, then 181 days), so its midnight is 1 782 864 000 000 ms, and 19:31:00 adds
/// 70 260 000 ms; 13 078 374 ms after midnight is 03:37:58.374. Catches the raw ticks this text
/// used to show, such as `TOD#13078374`, and a fraction that loses its leading zeros.
#[test]
fn calendar_families_render_iec_literals() {
    let cases = [
        (Value::Date(DateValue::new(0)), "D#1970-01-01"),
        (
            Value::Date(DateValue::new(1_782_864_000_000)),
            "D#2026-07-01",
        ),
        (
            Value::LDate(LDateValue::new(1_782_864_000_000_000_000)),
            "LD#2026-07-01",
        ),
        (
            Value::Tod(TimeOfDayValue::new(13_078_374)),
            "TOD#03:37:58.374",
        ),
        (
            Value::LTod(LTimeOfDayValue::new(13_078_374_000_001)),
            "LTOD#03:37:58.374000001",
        ),
        (
            Value::Dt(DateTimeValue::new(1_782_934_260_000)),
            "DT#2026-07-01-19:31:00.000",
        ),
        (
            Value::Ldt(LDateTimeValue::new(1_782_934_260_000_000_001)),
            "LDT#2026-07-01-19:31:00.000000001",
        ),
    ];

    for (value, expected) in cases {
        assert_eq!(format_user_value(&value), expected);
    }
}

/// A time of day past a day or below midnight, which the date and time arithmetic yields
/// (specification 07 §9), and instants before the epoch still read as the stored value: 25 h,
/// minus 1 h, minus 1 ms, and the day and the millisecond before 1970-01-01. Catches hours folded
/// into one day and a sign lost or placed inside the seconds.
#[test]
fn calendar_values_outside_one_day_or_before_the_epoch_read_exactly() {
    let cases = [
        (
            Value::Tod(TimeOfDayValue::new(90_000_000)),
            "TOD#25:00:00.000",
        ),
        (
            Value::Tod(TimeOfDayValue::new(-3_600_000)),
            "TOD#-01:00:00.000",
        ),
        (Value::Tod(TimeOfDayValue::new(-1)), "TOD#-00:00:00.001"),
        (Value::Date(DateValue::new(-86_400_000)), "D#1969-12-31"),
        (
            Value::Dt(DateTimeValue::new(-1)),
            "DT#1969-12-31-23:59:59.999",
        ),
    ];

    for (value, expected) in cases {
        assert_eq!(format_user_value(&value), expected);
    }
}

#[test]
fn structured_text_string_quoting_escapes_dollars_and_quotes_in_order() {
    assert_eq!(format_user_value(&Value::String("plain".into())), "'plain'");
    assert_eq!(
        format_user_value(&Value::String("pump$'a".into())),
        "'pump$$$'a'"
    );
    assert_eq!(format_user_value(&Value::String("$$".into())), "'$$$$'");
    assert_eq!(format_user_value(&Value::String("''".into())), "'$'$''");
}

#[test]
fn narrow_and_wide_strings_use_same_payload_escaping_with_distinct_prefix() {
    assert_eq!(format_user_value(&Value::String("a$'b".into())), "'a$$$'b'");
    assert_eq!(
        format_user_value(&Value::WString("a$'b".into())),
        "W'a$$$'b'"
    );
}

#[test]
fn char_and_wchar_render_quoted_scalars_and_invalid_wchar_is_question_mark() {
    assert_eq!(format_user_value(&Value::Char(b'A')), "'A'");
    assert_eq!(format_user_value(&Value::Char(b'\'')), "'$''");
    assert_eq!(format_user_value(&Value::WChar('Ω' as u16)), "W'Ω'");
    assert_eq!(format_user_value(&Value::WChar(0xD800)), "W'?'");
}

#[test]
fn array_structure_and_enum_render_stable_summary_identity() {
    let array = Value::Array(Box::new(
        ArrayValue::from_untyped_parts(
            vec![Value::Int(1), Value::Int(2), Value::Int(3)],
            vec![(5, 7)],
        )
        .expect("array"),
    ));
    let structure = Value::Struct(Arc::new(StructValue::from_untyped_parts(
        "PumpState".into(),
        IndexMap::from([("running".into(), Value::Bool(true))]),
    )));
    let enumeration = Value::Enum(Box::new(EnumValue::from_canonical_parts(
        "Mode".into(),
        "Automatic".into(),
        2,
    )));

    assert_eq!(format_user_value(&array), "[3]");
    assert_eq!(format_user_value(&structure), "PumpState {...}");
    assert_eq!(format_user_value(&enumeration), "Mode::Automatic");
}

#[test]
fn reference_instance_and_null_states_have_nonaddress_diagnostic_text() {
    let reference = ValueRef {
        location: MemoryLocation::Global,
        offset: 99,
        generation: crate::memory::Generation::FIRST,
        path: RefPath::new(),
    };

    assert_eq!(format_user_value(&Value::Reference(Some(reference))), "REF");
    assert_eq!(format_user_value(&Value::Reference(None)), "NULL_REF");
    assert_eq!(
        format_user_value(&Value::Instance(InstanceId(42))),
        "Instance"
    );
    assert_eq!(format_user_value(&Value::Null), "NULL");
}

#[test]
fn user_value_text_never_leaks_rust_enum_constructor_names() {
    let values = [
        Value::Bool(true),
        Value::SInt(1),
        Value::Int(2),
        Value::DInt(3),
        Value::LInt(4),
        Value::USInt(5),
        Value::UInt(6),
        Value::UDInt(7),
        Value::ULInt(8),
        Value::Real(9.0),
        Value::LReal(10.0),
        Value::Byte(11),
        Value::Word(12),
        Value::DWord(13),
        Value::LWord(14),
        Value::String("text".into()),
        Value::WString("wide".into()),
        Value::Char(b'A'),
        Value::WChar(b'B' as u16),
        Value::Reference(None),
        Value::Instance(InstanceId(1)),
        Value::Null,
    ];

    for value in values {
        let text = format_user_value(&value);
        for implementation_name in [
            "Bool(",
            "Int(",
            "Real(",
            "String(",
            "Reference(",
            "Instance(",
        ] {
            assert!(!text.contains(implementation_name), "{text}");
        }
    }
}
