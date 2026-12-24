//! Which runtimes have the open project (specification 25 §5.6): a device that is added to one of them, and
//! every other change of it, goes into the files of this project (§5.9), whatever the run target is.
//!
//! The project remembers the runtimes elsewhere that it is for, with the program and the devices that each
//! got last. What such a runtime says now decides whether it still has them.

use std::collections::BTreeMap;

use trust_runtime::search::project_choices::Elsewhere;
use trust_runtime_client::VersionAdvice;

use crate::controller::Installed;
use crate::gather::{Gathered, TargetReport};
use crate::targets::TargetOrigin;
use crate::topology;
use crate::view::status::RuntimeStatus;

/// The first truST that goes by the resource of the program that it loaded, on a computer too. An older one
/// keeps the name that its process started with, which says nothing about its program.
const NAMES_ITS_PROGRAM: &str = "0.49.0";

/// The runtimes that have the open project although they are neither its Simulator nor a runtime with a
/// project of its own, by their control endpoints: the project's own runtime on this computer, which somebody
/// started without VS Code, and those elsewhere that the project is for, for as long as what they say does
/// not name another program. Each has the checksums of the devices that came with its last `Download`.
pub(crate) fn with_the_project(
    gathered: &Gathered,
    statuses: &BTreeMap<String, RuntimeStatus>,
) -> BTreeMap<String, Vec<String>> {
    let project = &gathered.project;
    let resource = project
        .topology
        .as_ref()
        .and_then(|report| topology::resource_of(report.as_ref().ok()?));
    let resource = resource.as_deref();
    let has_it = |report: &TargetReport| {
        let endpoint = report.target.endpoint.trim();
        let brought = match report.target.origin {
            TargetOrigin::Own => Vec::new(),
            TargetOrigin::Managed | TargetOrigin::Simulator => return None,
            origin @ (TargetOrigin::Project | TargetOrigin::Configured) => {
                let status = statuses.get(endpoint);
                let mut known = project.runtimes.iter();
                match known.find(|known| known.address.trim() == endpoint) {
                    Some(known) => still_has(known, resource, report, status)
                        .then(|| brought(known, status))?,
                    None if origin == TargetOrigin::Project => {
                        is_meant(resource, report, status).then(Vec::new)?
                    }
                    None => return None,
                }
            }
        };
        Some((endpoint.to_owned(), brought))
    };
    gathered.targets.iter().filter_map(has_it).collect()
}

/// The devices that the runtime with `status` got with its last `Download` from here. One that holds no
/// program has none of them, such as a chip that truST was installed on again since.
fn brought(known: &Elsewhere, status: Option<&RuntimeStatus>) -> Vec<String> {
    if status.is_some_and(|status| status.installed == Installed::Empty) {
        return Vec::new();
    }
    known.devices.clone()
}

/// Whether the run target of `report`, which the project does not remember, can only have the project as far
/// as anybody knows: it gives no picture of itself, and names no other program. `resource` and `status` are
/// those of [`still_has`].
fn is_meant(resource: Option<&str>, report: &TargetReport, status: Option<&RuntimeStatus>) -> bool {
    let named = status.and_then(|status| status.resource.as_deref());
    !matches!(report.live.topology, Some(Ok(_)))
        && named.is_none_or(|named| Some(named) == resource)
}

/// Whether the runtime of `report`, for which the project is, still has it. `resource` is what the project
/// calls its resource now, and `status` what the runtime answered, if it did.
fn still_has(
    known: &Elsewhere,
    resource: Option<&str>,
    report: &TargetReport,
    status: Option<&RuntimeStatus>,
) -> bool {
    let is_ours = |named: &str| named == known.resource || Some(named) == resource;
    let Some(status) = status else {
        // One that says nothing now has what it had when it last did.
        let last = report.live.topology.as_ref();
        let named = last.and_then(|picture| topology::resource_of(picture.as_ref().ok()?));
        return named.is_none_or(|named| is_ours(&named));
    };
    match &status.installed {
        // Its next program comes from here.
        Installed::Empty => true,
        Installed::Program { sha256, .. } if *sha256 == known.program => true,
        _ => {
            let keeps_its_name = status.version.as_deref().is_some_and(|version| {
                let advice = VersionAdvice::for_versions(NAMES_ITS_PROGRAM, version);
                matches!(advice, Some(VersionAdvice::UpdateRuntime { .. }))
            });
            let named = status.resource.as_deref();
            keeps_its_name || named.is_none_or(is_ours)
        }
    }
}
