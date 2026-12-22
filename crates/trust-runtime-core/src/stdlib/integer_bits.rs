//! The bit functions and operators on integers, as a program of the CODESYS profile may use them
//! in an initial value (specification 05 §4.3; specification 07 §4 and §5): an integer takes part by
//! its two's-complement bits. The compiled program follows the same rule in its own code.

use alloc::vec::Vec;

use crate::error::RuntimeError;
use crate::program_model::BinaryOp;
use crate::stdlib::helpers::{mask_for, to_u64};
use crate::value::Value;

/// The family of a type of integers or bit strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Family {
    Bits,
    Signed,
    Unsigned,
}

/// A value's bits, extended to 64 by its sign for a signed integer and by zeros for any other, and
/// its type.
#[derive(Debug, Clone, Copy)]
struct Operand {
    bits: u64,
    width: u32,
    family: Family,
}

impl Operand {
    fn of(value: &Value) -> Option<Self> {
        let (bits, width, family) = match *value {
            Value::Byte(value) => (u64::from(value), 8, Family::Bits),
            Value::Word(value) => (u64::from(value), 16, Family::Bits),
            Value::DWord(value) => (u64::from(value), 32, Family::Bits),
            Value::LWord(value) => (value, 64, Family::Bits),
            Value::USInt(value) => (u64::from(value), 8, Family::Unsigned),
            Value::UInt(value) => (u64::from(value), 16, Family::Unsigned),
            Value::UDInt(value) => (u64::from(value), 32, Family::Unsigned),
            Value::ULInt(value) => (value, 64, Family::Unsigned),
            Value::SInt(value) => (i64::from(value) as u64, 8, Family::Signed),
            Value::Int(value) => (i64::from(value) as u64, 16, Family::Signed),
            Value::DInt(value) => (i64::from(value) as u64, 32, Family::Signed),
            Value::LInt(value) => (value as u64, 64, Family::Signed),
            _ => return None,
        };
        Some(Self {
            bits,
            width,
            family,
        })
    }

    /// The low bits of `bits` as a value of the operand's type.
    fn with_bits(self, bits: u64) -> Value {
        match (self.family, self.width) {
            (Family::Bits, 8) => Value::Byte(bits as u8),
            (Family::Bits, 16) => Value::Word(bits as u16),
            (Family::Bits, 32) => Value::DWord(bits as u32),
            (Family::Bits, _) => Value::LWord(bits),
            (Family::Unsigned, 8) => Value::USInt(bits as u8),
            (Family::Unsigned, 16) => Value::UInt(bits as u16),
            (Family::Unsigned, 32) => Value::UDInt(bits as u32),
            (Family::Unsigned, _) => Value::ULInt(bits),
            (Family::Signed, 8) => Value::SInt(bits as i8),
            (Family::Signed, 16) => Value::Int(bits as i16),
            (Family::Signed, 32) => Value::DInt(bits as i32),
            (Family::Signed, _) => Value::LInt(bits as i64),
        }
    }

    /// The one of two operands whose type both take: the wider integer or bit string, the bit
    /// string when both have one width, and for two integers the one that holds every value of the
    /// other. `None` for two integers of which neither does.
    fn wider(self, other: Self) -> Option<Self> {
        let (wide, narrow) = if other.width > self.width
            || (other.width == self.width && other.family == Family::Bits)
        {
            (other, self)
        } else {
            (self, other)
        };
        let holds = wide.family == Family::Bits
            || narrow.family == Family::Bits
            || wide.family == narrow.family
            || (wide.family == Family::Signed && wide.width > narrow.width);
        holds.then_some(wide)
    }
}

/// The name of the bit function that the operator `op` is; `None` for any other operator.
#[must_use]
pub fn function_of(op: BinaryOp) -> Option<&'static str> {
    match op {
        BinaryOp::And => Some("AND"),
        BinaryOp::Or => Some("OR"),
        BinaryOp::Xor => Some("XOR"),
        _ => None,
    }
}

/// The function or operator `name`, one of `AND`, `OR`, `XOR`, `NOT`, `SHL`, `SHR`, `ROL` and `ROR`
/// in capitals, of `args`, when one of its operands is an integer; the count of a shift is none.
/// `None` for any other name or operands, which the bit string functions take.
#[must_use]
pub fn call(name: &str, args: &[Value]) -> Option<Result<Value, RuntimeError>> {
    let shifts = matches!(name, "SHL" | "SHR" | "ROL" | "ROR");
    if !(shifts || matches!(name, "AND" | "OR" | "XOR" | "NOT")) {
        return None;
    }
    let operands = args.get(..if shifts { 1 } else { args.len() })?;
    let operands: Vec<Operand> = operands.iter().map(Operand::of).collect::<Option<_>>()?;
    if operands
        .iter()
        .all(|operand| operand.family == Family::Bits)
    {
        return None;
    }
    Some(match (name, operands.as_slice(), args) {
        ("NOT", [operand], _) => Ok(operand.with_bits(!operand.bits)),
        ("AND" | "OR" | "XOR", [first, rest @ ..], _) if !rest.is_empty() => {
            combined(name, *first, rest)
        }
        (_, [operand], [_, count]) if shifts => {
            to_u64(count).map(|count| shifted(name, *operand, count))
        }
        _ => Err(RuntimeError::InvalidArgumentCount {
            expected: if name == "NOT" { 1 } else { 2 },
            got: args.len(),
        }),
    })
}

