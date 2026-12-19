use super::types::resolved_type_id;
use super::*;
use crate::attributes::declares_attribute;
use crate::db::diagnostics::ambiguous_type_message;
use crate::semantic::{SemanticOutcome, LEGACY_UNKNOWN_TYPE_ID};

impl SymbolCollector<'_> {
    pub(super) fn push_namespace_path(
        &mut self,
        parts: &[(SmolStr, TextRange)],
        visibility: Visibility,
    ) -> Vec<NamespaceEntry> {
        let mut entries = Vec::new();
        for (name, range) in parts {
            let current_scope = self.table.current_scope();
            let existing_local = self
                .table
                .get_scope(current_scope)
                .and_then(|scope| scope.lookup_local(name.as_str()));

            if let Some(existing_id) = existing_local
                && let Some(existing_symbol) = self.table.get(existing_id)
                && matches!(existing_symbol.kind, SymbolKind::Namespace)
            {
                let previous_scope = self.table.current_scope();
                let scope_id = self.table.scope_for_owner(existing_id).unwrap_or_else(|| {
                    self.table
                        .push_scope(ScopeKind::Namespace, Some(existing_id))
                });
                self.table.set_current_scope(scope_id);
                self.parent_stack.push(existing_id);
                entries.push(NamespaceEntry::Reused { previous_scope });
                continue;
            }

            let mut symbol = Symbol::new(
                SymbolId::UNKNOWN,
                name.clone(),
                SymbolKind::Namespace,
                TypeId::VOID,
                *range,
            );
            symbol.parent = self.current_parent();
            symbol.visibility = visibility;
            let id = self.declare_symbol(symbol);
            self.table.push_scope(ScopeKind::Namespace, Some(id));
            self.parent_stack.push(id);
            entries.push(NamespaceEntry::Pushed);
        }
        entries
    }

    pub(super) fn pop_namespace_path(&mut self, entries: Vec<NamespaceEntry>) {
        for entry in entries.into_iter().rev() {
            self.parent_stack.pop();
            match entry {
                NamespaceEntry::Pushed => self.table.pop_scope(),
                NamespaceEntry::Reused { previous_scope } => {
                    self.table.set_current_scope(previous_scope)
                }
            }
        }
    }

    pub(super) fn visit_node(&mut self, node: &SyntaxNode) {
        match node.kind() {
            SyntaxKind::SourceFile => self.collect_file(node),
            SyntaxKind::SclDataBlock => self.collect_scl_data_block(node),
            // An OB has a program-like scope for checking its body. The
            // offline source never supplies a task or an event mapping.
            SyntaxKind::SclOrganizationBlock | SyntaxKind::Program => {
                self.collect_pou(node, SymbolKind::Program, TypeId::VOID)
            }
            SyntaxKind::Action => self.collect_action(node),
            SyntaxKind::Configuration => self.collect_configuration(node),
            SyntaxKind::Resource => self.collect_resource(node),
            SyntaxKind::TaskConfig => self.collect_task_config(node),
            SyntaxKind::ProgramConfig => self.collect_program_config(node),
            SyntaxKind::Function => {
                let return_type = self
                    .return_type_from_node(node)
                    .unwrap_or(LEGACY_UNKNOWN_TYPE_ID);
                self.reject_iec_void_function_return(node, return_type);
                self.collect_pou(
                    node,
                    SymbolKind::Function {
                        return_type,
                        parameters: Vec::new(),
                    },
                    return_type,
                );
            }
            SyntaxKind::FunctionBlock => {
                self.collect_pou(node, SymbolKind::FunctionBlock, TypeId::VOID);
            }
            SyntaxKind::Class => {
                self.collect_pou(node, SymbolKind::Class, TypeId::VOID);
            }
            SyntaxKind::Namespace => {
                self.collect_namespace(node);
            }
            SyntaxKind::Method => {
                let return_type = self.return_type_from_node(node);
                self.collect_pou(
                    node,
                    SymbolKind::Method {
                        return_type,
                        parameters: Vec::new(),
                    },
                    return_type.unwrap_or(TypeId::VOID),
                );
            }
            SyntaxKind::Property => {
                let prop_type = self
                    .return_type_from_node(node)
                    .unwrap_or(LEGACY_UNKNOWN_TYPE_ID);
                let (has_get, has_set) = self.property_accessors(node);
                self.collect_pou(
                    node,
                    SymbolKind::Property {
                        prop_type,
                        has_get,
                        has_set,
                    },
                    prop_type,
                );
            }
            SyntaxKind::Interface => {
                self.collect_pou(node, SymbolKind::Interface, TypeId::VOID);
            }
            SyntaxKind::TypeDecl => {
                self.collect_type_symbols(node);
            }
            SyntaxKind::VarBlock => {
                self.collect_var_block(node);
            }
            SyntaxKind::VarAccessBlock => {
                self.collect_var_access_block(node);
            }
            SyntaxKind::VarConfigBlock => {
                self.collect_var_config_block(node);
            }
            SyntaxKind::UsingDirective => {
                self.collect_using_directive(node);
            }
            _ => {
                for child in node.children() {
                    self.visit_node(&child);
                }
            }
        }
    }

    /// The declarations of a file. Its `USING` directives apply to every declaration of the file,
    /// wherever they are written (specification 04 §9, rule 2), as they do where another file reads
    /// one of its types (rule 5) and as the compiler reads them, so they are collected first.
    /// (Until 6 December 2026, checklist G461, a directive written after a declaration applied to
    /// it only where the declaration was resolved after the whole file had been collected.)
    fn collect_file(&mut self, node: &SyntaxNode) {
        for using in node
            .children()
            .filter(|child| child.kind() == SyntaxKind::UsingDirective)
        {
            self.collect_using_directive(&using);
        }
        for child in node
            .children()
            .filter(|child| child.kind() != SyntaxKind::UsingDirective)
        {
            self.visit_node(&child);
        }
    }

    fn collect_using_directive(&mut self, node: &SyntaxNode) {
        for (path, range) in using_directive_paths(node) {
            self.table.add_using_directive(path, range);
        }
    }

    fn collect_pou(&mut self, node: &SyntaxNode, kind: SymbolKind, type_id: TypeId) {
        let mut owner_parts: Option<Vec<SmolStr>> = None;
        let name_and_range = if matches!(kind, SymbolKind::Method { .. }) {
            qualified_name_parts(node).and_then(|(parts, _)| {
                if parts.len() > 1 {
                    let (name, range) = parts.last().cloned()?;
                    let owner: Vec<SmolStr> = parts[..parts.len() - 1]
                        .iter()
                        .map(|(part, _)| part.clone())
                        .collect();
                    owner_parts = Some(owner);
                    Some((name, range))
                } else {
                    name_from_node(node)
                }
            })
        } else {
            name_from_node(node)
        };

        let Some((name, range)) = name_and_range else {
            for child in node.children() {
                self.visit_node(&child);
            }
            return;
        };

        let qualified_name = self.qualify_current_name(&name);

        let type_to_register = match &kind {
            SymbolKind::FunctionBlock => Some(Type::FunctionBlock {
                name: qualified_name.clone(),
            }),
            SymbolKind::Class => Some(Type::Class {
                name: qualified_name.clone(),
            }),
            SymbolKind::Interface => Some(Type::Interface {
                name: qualified_name.clone(),
            }),
            _ => None,
        };

        // Determine scope kind based on symbol kind
        let scope_kind = match &kind {
            SymbolKind::Program => ScopeKind::Program,
            SymbolKind::Function { .. } => ScopeKind::Function,
            SymbolKind::FunctionBlock => ScopeKind::FunctionBlock,
            SymbolKind::Class => ScopeKind::Class,
            SymbolKind::Method { .. } => ScopeKind::Method,
            SymbolKind::Property { .. } => ScopeKind::Property,
            SymbolKind::Interface => ScopeKind::Namespace, // Interface uses namespace-like scope
            _ => ScopeKind::Block,
        };

        let mut symbol_type_id = type_id;
        if let Some(ty) = type_to_register {
            symbol_type_id = self.table.register_type(qualified_name.clone(), ty);
        }

        let mut symbol = Symbol::new(SymbolId::UNKNOWN, name.clone(), kind, symbol_type_id, range);
        symbol.visibility = self.visibility_for_pou(node, &symbol.kind);
        self.refuse_internal_outside_namespace(&symbol, range);
        symbol.modifiers = modifiers_from_node(node);
        // CODESYS's `{attribute 'hide'}` and `{attribute 'hide_all_locals'}` in the POU's first line
        // (specification 14 §6.1.2).
        symbol.modifiers.hidden = declares_attribute(node, "hide");
        symbol.modifiers.hides_locals = declares_attribute(node, "hide_all_locals");
        symbol.modifiers.rust = crate::rust_pous::is_rust_pou(node);
        symbol.parent = self.current_parent();
        if let Some(owner_parts) = owner_parts {
            let owner_id = self
                .table
                .resolve_qualified(&owner_parts)
                .or_else(|| {
                    let mut qualified = self.current_namespace_path();
                    qualified.extend(owner_parts.clone());
                    self.table.resolve_qualified(&qualified)
                })
                .and_then(|id| {
                    self.table
                        .get(id)
                        .filter(|sym| {
                            matches!(
                                sym.kind,
                                SymbolKind::Class | SymbolKind::FunctionBlock | SymbolKind::Program
                            )
                        })
                        .map(|_| id)
                });
            if let Some(owner_id) = owner_id {
                symbol.parent = Some(owner_id);
            }
        }
        let id = self.declare_symbol(symbol);

        // Push scope and track parent
        self.table.push_scope(scope_kind, Some(id));
        self.parent_stack.push(id);

        // The type's own `USING` directives stand before its `EXTENDS` and `IMPLEMENTS` and apply
        // to them (IEC 61131-3 Ed.3 §6.9.4; specification 04, rule 8 of "USING Directive"), so they
        // are collected first, while its scope holds none of its members.
        let usings: Vec<SyntaxNode> = node
            .children()
            .filter(|child| child.kind() == SyntaxKind::UsingDirective)
            .collect();
        for using in &usings {
            self.collect_using_directive(using);
        }
        self.register_extends_clause(node, id);
        self.register_implements_clause(node, id);

        for child in node
            .children()
            .filter(|child| child.kind() != SyntaxKind::UsingDirective)
        {
            self.visit_node(&child);
        }
        self.attach_parameters(id);

        // Pop scope and parent
        self.parent_stack.pop();
        self.table.pop_scope();
    }

    /// CODESYS textual action (vendor extension): an invocable child symbol
    /// of its owning program/function block. Actions live outside the
    /// owning scope so a variable of the same name keeps shadowing them;
    /// resolution goes through the POU child scan in call position. The
    /// body itself is type-checked separately.
    fn collect_action(&mut self, node: &SyntaxNode) {
        let Some((name, range)) = name_from_node(node) else {
            return;
        };
        let mut symbol = Symbol::new(
            SymbolId::UNKNOWN,
            name,
            SymbolKind::Action,
            TypeId::VOID,
            range,
        );
        symbol.parent = self.current_parent();
        symbol.modifiers.hidden = declares_attribute(node, "hide");
        self.table.add_symbol_raw(symbol);
    }

    fn collect_configuration(&mut self, node: &SyntaxNode) {
        let Some((name, range)) = name_from_node(node) else {
            for child in node.children() {
                self.visit_node(&child);
            }
            return;
        };

        let mut symbol = Symbol::new(
            SymbolId::UNKNOWN,
            name.clone(),
            SymbolKind::Configuration,
            TypeId::VOID,
            range,
        );
        symbol.parent = self.current_parent();
        let id = self.declare_symbol(symbol);

        self.table.push_scope(ScopeKind::Configuration, Some(id));
        self.parent_stack.push(id);

        for child in node.children() {
            self.visit_node(&child);
        }

        self.parent_stack.pop();
        self.table.pop_scope();
    }

    fn collect_resource(&mut self, node: &SyntaxNode) {
        let Some((name, range)) = name_from_node(node) else {
            for child in node.children() {
                self.visit_node(&child);
            }
            return;
        };

        let mut symbol = Symbol::new(
            SymbolId::UNKNOWN,
            name.clone(),
            SymbolKind::Resource,
            TypeId::VOID,
            range,
        );
        symbol.parent = self.current_parent();
        let id = self.declare_symbol(symbol);

        self.table.push_scope(ScopeKind::Resource, Some(id));
        self.parent_stack.push(id);

        for child in node.children() {
            self.visit_node(&child);
        }

        self.parent_stack.pop();
        self.table.pop_scope();
    }

    fn collect_task_config(&mut self, node: &SyntaxNode) {
        let Some((name, range)) = name_from_node(node) else {
            return;
        };
        let mut symbol = Symbol::new(
            SymbolId::UNKNOWN,
            name.clone(),
            SymbolKind::Task,
            TypeId::VOID,
            range,
        );
        symbol.parent = self.current_parent();
        self.declare_symbol(symbol);
    }

    fn collect_program_config(&mut self, node: &SyntaxNode) {
        let Some((instance, range)) = name_from_node(node) else {
            return;
        };
        let mut program_type_id = TypeId::UNKNOWN;
        if let Some((_, type_parts)) = program_config_instance_and_type(node) {
            let symbol_id = if type_parts.len() == 1 {
                self.table.lookup(type_parts[0].as_str())
            } else {
                self.table.resolve_qualified(&type_parts)
            };
            match symbol_id.and_then(|id| self.table.get(id)) {
                Some(symbol) if matches!(symbol.kind, SymbolKind::Program) => {
                    program_type_id = symbol.type_id;
                }
                Some(symbol) => {
                    self.diagnostics.error(
                        DiagnosticCode::InvalidOperation,
                        node.text_range(),
                        format!("PROGRAM instance type '{}' is not a PROGRAM", symbol.name),
                    );
                }
                None => {}
            }
        }

        let mut symbol = Symbol::new(
            SymbolId::UNKNOWN,
            instance.clone(),
            SymbolKind::ProgramInstance,
            program_type_id,
            range,
        );
        symbol.parent = self.current_parent();
        self.declare_symbol(symbol);
    }

    fn collect_namespace(&mut self, node: &SyntaxNode) {
        let Some((parts, _range)) = qualified_name_parts(node) else {
            return;
        };
        let entries = self.push_namespace_path(&parts, visibility_from_node(node));

        for child in node.children() {
            self.visit_node(&child);
        }

        self.pop_namespace_path(entries);
    }

    fn default_member_visibility(&self) -> Visibility {
        let Some(parent_id) = self.current_parent() else {
            return Visibility::Public;
        };
        let Some(parent) = self.table.get(parent_id) else {
            return Visibility::Public;
        };
        match parent.kind {
            // A function block's members are reachable only inside it and the blocks derived from
            // it unless declared otherwise (IEC 61131-3 Ed.3 §6.6.3.2 item 11, §6.6.5.10); the
            // CODESYS profile makes them public, as CODESYS does (docs/IEC_DEVIATIONS.md DEV-028).
            SymbolKind::FunctionBlock if self.table.dialect().is_codesys() => Visibility::Public,
            SymbolKind::Class | SymbolKind::FunctionBlock => Visibility::Protected,
            SymbolKind::Interface => Visibility::Public,
            _ => Visibility::Public,
        }
    }

    fn visibility_for_pou(&self, node: &SyntaxNode, kind: &SymbolKind) -> Visibility {
        if let Some(explicit) = explicit_visibility_from_node(node) {
            return explicit;
        }
        match kind {
            SymbolKind::Method { .. } | SymbolKind::Property { .. } => {
                self.default_member_visibility()
            }
            _ => Visibility::Public,
        }
    }

    pub(super) fn visibility_for_var_block(&self, node: &SyntaxNode) -> Visibility {
        if let Some(explicit) = explicit_visibility_from_node(node) {
            return explicit;
        }
        self.default_member_visibility()
    }

    fn attach_parameters(&mut self, owner: SymbolId) {
        let mut params: Vec<SymbolId> = self
            .table
            .iter()
            .filter(|sym| {
                sym.parent == Some(owner) && matches!(sym.kind, SymbolKind::Parameter { .. })
            })
            .map(|sym| sym.id)
            .collect();
        params.sort_by_key(|id| id.0);

        if let Some(symbol) = self.table.get_mut(owner) {
            match &mut symbol.kind {
                SymbolKind::Function { parameters, .. } | SymbolKind::Method { parameters, .. } => {
                    *parameters = params;
                }
                _ => {}
            }
        }
    }

    fn register_extends_clause(&mut self, node: &SyntaxNode, owner: SymbolId) {
        if !matches!(
            node.kind(),
            SyntaxKind::FunctionBlock | SyntaxKind::Class | SyntaxKind::Interface
        ) {
            return;
        }

        let Some(clause) = node
            .children()
            .find(|child| child.kind() == SyntaxKind::ExtendsClause)
        else {
            return;
        };

        // A function block or class names one base, an interface one or more (specification 04,
        // "Interface Inheritance"); `__SYSTEM` names are not bases.
        let bases = implements_clause_names(&clause);
        self.table.set_extends(
            owner,
            bases
                .iter()
                .map(|(names, _)| qualified_name_string(names))
                .collect(),
        );

        for (names, range) in bases {
            self.resolve_clause_name(&names, range, owner);
        }
    }

    /// The type that `names`, written at `range` in an `EXTENDS` or `IMPLEMENTS` clause, names
    /// where the clause stands, or `TypeId::UNKNOWN`. A name that two declarations brought in by
    /// one scope's `USING` directives make ambiguous is reported here, where that scope is known, as
    /// a declared type's is (specification 04 §9, rule 5): a later lookup could find an outer
    /// declaration of the name instead. Any other name that names no type is left to the pending
    /// check, which reads it where `owner`, whose header holds the clause, is declared (rule 8 of
    /// "USING Directive").
    fn resolve_clause_name(
        &mut self,
        names: &[SmolStr],
        range: TextRange,
        owner: SymbolId,
    ) -> TypeId {
        let outcome = self.resolve_type_path_outcome(names, Some(range));
        if let SemanticOutcome::Ambiguous { name, .. } = &outcome {
            self.diagnostics.error(
                DiagnosticCode::CannotResolve,
                range,
                ambiguous_type_message(name),
            );
            return TypeId::UNKNOWN;
        }
        let type_id = resolved_type_id(outcome);
        if type_id == TypeId::UNKNOWN {
            self.pending_types.push(PendingType {
                name: qualified_name_string(names),
                range,
                scope_id: self.table.current_scope(),
                header_of: Some(owner),
            });
        }
        type_id
    }

    fn register_implements_clause(&mut self, node: &SyntaxNode, owner: SymbolId) {
        if !matches!(node.kind(), SyntaxKind::FunctionBlock | SyntaxKind::Class) {
            return;
        }

        let Some(clause) = node
            .children()
            .find(|child| child.kind() == SyntaxKind::ImplementsClause)
        else {
            return;
        };

        let mut interfaces = Vec::new();
        for (parts, range) in implements_clause_names(&clause) {
            let type_id = self.resolve_clause_name(&parts, range, owner);
            let name = if type_id == TypeId::UNKNOWN {
                qualified_name_string(&parts)
            } else {
                self.table
                    .type_name(type_id)
                    .unwrap_or_else(|| qualified_name_string(&parts))
            };
            interfaces.push(name);
        }

        if !interfaces.is_empty() {
            self.table.set_implements(owner, interfaces);
        }
    }

    pub(super) fn declare_symbol(&mut self, symbol: Symbol) -> SymbolId {
        let name = symbol.name.clone();
        let range = symbol.range;

        let upper_name = name.to_ascii_uppercase();
        // Under the CODESYS profile a variable, parameter or enum value may be named ON, NULL or
        // SET, as OSCAT (TIMER_EXT.ON, FF_DRE.SET) and WAGO (eChar.Null) name them
        // (docs/IEC_DEVIATIONS.md DEV-034; spec 01 §3); POU names keep the reserved table.
        let keyword_name = self.table.dialect().is_codesys() && is_contextual_keyword_name(&name);
        let allow_reserved = (matches!(symbol.kind, SymbolKind::Parameter { .. })
            && (matches!(upper_name.as_str(), "EN" | "ENO") || keyword_name))
            || (matches!(symbol.kind, SymbolKind::Method { .. })
                && matches!(upper_name.as_str(), "GET" | "SET"))
            || (matches!(symbol.kind, SymbolKind::Variable { .. })
                && (upper_name == "STEP" || keyword_name))
            || (matches!(symbol.kind, SymbolKind::EnumValue { .. }) && keyword_name);
        // The external-source parser validates quoted block names. Keep the
        // quotes in the table so a symbolic name stays distinct from a local.
        if !(self.scl_external_source && name.starts_with('"') && name.ends_with('"')) {
            self.validate_identifier(&name, range, allow_reserved);
        }

        // Check for duplicate in current scope
        if let Some(existing) = self.table.resolve_current(&name) {
            let distinct_enum_values = matches!(symbol.kind, SymbolKind::EnumValue { .. })
                && self.table.get(existing).is_some_and(|existing_symbol| {
                    matches!(existing_symbol.kind, SymbolKind::EnumValue { .. })
                        && existing_symbol.parent != symbol.parent
                });
            // Only report duplicate if it's in the same scope (not from parent)
            let current_scope = self.table.current_scope();
            if !distinct_enum_values
                && let Some(scope) = self.table.get_scope(current_scope)
                && scope.lookup_local(&name).is_some()
            {
                let existing_symbol = self.table.get(existing);
                // A standard function block (`TON`, ...) has no source location.
                let standard = existing_symbol.is_some_and(|existing| {
                    existing.range.is_empty()
                        && existing.origin.is_none()
                        && matches!(existing.kind, SymbolKind::FunctionBlock)
                });
                let message = if standard {
                    format!(
                        "duplicate declaration of '{}', the name of a standard function block",
                        name
                    )
                } else {
                    format!("duplicate declaration of '{}'", name)
                };
                let mut diag =
                    Diagnostic::error(DiagnosticCode::DuplicateDeclaration, range, message);
                if let Some(existing_symbol) = existing_symbol.filter(|_| !standard) {
                    diag = diag.with_related(existing_symbol.range, "previously declared here");
                }
                self.diagnostics.add(diag);
            }
        }

        self.table.add_symbol(symbol)
    }

    pub(super) fn validate_identifier(
        &mut self,
        name: &str,
        range: TextRange,
        allow_reserved: bool,
    ) {
        if !allow_reserved && is_reserved_keyword(name) {
            self.diagnostics.error(
                DiagnosticCode::InvalidIdentifier,
                range,
                format!("reserved keyword '{}' cannot be used as identifier", name),
            );
            return;
        }

        if !is_valid_identifier(name) {
            self.diagnostics.error(
                DiagnosticCode::InvalidIdentifier,
                range,
                format!("invalid identifier '{}'", name),
            );
            return;
        }

        // Under the CODESYS profile a name that is a CODESYS operator's, as `log` is LOG's, is no
        // identifier for a CODESYS compiler, which takes its operator names as keywords
        // (specification 28 §10).
        if self.table.dialect().is_codesys()
            && let Some(operator) = codesys_operator_name(name)
        {
            self.diagnostics.warning(
                DiagnosticCode::CodesysOperatorName,
                range,
                format!(
                    "'{name}' is the name of the CODESYS operator {operator}: CODESYS takes its \
                     operator names as keywords and refuses them as names"
                ),
            );
        }
    }

    pub(super) fn current_parent(&self) -> Option<SymbolId> {
        self.parent_stack.last().copied()
    }

    pub(super) fn current_namespace_path(&self) -> Vec<SmolStr> {
        if let Some(namespace) = &self.namespace_override {
            return namespace.clone();
        }
        let mut parts = Vec::new();
        for symbol_id in &self.parent_stack {
            let Some(symbol) = self.table.get(*symbol_id) else {
                continue;
            };
            if matches!(symbol.kind, SymbolKind::Namespace) {
                parts.push(symbol.name.clone());
            }
        }
        parts
    }

    pub(super) fn qualify_current_name(&self, name: &SmolStr) -> SmolStr {
        let parts = self.current_namespace_path();
        qualify_name(&parts, name)
    }
}

/// The namespace paths that the `USING` directive `node` names, each with its range.
pub(super) fn using_directive_paths(node: &SyntaxNode) -> Vec<(Vec<SmolStr>, TextRange)> {
    node.children()
        .filter(|child| matches!(child.kind(), SyntaxKind::QualifiedName | SyntaxKind::Name))
        .filter_map(|child| qualified_name_parts(&child))
        .map(|(parts, range)| (parts.into_iter().map(|(name, _)| name).collect(), range))
        .filter(|(path, _): &(Vec<SmolStr>, TextRange)| !path.is_empty())
        .collect()
}

#[derive(Clone, Copy)]
pub(super) enum NamespaceEntry {
    Pushed,
    Reused { previous_scope: ScopeId },
}
