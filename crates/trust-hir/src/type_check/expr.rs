use super::calls::NameResolveOutcome;
use super::helpers::direct_address_type;
use super::literals::{
    int_literal_info, is_long_date_literal, is_long_dt_literal, is_long_time_literal,
    is_long_tod_literal, is_zero_numeric_literal_expr, smallest_int_type_for_literal,
};
use super::property_access::PropertyAccessor;
use super::*;
use crate::symbols::Symbol;

impl<'a> TypeChecker<'a> {
    /// Creates a new type checker.
    pub fn new(
        symbols: &'a mut SymbolTable,
        diagnostics: &'a mut DiagnosticBuilder,
        current_scope: ScopeId,
    ) -> Self {
        Self {
            symbols,
            diagnostics,
            current_scope,
            current_function_return: None,
            current_pou_symbol: None,
            current_property_set: None,
            saw_return_value: false,
            return_value_definitely_assigned: false,
            this_type: None,
            super_type: None,
            loop_stack: Vec::new(),
            try_depth: 0,
            finally_loops: Vec::new(),
            label_scopes: Vec::new(),
            expression_types: FxHashMap::default(),
            resolved_symbols: FxHashMap::default(),
            written_arguments: FxHashSet::default(),
            open_bit_calls: FxHashMap::default(),
        }
    }

    /// Sets the expected return type for return statement checking.
    pub fn set_return_type(&mut self, return_type: Option<TypeId>) {
        self.current_function_return = return_type;
    }

    /// Sets the current POU symbol for return-value tracking.
    pub fn set_current_pou(&mut self, symbol_id: Option<SymbolId>) {
        self.current_pou_symbol = symbol_id;
    }

    /// Sets the property whose `SET` is checked, in which the property's name is the setter's
    /// input (specification 04).
    pub(crate) fn set_property_set(&mut self, property: Option<SymbolId>) {
        self.current_property_set = property;
    }

    /// Sets the current scope for name resolution.
    pub fn set_scope(&mut self, scope: ScopeId) {
        self.current_scope = scope;
    }

    /// Sets the receiver types for THIS/SUPER expressions.
    pub fn set_receiver_types(&mut self, this_type: Option<TypeId>, super_type: Option<TypeId>) {
        self.this_type = this_type;
        self.super_type = super_type;
    }
}

impl<'a, 'b> ExprChecker<'a, 'b> {
    /// Infers the type of an expression.
    pub(crate) fn check_expression(&mut self, node: &SyntaxNode) -> TypeId {
        let type_id = match node.kind() {
            SyntaxKind::Literal => self.infer_literal(node),
            SyntaxKind::NameRef => self.infer_name_ref(node),
            SyntaxKind::BinaryExpr => self.infer_binary_expr(node),
            SyntaxKind::UnaryExpr => self.infer_unary_expr(node),
            SyntaxKind::CallExpr => self.checker.calls().infer_call_expr(node),
            SyntaxKind::IndexExpr => self.checker.calls().infer_index_expr(node),
            SyntaxKind::FieldExpr => self.checker.calls().infer_field_expr(node),
            SyntaxKind::DerefExpr => self.checker.calls().infer_deref_expr(node),
            SyntaxKind::AddrExpr => self.checker.calls().infer_addr_expr(node),
            SyntaxKind::ParenExpr => self.checker.infer_paren_expr(node),
            SyntaxKind::ThisExpr => self.checker.infer_this_expr(node),
            SyntaxKind::SuperExpr => self.checker.infer_super_expr(node),
            SyntaxKind::SizeOfExpr => self.checker.infer_size_of_expr(node),
            _ => self
                .checker
                .legacy_type_from_outcome(self.checker.unknown_type_outcome(node.text_range())),
        };
        self.checker.record_expression_type(node, type_id)
    }