/// `value` as a variable of the type of `target` holds it when one of the two is an integer and the
/// other a bit string, and the target is no narrower: its bits, extended by the sign of a signed
/// integer and by zeros for any other (docs/IEC_DEVIATIONS.md DEV-037). `None` for any other pair.
#[must_use]
pub fn stored_as(value: &Value, target: &Value) -> Option<Value> {
    let (source, target) = (Operand::of(value)?, Operand::of(target)?);
    let one_of_each = (source.family == Family::Bits) != (target.family == Family::Bits);
    (one_of_each && source.width <= target.width).then(|| target.with_bits(source.bits))
}

/// The operands joined from left to right, each step in the common type of its two, as `a AND b AND
/// c` is.
fn combined(name: &str, first: Operand, rest: &[Operand]) -> Result<Value, RuntimeError> {
    let mut joined = first.with_bits(first.bits);
    let mut left = first;
    for right in rest {
        let common = left.wider(*right).ok_or(RuntimeError::TypeMismatch)?;
        joined = common.with_bits(match name {
            "AND" => left.bits & right.bits,
            "OR" => left.bits | right.bits,
            _ => left.bits ^ right.bits,
        });
        left = Operand::of(&joined).ok_or(RuntimeError::TypeMismatch)?;
    }
    Ok(joined)
}

