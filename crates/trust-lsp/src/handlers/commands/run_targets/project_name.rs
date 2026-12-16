//! The name of the workspace project's own runtime (specification 25 §5.1). A project can have
//! several runtimes, so every runtime is listed by its own name, never by its relation to the
//! project: the name Devices & Connections gives it, else the resource name of the project's
//! `runtime.toml`, else the project folder's name. `Simulator` is the built-in target's name, so a
//! resource of that name is named by its folder instead.

use std::path::Path;

use super::non_blank;
use crate::state::runtime_project_folder;
use trust_devices::controller::names;

/// The name of the runtime of the project in `folder`, whose control endpoint is `endpoint`:
/// the name `shown` (Devices & Connections' names by control endpoint) gives that endpoint, else
/// [`configured_name`].
pub(super) fn project_name(
    shown: &[(String, String)],
    endpoint: &str,
    folder: Option<&Path>,
) -> Option<String> {
    let endpoint = endpoint.trim();
    let named = (!endpoint.is_empty())
        .then(|| names::devices_name(shown, endpoint))
        .flatten()
        .filter(|name| usable(name))
        .map(str::to_owned);
    named.or_else(|| configured_name(folder?))
}

/// The name that the project in `folder` gives its runtime: the `[resource] name` of the
/// `runtime.toml` of its runtime project (the folder or its `bundle` folder), unless it is blank
/// or `Simulator`, else the folder's own name.
pub(super) fn configured_name(folder: &Path) -> Option<String> {
    let resource = runtime_project_folder(folder)
        .and_then(|root| std::fs::read_to_string(root.join("runtime.toml")).ok())
        .and_then(|text| toml::from_str::<toml::Table>(&text).ok())
        .and_then(|config| {
            let name = config.get("resource")?.get("name")?.as_str()?;
            non_blank(Some(name)).filter(|name| usable(name))
        });
    resource.or_else(|| {
        let name = folder.file_name()?.to_str()?;
        non_blank(Some(name)).filter(|name| usable(name))
    })
}

/// Whether `name` can name a runtime other than the built-in Simulator.
fn usable(name: &str) -> bool {
    !name.trim().eq_ignore_ascii_case("Simulator")
}

#[cfg(test)]
#[path = "project_name_tests.rs"]
mod tests;
