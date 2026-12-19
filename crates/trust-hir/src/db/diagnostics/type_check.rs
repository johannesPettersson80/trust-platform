use super::super::*;
use super::context::{
    action_context, is_top_level_stmt_list, pou_context, property_type_for_node, PouContext,
    PouContextResolution,
};
use crate::db::queries::name_from_node;

/// What type checking learns of a file's expressions, by text range: each expression's type, the
/// symbol each name, member and call resolved to, and the arguments that calls write.
#[derive(Default)]
pub(in crate::db) struct ExpressionTypeMap {
    pub(in crate::db) types: FxHashMap<(u32, u32), TypeId>,
    pub(in crate::db) symbols: FxHashMap<(u32, u32), SymbolId>,
    pub(in crate::db) written_arguments: FxHashSet<(u32, u32)>,
}

impl ExpressionTypeMap {
    fn take_from(&mut self, checker: &mut TypeChecker<'_>) {
        self.types.extend(checker.take_expression_types());
        self.symbols.extend(checker.take_resolved_symbols());
        self.written_arguments
            .extend(checker.take_written_arguments());
    }
}

pub(in crate::db) fn type_check_file(
    symbols: &mut SymbolTable,
    root: &SyntaxNode,
    diagnostics: &mut DiagnosticBuilder,
) -> ExpressionTypeMap {
    let mut expression_types = ExpressionTypeMap::default();
    diagnose_duplicate_actions(root, diagnostics);

    // Find all POUs and type-check their bodies
    for node in root.descendants() {
        match node.kind() {
            SyntaxKind::Program
            | SyntaxKind::SclOrganizationBlock
            | SyntaxKind::Function
            | SyntaxKind::FunctionBlock
            | SyntaxKind::Method => {
                type_check_pou_with_expression_types(
                    symbols,
                    &node,
                    diagnostics,
                    Some(&mut expression_types),
                );
            }
            SyntaxKind::Action => {
                type_check_action_with_expression_types(
                    symbols,
                    &node,
                    diagnostics,
                    Some(&mut expression_types),
                );
            }
            SyntaxKind::Property => {
                type_check_property_with_expression_types(
                    symbols,
                    &node,
                    diagnostics,
                    Some(&mut expression_types),
                );
            }
            _ => {}
        }
    }
    expression_types
}

fn diagnose_duplicate_actions(root: &SyntaxNode, diagnostics: &mut DiagnosticBuilder) {
    for owner in root
        .descendants()
        .filter(|node| matches!(node.kind(), SyntaxKind::Program | SyntaxKind::FunctionBlock))
    {
        let mut seen = FxHashMap::default();
        for action in owner.descendants().filter(|node| {
            node.kind() == SyntaxKind::Action
                && node
                    .ancestors()
                    .skip(1)
                    .find(|ancestor| {
                        matches!(
                            ancestor.kind(),
                            SyntaxKind::Program | SyntaxKind::FunctionBlock
                        )
                    })
                    .is_some_and(|ancestor| ancestor == owner)
        }) {
            let Some((name, range)) = name_from_node(&action) else {
                continue;
            };
            let key = name.to_ascii_uppercase();
            if let Some(previous_range) = seen.insert(key, range) {
                diagnostics.add(
                    Diagnostic::error(
                        DiagnosticCode::DuplicateDeclaration,
                        range,
                        format!("duplicate action declaration of '{}'", name),
                    )
                    .with_related(previous_range, "previously declared here"),
                );
            }
        }
    }
}

/// Type checks a single POU (Program, Function, FunctionBlock, or Method).
fn type_check_pou_with_expression_types(
    symbols: &mut SymbolTable,
    node: &SyntaxNode,
    diagnostics: &mut DiagnosticBuilder,
    expression_types: Option<&mut ExpressionTypeMap>,
) {
    let context = pou_context(symbols, node);
    if diagnose_context_failure(&context, node, diagnostics) {
        return;
    }

    if node.kind() == SyntaxKind::Method
        && let Some(symbol_id) = context.symbol_id
        && let Some(symbol) = symbols.get(symbol_id)
        && let Some(parent_id) = symbol.parent
        && let Some(parent) = symbols.get(parent_id)
        && matches!(&parent.kind, SymbolKind::Interface)
    {
        return;
    }

    // Create type checker
    let mut checker = TypeChecker::new(symbols, diagnostics, context.scope_id);
    checker.set_return_type(context.return_type);
    checker.set_receiver_types(context.this_type, context.super_type);
    checker.set_current_pou(context.symbol_id);

    // Find and check all statements in the POU body
    for stmt_list in node
        .descendants()
        .filter(|n| n.kind() == SyntaxKind::StmtList)
    {
        if !is_top_level_stmt_list(&stmt_list, node) {
            continue;
        }
        checker.stmt().check_statement_list_with_labels(&stmt_list);
    }

    // A Rust function's result is its Rust item's (specification 48 RU-23), and a Rust function
    // block's method's its Rust method's (RU-32).
    if !crate::rust_pous::is_in_rust_pou(node) {
        checker.finish_return_checks(node);
    }

    if let Some(expression_types) = expression_types {
        expression_types.take_from(&mut checker);
    }
}

