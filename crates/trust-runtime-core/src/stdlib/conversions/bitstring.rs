use super::ConversionType;
use crate::error::RuntimeError;
use crate::value::Value;

use super::numeric::{signed_int_from_i64, unsigned_int_from_u64};

pub(super) fn convert_to_bit_string(
    value: &Value,
    dst: ConversionType,
    profile: super::ConversionProfile,
) -> Result<Value, RuntimeError> {
    let iec = profile == super::ConversionProfile::Iec;
    match value {
        Value::Byte(v) => bit_string_from_u64(*v as u64, dst),
        Value::Word(v) => bit_string_from_u64(*v as u64, dst),
        Value::DWord(v) => bit_string_from_u64(*v as u64, dst),
        Value::LWord(v) => bit_string_from_u64(*v, dst),
        Value::Char(v) => bit_string_from_u64(*v as u64, dst),
        Value::WChar(v) => bit_string_from_u64(*v as u64, dst),
        // Table 25 rows 49, 53, 54 and 57 to 59: the rightmost bytes of the target, "rest = 0".
        // The CODESYS rules extend the sign (docs/specs/07-standard-functions.md 2.10).
        Value::SInt(v) if iec => unsigned_to_bit_string(u64::from(*v as u8), dst),
        Value::Int(v) if iec => unsigned_to_bit_string(u64::from(*v as u16), dst),
        Value::DInt(v) if iec => unsigned_to_bit_string(u64::from(*v as u32), dst),
        Value::SInt(v) => integer_to_bit_string(*v as i64, dst),
        Value::Int(v) => integer_to_bit_string(*v as i64, dst),
        Value::DInt(v) => integer_to_bit_string(*v as i64, dst),
        Value::LInt(v) => integer_to_bit_string(*v, dst),
        Value::USInt(v) => unsigned_to_bit_string(*v as u64, dst),
        Value::UInt(v) => unsigned_to_bit_string(*v as u64, dst),
        Value::UDInt(v) => unsigned_to_bit_string(*v as u64, dst),
        Value::ULInt(v) => unsigned_to_bit_string(*v, dst),
        // IEC Table 25 binary transfers; the CODESYS profile converts the number
        // (docs/specs/07-standard-functions.md 2.10)
        Value::Real(v) if iec && dst == ConversionType::DWord => Ok(Value::DWord(v.to_bits())),
        Value::LReal(v) if iec && dst == ConversionType::LWord => Ok(Value::LWord(v.to_bits())),
        // vendor extension (docs/specs/07-standard-functions.md 2.9): other widths convert
        // the number, like REAL_TO_<unsigned> of the target width
        Value::Real(_) | Value::LReal(_) => {
            let unsigned = match dst {
                ConversionType::Byte => ConversionType::USInt,
                ConversionType::Word => ConversionType::UInt,
                ConversionType::DWord => ConversionType::UDInt,
                ConversionType::LWord => ConversionType::ULInt,
                _ => return Err(RuntimeError::TypeMismatch),
            };
            let int = super::numeric::convert_to_int(
                value,
                unsigned,
                super::ConversionMode::Round,
                profile,
            )?;
            convert_to_bit_string(&int, dst, profile)
        }
        Value::Time(duration) if dst == ConversionType::DWord => {
            // Spec 07 section 2.8: a negative value is rejected. The sign is tested on the
            // nanoseconds, since `as_millis` truncates toward zero and maps T#-1ns to 0 ms.
            if duration.as_nanos() < 0 {
                return Err(RuntimeError::Overflow);
            }
            let millis = duration.as_millis();
            let millis = u32::try_from(millis).map_err(|_| RuntimeError::Overflow)?;
            Ok(Value::DWord(millis))
        }
        // CODESYS TOD_TO_DWORD parity: the ms-of-day magnitude
        // (IEC_DEVIATIONS 2026-10-28).
        Value::Tod(tod) if dst == ConversionType::DWord => {
            let millis = tod.ticks();
            if millis < 0 {
                return Err(RuntimeError::Overflow);
            }
            let millis = u32::try_from(millis).map_err(|_| RuntimeError::Overflow)?;
            Ok(Value::DWord(millis))
        }
        Value::LTod(tod) if dst == ConversionType::DWord => {
            let millis = tod.nanos() / 1_000_000;
            if millis < 0 {
                return Err(RuntimeError::Overflow);
            }
            let millis = u32::try_from(millis).map_err(|_| RuntimeError::Overflow)?;
            Ok(Value::DWord(millis))
        }
        // Round 2 (IEC_DEVIATIONS 2026-11-06): under the CODESYS profile a
        // string converts with the one vendor parse rule and keeps the
        // destination's low-order bits: `TO_BYTE('300')` is `44`,
        // `TO_BYTE('123abc')` is `123`, `TO_BYTE('abc')` is `0`. WSTRING
        // stays out (the acceptance gate rejects it).
        Value::String(_) if !iec => {
            let unsigned = match dst {
                ConversionType::Byte => ConversionType::USInt,
                ConversionType::Word => ConversionType::UInt,
                ConversionType::DWord => ConversionType::UDInt,
                ConversionType::LWord => ConversionType::ULInt,
                _ => return Err(RuntimeError::TypeMismatch),
            };
            let int = super::numeric::convert_to_int(
                value,
                unsigned,
                super::ConversionMode::Round,
                profile,
            )?;
            convert_to_bit_string(&int, dst, profile)
        }
        _ => Err(RuntimeError::TypeMismatch),
    }
}

