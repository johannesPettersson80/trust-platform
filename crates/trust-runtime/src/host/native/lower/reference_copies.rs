//! `:=` into a `REFERENCE TO` under the CODESYS profile (specification 06 §2, rule 5;
//! docs/IEC_DEVIATIONS.md DEV-031). CODESYS copies a value whenever references are assigned with
//! `:=`: `Ref1 := Ref2` writes the value `Ref2` names into the variable `Ref1` names, as `Ref1^ :=
//! Ref2^` does, and an instance assigned to a reference to a function block is copied into the
//! instance the reference names. The copy is taken from the variable a reference names, from the
//! instance `THIS` or `SUPER` is, and from the instance a call's result of a block's type names;
//! any other value is stored into the variable as `store` stores it. A reference to an array of
//! variable length keeps the rule of a `REF_TO`. Only the assignment statement copies so: `REF=`
//! and an argument for a `REFERENCE TO` input (`reference_inputs`) bind the reference.

use trust_hir::{ReferenceSpelling, Type};
use trust_syntax::syntax::{SyntaxKind, SyntaxNode};

use super::{unparenthesized, Lowerer, Place};
use crate::native::types::{Kind, Ty};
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
            && !matches!(self.info(referenced).kind, Kind::Open { .. })
            && !self.is_null(value)
            && self.is_codesys_reference_to_target(target)
        {
            let reference = self.load(place);
            let variable = self.dereference(&reference, referenced);
            return match self.copied_place(value, referenced)? {
                Some(source) => self.copy_place(&variable, &source, value),
                None => {
                    let class = self.address_width_of(target);
                    self.store_narrowed(&variable, value, class)
                }
            };
        }
        let class = self.address_width_of(target);
        self.store_narrowed(place, value, class)
    }

    /// Whether the assignment target `target` is a `REFERENCE TO`, its aliases followed, under the
    /// CODESYS profile. trust-hir numbers the types of each file on its own, so the type it gave
    /// `target` is read in the file's symbols, not in the project's registry.
    fn is_codesys_reference_to_target(&self, target: &SyntaxNode) -> bool {
        if !self.model.language.is_codesys() {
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

    /// The variable that `value`, assigned to a `REFERENCE TO` of `referenced`, is copied from
    /// when it is no value of its own: the variable a reference names (`ra := rb` is `ra^ :=
    /// rb^`), the instance `THIS` or `SUPER` is, and the instance a call's result of a block's type
    /// names (specification 44 §6.4). `None` for any other value.
    fn copied_place(
        &mut self,
        value: &SyntaxNode,
        referenced: Ty,
    ) -> Result<Option<Place>, NativeError> {
        let value = unparenthesized(value);
        if self.info(referenced).kind.is_instance() {
            if let Some(place) = self.object_place(&value) {
                return place.map(Some);
            }
            if value.kind() == SyntaxKind::CallExpr
                && self
                    .type_of(&value)
                    .is_ok_and(|ty| self.info(ty).kind.is_instance())
            {
                return self.result_instance(&value).map(Some);
            }
        }
        let Ok(ty) = self.type_of(&value) else {
            return Ok(None);
        };
        let Kind::Ref {
            target: named,
            pointer: false,
        } = self.info(ty).kind
        else {
            return Ok(None);
        };
        let reference = self.reference_to(&value, None)?;
        Ok(Some(self.dereference(&reference, named)))
    }

    /// Copies the variable `source` into `destination`, which trust-hir checked are of one type,
    /// or two texts of one kind (specification 06 §2, rule 5): a text cut to the destination's
    /// length, and any other value whole, an instance cell by cell (specification 44 §6.2).
    pub(super) fn copy_place(
        &mut self,
        destination: &Place,
        source: &Place,
        value: &SyntaxNode,
    ) -> Result<(), NativeError> {
        let text = match (&self.info(destination.ty).kind, &self.info(source.ty).kind) {
            (Kind::Str(_), Kind::Str(_)) => Some("assign"),
            (Kind::WStr(_), Kind::WStr(_)) => Some("assign_wide"),
            _ => None,
        };
        if let Some(assign) = text {
            self.line(&format!(
                "lib::{assign}(({}).view(), ({}).view());",
                destination.reference(),
                source.reference()
            ));
            return Ok(());
        }
        // A structure or an array in an overlap's backing takes a value of its own type (`overlap`).
        if destination.is_overlap_region()
            && self
                .model
                .types
                .natural(destination.ty)
                .unwrap_or(destination.ty)
                == source.ty
        {
            self.copy_into_region(destination, source);
            return Ok(());
        }
        if destination.ty != source.ty {
            return Err(self.unsupported(value, "a copy between variables of two types"));
        }
        if super::is_scalar(&self.info(destination.ty).kind) {
            let scalar = self.load(source);
            self.store_scalar(destination, &scalar);
            return Ok(());
        }
        let copy = self.whole_copy(
            destination.ty,
            &destination.reference(),
            &source.reference(),
        );
        self.line(&copy);
        self.after_write(destination);
        Ok(())
    }
}
