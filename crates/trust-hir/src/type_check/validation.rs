use super::calls::NameResolveOutcome;
use super::calls::ResolvedSymbol;
use super::property_access::PropertyAccessor;
use super::*;
use crate::symbols::Symbol;

impl<'a> TypeChecker<'a> {
    /// Whether `node` reaches a function block's member through an instance from outside it: a field access whose
    /// receiver is neither THIS nor SUPER.
    fn is_external_function_block_member(&self, node: &SyntaxNode, symbol: &Symbol) -> bool {
        node.kind() == SyntaxKind::FieldExpr
            && node
                .children()
                .next()
                .is_some_and(|receiver| !is_this_or_super(&receiver))
            && symbol.parent.is_some_and(|owner| {
                self.symbols
                    .get(owner)
                    .is_some_and(|owner| matches!(owner.kind, SymbolKind::FunctionBlock))
            })
    }

    /// Under the CODESYS profile, whether `symbol` is an input of a function block or program that
    /// its own body may write, as CODESYS lets it (docs/IEC_DEVIATIONS.md DEV-029): a function's or
    /// method's parameter stays call-local, and a pointer or reference input stays read-only (the
    /// indirect-write rule of specification 02 §4.4).
    fn is_writable_instance_input(&self, symbol: &Symbol) -> bool {
        let rules = self.symbols.dialect().rules();
        if !rules.members.writable_instance_inputs {
            return false;
        }
        let owned_by_instance = symbol.parent.is_some_and(|owner| {
            self.symbols.get(owner).is_some_and(|owner| {
                matches!(owner.kind, SymbolKind::FunctionBlock | SymbolKind::Program)
            })
        });
        let slot = self.symbols.resolve_alias_type(symbol.type_id);
        owned_by_instance
            && !matches!(
                self.symbols.type_by_id(slot),
                Some(Type::Pointer { .. } | Type::Reference { .. })
            )
    }

    fn symbol_is_constant(&self, symbol: &Symbol) -> bool {
        symbol.is_constant
            || matches!(
                symbol.kind,
                SymbolKind::Constant | SymbolKind::EnumValue { .. }
            )
    }

    pub(super) fn is_valid_lvalue(&self, node: &SyntaxNode) -> bool {
        if node.kind() == SyntaxKind::ParenExpr
            && let Some(inner) = node.children().next()
        {
            return self.is_valid_lvalue(&inner);
        }
        match node.kind() {
            _ if is_this_or_super(node) => false,
            SyntaxKind::NameRef | SyntaxKind::DerefExpr => true,
            SyntaxKind::FieldExpr | SyntaxKind::IndexExpr => node
                .children()
                .next()
                .map(|base| is_this_or_super(&base) || self.is_valid_lvalue(&base))
                .unwrap_or(false),
            _ => false,
        }
    }

    pub(super) fn is_constant_target(&mut self, node: &SyntaxNode) -> bool {
        self.is_constant_target_with_resolved(node, None)
    }

    pub(super) fn is_constant_target_with_resolved(
        &mut self,
        node: &SyntaxNode,
        resolved: Option<&ResolvedSymbol>,
    ) -> bool {
        if node.kind() == SyntaxKind::ParenExpr
            && let Some(inner) = node.children().next()
        {
            return self.is_constant_target_with_resolved(&inner, None);
        }

        if node.kind() == SyntaxKind::FieldExpr {
            if let Some(resolved) = resolved {
                if !resolved.accessible {
                    return false;
                }
                if let Some(symbol) = self.symbols.get(resolved.id) {
                    return self.symbol_is_constant(symbol);
                }
            }
            return node
                .children()
                .next()
                .map(|base| self.is_constant_target_with_resolved(&base, None))
                .unwrap_or(false);
        }

        if node.kind() == SyntaxKind::IndexExpr {
            let Some(base) = node.children().next() else {
                return false;
            };
            // `p[i]` of a pointer is the value it points at, as `p^` is, never the pointer.
            if self.indexes_pointer(&base) {
                return false;
            }
            return self.is_constant_target_with_resolved(&base, None);
        }

        if node.kind() == SyntaxKind::DerefExpr {
            return false;
        }

        if node.kind() == SyntaxKind::NameRef {
            if let Some(resolved) = resolved {
                if !resolved.accessible {
                    return false;
                }
                if let Some(symbol) = self.symbols.get(resolved.id) {
                    return self.symbol_is_constant(symbol);
                }
            }

            if let Some(name) = self.resolve_ref().get_name_from_ref(node)
                && let NameResolveOutcome::Resolved(resolved) = self
                    .resolve()
                    .resolve_name_in_context_outcome(&name, node.text_range())
            {
                if !resolved.accessible {
                    return false;
                }
                if let Some(symbol) = self.symbols.get(resolved.id) {
                    return self.symbol_is_constant(symbol);
                }
            }
        }

        false
    }