pub(super) fn bit_string_to_int(value: &Value, dst: ConversionType) -> Result<Value, RuntimeError> {
    let bits = bit_string_to_u64(value)?;
    let src_width = bit_width_from_value(value)?;
    let dst_width = int_width_from_type(dst)?;
    let masked = if dst_width >= src_width {
        bits
    } else {
        bits & mask_for(dst_width)
    };
    if super::util::is_signed_int_type(dst) {
        let signed = sign_extend(masked, dst_width)?;
        signed_int_from_i64(signed, dst)
    } else {
        unsigned_int_from_u64(masked, dst)
    }
}

pub(super) fn integer_to_bit_string(
    value: i64,
    dst: ConversionType,
) -> Result<Value, RuntimeError> {
    let width = bit_width_from_type(dst)?;
    let mask = mask_for(width);
    let bits = (value as u64) & mask;
    bit_string_from_u64(bits, dst)
}

pub(super) fn unsigned_to_bit_string(
    value: u64,
    dst: ConversionType,
) -> Result<Value, RuntimeError> {
    let width = bit_width_from_type(dst)?;
    let mask = mask_for(width);
    let bits = value & mask;
    bit_string_from_u64(bits, dst)
}

pub(super) fn bit_string_to_u64(value: &Value) -> Result<u64, RuntimeError> {
    match value {
        Value::Byte(v) => Ok(*v as u64),
        Value::Word(v) => Ok(*v as u64),
        Value::DWord(v) => Ok(*v as u64),
        Value::LWord(v) => Ok(*v),
        _ => Err(RuntimeError::TypeMismatch),
    }
}

pub(super) fn bit_string_from_u64(value: u64, dst: ConversionType) -> Result<Value, RuntimeError> {
    match dst {
        ConversionType::Byte => Ok(Value::Byte(value as u8)),
        ConversionType::Word => Ok(Value::Word(value as u16)),
        ConversionType::DWord => Ok(Value::DWord(value as u32)),
        ConversionType::LWord => Ok(Value::LWord(value)),
        _ => Err(RuntimeError::TypeMismatch),
    }
}

fn bit_width_from_value(value: &Value) -> Result<u32, RuntimeError> {
    match value {
        Value::Byte(_) => Ok(8),
        Value::Word(_) => Ok(16),
        Value::DWord(_) => Ok(32),
        Value::LWord(_) => Ok(64),
        _ => Err(RuntimeError::TypeMismatch),
    }
}

fn bit_width_from_type(ty: ConversionType) -> Result<u32, RuntimeError> {
    match ty {
        ConversionType::Byte => Ok(8),
        ConversionType::Word => Ok(16),
        ConversionType::DWord => Ok(32),
        ConversionType::LWord => Ok(64),
        _ => Err(RuntimeError::TypeMismatch),
    }
}

fn int_width_from_type(ty: ConversionType) -> Result<u32, RuntimeError> {
    match ty {
        ConversionType::SInt | ConversionType::USInt => Ok(8),
        ConversionType::Int | ConversionType::UInt => Ok(16),
        ConversionType::DInt | ConversionType::UDInt => Ok(32),
        ConversionType::LInt | ConversionType::ULInt => Ok(64),
        _ => Err(RuntimeError::TypeMismatch),
    }
}

fn mask_for(width: u32) -> u64 {
    if width >= 64 {
        u64::MAX
    } else {
        (1u64 << width) - 1
    }
}

fn sign_extend(value: u64, width: u32) -> Result<i64, RuntimeError> {
    if width == 64 {
        return Ok(value as i64);
    }
    let shift = 64 - width;
    let extended = ((value << shift) as i64) >> shift;
    Ok(extended)
}

#[cfg(test)]
mod width_tests {
    use super::*;

    #[test]
    fn signed_bit_patterns_keep_the_low_bits_at_every_destination_width() {
        for value in [
            i64::MIN,
            i64::MIN + 1,
            -65536,
            -256,
            -1,
            0,
            1,
            255,
            65535,
            i64::MAX,
        ] {
            for (dst, width) in [
                (ConversionType::Byte, 8),
                (ConversionType::Word, 16),
                (ConversionType::DWord, 32),
                (ConversionType::LWord, 64),
            ] {
                let expected = ((i128::from(value)) & i128::from(mask_for(width))) as u64;
                assert_eq!(
                    integer_to_bit_string(value, dst),
                    bit_string_from_u64(expected, dst)
                );
            }
        }
        assert_eq!(
            integer_to_bit_string(i64::MIN, ConversionType::Real),
            Err(RuntimeError::TypeMismatch)
        );
    }
}
