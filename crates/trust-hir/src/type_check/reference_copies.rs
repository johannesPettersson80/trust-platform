//! `:=` into a reference under the CODESYS profile (specification 06 §2, rule 5;
//! docs/IEC_DEVIATIONS.md DEV-031). CODESYS copies a value whenever references are assigned with
//! `:=`, "no matter whether the reference is on the left, on the right, or on both sides": `Ref1 :=
//! Ref2` is `Ref1^ := Ref2^`, and `REF=` binds. truST copies so into a `REFERENCE TO`, the spelling
//! CODESYS's help gives. A `REF_TO` keeps the IEC meaning, where a reference or `NULL` rebinds it,
//! and takes into the variable it names only a value of the type it references.

use super::*;

impl TypeChecker<'_> {
    /// Whether, under the CODESYS profile, assigning a value of `source` to a reference of type
    /// `target` writes the variable the reference names rather than the reference: for a
    /// `REFERENCE TO`, any value but `NULL`; for a `REF_TO`, a value of the type it references
    /// (`is_referenced_value`).
    pub(super) fn writes_through_reference(&self, target: TypeId, source: TypeId) -> bool {
        if !self.symbols.dialect().is_codesys() {
            return false;
        }
        match self.symbols.type_by_id(self.resolve_alias_type(target)) {
            Some(Type::Reference {
                spelling: ReferenceSpelling::ReferenceTo,
                ..
            }) => !matches!(
                self.symbols.type_by_id(self.resolve_alias_type(source)),
                Some(Type::Null)
            ),
            _ => self.is_referenced_value(target, source),
        }
    }

    /// Whether a value of `source` given to a reference of type `target` is a value of the type
    /// the reference names: no reference, pointer, interface or `NULL`, given to a reference to a
    /// type that is no class or function block, whose instance the reference binds instead.
    pub(super) fn is_referenced_value(&self, target: TypeId, source: TypeId) -> bool {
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

    /// The two types that an assignment of a value of `source` to a target of `target` is checked
    /// between. Under the CODESYS profile a reference given to a `REFERENCE TO` whose reference
    /// type it may be assigned to is copied as `target^ := source^`, so the two are the types the
    /// references name; otherwise they are `target` and `source`, and two incompatible reference
    /// types stay an error, as CODESYS checks "whether their base types match".
    pub(super) fn copied_types(&self, target: TypeId, source: TypeId) -> (TypeId, TypeId) {
        let resolved = |type_id: TypeId| self.symbols.type_by_id(self.resolve_alias_type(type_id));
        match (resolved(target), resolved(source)) {
            (
                Some(Type::Reference {
                    target: into,
                    spelling: ReferenceSpelling::ReferenceTo,
                }),
                Some(Type::Reference { target: from, .. }),
            ) if self.symbols.dialect().is_codesys() && self.is_assignable(target, source) => {
                (*into, *from)
            }
            _ => (target, source),
        }
    }
}
