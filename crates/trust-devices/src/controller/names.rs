//! The names of the controller bar's targets and of Devices & Connections' runtimes
//! (specification 25 §5.1). A runtime that the extension does not launch is named as Devices &
//! Connections names it. Names are unique in Devices & Connections, as TIA Portal and CODESYS keep
//! device names unique, and two targets of one name are each followed by where they run, so that
//! they can be told apart.

use crate::texts::graph as texts;
use crate::view::address;

/// The name that Devices & Connections gives the runtime at `endpoint`, among `names`, the runtimes
/// its open panels show by control endpoint (`DevicesEngine::runtime_names`).
#[must_use]
pub fn devices_name<'a>(names: &'a [(String, String)], endpoint: &str) -> Option<&'a str> {
    names
        .iter()
        .find(|(known, _)| known == endpoint.trim())
        .map(|(_, name)| name.trim())
        .filter(|name| !name.is_empty())
}

/// Where a runtime runs, after a name that another has too: the host and port of its TCP endpoint,
/// else `this computer`, for a runtime that this computer starts (no endpoint) or that a local
/// socket reaches. A socket path is never shown.
#[must_use]
pub fn place(endpoint: Option<&str>) -> String {
    endpoint
        .and_then(address::host_and_port)
        .unwrap_or_else(|| texts::PLACE_THIS_COMPUTER.to_owned())
}

/// The labels of `targets`, each a label and the endpoint of [`place`], with every label that
/// another target has too followed by where its target runs: `Line 3 (192.168.0.10:18080)`. Labels
/// are compared without regard to case.
#[must_use]
pub fn placed<'a>(targets: impl IntoIterator<Item = (&'a str, Option<&'a str>)>) -> Vec<String> {
    let targets: Vec<(&str, Option<&str>)> = targets.into_iter().collect();
    let lowered: Vec<String> = targets
        .iter()
        .map(|(label, _)| label.to_lowercase())
        .collect();
    targets
        .iter()
        .zip(&lowered)
        .map(|((label, endpoint), lower)| {
            if lowered.iter().filter(|other| *other == lower).count() < 2 {
                (*label).to_owned()
            } else {
                texts::placed_name(label, &place(*endpoint))
            }
        })
        .collect()
}

#[cfg(test)]
#[path = "names_tests.rs"]
mod tests;
