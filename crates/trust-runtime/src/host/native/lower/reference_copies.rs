//! `:=` into a `REFERENCE TO` under the CODESYS profile (specification 06 §2, rule 5;
//! docs/IEC_DEVIATIONS.md DEV-031). CODESYS copies a value whenever references are assigned with
//! `:=`: `Ref1 := Ref2` writes the value `Ref2` names into the variable `Ref1` names, as `Ref1^ :=
//! Ref2^` does, and an instance assigned to a reference to a function block is copied into the
//! instance the reference names. Only the assignment statement copies so: `REF=` and an argument
//! for a `REFERENCE TO` input (`reference_inputs`) bind the reference.

use trust_hir::{ReferenceSpelling, Type};
use trust_syntax::syntax::SyntaxNode;

use super::{expr, Lowerer, Place};
use crate::native::types::Kind;
use crate::native::NativeError;

impl Lowerer<'_, '_> {
    /// Assigns `value` to `target`, whose place is `place`: into the variable `target` names when
    /// it is a `REFERENCE TO` under the CODESYS profile and `value` is not `NULL`, as `target^ :=
    /// value` assigns it, and into `place` as `store` takes it otherwise.
    pub(super) fn assign(
        &mut self,
        target: &SyntaxNode,
        place: &Place,
        value: &SyntaxNode,
    ) -> Result<(), NativeError> {
        if let Kind::Ref {
            target: referenced, ..
        } = self.info(place.ty).kind
            && !expr::is_null(value)
            && self.is_codesys_reference_to_target(target)
        {
            let reference = self.load(place);
            let variable = self.dereference(&reference, referenced);
            return self.store(&variable, value);
        }
        self.store(place, value)
    }

    /// Whether the assignment target `target` is a `REFERENCE TO`, its aliases followed, under the
    /// CODESYS profile. trust-hir numbers the types of each file on its own, so the type it gave
    /// `target` is read in the file's symbols, not in the project's registry.
    fn is_codesys_reference_to_target(&self, target: &SyntaxNode) -> bool {
        if !crate::harness::dialect_of(self.model.conversions).is_codesys() {
            return false;
        }
        let Some(type_id) = self.src.type_of(target) else {
            return false;
        };
        let symbols = &self.src.analysis.symbols;
        matches!(
            symbols.type_by_id(symbols.resolve_alias_type(type_id)),
            Some(Type::Reference {
                spelling: ReferenceSpelling::ReferenceTo,
                ..
            })
        )
    }
}
