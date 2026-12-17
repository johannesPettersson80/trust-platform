use super::literals::string_literal_info;
use super::literals::{
    exact_int_literal_value, integer_type_range_fits, is_untyped_int_literal_expr,
    is_untyped_real_literal_expr, is_zero_integer_literal,
};
use super::*;
use crate::semantic::LEGACY_UNKNOWN_TYPE_ID;
use crate::types::{is_accuracy_preserving_implicit_conversion, ArrayDimensionExt};

impl<'a> TypeChecker<'a> {
    // ========== Helper Methods ==========

    pub(super) fn wider_numeric(&self, a: TypeId, b: TypeId) -> Option<TypeId> {
        let a = self.resolve_subrange_base(a);
        let b = self.resolve_subrange_base(b);
        if a == b {
            return Some(a);
        }
        let a_ty = self.symbols.type_by_id(a)?;
        let b_ty = self.symbols.type_by_id(b)?;
        if is_accuracy_preserving_implicit_conversion(a_ty, b_ty) {
            return Some(a);
        }
        if is_accuracy_preserving_implicit_conversion(b_ty, a_ty) {
            return Some(b);
        }
        None
    }

    /// Whether an untyped integer literal takes the integer type `expected`, within the bounds of
    /// a subrange. Assignment targets and FOR bounds use `is_contextual_base_int_literal`; their
    /// subrange bounds come from `check_subrange_assignment` or `check_untyped_literal_range`.
    pub(super) fn is_contextual_int_literal(&self, expected: TypeId, expr: &SyntaxNode) -> bool {
        self.is_contextual_int_value(expected, expr, true, true)
    }

    /// Like `is_contextual_int_literal`, but a subrange takes only its base type.
    pub(super) fn is_contextual_base_int_literal(
        &self,
        expected: TypeId,
        expr: &SyntaxNode,
    ) -> bool {
        self.is_contextual_int_value(expected, expr, true, false)
    }

    /// CASE labels are stored as 64-bit values, so their literals keep the 64-bit rule.
    pub(super) fn is_contextual_case_int_literal(
        &self,
        expected: TypeId,
        expr: &SyntaxNode,
    ) -> bool {
        self.is_contextual_int_value(expected, expr, false, false)
    }

    /// Whether an untyped integer literal takes the integer, bit-string or `BOOL` type `expected`.
    /// With `exact` set, the literal's own value counts, up to the full u64 range. Other
    /// expressions are evaluated as 64-bit constants. A subrange takes its base type; with
    /// `check_bounds`, the value must also lie within the subrange's bounds.
    fn is_contextual_int_value(
        &self,
        expected: TypeId,
        expr: &SyntaxNode,
        exact: bool,
        check_bounds: bool,
    ) -> bool {
        if !is_untyped_int_literal_expr(expr) {
            return false;
        }
        let base = self.resolve_subrange_base(expected);
        let Some(ty) = self.symbols.type_by_id(base) else {
            return false;
        };
        let exact_value = if exact {
            exact_int_literal_value(expr)
        } else {
            None
        };
        let fallback = || self.try_eval_const_int_expr(expr).ok().map(i128::from);
        let Some(value) = exact_value.or_else(fallback) else {
            return false;
        };
        let fits = match self.normalize_subrange(ty) {
            Type::Byte => u8::try_from(value).is_ok(),
            Type::Word => u16::try_from(value).is_ok(),
            Type::DWord => u32::try_from(value).is_ok(),
            Type::LWord => u64::try_from(value).is_ok(),
            // IEC 61131-3 Ed.3 6.3.2 and Table 5 feature 7: Boolean data is represented by
            // the integer literals 0 and 1 (a literal, not an expression of literals).
            Type::Bool => expr.kind() == SyntaxKind::Literal && matches!(value, 0 | 1),
            integer => integer_type_range_fits(integer, value),
        };
        if !fits {
            return false;
        }
        if check_bounds && let Some((_, lower, upper)) = self.subrange_bounds(expected) {
            return (i128::from(lower)..=i128::from(upper)).contains(&value);
        }
        true
    }