    /// An enumeration's typed literal names one of its values (IEC 61131-3 §6.4.4.2, Table 11):
    /// `Color#Blue` of a `Color` that declares `Blue`; a number after the prefix is a typed number
    /// of a type with named values, which this does not check.
    fn check_enumeration_literal(&mut self, node: &SyntaxNode, type_name: &str, type_id: TypeId) {
        let resolved = self.checker.resolve_alias_type(type_id);
        let Some(Type::Enum { values, .. }) = self.checker.symbols.type_by_id(resolved) else {
            return;
        };
        let text = node.text().to_string();
        let Some((_, value_text)) = text.split_once('#') else {
            return;
        };
        let value = value_text.rsplit('.').next().unwrap_or("").trim();
        if !value.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            || values
                .iter()
                .any(|(name, _)| name.eq_ignore_ascii_case(value))
        {
            return;
        }
        self.checker.diagnostics.error(
            DiagnosticCode::CannotResolve,
            node.text_range(),
            format!("invalid typed literal: {value} is no value of {type_name}"),
        );
    }

    fn infer_literal(&mut self, node: &SyntaxNode) -> TypeId {
        // Check for typed literal prefix (e.g., DINT#123)
        for token in node
            .descendants_with_tokens()
            .filter_map(|e| e.into_token())
        {
            if token.kind() != SyntaxKind::TypedLiteralPrefix {
                continue;
            }

            let type_name = token.text().strip_suffix('#').unwrap_or(token.text());
            // A type of the scope, a namespace a USING directive names included (IEC §6.9.4).
            let named = match self
                .checker
                .resolve_ref()
                .resolve_type_by_name_outcome(type_name, Some(node.text_range()))
            {
                SemanticOutcome::Resolved(type_id) => Some(type_id),
                // IEC type names remain usable when a value with the same name is in scope.
                SemanticOutcome::WrongKind { .. } => {
                    self.checker.symbols.lookup_registered_type_name(type_name)
                }
                SemanticOutcome::Ambiguous { .. } => {
                    return self.checker.legacy_diagnostic_type(
                        DiagnosticCode::CannotResolve,
                        node.text_range(),
                        format!("ambiguous typed literal prefix '{}'", type_name),
                    );
                }
                SemanticOutcome::Unknown { .. }
                | SemanticOutcome::SuppressedCascade { .. }
                | SemanticOutcome::InvariantViolation { .. } => None,
            };
            if let Some(type_id) = named {
                self.check_enumeration_literal(node, type_name, type_id);
                return type_id;
            }
            return self.checker.legacy_diagnostic_type(
                DiagnosticCode::UndefinedType,
                node.text_range(),
                format!("undefined typed literal prefix '{}'", type_name),
            );
        }

        // Infer from literal token type
        for token in node
            .descendants_with_tokens()
            .filter_map(|e| e.into_token())
        {
            match token.kind() {
                SyntaxKind::IntLiteral => {
                    if let Some(info) = int_literal_info(node) {
                        return smallest_int_type_for_literal(info.value, info.is_based);
                    }
                    return TypeId::DINT;
                }
                SyntaxKind::RealLiteral => return TypeId::LREAL,
                SyntaxKind::StringLiteral => return TypeId::STRING,
                SyntaxKind::WideStringLiteral => return TypeId::WSTRING,
                SyntaxKind::KwTrue | SyntaxKind::KwFalse => return TypeId::BOOL,
                SyntaxKind::KwNull => return TypeId::NULL,
                SyntaxKind::TimeLiteral => {
                    return if is_long_time_literal(token.text()) {
                        TypeId::LTIME
                    } else {
                        TypeId::TIME
                    };
                }
                SyntaxKind::DateLiteral => {
                    return if is_long_date_literal(token.text()) {
                        TypeId::LDATE
                    } else {
                        TypeId::DATE
                    };
                }
                SyntaxKind::TimeOfDayLiteral => {
                    return if is_long_tod_literal(token.text()) {
                        TypeId::LTOD
                    } else {
                        TypeId::TOD
                    };
                }
                SyntaxKind::DateAndTimeLiteral => {
                    return if is_long_dt_literal(token.text()) {
                        TypeId::LDT
                    } else {
                        TypeId::DT
                    };
                }
                _ => continue,
            }
        }
        self.checker
            .legacy_type_from_outcome(self.checker.unknown_type_outcome(node.text_range()))
    }

