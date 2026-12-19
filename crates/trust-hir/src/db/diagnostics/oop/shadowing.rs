//! The names along a base chain (specification 04, rule 6 of sections 3 and 5): a derived class or
//! function block may not declare a variable named like a variable or property of its base chain,
//! nor a method or property named like a variable of it (IEC 61131-3 Ed.3 §6.6.5.5.5 items 1 and 2,
//! §6.6.7.2.8, §6.6.7.2.9 item 3). A derived class's variable alone may take the name of a
//! `PRIVATE` member, and under the CODESYS profile a base's `VAR_TEMP` variable leaves its name free
//! (`docs/IEC_DEVIATIONS.md` DEV-063).

use super::super::super::queries::*;
use super::super::super::*;
use super::resolve_extends_symbol;

/// A name that the base chain holds: its nearest declaration, and whether that one is `PRIVATE`.
#[derive(Clone, Copy)]
struct Reserved {
    id: SymbolId,
    private: bool,
}

/// The variables and properties of a base chain, by normalized name.
#[derive(Default)]
struct ReservedNames {
    variables: FxHashMap<SmolStr, Reserved>,
    properties: FxHashMap<SmolStr, Reserved>,
}

/// Reports each member of `derived_id`, a class or function block, that takes a name its base chain
/// holds.
pub(super) fn check_inherited_names(
    symbols: &SymbolTable,
    derived_id: SymbolId,
    diagnostics: &mut DiagnosticBuilder,
) {
    let reserved = reserved_names(symbols, derived_id);
    if reserved.variables.is_empty() && reserved.properties.is_empty() {
        return;
    }
    // §6.6.5.5.5 item 1 frees a `PRIVATE` name for a derived class's variable; §6.6.7.2.9 item 3
    // names every variable of a function block's base chain.
    let class = symbols
        .get(derived_id)
        .is_some_and(|derived| matches!(derived.kind, SymbolKind::Class));
    let base_name = |found: Option<&Reserved>| {
        found
            .and_then(|reserved| symbols.get(reserved.id))
            .map(|base| base.name.clone())
    };
    let taken_by_variable =
        |found: Option<&Reserved>| base_name(found.filter(|reserved| !(class && reserved.private)));
    for member in symbols.iter().filter(|sym| sym.parent == Some(derived_id)) {
        let key = normalize_member_name(member.name.as_str());
        let variable = reserved.variables.get(&key);
        let message = match member.kind {
            SymbolKind::Variable { .. } | SymbolKind::Constant | SymbolKind::Parameter { .. } => {
                if let Some(base) = taken_by_variable(variable) {
                    format!(
                        "member '{}' conflicts with inherited variable '{base}'",
                        member.name
                    )
                } else if let Some(base) = taken_by_variable(reserved.properties.get(&key)) {
                    format!(
                        "member '{}' conflicts with inherited property '{base}'",
                        member.name
                    )
                } else {
                    continue;
                }
            }
            SymbolKind::Method { .. } => match base_name(variable) {
                Some(base) => format!(
                    "method '{}' conflicts with inherited variable '{base}'",
                    member.name
                ),
                None => continue,
            },
            SymbolKind::Property { .. } => match base_name(variable) {
                Some(base) => format!(
                    "property '{}' conflicts with inherited variable '{base}'",
                    member.name
                ),
                None => continue,
            },
            _ => continue,
        };
        diagnostics.error(DiagnosticCode::InvalidOperation, member.range, message);
    }
}

/// The names that the base chain of `derived_id` holds: every variable and property of each class
/// or block above it, whether `derived_id` inherits it or not, except, under the CODESYS profile, a
/// `VAR_TEMP` variable. A chain that comes back to `derived_id`, an inheritance cycle reported on its
/// own, stops there, so a member never conflicts with itself.
fn reserved_names(symbols: &SymbolTable, derived_id: SymbolId) -> ReservedNames {
    let rules = symbols.dialect().rules();
    let temps_may_shadow = rules.inheritance.inherited_temp_shadowing;
    let mut reserved = ReservedNames::default();
    let mut visited = FxHashSet::default();
    visited.insert(derived_id);
    let mut current = resolve_extends_symbol(symbols, derived_id);
    while let Some(base_id) = current {
        if !visited.insert(base_id) {
            break;
        }
        for member in symbols.iter().filter(|sym| sym.parent == Some(base_id)) {
            let names = match member.kind {
                SymbolKind::Variable {
                    qualifier: VarQualifier::Temp,
                } if temps_may_shadow => continue,
                SymbolKind::Variable { .. }
                | SymbolKind::Constant
                | SymbolKind::Parameter { .. } => &mut reserved.variables,
                SymbolKind::Property { .. } => &mut reserved.properties,
                _ => continue,
            };
            names
                .entry(normalize_member_name(member.name.as_str()))
                .or_insert(Reserved {
                    id: member.id,
                    private: member.visibility == Visibility::Private,
                });
        }
        current = resolve_extends_symbol(symbols, base_id);
    }
    reserved
}
