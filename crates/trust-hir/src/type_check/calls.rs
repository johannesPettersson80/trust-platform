use super::*;

mod args;
mod exprs;
mod resolve;
mod special;
mod standard_fbs;

pub(in crate::type_check) use self::resolve::{NameLookupResult, NameResolveOutcome};

#[derive(Debug, Clone)]
pub(super) struct CallArg {
    pub(super) name: Option<SmolStr>,
    pub(super) expr: SyntaxNode,
    pub(super) range: TextRange,
    pub(super) assign: CallArgAssign,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CallArgAssign {
    Positional,
    Assign,
    Arrow,
    RefAssign,
}

#[derive(Debug, Clone)]
pub(super) struct ParamInfo {
    pub(super) name: SmolStr,
    pub(super) type_id: TypeId,
    pub(super) direction: ParamDirection,
}

#[derive(Debug, Clone)]
pub(super) struct BoundArgs {
    pub(super) assigned: Vec<Option<CallArg>>,
    pub(super) formal_call: bool,
}

#[derive(Debug, Clone)]
pub(super) struct CallTargetInfo {
    return_type: TypeId,
    param_owner: SymbolId,
    kind: SymbolKind,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct ResolvedSymbol {
    pub(super) id: SymbolId,
    pub(super) accessible: bool,
}

impl<'a, 'b> CallChecker<'a, 'b> {
    fn checked_call_result_type(
        &mut self,
        node: &SyntaxNode,
        call_target: &CallTargetInfo,
    ) -> TypeId {
        let used_as_statement = node
            .parent()
            .is_some_and(|parent| parent.kind() == SyntaxKind::ExprStmt);
        if !used_as_statement
            && (call_target.return_type == TypeId::VOID
                || matches!(call_target.kind, SymbolKind::FunctionBlock))
        {
            return self.checker.legacy_diagnostic_type(
                DiagnosticCode::TypeMismatch,
                node.text_range(),
                "a function block or void method call cannot be used as a value",
            );
        }
        call_target.return_type
    }