    /// Takes `expr` as `NULL` when it is `0` where `expected` is a `POINTER TO`, as CODESYS code
    /// compares and clears a pointer (specification 02 §4.2): the integer literal `0`, unsigned and
    /// without a type prefix, inside any parentheses. A `REF_TO` and a `REFERENCE TO` take `NULL`
    /// only (IEC 61131-3 Ed.3 §6.4.4.10.2), and no other number is a pointer. It records the type
    /// `NULL` for the literal and the parentheses around it, as the build reads a pointer's `NULL`
    /// from them, and gives that type; `None` when `expr` is no such `0` or `expected` no pointer.
    pub(super) fn take_zero_as_null(
        &mut self,
        expected: TypeId,
        expr: &SyntaxNode,
    ) -> Option<TypeId> {
        let expected = self.resolve_alias_type(expected);
        if !matches!(
            self.symbols.type_by_id(expected),
            Some(Type::Pointer { .. })
        ) || !is_zero_integer_literal(expr)
        {
            return None;
        }
        let mut node = expr.clone();
        loop {
            self.record_expression_type(&node, TypeId::NULL);
            let Some(inner) = node
                .children()
                .next()
                .filter(|_| node.kind() == SyntaxKind::ParenExpr)
            else {
                return Some(TypeId::NULL);
            };
            node = inner;
        }
    }

    pub(super) fn is_contextual_real_literal(&self, expected: TypeId, expr: &SyntaxNode) -> bool {
        let expected = self.resolve_alias_type(expected);
        let Some(ty) = self.symbols.type_by_id(expected) else {
            return false;
        };
        let normalized = self.normalize_subrange(ty);
        if is_untyped_real_literal_expr(expr) {
            return normalized.is_float();
        }
        if !is_untyped_int_literal_expr(expr) {
            return false;
        }
        let Ok(value) = self.try_eval_const_int_expr(expr) else {
            return false;
        };
        match normalized {
            Type::Real => integer_is_exact_in_binary_float(value, 24),
            Type::LReal => integer_is_exact_in_binary_float(value, 53),
            _ => false,
        }
    }

    pub(super) fn is_contextual_char_literal(&self, expected: TypeId, expr: &SyntaxNode) -> bool {
        let Some(literal) = string_literal_info(expr) else {
            return false;
        };
        if literal.chars != 1 {
            return false;
        }
        let expected = self.resolve_alias_type(expected);
        matches!(
            (self.symbols.type_by_id(expected), literal.is_wide),
            (Some(Type::Char), false) | (Some(Type::WChar), true)
        )
    }

    pub(super) fn warn_implicit_conversion(
        &mut self,
        target: TypeId,
        source: TypeId,
        range: TextRange,
    ) {
        let target = self.resolve_alias_type(target);
        let source = self.resolve_alias_type(source);

        if target == source || target == TypeId::UNKNOWN || source == TypeId::UNKNOWN {
            return;
        }
        if self.is_string_family_implicit_ok(target, source) {
            return;
        }
        if self.is_generic_type(target) || self.is_generic_type(source) {
            return;
        }
        // An instance passed to an interface it implements, or a reference to a compatible one,
        // is passed as it is (IEC 61131-3 §6.6.6): no elementary conversion (§6.4.2) takes place.
        if self.passes_reference(target) || self.passes_reference(source) {
            return;
        }

        // A derived DUT assigned or passed into its own ancestor is a
        // well-defined base-part-copy upcast (types_compatible accepts it);
        // it is not the fidelity-loss situation W005 exists to surface.
        if self.is_ancestor_struct_conversion(target, source) {
            return;
        }

        // A fixed-size array bound to an `ARRAY[*]` parameter (either arm of the
        // binding pair) is a view binding: the parameter aliases the argument's
        // storage for the call and no element conversion takes place. Compatibility
        // owns bound agreement (its wildcard arms); only the fidelity warning here
        // must stay quiet.
        if self.is_varying_array_binding(target, source) {
            return;
        }

        self.diagnostics.warning(
            DiagnosticCode::ImplicitConversion,
            range,
            format!(
                "implicit conversion from '{}' to '{}'",
                self.type_name(source),
                self.type_name(target)
            ),
        );
    }

    /// Whether a value of this type is an instance, an interface or a reference, which an
    /// assignment passes rather than converts.
    fn passes_reference(&self, type_id: TypeId) -> bool {
        matches!(
            self.symbols.type_by_id(type_id),
            Some(
                Type::Interface { .. }
                    | Type::Class { .. }
                    | Type::FunctionBlock { .. }
                    | Type::Reference { .. }
                    | Type::Pointer { .. }
                    | Type::Null
            )
        )
    }

