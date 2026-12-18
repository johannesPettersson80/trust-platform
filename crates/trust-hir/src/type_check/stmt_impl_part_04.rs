impl<'a, 'b> StmtChecker<'a, 'b> {
    fn check_return_stmt(&mut self, node: &SyntaxNode) {
        self.refuse_leaving_finally(node, "RETURN", false);
        let return_expr = node.children().find(|n| is_expression_kind(n.kind()));
        if return_expr.is_some() {
            self.checker.saw_return_value = true;
            self.checker.return_value_definitely_assigned = true;
        }

        match (self.checker.current_function_return, return_expr) {
            (Some(expected), Some(expr)) if expected != TypeId::VOID => {
                let actual = self.check_expression(&expr);
                let actual = if self.checker.contextualize_open_bit(expected, &expr) {
                    expected
                } else {
                    actual
                };
                let errors_before = self.checker.diagnostics.error_count();
                if !self.checker.is_assignable(expected, actual)
                    && !self.checker.is_contextual_int_literal(expected, &expr)
                    && !self.checker.is_contextual_real_literal(expected, &expr)
                {
                    self.checker.diagnostics.error(
                        DiagnosticCode::InvalidReturnType,
                        expr.text_range(),
                        format!(
                            "return type mismatch: expected '{}', found '{}'",
                            self.checker.type_name(expected),
                            self.checker.type_name(actual)
                        ),
                    );
                }
                if self.checker.diagnostics.error_count() == errors_before {
                    self.checker
                        .check_untyped_literal_range(expected, &expr, true);
                }
            }
            (Some(expected), None)
                if expected != TypeId::VOID
                    && !self.checker.return_value_definitely_assigned
                    && self.result_must_be_assigned() =>
            {
                self.checker.diagnostics.error(
                    DiagnosticCode::MissingReturn,
                    node.text_range(),
                    "missing return value",
                );
            }
            (None, Some(expr)) | (Some(TypeId::VOID), Some(expr)) => {
                self.checker.diagnostics.error(
                    DiagnosticCode::InvalidReturnType,
                    expr.text_range(),
                    "unexpected return value in procedure",
                );
            }
            _ => {}
        }
    }

    /// Emits missing return diagnostics after statement checks, where the result must be assigned
    /// ([`Self::result_must_be_assigned`]).
    pub fn finish_return_checks(&mut self, node: &SyntaxNode) {
        if let Some(expected) = self.checker.current_function_return
            && expected != TypeId::VOID
            && !self.checker.saw_return_value
            && self.result_must_be_assigned()
        {
            self.checker.diagnostics.error(
                DiagnosticCode::MissingReturn,
                node.text_range(),
                "missing return value",
            );
        }
    }

    /// Whether the checked function or method must assign its result (`E206`, specification 04,
    /// rule 2 of section 2): under the IEC rules, but not in an `ABSTRACT` method, which has no
    /// implementation to assign it in, as the classes and function blocks that derive from its
    /// owner implement it (IEC 61131-3 Ed.3 §6.6.5.8.3). Under the CODESYS profile an unassigned
    /// result is the default value of its type, without a diagnostic.
    fn result_must_be_assigned(&self) -> bool {
        let rules = self.checker.symbols.dialect().rules();
        rules.declarations.function_result == crate::dialect::FunctionResult::RequireAssignment
            && !self
                .checker
                .current_pou_symbol
                .and_then(|id| self.checker.symbols.get(id))
                .is_some_and(|pou| pou.modifiers.is_abstract)
    }

    fn check_expr_stmt(&mut self, node: &SyntaxNode) {
        // Just type-check the expression to catch any errors
        if let Some(expr) = node.children().next() {
            self.check_expression(&expr);
        }
    }

    fn check_statement_children(&mut self, node: &SyntaxNode) {
        for child in node.children() {
            if is_statement_kind(child.kind()) {
                self.check_statement(&child);
            }
        }
    }

    fn check_statement_children_with_state(
        &mut self,
        node: &SyntaxNode,
        initial_state: bool,
    ) -> bool {
        let saved = self.checker.return_value_definitely_assigned;
        self.checker.return_value_definitely_assigned = initial_state;
        self.check_statement_children(node);
        let exit_state = self.checker.return_value_definitely_assigned;
        self.checker.return_value_definitely_assigned = saved;
        exit_state
    }

    pub(super) fn check_loop_restriction(&mut self, symbol_id: SymbolId, range: TextRange) {
        for ctx in &self.checker.loop_stack {
            if ctx.restricted.contains(&symbol_id) {
                self.checker.diagnostics.error(
                    DiagnosticCode::InvalidOperation,
                    range,
                    "FOR loop control variables must not be modified in the loop body",
                );
                break;
            }
        }
    }

    fn record_case_label_value(
        &mut self,
        tracker: &mut CaseLabelTracker,
        value: i64,
        range: TextRange,
    ) {
        if tracker.ints.contains_key(&value)
            || tracker
                .ranges
                .iter()
                .any(|(lower, upper)| value >= *lower && value <= *upper)
        {
            self.checker.diagnostics.error(
                DiagnosticCode::InvalidOperation,
                range,
                "duplicate CASE label",
            );
            return;
        }

        tracker.ints.insert(value, range);
    }

    fn record_case_label_range(
        &mut self,
        tracker: &mut CaseLabelTracker,
        start: i64,
        end: i64,
        range: TextRange,
    ) {
        if start > end {
            self.checker.diagnostics.error(
                DiagnosticCode::InvalidOperation,
                range,
                "CASE range lower bound exceeds upper bound",
            );
            return;
        }
        let (lower, upper) = (start, end);
        let overlaps_value = tracker
            .ints
            .keys()
            .any(|value| *value >= lower && *value <= upper);
        let overlaps_range = tracker
            .ranges
            .iter()
            .any(|(r_lower, r_upper)| !(upper < *r_lower || lower > *r_upper));

        if overlaps_value || overlaps_range {
            self.checker.diagnostics.error(
                DiagnosticCode::InvalidOperation,
                range,
                "duplicate CASE label",
            );
            return;
        }

        tracker.ranges.push((lower, upper));
    }

    fn reference_bind_target(&self, type_id: TypeId) -> Option<TypeId> {
        let resolved = self.checker.resolve_alias_type(type_id);
        match self.checker.symbols.type_by_id(resolved)? {
            Type::Reference { target, .. } => Some(*target),
            _ => None,
        }
    }

    fn check_ref_bind_assignment(&mut self, target: &SyntaxNode, value: &SyntaxNode) {
        let target_type = self.checker.expr().check_expression(target);
        let value_type = self.checker.expr().check_expression(value);

        if target_type == TypeId::UNKNOWN || value_type == TypeId::UNKNOWN {
            return;
        }

        let Some(referenced) = self.reference_bind_target(target_type) else {
            self.checker.diagnostics.error(
                DiagnosticCode::TypeMismatch,
                target.text_range(),
                "REF= target must be a REFERENCE variable",
            );
            return;
        };

        if value_type == TypeId::NULL {
            return;
        }

        // `ref REF= 0` clears the reference (CODESYS parity).
        if value.kind() == SyntaxKind::Literal && value.text().to_string().trim() == "0" {
            return;
        }

        let resolved_value = self.checker.resolve_alias_type(value_type);
        match self.checker.symbols.type_by_id(resolved_value) {
            Some(Type::Pointer { .. }) => {
                self.checker.diagnostics.error(
                    DiagnosticCode::TypeMismatch,
                    value.text_range(),
                    "REF= source must be a REFERENCE or an assignable variable; use REF() for pointers",
                );
            }
            Some(Type::Reference { .. }) => {
                let Some(source) = self.reference_bind_target(value_type) else {
                    return;
                };
                let compatible = self.checker.reference_types_compatible(referenced, source)
                    || self.checker.reference_types_compatible(source, referenced);
                if !compatible {
                    let target_name = self.checker.type_name(referenced);
                    let source_name = self.checker.type_name(source);
                    self.checker.diagnostics.error(
                        DiagnosticCode::TypeMismatch,
                        value.text_range(),
                        format!(
                            "REF= requires compatible reference types: '{}' vs '{}'",
                            target_name, source_name
                        ),
                    );
                }
            }
            _ => {
                if !self.checker.is_valid_lvalue(value) {
                    self.checker.diagnostics.error(
                        DiagnosticCode::TypeMismatch,
                        value.text_range(),
                        "REF= source must be an assignable variable or reference",
                    );
                    return;
                }

                let resolved_source = self.checker.assignment_target_symbol(value);
                if let Some(resolved) = &resolved_source
                    && !resolved.accessible
                {
                    return;
                }
                if self
                    .checker
                    .is_constant_target_with_resolved(value, resolved_source.as_ref())
                {
                    self.checker.diagnostics.error(
                        DiagnosticCode::ConstantModification,
                        value.text_range(),
                        "cannot bind REF= to a constant",
                    );
                    return;
                }

                let compatible = resolved_value == self.checker.resolve_alias_type(referenced)
                    || self.checker.reference_types_compatible(referenced, value_type)
                    || self
                        .checker
                        .reference_target_binds_lvalue(referenced, value_type);
                if !compatible {
                    let target_name = self.checker.type_name(referenced);
                    let value_name = self.checker.type_name(value_type);
                    self.checker.diagnostics.error(
                        DiagnosticCode::TypeMismatch,
                        value.text_range(),
                        format!(
                            "REF= requires matching types: REFERENCE TO '{}' vs '{}'",
                            target_name, value_name
                        ),
                    );
                }
            }
        }
    }

    fn check_ref_assignment(&mut self, target: &SyntaxNode, value: &SyntaxNode) {
        let target_type = self.checker.expr().check_expression(target);
        let value_type = self.checker.expr().check_expression(value);

        if target_type == TypeId::UNKNOWN || value_type == TypeId::UNKNOWN {
            return;
        }

        let Some(target_ref) = self.reference_attempt_operand(target_type) else {
            self.checker.diagnostics.error(
                DiagnosticCode::TypeMismatch,
                target.text_range(),
                "reference assignment requires REF_TO or POINTER TO target",
            );
            return;
        };

        if value_type == TypeId::NULL {
            return;
        }

        let Some(source_ref) = self.reference_attempt_operand(value_type) else {
            self.checker.diagnostics.error(
                DiagnosticCode::TypeMismatch,
                value.text_range(),
                "reference assignment requires REF_TO or POINTER TO source",
            );
            return;
        };

        let compatible = match (target_ref, source_ref) {
            (
                ReferenceAttemptOperand::Pointer(target),
                ReferenceAttemptOperand::Pointer(source),
            ) => self.checker.resolve_alias_type(target) == self.checker.resolve_alias_type(source),
            (ReferenceAttemptOperand::Pointer(_), _) | (_, ReferenceAttemptOperand::Pointer(_)) => {
                false
            }
            (target, source) => {
                let target = target.target();
                let source = source.target();
                // With an interface on one side and a class, function block or interface on the
                // other, the instance's class decides at run time: a class may implement both
                // (IEC 61131-3 Ed.3 §6.6.6.7.3 EXAMPLE 2, `interf2 ?= interf1`; specification 06,
                // "Assignment Attempt"). Two classes must be related, as no instance is of both.
                let interface_attempt = (self.is_interface_type(target)
                    && self.is_object_type(source))
                    || (self.is_interface_type(source) && self.is_object_type(target));
                interface_attempt
                    || self.checker.reference_types_compatible(target, source)
                    || self.checker.reference_types_compatible(source, target)
            }
        };

        if !compatible {
            let target_name = self.checker.type_name(target_ref.target());
            let source_name = self.checker.type_name(source_ref.target());
            self.checker.diagnostics.error(
                DiagnosticCode::TypeMismatch,
                value.text_range(),
                format!(
                    "reference assignment requires compatible types: '{}' vs '{}'",
                    target_name, source_name
                ),
            );
        }
    }

    /// Whether `type_id` is an interface type.
    fn is_interface_type(&self, type_id: TypeId) -> bool {
        let resolved = self.checker.resolve_alias_type(type_id);
        matches!(
            self.checker.symbols.type_by_id(resolved),
            Some(Type::Interface { .. })
        )
    }

    /// Whether `type_id` is a class, function block or interface type: the instances of the
    /// object-oriented features (IEC 61131-3 Ed.3 §6.6).
    fn is_object_type(&self, type_id: TypeId) -> bool {
        let resolved = self.checker.resolve_alias_type(type_id);
        matches!(
            self.checker.symbols.type_by_id(resolved),
            Some(Type::Class { .. } | Type::FunctionBlock { .. } | Type::Interface { .. })
        )
    }

    fn reference_attempt_operand(&self, type_id: TypeId) -> Option<ReferenceAttemptOperand> {
        let resolved = self.checker.resolve_alias_type(type_id);
        match self.checker.symbols.type_by_id(resolved)? {
            Type::Reference { target, .. } => Some(ReferenceAttemptOperand::Reference(*target)),
            Type::Pointer { target } => Some(ReferenceAttemptOperand::Pointer(*target)),
            Type::Class { .. } | Type::FunctionBlock { .. } | Type::Interface { .. } => {
                Some(ReferenceAttemptOperand::Object(resolved))
            }
            _ => None,
        }
    }

    fn check_subrange_assignment(
        &mut self,
        target_type: TypeId,
        value: &SyntaxNode,
        value_type: TypeId,
    ) {
        let Some((_, lower, upper)) = self.checker.subrange_bounds(target_type) else {
            return;
        };

        if let Some((_, value_lower, value_upper)) = self.checker.subrange_bounds(value_type)
            && value_lower >= lower
            && value_upper <= upper
        {
            return;
        }

        let value_int = match exact_int_literal_value(value) {
            Some(value_int) => Some(value_int),
            None => self
                .checker
                .eval_const_int_expr_or_report(value)
                .map(i128::from),
        };
        if let Some(value_int) = value_int
            && (value_int < i128::from(lower) || value_int > i128::from(upper))
        {
            self.checker.diagnostics.error(
                DiagnosticCode::OutOfRange,
                value.text_range(),
                format!("value {} outside subrange {}..{}", value_int, lower, upper),
            );
        }
    }
}

#[derive(Clone, Copy)]
enum ReferenceAttemptOperand {
    Reference(TypeId),
    Pointer(TypeId),
    Object(TypeId),
}

impl ReferenceAttemptOperand {
    fn target(self) -> TypeId {
        match self {
            Self::Reference(target) | Self::Pointer(target) | Self::Object(target) => target,
        }
    }
}
