//! Integers as operands of the bit operators and functions in an evaluated expression, such as an
//! initial value: a program of the CODESYS profile uses them so (specification 05 §4.3).

use super::storage_context::EvaluationTypes;
use crate::error::RuntimeError;
use crate::program_model::{apply_binary, BinaryOp};
use crate::stdlib::integer_bits;
use crate::value::{DateTimeProfile, Value};

/// The bit function `name` of `args` of which one is an integer, which a program of the CODESYS
/// profile takes (specification 05 §4.3); `None` under any other profile and for other arguments.
pub(super) fn integer_bits_of(
    types: &EvaluationTypes<'_>,
    name: &str,
    args: &[Value],
) -> Option<Result<Value, RuntimeError>> {
    if types.integer_bits {
        integer_bits::call(name, args)
    } else {
        None
    }
}

/// The operator `op` of two values, under the profile's rule for a bit operator of integers.
pub(super) fn apply_operator(
    types: &EvaluationTypes<'_>,
    op: BinaryOp,
    left: Value,
    right: Value,
    profile: &DateTimeProfile,
) -> Result<Value, RuntimeError> {
    let operands = [left, right];
    if let Some(function) = integer_bits::function_of(op)
        && let Some(result) = integer_bits_of(types, function, &operands)
    {
        return result;
    }
    let [left, right] = operands;
    apply_binary(op, left, right, profile)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `SHR(INT#-4, 1)` is -2 under the CODESYS profile, its sign shifted in, and no integer
    /// operation under the IEC rules, whose own function then refuses the INT. Catches the integer
    /// rule applied under the IEC rules, and the bit string shift (32766) under the CODESYS ones.
    #[test]
    fn only_the_codesys_profile_takes_integers_in_the_bit_functions() {
        let registry = trust_hir::types::TypeRegistry::new();
        let args = [Value::Int(-4), Value::Int(1)];
        let shifted = |integer_bits| {
            let types = EvaluationTypes {
                registry: &registry,
                integer_bits,
            };
            integer_bits_of(&types, "SHR", &args).map(Result::ok)
        };
        assert_eq!(shifted(true), Some(Some(Value::Int(-2))));
        assert_eq!(shifted(false), None);
    }
}
