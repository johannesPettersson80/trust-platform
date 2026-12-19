//! `:=` into a reference under the CODESYS profile (specification 06 §2, rule 5;
//! docs/IEC_DEVIATIONS.md DEV-031). CODESYS copies a value whenever references are assigned with
//! `:=`, "no matter whether the reference is on the left, on the right, or on both sides": `Ref1 :=
//! Ref2` is `Ref1^ := Ref2^`, and `REF=` binds. truST copies so into a `REFERENCE TO`, the spelling
//! CODESYS's help gives, and checks, as CODESYS does, "whether their base types match". A `REF_TO`
//! keeps the IEC meaning, where a reference or `NULL` rebinds it and an instance binds it, and takes
//! into the variable it names only a value of the type it references. A `REFERENCE TO` an array of
//! variable length, which names no array of a size to copy into, is assigned as a `REF_TO` is.

use super::*;
use crate::types::ArrayDimensionExt;

impl TypeChecker<'_> {
    /// Whether, under the CODESYS profile, assigning a value of `source` to a reference of type
    /// `target` writes the variable the reference names rather than the reference: for a reference
    /// that copies ([`Self::copies_into`]), any value but `NULL`; for any other reference, a value
    /// of the type it references (`is_referenced_value`).
    pub(super) fn writes_through_reference(&self, target: TypeId, source: TypeId) -> bool {
        let rules = self.symbols.dialect().rules();
        if !rules.references.reference_value_copies {
            return false;
        }
        if self.copies_into(target) {
            return !matches!(
                self.symbols.type_by_id(self.resolve_alias_type(source)),
                Some(Type::Null)
            );
        }
        self.is_referenced_value(target, source)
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
    /// between. Under the CODESYS profile a reference given to a reference that copies
    /// ([`Self::copies_into`]) is copied as `target^ := source^`, so the two are the types the
    /// references name, which must match as CODESYS checks "whether their base types match"
    /// ([`Self::same_base_type`]): `None` when they do not. Otherwise they are `target` and
    /// `source`.
    pub(super) fn copied_types(&self, target: TypeId, source: TypeId) -> Option<(TypeId, TypeId)> {
        let rules = self.symbols.dialect().rules();
        if !rules.references.reference_value_copies || !self.copies_into(target) {
            return Some((target, source));
        }
        let resolved = |type_id: TypeId| self.symbols.type_by_id(self.resolve_alias_type(type_id));
        match (resolved(target), resolved(source)) {
            (
                Some(Type::Reference { target: into, .. }),
                Some(Type::Reference { target: from, .. }),
            ) => self.same_base_type(*into, *from).then_some((*into, *from)),
            _ => Some((target, source)),
        }
    }

    /// Whether `:=` into a reference of type `target` copies whatever it is given but `NULL` under
    /// the CODESYS profile: a `REFERENCE TO` a type that is no array of variable length.
    fn copies_into(&self, target: TypeId) -> bool {
        matches!(
            self.symbols.type_by_id(self.resolve_alias_type(target)),
            Some(Type::Reference {
                target: referenced,
                spelling: ReferenceSpelling::ReferenceTo,
            }) if !self.is_open_array(*referenced)
        )
    }

    /// Whether the types `into` and `from` that two references name match as CODESYS checks it
    /// when references are assigned: one type, its aliases followed, or two `STRING`s or two
    /// `WSTRING`s, whose copy cuts the text to the length of the target's.
    fn same_base_type(&self, into: TypeId, from: TypeId) -> bool {
        let (into, from) = (self.resolve_alias_type(into), self.resolve_alias_type(from));
        into == from
            || matches!(
                (self.symbols.type_by_id(into), self.symbols.type_by_id(from)),
                (Some(Type::String { .. }), Some(Type::String { .. }))
                    | (Some(Type::WString { .. }), Some(Type::WString { .. }))
            )
    }

    /// Whether `type_id`, its aliases followed, is an array of variable length (`ARRAY[*]`,
    /// specification 03).
    fn is_open_array(&self, type_id: TypeId) -> bool {
        matches!(
            self.symbols.type_by_id(self.resolve_alias_type(type_id)),
            Some(Type::Array { dimensions, .. })
                if dimensions.iter().any(ArrayDimensionExt::is_wildcard)
        )
    }
}