    fn infer_name_ref(&mut self, node: &SyntaxNode) -> TypeId {
        if let Some(token) = node
            .descendants_with_tokens()
            .filter_map(|e| e.into_token())
            .find(|token| token.kind() == SyntaxKind::DirectAddress)
        {
            return direct_address_type(token.text());
        }

        let name = match self.checker.resolve_ref().get_name_from_ref(node) {
            Some(n) => n,
            None => {
                return self.checker.legacy_type_from_outcome(
                    self.checker.unknown_type_outcome(node.text_range()),
                );
            }
        };

        match self
            .checker
            .resolve()
            .resolve_name_in_context_outcome(&name, node.text_range())
        {
            NameResolveOutcome::Resolved(resolved) => {
                self.checker.record_resolved_symbol(node, resolved.id);
                let Some(symbol) = self.checker.symbols.get(resolved.id) else {
                    return self.checker.legacy_type_from_outcome(
                        self.checker.unknown_type_outcome(node.text_range()),
                    );
                };
                if matches!(symbol.kind, SymbolKind::EnumValue { .. })
                    && self
                        .checker
                        .symbols
                        .enum_value_ambiguous_from(self.checker.current_scope, name.as_str())
                {
                    return self.checker.legacy_diagnostic_type(
                        DiagnosticCode::CannotResolve,
                        node.text_range(),
                        format!("ambiguous enum value '{}'; qualify it with its type", name),
                    );
                }
                if let Some(message) = self.unqualified_name_refusal(symbol, name.as_str()) {
                    return self.checker.legacy_diagnostic_type(
                        DiagnosticCode::CannotResolve,
                        node.text_range(),
                        message,
                    );
                }
                if self.checker.is_return_target(node)
                    && let Some(return_type) = self.checker.current_function_return
                {
                    return return_type;
                }
                if symbol.edge_qualifier.is_some()
                    && self
                        .checker
                        .current_pou_symbol
                        .and_then(|current| self.checker.symbols.get(current))
                        .is_some_and(|current| {
                            matches!(current.kind, SymbolKind::Method { .. })
                                && current.parent == symbol.parent
                        })
                {
                    self.checker.diagnostics.error(
                        DiagnosticCode::InvalidOperation,
                        node.text_range(),
                        format!(
                            "edge-qualified input '{}' is not visible inside a function-block method",
                            symbol.name
                        ),
                    );
                }
                if let Some(role) = non_value_role(&symbol.kind) {
                    return self.checker.legacy_diagnostic_type(
                        DiagnosticCode::InvalidOperation,
                        node.text_range(),
                        format!("{role} '{}' cannot be used as a value", symbol.name),
                    );
                }
                // Inside its own SET, the property's name is the setter's input, which needs no
                // getter (specification 04).
                if resolved.accessible
                    && matches!(symbol.kind, SymbolKind::Property { .. })
                    && self.checker.current_property_set != Some(resolved.id)
                {
                    let type_id = symbol.type_id;
                    self.checker.resolve().check_property_accessor(
                        resolved.id,
                        PropertyAccessor::Get,
                        node.text_range(),
                    );
                    return type_id;
                }
                symbol.type_id
            }
            NameResolveOutcome::Ambiguous => self
                .checker
                .legacy_suppressed_type(DiagnosticCode::CannotResolve, node.text_range()),
            NameResolveOutcome::NotFound => self.checker.legacy_diagnostic_type(
                DiagnosticCode::UndefinedVariable,
                node.text_range(),
                format!("undefined identifier '{}'", name),
            ),
        }
    }

