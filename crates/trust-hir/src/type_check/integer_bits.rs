//! Integers as operands of the bit operators and functions under a CODESYS `vendor_profile`
//! (specification 05 §4.3; docs/IEC_DEVIATIONS.md DEV-065): `AND`, `&`, `OR`, `XOR` and `NOT`, and
//! `SHL`, `SHR`, `ROL` and `ROR`, take an integer by its two's-complement bits. Every other profile
//! refuses it.

use super::bit_literals::{bit_string_literal_value, smallest_bit_string_type};
use super::literals::{exact_int_literal_value, is_untyped_int_literal_expr};
use super::*;

/// The refusal of a negative literal where a bit string goes.
pub(super) const NEGATIVE_BIT_LITERAL: &str = "a negative literal is no bit string literal";

/// Whether `operand` is an untyped negative literal. It takes the type of an integer beside it, and
/// is no bit string literal (IEC 61131-3 Ed.3 §6.3.2).
pub(super) fn is_negative_literal(operand: &SyntaxNode) -> bool {
    is_untyped_int_literal_expr(operand)
        && exact_int_literal_value(operand).is_some_and(|value| value < 0)
}

/// `AND`, `&`, `OR` or `XOR` of two constant integers, when `node` is one of them and neither is
/// negative: the value is then the same in every type that holds both. `None` for any other
/// operator, and for a negative number, whose bits depend on its type, which the evaluation of a
/// constant integer does not know.
pub(crate) fn constant_bits(node: &SyntaxNode, lhs: i64, rhs: i64) -> Option<i64> {
    if lhs < 0 || rhs < 0 {
        return None;
    }
    match BinaryOp::from_node(node) {
        BinaryOp::And => Some(lhs & rhs),
        BinaryOp::Or => Some(lhs | rhs),
        BinaryOp::Xor => Some(lhs ^ rhs),
        _ => None,
    }
}

impl TypeChecker<'_> {
    /// The integer type, the base of a subrange, that a bit operator takes an operand of type
    /// `type_id` as; `None` for any other type, and for every type outside the CODESYS profile.
    pub(super) fn integer_of_bits(&self, type_id: TypeId) -> Option<TypeId> {
        if !self.symbols.dialect().is_codesys() {
            return None;
        }
        let base = self.resolve_subrange_base(self.deref_reference_type(type_id));
        self.resolved_type(base)
            .is_some_and(Type::is_integer)
            .then_some(base)
    }

    /// The type of a bit operator with operands of the types `lhs` and `rhs`, one of them an
    /// integer at least: two integers give their common type, an integer and a bit string the wider
    /// of the two types, and the bit string's when both have one width. `Err` says why two such
    /// operands have none; `None` when neither is an integer that a bit operator takes, or one is
    /// neither an integer nor a bit string.
    pub(super) fn type_of_integer_bits(
        &self,
        lhs: TypeId,
        rhs: TypeId,
    ) -> Option<Result<TypeId, String>> {
        let (integer, other) = match (self.integer_of_bits(lhs), self.integer_of_bits(rhs)) {
            (Some(lhs), Some(rhs)) => {
                return Some(self.wider_numeric(lhs, rhs).ok_or_else(|| {
                    format!(
                        "'{}' and '{}' have no common type; convert one of the operands",
                        self.type_name(lhs),
                        self.type_name(rhs)
                    )
                }));
            }
            (Some(integer), None) => (integer, rhs),
            (None, Some(integer)) => (integer, lhs),
            (None, None) => return None,
        };
        let bits = self.resolve_subrange_base(self.deref_reference_type(other));
        let bits_type = self.resolved_type(bits).filter(|ty| ty.is_bit_string())?;
        if matches!(bits_type, Type::Bool) {
            return Some(Err("BOOL cannot be mixed with an integer".to_string()));
        }
        let integer_width = self.resolved_type(integer).and_then(Type::bit_size);
        Some(Ok(if integer_width > bits_type.bit_size() {
            integer
        } else {
            bits
        }))
    }

    /// The types of the two operands of a bit operator, each given with the type found so far. An
    /// untyped literal that the other operand's type does not hold counts, under the CODESYS
    /// profile, as the smallest bit string that holds it, so that `mask AND 16#FFFF` of an `INT` is
    /// a `WORD`. `Err` refuses a negative literal beside a bit string.
    pub(super) fn literal_operands_of_bits(
        &mut self,
        lhs: (&SyntaxNode, TypeId),
        rhs: (&SyntaxNode, TypeId),
    ) -> Result<(TypeId, TypeId), &'static str> {
        let bits = |checker: &Self, ty| checker.resolved_type(ty).is_some_and(Type::is_bit_string);
        if (is_negative_literal(lhs.0) && bits(self, rhs.1))
            || (is_negative_literal(rhs.0) && bits(self, lhs.1))
        {
            return Err(NEGATIVE_BIT_LITERAL);
        }
        let left = self.type_of_wide_literal(lhs.0, rhs.1).unwrap_or(lhs.1);
        let right = self.type_of_wide_literal(rhs.0, left).unwrap_or(rhs.1);
        Ok((left, right))
    }

    /// The smallest bit string that holds the untyped literal `operand`, when `other`, the type
    /// beside it, does not hold it and the profile is CODESYS's; `None` for any other operand.
    pub(super) fn type_of_wide_literal(
        &mut self,
        operand: &SyntaxNode,
        other: TypeId,
    ) -> Option<TypeId> {
        if !self.symbols.dialect().is_codesys()
            || self.is_contextual_base_int_literal(self.deref_reference_type(other), operand)
        {
            return None;
        }
        let least = smallest_bit_string_type(bit_string_literal_value(operand)?);
        self.record_expression_type(operand, least);
        Some(least)
    }
}
