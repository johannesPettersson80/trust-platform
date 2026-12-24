//! The chosen project's inputs that need no runtime (specification 25 §5.11): the project list,
//! the configured topology, the runtimes that its `fleet.toml` manages, and the catalog. The
//! project's files are read again only after one of them changed.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde_json::Value;
use trust_runtime::config::fleet_manifest::{
    load_manifest, runtime_project_path, FleetManifestRuntime, FLEET_MANIFEST_FILE,
};
use trust_runtime::config::workspace_projects::{find_runtime_projects, main_source};
use trust_runtime::config::RuntimeConfig;
use trust_runtime::control::{offline_comm_schema_json, offline_fleet_topology_json};
use trust_runtime::search::project_choices::{self, Computer, Elsewhere};

use crate::plants::{self, ProjectPlants};
use crate::request::GatherMode;

/// The project inputs of one gather.
#[derive(Debug, Clone)]
pub struct ProjectInputs {
    /// The truST projects of the workspace folders: each folder that holds a `runtime.toml`, and
    /// each of its direct subfolders that holds one. The folder of a runtime that the `fleet.toml`
    /// of one of them names is no project of its own: it is a runtime on that project's canvas.
    pub projects: Vec<PathBuf>,
    /// The chosen project, which is also the fleet root: the requested one when it is listed,
    /// otherwise the first.
    pub chosen: Option<PathBuf>,
    /// The chosen project's configured topology, as `trust-runtime comm topology` reads it.
    pub topology: Option<Result<Value, String>>,
    /// The runtimes that this computer manages: the entries of the chosen project's
    /// `fleet.toml`. A project without that file is a fleet of its own, with none.
    pub managed: Result<Vec<FleetManifestRuntime>, String>,
    /// The configured topology of each managed runtime's own project, by the runtime's name: what
    /// the canvas shows of it while it does not run. A project that cannot be read has none.
    pub managed_topologies: BTreeMap<String, Value>,
    /// The source that shows what each managed runtime runs, by the runtime's name.
    pub managed_sources: BTreeMap<String, PathBuf>,
    /// The computers that the user put on the canvas of the chosen project (specification 25 §5.2).
    pub computers: Result<Vec<Computer>, String>,
    /// The runtimes elsewhere that the chosen project is for (specification 25 §5.6).
    pub runtimes: Vec<Elsewhere>,
    /// The communication catalog that needs no runtime, as `trust-runtime comm schema` answers.
    pub catalog: Result<Value, String>,
}

/// What a session keeps of the project's files between gathers.
#[derive(Debug, Default)]
pub(super) struct ProjectCache {
    read: Option<ProjectRead>,
    managed: BTreeMap<PathBuf, TopologyRead>,
    plants: BTreeMap<PathBuf, PlantsRead>,
    catalog: Option<Result<Value, String>>,
}

/// The simulated plants of one folder, and the file that they were read from.
#[derive(Debug)]
struct PlantsRead {
    stamp: Stamp,
    plants: Option<Result<ProjectPlants, String>>,
}

impl PlantsRead {
    fn of(folder: &Path) -> Self {
        let stamp = Stamp::of(folder.join(plants::FILE));
        Self {
            plants: stamp.seen.map(|_| plants::read_stopped(folder)),
            stamp,
        }
    }
}

/// The configured topology of one folder, and the files that it was read from.
#[derive(Debug)]
struct TopologyRead {
    stamps: Vec<Stamp>,
    topology: Option<Value>,
}

impl TopologyRead {
    fn of(project: &Path) -> Self {
        Self {
            stamps: project_files(project).into_iter().map(Stamp::of).collect(),
            topology: offline_fleet_topology_json(project).ok(),
        }
    }
}

#[derive(Debug)]
struct ProjectRead {
    project: PathBuf,
    stamps: Vec<Stamp>,
    topology: Result<Value, String>,
    managed: Result<Vec<FleetManifestRuntime>, String>,
    computers: Result<Vec<Computer>, String>,
    runtimes: Vec<Elsewhere>,
}

/// A file's modification time and length when it was read; `None` when it was missing.
#[derive(Debug, PartialEq, Eq)]
struct Stamp {
    path: PathBuf,
    seen: Option<(SystemTime, u64)>,
}

impl Stamp {
    fn of(path: PathBuf) -> Self {
        let seen = fs::metadata(&path)
            .ok()
            .and_then(|metadata| Some((metadata.modified().ok()?, metadata.len())));
        Self { path, seen }
    }

    fn unchanged(&self) -> bool {
        Self::of(self.path.clone()) == *self
    }
}

impl ProjectCache {
    /// The project inputs for the workspace `folders` and the `requested` project. A `now`
    /// gather reads the project's files again; any other reads them again only after one of
    /// them changed.
    pub(super) fn read(
        &mut self,
        folders: &[PathBuf],
        requested: Option<&Path>,
        mode: GatherMode,
    ) -> ProjectInputs {
        let (projects, chosen) = select_project(folders, requested);
        let catalog = self
            .catalog
            .get_or_insert_with(|| offline_comm_schema_json(None))
            .clone();
        let (topology, managed, computers, runtimes) = match &chosen {
            Some(project) => {
                let read = self.current(project, mode);
                (
                    Some(read.topology.clone()),
                    read.managed.clone(),
                    read.computers.clone(),
                    read.runtimes.clone(),
                )
            }
            None => (None, Ok(Vec::new()), Ok(Vec::new()), Vec::new()),
        };
        let managed_topologies = chosen
            .as_deref()
            .map(|root| self.managed(root, managed.as_deref().unwrap_or_default(), mode))
            .unwrap_or_default();
        let managed_sources = chosen
            .iter()
            .flat_map(|root| {
                let source = |runtime: &FleetManifestRuntime| {
                    let project = runtime_project_path(root, &runtime.path);
                    Some((runtime.name.clone(), main_source(&project)?))
                };
                managed.iter().flatten().filter_map(source)
            })
            .collect();
        ProjectInputs {
            projects,
            chosen,
            topology,
            managed,
            managed_topologies,
            managed_sources,
            computers,
            runtimes,
            catalog,
        }
    }