    fn infer_binary_expr(&mut self, node: &SyntaxNode) -> TypeId {
        let rules = self.checker.symbols.dialect().rules();
        let children: Vec<_> = node.children().collect();
        if children.len() < 2 {
            return self
                .checker
                .legacy_type_from_outcome(self.checker.unknown_type_outcome(node.text_range()));
        }

        let lhs_node = &children[0];
        let rhs_node = &children[children.len() - 1];
        let lhs_type = self.check_expression(lhs_node);
        let rhs_type = self.check_expression(rhs_node);

        let op = BinaryOp::from_node(node);
        if op.is_arithmetic()
            && let Some(message) = self.strict_enum_arithmetic(&[lhs_type, rhs_type])
        {
            return self.checker.legacy_diagnostic_type(
                DiagnosticCode::InvalidOperation,
                node.text_range(),
                message,
            );
        }
        // `p = 0` and `0 <> p` compare a pointer with `NULL`, as CODESYS code tests one
        // (specification 02 §4.2); the ordering of a pointer stays refused.
        let (lhs_type, rhs_type) = if matches!(op, BinaryOp::Eq | BinaryOp::Neq) {
            (
                self.checker
                    .take_zero_as_null(rhs_type, lhs_node)
                    .unwrap_or(lhs_type),
                self.checker
                    .take_zero_as_null(lhs_type, rhs_node)
                    .unwrap_or(rhs_type),
            )
        } else {
            (lhs_type, rhs_type)
        };
        let (lhs_type, rhs_type) = if op.is_comparison() || op.is_arithmetic() || op.is_logical() {
            self.contextual_numeric_operand_types(lhs_type, lhs_node, rhs_type, rhs_node)
        } else {
            (lhs_type, rhs_type)
        };

        if op.is_comparison() {
            self.warn_float_equality(lhs_type, rhs_type, op, node.text_range());
            self.check_comparable(lhs_type, rhs_type, op, node.text_range());
            TypeId::BOOL
        } else if op.is_logical() {
            // `16#0F AND 16#3C`: two bit string literal (or open) operands leave the operator open;
            // it takes the type where it goes (specification 05 §5.2.1).
            if let (Some(lhs_least), Some(rhs_least)) = (
                self.checker.open_bit_input_type(lhs_node),
                self.checker.open_bit_input_type(rhs_node),
            ) {
                let width = |ty: TypeId| {
                    self.checker
                        .resolved_type(ty)
                        .and_then(Type::bit_size)
                        .unwrap_or(0)
                };
                let least = if width(rhs_least) > width(lhs_least) {
                    rhs_least
                } else {
                    lhs_least
                };
                self.checker.record_open_bit_call(
                    node,
                    vec![lhs_node.clone(), rhs_node.clone()],
                    least,
                );
                return least;
            }
            self.common_bit_string_type(
                lhs_type,
                lhs_node.text_range(),
                rhs_type,
                rhs_node.text_range(),
                node.text_range(),
            )
        } else if op.is_arithmetic() {
            self.warn_literal_zero_divisor(op, rhs_node);
            let lhs_base = self.checker.resolve_subrange_base(lhs_type);
            let rhs_base = self.checker.resolve_subrange_base(rhs_type);
            if Self::is_temporal_type(lhs_base) || Self::is_temporal_type(rhs_base) {
                if let Some(result) = self.temporal_arithmetic_result(op, lhs_base, rhs_base) {
                    return result;
                }
                return self.checker.legacy_diagnostic_type(
                    DiagnosticCode::TypeMismatch,
                    node.text_range(),
                    "operand types are not a documented temporal arithmetic combination",
                );
            }
            if op == BinaryOp::Mod {
                let lhs = self.checker.resolve_subrange_base(lhs_type);
                let rhs = self.checker.resolve_subrange_base(rhs_type);
                let lhs_is_integer = self
                    .checker
                    .resolved_type(lhs)
                    .is_some_and(Type::is_integer);
                let rhs_is_integer = self
                    .checker
                    .resolved_type(rhs)
                    .is_some_and(Type::is_integer);
                if !lhs_is_integer || !rhs_is_integer {
                    return self.checker.legacy_diagnostic_type(
                        DiagnosticCode::TypeMismatch,
                        node.text_range(),
                        "MOD requires integer operands",
                    );
                }
            }
            // CODESYS parity (IEC_DEVIATIONS 2026-10-28): bit-string operands
            // participate in Add/Sub/Mul/Div as unsigned magnitudes of the
            // wider operand's width — the same family the logical operators
            // already admit. MOD keeps its integer-only gate above; other
            // profiles keep the rejection.
            if rules.values.bit_string_arithmetic {
                let bit_string = |type_id: TypeId| {
                    matches!(
                        self.checker.resolved_type(type_id),
                        Some(Type::Byte | Type::Word | Type::DWord | Type::LWord)
                    )
                };
                if bit_string(lhs_base) && bit_string(rhs_base) {
                    return self.common_bit_string_type(
                        lhs_type,
                        node.text_range(),
                        rhs_type,
                        node.text_range(),
                        node.text_range(),
                    );
                }
            }
            if let (Some(lhs_ty), Some(rhs_ty)) = (
                self.checker
                    .symbols
                    .type_by_id(self.checker.resolve_alias_type(lhs_type)),
                self.checker
                    .symbols
                    .type_by_id(self.checker.resolve_alias_type(rhs_type)),
            ) {
                if lhs_ty.is_float() && super::literals::is_untyped_real_literal_expr(rhs_node) {
                    return lhs_type;
                }
                if rhs_ty.is_float() && super::literals::is_untyped_real_literal_expr(lhs_node) {
                    return rhs_type;
                }
            }
            self.common_numeric_type(lhs_type, rhs_type, node.text_range())
        } else {
            self.checker
                .legacy_type_from_outcome(self.checker.unknown_type_outcome(node.text_range()))
        }
    }

