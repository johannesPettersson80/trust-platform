//! A reference input under the CODESYS profile (docs/IEC_DEVIATIONS.md DEV-031). CODESYS's
//! `REFERENCE TO` input binds the caller's variable: `fbDoIt(riInput := iValue)` is the reference
//! form of `fbDoIt_1(piInput := ADR(iValue))`, so its argument must be a variable the input can
//! bind, as `REF=`'s source must be. A value assigned to a reference input in its POU writes the
//! variable the input names, not the input, which stays read-only (specification 02 §4.4).

use super::calls::ResolvedSymbol;
use super::*;

impl TypeChecker<'_> {
    /// Under the CODESYS profile, whether `resolved` is an input whose type is a reference, so that
    /// whether an assignment to it writes the input itself depends on the value's type.
    pub(super) fn is_codesys_reference_input(&self, resolved: Option<&ResolvedSymbol>) -> bool {
        if !self.symbols.dialect().is_codesys() {
            return false;
        }
        let Some(symbol) = resolved.and_then(|resolved| self.symbols.get(resolved.id)) else {
            return false;
        };
        matches!(
            symbol.kind,
            SymbolKind::Parameter {
                direction: ParamDirection::In
            }
        ) && matches!(
            self.symbols
                .type_by_id(self.resolve_alias_type(symbol.type_id)),
            Some(Type::Reference { .. })
        )
    }

    /// Whether, under the CODESYS profile, assigning a value of `source` to a reference of type
    /// `target` writes the variable the reference names rather than the reference (DEV-031): a
    /// value that is no reference, pointer, interface or `NULL`, given to a reference to a type
    /// that is no class or function block, whose instance the reference binds instead.
    pub(super) fn writes_through_reference(&self, target: TypeId, source: TypeId) -> bool {
        let Some(Type::Reference {
            target: referenced, ..
        }) = self.symbols.type_by_id(self.resolve_alias_type(target))
        else {
            return false;
        };
        let instance = matches!(
            self.symbols
                .type_by_id(self.resolve_alias_type(*referenced)),
            Some(Type::FunctionBlock { .. } | Type::Class { .. })
        );
        let rebinds = matches!(
            self.symbols.type_by_id(self.resolve_alias_type(source)),
            Some(
                Type::Reference { .. } | Type::Pointer { .. } | Type::Interface { .. } | Type::Null
            )
        );
        !instance && !rebinds
    }

    /// Refuses an argument of `source` for the input `name` of type `param` that the input would
    /// bind but cannot: under the CODESYS profile a `REFERENCE TO` input given a value binds the
    /// variable the value names, as `REF=` binds its source, so the value must be a variable, not
    /// a constant, of the type the input references. An error at `range`.
    pub(super) fn check_reference_input_argument(
        &mut self,
        name: &str,
        param: TypeId,
        value: &SyntaxNode,
        source: TypeId,
        range: TextRange,
    ) {
        if !self.symbols.dialect().is_codesys() {
            return;
        }
        let Some(Type::Reference {
            target: referenced,
            spelling: ReferenceSpelling::ReferenceTo,
        }) = self
            .symbols
            .type_by_id(self.resolve_alias_type(param))
            .cloned()
        else {
            return;
        };
        if source == TypeId::UNKNOWN || !self.writes_through_reference(param, source) {
            return;
        }
        if !self.is_valid_lvalue(value) {
            self.diagnostics.error(
                DiagnosticCode::InvalidArgumentType,
                range,
                format!("REFERENCE TO input '{name}' binds a variable: give it a variable or a reference"),
            );
            return;
        }
        let resolved = self.assignment_target_symbol(value);
        if resolved
            .as_ref()
            .is_some_and(|resolved| !resolved.accessible)
        {
            return;
        }
        if self.is_constant_target_with_resolved(value, resolved.as_ref()) {
            self.diagnostics.error(
                DiagnosticCode::ConstantModification,
                range,
                format!("cannot bind REFERENCE TO input '{name}' to a constant"),
            );
            return;
        }
        let binds = self.resolve_alias_type(source) == self.resolve_alias_type(referenced)
            || self.reference_types_compatible(referenced, source)
            || self.reference_target_binds_lvalue(referenced, source);
        if !binds {
            self.diagnostics.error(
                DiagnosticCode::TypeMismatch,
                range,
                format!(
                    "REFERENCE TO input '{name}' binds a variable of its type: REFERENCE TO '{}' vs '{}'",
                    self.type_name(referenced),
                    self.type_name(source)
                ),
            );
        }
    }
}
