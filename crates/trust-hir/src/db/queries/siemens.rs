//! Offline external-source checks. Neither the project database nor a
//! running program changes its language when checking Siemens sources.

use super::*;
use crate::diagnostics::syntax_diagnostics;
use trust_syntax::parser::parse_scl;

/// Check a group of Siemens FB, DB and OB sources together. The returned
/// diagnostics have the same file order and byte coordinates as the inputs.
/// Syntax errors stop semantic checking of the group.
#[must_use]
pub fn check_scl(sources: &[&str]) -> Vec<Vec<Diagnostic>> {
    let mut files = Vec::new();
    let mut starts = Vec::new();
    let mut results = Vec::new();
    let mut offset = TextSize::default();
    for source in sources {
        let parsed = parse_scl(source);
        results.push(syntax_diagnostics(source, parsed.errors()));
        let root = parsed.syntax();
        starts.push(offset);
        offset += root.text_range().len();
        files.push(rowan::NodeOrToken::Node(root.green().to_owned()));
    }
    if files.is_empty() || results.iter().any(|d| !d.is_empty()) {
        return results;
    }
    // A parent above the original file nodes shares one declaration scope.
    // No synthetic source text, stripped headers or rebased tokens are needed.
    let root = SyntaxNode::new_root(rowan::GreenNode::new(SyntaxKind::SourceFile.into(), files));
    let (mut symbols, mut diagnostics) = collector::SymbolCollector::scl().collect(&root);
    let mut builder = DiagnosticBuilder::new();
    check_local_names(&root, &symbols, &mut builder);
    super::diagnostics::type_check_file(&mut symbols, &root, &mut builder);
    diagnostics.extend(builder.finish());
    for mut item in diagnostics {
        let index = starts
            .partition_point(|start| *start <= item.range.start())
            .saturating_sub(1);
        item.range -= starts[index];
        // RelatedInfo has no file ID. Do not attribute another file's
        // source range to this document.
        item.related.retain_mut(|other| {
            if other.range.start() < starts[index]
                || other.range.end() > starts.get(index + 1).copied().unwrap_or(offset)
            {
                return false;
            }
            other.range -= starts[index];
            true
        });
        results[index].push(item);
    }
    results
}

fn check_local_names(root: &SyntaxNode, symbols: &SymbolTable, errors: &mut DiagnosticBuilder) {
    for block in root.descendants().filter(|n| {
        matches!(
            n.kind(),
            SyntaxKind::FunctionBlock | SyntaxKind::SclOrganizationBlock
        )
    }) {
        let Some(scope) = name_from_node(&block)
            .and_then(|(name, range)| symbols.lookup_by_name_range(&name, range))
            .and_then(|id| symbols.scope_for_owner(id))
        else {
            continue;
        };
        for reference in block
            .descendants()
            .filter(|n| n.kind() == SyntaxKind::NameRef)
        {
            let mut tokens = reference
                .children_with_tokens()
                .filter_map(|t| t.into_token())
                .filter(|t| !t.kind().is_trivia());
            let Some(first) = tokens.next() else { continue };
            if first.kind() == SyntaxKind::Hash {
                if let Some(name) = tokens.next()
                    && (name.text().starts_with('"')
                        || symbols.lookup_in_scope(scope, name.text()).is_none())
                {
                    errors.error(
                        DiagnosticCode::UndefinedVariable,
                        TextRange::new(first.text_range().start(), name.text_range().end()),
                        format!("unknown SCL local '#{}'", name.text()),
                    );
                }
            } else if symbols.lookup_in_scope(scope, first.text()).is_some() {
                errors.error(
                    DiagnosticCode::InvalidIdentifier,
                    first.text_range(),
                    format!("prefix SCL local '{}' with '#'", first.text()),
                );
            }
        }
    }
}
