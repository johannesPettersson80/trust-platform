//! A `REFERENCE TO` input under the CODESYS profile (docs/IEC_DEVIATIONS.md DEV-031). CODESYS
//! binds such an input to the variable its argument names: `fbDoIt(riInput := iValue)` is the
//! reference form of `fbDoIt_1(piInput := ADR(iValue))`, so the input takes `REF(iValue)`. A
//! reference, an interface, an instance or `NULL` given to it is stored as `store` stores it into a
//! reference, which a reference or `NULL` rebinds and an instance binds, and so is any argument for
//! a `REF_TO` input and any argument under the IEC rules. The copy of `:=` into a `REFERENCE TO`
//! (`reference_copies`) is the assignment statement's alone.

use trust_hir::{ReferenceSpelling, Type, TypeId};
use trust_syntax::syntax::SyntaxNode;

use super::{Lowerer, Place};
use crate::native::types::{Kind, Ty};
use crate::native::NativeError;

impl Lowerer<'_, '_> {
    /// The reference that a function's or a method's input of registry type `type_id`, a reference
    /// to `target`, takes from the argument `value`: the variable the value names, when the input
    /// binds one ([`Self::bound_variable`]), else the instance the value is, or the reference
    /// ([`Self::reference_or_instance`]), as an assignment takes them.
    pub(super) fn input_reference(
        &mut self,
        type_id: TypeId,
        value: &SyntaxNode,
        target: Ty,
    ) -> Result<String, NativeError> {
        match self.bound_variable(type_id, value, target)? {
            Some(reference) => Ok(reference),
            None => self.reference_or_instance(value, target),
        }
    }

    /// Gives the input `name` of an instance of type `instance`, `place` in the instance, the
    /// argument `value` ([`Self::set_input`]); the input is declared by the block or a block it
    /// extends.
    pub(super) fn block_input(
        &mut self,
        instance: Ty,
        place: &Place,
        name: &str,
        value: &SyntaxNode,
    ) -> Result<(), NativeError> {
        let types = &self.model.types;
        let type_id = types
            .owner_of(instance)
            .and_then(|owner| owner.declared_param(types, name))
            .map(|param| param.type_id);
        self.set_input(place, value, type_id)
    }

    /// Gives the input `name` of the program instance `instance`, `place` in the program's area,
    /// the argument `value` ([`Self::set_input`]).
    pub(super) fn program_input(
        &mut self,
        instance: usize,
        place: &Place,
        name: &str,
        value: &SyntaxNode,
    ) -> Result<(), NativeError> {
        let program = &self.model.program_types[self.model.instances[instance].program];
        let type_id = program
            .def
            .vars
            .iter()
            .find(|var| var.name.eq_ignore_ascii_case(name))
            .map(|var| var.type_id);
        self.set_input(place, value, type_id)
    }

    /// Gives the input `place`, of registry type `type_id`, the argument `value`: binds it to the
    /// variable the value names when the input binds one ([`Self::bound_variable`]), else stores the
    /// value as an assignment does.
    fn set_input(
        &mut self,
        place: &Place,
        value: &SyntaxNode,
        type_id: Option<TypeId>,
    ) -> Result<(), NativeError> {
        let target = match self.info(place.ty).kind {
            Kind::Ref { target, .. } => Some(target),
            _ => None,
        };
        if let (Some(type_id), Some(target)) = (type_id, target)
            && let Some(reference) = self.bound_variable(type_id, value, target)?
        {
            self.line(&format!("{}.set({reference});", place.expr));
            return Ok(());
        }
        let class = type_id.and_then(|type_id| self.address_width_of_registry(type_id));
        self.store_narrowed(place, value, class)
    }

    /// The reference that the argument `value` binds an input of registry type `type_id`, a
    /// reference to `target`, to: `REF(value)` under the CODESYS profile when the input is a
    /// `REFERENCE TO` and the value names a variable, which an assignment would write through the
    /// reference instead; `None` when the input takes the argument as an assignment takes it.
    fn bound_variable(
        &mut self,
        type_id: TypeId,
        value: &SyntaxNode,
        target: Ty,
    ) -> Result<Option<String>, NativeError> {
        if !self.is_codesys_reference_to(type_id) || !self.writes_through_reference(value, target) {
            return Ok(None);
        }
        self.refer(value, value, Some(target), "VARIABLE").map(Some)
    }

    /// Whether the registry type `type_id`, its aliases followed, is a `REFERENCE TO` under the
    /// CODESYS profile.
    pub(super) fn is_codesys_reference_to(&self, type_id: TypeId) -> bool {
        if !crate::harness::dialect_of(self.model.conversions).is_codesys() {
            return false;
        }
        let registry = self.model.types.registry();
        let mut current = type_id;
        for _ in 0..64 {
            match registry.get(current) {
                Some(Type::Alias { target, .. }) => current = *target,
                Some(Type::Reference { spelling, .. }) => {
                    return *spelling == ReferenceSpelling::ReferenceTo;
                }
                _ => return false,
            }
        }
        false
    }
}
