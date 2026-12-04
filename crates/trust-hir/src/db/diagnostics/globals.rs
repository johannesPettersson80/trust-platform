use super::super::queries::*;
use super::super::*;
use super::context::{
    find_symbol_by_name_range, is_global_symbol, namespace_path_for_symbol, normalized_name,
    resolve_header_type_symbol_outcome, resolve_type_symbol_by_name_in_scope_outcome,
};
use super::expression::is_expression_kind;
use crate::semantic::{QualifiedName, SemanticOutcome};

/// The error for a type name that two declarations of one scope's `USING` directives share.
pub(in crate::db) fn ambiguous_type_message(name: &QualifiedName) -> String {
    format!(
        "ambiguous type reference to '{}'; qualify the name",
        name.display()
    )
}

pub(in crate::db) fn resolve_pending_types_with_table(
    symbols: &SymbolTable,
    pending: Vec<PendingType>,
    diagnostics: &mut DiagnosticBuilder,
) {
    for entry in pending {
        let outcome = match entry.header_of {
            Some(owner) => resolve_header_type_symbol_outcome(symbols, owner, entry.name.as_str()),
            None => resolve_type_symbol_by_name_in_scope_outcome(
                symbols,
                entry.name.as_str(),
                entry.scope_id,
            ),
        };
        match outcome {
            SemanticOutcome::Resolved(_) => {}
            SemanticOutcome::WrongKind { symbol_id, .. } => {
                let Some(symbol) = symbols.get(symbol_id) else {
                    diagnostics.error(
                        DiagnosticCode::CannotResolve,
                        entry.range,
                        format!("cannot resolve type '{}'", entry.name),
                    );
                    continue;
                };
                let role = non_type_role(&symbol.kind).unwrap_or("symbol");
                diagnostics.error(
                    DiagnosticCode::InvalidOperation,
                    entry.range,
                    format!("identifier '{}' is a {role}, not a type", symbol.name),
                );
            }
            SemanticOutcome::Ambiguous { name, .. } => diagnostics.error(
                DiagnosticCode::CannotResolve,
                entry.range,
                ambiguous_type_message(&name),
            ),
            SemanticOutcome::SuppressedCascade { .. } => {}
            SemanticOutcome::InvariantViolation { message, .. } => diagnostics.error(
                DiagnosticCode::CannotResolve,
                entry.range,
                message.to_string(),
            ),
            SemanticOutcome::Unknown { .. } => diagnostics.error(
                DiagnosticCode::UndefinedType,
                entry.range,
                format!("cannot resolve type '{}'", entry.name),
            ),
        }
    }
}

fn non_type_role(kind: &SymbolKind) -> Option<&'static str> {
    match kind {
        SymbolKind::Variable { .. } | SymbolKind::Parameter { .. } => Some("variable"),
        SymbolKind::Constant => Some("constant"),
        SymbolKind::EnumValue { .. } => Some("enum value"),
        SymbolKind::Function { .. } => Some("function"),
        SymbolKind::Method { .. } => Some("method"),
        SymbolKind::Property { .. } => Some("property"),
        SymbolKind::Namespace => Some("namespace"),
        SymbolKind::Program => Some("program"),
        SymbolKind::Configuration => Some("configuration"),
        SymbolKind::Resource => Some("resource"),
        SymbolKind::Task => Some("task"),
        SymbolKind::ProgramInstance => Some("program instance"),
        SymbolKind::Action => Some("action"),
        SymbolKind::Type
        | SymbolKind::FunctionBlock
        | SymbolKind::Class
        | SymbolKind::Interface => None,
    }
}

#[derive(Hash, PartialEq, Eq)]
struct GlobalKey {
    namespace: Vec<SmolStr>,
    name: SmolStr,
}

struct GlobalInfo {
    type_id: TypeId,
    is_constant: bool,
    origin: SymbolOrigin,
    range: TextRange,
}

