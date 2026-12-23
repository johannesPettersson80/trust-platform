use super::super::ControlState;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Read;
#[derive(Clone, Debug, Deserialize, Serialize)]
pub(super) struct Source {
    pub path: String,
    pub text: String,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub(super) struct Snapshot {
    pub project_revision: String,
    pub project_identity: String,
    pub sources: Vec<Source>,
    pub simulation: String,
    /// The live runtime's bound inputs when the run was requested, written into the isolated
    /// runtime before its first scan. Kept out of `project_revision`, which names the project and
    /// must not change with the plant between review and start; `process_inputs_revision` is
    /// their own digest.
    #[serde(default)]
    pub process_inputs: Vec<super::process_inputs::ProcessInput>,
    #[serde(default)]
    pub process_inputs_revision: String,
    /// The language rules of the project's `vendor_profile` (`iec` or `codesys`), with which the
    /// worker compiles the sources, as every tool that executes the project's code does
    /// (specification 07 §2.10); empty, from an older caller or a fixture, selects the IEC rules.
    #[serde(default)]
    pub conversion_profile: String,
    /// The files of the project's Rust crate, with which the worker builds it (protocol annex
    /// E8.2); none for a project without a crate.
    #[serde(default)]
    pub crate_files: Vec<super::crate_files::CrateFile>,
    /// The project's relative path when its Cargo workspace lies above it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub project_in_workspace: String,
    /// The project's libraries with Rust code, whose crates the worker reads where they lie (protocol
    /// annex E8.2); none for a project without such a library.
    #[serde(default)]
    pub crates_in_place: Vec<super::crates_in_place::CrateInPlace>,
}
impl Snapshot {
    // The existing wire field stores the canonical profile name. Resolve it
    // directly so the worker checks and builds under the same language.
    pub(super) fn language_rules(&self) -> Result<trust_hir::Dialect, String> {
        if self.conversion_profile.is_empty() {
            return Ok(trust_hir::Dialect::Iec);
        }
        trust_hir::Dialect::from_profile_name(&self.conversion_profile)
            .ok_or_else(|| format!("unknown conversion rules '{}'", self.conversion_profile))
    }
}
/// The refusal for an isolated simulation that would run on a physical target's host (A2.6).
pub(super) const PHYSICAL_HOST_REFUSAL: &str =
    "Isolated simulations do not run on a physical target's host; use a local analysis runtime.";

/// Admits an isolated simulation only when the runtime itself reports simulation enabled
/// (`status.active`) and simulation-only I/O, however it was started (A2.4, A2.6). An absent
/// native host answer is not simulated.
pub(super) fn admit_simulated_host(
    native: Option<&crate::simulation::SimulationRuntimeSnapshot>,
) -> Result<(), String> {
    match native {
        Some(native) if native.status.active && native.simulation_only_io == Some(true) => Ok(()),
        _ => Err(PHYSICAL_HOST_REFUSAL.into()),
    }
}

pub(super) fn digest(value: impl std::fmt::Debug) -> String {
    format!(
        "sha256:{}",
        hex::encode(Sha256::digest(format!("{value:?}").as_bytes()))
    )
}
/// The project's revision (protocol annex E8.2): a hash of the canonical project path, the sources, the
/// crate's files, the libraries' crates and the simulation configuration, which the worker computes
/// again from the snapshot. A project without a crate, or without a library that has one, leaves that
/// part out, so that its revision is the one it had before the part existed.
pub(super) fn project_revision(
    identity: &str,
    member: &str,
    sources: &[Source],
    crate_files: &[super::crate_files::CrateFile],
    crates_in_place: &[super::crates_in_place::CrateInPlace],
    simulation: &str,
) -> String {
    if !member.is_empty() {
        return digest((
            identity,
            member,
            sources,
            crate_files,
            crates_in_place,
            simulation,
        ));
    }
    match (crate_files, crates_in_place) {
        ([], []) => digest((identity, sources, simulation)),
        (_, []) => digest((identity, sources, crate_files, simulation)),
        _ => digest((identity, sources, crate_files, crates_in_place, simulation)),
    }
}

pub(super) fn load(state: &ControlState) -> Result<Snapshot, String> {
    if !super::limits::available() {
        return Err(crate::memory_budget::NO_LIMIT.into());
    }
    let root = state
        .project_root
        .as_ref()
        .ok_or("active project path is unavailable")?;
    // The search's trials are isolated runs, so a held live program does not keep it: the snapshot
    // is read from the simulation itself (specification 13, "Pause").
    let native = state
        .resource
        .simulation_snapshot()
        .map_err(|_| "native simulation host status timed out")?;
    admit_simulated_host(native.as_ref())?;
    let files = state.sources.files();
    if files.is_empty()
        || files.len() > 64
        || files.iter().map(|file| file.text.len()).sum::<usize>() > 1_048_576
    {
        return Err("search requires 1 to 64 loaded source files totaling at most 1MiB".into());
    }
    let mut simulation = String::new();
    std::fs::File::open(root.join("simulation.toml"))
        .map_err(|e| format!("simulation.toml unavailable: {e}"))?
        .take(262_145)
        .read_to_string(&mut simulation)
        .map_err(|e| e.to_string())?;
    if simulation.len() > 262_144 {
        return Err("simulation configuration exceeds 256KiB".into());
    }
    let config = crate::simulation::SimulationConfig::from_toml_text(&simulation, "control search")
        .map_err(|e| e.to_string())?;
    if !config.enabled || config.plant_system.plants.is_empty() {
        return Err("search requires an enabled configured simulated plant".into());
    }
    let sources: Vec<_> = files
        .iter()
        .map(|file| Source {
            path: file.path.to_string_lossy().into_owned(),
            text: file.text.clone(),
        })
        .collect();
    let project_identity = root
        .canonicalize()
        .map_err(|e| e.to_string())?
        .to_string_lossy()
        .into_owned();
    let (project_in_workspace, crate_files) = super::crate_files::read(root)?;
    let crates_in_place = super::crates_in_place::read(root)?;
    if let Some(running) = state.program_image() {
        super::crates_in_place::check_complete(&running.image(), &crates_in_place)?;
    }
    let project_revision = project_revision(
        &project_identity,
        &project_in_workspace,
        &sources,
        &crate_files,
        &crates_in_place,
        &simulation,
    );
    // A project whose `vendor_profile` names no conversion rules is not run under other rules.
    let conversion_profile = crate::native::language_profile(root)
        .map_err(|error| error.to_string())?
        .name()
        .to_string();
    let process_inputs = super::process_inputs::capture(
        state
            .io_snapshot
            .lock()
            .map_err(|_| "runtime I/O snapshot unavailable")?
            .as_ref(),
    );
    let process_inputs_revision = digest(&process_inputs);
    Ok(Snapshot {
        project_revision,
        project_identity,
        sources,
        simulation,
        process_inputs,
        process_inputs_revision,
        conversion_profile,
        crate_files,
        project_in_workspace,
        crates_in_place,
    })
}
