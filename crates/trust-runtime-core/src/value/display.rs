//! User-facing runtime value formatting.

use super::Value;
use crate::datetime::{civil_from_days, NANOS_PER_DAY};
use alloc::{
    format,
    string::{String, ToString},
};
use core::fmt::Write as _;

/// Format a runtime value for user-visible diagnostics, tests, and debug output.
#[must_use]
pub fn format_user_value(value: &Value) -> String {
    match value {
        Value::Bool(value) => {
            if *value {
                "TRUE".to_string()
            } else {
                "FALSE".to_string()
            }
        }
        Value::SInt(value) => value.to_string(),
        Value::Int(value) => value.to_string(),
        Value::DInt(value) => value.to_string(),
        Value::LInt(value) => value.to_string(),
        Value::USInt(value) => value.to_string(),
        Value::UInt(value) => value.to_string(),
        Value::UDInt(value) => value.to_string(),
        Value::ULInt(value) => value.to_string(),
        Value::Real(value) => super::float_text::real(f64::from(*value)),
        Value::LReal(value) => super::float_text::real(*value),
        Value::Byte(value) => value.to_string(),
        Value::Word(value) => value.to_string(),
        Value::DWord(value) => value.to_string(),
        Value::LWord(value) => value.to_string(),
        Value::Time(value) => format_duration("T", value.as_nanos()),
        Value::LTime(value) => format_duration("LT", value.as_nanos()),
        Value::Date(value) => format!("D#{}", date_text(value.ticks().div_euclid(MILLIS.per_day))),
        Value::LDate(value) => format!("LD#{}", date_text(value.nanos().div_euclid(NANOS.per_day))),
        Value::Tod(value) => format!("TOD#{}", time_of_day_text(value.ticks(), MILLIS)),
        Value::LTod(value) => format!("LTOD#{}", time_of_day_text(value.nanos(), NANOS)),
        Value::Dt(value) => format!("DT#{}", date_time_text(value.ticks(), MILLIS)),
        Value::Ldt(value) => format!("LDT#{}", date_time_text(value.nanos(), NANOS)),
        Value::String(value) => quote_st_string(value.as_str()),
        Value::WString(value) => format!("W{}", quote_st_string(value)),
        Value::Char(value) => quote_st_string(&char::from(*value).to_string()),
        Value::WChar(value) => {
            let ch = char::from_u32((*value).into()).unwrap_or('?');
            format!("W{}", quote_st_string(&ch.to_string()))
        }
        Value::Array(value) => format!("[{}]", value.elements().len()),
        Value::Struct(value) => format!("{} {{...}}", value.type_name()),
        Value::Enum(value) => format!("{}::{}", value.type_name(), value.variant_name()),
        Value::Reference(Some(_)) => "REF".to_string(),
        Value::Reference(None) => "NULL_REF".to_string(),
        Value::Instance(_) => "Instance".to_string(),
        Value::Null => "NULL".to_string(),
    }
}

/// The Structured Text literal of `value`, as IEC 61131-3 writes one (Tables 5 to 8, §6.4.4.2), for
/// every type a screen passes to a method (specification 39 §21.2): a boolean, an integer or a bit
/// string in decimal, a real with its decimal point, a duration, a text in single quotes or a
/// double-byte one in double quotes with their `$` combinations, and an enumeration's value after
/// its type's own name and `#`. `None` for a real that is not finite, which no literal spells, and
/// for the types a screen does not pass, such as a date or a structure. A cycle trace records a
/// screen's method inputs as these literals (specification 48 Appendix C, C.6).
#[must_use]
pub fn st_literal(value: &Value) -> Option<String> {
    Some(match value {
        Value::Bool(_)
        | Value::SInt(_)
        | Value::Int(_)
        | Value::DInt(_)
        | Value::LInt(_)
        | Value::USInt(_)
        | Value::UInt(_)
        | Value::UDInt(_)
        | Value::ULInt(_)
        | Value::Byte(_)
        | Value::Word(_)
        | Value::DWord(_)
        | Value::LWord(_) => format_user_value(value),
        Value::Real(real) => real_literal(f64::from(*real))?,
        Value::LReal(real) => real_literal(*real)?,
        Value::Time(duration) => format_duration("T", duration.as_nanos()),
        Value::LTime(duration) => format_duration("LT", duration.as_nanos()),
        Value::String(text) => text_literal(text, false),
        Value::WString(text) => text_literal(text, true),
        // `Enum_Value` (§6.4.4.2): the type's name is an identifier, which no namespace qualifies.
        Value::Enum(value) if !value.variant_name().is_empty() => {
            let own_name = value.type_name().rsplit('.').next().unwrap_or_default();
            format!("{own_name}#{}", value.variant_name())
        }
        _ => return None,
    })
}

