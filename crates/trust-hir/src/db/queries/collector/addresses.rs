//! Which declarations take an address (IEC 61131-3 §6.5.5.3, §6.5.5.4, §6.4.4.8; specification 03 §5,
//! "Symbolic Mapping with AT" and "Incomplete Address Specification"): one that names a variable that is
//! declared elsewhere, or has its value from a call, takes none.

use super::*;

impl SymbolCollector<'_> {
    /// Reports the variables `unmapped`, which lie at an incomplete address that no `VAR_CONFIG` entry of
    /// the project completes.
    pub(super) fn report_unmapped_addresses(&mut self, unmapped: &[SymbolId]) {
        for symbol in unmapped.iter().filter_map(|id| self.table.get(*id)) {
            let address = symbol.direct_address.as_deref().unwrap_or("%*");
            self.diagnostics.error(
                DiagnosticCode::InvalidOperation,
                symbol.range,
                format!("direct address '{address}' requires VAR_CONFIG mapping"),
            );
        }
    }

    /// Reports each variable of this file that is declared `AT` an address in a section that takes
    /// none, or at an incomplete one where no `VAR_CONFIG` entry can name it, and each variable of a
    /// structure with a component at an incomplete address in a section that such a structure is kept out of.
    pub(super) fn check_address_sections(&mut self) {
        for symbol in self.table.iter() {
            if symbol.origin.is_some() {
                continue;
            }
            let Some(section) = symbol.declared_qualifier else {
                continue;
            };
            let called = symbol
                .parent
                .and_then(|parent| self.table.get(parent))
                .is_some_and(|parent| {
                    matches!(
                        parent.kind,
                        SymbolKind::Function { .. } | SymbolKind::Method { .. }
                    )
                });
            let address = symbol.direct_address.as_deref();
            let incomplete = address.is_some_and(direct_address_has_wildcard);
            let refused = match section {
                _ if address.is_none() => None,
                VarQualifier::External => Some(
                    "a VAR_EXTERNAL variable takes no address: it is the global of its name, whose \
                     declaration gives the address",
                ),
                VarQualifier::Input | VarQualifier::InOut if incomplete => {
                    Some("incomplete direct address not allowed in VAR_INPUT or VAR_IN_OUT")
                }
                VarQualifier::InOut => Some(
                    "a VAR_IN_OUT variable takes no address: it is the variable that the call gives",
                ),
                VarQualifier::Input | VarQualifier::Output if called => Some(
                    "an input or an output of a function or a method takes no address: its value \
                     belongs to the call; declare the variable in VAR",
                ),
                VarQualifier::Temp if incomplete => Some(INCOMPLETE_IN_A_CALL),
                _ if called && incomplete => Some(INCOMPLETE_IN_A_CALL),
                _ => None,
            };
            if let Some(message) = refused {
                self.diagnostics
                    .error(DiagnosticCode::InvalidOperation, symbol.range, message);
            }
            if matches!(
                section,
                VarQualifier::Input | VarQualifier::InOut | VarQualifier::Temp
            ) && has_incomplete_component(&self.table, symbol.type_id, &mut FxHashSet::default())
            {
                self.diagnostics.error(
                    DiagnosticCode::InvalidOperation,
                    symbol.range,
                    "a structure with a component at an incomplete address is not allowed in \
                     VAR_INPUT, VAR_IN_OUT or VAR_TEMP",
                );
            }
        }
    }
}

/// Why a variable of a call takes no incomplete address.
const INCOMPLETE_IN_A_CALL: &str = "an incomplete direct address is for a variable of a program, a \
                                    function block or a class: no VAR_CONFIG entry can name this one";

/// Whether a value of type `type_id` holds a component that its structure declares at an incomplete
/// address (`AT %I*`); `seen` are the types asked before, since a refused type may hold itself.
fn has_incomplete_component(
    table: &SymbolTable,
    type_id: TypeId,
    seen: &mut FxHashSet<TypeId>,
) -> bool {
    let resolved = table.resolve_alias_type(type_id);
    if !seen.insert(resolved) {
        return false;
    }
    let mut component = |address: Option<&SmolStr>, ty: TypeId| {
        address.is_some_and(|address| direct_address_has_wildcard(address))
            || has_incomplete_component(table, ty, seen)
    };
    match table.type_by_id(resolved) {
        Some(Type::Struct { fields, .. }) => fields
            .iter()
            .any(|field| component(field.address.as_ref(), field.type_id)),
        Some(Type::Union { variants, .. }) => variants
            .iter()
            .any(|variant| component(variant.address.as_ref(), variant.type_id)),
        Some(Type::Array { element, .. }) => component(None, *element),
        _ => false,
    }
}
