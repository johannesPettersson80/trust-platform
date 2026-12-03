//! The names along a base chain (specification 04, rule 6 of sections 3 and 5): a derived class or
//! function block may not declare a variable named like a variable of its base chain, nor a method
//! or property named like one, nor a variable named like a property of the chain (IEC 61131-3 Ed.3
//! §6.6.5.5.5 items 1 and 2, §6.6.7.2.8, §6.6.7.2.9 item 3). A `PRIVATE` member of the chain
//! leaves its name free, and under the CODESYS profile a base's `VAR_TEMP` variable does too
//! (`docs/IEC_DEVIATIONS.md` DEV-050).

use super::super::super::queries::*;
use super::super::super::*;
use super::resolve_extends_symbol;

/// The members of a base chain that reserve their names, by normalized name, the nearest
/// declaration of each name kept.
#[derive(Default)]
struct ReservedNames {
    variables: FxHashMap<SmolStr, SymbolId>,
    properties: FxHashMap<SmolStr, SymbolId>,
}

/// Reports each member of `derived_id`, a class or function block, whose name its base chain
/// reserves.
pub(super) fn check_inherited_names(
    symbols: &SymbolTable,
    derived_id: SymbolId,
    diagnostics: &mut DiagnosticBuilder,
) {
    let reserved = reserved_names(symbols, derived_id);
    if reserved.variables.is_empty() && reserved.properties.is_empty() {
        return;
    }
    let base_name = |found: Option<&SymbolId>| {
        found
            .and_then(|id| symbols.get(*id))
            .map(|base| base.name.clone())
    };
    for member in symbols.iter().filter(|sym| sym.parent == Some(derived_id)) {
        let key = normalize_member_name(member.name.as_str());
        let variable = base_name(reserved.variables.get(&key));
        let message = match member.kind {
            SymbolKind::Variable { .. } | SymbolKind::Constant | SymbolKind::Parameter { .. } => {
                if let Some(base) = variable {
                    format!(
                        "member '{}' conflicts with inherited variable '{base}'",
                        member.name
                    )
                } else if let Some(base) = base_name(reserved.properties.get(&key)) {
                    format!(
                        "member '{}' conflicts with inherited property '{base}'",
                        member.name
                    )
                } else {
                    continue;
                }
            }
            SymbolKind::Method { .. } => match variable {
                Some(base) => format!(
                    "method '{}' conflicts with inherited variable '{base}'",
                    member.name
                ),
                None => continue,
            },
            SymbolKind::Property { .. } => match variable {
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

/// The names that the base chain of `derived_id` reserves: every variable and property of each
/// class or block above it, whether `derived_id` inherits it or not, except a `PRIVATE` one and,
/// under the CODESYS profile, a `VAR_TEMP` variable. A chain that comes back to `derived_id`, an
/// inheritance cycle reported on its own, stops there, so a member never conflicts with itself.
fn reserved_names(symbols: &SymbolTable, derived_id: SymbolId) -> ReservedNames {
    let codesys = symbols.dialect().is_codesys();
    let mut reserved = ReservedNames::default();
    let mut visited = FxHashSet::default();
    visited.insert(derived_id);
    let mut current = resolve_extends_symbol(symbols, derived_id);
    while let Some(base_id) = current {
        if !visited.insert(base_id) {
            break;
        }
        for member in symbols.iter().filter(|sym| sym.parent == Some(base_id)) {
            if member.visibility == Visibility::Private {
                continue;
            }
            let names = match member.kind {
                SymbolKind::Variable {
                    qualifier: VarQualifier::Temp,
                } if codesys => continue,
                SymbolKind::Variable { .. }
                | SymbolKind::Constant
                | SymbolKind::Parameter { .. } => &mut reserved.variables,
                SymbolKind::Property { .. } => &mut reserved.properties,
                _ => continue,
            };
            names
                .entry(normalize_member_name(member.name.as_str()))
                .or_insert(member.id);
        }
        current = resolve_extends_symbol(symbols, base_id);
    }
    reserved
}