/// A real literal: expanded decimal digits, always with the decimal point that tells a real from an
/// integer (`4000.0`); none for a value that is not finite.
fn real_literal(value: f64) -> Option<String> {
    value.is_finite().then(|| super::float_text::real(value))
}

/// A text literal (Table 6): a single-byte one in single quotes, a double-byte one (`wide`) in
/// double quotes, with `$$`, `$N`, `$R`, `$T`, `$P` and `$` before its own quote, and the code of
/// another control character, which a literal may not hold as it is, in two hexadecimal digits, or
/// four in a double-byte one.
fn text_literal(text: &str, wide: bool) -> String {
    let quote = if wide { '"' } else { '\'' };
    let mut literal = String::with_capacity(text.len() + 2);
    literal.push(quote);
    for character in text.chars() {
        match character {
            '$' => literal.push_str("$$"),
            '\n' => literal.push_str("$N"),
            '\r' => literal.push_str("$R"),
            '\t' => literal.push_str("$T"),
            '\u{000C}' => literal.push_str("$P"),
            _ if character == quote => {
                literal.push('$');
                literal.push(quote);
            }
            control if control.is_ascii_control() => {
                let code = u32::from(control);
                let _ = if wide {
                    write!(literal, "${code:04X}")
                } else {
                    write!(literal, "${code:02X}")
                };
            }
            other => literal.push(other),
        }
    }
    literal.push(quote);
    literal
}

/// The ticks in a second and in a day, and the digits of the second's fraction: the milliseconds of
/// the default `DateTimeProfile` from `D#1970-01-01` (specification 10) for `DATE`, `TOD` and `DT`,
/// the nanoseconds of `LDATE`, `LTOD` and `LDT`.
#[derive(Clone, Copy)]
struct Resolution {
    per_second: u64,
    per_day: i64,
    digits: usize,
}

const MILLIS: Resolution = Resolution {
    per_second: 1_000,
    per_day: 86_400_000,
    digits: 3,
};
const NANOS: Resolution = Resolution {
    per_second: 1_000_000_000,
    per_day: NANOS_PER_DAY,
    digits: 9,
};

/// `YYYY-MM-DD` of `days` since 1970-01-01, the date part of an IEC 61131-3 literal (Table 9).
fn date_text(days: i64) -> String {
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}")
}

/// `hh:mm:ss.f` of `ticks` since midnight, the time of day of an IEC 61131-3 literal (Table 9), with
/// every digit of the resolution's fraction. A time of day outside one day, which the arithmetic
/// allows (specification 07 §9), keeps its hours past 23 or a leading minus sign, so that the text
/// still says the stored value: `25:00:00.000`, `-01:00:00.000`.
fn time_of_day_text(ticks: i64, resolution: Resolution) -> String {
    let sign = if ticks < 0 { "-" } else { "" };
    let magnitude = ticks.unsigned_abs();
    let seconds = magnitude / resolution.per_second;
    let fraction = magnitude % resolution.per_second;
    format!(
        "{sign}{:02}:{:02}:{:02}.{fraction:0digits$}",
        seconds / 3_600,
        seconds / 60 % 60,
        seconds % 60,
        digits = resolution.digits
    )
}

/// `YYYY-MM-DD-hh:mm:ss.f` of `ticks` since 1970-01-01-00:00:00, a date and time of an IEC 61131-3
/// literal (Table 9); an instant before the epoch reads as its own day and time of day.
fn date_time_text(ticks: i64, resolution: Resolution) -> String {
    format!(
        "{}-{}",
        date_text(ticks.div_euclid(resolution.per_day)),
        time_of_day_text(ticks.rem_euclid(resolution.per_day), resolution)
    )
}

fn format_duration(prefix: &str, nanos: i64) -> String {
    if nanos % 1_000_000_000 == 0 {
        return format!("{prefix}#{}s", nanos / 1_000_000_000);
    }
    if nanos % 1_000_000 == 0 {
        return format!("{prefix}#{}ms", nanos / 1_000_000);
    }
    if nanos % 1_000 == 0 {
        return format!("{prefix}#{}us", nanos / 1_000);
    }
    format!("{prefix}#{nanos}ns")
}

fn quote_st_string(value: &str) -> String {
    format!("'{}'", value.replace('$', "$$").replace('\'', "$'"))
}