    pub(super) fn check_assignable_target_symbol(
        &mut self,
        node: &SyntaxNode,
        resolved: Option<&ResolvedSymbol>,
    ) -> bool {
        if self.is_return_target(node) {
            return true;
        }

        let Some(resolved) = resolved else {
            return true;
        };
        if !resolved.accessible {
            return false;
        }
        let Some(symbol) = self.symbols.get(resolved.id) else {
            return true;
        };

        if symbol.is_constant
            || matches!(
                symbol.kind,
                SymbolKind::Constant | SymbolKind::EnumValue { .. }
            )
        {
            self.diagnostics.error(
                DiagnosticCode::ConstantModification,
                node.text_range(),
                format!("cannot assign to constant '{}'", symbol.name),
            );
            return false;
        }

        if matches!(
            symbol.kind,
            SymbolKind::Parameter {
                direction: ParamDirection::Out
            }
        ) && symbol.parent.is_some_and(|owner| {
            self.symbols
                .get(owner)
                .is_some_and(|owner_symbol| matches!(owner_symbol.kind, SymbolKind::FunctionBlock))
                && !self
                    .resolve_ref()
                    .current_class_owner()
                    .is_some_and(|current| self.resolve_ref().is_same_or_derived(current, owner))
        }) {
            self.diagnostics.error(
                DiagnosticCode::InvalidOperation,
                node.text_range(),
                format!(
                    "function-block output '{}' is externally read-only",
                    symbol.name
                ),
            );
            return false;
        }

        match symbol.kind {
            SymbolKind::Variable { .. } => true,
            SymbolKind::Parameter {
                direction: ParamDirection::Out | ParamDirection::InOut,
            } => true,
            SymbolKind::Parameter {
                direction: ParamDirection::In,
            } => {
                // IEC 61131-3 Ed.3 Figure 13 row 2: outside its instance, a function block's input may be assigned
                // separately and is used by the next call; inside, the POU does not assign its own input, except
                // under the CODESYS profile.
                if self.is_external_function_block_member(node, symbol)
                    || self.is_writable_instance_input(symbol)
                {
                    return true;
                }
                self.diagnostics.error(
                    DiagnosticCode::InvalidAssignmentTarget,
                    node.text_range(),
                    format!("cannot assign to input parameter '{}'", symbol.name),
                );
                false
            }
            SymbolKind::Property { .. } => self.resolve().check_property_accessor(
                resolved.id,
                PropertyAccessor::Set,
                node.text_range(),
            ),
            SymbolKind::Constant | SymbolKind::EnumValue { .. } => false,
            _ => {
                self.diagnostics.error(
                    DiagnosticCode::InvalidAssignmentTarget,
                    node.text_range(),
                    format!("'{}' is not an assignable target", symbol.name),
                );
                false
            }
        }
    }

    pub(super) fn assignment_target_symbol(&mut self, node: &SyntaxNode) -> Option<ResolvedSymbol> {
        if node.kind() == SyntaxKind::ParenExpr {
            return node
                .children()
                .next()
                .and_then(|inner| self.assignment_target_symbol(&inner));
        }

        match node.kind() {
            SyntaxKind::NameRef => {
                let name = self.resolve_ref().get_name_from_ref(node)?;
                match self
                    .resolve()
                    .resolve_name_in_context_outcome(&name, node.text_range())
                {
                    NameResolveOutcome::Resolved(resolved) => Some(resolved),
                    NameResolveOutcome::Ambiguous | NameResolveOutcome::NotFound => None,
                }
            }
            SyntaxKind::FieldExpr => {
                // Writes through an input-parameter slot stay rejected
                // (spec 02 section 4.4 indirect-write policy): with FB
                // members public, `FbIn.Field := x` must still fail even
                // though `Field` itself resolves.
                if self.assignment_walks_through_input_parameter(node) {
                    self.diagnostics.error(
                        DiagnosticCode::InvalidAssignmentTarget,
                        node.text_range(),
                        "cannot assign through an input parameter",
                    );
                    return None;
                }
                // CODESYS program-singleton access keeps target resolution
                // (and with it the assignability checks) working.
                if let Some(member_id) = self.resolve_ref().resolve_program_qualified_member(node) {
                    let accessible = self
                        .resolve()
                        .check_member_access(member_id, node.text_range());
                    return Some(ResolvedSymbol {
                        id: member_id,
                        accessible,
                    });
                }
                if let Some(symbol_id) = self.resolve_ref().resolve_namespace_qualified_symbol(node)
                {
                    let accessible = self
                        .resolve()
                        .check_member_access(symbol_id, node.text_range());
                    return Some(ResolvedSymbol {
                        id: symbol_id,
                        accessible,
                    });
                }
                let children: Vec<_> = node.children().collect();
                if children.len() < 2 {
                    return None;
                }
                let base_type = self.expr().check_expression(&children[0]);
                // Reference auto-deref keeps target resolution (and with it
                // accessibility/constant checks) working through references.
                let base_type = self.deref_reference_type(base_type);
                let Some(field_name) = self.resolve_ref().get_name_from_ref(&children[1]) else {
                    return self.resolve().resolve_lvalue_root(node);
                };
                self.resolve().resolve_member_symbol_in_type(
                    base_type,
                    field_name.as_str(),
                    children[1].text_range(),
                )
            }
            SyntaxKind::IndexExpr => {
                let base = node.children().next()?;
                // `p[i]` of a pointer writes what the pointer points at, as `p^` does: the
                // pointer's own slot is no target, which a `VAR_INPUT` pointer may be.
                if self.indexes_pointer(&base) {
                    return None;
                }
                self.assignment_target_symbol(&base)
            }
            SyntaxKind::DerefExpr => None,
            _ => None,
        }
    }

