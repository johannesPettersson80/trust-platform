//! Where an abstract class or function block would be instantiated. An abstract class "cannot be
//! instantiated" and "may be used as a type of an input or in-out parameter" (IEC 61131-3 Ed.3
//! §6.6.5.8.2), and specification 04 gives an abstract function block the same features, as
//! §6.6.7.5 leaves them to the implementer. A declaration instantiates the abstract type when its
//! type is the type itself, an array of it at any depth, also behind a reference or pointer to such
//! an array, or when it is a member of a structure or union and its type is one of these; so does a
//! function's or method's result, or a property's value, of such a type (specification 04, section
//! 5, rule 7). CODESYS refuses a `REFERENCE TO ARRAY [0..49] OF` an abstract block in the same way
//! (C0434). A reference or pointer to the abstract type itself instantiates nothing, and neither
//! does a `VAR_EXTERNAL`, which names a global checked at its own declaration.

use super::super::super::queries::*;
use super::super::super::*;
use super::super::context::find_symbol_by_name_range;
use rustc_hash::FxHashSet;

pub(in crate::db) fn check_abstract_instantiations(
    symbols: &SymbolTable,
    root: &SyntaxNode,
    diagnostics: &mut DiagnosticBuilder,
) {
    for pou in root.descendants().filter(|n| {
        matches!(
            n.kind(),
            SyntaxKind::Function | SyntaxKind::Method | SyntaxKind::Property
        )
    }) {
        check_result_type(symbols, &pou, diagnostics);
    }
    for var_decl in root
        .descendants()
        .filter(|n| n.kind() == SyntaxKind::VarDecl)
    {
        let in_type_body = var_decl.parent().is_some_and(|parent| {
            matches!(parent.kind(), SyntaxKind::StructDef | SyntaxKind::UnionDef)
        });
        let members = if in_type_body {
            member_types(symbols, &var_decl).unwrap_or_default()
        } else {
            Vec::new()
        };
        for name_node in var_decl.children().filter(|n| n.kind() == SyntaxKind::Name) {
            let Some((name, range)) = name_from_node(&name_node) else {
                continue;
            };
            let declared = if in_type_body {
                members
                    .iter()
                    .find(|(member, _)| member.eq_ignore_ascii_case(name.as_str()))
                    .map(|(_, type_id)| (*type_id, false))
            } else {
                find_symbol_by_name_range(symbols, name.as_str(), range)
                    .and_then(|id| symbols.get(id))
                    .and_then(|symbol| match symbol.kind {
                        // A VAR_EXTERNAL names a global, whose own declaration is checked.
                        SymbolKind::Variable {
                            qualifier: VarQualifier::External,
                            ..
                        } => None,
                        SymbolKind::Parameter {
                            direction: ParamDirection::In | ParamDirection::InOut,
                        } => Some((symbol.type_id, true)),
                        _ => Some((symbol.type_id, false)),
                    })
            };
            let Some((type_id, parameter)) = declared else {
                continue;
            };
            let Some(held) = held_abstract_type(symbols, type_id) else {
                continue;
            };
            // §6.6.5.8.2: the abstract type itself may type an input or in-out parameter.
            if held.direct && parameter {
                continue;
            }
            diagnostics.error(
                DiagnosticCode::InvalidOperation,
                range,
                format!(
                    "cannot instantiate ABSTRACT {} '{}' here",
                    held.what, held.name
                ),
            );
        }
    }
}