    pub(super) fn infer_call_expr(&mut self, node: &SyntaxNode) -> TypeId {
        let children: Vec<_> = node.children().collect();
        if children.is_empty() {
            return self
                .checker
                .legacy_type_from_outcome(self.checker.unknown_type_outcome(node.text_range()));
        }

        let callee = &children[0];

        // If it's a name reference, look up the symbol
        if callee.kind() == SyntaxKind::NameRef
            && let Some(name) = self.checker.resolve_ref().get_name_from_ref(callee)
        {
            if name.eq_ignore_ascii_case("REF") {
                return self.infer_ref_call(node);
            }
            if name.eq_ignore_ascii_case("NEW") || name.eq_ignore_ascii_case("__NEW") {
                return self.infer_new_call(node);
            }
            if name.eq_ignore_ascii_case("__DELETE") {
                return self.infer_ref_delete_call(node);
            }
            if name.eq_ignore_ascii_case("__ISVALIDREF") {
                return self.infer_is_valid_ref_call(node);
            }
            if name.eq_ignore_ascii_case("__QUERYINTERFACE") {
                return self.infer_query_interface_call(node);
            }
            if name.eq_ignore_ascii_case("TIME")
                && let Some(result) = self
                    .checker
                    .standard()
                    .infer_standard_function_call(&name, node)
            {
                return result;
            }
            match self
                .checker
                .resolve()
                .resolve_name_in_context_outcome(&name, callee.text_range())
            {
                NameResolveOutcome::Resolved(resolved) => {
                    if !resolved.accessible {
                        return self.checker.legacy_suppressed_type(
                            DiagnosticCode::CannotResolve,
                            callee.text_range(),
                        );
                    }
                    self.checker.record_resolved_symbol(callee, resolved.id);
                    let Some(call_target) =
                        self.checker.resolve_ref().resolve_call_target(resolved.id)
                    else {
                        return self.checker.legacy_diagnostic_type(
                            DiagnosticCode::UndefinedFunction,
                            callee.text_range(),
                            format!("'{}' is not callable", name),
                        );
                    };

                    self.check_call_arguments(call_target.param_owner, &call_target.kind, node);
                    return self.checked_call_result_type(node, &call_target);
                }
                NameResolveOutcome::Ambiguous => {
                    return self.checker.legacy_suppressed_type(
                        DiagnosticCode::CannotResolve,
                        callee.text_range(),
                    );
                }
                NameResolveOutcome::NotFound => {}
            }

            if let Some(result) = self
                .checker
                .standard()
                .infer_standard_function_call(&name, node)
            {
                return result;
            }

            // CODESYS textual action / program-scoped method call (vendor
            // extension): an action or method of the enclosing POU is
            // callable by its bare name (implicit self). A same-spelling
            // variable in scope keeps shadowing the member, because the
            // scope lookup above runs first.
            if let Some(pou_id) = self.checker.current_pou_symbol
                && let Some(child_id) = self.checker.symbols.resolve_child_symbol(pou_id, &name)
                && matches!(
                    self.checker.symbols.get(child_id).map(|s| &s.kind),
                    Some(SymbolKind::Action) | Some(SymbolKind::Method { .. })
                )
                && let Some(call_target) = self.checker.resolve_ref().resolve_call_target(child_id)
            {
                self.checker.record_resolved_symbol(callee, child_id);
                self.check_call_arguments(call_target.param_owner, &call_target.kind, node);
                return self.checked_call_result_type(node, &call_target);
            }

            return self.checker.legacy_diagnostic_type(
                DiagnosticCode::UndefinedFunction,
                callee.text_range(),
                format!("undefined function '{}'", name),
            );
        }

        if callee.kind() == SyntaxKind::FieldExpr {
            // CODESYS program-singleton access: `ProgramName.fbInst(...)`.
            if let Some(member_id) = self
                .checker
                .resolve_ref()
                .resolve_program_qualified_member(callee)
                && let Some(call_target) = self.checker.resolve_ref().resolve_call_target(member_id)
            {
                self.checker.record_resolved_symbol(callee, member_id);
                // A program's PRIVATE or PROTECTED method is its own (specification 04 §4); the call
                // is checked on, as one that names an INTERNAL function is.
                self.checker
                    .resolve()
                    .check_member_access(member_id, callee.text_range());
                self.check_call_arguments(call_target.param_owner, &call_target.kind, node);
                return self.checked_call_result_type(node, &call_target);
            }
            if let Some(symbol_id) = self
                .checker
                .resolve_ref()
                .resolve_namespace_qualified_symbol(callee)
            {
                self.checker.record_resolved_symbol(callee, symbol_id);
                // An INTERNAL function of a namespace is called only inside it (IEC 61131-3 Ed.3
                // §6.9.2); the call is checked on, so that its arguments are checked too.
                self.checker
                    .resolve()
                    .check_member_access(symbol_id, callee.text_range());
                if let Some(call_target) = self.checker.resolve_ref().resolve_call_target(symbol_id)
                {
                    self.check_call_arguments(call_target.param_owner, &call_target.kind, node);
                    return self.checked_call_result_type(node, &call_target);
                }
                return self.checker.legacy_diagnostic_type(
                    DiagnosticCode::UndefinedFunction,
                    callee.text_range(),
                    "qualified name is not callable",
                );
            }
            let field_children: Vec<_> = callee.children().collect();
            if field_children.len() >= 2 {
                let base = &field_children[0];
                let member = &field_children[1];
                let base_type = self.checker.expr().check_expression(base);
                if let Some(name) = self.checker.resolve_ref().get_name_from_ref(member)
                    && let Some(resolved) = self.checker.resolve().resolve_member_symbol_in_type(
                        base_type,
                        &name,
                        member.text_range(),
                    )
                {
                    if !resolved.accessible {
                        return self.checker.legacy_suppressed_type(
                            DiagnosticCode::CannotResolve,
                            member.text_range(),
                        );
                    }
                    self.checker.record_resolved_symbol(callee, resolved.id);
                    let Some(call_target) =
                        self.checker.resolve_ref().resolve_call_target(resolved.id)
                    else {
                        return self.checker.legacy_diagnostic_type(
                            DiagnosticCode::UndefinedFunction,
                            member.text_range(),
                            format!("'{}' is not callable", name),
                        );
                    };
                    self.check_super_call_target(base, member, resolved.id, &name);

                    self.check_call_arguments(call_target.param_owner, &call_target.kind, node);
                    return self.checked_call_result_type(node, &call_target);
                }
            }

            let callee_type = self.checker.expr().check_expression(callee);
            if callee_type != TypeId::UNKNOWN {
                if let Some(call_target) = self
                    .checker
                    .resolve_ref()
                    .resolve_call_target_from_type(callee_type)
                {
                    self.check_call_arguments(call_target.param_owner, &call_target.kind, node);
                    return self.checked_call_result_type(node, &call_target);
                }

                return self.checker.legacy_diagnostic_type(
                    DiagnosticCode::UndefinedFunction,
                    callee.text_range(),
                    "field expression is not callable",
                );
            }
            return self
                .checker
                .legacy_suppressed_type(DiagnosticCode::CannotResolve, callee.text_range());
        }

        let callee_type = self.checker.expr().check_expression(callee);
        if let Some(call_target) = self
            .checker
            .resolve_ref()
            .resolve_call_target_from_type(callee_type)
        {
            self.check_call_arguments(call_target.param_owner, &call_target.kind, node);
            return call_target.return_type;
        }

        if callee_type != TypeId::UNKNOWN {
            return self.checker.legacy_diagnostic_type(
                DiagnosticCode::UndefinedFunction,
                callee.text_range(),
                "expression is not callable",
            );
        }

        self.checker
            .legacy_suppressed_type(DiagnosticCode::CannotResolve, callee.text_range())
    }