pub(in crate::db) fn check_global_external_links_with_project(
    symbols: &mut SymbolTable,
    root: &SyntaxNode,
    diagnostics: &mut DiagnosticBuilder,
    file_id: FileId,
) {
    // Collision ranges belong to the file that declares them. Report a collision at a
    // declaration in this file, or else at the first reference to the name here; a file
    // that neither declares nor references the name does not get it.
    for collision in symbols.import_collisions() {
        let is_local = |file: Option<FileId>| file.is_none_or(|file| file == file_id);
        // A standard function block (`TON`, `R_TRIG`, ...) is in every table without a
        // source location (an empty range): it is declared in no file, so the collision
        // belongs where the other declaration is or where the name is used.
        let standard = collision.existing_file.is_none() && collision.existing_range.is_empty();
        let existing_local = !standard && is_local(collision.existing_file);
        let range = if is_local(collision.duplicate_file) {
            collision.duplicate_range
        } else if existing_local {
            collision.existing_range
        } else if let Some(range) = first_reference_range(root, collision.name.as_str()) {
            range
        } else {
            continue;
        };
        let message = if standard {
            format!(
                "duplicate imported declaration of '{}', the name of a standard function block",
                collision.name
            )
        } else {
            format!("duplicate imported declaration of '{}'", collision.name)
        };
        let mut diagnostic =
            Diagnostic::error(DiagnosticCode::DuplicateDeclaration, range, message);
        if existing_local && range != collision.existing_range {
            diagnostic = diagnostic.with_related(
                collision.existing_range,
                "previously imported or declared here",
            );
        }
        diagnostics.add(diagnostic);
    }

    let globals = global_declarations(symbols, file_id, |symbol, existing| {
        let diagnostic = Diagnostic::error(
            DiagnosticCode::DuplicateDeclaration,
            symbol.range,
            format!("duplicate global declaration of '{}'", symbol.name),
        )
        .with_related(existing.range, "previously declared here");
        diagnostics.add(diagnostic);
    });

    for block in root
        .descendants()
        .filter(|n| n.kind() == SyntaxKind::VarBlock)
    {
        let qualifier = var_qualifier_from_block(&block);
        if qualifier != VarQualifier::External {
            continue;
        }
        let is_constant = var_block_is_constant(&block);
        for var_decl in block.children().filter(|n| n.kind() == SyntaxKind::VarDecl) {
            let has_initializer = var_decl.children().any(|n| is_expression_kind(n.kind()));
            for name_node in var_decl.children().filter(|n| n.kind() == SyntaxKind::Name) {
                let Some((name, range)) = name_from_node(&name_node) else {
                    continue;
                };
                let symbol_id = find_symbol_by_name_range(symbols, name.as_str(), range);
                let Some(type_id) = symbol_id
                    .and_then(|id| symbols.get(id))
                    .map(|sym| sym.type_id)
                else {
                    continue;
                };
                let namespace = symbol_id
                    .map(|id| namespace_path_for_symbol(symbols, id))
                    .unwrap_or_default();
                let Some(global) = nearest_global(&globals, &namespace, name.as_str()) else {
                    diagnostics.error(
                        DiagnosticCode::UndefinedVariable,
                        range,
                        format!("VAR_EXTERNAL '{}' has no matching VAR_GLOBAL", name),
                    );
                    continue;
                };

                let mut link_ok = true;
                let target_type = symbols.resolve_alias_type(global.type_id);
                let source_type = symbols.resolve_alias_type(type_id);
                if target_type != TypeId::UNKNOWN
                    && source_type != TypeId::UNKNOWN
                    && target_type != source_type
                {
                    diagnostics.error(
                        DiagnosticCode::TypeMismatch,
                        range,
                        format!(
                            "VAR_EXTERNAL '{}' type '{}' does not match VAR_GLOBAL type '{}'",
                            name,
                            symbols.type_name(source_type).unwrap_or_else(|| "?".into()),
                            symbols.type_name(target_type).unwrap_or_else(|| "?".into())
                        ),
                    );
                    link_ok = false;
                }

                if global.is_constant && !is_constant {
                    diagnostics.error(
                        DiagnosticCode::InvalidOperation,
                        range,
                        format!(
                            "VAR_EXTERNAL '{}' must be CONSTANT to match VAR_GLOBAL CONSTANT",
                            name
                        ),
                    );
                    link_ok = false;
                }

                if has_initializer {
                    diagnostics.error(
                        DiagnosticCode::InvalidOperation,
                        range,
                        format!("VAR_EXTERNAL '{}' cannot declare an initial value", name),
                    );
                    link_ok = false;
                }

                if link_ok
                    && let Some(symbol_id) = symbol_id
                    && let Some(symbol) = symbols.get_mut(symbol_id)
                {
                    symbol.origin = Some(global.origin);
                }
            }
        }
    }
}

