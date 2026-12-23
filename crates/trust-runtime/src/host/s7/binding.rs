//! Binds the points of an `s7.toml` connection to the program's globals when the program starts
//! (specification 51 §4 item 6), and to the changed program's when it changes online (specification
//! 11 §6.7.1): each point's `var` must be a global the program declares with the
//! point's type, and a global `<var>_quality` of type `Comm.S7Quality` takes the point's quality.

use trust_runtime_core::native::memory::TypeShape;

use super::bridge::Binding;
use super::config::{Access, S7Connection};
use super::values;
use crate::error::RuntimeError;
use crate::runtime::{BoundGlobal, NamedVariable, ProgramNames};

/// The name of the quality type, without its namespace, `Comm.S7Quality`.
const QUALITY_TYPE: &str = "S7Quality";

/// The bindings of `connection`'s points to `program`'s globals, in the points' order.
///
/// # Errors
///
/// A point whose global the program does not declare, or declares with another type, and a
/// `<var>_quality` global that is no `Comm.S7Quality`: each refuses the start or the change, naming
/// the point and the global (§4 item 6).
pub(crate) fn resolve(
    program: &ProgramNames<'_>,
    connection: &S7Connection,
) -> Result<Vec<Binding>, RuntimeError> {
    let mut bindings = Vec::with_capacity(connection.points.len());
    for (index, point) in connection.points.iter().enumerate() {
        let place = format!(
            "s7.toml: connection '{}': point '{}'",
            connection.name, point.var
        );
        let global = program.global(&point.var).ok_or_else(|| {
            refused(format!(
                "{place}: the program declares no global '{}'",
                point.var
            ))
        })?;
        if !values::matches_shape(point.ty, &global.shape) {
            return Err(refused(format!(
                "{place}: the global '{}' is {}, and the point's type is {}",
                global.name, global.type_name, point.ty
            )));
        }
        let filled = |global: &NamedVariable| {
            let taken = global.check_filled();
            taken.map_err(|why| refused(format!("{place}: {why}")))
        };
        if point.access == Access::Read {
            filled(&global)?;
        }
        let quality_name = format!("{}_quality", point.var);
        let quality = match program.global(&quality_name) {
            None => None,
            Some(quality) => match &quality.shape {
                TypeShape::Enumeration { name, .. } if is_quality_type(name) => {
                    filled(&quality)?;
                    Some((BoundGlobal(quality.name.clone()), name.clone()))
                }
                _ => {
                    return Err(refused(format!(
                        "{place}: the global '{quality_name}' must be of type Comm.S7Quality, not {}",
                        quality.type_name
                    )));
                }
            },
        };
        bindings.push(Binding {
            point: index,
            ty: point.ty,
            access: point.access,
            target: BoundGlobal(global.name),
            quality,
        });
    }
    Ok(bindings)
}

/// The refusal of a start or a change whose program the points do not fit.
fn refused(text: String) -> RuntimeError {
    RuntimeError::InvalidConfig(text.into())
}

/// Whether `name`, a declared type's name with or without its namespace, is `Comm.S7Quality`.
fn is_quality_type(name: &str) -> bool {
    name.rsplit('.')
        .next()
        .is_some_and(|last| last.eq_ignore_ascii_case(QUALITY_TYPE))
}
