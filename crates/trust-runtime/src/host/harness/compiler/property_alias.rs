//! The properties that a name read and a write find as a variable (specification 44 §5.8;
//! specification 39 §7 item 2). A property whose GET only returns a variable of its block, one the
//! block declares or one it inherits, is an alias of that variable, written when its SET only
//! assigns the variable. The program's lowering keeps each block's aliases
//! ([`block_property_aliases`]), and the language server reads those of edited sources
//! ([`file_property_aliases`]), so that one rule decides both.

use smol_str::SmolStr;
use trust_hir::db::{FileId, SemanticDatabase};
use trust_hir::symbols::{ParamDirection, SymbolKind, VarQualifier};
use trust_syntax::syntax::{SyntaxKind, SyntaxNode};

use crate::program_model::PropertyAlias;

use super::super::util::node_text;
use super::qualified_pou_name;

/// The property aliases of each function block and class that the file `file` declares, with the
/// block's qualified name, as the program's lowering keeps them. A block without one is left out.
pub fn file_property_aliases(
    db: &dyn SemanticDatabase,
    file: FileId,
) -> Vec<(SmolStr, Vec<PropertyAlias>)> {
    trust_syntax::parser::parse(&db.source_text(file))
        .syntax()
        .descendants()
        .filter(|node| matches!(node.kind(), SyntaxKind::FunctionBlock | SyntaxKind::Class))
        .filter_map(|block| {
            let name = qualified_pou_name(&block).ok()?;
            let aliases = block_property_aliases(&block, &name, db, file);
            (!aliases.is_empty()).then_some((name, aliases))
        })
        .collect()
}

/// The aliases of the properties that the function block or class `block`, whose qualified name
/// is `name`, declares itself, in their order; the blocks it extends hold their own. `file` is the
/// file that declares `block`.
pub(crate) fn block_property_aliases(
    block: &SyntaxNode,
    name: &str,
    db: &dyn SemanticDatabase,
    file: FileId,
) -> Vec<PropertyAlias> {
    block
        .children()
        .filter(|child| child.kind() == SyntaxKind::Property)
        .filter_map(|property| property_alias(&property, name, db, file))
        .collect()
}

/// The alias of `property`, a property of the block `block`, when its GET only returns one of the
/// block's variables (`Prop := Var;`), writable when its SET only assigns that variable
/// (`Var := Prop;`); `None` for a property whose GET does anything else, which a name read does not
/// find.
fn property_alias(
    property: &SyntaxNode,
    block: &str,
    db: &dyn SemanticDatabase,
    file: FileId,
) -> Option<PropertyAlias> {
    let name: SmolStr = node_text(
        &property
            .children()
            .find(|child| child.kind() == SyntaxKind::Name)?,
    )
    .into();
    let (target, value) = only_assignment(property, SyntaxKind::PropertyGet)?;
    if !target.eq_ignore_ascii_case(&name) {
        return None;
    }
    let member = instance_variable(&value, block, db, file)?;
    let writable =
        only_assignment(property, SyntaxKind::PropertySet).is_some_and(|(target, value)| {
            target.eq_ignore_ascii_case(&member) && node_text(&value).eq_ignore_ascii_case(&name)
        });
    Some(PropertyAlias {
        name,
        member,
        writable,
        hidden: trust_hir::attributes::declares_attribute(property, "hide"),
    })
}

/// The one statement of the accessor `accessor` of `property` when it assigns a name to a name,
/// as the target's name and the value's node.
fn only_assignment(property: &SyntaxNode, accessor: SyntaxKind) -> Option<(String, SyntaxNode)> {
    let node = property.children().find(|child| child.kind() == accessor)?;
    let mut statements = node
        .descendants()
        .filter(|statement| statement.kind().is_statement_node());
    let assignment = statements.next()?;
    if statements.next().is_some() || assignment.kind() != SyntaxKind::AssignStmt {
        return None;
    }
    let sides: Vec<SyntaxNode> = assignment
        .children()
        .filter(|side| side.kind() == SyntaxKind::NameRef)
        .collect();
    match sides.as_slice() {
        [target, value] if assignment.children().count() == 2 => {
            Some((node_text(target), value.clone()))
        }
        _ => None,
    }
}

/// The variable that the name `value`, in a GET of the function block or class `block`, reads,
/// as trust-hir resolved the name (specification 44 §3), when it is a variable of an instance of
/// `block`: one that `block` declares, or one that a block it extends declares, through any number
/// of blocks (specification 44 §6.4), a `VAR_IN_OUT` excepted, which holds a reference. A base's
/// `PRIVATE` variable, which the GET cannot name (specification 09 §5.4), and a global are no
/// variable of the instance, so the property is no alias.
fn instance_variable(
    value: &SyntaxNode,
    block: &str,
    db: &dyn SemanticDatabase,
    file: FileId,
) -> Option<SmolStr> {
    let analysis = db.analyze(file);
    let symbols = analysis.symbols.as_ref();
    let range = value.text_range();
    let resolved = analysis
        .resolved_symbols
        .get(&(u32::from(range.start()), u32::from(range.end())))?;
    let variable = symbols.get(*resolved)?;
    // The variables of an instance: those of `VAR_INPUT`, `VAR_OUTPUT`, `VAR` and `VAR_STAT`,
    // constants among them.
    let in_the_instance =
        |qualifier: VarQualifier| matches!(qualifier, VarQualifier::Local | VarQualifier::Static);
    let of_an_instance = match &variable.kind {
        SymbolKind::Parameter { direction } => *direction != ParamDirection::InOut,
        SymbolKind::Variable { qualifier } => in_the_instance(*qualifier),
        SymbolKind::Constant => variable.declared_qualifier.is_some_and(in_the_instance),
        _ => false,
    };
    if !of_an_instance {
        return None;
    }
    let owner = variable.parent?;
    // `block` and the blocks it extends; trust-hir refuses a cycle, and `seen` stops one anyway.
    let mut seen = Vec::new();
    let mut pending = vec![symbols.resolve_global_or_qualified_name(block)?];
    while let Some(level) = pending.pop() {
        if level == owner {
            return Some(variable.name.clone());
        }
        if !seen.contains(&level) {
            seen.push(level);
            pending.extend(symbols.base_symbols(level));
        }
    }
    None
}

#[cfg(test)]
#[path = "property_alias_tests.rs"]
mod tests;
