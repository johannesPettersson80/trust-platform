//! The declaration that a type's one-part name names (specification 04 §9, rule 5; checklist
//! G438): from the scope that names it outward, each scope's own declarations of the name, then
//! the names its `USING` directives bring in. A namespace's own declarations are those under its
//! path, the global namespace's those under no prefix, and a POU declares none, nor does an
//! interface, whose scope has a namespace's kind but is no namespace. At each scope the
//! declarations of this file and of the project's other files count alike, so the nearest
//! declaration wins however the files split the project (IEC 61131-3 Ed.3 Table 65 NOTE).

use super::types::collector_semantic_role_for_symbol;
use super::*;
use crate::db::diagnostics::ambiguous_type_message;
use crate::semantic::{QualifiedName, SemanticOutcome, SemanticRole, LEGACY_UNKNOWN_TYPE_ID};
use crate::symbols::STANDARD_FUNCTION_BLOCKS;

/// What one `USING` directive brings in under a name.
enum Brought {
    /// A declaration of this file.
    Symbol(SymbolId),
    /// A type this file has registered, declared later in it or imported.
    Registered(TypeId),
    /// A type declared in another file of the project.
    Project(SmolStr),
}

impl SymbolCollector<'_> {
    /// The type that the one-part name `name` names where the collector stands. A scope's own
    /// declarations of the name come before its directives', and two different declarations that
    /// one scope's directives bring in make the name ambiguous. A non-type of the name does not end
    /// the search, so a variable named like a type does not hide it. A standard function block
    /// comes after every scope: the global namespace's `USING` directives may bring in a block named
    /// like it, as IEC 61131-3 Ed.3 Table 66, feature 1, shows (`USING Standard.Timers;` in the
    /// global namespace, then `TON`).
    pub(super) fn resolve_one_part_type_outcome(
        &mut self,
        name: &SmolStr,
        range: Option<TextRange>,
    ) -> SemanticOutcome<TypeId> {
        if let Some(id) = TypeId::from_builtin_name(name) {
            return SemanticOutcome::Resolved(id);
        }
        let mut namespace = self.current_namespace_path();
        let mut not_a_type = None;
        let mut standard = None;
        let mut scope_id = Some(self.table.current_scope());
        while let Some(id) = scope_id {
            let Some(scope) = self.table.get_scope(id) else {
                break;
            };
            let kind = scope.kind;
            scope_id = scope.parent;
            // An interface's scope has a namespace's kind but is no namespace: like a POU's, it
            // declares no type, and the namespace path goes on past it unchanged.
            let a_namespace = kind == ScopeKind::Namespace
                && !scope
                    .owner
                    .and_then(|owner| self.table.get(owner))
                    .is_some_and(|owner| matches!(owner.kind, SymbolKind::Interface));
            let local = scope.lookup_local(name);
            let usings: Vec<Vec<SmolStr>> = scope
                .using_directives
                .iter()
                .map(|using| using.path.clone())
                .collect();
            let declared = match kind {
                ScopeKind::Global => Some(name.clone()),
                ScopeKind::Namespace if a_namespace => Some(qualify_name(&namespace, name)),
                _ => None,
            };
            let in_file = local.or_else(|| match kind {
                ScopeKind::Namespace if a_namespace => {
                    let mut parts = namespace.clone();
                    parts.push(name.clone());
                    self.table.resolve_qualified(&parts)
                }
                _ => None,
            });
            if let Some(symbol_id) = in_file {
                match self.type_of_symbol(symbol_id, range) {
                    Ok(type_id) if kind == ScopeKind::Global && is_standard_block(name) => {
                        standard = Some(type_id);
                    }
                    Ok(type_id) => return SemanticOutcome::Resolved(type_id),
                    Err(wrong_kind) => {
                        not_a_type.get_or_insert(wrong_kind);
                    }
                }
            }
            if let Some(declared) = declared {
                if let Some(type_id) = self.table.lookup_registered_type_name(&declared) {
                    if kind == ScopeKind::Global && is_standard_block(name) {
                        standard = Some(type_id);
                    } else {
                        return SemanticOutcome::Resolved(type_id);
                    }
                } else if let Some(outcome) = self.import_project_type(&declared, range) {
                    return outcome;
                }
            }
            match self.brought_in_by(&usings, name) {
                Ok(None) => {}
                Ok(Some(brought)) => match brought {
                    Brought::Symbol(symbol_id) => match self.type_of_symbol(symbol_id, range) {
                        Ok(type_id) => return SemanticOutcome::Resolved(type_id),
                        Err(wrong_kind) => {
                            not_a_type.get_or_insert(wrong_kind);
                        }
                    },
                    Brought::Registered(type_id) => return SemanticOutcome::Resolved(type_id),
                    Brought::Project(qualified) => {
                        if let Some(outcome) = self.import_project_type(&qualified, range) {
                            return outcome;
                        }
                    }
                },
                Err(()) => {
                    return SemanticOutcome::Ambiguous {
                        name: QualifiedName::new(vec![name.clone()])
                            .expect("single-part qualified name"),
                        range,
                    };
                }
            }
            if a_namespace {
                namespace.pop();
            }
        }
        if let Some(type_id) = standard {
            return SemanticOutcome::Resolved(type_id);
        }
        not_a_type.unwrap_or_else(|| SemanticOutcome::Unknown {
            name: QualifiedName::new(vec![name.clone()]),
            range,
        })
    }

    /// The name under which a structure's base, written `written` at `range`, is recorded, so that
    /// every later lookup of the record finds the declaration that the name names where the
    /// structure is declared. A one-part name names its nearest declaration (specification 04 §9,
    /// rule 5), whose full name is recorded; a qualified name names the declaration of that name and
    /// is recorded as written, as is a name that names no type, for the inheritance checks to report.
    /// A name that two declarations brought in by one scope's `USING` directives make ambiguous is
    /// reported here, where that scope is known, and nothing is recorded: a later lookup of the name
    /// could find an outer declaration instead.
    pub(super) fn struct_base_name(
        &mut self,
        written: SmolStr,
        range: TextRange,
    ) -> Option<SmolStr> {
        if written.contains('.') {
            return Some(written);
        }
        match self.resolve_one_part_type_outcome(&written, Some(range)) {
            SemanticOutcome::Resolved(type_id) => {
                Some(self.table.type_name(type_id).unwrap_or(written))
            }
            SemanticOutcome::Ambiguous { name, .. } => {
                self.diagnostics.error(
                    DiagnosticCode::CannotResolve,
                    range,
                    ambiguous_type_message(&name),
                );
                None
            }
            _ => Some(written),
        }
    }

    /// The type that the symbol `symbol_id` declares, refused when it is `INTERNAL` to another
    /// namespace, or the outcome for a symbol that declares none.
    fn type_of_symbol(
        &mut self,
        symbol_id: SymbolId,
        range: Option<TextRange>,
    ) -> Result<TypeId, SemanticOutcome<TypeId>> {
        let Some(symbol) = self.table.get(symbol_id) else {
            return Err(SemanticOutcome::Unknown { name: None, range });
        };
        if !symbol.is_type() {
            return Err(SemanticOutcome::WrongKind {
                symbol_id,
                expected: SemanticRole::Type,
                actual: collector_semantic_role_for_symbol(symbol),
                range,
            });
        }
        let type_id = symbol.type_id;
        self.refuse_internal_type_outside(symbol_id, range);
        Ok(type_id)
    }

    /// The declaration of `name` that the directives `usings` of one scope bring in: `None` when
    /// they bring in none, `Err` when they bring in two different ones. A nested namespace of the
    /// name is none (IEC 61131-3 Ed.3 §6.9.4, Example 2).
    fn brought_in_by(
        &self,
        usings: &[Vec<SmolStr>],
        name: &SmolStr,
    ) -> Result<Option<Brought>, ()> {
        let mut found: Option<(SmolStr, Brought)> = None;
        for using in usings {
            let mut parts = using.clone();
            parts.push(name.clone());
            let qualified = qualified_name_string(&parts);
            let brought = if let Some(symbol_id) = self.table.resolve_qualified(&parts) {
                if self
                    .table
                    .get(symbol_id)
                    .is_some_and(|symbol| matches!(symbol.kind, SymbolKind::Namespace))
                {
                    continue;
                }
                Brought::Symbol(symbol_id)
            } else if let Some(type_id) = self.table.lookup_registered_type_name(&qualified) {
                Brought::Registered(type_id)
            } else if self
                .project_types
                .is_some_and(|provider| provider.catalog_entry(qualified.as_str()).is_some())
            {
                Brought::Project(qualified.clone())
            } else {
                continue;
            };
            match &found {
                Some((previous, _)) if previous.eq_ignore_ascii_case(&qualified) => {}
                Some(_) => return Err(()),
                None => found = Some((qualified, brought)),
            }
        }
        Ok(found.map(|(_, brought)| brought))
    }

    /// The outcome of importing `qualified`, a type declared in another file of the project, or
    /// `None` when the project declares no type of that name or the import gives none.
    pub(super) fn import_project_type(
        &mut self,
        qualified: &SmolStr,
        range: Option<TextRange>,
    ) -> Option<SemanticOutcome<TypeId>> {
        let provider = self.project_types?;
        let entry = provider.catalog_entry(qualified.as_str())?;
        let imported = match entry.kind {
            ProjectTypeKind::Data => {
                if self.importing_project_types.contains(qualified.as_str()) {
                    self.diagnose_project_type_import_cycle(qualified, range);
                    return Some(SemanticOutcome::SuppressedCascade {
                        primary: DiagnosticCode::CyclicDependency,
                        range,
                    });
                }
                self.importing_project_types.insert(qualified.clone());
                let imported = provider
                    .load_type_declaration(qualified.as_str(), &entry)
                    .and_then(|decl| self.import_project_data_type(qualified, &decl));
                self.importing_project_types.remove(qualified.as_str());
                imported.unwrap_or(LEGACY_UNKNOWN_TYPE_ID)
            }
            ProjectTypeKind::FunctionBlock
            | ProjectTypeKind::Class
            | ProjectTypeKind::Interface => {
                self.register_imported_carrier_type(qualified, entry.kind)
            }
        };
        (imported != TypeId::UNKNOWN).then_some(SemanticOutcome::Resolved(imported))
    }
}

/// Whether `name` is a standard function block's (specification 08).
fn is_standard_block(name: &str) -> bool {
    STANDARD_FUNCTION_BLOCKS
        .iter()
        .any(|block| block.eq_ignore_ascii_case(name))
}
