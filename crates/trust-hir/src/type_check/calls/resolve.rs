use super::*;
use crate::diagnostics::Diagnostic;
use crate::Symbol;

#[derive(Debug, Clone, Copy)]
pub(in crate::type_check) enum NameLookupResult {
    Found(SymbolId),
    Ambiguous,
    NotFound,
}

#[derive(Debug, Clone, Copy)]
pub(in crate::type_check) enum NameResolveOutcome {
    Resolved(ResolvedSymbol),
    Ambiguous,
    NotFound,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MemberAccessStatus {
    Allowed,
    Private,
    Protected,
    Internal,
}

impl<'a, 'b> ResolveCheckerRef<'a, 'b> {
    fn owner_symbol_from_type(&self, type_id: TypeId, allow_interface: bool) -> Option<SymbolId> {
        let base_type = self.checker.resolve_alias_type(type_id);
        let name = match self.checker.symbols.type_by_id(base_type)? {
            Type::FunctionBlock { name } | Type::Class { name } => name,
            Type::Interface { name } if allow_interface => name,
            _ => return None,
        };

        self.checker
            .symbols
            .resolve_global_or_qualified_name(name.as_str())
    }

    fn member_owner_from_type(&self, type_id: TypeId) -> Option<SymbolId> {
        self.owner_symbol_from_type(type_id, true)
    }

    fn class_owner_from_type(&self, type_id: TypeId) -> Option<SymbolId> {
        self.owner_symbol_from_type(type_id, false)
    }

    pub(in crate::type_check) fn resolve_call_target(
        &self,
        symbol_id: SymbolId,
    ) -> Option<CallTargetInfo> {
        let symbol = self.checker.symbols.get(symbol_id)?;
        let symbol_kind = symbol.kind.clone();
        let symbol_type = symbol.type_id;

        match &symbol_kind {
            SymbolKind::Function { return_type, .. } => Some(CallTargetInfo {
                return_type: *return_type,
                param_owner: symbol_id,
                kind: symbol_kind,
            }),
            SymbolKind::Method { return_type, .. } => Some(CallTargetInfo {
                return_type: return_type.unwrap_or(TypeId::VOID),
                param_owner: symbol_id,
                kind: symbol_kind,
            }),
            SymbolKind::FunctionBlock => Some(CallTargetInfo {
                return_type: symbol_type,
                param_owner: symbol_id,
                kind: symbol_kind,
            }),
            // Under the CODESYS profile, calling a PROGRAM runs its body; IEC instantiates programs
            // only in resources (IEC 61131-3 Ed.3 §6.6.4 item 3; docs/IEC_DEVIATIONS.md DEV-030).
            SymbolKind::Program if self.checker.symbols.dialect().is_codesys() => {
                Some(CallTargetInfo {
                    return_type: TypeId::VOID,
                    param_owner: symbol_id,
                    kind: symbol_kind,
                })
            }
            // CODESYS textual action invocation (vendor extension): actions
            // take no arguments and return nothing.
            SymbolKind::Action => Some(CallTargetInfo {
                return_type: TypeId::VOID,
                param_owner: symbol_id,
                kind: symbol_kind,
            }),
            SymbolKind::Property { .. } => None,
            _ => self
                .resolve_function_block_instance(symbol_type)
                .map(|(fb_id, fb_kind)| CallTargetInfo {
                    return_type: symbol_type,
                    param_owner: fb_id,
                    kind: fb_kind,
                }),
        }
    }

    pub(in crate::type_check) fn resolve_call_target_from_type(
        &self,
        type_id: TypeId,
    ) -> Option<CallTargetInfo> {
        self.resolve_function_block_instance(type_id)
            .map(|(fb_id, fb_kind)| CallTargetInfo {
                return_type: type_id,
                param_owner: fb_id,
                kind: fb_kind,
            })
    }

    pub(in crate::type_check) fn resolve_function_block_instance(
        &self,
        type_id: TypeId,
    ) -> Option<(SymbolId, SymbolKind)> {
        let base_type = self.checker.resolve_alias_type(type_id);
        let Type::FunctionBlock { name } = self.checker.symbols.type_by_id(base_type)? else {
            return None;
        };

        let fb_symbol_id = self
            .checker
            .symbols
            .resolve_global_or_qualified_name(name.as_str())?;
        let fb_kind = self.checker.symbols.get(fb_symbol_id)?.kind.clone();
        Some((fb_symbol_id, fb_kind))
    }