    /// A call through `SUPER` or `SUPER^` runs the base's own method, not the instance's override,
    /// so it cannot reach an `ABSTRACT` method, which has no implementation (IEC 61131-3 Ed.3 Table
    /// 48, row 8; specification 04, rule 10 of section 3): an error (`E202`) at the method's name,
    /// under every profile.
    fn check_super_call_target(
        &mut self,
        receiver: &SyntaxNode,
        member: &SyntaxNode,
        method: SymbolId,
        name: &str,
    ) {
        let abstract_method = self.checker.symbols.get(method).is_some_and(|symbol| {
            matches!(symbol.kind, SymbolKind::Method { .. }) && symbol.modifiers.is_abstract
        });
        if abstract_method && is_super(receiver) {
            self.checker.diagnostics.error(
                DiagnosticCode::InvalidOperation,
                member.text_range(),
                format!("SUPER cannot call ABSTRACT method '{name}', which has no implementation"),
            );
        }
    }

    pub(super) fn check_call_arguments(
        &mut self,
        symbol_id: SymbolId,
        kind: &SymbolKind,
        node: &SyntaxNode,
    ) {
        self.checker.record_resolved_symbol(node, symbol_id);
        if matches!(kind, SymbolKind::FunctionBlock) {
            let standard_fb = self
                .checker
                .symbols
                .get(symbol_id)
                .map(|symbol| (symbol.range.is_empty(), symbol.name.as_str().to_owned()));
            if let Some((true, name)) = standard_fb
                && self
                    .checker
                    .standard()
                    .check_standard_function_block_call(&name, node)
            {
                return;
            }
        }

        let params = self.callable_parameters(symbol_id, kind);
        // A function block invocation under the CODESYS profile excludes output formals from
        // positional association (docs/IEC_DEVIATIONS.md DEV-044); every other callable keeps
        // the full positional association, as does an IEC project's function block.
        let outputs_positional = !(matches!(kind, SymbolKind::FunctionBlock)
            && self.checker.symbols.dialect().is_codesys());
        let bound = self.bind_call_arguments(&params, node, outputs_positional);
        self.check_bound_call_argument_types(&params, &bound);
        self.check_writable_argument_aliases(&params, &bound);
    }
}