    fn is_temporal_type(type_id: TypeId) -> bool {
        matches!(
            type_id,
            TypeId::TIME
                | TypeId::LTIME
                | TypeId::DATE
                | TypeId::LDATE
                | TypeId::TOD
                | TypeId::LTOD
                | TypeId::DT
                | TypeId::LDT
        )
    }

    fn temporal_arithmetic_result(&self, op: BinaryOp, lhs: TypeId, rhs: TypeId) -> Option<TypeId> {
        match (op, lhs, rhs) {
            (BinaryOp::Add | BinaryOp::Sub, TypeId::TIME, TypeId::TIME) => Some(TypeId::TIME),
            (BinaryOp::Add | BinaryOp::Sub, TypeId::LTIME, TypeId::LTIME) => Some(TypeId::LTIME),
            (BinaryOp::Add | BinaryOp::Sub, TypeId::TOD, TypeId::TIME) => Some(TypeId::TOD),
            (BinaryOp::Add | BinaryOp::Sub, TypeId::LTOD, TypeId::LTIME) => Some(TypeId::LTOD),
            (BinaryOp::Add | BinaryOp::Sub, TypeId::DT, TypeId::TIME) => Some(TypeId::DT),
            (BinaryOp::Add | BinaryOp::Sub, TypeId::LDT, TypeId::LTIME) => Some(TypeId::LDT),
            (BinaryOp::Sub, TypeId::DATE, TypeId::DATE)
            | (BinaryOp::Sub, TypeId::TOD, TypeId::TOD)
            | (BinaryOp::Sub, TypeId::DT, TypeId::DT) => Some(TypeId::TIME),
            (BinaryOp::Sub, TypeId::LDATE, TypeId::LDATE)
            | (BinaryOp::Sub, TypeId::LTOD, TypeId::LTOD)
            | (BinaryOp::Sub, TypeId::LDT, TypeId::LDT) => Some(TypeId::LTIME),
            (BinaryOp::Mul | BinaryOp::Div, TypeId::TIME, numeric)
                if self
                    .checker
                    .resolved_type(numeric)
                    .is_some_and(Type::is_numeric) =>
            {
                Some(TypeId::TIME)
            }
            (BinaryOp::Mul | BinaryOp::Div, TypeId::LTIME, numeric)
                if self
                    .checker
                    .resolved_type(numeric)
                    .is_some_and(Type::is_numeric) =>
            {
                Some(TypeId::LTIME)
            }
            _ => None,
        }
    }

    fn contextual_numeric_operand_types(
        &mut self,
        lhs_type: TypeId,
        lhs_node: &SyntaxNode,
        rhs_type: TypeId,
        rhs_node: &SyntaxNode,
    ) -> (TypeId, TypeId) {
        // A call that untyped bit string literals leave open takes the other operand's bit string
        // type (specification 05 §5.2.1).
        if self.checker.contextualize_open_bit(rhs_type, lhs_node) {
            return (rhs_type, rhs_type);
        }
        if self.checker.contextualize_open_bit(lhs_type, rhs_node) {
            return (lhs_type, lhs_type);
        }
        if let Some(common) = self
            .checker
            .unify_open_bit_with_literal(lhs_node, rhs_node)
            .or_else(|| self.checker.unify_open_bit_with_literal(rhs_node, lhs_node))
        {
            return (common, common);
        }
        // Comparisons do not enforce a subrange's bounds, so a literal takes the base type.
        if self
            .checker
            .is_contextual_base_int_literal(rhs_type, lhs_node)
            || self.checker.is_contextual_real_literal(rhs_type, lhs_node)
        {
            self.checker.record_expression_type(lhs_node, rhs_type);
            return (rhs_type, rhs_type);
        }
        if self
            .checker
            .is_contextual_base_int_literal(lhs_type, rhs_node)
            || self.checker.is_contextual_real_literal(lhs_type, rhs_node)
        {
            self.checker.record_expression_type(rhs_node, lhs_type);
            return (lhs_type, lhs_type);
        }
        (lhs_type, rhs_type)
    }

