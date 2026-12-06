use super::super::super::queries::name_from_node;
use super::super::super::*;
use super::super::context::find_symbol_by_name_range;
use super::MethodOwner;

pub(super) fn check_class_modifiers(
    symbols: &SymbolTable,
    class_symbol: &Symbol,
    owner: MethodOwner,
    class_range: TextRange,
    declared_methods: &[SymbolId],
    diagnostics: &mut DiagnosticBuilder,
) {
    if class_symbol.modifiers.is_final && class_symbol.modifiers.is_abstract {
        diagnostics.error(
            DiagnosticCode::InvalidOperation,
            class_range,
            format!("{} cannot be FINAL and ABSTRACT", owner.label()),
        );
    }

    let has_abstract_method = declared_methods.iter().any(|id| {
        symbols
            .get(*id)
            .map(|sym| sym.modifiers.is_abstract)
            .unwrap_or(false)
    });

    // A class only (IEC 61131-3 Ed.3 §6.6.5.8.2): an ABSTRACT block may implement every method, to
    // be a base that is not instantiated, as §6.6.7.5 leaves its features to the implementer
    // (specification 04).
    if owner == MethodOwner::Class && class_symbol.modifiers.is_abstract && !has_abstract_method {
        diagnostics.error(
            DiagnosticCode::InvalidOperation,
            class_range,
            "abstract class must declare at least one abstract method",
        );
    }

    for method_id in declared_methods.iter().copied() {
        let Some(method_sym) = symbols.get(method_id) else {
            continue;
        };
        if method_sym.modifiers.is_abstract && !class_symbol.modifiers.is_abstract {
            diagnostics.error(
                DiagnosticCode::InvalidOperation,
                method_sym.range,
                format!("abstract method requires an ABSTRACT {}", owner.label()),
            );
        }
        if method_sym.modifiers.is_abstract && method_sym.modifiers.is_override {
            diagnostics.error(
                DiagnosticCode::InvalidOperation,
                method_sym.range,
                "ABSTRACT cannot be combined with OVERRIDE",
            );
        }
        if method_sym.modifiers.is_abstract && method_sym.modifiers.is_final {
            diagnostics.error(
                DiagnosticCode::InvalidOperation,
                method_sym.range,
                "ABSTRACT cannot be combined with FINAL",
            );
        }
    }
}

/// An `ABSTRACT` method "is abstract" (IEC 61131-3 Ed.3 Table 48, row 8): it has no implementation,
/// which the classes and blocks that derive from its owner provide (§6.6.5.8.3). A statement in its
/// body is therefore an error (`E202`) at its statements, under every profile (specification 04,
/// rule 10 of section 3); an empty statement (`;`) is none.
pub(super) fn check_abstract_method_bodies(
    symbols: &SymbolTable,
    owner: &SyntaxNode,
    diagnostics: &mut DiagnosticBuilder,
) {
    for method in owner
        .descendants()
        .filter(|node| node.kind() == SyntaxKind::Method)
    {
        let Some((name, range)) = name_from_node(&method) else {
            continue;
        };
        let is_abstract = find_symbol_by_name_range(symbols, name.as_str(), range)
            .and_then(|id| symbols.get(id))
            .is_some_and(|symbol| symbol.modifiers.is_abstract);
        if !is_abstract {
            continue;
        }
        let Some(body) = method
            .children()
            .find(|node| node.kind() == SyntaxKind::StmtList)
        else {
            continue;
        };
        let mut statements = body
            .children()
            .filter(|node| node.kind() != SyntaxKind::EmptyStmt);
        let Some(first) = statements.next() else {
            continue;
        };
        let last = statements.last().unwrap_or_else(|| first.clone());
        diagnostics.error(
            DiagnosticCode::InvalidOperation,
            statements_range(&first, &last),
            format!("ABSTRACT method '{name}' cannot have statements"),
        );
    }
}

/// The range from statement `first` to statement `last`, without the whitespace and comments that
/// the parser keeps at the end of a statement.
fn statements_range(first: &SyntaxNode, last: &SyntaxNode) -> TextRange {
    let end = last
        .descendants_with_tokens()
        .filter_map(|element| element.into_token())
        .filter(|token| !token.kind().is_trivia())
        .last()
        .map_or(last.text_range().end(), |token| token.text_range().end());
    TextRange::new(first.text_range().start(), end)
}
