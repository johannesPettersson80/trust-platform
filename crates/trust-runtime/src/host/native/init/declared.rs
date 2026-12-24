//! Which elementary values of the starting memory a declaration gives (specification 44 §5.6, bit 7
//! of a binding's flags): the variable's own initial value, the one that the instance which holds it
//! or a `VAR_CONFIG` entry gives it, or the one that its type declares. Where the addresses of two
//! variables overlap, such a value counts over the default of a variable that has none
//! (specification 11, "Directly represented variables at restart").

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use smol_str::SmolStr;
use trust_hir::types::{StructField, TypeRegistry};
use trust_hir::{Type, TypeId};

use super::super::model::Model;
use super::super::types::{Kind, Ty};
use super::super::NativeError;
use super::elements::{element_initializers, element_type, type_default};
use super::{configured_place, struct_fields, Area};
use crate::harness::AccessPart;
use crate::program_model::Expr;

/// Some bytes of an area.
type Place = (Area, Range<usize>);

/// The bytes that declarations give: those of the area that is being written, and those of the
/// areas written before.
#[derive(Clone, Default)]
pub(super) struct Declared {
    now: Rc<RefCell<Vec<Range<usize>>>>,
    written: Rc<RefCell<Vec<Place>>>,
}

impl Declared {
    /// Notes the elementary values that the value `name` of type `ty`, trust-hir's `type_id`, at
    /// `offset` takes from its initial value `initializer` or, without one, from its type's.
    ///
    /// # Errors
    ///
    /// Those of an array's initial value.
    pub(super) fn note(
        &self,
        model: &Model<'_>,
        offset: usize,
        (ty, type_id): (Ty, TypeId),
        initializer: Option<&Expr>,
        name: &str,
    ) -> Result<(), NativeError> {
        let builder = model.builder;
        let own = match initializer {
            Some(_) => None,
            None => type_default(builder, type_id),
        };
        let given = initializer.or(own.as_ref());
        let info = model.types.info(ty);
        match (&info.kind, given) {
            (Kind::Array { elem, .. }, None | Some(Expr::ArrayInitializer(_))) => {
                let size = model.types.info(*elem).size as usize;
                let count = (info.size as usize).checked_div(size).unwrap_or(0);
                let entries = match given {
                    Some(Expr::ArrayInitializer(entries)) => entries.as_slice(),
                    _ => &[],
                };
                let element = element_type(builder.registry(), type_id).unwrap_or(type_id);
                let given = element_initializers(entries, count, name)?;
                for (position, value) in given.iter().enumerate() {
                    let offset = offset + position * size;
                    self.note(model, offset, (*elem, element), value.as_ref(), name)?;
                }
            }
            (Kind::Struct { members }, None | Some(Expr::StructInitializer(_))) => {
                let given: &[(SmolStr, Expr)] = match given {
                    Some(Expr::StructInitializer(values)) => values,
                    _ => &[],
                };
                for field in components(builder.registry(), type_id) {
                    let named = |other: &SmolStr| other.eq_ignore_ascii_case(&field.name);
                    let Some(member) = members.iter().find(|member| named(&member.name)) else {
                        continue;
                    };
                    let value = given
                        .iter()
                        .find(|(member, _)| named(member))
                        .map(|(_, value)| value)
                        .or_else(|| {
                            let id = field.default_initializer?;
                            builder.initializer_catalog().initializer(id)
                        });
                    let offset = offset + member.offset as usize;
                    self.note(model, offset, (member.ty, field.type_id), value, name)?;
                }
            }
            (_, Some(_)) => {
                let end = offset + info.size as usize;
                self.now.borrow_mut().push(offset..end);
            }
            (_, None) => {}
        }
        Ok(())
    }

    /// Ends the writing of a variable of `area`.
    pub(super) fn end(&self, area: Area) {
        let noted = self.now.borrow_mut().split_off(0);
        self.written
            .borrow_mut()
            .extend(noted.into_iter().map(|range| (area, range)));
    }

    /// Gives each binding of `model` whether a declaration gives its elementary value.
    ///
    /// # Errors
    ///
    /// A binding of no variable.
    pub(super) fn mark(&self, model: &mut Model<'_>) -> Result<(), NativeError> {
        let written = self.written.borrow();
        let mut marks = Vec::with_capacity(model.bindings.len());
        for binding in &model.bindings {
            let path: Vec<AccessPart> = binding
                .part
                .symbol
                .iter()
                .map(|part| AccessPart::Name(part.clone()))
                .collect();
            let (area, offset, ..) = configured_place(model, &path)?;
            let place = offset + binding.leaf as usize;
            marks.push(
                written
                    .iter()
                    .any(|(other, range)| *other == area && range.contains(&place)),
            );
        }
        for (binding, initial) in model.bindings.iter_mut().zip(marks) {
            binding.initial = initial;
        }
        Ok(())
    }
}

/// The components of the structure or the union `type_id` of trust-hir's registry, through its
/// aliases.
fn components(registry: &TypeRegistry, type_id: TypeId) -> Vec<StructField> {
    match registry.get(type_id) {
        Some(Type::Alias { target, .. }) => components(registry, *target),
        Some(Type::Union { variants, .. }) => variants
            .iter()
            .map(|variant| StructField {
                name: variant.name.clone(),
                type_id: variant.type_id,
                address: variant.address.clone(),
                default_initializer: variant.default_initializer,
            })
            .collect(),
        _ => struct_fields(registry, type_id).unwrap_or_default(),
    }
}