/// The global declarations of `symbols` by namespace and name. `duplicate` is told of each
/// declaration that repeats a namespace and name, with the declaration it repeats.
fn global_declarations(
    symbols: &SymbolTable,
    file_id: FileId,
    mut duplicate: impl FnMut(&Symbol, &GlobalInfo),
) -> FxHashMap<GlobalKey, GlobalInfo> {
    let mut globals: FxHashMap<GlobalKey, GlobalInfo> = FxHashMap::default();
    for symbol in symbols.iter() {
        if !is_global_symbol(symbols, symbol) {
            continue;
        }
        let key = GlobalKey {
            namespace: namespace_path_for_symbol(symbols, symbol.id),
            name: normalized_name(symbol.name.as_str()),
        };
        let info = GlobalInfo {
            type_id: symbol.type_id,
            is_constant: matches!(symbol.kind, SymbolKind::Constant),
            origin: symbol.origin.unwrap_or(SymbolOrigin {
                file_id,
                symbol_id: symbol.id,
            }),
            range: symbol.range,
        };
        if let Some(existing) = globals.insert(key, info) {
            duplicate(symbol, &existing);
        }
    }
    globals
}

/// The global that a `VAR_EXTERNAL` named `name` in `namespace` names: in that namespace or the
/// nearest enclosing one, up to the global namespace (IEC 61131-3 §6.9.1, §6.9.3).
fn nearest_global<'a>(
    globals: &'a FxHashMap<GlobalKey, GlobalInfo>,
    namespace: &[SmolStr],
    name: &str,
) -> Option<&'a GlobalInfo> {
    let name = normalized_name(name);
    (0..=namespace.len()).rev().find_map(|depth| {
        globals.get(&GlobalKey {
            namespace: namespace[..depth].to_vec(),
            name: name.clone(),
        })
    })
}

/// The globals that the `VAR_EXTERNAL` declarations among `used` name, by their origin: a POU uses a
/// global through its `VAR_EXTERNAL` declaration (IEC 61131-3 §6.5.2.1, Figure 8), so a use of the
/// external is a use of the global (specification 28 §1).
pub(in crate::db) fn used_external_globals(
    symbols: &SymbolTable,
    file_id: FileId,
    used: &FxHashSet<SymbolId>,
) -> Vec<SymbolOrigin> {
    let externals: Vec<&Symbol> = used
        .iter()
        .filter_map(|id| symbols.get(*id))
        .filter(|symbol| symbol.declared_qualifier == Some(VarQualifier::External))
        .collect();
    if externals.is_empty() {
        return Vec::new();
    }
    let globals = global_declarations(symbols, file_id, |_, _| {});
    externals
        .into_iter()
        .filter_map(|external| {
            let namespace = namespace_path_for_symbol(symbols, external.id);
            nearest_global(&globals, &namespace, external.name.as_str()).map(|global| global.origin)
        })
        .collect()
}

/// Range of the first identifier in `root` that refers to `name` (a name or type reference).
fn first_reference_range(root: &SyntaxNode, name: &str) -> Option<TextRange> {
    root.descendants_with_tokens()
        .filter_map(|element| element.into_token())
        .find(|token| {
            token.kind() == SyntaxKind::Ident
                && token.text().eq_ignore_ascii_case(name)
                && token
                    .parent_ancestors()
                    .take(3)
                    .any(|node| matches!(node.kind(), SyntaxKind::NameRef | SyntaxKind::TypeRef))
        })
        .map(|token| token.text_range())
}
