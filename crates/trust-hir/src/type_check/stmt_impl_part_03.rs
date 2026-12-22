impl<'a, 'b> StmtChecker<'a, 'b> {
    fn check_case_branch(
        &mut self,
        node: &SyntaxNode,
        selector_type: TypeId,
        tracker: &mut CaseLabelTracker,
        initial_state: bool,
    ) -> bool {
        let saved = self.checker.return_value_definitely_assigned;
        self.checker.return_value_definitely_assigned = initial_state;

        // Check that case labels are compatible with selector type
        for child in node.children() {
            match child.kind() {
                SyntaxKind::CaseLabel => self.check_case_label(&child, selector_type, tracker),
                SyntaxKind::Subrange => self.check_case_subrange(&child, selector_type, tracker),
                _ if is_expression_kind(child.kind()) => {
                    self.check_case_label_expr(&child, selector_type, tracker);
                }
                _ if is_statement_kind(child.kind()) => self.check_statement(&child),
                _ => {}
            }
        }

        let exit_state = self.checker.return_value_definitely_assigned;
        self.checker.return_value_definitely_assigned = saved;
        exit_state
    }

    fn check_case_label(
        &mut self,
        node: &SyntaxNode,
        selector_type: TypeId,
        tracker: &mut CaseLabelTracker,
    ) {
        if let Some(subrange) = node.children().find(|n| n.kind() == SyntaxKind::Subrange) {
            self.check_case_subrange(&subrange, selector_type, tracker);
            return;
        }

        if let Some(expr) = node.children().find(|n| is_expression_kind(n.kind())) {
            self.check_case_label_expr(&expr, selector_type, tracker);
        }
    }

    fn check_case_subrange(
        &mut self,
        node: &SyntaxNode,
        selector_type: TypeId,
        tracker: &mut CaseLabelTracker,
    ) {
        let expr_children: Vec<_> = node
            .children()
            .filter(|n| is_expression_kind(n.kind()))
            .collect();
        let selector_type = self.checker.resolve_alias_type(selector_type);
        if expr_children.len() == 2
            && matches!(
                self.checker.symbols.type_by_id(selector_type),
                Some(Type::String { .. } | Type::WString { .. } | Type::AnyString)
            )
        {
            self.checker.diagnostics.error(
                DiagnosticCode::InvalidOperation,
                node.text_range(),
                "CASE subranges are not supported for STRING/WSTRING selectors",
            );
            return;
        }

        let bounds: Vec<Option<i64>> = expr_children
            .iter()
            .map(|child| self.check_case_label_value(child, selector_type))
            .collect();
        match bounds.as_slice() {
            [Some(value)] => self.record_case_label_value(tracker, *value, node.text_range()),
            [Some(lower), Some(upper)] => {
                self.record_case_label_range(tracker, *lower, *upper, node.text_range());
            }
            [] if node.kind() == SyntaxKind::Subrange => {
                self.checker.diagnostics.error(
                    DiagnosticCode::TypeMismatch,
                    node.text_range(),
                    "case label type must match selector type",
                );
            }
            _ => {}
        }
    }

    fn check_case_label_expr(
        &mut self,
        expr: &SyntaxNode,
        selector_type: TypeId,
        tracker: &mut CaseLabelTracker,
    ) {
        if let Some(value) = self.check_case_label_value(expr, selector_type) {
            self.record_case_label_value(tracker, value, expr.text_range());
        }
    }

    /// Checks the label, or the label range's end, `expr` against a selector of type
    /// `selector_type` and gives its number, by which a second label of it is found. A constant that
    /// the table of constants holds no number for, such as a `BOOL`, is a label without one: the
    /// build compares its value.
    fn check_case_label_value(&mut self, expr: &SyntaxNode, selector_type: TypeId) -> Option<i64> {
        if !self.is_case_label_expr(expr) {
            let message = self.not_a_case_label(expr);
            self.checker
                .diagnostics
                .error(DiagnosticCode::InvalidOperation, expr.text_range(), message);
            return None;
        }
        let label_type = self.check_expression(expr);
        if !self.checker.is_assignable(selector_type, label_type)
            && !self
                .checker
                .is_contextual_case_int_literal(selector_type, expr)
            && !self.checker.is_contextual_real_literal(selector_type, expr)
        {
            self.checker.diagnostics.error(
                DiagnosticCode::TypeMismatch,
                expr.text_range(),
                "case label type must match selector type",
            );
        }
        if !self.case_label_tracks_integer_value(selector_type) {
            return None;
        }
        if expr.descendants().any(|node| self.names_a_constant(&node)) {
            return self.checker.try_eval_const_int_expr(expr).ok();
        }
        self.checker.require_const_int_expr(
            expr,
            "case label must be a literal, enum value, or constant",
        )
    }

    /// Why `label`, which is no literal, enumeration value or constant, is no `CASE` label: a part
    /// of a constant whose type holds members is named as such (specification 03 §3).
    fn not_a_case_label(&self, label: &SyntaxNode) -> String {
        self.checker
            .symbols
            .constant_part_refusal(label, self.checker.current_scope)
            .unwrap_or_else(|| "case label must be a literal, enum value, or constant".to_string())
    }

    fn is_case_label_expr(&mut self, expr: &SyntaxNode) -> bool {
        match expr.kind() {
            SyntaxKind::Literal => true,
            SyntaxKind::ParenExpr => expr
                .children()
                .find(|child| is_expression_kind(child.kind()))
                .is_some_and(|child| self.is_case_label_expr(&child)),
            SyntaxKind::UnaryExpr => {
                let is_neg = expr
                    .descendants_with_tokens()
                    .filter_map(|e| e.into_token())
                    .any(|token| token.kind() == SyntaxKind::Minus);
                if !is_neg {
                    return false;
                }
                expr.children()
                    .find(|child| is_expression_kind(child.kind()))
                    .is_some_and(|child| self.is_case_label_expr(&child))
            }
            SyntaxKind::NameRef => {
                self.names_a_constant(expr)
                    || self
                        .checker
                        .resolve_ref()
                        .get_name_from_ref(expr)
                        .and_then(|name| {
                            self.checker
                                .symbols
                                .resolve(&name, self.checker.current_scope)
                        })
                        .and_then(|id| self.checker.symbols.get(id))
                        .is_some_and(|symbol| matches!(symbol.kind, SymbolKind::EnumValue { .. }))
            }
            // CODESYS qualified enum member access (`EnumType.Member`, optionally
            // namespace-qualified), or a constant with its namespaces in front.
            SyntaxKind::FieldExpr => {
                self.names_a_constant(expr)
                    || self
                        .checker
                        .resolve_ref()
                        .resolve_qualified_enum_member(expr)
                        .is_some()
            }
            _ => false,
        }
    }

    /// Whether `expr` is a constant's name, alone or with its namespaces in front
    /// (`Errors.ERR_OK`).
    fn names_a_constant(&mut self, expr: &SyntaxNode) -> bool {
        let symbol = match expr.kind() {
            SyntaxKind::NameRef => self
                .checker
                .resolve_ref()
                .get_name_from_ref(expr)
                .and_then(|name| {
                    self.checker
                        .symbols
                        .resolve(&name, self.checker.current_scope)
                }),
            SyntaxKind::FieldExpr => self
                .checker
                .resolve_ref()
                .resolve_namespace_qualified_symbol(expr),
            _ => None,
        };
        symbol
            .and_then(|id| self.checker.symbols.get(id))
            .is_some_and(|symbol| matches!(symbol.kind, SymbolKind::Constant))
    }

    fn is_case_selector_type(&self, type_id: TypeId) -> bool {
        let resolved = self.checker.resolve_alias_type(type_id);
        matches!(
            self.checker.symbols.type_by_id(resolved),
            Some(
                Type::Bool
                    | Type::SInt
                    | Type::Int
                    | Type::DInt
                    | Type::LInt
                    | Type::USInt
                    | Type::UInt
                    | Type::UDInt
                    | Type::ULInt
                    | Type::Real
                    | Type::LReal
                    | Type::Byte
                    | Type::Word
                    | Type::DWord
                    | Type::LWord
                    | Type::Time
                    | Type::LTime
                    | Type::Date
                    | Type::LDate
                    | Type::Tod
                    | Type::LTod
                    | Type::Dt
                    | Type::Ldt
                    | Type::String { .. }
                    | Type::WString { .. }
                    | Type::Char
                    | Type::WChar
                    | Type::Enum { .. }
                    | Type::Subrange { .. }
                    | Type::Any
                    | Type::AnyInt
                    | Type::AnyReal
                    | Type::AnyNum
                    | Type::AnyBit
                    | Type::AnyString
                    | Type::AnyDate
            )
        )
    }

    fn case_label_tracks_integer_value(&self, type_id: TypeId) -> bool {
        let resolved = self.checker.resolve_alias_type(type_id);
        matches!(
            self.checker.symbols.type_by_id(resolved),
            Some(
                Type::Bool
                    | Type::SInt
                    | Type::Int
                    | Type::DInt
                    | Type::LInt
                    | Type::USInt
                    | Type::UInt
                    | Type::UDInt
                    | Type::ULInt
                    | Type::Byte
                    | Type::Word
                    | Type::DWord
                    | Type::LWord
                    | Type::Enum { .. }
                    | Type::Subrange { .. }
                    | Type::AnyInt
                    | Type::AnyBit
            )
        )
    }

    fn case_labels_cover_enum(&self, selector_type: TypeId, tracker: &CaseLabelTracker) -> bool {
        let resolved = self.checker.resolve_alias_type(selector_type);
        let Some(Type::Enum { values, .. }) = self.checker.symbols.type_by_id(resolved) else {
            return false;
        };
        if values.is_empty() {
            return false;
        }
        values.iter().all(|(_, value)| tracker.covers(*value))
    }
}
