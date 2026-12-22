//! The type of the bit operators `AND`, `&`, `OR` and `XOR` of two operands and of `NOT`, and of the
//! functions of their names under the CODESYS profile (specification 05 §4.3 and §5.2.1;
//! specification 07 §5).

use super::calls::CallArg;
use super::*;

impl ExprChecker<'_, '_> {
    /// The type of the bit operator between `lhs` and `rhs`, each given with the type found for it,
    /// at `node`: the operator, or the call of the function whose inputs they are.
    pub(super) fn bit_operator_type(
        &mut self,
        node: &SyntaxNode,
        lhs: (&SyntaxNode, TypeId),
        rhs: (&SyntaxNode, TypeId),
    ) -> TypeId {
        // Under the CODESYS profile a reference takes part as the value it names
        // (docs/IEC_DEVIATIONS.md DEV-031).
        let [lhs, rhs] = [lhs, rhs].map(|(node, ty)| (node, self.checker.deref_reference_type(ty)));
        let (lhs_type, rhs_type) =
            self.contextual_numeric_operand_types(lhs.1, lhs.0, rhs.1, rhs.0);
        // `16#0F AND 16#3C`: two bit string literal (or open) operands leave the operator open;
        // it takes the type where it goes (specification 05 §5.2.1).
        if let Some(least) = self
            .checker
            .open_bit_call_of(node, vec![lhs.0.clone(), rhs.0.clone()])
        {
            return least;
        }
        match self
            .checker
            .literal_operands_of_bits((lhs.0, lhs_type), (rhs.0, rhs_type))
        {
            Ok((lhs_type, rhs_type)) => self.common_bit_string_type(
                lhs_type,
                lhs.0.text_range(),
                rhs_type,
                rhs.0.text_range(),
                node.text_range(),
            ),
            Err(refusal) => self.checker.legacy_diagnostic_type(
                DiagnosticCode::TypeMismatch,
                node.text_range(),
                refusal,
            ),
        }
    }

    /// The type of `AND`, `OR` or `XOR` of `inputs`, two at least and not all of them open, as the
    /// call `node` under the CODESYS profile: its operator between them, from left to right
    /// (specification 07 §5). What the inputs so far give stands at the call itself, which is open
    /// while they all are.
    pub(super) fn bit_function_type(
        &mut self,
        node: &SyntaxNode,
        inputs: &[(CallArg, TypeId)],
    ) -> TypeId {
        let open = inputs
            .iter()
            .map_while(|(input, _)| {
                self.checker
                    .open_bit_input_type(&input.expr)
                    .map(|_| input.expr.clone())
            })
            .collect::<Vec<_>>();
        let first = open.len().max(1);
        let (mut left, mut left_type) = match self.checker.open_bit_call_of(node, open) {
            Some(least) if first > 1 => (node.clone(), least),
            _ => (inputs[0].0.expr.clone(), inputs[0].1),
        };
        for (input, input_type) in &inputs[first..] {
            left_type =
                self.bit_operator_type(node, (&left, left_type), (&input.expr, *input_type));
            self.checker.close_bit_call(node);
            left = node.clone();
        }
        left_type
    }

    pub(super) fn common_bit_string_type(
        &mut self,
        lhs: TypeId,
        lhs_range: TextRange,
        rhs: TypeId,
        rhs_range: TextRange,
        range: TextRange,
    ) -> TypeId {
        // Under the CODESYS profile a reference takes part as the value it names
        // (docs/IEC_DEVIATIONS.md DEV-031).
        let lhs = self
            .checker
            .resolve_subrange_base(self.checker.deref_reference_type(lhs));
        let rhs = self
            .checker
            .resolve_subrange_base(self.checker.deref_reference_type(rhs));
        if lhs == TypeId::UNKNOWN || rhs == TypeId::UNKNOWN {
            return self
                .checker
                .legacy_suppressed_type(DiagnosticCode::CannotResolve, range);
        }
        match self.checker.type_of_integer_bits(lhs, rhs) {
            Some(Ok(common)) => return common,
            Some(Err(refusal)) => {
                return self.checker.legacy_diagnostic_type(
                    DiagnosticCode::TypeMismatch,
                    range,
                    refusal,
                );
            }
            None => {}
        }
        let lhs_ty = self.checker.resolved_type(lhs);
        let rhs_ty = self.checker.resolved_type(rhs);

        match (lhs_ty, rhs_ty) {
            (Some(l), Some(r)) if l.is_bit_string() && r.is_bit_string() => {
                if matches!(l, Type::Bool) != matches!(r, Type::Bool) {
                    return self.checker.legacy_diagnostic_type(
                        DiagnosticCode::TypeMismatch,
                        range,
                        "BOOL cannot be mixed with BYTE, WORD, DWORD, or LWORD",
                    );
                }
                let lhs_size = l.bit_size().unwrap_or(0);
                let rhs_size = r.bit_size().unwrap_or(0);
                let common = if lhs_size >= rhs_size { lhs } else { rhs };

                if lhs != common {
                    self.checker
                        .warn_implicit_conversion(common, lhs, lhs_range);
                }
                if rhs != common {
                    self.checker
                        .warn_implicit_conversion(common, rhs, rhs_range);
                }

                common
            }
            (None, _) | (_, None) => self
                .checker
                .legacy_type_from_outcome(self.checker.unknown_type_outcome(range)),
            _ => self.checker.legacy_diagnostic_type(
                DiagnosticCode::TypeMismatch,
                range,
                "operands must be BOOL or bit-string types",
            ),
        }
    }

    pub(super) fn unary_bit_string_type(&mut self, operand: TypeId, range: TextRange) -> TypeId {
        let operand = self.checker.resolve_subrange_base(operand);
        if operand == TypeId::UNKNOWN {
            return self
                .checker
                .legacy_suppressed_type(DiagnosticCode::CannotResolve, range);
        }
        if let Some(integer) = self.checker.integer_of_bits(operand) {
            return integer;
        }
        match self.checker.resolved_type(operand) {
            Some(ty) if ty.is_bit_string() => operand,
            None => self
                .checker
                .legacy_type_from_outcome(self.checker.unknown_type_outcome(range)),
            _ => self.checker.legacy_diagnostic_type(
                DiagnosticCode::TypeMismatch,
                range,
                "NOT requires BOOL or bit-string type",
            ),
        }
    }
}