/// A function's or method's result, and a property's value, is a variable of the type its header
/// names, an interface's method's and property's included, as every implementation has one: a type
/// that holds an abstract class or function block is an error at that type.
fn check_result_type(symbols: &SymbolTable, pou: &SyntaxNode, diagnostics: &mut DiagnosticBuilder) {
    let Some(type_ref) = pou.children().find(|n| n.kind() == SyntaxKind::TypeRef) else {
        return;
    };
    let Some((name, range)) = pou
        .children()
        .find(|n| n.kind() == SyntaxKind::Name)
        .and_then(|name| name_from_node(&name))
    else {
        return;
    };
    let result = find_symbol_by_name_range(symbols, name.as_str(), range)
        .and_then(|id| symbols.get(id))
        .and_then(|symbol| match &symbol.kind {
            SymbolKind::Function { return_type, .. } => Some(*return_type),
            SymbolKind::Method { return_type, .. } => *return_type,
            SymbolKind::Property { prop_type, .. } => Some(*prop_type),
            _ => None,
        });
    let Some(held) = result.and_then(|type_id| held_abstract_type(symbols, type_id)) else {
        return;
    };
    diagnostics.error(
        DiagnosticCode::InvalidOperation,
        significant_range(&type_ref),
        format!(
            "cannot instantiate ABSTRACT {} '{}' here",
            held.what, held.name
        ),
    );
}

/// The range of `node` from its first token to its last that is not trivia.
fn significant_range(node: &SyntaxNode) -> TextRange {
    let mut tokens = node
        .descendants_with_tokens()
        .filter_map(|element| element.into_token())
        .filter(|token| !token.kind().is_trivia());
    let Some(first) = tokens.next() else {
        return node.text_range();
    };
    let end = tokens
        .last()
        .map_or(first.text_range().end(), |last| last.text_range().end());
    TextRange::new(first.text_range().start(), end)
}

/// An abstract class or function block whose instances a declaration holds.
struct HeldAbstract {
    name: SmolStr,
    what: &'static str,
    /// The declaration's type is the abstract type itself, not an array of it.
    direct: bool,
}

/// The abstract class or function block whose instances a declaration of `type_id` holds: the type
/// itself, or the element of an array of it, at any depth, also behind a reference or pointer to
/// the array. A reference or pointer to anything else, the abstract type included, holds none.
fn held_abstract_type(symbols: &SymbolTable, type_id: TypeId) -> Option<HeldAbstract> {
    let mut current = type_id;
    let mut direct = true;
    let mut seen = FxHashSet::default();
    while seen.insert(current) {
        match symbols.type_by_id(symbols.resolve_alias_type(current))? {
            Type::Class { name } => return abstract_type(symbols, name, "class", direct),
            Type::FunctionBlock { name } => {
                return abstract_type(symbols, name, "function block", direct);
            }
            Type::Array { element, .. } => {
                current = *element;
                direct = false;
            }
            Type::Reference { target, .. } | Type::Pointer { target }
                if matches!(
                    symbols.type_by_id(symbols.resolve_alias_type(*target)),
                    Some(Type::Array { .. })
                ) =>
            {
                current = *target;
            }
            _ => return None,
        }
    }
    None
}

fn abstract_type(
    symbols: &SymbolTable,
    name: &SmolStr,
    what: &'static str,
    direct: bool,
) -> Option<HeldAbstract> {
    let symbol = symbols
        .resolve_global_or_qualified_name(name.as_str())
        .and_then(|id| symbols.get(id))?;
    symbol.modifiers.is_abstract.then(|| HeldAbstract {
        name: symbol.name.clone(),
        what,
        direct,
    })
}

/// The members, by name and type, of the structure or union whose body holds `var_decl`. The type's
/// name is the `Name` before its body in the `TYPE` declaration, which may declare several types.
fn member_types(symbols: &SymbolTable, var_decl: &SyntaxNode) -> Option<Vec<(SmolStr, TypeId)>> {
    let body = var_decl.parent()?;
    let name_node = std::iter::successors(body.prev_sibling(), |node| node.prev_sibling())
        .find(|node| node.kind() == SyntaxKind::Name)?;
    let (type_name, name_range) = name_from_node(&name_node)?;
    let symbol = find_symbol_by_name_range(symbols, type_name.as_str(), name_range)
        .and_then(|id| symbols.get(id))?;
    match symbols.type_by_id(symbols.resolve_alias_type(symbol.type_id))? {
        Type::Struct { fields, .. } => Some(
            fields
                .iter()
                .map(|field| (field.name.clone(), field.type_id))
                .collect(),
        ),
        Type::Union { variants, .. } => Some(
            variants
                .iter()
                .map(|variant| (variant.name.clone(), variant.type_id))
                .collect(),
        ),
        _ => None,
    }
}
