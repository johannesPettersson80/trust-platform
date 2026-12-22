//! The simulated plants of the projects on the canvas (specification 47 §5): what each project's
//! `simulation.toml` holds, joined with what the runtime that runs the project says of them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::Value;
use trust_runtime::config::fleet_manifest::runtime_project_path;

use super::{Reach, TargetReport};
use crate::plants::{self, ProjectPlants};
use crate::targets::{Target, TargetOrigin};

/// The plants of the projects on the canvas.
#[derive(Debug, Clone, Default)]
pub struct Plants {
    /// By the project's folder, or why its file cannot be read: what a runtime that does not run shows.
    pub saved: BTreeMap<PathBuf, Result<ProjectPlants, String>>,
    /// By the control endpoint of the runtime that runs them.
    pub live: BTreeMap<String, ProjectPlants>,
}

/// The project folder that `target` runs, when it is on this computer: the open project for the
/// Simulator and for the run target, its own for a managed runtime.
pub(super) fn folder_of(target: &Target, chosen: Option<&Path>) -> Option<PathBuf> {
    match target.origin {
        TargetOrigin::Project | TargetOrigin::Simulator | TargetOrigin::Own => {
            chosen.map(Path::to_owned)
        }
        TargetOrigin::Managed => target
            .managed
            .as_ref()
            .map(|managed| runtime_project_path(&managed.fleet_root, &managed.runtime.path)),
        TargetOrigin::Configured => None,
    }
}

/// The project whose plants `target` is asked about, when it has any.
pub(super) fn asked(
    target: &Target,
    chosen: Option<&Path>,
    saved: &BTreeMap<PathBuf, Result<ProjectPlants, String>>,
) -> Option<String> {
    let plants = saved.get(&folder_of(target, chosen)?)?.as_ref().ok()?;
    (!plants.plants.is_empty()).then(|| plants.project_id.clone())
}

/// `saved` with what each runtime of `targets` that answers says of the plants that it runs.
pub(super) fn joined(
    saved: BTreeMap<PathBuf, Result<ProjectPlants, String>>,
    targets: &[TargetReport],
    chosen: Option<&Path>,
) -> Plants {
    let live = targets
        .iter()
        .filter(|report| report.reach.answered() && report.target.plants.is_some())
        .filter_map(|report| {
            let folder = folder_of(&report.target, chosen)?;
            let said = report.live.plants.as_ref().unwrap_or(&Value::Null);
            // A run target on another computer runs a copy of the project, which it knows by
            // another name: what it says is of no plant here.
            if said.is_null() && matches!(report.reach, Reach::Probe(_)) {
                return None;
            }
            let plants = plants::read(&folder, said).ok()?;
            Some((report.target.endpoint.trim().to_owned(), plants))
        })
        .collect();
    Plants { saved, live }
}