    pub(in crate::type_check) fn resolve_member_symbol_in_hierarchy(
        &self,
        root_id: SymbolId,
        field_name: &str,
    ) -> Option<SymbolId> {
        self.checker
            .symbols
            .resolve_member_symbol_in_hierarchy(root_id, field_name)
    }

    pub(in crate::type_check) fn resolve_namespace_qualified_symbol(
        &self,
        node: &SyntaxNode,
    ) -> Option<SymbolId> {
        let parts = self.qualified_name_from_field_expr(node)?;
        // A local named like the namespace hides it (specification 09 §1.3).
        if self
            .checker
            .symbols
            .hides_global_head(parts.first()?, self.checker.current_scope)
        {
            return None;
        }
        self.checker.symbols.resolve_qualified(&parts)
    }

    /// Under the CODESYS profile, `ProgramName.member` resolves the member among the program's
    /// own children (the program's one instance); IEC reaches a program's variables only through
    /// its resource (IEC 61131-3 Ed.3 §6.6.4 items 2 and 3; docs/IEC_DEVIATIONS.md DEV-030).
    pub(in crate::type_check) fn resolve_program_qualified_member(
        &self,
        node: &SyntaxNode,
    ) -> Option<SymbolId> {
        if !self.checker.symbols.dialect().is_codesys() {
            return None;
        }
        let parts = self.qualified_name_from_field_expr(node)?;
        if parts.len() != 2 {
            return None;
        }
        // A local named like the program hides it (specification 09 §1.3).
        if self
            .checker
            .symbols
            .hides_global_head(&parts[0], self.checker.current_scope)
        {
            return None;
        }
        let program_id = self.checker.symbols.lookup(parts[0].as_str())?;
        if !matches!(
            self.checker.symbols.get(program_id)?.kind,
            SymbolKind::Program
        ) {
            return None;
        }
        self.checker
            .symbols
            .resolve_child_symbol(program_id, &parts[1])
    }

    /// CODESYS qualified enum member access (`EnumType.Member`): returns the
    /// enum's type id when `node` is a dotted field expression whose base
    /// names an enum type and whose member names one of its values. The
    /// base keeps every leading segment (CODESYS fully qualified
    /// `Namespace.EnumType.Member` access), resolves through the scope
    /// chain, the global map, and a namespace-suffix fallback, so
    /// namespace-scoped enums (e!COCKPIT `NAMESPACE App TYPE eChar ...`)
    /// are found even from outside their namespace.
    pub(in crate::type_check) fn resolve_qualified_enum_member(
        &self,
        node: &SyntaxNode,
    ) -> Option<TypeId> {
        let parts = self.qualified_name_from_field_expr(node)?;
        if parts.len() < 2 {
            return None;
        }
        // Two-part `EnumType.Member` is accepted under every profile; deeper
        // fully qualified access (`Namespace.EnumType.Member`) is a CODESYS
        // departure and keeps the IEC rejection elsewhere. A value of the system
        // type `__SYSTEM.ExceptionCode` is accepted under every profile, as
        // `__TRY` is (specification 06 §15).
        let system = parts[0].eq_ignore_ascii_case("__SYSTEM");
        if parts.len() > 2 && !system && !self.checker.symbols.dialect().is_codesys() {
            return None;
        }
        let type_name = parts[..parts.len() - 1].join(".");
        self.checker.symbols.qualified_enum_member_type(
            type_name.as_str(),
            parts[parts.len() - 1].as_str(),
            self.checker.current_scope,
        )
    }

    fn resolve_using_in_scope(&self, scope_id: ScopeId, name: &str) -> UsingResolution {
        let Some(scope) = self.checker.symbols.get_scope(scope_id) else {
            return UsingResolution::None;
        };
        self.checker.symbols.resolve_using_in_scope(scope, name)
    }

