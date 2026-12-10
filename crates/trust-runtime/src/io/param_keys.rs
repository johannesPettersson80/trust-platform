//! The refusal of a key that a driver's `io.params` does not take (specification 11 §6.5).

use smol_str::SmolStr;

use crate::error::RuntimeError;

/// Refuses the first key of `table` that is not one of `keys`, all the keys that `what` takes;
/// `path` is the table's place below `io.params`, such as `inputs[0].`, and empty at its root.
pub(super) fn only(
    table: &toml::Table,
    keys: &[&str],
    path: &str,
    what: &str,
) -> Result<(), RuntimeError> {
    let Some(key) = table.keys().find(|key| !keys.contains(&key.as_str())) else {
        return Ok(());
    };
    let listing = match keys.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => keys.concat(),
    };
    Err(RuntimeError::InvalidConfig(SmolStr::new(format!(
        "io.params.{path}{key}: unknown key; {what} takes {listing}"
    ))))
}