    /// The refusal of a bare name that `{attribute 'qualified_only'}` wants qualified: a value of
    /// such an enumeration (specification 02 §3.1), or a global of such a `VAR_GLOBAL` list of a
    /// namespace, reached from outside the namespace through a `USING` (specification 04,
    /// "Rules"). Inside the namespace its names are in scope without one, and stay valid.
    fn unqualified_name_refusal(&self, symbol: &Symbol, name: &str) -> Option<String> {
        let owner = symbol.parent.and_then(|id| self.checker.symbols.get(id))?;
        if matches!(symbol.kind, SymbolKind::EnumValue { .. }) && owner.modifiers.qualified_only {
            return Some(crate::attributes::unqualified_value_message(
                name,
                &owner.name,
            ));
        }
        if symbol.declared_qualifier != Some(VarQualifier::Global)
            || !symbol.modifiers.qualified_only
            || !matches!(owner.kind, SymbolKind::Namespace)
        {
            return None;
        }
        let resolver = self.checker.resolve_ref();
        let mut namespace = resolver.namespace_path_for_symbol(owner.id);
        namespace.push(owner.name.clone());
        if resolver.current_namespace_path().starts_with(&namespace) {
            return None;
        }
        let namespace = namespace.join(".");
        Some(format!(
            "'{name}' is a global of the namespace {namespace}, whose list is {{attribute 'qualified_only'}}: write {namespace}.{name}"
        ))
    }

    /// The refusal of arithmetic with a value of an enumeration declared `{attribute 'strict'}`,
    /// one of CODESYS's strict programming rules (specification 02 §3.1).
    fn strict_enum_arithmetic(&self, operands: &[TypeId]) -> Option<String> {
        operands.iter().find_map(|&operand| {
            let operand = self.checker.resolve_alias_type(operand);
            match self.checker.symbols.type_by_id(operand) {
                Some(Type::Enum { name, .. })
                    if self.checker.symbols.type_modifiers(operand).strict =>
                {
                    Some(format!(
                        "arithmetic with a value of {name}, which is {{attribute 'strict'}}"
                    ))
                }
                _ => None,
            }
        })
    }

    fn infer_unary_expr(&mut self, node: &SyntaxNode) -> TypeId {
        let operand = match node.children().next() {
            Some(child) => self.check_expression(&child),
            None => {
                return self.checker.legacy_type_from_outcome(
                    self.checker.unknown_type_outcome(node.text_range()),
                );
            }
        };

        let op = UnaryOp::from_node(node);
        let operand = self.checker.deref_reference_type(operand);

        match op {
            UnaryOp::Neg => {
                if operand == TypeId::UNKNOWN {
                    return self
                        .checker
                        .legacy_suppressed_type(DiagnosticCode::CannotResolve, node.text_range());
                }
                if let Some(ty) = self.checker.resolved_type(operand)
                    && ty.is_numeric()
                {
                    return operand;
                }
                self.checker.legacy_diagnostic_type(
                    DiagnosticCode::TypeMismatch,
                    node.text_range(),
                    "negation requires numeric type",
                )
            }
            UnaryOp::Not => {
                // `NOT 16#00FF`: a bit string literal operand leaves the operator open, and it
                // takes the type where it goes (specification 05 §5.2.1).
                if let Some(child) = node.children().next()
                    && let Some(least) = self.checker.open_bit_input_type(&child)
                {
                    self.checker.record_open_bit_call(node, vec![child], least);
                    return least;
                }
                self.unary_bit_string_type(operand, node.text_range())
            }
            UnaryOp::Unknown => self
                .checker
                .legacy_type_from_outcome(self.checker.unknown_type_outcome(node.text_range())),
        }
    }