    pub(in crate::type_check) fn lookup_name_symbol(&self, name: &str) -> NameLookupResult {
        let mut scope_id = Some(self.checker.current_scope);
        let mut after_class_scope = None;
        let mut class_scope_id = None;

        while let Some(sid) = scope_id {
            let (parent, kind) = match self.checker.symbols.get_scope(sid) {
                Some(scope) => {
                    if let Some(symbol_id) = scope.lookup_local(name) {
                        return NameLookupResult::Found(symbol_id);
                    }
                    (scope.parent, scope.kind)
                }
                None => break,
            };

            if matches!(kind, ScopeKind::Class | ScopeKind::FunctionBlock) {
                after_class_scope = parent;
                class_scope_id = Some(sid);
                break;
            }

            match self.resolve_using_in_scope(sid, name) {
                UsingResolution::Single(symbol_id) => {
                    return NameLookupResult::Found(symbol_id);
                }
                UsingResolution::Ambiguous => return NameLookupResult::Ambiguous,
                UsingResolution::None => {}
            }

            scope_id = parent;
        }

        if let Some(owner_id) = self.current_class_owner()
            && let Some(member_id) = self.resolve_member_symbol_in_hierarchy(owner_id, name)
        {
            return NameLookupResult::Found(member_id);
        }

        if let Some(class_scope_id) = class_scope_id {
            match self.resolve_using_in_scope(class_scope_id, name) {
                UsingResolution::Single(symbol_id) => {
                    return NameLookupResult::Found(symbol_id);
                }
                UsingResolution::Ambiguous => return NameLookupResult::Ambiguous,
                UsingResolution::None => {}
            }
        }

        let mut scope_id = after_class_scope;
        while let Some(sid) = scope_id {
            let parent = match self.checker.symbols.get_scope(sid) {
                Some(scope) => {
                    if let Some(symbol_id) = scope.lookup_local(name) {
                        return NameLookupResult::Found(symbol_id);
                    }
                    scope.parent
                }
                None => break,
            };

            match self.resolve_using_in_scope(sid, name) {
                UsingResolution::Single(symbol_id) => {
                    return NameLookupResult::Found(symbol_id);
                }
                UsingResolution::Ambiguous => return NameLookupResult::Ambiguous,
                UsingResolution::None => {}
            }

            scope_id = parent;
        }

        NameLookupResult::NotFound
    }

    pub(in crate::type_check) fn resolve_member_symbol_in_type(
        &self,
        type_id: TypeId,
        field_name: &str,
    ) -> Option<SymbolId> {
        let owner_id = self.member_owner_from_type(type_id)?;
        self.resolve_member_symbol_in_hierarchy(owner_id, field_name)
    }

    pub(in crate::type_check) fn qualified_name_from_field_expr(
        &self,
        node: &SyntaxNode,
    ) -> Option<Vec<SmolStr>> {
        if node.kind() != SyntaxKind::FieldExpr {
            return None;
        }
        let mut parts: Vec<SmolStr> = Vec::new();
        let mut current = node.clone();
        loop {
            let mut children = current.children();
            let base = children.next()?;
            let member = children.next()?;
            let member_name = self.get_name_from_ref(&member)?;
            parts.push(member_name);
            match base.kind() {
                SyntaxKind::FieldExpr => {
                    current = base;
                }
                SyntaxKind::NameRef => {
                    let base_name = self.get_name_from_ref(&base)?;
                    parts.push(base_name);
                    break;
                }
                _ => return None,
            }
        }
        parts.reverse();
        Some(parts)
    }
}

impl<'a, 'b> ResolveChecker<'a, 'b> {
    pub(in crate::type_check) fn resolve_member_symbol_in_type(
        &mut self,
        type_id: TypeId,
        field_name: &str,
        range: TextRange,
    ) -> Option<ResolvedSymbol> {
        let member_id = self
            .checker
            .resolve_ref()
            .resolve_member_symbol_in_type(type_id, field_name)?;
        let accessible = self.check_member_access(member_id, range);
        Some(ResolvedSymbol {
            id: member_id,
            accessible,
        })
    }

    pub(in crate::type_check) fn resolve_name_in_context_outcome(
        &mut self,
        name: &str,
        range: TextRange,
    ) -> NameResolveOutcome {
        match self.checker.resolve_ref().lookup_name_symbol(name) {
            NameLookupResult::Found(symbol_id) => {
                let accessible = self.check_member_access(symbol_id, range);
                NameResolveOutcome::Resolved(ResolvedSymbol {
                    id: symbol_id,
                    accessible,
                })
            }
            NameLookupResult::Ambiguous => {
                self.checker.diagnostics.error(
                    DiagnosticCode::CannotResolve,
                    range,
                    format!("ambiguous reference to '{}'; qualify the name", name),
                );
                NameResolveOutcome::Ambiguous
            }
            NameLookupResult::NotFound => NameResolveOutcome::NotFound,
        }
    }