    /// The simulated plants of each of `folders` that has a file of them, read again only after the
    /// file changed.
    pub(super) fn plants(
        &mut self,
        folders: BTreeSet<PathBuf>,
        mode: GatherMode,
    ) -> BTreeMap<PathBuf, Result<ProjectPlants, String>> {
        self.plants.retain(|folder, read| {
            mode != GatherMode::Now && folders.contains(folder) && read.stamp.unchanged()
        });
        folders
            .into_iter()
            .filter_map(|folder| {
                let read = self
                    .plants
                    .entry(folder.clone())
                    .or_insert_with(|| PlantsRead::of(&folder));
                Some((folder, read.plants.clone()?))
            })
            .collect()
    }

    /// The configured topology of each managed runtime whose project is not the fleet root itself,
    /// which the canvas shows already.
    fn managed(
        &mut self,
        root: &Path,
        runtimes: &[FleetManifestRuntime],
        mode: GatherMode,
    ) -> BTreeMap<String, Value> {
        let folders: Vec<(String, PathBuf)> = runtimes
            .iter()
            .map(|runtime| {
                (
                    runtime.name.clone(),
                    runtime_project_path(root, &runtime.path),
                )
            })
            .filter(|(_, folder)| folder.as_path() != root)
            .collect();
        self.managed.retain(|folder, read| {
            mode != GatherMode::Now
                && folders.iter().any(|(_, known)| known == folder)
                && read.stamps.iter().all(Stamp::unchanged)
        });
        folders
            .into_iter()
            .filter_map(|(name, folder)| {
                let read = self
                    .managed
                    .entry(folder.clone())
                    .or_insert_with(|| TopologyRead::of(&folder));
                Some((name, read.topology.clone()?))
            })
            .collect()
    }

    fn current(&mut self, project: &Path, mode: GatherMode) -> &ProjectRead {
        let keep = mode != GatherMode::Now
            && self.read.as_ref().is_some_and(|read| {
                read.project == project && read.stamps.iter().all(Stamp::unchanged)
            });
        if !keep {
            self.read = None;
        }
        self.read.get_or_insert_with(|| read_project(project))
    }
}

/// The projects of `folders`, in their order, each listed once.
/// Only a listed project can become the target of an edit.
fn select_project(
    folders: &[PathBuf],
    requested: Option<&Path>,
) -> (Vec<PathBuf>, Option<PathBuf>) {
    let projects = project_list(folders);
    let chosen = requested
        .and_then(|path| projects.iter().find(|project| *project == path))
        .or_else(|| projects.first())
        .cloned();
    (projects, chosen)
}

fn project_list(folders: &[PathBuf]) -> Vec<PathBuf> {
    let mut projects = Vec::new();
    for folder in folders {
        for project in find_runtime_projects(folder) {
            if !projects.contains(&project) {
                projects.push(project);
            }
        }
    }
    let managed: BTreeSet<_> = projects
        .iter()
        .filter_map(|project| {
            let manifest = load_manifest(&project.join(FLEET_MANIFEST_FILE)).ok()?;
            Some((project, manifest))
        })
        .flat_map(|(project, manifest)| {
            let of = |runtime: &FleetManifestRuntime| runtime_project_path(project, &runtime.path);
            manifest.runtime.iter().map(of).collect::<Vec<_>>()
        })
        .collect();
    projects.retain(|project| !managed.contains(project) || folders.contains(project));
    projects
}

fn read_project(project: &Path) -> ProjectRead {
    // The stamps are taken before the reads, so a change during a read is seen next time.
    let stamps = project_files(project).into_iter().map(Stamp::of).collect();
    ProjectRead {
        project: project.to_path_buf(),
        stamps,
        topology: offline_fleet_topology_json(project),
        managed: load_manifest(&project.join(FLEET_MANIFEST_FILE))
            .map(|manifest| manifest.runtime)
            .map_err(|error| format!("{error:#}")),
        computers: project_choices::computers(project),
        // A file that cannot be read is told of with the computers that it holds.
        runtimes: project_choices::runtimes(project).unwrap_or_default(),
    }
}

/// The files that the project inputs come from: `runtime.toml`, `io.toml`, `fleet.toml`, what it
/// remembers of its canvas, and the files of the clients that `runtime.toml` names.
fn project_files(project: &Path) -> Vec<PathBuf> {
    let runtime_toml = project.join("runtime.toml");
    let mut files = vec![
        project.join("io.toml"),
        project.join(FLEET_MANIFEST_FILE),
        project_choices::path(project),
    ];
    if let Ok(runtime) = RuntimeConfig::load(&runtime_toml) {
        files.extend([
            project.join(&runtime.ads.config_path),
            project.join(&runtime.opcua_client.config_path),
            project.join(&runtime.s7.config_path),
            project.join(&runtime.enip.config_path),
        ]);
    }
    files.push(runtime_toml);
    files
}

#[cfg(test)]
mod tests;