    pub(super) fn check_boolean(&mut self, type_id: TypeId, range: TextRange) {
        let type_id = self.checker.resolve_alias_type(type_id);
        if type_id != TypeId::BOOL && type_id != TypeId::UNKNOWN {
            self.checker.diagnostics.error(
                DiagnosticCode::TypeMismatch,
                range,
                "expected BOOL type",
            );
        }
    }

    pub(super) fn check_comparable(
        &mut self,
        lhs: TypeId,
        rhs: TypeId,
        op: BinaryOp,
        range: TextRange,
    ) {
        self.check_comparable_with_deref_retry(lhs, rhs, op, range, true);
    }

    fn check_comparable_with_deref_retry(
        &mut self,
        lhs: TypeId,
        rhs: TypeId,
        op: BinaryOp,
        range: TextRange,
        allow_deref_retry: bool,
    ) {
        let lhs = self.checker.resolve_subrange_base(lhs);
        let rhs = self.checker.resolve_subrange_base(rhs);
        if matches!(
            op,
            BinaryOp::Lt | BinaryOp::LtEq | BinaryOp::Gt | BinaryOp::GtEq
        ) && (self.checker.is_reference_like_type(lhs)
            || self.checker.is_reference_like_type(rhs))
        {
            self.checker.diagnostics.error(
                DiagnosticCode::TypeMismatch,
                range,
                "reference and pointer values support equality comparisons only",
            );
            return;
        }
        if (lhs == TypeId::NULL && self.checker.is_reference_like_type(rhs))
            || (rhs == TypeId::NULL && self.checker.is_reference_like_type(lhs))
        {
            return;
        }
        // Most types are comparable to themselves; two values of one interface type for equality
        // only, which the ordering check above already refused (IEC 61131-3 §6.6.6.5.1). A
        // reference compares with the other spelling of its type (specification 02 §4.1).
        if self.checker.symbols.same_type(lhs, rhs) {
            if matches!(
                self.checker.symbols.type_by_id(lhs),
                Some(
                    Type::Array { .. }
                        | Type::Struct { .. }
                        | Type::Union { .. }
                        | Type::FunctionBlock { .. }
                        | Type::Class { .. }
                )
            ) {
                self.checker.diagnostics.error(
                    DiagnosticCode::TypeMismatch,
                    range,
                    "aggregate and instance values are not directly comparable",
                );
                return;
            }
            return;
        }

        // Numeric types are comparable to each other
        if let (Some(l), Some(r)) = (
            self.checker.symbols.type_by_id(lhs),
            self.checker.symbols.type_by_id(rhs),
        ) {
            if l.is_numeric() && r.is_numeric() {
                if self.checker.wider_numeric(lhs, rhs).is_none() {
                    // CODESYS parity (IEC_DEVIATIONS 2026-10-28): two integer
                    // operands always compare — mixed-sign pairs promote
                    // through a common magnitude instead of faulting. REAL
                    // pairs keep the accuracy diagnostic.
                    if self.checker.is_integer_bit_string_binding(lhs, rhs) {
                        return;
                    }
                    self.checker.diagnostics.error(
                        DiagnosticCode::TypeMismatch,
                        range,
                        "numeric operands have no accuracy-preserving common type",
                    );
                }
                return;
            }
            if matches!((l, r), (Type::String { .. }, Type::String { .. }))
                || matches!((l, r), (Type::WString { .. }, Type::WString { .. }))
            {
                return;
            }
        }

        // Unknown types are allowed (might be resolved later)
        if lhs == TypeId::UNKNOWN || rhs == TypeId::UNKNOWN {
            return;
        }

        // CODESYS reference auto-deref extends to equality comparisons: a
        // REFERENCE operand takes part as the value it denotes. Retry once
        // with the references replaced by their targets; ordering
        // comparisons never retry (an explicit `^` stays required, spec 05).
        if allow_deref_retry && matches!(op, BinaryOp::Eq | BinaryOp::Neq) {
            let derefed_lhs = self.checker.deref_reference_type(lhs);
            let derefed_rhs = self.checker.deref_reference_type(rhs);
            if derefed_lhs != lhs || derefed_rhs != rhs {
                self.check_comparable_with_deref_retry(derefed_lhs, derefed_rhs, op, range, false);
                return;
            }
        }

        // CODESYS parity (IEC_DEVIATIONS 2026-10-28): integer and bit-string
        // operands compare freely across their families (INT vs BYTE,
        // BYTE vs WORD, DINT vs DWORD) — the runtime promotes both sides
        // to a common magnitude. BOOL and non-scalar pairs keep the error.
        if self.checker.is_integer_bit_string_binding(lhs, rhs) {
            return;
        }

        self.checker.diagnostics.error(
            DiagnosticCode::TypeMismatch,
            range,
            "types are not comparable",
        );
    }