fn type_check_property_with_expression_types(
    symbols: &mut SymbolTable,
    node: &SyntaxNode,
    diagnostics: &mut DiagnosticBuilder,
    mut expression_types: Option<&mut ExpressionTypeMap>,
) {
    let context = pou_context(symbols, node);
    if diagnose_context_failure(&context, node, diagnostics) {
        return;
    }
    let prop_type = property_type_for_node(symbols, node);

    for stmt_list in node
        .descendants()
        .filter(|n| n.kind() == SyntaxKind::StmtList)
    {
        if !is_top_level_stmt_list(&stmt_list, node) {
            continue;
        }

        let is_get = matches!(
            stmt_list.parent().map(|parent| parent.kind()),
            Some(SyntaxKind::PropertyGet)
        );
        let return_type = match stmt_list.parent().map(|parent| parent.kind()) {
            Some(SyntaxKind::PropertyGet) => prop_type,
            Some(SyntaxKind::PropertySet) => None,
            _ => context.return_type,
        };

        let mut checker = TypeChecker::new(symbols, diagnostics, context.scope_id);
        checker.set_return_type(return_type);
        checker.set_receiver_types(context.this_type, context.super_type);
        if is_get {
            checker.set_current_pou(context.symbol_id);
        }
        if matches!(
            stmt_list.parent().map(|parent| parent.kind()),
            Some(SyntaxKind::PropertySet)
        ) {
            checker.set_property_set(context.symbol_id);
        }
        checker.stmt().check_statement_list_with_labels(&stmt_list);

        if let Some(expression_types) = expression_types.as_mut() {
            expression_types.take_from(&mut checker);
        }
    }
}

fn type_check_action_with_expression_types(
    symbols: &mut SymbolTable,
    node: &SyntaxNode,
    diagnostics: &mut DiagnosticBuilder,
    expression_types: Option<&mut ExpressionTypeMap>,
) {
    let context = action_context(symbols, node);
    if diagnose_context_failure(&context, node, diagnostics) {
        return;
    }
    let mut checker = TypeChecker::new(symbols, diagnostics, context.scope_id);
    checker.set_return_type(None);
    checker.set_receiver_types(context.this_type, context.super_type);
    checker.set_current_pou(context.symbol_id);

    if let Some(stmt_list) = node.children().find(|n| n.kind() == SyntaxKind::StmtList) {
        checker.stmt().check_statement_list_with_labels(&stmt_list);
    }

    if let Some(expression_types) = expression_types {
        expression_types.take_from(&mut checker);
    }
}

fn diagnose_context_failure(
    context: &PouContext,
    node: &SyntaxNode,
    diagnostics: &mut DiagnosticBuilder,
) -> bool {
    match context.resolution {
        PouContextResolution::Resolved | PouContextResolution::NoPouAncestor => false,
        PouContextResolution::MissingName => {
            diagnostics.error(
                DiagnosticCode::CannotResolve,
                node.text_range(),
                "cannot resolve semantic context for unnamed POU",
            );
            true
        }
        PouContextResolution::MissingOwnerSymbol => {
            diagnostics.error(
                DiagnosticCode::CannotResolve,
                node.text_range(),
                "cannot resolve semantic owner for POU context",
            );
            true
        }
        PouContextResolution::MissingOwnerScope => {
            diagnostics.error(
                DiagnosticCode::CannotResolve,
                node.text_range(),
                "cannot resolve owner scope for POU context",
            );
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use trust_syntax::parser::parse;

    #[test]
    fn type_check_reports_missing_pou_owner_instead_of_global_fallback() {
        let parsed = parse("PROGRAM Main\nEND_PROGRAM\n");
        let root = parsed.syntax();
        let mut symbols = SymbolTable::new();
        let mut diagnostics = DiagnosticBuilder::new();

        type_check_file(&mut symbols, &root, &mut diagnostics);

        let diagnostics = diagnostics.finish();
        assert!(
            diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == DiagnosticCode::CannotResolve),
            "expected CannotResolve for missing POU owner, got {diagnostics:?}"
        );
    }
}
