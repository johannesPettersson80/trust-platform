//! One value as an online change carries it from the running program into the changed one
//! (specification 44 §12.2), for what holds a variable's value outside the program: an output that a
//! driver took last (specification 32 §5).

use alloc::vec::Vec;

use super::fit;
use super::shape::resolve;
use crate::error::RuntimeError;
use crate::native::image::Image;
use crate::native::values::{read_value, Types};
use crate::value::Value;

/// `value`, which a variable of the type `old` of the program `running` held, as a variable of the
/// type `new` of the program `changed` takes it in an online change; `None` when that type does not
/// hold it, and for a type that is not elementary.
///
/// # Errors
///
/// [`RuntimeError::InvalidBundle`] for a type table that does not read, and the error of a `value`
/// that is none of the type `old`.
pub fn kept_value(
    running: &Image<'_>,
    old: u32,
    changed: &Image<'_>,
    new: u32,
    value: &Value,
) -> Result<Option<Value>, RuntimeError> {
    let (running, changed) = (Types::of(running)?, Types::of(changed)?);
    let (old, new) = (resolve(&running, old)?, resolve(&changed, new)?);
    let (Some(from), Some(to)) = (
        fit::elementary(&running, &old)?,
        fit::elementary(&changed, &new)?,
    ) else {
        return Ok(None);
    };
    let Some(held) = fit::held(value, &from, old.index, &running)? else {
        return Ok(None);
    };
    let mut bytes = Vec::new();
    if !fit::fit(&held, &to, &changed, &mut bytes)? {
        return Ok(None);
    }
    read_value(&changed, bytes.as_slice(), 0, new.index).map(Some)
}
