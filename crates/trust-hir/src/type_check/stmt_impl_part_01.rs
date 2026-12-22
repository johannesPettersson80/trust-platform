impl<'a, 'b> StmtChecker<'a, 'b> {
    // ========== Statement Checking ==========

    /// Checks a statement for type errors.
    pub fn check_statement(&mut self, node: &SyntaxNode) {
        match node.kind() {
            SyntaxKind::AssignStmt => self.check_assignment(node),
            SyntaxKind::IfStmt => self.check_if_stmt(node),
            SyntaxKind::TryStmt => self.check_try_stmt(node),
            SyntaxKind::ForStmt => self.check_for_stmt(node),
            SyntaxKind::WhileStmt => self.check_while_stmt(node),
            SyntaxKind::RepeatStmt => self.check_repeat_stmt(node),
            SyntaxKind::CaseStmt => self.check_case_stmt(node),
            SyntaxKind::ReturnStmt => self.check_return_stmt(node),
            SyntaxKind::ExprStmt => self.check_expr_stmt(node),
            SyntaxKind::ExitStmt => self.check_exit_stmt(node),
            SyntaxKind::ContinueStmt => self.check_continue_stmt(node),
            SyntaxKind::JmpStmt => self.check_jmp_stmt(node),
            SyntaxKind::LabelStmt => self.check_label_stmt(node),
            SyntaxKind::StmtList => {
                for child in node.children() {
                    self.check_statement(&child);
                }
            }
            _ => {}
        }
    }

    fn check_expression(&mut self, node: &SyntaxNode) -> TypeId {
        self.checker.expr().check_expression(node)
    }

    fn check_assignment(&mut self, node: &SyntaxNode) {
        let children: Vec<_> = node.children().collect();
        if children.len() < 2 {
            return;
        }

        let target = &children[0];
        let value = &children[1];
        let is_ref_assign = assignment_is_ref(node);
        let is_ref_bind = assignment_is_ref_bind(node);

        // Check target is a valid l-value
        if !self.checker.is_valid_lvalue(target) {
            self.checker.diagnostics.error(
                DiagnosticCode::InvalidAssignmentTarget,
                target.text_range(),
                "invalid assignment target",
            );
            return;
        }

        let resolved_target = self.checker.assignment_target_symbol(target);
        if let Some(resolved) = &resolved_target
            && !resolved.accessible
        {
            return;
        }

        // Check target is not a constant
        if self
            .checker
            .is_constant_target_with_resolved(target, resolved_target.as_ref())
        {
            self.checker.diagnostics.error(
                DiagnosticCode::ConstantModification,
                target.text_range(),
                "cannot assign to constant",
            );
            return;
        }

        // Under the CODESYS profile a value assigned to an input that is a reference writes the
        // variable the input names, not the input (DEV-031; specification 02 §4.4), so whether
        // the input itself is assigned waits for the value's type.
        let through_input = !is_ref_bind
            && !is_ref_assign
            && self
                .checker
                .is_codesys_reference_input(resolved_target.as_ref());
        if !through_input
            && !self
                .checker
                .check_assignable_target_symbol(target, resolved_target.as_ref())
        {
            return;
        }

        if let Some(resolved) = &resolved_target {
            self.check_loop_restriction(resolved.id, target.text_range());
        }

        if self.checker.is_return_target(target) {
            self.checker.saw_return_value = true;
            self.checker.return_value_definitely_assigned = true;
        }

        if is_ref_bind {
            self.check_ref_bind_assignment(target, value);
            return;
        }

        if is_ref_assign {
            self.check_ref_assignment(target, value);
            return;
        }

        // Check type compatibility
        let target_type = self
            .checker
            .type_of_assignment_target(target, resolved_target.as_ref());
        let value_type = self.check_expression(value);
        // A call that untyped bit string literals leave open takes the target's bit string type
        // (specification 05 §5.2.1).
        let value_type = if self.checker.contextualize_open_bit(target_type, value) {
            target_type
        } else {
            value_type
        };
        // `p := 0` clears a pointer, as CODESYS code writes it (specification 02 §4.2).
        let value_type = self
            .checker
            .take_zero_as_null(target_type, value)
            .unwrap_or(value_type);
        if through_input
            && !self
                .checker
                .writes_through_reference(target_type, value_type)
            && !self
                .checker
                .check_assignable_target_symbol(target, resolved_target.as_ref())
        {
            return;
        }
        // Under the CODESYS profile a reference assigned to a `REFERENCE TO` copies the value it
        // names into the variable the target names (specification 06 §2, rule 5), so the two
        // references must name values of one type.
        let Some((target_type, value_type)) = self.checker.copied_types(target_type, value_type)
        else {
            let message = format!(
                "cannot assign '{}' to '{}'",
                self.checker.type_name(value_type),
                self.checker.type_name(target_type)
            );
            self.checker.diagnostics.error(
                DiagnosticCode::IncompatibleAssignment,
                node.text_range(),
                message,
            );
            return;
        };
        let errors_before = self.checker.diagnostics.error_count();

        let is_context_int = self
            .checker
            .is_contextual_base_int_literal(target_type, value);
        let is_context_real = self.checker.is_contextual_real_literal(target_type, value);
        let is_context_char = self.checker.is_contextual_char_literal(target_type, value);
        if self.checker.is_assignable(target_type, value_type)
            || is_context_int
            || is_context_real
            || is_context_char
        {
            if self
                .checker
                .refuse_copy_into_abstract(target, target_type, value_type)
            {
                return;
            }
            if let Some(message) = self.strict_enum_assignment(target_type, value_type, value) {
                self.checker.diagnostics.error(
                    DiagnosticCode::IncompatibleAssignment,
                    node.text_range(),
                    message,
                );
                return;
            }
            // A contextual integer literal is checked against a subrange target by its own value;
            // passing the target here would make the subrange check accept any value.
            let checked_type = if is_context_real || is_context_char {
                target_type
            } else {
                value_type
            };
            self.check_subrange_assignment(target_type, value, checked_type);
            self.checker
                .check_string_literal_assignment(target_type, value, checked_type);
            if !is_context_int && !is_context_real && !is_context_char {
                self.checker
                    .warn_implicit_conversion(target_type, value_type, node.text_range());
            }
        } else {
            self.report_incompatible_assignment(node, value, target_type, value_type);
        }
        if self.checker.diagnostics.error_count() == errors_before {
            self.checker
                .check_untyped_literal_range(target_type, value, false);
        }
    }

    /// Reports a value that is not assignable to its target: an error, or a warning where
    /// CODESYS binds the two all the same.
    fn report_incompatible_assignment(
        &mut self,
        node: &SyntaxNode,
        value: &SyntaxNode,
        target_type: TypeId,
        value_type: TypeId,
    ) {
        let target_name = self.checker.type_name(target_type);
        let value_name = self.checker.type_name(value_type);
        let message = format!("cannot assign '{}' to '{}'", value_name, target_name);
        if self
            .checker
            .is_integer_bit_string_binding(target_type, value_type)
        {
            // CODESYS narrows integer/bit-string assignments silently
            // with a compiler warning; the signal stays as a warning
            // (IEC_DEVIATIONS 2026-10-28).
            self.checker.diagnostics.warning(
                DiagnosticCode::IncompatibleAssignment,
                node.text_range(),
                message,
            );
        } else if self
            .checker
            .is_pointer_target_lenient_binding(target_type, value_type, value)
        {
            // CODESYS binds vendor-idiom pointer targets (CHAR↔BYTE,
            // STRING vs byte buffers): silently from an explicit
            // ADR(...), with a warning from any other pointer source
            // (IEC_DEVIATIONS DEV-039).
            if !is_explicit_adr(value) {
                self.checker.diagnostics.warning(
                    DiagnosticCode::IncompatibleAssignment,
                    node.text_range(),
                    message,
                );
            }
        } else if self
            .checker
            .gives_the_pointer_behind(target_type, value_type, value)
        {
            self.checker.diagnostics.warning(
                DiagnosticCode::IncompatibleAssignment,
                node.text_range(),
                self.checker.pointer_behind_message(target_type, value),
            );
        } else {
            self.checker.diagnostics.error(
                DiagnosticCode::IncompatibleAssignment,
                node.text_range(),
                message,
            );
        }
    }

    /// The refusal of a value that CODESYS's strict programming rules keep out of an enumeration
    /// declared `{attribute 'strict'}` (specification 02 §3.1): a constant that is none of its
    /// values, or a value of another type that is no constant. A value of the enumeration itself,
    /// and a constant that is one of its values, are taken.
    fn strict_enum_assignment(
        &self,
        target: TypeId,
        source: TypeId,
        value: &SyntaxNode,
    ) -> Option<String> {
        let target = self.checker.resolve_alias_type(target);
        let Some(Type::Enum { name, values, .. }) = self.checker.symbols.type_by_id(target) else {
            return None;
        };
        if !self.checker.symbols.type_modifiers(target).strict
            || self.checker.resolve_alias_type(source) == target
        {
            return None;
        }
        match self.checker.try_eval_const_int_expr(value) {
            Ok(constant) if values.iter().any(|(_, member)| *member == constant) => None,
            Ok(constant) => Some(format!(
                "{constant} is none of the values of {name}, which is {{attribute 'strict'}}"
            )),
            Err(_) => Some(format!(
                "only a value of {name} or a constant that is one of its values can be assigned to it, as it is {{attribute 'strict'}}"
            )),
        }
    }

    fn check_if_stmt(&mut self, node: &SyntaxNode) {
        let incoming = self.checker.return_value_definitely_assigned;
        let mut branch_states = vec![self.check_statement_children_with_state(node, incoming)];

        // Check condition is boolean
        if let Some(expr) = first_expression_child(node) {
            let cond_type = self.check_expression(&expr);
            self.checker
                .expr()
                .check_boolean(cond_type, expr.text_range());
        }

        // Check nested statements
        for child in node.children() {
            match child.kind() {
                SyntaxKind::ElsifBranch | SyntaxKind::ElseBranch => {
                    if child.kind() == SyntaxKind::ElsifBranch
                        && let Some(expr) = first_expression_child(&child)
                    {
                        let cond_type = self.check_expression(&expr);
                        self.checker
                            .expr()
                            .check_boolean(cond_type, expr.text_range());
                    }
                    branch_states.push(self.check_statement_children_with_state(&child, incoming));
                }
                _ if is_statement_kind(child.kind()) => {}
                _ => {}
            }
        }

        let has_else = node
            .children()
            .any(|child| child.kind() == SyntaxKind::ElseBranch);
        if !has_else {
            branch_states.push(incoming);
        }
        self.checker.return_value_definitely_assigned =
            branch_states.into_iter().all(std::convert::identity);
    }
}