    pub(in crate::type_check) fn check_member_access(
        &mut self,
        member_id: SymbolId,
        range: TextRange,
    ) -> bool {
        let Some(member) = self.checker.symbols.get(member_id) else {
            return true;
        };
        if self
            .checker
            .resolve_ref()
            .method_rejects_body_only_member(member)
        {
            self.checker.diagnostics.error(
                DiagnosticCode::InvalidOperation,
                range,
                format!(
                    "function-block method cannot access body-only member '{}'",
                    member.name
                ),
            );
            return false;
        }
        if self
            .checker
            .resolve_ref()
            .inaccessible_internal_namespace(member_id)
            .is_some()
        {
            self.checker.diagnostics.error(
                DiagnosticCode::InvalidOperation,
                range,
                format!(
                    "cannot access '{}' through an INTERNAL containing namespace",
                    member.name
                ),
            );
            return false;
        }
        let owner_id = self.checker.resolve_ref().member_owner(member_id);
        // IEC 61131-3 Ed.3 §6.9.2: an INTERNAL element of a namespace, a POU or a type, is named
        // only inside its declaring namespace, as an INTERNAL member is (specification 04).
        if owner_id.is_none() && member.visibility == Visibility::Internal {
            let resolve = self.checker.resolve_ref();
            let declared = resolve.namespace_path_for_symbol(member_id);
            if resolve.current_namespace_path() == declared {
                return true;
            }
            self.checker.diagnostics.error(
                DiagnosticCode::InvalidOperation,
                range,
                format!(
                    "cannot access INTERNAL '{}' outside namespace '{}'",
                    member.name,
                    declared.join(".")
                ),
            );
            return false;
        }
        match self
            .checker
            .resolve_ref()
            .access_status(member.visibility, owner_id)
        {
            MemberAccessStatus::Allowed => true,
            MemberAccessStatus::Private => {
                let mut diagnostic = Diagnostic::error(
                    DiagnosticCode::InvalidOperation,
                    range,
                    format!("cannot access PRIVATE member '{}'", member.name),
                );
                if let Some(hint) =
                    self.access_hint_message(MemberAccessStatus::Private, member, owner_id)
                {
                    diagnostic = diagnostic.with_related(range, hint);
                }
                self.checker.diagnostics.add(diagnostic);
                false
            }
            MemberAccessStatus::Protected => {
                let mut diagnostic = Diagnostic::error(
                    DiagnosticCode::InvalidOperation,
                    range,
                    format!("cannot access PROTECTED member '{}'", member.name),
                );
                if let Some(hint) =
                    self.access_hint_message(MemberAccessStatus::Protected, member, owner_id)
                {
                    diagnostic = diagnostic.with_related(range, hint);
                }
                self.checker.diagnostics.add(diagnostic);
                false
            }
            MemberAccessStatus::Internal => {
                let mut diagnostic = Diagnostic::error(
                    DiagnosticCode::InvalidOperation,
                    range,
                    format!("cannot access INTERNAL member '{}'", member.name),
                );
                if let Some(hint) =
                    self.access_hint_message(MemberAccessStatus::Internal, member, owner_id)
                {
                    diagnostic = diagnostic.with_related(range, hint);
                }
                self.checker.diagnostics.add(diagnostic);
                false
            }
        }
    }

    fn access_hint_message(
        &self,
        status: MemberAccessStatus,
        member: &Symbol,
        owner_id: Option<SymbolId>,
    ) -> Option<String> {
        let owner_name = owner_id
            .and_then(|owner| self.checker.symbols.get(owner))
            .map(|symbol| symbol.name.as_str().to_string());
        match status {
            MemberAccessStatus::Allowed => None,
            MemberAccessStatus::Private => {
                let owner = owner_name.unwrap_or_else(|| "the declaring class".to_string());
                Some(format!(
                    "Hint: PRIVATE members are accessible only inside {owner}. Consider moving the call or changing '{}' to PROTECTED/PUBLIC.",
                    member.name
                ))
            }
            MemberAccessStatus::Protected => {
                let owner = owner_name.unwrap_or_else(|| "the declaring class".to_string());
                Some(format!(
                    "Hint: PROTECTED members are accessible in {owner} and derived classes. Consider calling through a derived method or changing '{}' to PUBLIC.",
                    member.name
                ))
            }
            MemberAccessStatus::Internal => {
                let namespace = owner_id
                    .map(|owner| self.checker.resolve_ref().namespace_path_for_symbol(owner))
                    .filter(|parts| !parts.is_empty())
                    .map(|parts| {
                        parts
                            .iter()
                            .map(|part| part.as_str())
                            .collect::<Vec<_>>()
                            .join(".")
                    });
                let namespace = namespace.unwrap_or_else(|| "the current namespace".to_string());
                Some(format!(
                    "Hint: INTERNAL members are accessible only within {namespace}. Consider moving the caller or changing '{}' to PUBLIC.",
                    member.name
                ))
            }
        }
    }
}

impl<'a, 'b> ResolveCheckerRef<'a, 'b> {
    fn method_rejects_body_only_member(&self, member: &Symbol) -> bool {
        let Some(current_id) = self.checker.current_pou_symbol else {
            return false;
        };
        let Some(current) = self.checker.symbols.get(current_id) else {
            return false;
        };
        if !matches!(current.kind, SymbolKind::Method { .. }) {
            return false;
        }
        // The in-outs and VAR_TEMP of the method's block, its own or inherited, belong to the body
        // (IEC 61131-3 Ed.3 §6.6.7.2.3 rule 4; specification 04 §7).
        let (Some(block), Some(owner)) = (current.parent, member.parent) else {
            return false;
        };
        self.is_same_or_derived(block, owner)
            && matches!(
                member.kind,
                SymbolKind::Parameter {
                    direction: ParamDirection::InOut
                } | SymbolKind::Variable {
                    qualifier: VarQualifier::Temp
                }
            )
    }

