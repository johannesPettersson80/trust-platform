//! Which declaration gives a property its `GET` or its `SET` (specification 04, "truST PROPERTY
//! access extension"). A block that declares a property again with one accessor keeps the other
//! from its base, as a call of a method that the block does not declare reaches the base's.

use rustc_hash::FxHashSet;
use text_size::TextRange;

use super::{ResolveChecker, SymbolId, SymbolKind, SymbolTable};
use crate::diagnostics::DiagnosticCode;

/// A property's accessor: `GET` serves a read, `SET` a write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PropertyAccessor {
    Get,
    Set,
}

impl PropertyAccessor {
    /// Whether the property declaration of `kind` declares this accessor.
    fn declared_by(self, kind: &SymbolKind) -> bool {
        match (self, kind) {
            (Self::Get, SymbolKind::Property { has_get, .. }) => *has_get,
            (Self::Set, SymbolKind::Property { has_set, .. }) => *has_set,
            _ => false,
        }
    }
}

/// The declaration whose `accessor` serves `property`: `property` itself when it declares the
/// accessor, else the nearest base block's declaration of the property's name and type that
/// declares it. `None` when no block declares it, or when a nearer base declares the name as
/// another kind of member or with another type, which hides the bases beyond it.
pub(super) fn property_accessor_declaration(
    symbols: &SymbolTable,
    property: SymbolId,
    accessor: PropertyAccessor,
) -> Option<SymbolId> {
    let declared = symbols.get(property)?;
    if !matches!(declared.kind, SymbolKind::Property { .. }) {
        return None;
    }
    if accessor.declared_by(&declared.kind) {
        return Some(property);
    }
    let property_type = symbols.resolve_alias_type(declared.type_id);
    let mut visited = FxHashSet::default();
    let mut pending: Vec<SymbolId> = symbols
        .base_symbols(declared.parent?)
        .into_iter()
        .rev()
        .collect();
    while let Some(block) = pending.pop() {
        if !visited.insert(block) {
            continue;
        }
        let member = symbols.iter().find(|member| {
            member.parent == Some(block) && member.name.eq_ignore_ascii_case(&declared.name)
        });
        if let Some(member) = member {
            if !matches!(member.kind, SymbolKind::Property { .. })
                || symbols.resolve_alias_type(member.type_id) != property_type
            {
                return None;
            }
            if accessor.declared_by(&member.kind) {
                return Some(member.id);
            }
        }
        pending.extend(symbols.base_symbols(block).into_iter().rev());
    }
    None
}

impl ResolveChecker<'_, '_> {
    /// Checks that a read (`Get`) or a write (`Set`) of `property` at `range` reaches an accessor
    /// ([`property_accessor_declaration`]). An inherited accessor must be accessible here, checked
    /// as its declaration is as a member. Reports what fails and returns whether the use is valid.
    pub(super) fn check_property_accessor(
        &mut self,
        property: SymbolId,
        accessor: PropertyAccessor,
        range: TextRange,
    ) -> bool {
        match property_accessor_declaration(self.checker.symbols, property, accessor) {
            Some(declaration) if declaration == property => true,
            Some(inherited) => self.check_member_access(inherited, range),
            None => {
                let name = self
                    .checker
                    .symbols
                    .get(property)
                    .map(|symbol| symbol.name.clone())
                    .unwrap_or_default();
                let (code, missing) = match accessor {
                    PropertyAccessor::Get => (DiagnosticCode::InvalidOperation, "getter"),
                    PropertyAccessor::Set => (DiagnosticCode::InvalidAssignmentTarget, "setter"),
                };
                self.checker.diagnostics.error(
                    code,
                    range,
                    format!("property '{name}' has no {missing}"),
                );
                false
            }
        }
    }
}