    /// True when `source` is a DUT whose EXTENDS chain (transitively)
    /// reaches `target`: a derived -> ancestor struct conversion is a
    /// well-defined base-part-copy upcast (CODESYS-silent by vendor
    /// convention) and does not warrant the fidelity warning.
    fn is_ancestor_struct_conversion(&self, target: TypeId, source: TypeId) -> bool {
        let (
            Some(Type::Struct {
                name: source_name, ..
            }),
            Some(Type::Struct {
                name: target_name, ..
            }),
        ) = (
            self.symbols.type_by_id(source),
            self.symbols.type_by_id(target),
        )
        else {
            return false;
        };
        source_name == target_name
            || self.struct_inherits_from(source_name.as_str(), target_name.as_str())
    }

    /// True when both sides are arrays of the same element type and at least one side
    /// is bound-agnostic (`ARRAY[*]`): binding a concrete array to a varying-length
    /// parameter passes storage, it does not convert it.
    fn is_varying_array_binding(&self, target: TypeId, source: TypeId) -> bool {
        let (
            Some(Type::Array {
                element: target_element,
                dimensions: target_dimensions,
            }),
            Some(Type::Array {
                element: source_element,
                dimensions: source_dimensions,
            }),
        ) = (
            self.symbols.type_by_id(target),
            self.symbols.type_by_id(source),
        )
        else {
            return false;
        };
        if target_element != source_element {
            return false;
        }
        let varying = |dimensions: &[(i64, i64)]| dimensions.iter().any(|d| d.is_wildcard());
        varying(target_dimensions.as_slice()) || varying(source_dimensions.as_slice())
    }

    fn is_string_family_implicit_ok(&self, target: TypeId, source: TypeId) -> bool {
        let Some(target_ty) = self.symbols.type_by_id(target) else {
            return false;
        };
        let Some(source_ty) = self.symbols.type_by_id(source) else {
            return false;
        };
        matches!(target_ty, Type::String { .. }) && matches!(source_ty, Type::String { .. })
            || matches!(target_ty, Type::WString { .. })
                && matches!(source_ty, Type::WString { .. })
    }

    pub(super) fn check_string_literal_assignment(
        &mut self,
        target_type: TypeId,
        value: &SyntaxNode,
        value_type: TypeId,
    ) {
        let Some((target_is_wide, max_len)) = self.string_max_len(target_type) else {
            return;
        };
        let Some(literal) = string_literal_info(value) else {
            return;
        };
        if literal.is_wide != target_is_wide {
            return;
        }
        if literal.units > max_len {
            let target_name = self.type_name(target_type);
            let value_name = self.type_name(value_type);
            self.diagnostics.error(
                DiagnosticCode::OutOfRange,
                value.text_range(),
                format!(
                    "{} literal length {} exceeds {} capacity",
                    value_name, literal.units, target_name
                ),
            );
        }
    }

    pub(super) fn string_max_len(&self, type_id: TypeId) -> Option<(bool, u32)> {
        let resolved = self.resolve_alias_type(type_id);
        match self.symbols.type_by_id(resolved)? {
            Type::String { max_len: Some(max) } => Some((false, *max)),
            Type::WString { max_len: Some(max) } => Some((true, *max)),
            _ => None,
        }
    }

    pub(super) fn type_name(&self, id: TypeId) -> SmolStr {
        self.symbols
            .type_name(id)
            .unwrap_or_else(|| SmolStr::new("?"))
    }
}

fn integer_is_exact_in_binary_float(value: i64, precision_bits: u32) -> bool {
    let magnitude = value.unsigned_abs();
    if magnitude == 0 {
        return true;
    }
    let significant_bits = u64::BITS - magnitude.leading_zeros();
    significant_bits <= precision_bits
        || magnitude.trailing_zeros() >= significant_bits - precision_bits
}

pub(super) fn direct_address_type(text: &str) -> TypeId {
    let bytes = text.as_bytes();
    if bytes.len() < 2 || bytes[0] != b'%' {
        return LEGACY_UNKNOWN_TYPE_ID;
    }

    let size = bytes
        .get(2)
        .copied()
        .filter(|b| b.is_ascii_alphabetic())
        .map(|b| b.to_ascii_uppercase());
    match size {
        Some(b'X') => TypeId::BOOL,
        Some(b'B') => TypeId::BYTE,
        Some(b'W') => TypeId::WORD,
        Some(b'D') => TypeId::DWORD,
        Some(b'L') => TypeId::LWORD,
        Some(_) => LEGACY_UNKNOWN_TYPE_ID,
        None => TypeId::BOOL,
    }
}