    /// Whether `base`, the value an index is taken of, is a `POINTER TO`: the index is then the
    /// `T` that lies that many places on from the one it points at (specification 02 §4.2).
    fn indexes_pointer(&mut self, base: &SyntaxNode) -> bool {
        let base_type = self.expr().check_expression(base);
        matches!(
            self.symbols.type_by_id(self.resolve_alias_type(base_type)),
            Some(Type::Pointer { .. })
        )
    }

    /// True when the field-expression chain of an assignment target passes
    /// through an input-parameter slot (`FbIn.Field` where `FbIn` is
    /// `VAR_INPUT`).
    fn assignment_walks_through_input_parameter(&mut self, node: &SyntaxNode) -> bool {
        let mut current = Some(node.clone());
        while let Some(expr) = current {
            if expr.kind() != SyntaxKind::FieldExpr {
                return false;
            }
            let mut children = expr.children();
            let base = match children.next() {
                Some(base) => base,
                None => return false,
            };
            if base.kind() == SyntaxKind::FieldExpr {
                current = Some(base);
                continue;
            }
            // Only a plain dotted path (`FbIn.Field`) counts; deref, index,
            // and call chains are the documented pointer write-through forms.
            if base.kind() != SyntaxKind::NameRef {
                return false;
            }
            let Some(name) = self.resolve_ref().get_name_from_ref(&base) else {
                return false;
            };
            return matches!(
                self.resolve()
                    .resolve_name_in_context_outcome(&name, base.text_range()),
                NameResolveOutcome::Resolved(resolved)
                    if matches!(
                        self.symbols.get(resolved.id).map(|symbol| &symbol.kind),
                        Some(SymbolKind::Parameter {
                            direction: ParamDirection::In
                        })
                    )
            );
        }
        false
    }

    pub(super) fn type_of_assignment_target(
        &mut self,
        node: &SyntaxNode,
        resolved: Option<&ResolvedSymbol>,
    ) -> TypeId {
        if self.is_return_target(node) {
            if let Some(current) = self.current_pou_symbol {
                self.record_resolved_symbol(node, current);
            }
            // The result variable's type, from which the native build tells what `:=` into it
            // does (specification 06 §2, rule 5).
            let result = self.current_function_return.unwrap_or(TypeId::VOID);
            return self.record_expression_type(node, result);
        }
        if let Some(resolved) = resolved
            && let Some(symbol) = self.symbols.get(resolved.id)
            && matches!(symbol.kind, SymbolKind::Property { .. })
        {
            let type_id = symbol.type_id;
            self.record_resolved_symbol(node, resolved.id);
            return type_id;
        }
        self.expr().check_expression(node)
    }

    pub(super) fn is_return_target(&self, node: &SyntaxNode) -> bool {
        if self.current_function_return.is_none() {
            return false;
        }
        let Some(current_id) = self.current_pou_symbol else {
            return false;
        };
        if node.kind() == SyntaxKind::ParenExpr
            && let Some(inner) = node.children().next()
        {
            return self.is_return_target(&inner);
        }
        if node.kind() == SyntaxKind::NameRef
            && let Some(name) = self.resolve_ref().get_name_from_ref(node)
        {
            if self
                .symbols
                .get(current_id)
                .is_some_and(|symbol| symbol.name.eq_ignore_ascii_case(name.as_str()))
            {
                return true;
            }
            if let Some(symbol_id) = self.symbols.resolve(&name, self.current_scope) {
                return symbol_id == current_id;
            }
        }
        false
    }
}