    fn inaccessible_internal_namespace(&self, symbol_id: SymbolId) -> Option<SymbolId> {
        let current_namespace = self.current_namespace_path();
        let mut current = Some(symbol_id);
        while let Some(current_id) = current {
            let symbol = self.checker.symbols.get(current_id)?;
            if matches!(symbol.kind, SymbolKind::Namespace)
                && symbol.visibility == Visibility::Internal
            {
                // IEC 61131-3 Ed.3 Figure 29: an INTERNAL namespace's elements are reached from
                // inside it and from its parent namespace, the global one for a namespace at the
                // top, and from no other (docs/IEC_DECISIONS.md, 2026-11-28).
                let parent = self.namespace_path_for_symbol(current_id);
                let mut required = parent.clone();
                required.push(symbol.name.clone());
                if !current_namespace.starts_with(&required) && current_namespace != parent {
                    return Some(current_id);
                }
            }
            current = symbol.parent;
        }
        None
    }

    /// The class, the function block or the program that declares `member_id`.
    pub(in crate::type_check) fn member_owner(&self, member_id: SymbolId) -> Option<SymbolId> {
        let symbol = self.checker.symbols.get(member_id)?;
        let parent_id = symbol.parent?;
        let parent = self.checker.symbols.get(parent_id)?;
        match parent.kind {
            SymbolKind::Class | SymbolKind::FunctionBlock | SymbolKind::Program => Some(parent_id),
            _ => None,
        }
    }

    /// The class, the function block or the program whose body, action, method or property is
    /// checked: that one names its own members whatever their access (specification 04 §4, §7).
    fn accessing_owner(&self) -> Option<SymbolId> {
        let program = self.checker.current_pou_symbol.filter(|pou| {
            let symbol = self.checker.symbols.get(*pou);
            symbol.is_some_and(|symbol| matches!(symbol.kind, SymbolKind::Program))
        });
        self.current_class_owner().or(program)
    }

    pub(in crate::type_check) fn current_class_owner(&self) -> Option<SymbolId> {
        if let Some(pou_id) = self.checker.current_pou_symbol
            && let Some(symbol) = self.checker.symbols.get(pou_id)
        {
            match symbol.kind {
                SymbolKind::Class | SymbolKind::FunctionBlock => return Some(pou_id),
                SymbolKind::Method { .. } | SymbolKind::Property { .. } => {
                    return symbol.parent;
                }
                _ => {}
            }
        }

        let this_type = self.checker.this_type?;
        self.class_owner_from_type(this_type)
    }

    fn access_status(
        &self,
        visibility: Visibility,
        owner_id: Option<SymbolId>,
    ) -> MemberAccessStatus {
        let current_owner = self.accessing_owner();
        match visibility {
            Visibility::Public => MemberAccessStatus::Allowed,
            Visibility::Private => {
                let allowed = owner_id.is_some_and(|owner| current_owner == Some(owner));
                if allowed {
                    MemberAccessStatus::Allowed
                } else {
                    MemberAccessStatus::Private
                }
            }
            Visibility::Protected => {
                let allowed = owner_id.is_some_and(|owner| {
                    current_owner.is_some_and(|current| self.is_same_or_derived(current, owner))
                });
                if allowed {
                    MemberAccessStatus::Allowed
                } else {
                    MemberAccessStatus::Protected
                }
            }
            Visibility::Internal => {
                let allowed = owner_id.is_some_and(|owner| {
                    self.current_namespace_path() == self.namespace_path_for_symbol(owner)
                });
                if allowed {
                    MemberAccessStatus::Allowed
                } else {
                    MemberAccessStatus::Internal
                }
            }
        }
    }