fn shifted(name: &str, operand: Operand, count: u64) -> Value {
    let width = u64::from(operand.width);
    let bits = operand.bits & mask_for(operand.width);
    let turn = count % width;
    operand.with_bits(match name {
        "SHL" if count >= width => 0,
        "SHL" => bits << count,
        // The sign fills a signed integer.
        "SHR" if operand.family == Family::Signed => {
            ((operand.bits as i64) >> count.min(63)) as u64
        }
        "SHR" if count >= width => 0,
        "SHR" => bits >> count,
        _ if turn == 0 => bits,
        "ROL" => (bits << turn) | (bits >> (width - turn)),
        _ => (bits >> turn) | (bits << (width - turn)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(name: &str, args: &[Value]) -> Value {
        call(name, args)
            .unwrap_or_else(|| panic!("{name} takes {args:?}"))
            .unwrap_or_else(|error| panic!("{name} of {args:?}: {error}"))
    }

    /// `INT := WORD#16#FFFE` is -2 and `WORD := INT#-1` 16#FFFF, `DINT := WORD#16#FFFF` 65535 and
    /// `DWORD := INT#-1` 16#FFFF_FFFF. No narrower target takes a value, and two integers or two bit
    /// strings follow the rules of every profile. Catches a value refused for its sign, zeros where
    /// a signed integer's sign goes, and a value cut to a narrower type.
    #[test]
    fn a_bit_string_and_an_integer_store_each_others_bits() {
        for (value, target, stored) in [
            (Value::Word(0xFFFE), Value::Int(0), Some(Value::Int(-2))),
            (Value::Int(-1), Value::Word(0), Some(Value::Word(0xFFFF))),
            (
                Value::Word(0xFFFF),
                Value::DInt(0),
                Some(Value::DInt(65535)),
            ),
            (
                Value::Int(-1),
                Value::DWord(0),
                Some(Value::DWord(0xFFFF_FFFF)),
            ),
            (Value::Byte(254), Value::UInt(0), Some(Value::UInt(254))),
            (Value::Word(1), Value::SInt(0), None),
            (Value::Int(1), Value::DInt(0), None),
            (Value::Byte(1), Value::Word(0), None),
            (Value::Byte(1), Value::Real(0.0), None),
        ] {
            assert_eq!(
                stored_as(&value, &target),
                stored,
                "{value:?} in {target:?}"
            );
        }
    }

    /// Every type by hand, on 16#0F and its complement: a signed integer's `NOT 15` is -16, and an
    /// unsigned one's the width's mask less 15. Catches a result in a bit string's type, or bits
    /// outside the integer's width.
    #[test]
    fn not_gives_the_integers_type() {
        for (value, complement) in [
            (Value::SInt(15), Value::SInt(-16)),
            (Value::Int(15), Value::Int(-16)),
            (Value::DInt(15), Value::DInt(-16)),
            (Value::LInt(15), Value::LInt(-16)),
            (Value::USInt(15), Value::USInt(0xF0)),
            (Value::UInt(15), Value::UInt(0xFFF0)),
            (Value::UDInt(15), Value::UDInt(0xFFFF_FFF0)),
            (Value::ULInt(15), Value::ULInt(0xFFFF_FFFF_FFFF_FFF0)),
        ] {
            assert_eq!(of("NOT", core::slice::from_ref(&value)), complement);
        }
    }

    /// `UINT#1` shifted by 8 is 256, by 16 is 0; -32768 (16#8000) shifted right by 4 is -2048,
    /// 16#F800, its sign shifted in, and by 16 or more -1; 32767 by 15 is 0; `UINT#16#8001` turned
    /// left by 1 is 16#0003 and right by 1 16#C000, as `INT` -16384. Catches a shift in 64 bits, a
    /// zero shifted into a negative integer, and a rotation through the wrong width.
    #[test]
    fn shifts_and_rotations_stay_in_the_integers_width() {
        let count = |n: i16| Value::Int(n);
        for (name, value, n, result) in [
            ("SHL", Value::UInt(1), 8, Value::UInt(256)),
            ("SHL", Value::UInt(1), 16, Value::UInt(0)),
            ("SHL", Value::Int(1), 15, Value::Int(-32768)),
            ("SHR", Value::Int(-32768), 4, Value::Int(-2048)),
            ("SHR", Value::Int(-32768), 16, Value::Int(-1)),
            ("SHR", Value::Int(-1), 200, Value::Int(-1)),
            ("SHR", Value::Int(32767), 15, Value::Int(0)),
            ("SHR", Value::UInt(0x8000), 4, Value::UInt(0x0800)),
            ("SHR", Value::UInt(0x8000), 16, Value::UInt(0)),
            ("ROL", Value::UInt(0x8001), 1, Value::UInt(0x0003)),
            ("ROR", Value::UInt(0x8001), 1, Value::UInt(0xC000)),
            ("ROR", Value::Int(1), 2, Value::Int(0x4000)),
            ("ROR", Value::Int(-32767), 1, Value::Int(-16384)),
            ("ROL", Value::Int(5), 16, Value::Int(5)),
        ] {
            assert_eq!(
                of(name, &[value.clone(), count(n)]),
                result,
                "{name}({value:?}, {n})"
            );
        }
        assert_eq!(
            call("SHL", &[Value::UInt(1), Value::Int(-1)]),
            Some(Err(RuntimeError::TypeMismatch)),
            "a negative count"
        );
    }

    /// The common type of two operands: the wider integer; the wider of an integer and a bit
    /// string, and the bit string's at one width. A narrower signed integer is extended by its
    /// sign: `INT` -1 `AND` `DWORD` 16#FFFF_0000 is 16#FFFF_0000; `BYTE` 16#80 `OR` `INT` 1 is
    /// 16#0081. Two integers that neither type holds have none.
    #[test]
    fn two_operands_meet_in_their_common_type() {
        for (name, left, right, result) in [
            (
                "OR",
                Value::UInt(0x0100),
                Value::UInt(0x0024),
                Value::UInt(0x0124),
            ),
            (
                "AND",
                Value::Int(-1),
                Value::DInt(0x1_2345),
                Value::DInt(0x1_2345),
            ),
            ("XOR", Value::USInt(0xFF), Value::Int(1), Value::Int(0x00FE)),
            (
                "AND",
                Value::Int(-1),
                Value::Word(0x8001),
                Value::Word(0x8001),
            ),
            (
                "AND",
                Value::DWord(0xFFFF_0000),
                Value::Int(-1),
                Value::DWord(0xFFFF_0000),
            ),
            ("OR", Value::Byte(0x80), Value::Int(1), Value::Int(0x0081)),
        ] {
            assert_eq!(
                of(name, &[left.clone(), right.clone()]),
                result,
                "{left:?} {name} {right:?}"
            );
        }
        // From left to right: the sign reaches the WORD's 16 bits, and zeros the UDINT's others.
        assert_eq!(
            of("OR", &[Value::SInt(-128), Value::Word(0), Value::UDInt(0)]),
            Value::UDInt(0xFF80)
        );
        for (left, right) in [
            (Value::Int(1), Value::UInt(1)),
            (Value::DInt(1), Value::UDInt(1)),
            (Value::Int(1), Value::UDInt(1)),
        ] {
            assert_eq!(
                call("OR", &[left, right]),
                Some(Err(RuntimeError::TypeMismatch))
            );
        }
    }

    /// Bit strings alone, and any other value, are left to the bit string functions, which refuse
    /// what is none.
    #[test]
    fn only_a_call_with_an_integer_is_taken() {
        assert_eq!(call("AND", &[Value::Word(1), Value::Word(1)]), None);
        assert_eq!(call("SHL", &[Value::Word(1), Value::Int(1)]), None);
        assert_eq!(call("AND", &[Value::Bool(true), Value::Int(1)]), None);
        assert_eq!(call("NOT", &[Value::Real(1.0)]), None);
        assert_eq!(call("ADD", &[Value::Int(1), Value::Int(1)]), None);
    }
}