    pub(super) fn common_bit_string_type(
        &mut self,
        lhs: TypeId,
        lhs_range: TextRange,
        rhs: TypeId,
        rhs_range: TextRange,
        range: TextRange,
    ) -> TypeId {
        let lhs = self.checker.resolve_subrange_base(lhs);
        let rhs = self.checker.resolve_subrange_base(rhs);
        if lhs == TypeId::UNKNOWN || rhs == TypeId::UNKNOWN {
            return self
                .checker
                .legacy_suppressed_type(DiagnosticCode::CannotResolve, range);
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

    fn warn_float_equality(&mut self, lhs: TypeId, rhs: TypeId, op: BinaryOp, range: TextRange) {
        if !matches!(op, BinaryOp::Eq | BinaryOp::Neq) {
            return;
        }

        let lhs = self.checker.resolve_subrange_base(lhs);
        let rhs = self.checker.resolve_subrange_base(rhs);
        let lhs_is_float = self.checker.resolved_type(lhs).is_some_and(Type::is_float);
        let rhs_is_float = self.checker.resolved_type(rhs).is_some_and(Type::is_float);

        if lhs_is_float || rhs_is_float {
            self.checker.diagnostics.warning(
                DiagnosticCode::FloatingPointEquality,
                range,
                "floating-point equality comparison may produce unexpected results",
            );
        }
    }

    fn warn_literal_zero_divisor(&mut self, op: BinaryOp, rhs_node: &SyntaxNode) {
        if !matches!(op, BinaryOp::Div | BinaryOp::Mod) || !is_zero_numeric_literal_expr(rhs_node) {
            return;
        }

        let message = if matches!(op, BinaryOp::Div) {
            "division by literal zero will fault at runtime"
        } else {
            "MOD by literal zero will fault at runtime"
        };
        self.checker.diagnostics.warning(
            DiagnosticCode::LiteralDivisionByZero,
            rhs_node.text_range(),
            message,
        );
    }

    pub(super) fn common_numeric_type(
        &mut self,
        lhs: TypeId,
        rhs: TypeId,
        range: TextRange,
    ) -> TypeId {
        let lhs = self
            .checker
            .deref_reference_type(self.checker.resolve_subrange_base(lhs));
        let rhs = self
            .checker
            .deref_reference_type(self.checker.resolve_subrange_base(rhs));
        if lhs == TypeId::UNKNOWN || rhs == TypeId::UNKNOWN {
            return self
                .checker
                .legacy_suppressed_type(DiagnosticCode::CannotResolve, range);
        }
        let lhs_ty = self.checker.symbols.type_by_id(lhs);
        let rhs_ty = self.checker.symbols.type_by_id(rhs);

        match (lhs_ty, rhs_ty) {
            (Some(l), Some(r)) if l.is_numeric() && r.is_numeric() => {
                self.checker.wider_numeric(lhs, rhs).unwrap_or_else(|| {
                    self.checker.legacy_diagnostic_type(
                        DiagnosticCode::TypeMismatch,
                        range,
                        "numeric operands have no accuracy-preserving common type",
                    )
                })
            }
            (None, _) | (_, None) => self
                .checker
                .legacy_type_from_outcome(self.checker.unknown_type_outcome(range)),
            _ => self.checker.legacy_diagnostic_type(
                DiagnosticCode::TypeMismatch,
                range,
                "operands must be numeric types",
            ),
        }
    }
}