    /// Whether `derived_id` is `base_id` or extends it, directly or through any of its bases: an
    /// interface may extend several, and its value converts to each (specification 04, IEC
    /// 61131-3 Ed.3 §6.6.6.5.1).
    pub(in crate::type_check) fn is_same_or_derived(
        &self,
        derived_id: SymbolId,
        base_id: SymbolId,
    ) -> bool {
        let mut visited = FxHashSet::default();
        let mut pending = vec![derived_id];
        while let Some(symbol_id) = pending.pop() {
            if symbol_id == base_id {
                return true;
            }
            if visited.insert(symbol_id) {
                pending.extend(self.checker.symbols.base_symbols(symbol_id));
            }
        }
        false
    }

    pub(in crate::type_check) fn namespace_path_for_symbol(
        &self,
        symbol_id: SymbolId,
    ) -> Vec<SmolStr> {
        let mut parts = Vec::new();
        let mut current = self
            .checker
            .symbols
            .get(symbol_id)
            .and_then(|sym| sym.parent);
        while let Some(parent_id) = current {
            let Some(parent) = self.checker.symbols.get(parent_id) else {
                break;
            };
            if matches!(parent.kind, SymbolKind::Namespace) {
                parts.push(parent.name.clone());
            }
            current = parent.parent;
        }
        parts.reverse();
        parts
    }

    pub(in crate::type_check) fn current_namespace_path(&self) -> Vec<SmolStr> {
        let mut parts = Vec::new();
        let mut current = Some(self.checker.current_scope);
        while let Some(scope_id) = current {
            let Some(scope) = self.checker.symbols.get_scope(scope_id) else {
                break;
            };
            if matches!(scope.kind, ScopeKind::Namespace)
                && let Some(owner) = scope.owner
                && let Some(symbol) = self.checker.symbols.get(owner)
            {
                parts.push(symbol.name.clone());
            }
            current = scope.parent;
        }
        parts.reverse();
        parts
    }

    pub(in crate::type_check) fn resolve_member_in_type(
        &self,
        type_id: TypeId,
        field_name: &str,
    ) -> Option<TypeId> {
        let base_type = self.checker.resolve_alias_type(type_id);
        self.resolve_member_in_base_type(base_type, field_name)
    }

    fn resolve_member_in_base_type(&self, base_type: TypeId, field_name: &str) -> Option<TypeId> {
        match self.checker.symbols.type_by_id(base_type)? {
            Type::Struct { fields, name } => fields
                .iter()
                .find(|field| field.name.eq_ignore_ascii_case(field_name))
                .map(|field| field.type_id)
                .or_else(|| {
                    self.resolve_inherited_struct_member(name, field_name, &mut Vec::new())
                }),
            Type::Union { variants, .. } => variants
                .iter()
                .find(|variant| variant.name.eq_ignore_ascii_case(field_name))
                .map(|variant| variant.type_id),
            _ => None,
        }
    }

    /// CODESYS DUT inheritance: walk the `TYPE x EXTENDS y` chain for fields
    /// not declared by the struct itself (cycle-guarded).
    fn resolve_inherited_struct_member(
        &self,
        struct_name: &SmolStr,
        field_name: &str,
        visited: &mut Vec<SmolStr>,
    ) -> Option<TypeId> {
        if visited
            .iter()
            .any(|name| name.eq_ignore_ascii_case(struct_name))
        {
            return None;
        }
        visited.push(struct_name.clone());
        let symbol_id = self
            .checker
            .symbols
            .resolve_global_or_qualified_name(struct_name)?;
        let base_name = self.checker.symbols.extends_name(symbol_id)?.clone();
        let base_type = self
            .checker
            .symbols
            .lookup_registered_type_name(&base_name)?;
        let resolved_base = self.checker.resolve_alias_type(base_type);
        match self.checker.symbols.type_by_id(resolved_base)? {
            Type::Struct { fields, name } => fields
                .iter()
                .find(|field| field.name.eq_ignore_ascii_case(field_name))
                .map(|field| field.type_id)
                .or_else(|| self.resolve_inherited_struct_member(name, field_name, visited)),
            _ => None,
        }
    }
}
