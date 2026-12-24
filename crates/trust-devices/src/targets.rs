//! The runtimes that the panel asks: the runtime of the project's
//! control endpoint, the simulator of the debug session, the runtimes that this computer manages
//! for the chosen project, and the endpoints added in the settings. Each endpoint is one target,
//! so no runtime is asked twice in one gather.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use trust_runtime::config::fleet_manifest::FleetManifestRuntime;
use trust_runtime::control::endpoint::resolve_control_target;
use trust_runtime_client::TargetProbe;

use crate::address;
use crate::request::{HostFacts, RunMode, Token};

/// Where a target comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TargetOrigin {
    /// The runtime of `trust.runtime.controlEndpoint`, in online mode.
    Project,
    /// The simulator of the debug session.
    Simulator,
    /// A runtime that this computer manages, from the chosen project's `fleet.toml`
    /// (specification 25 §5.11).
    Managed,
    /// An endpoint of `trust.runtime.fleetEndpoints`.
    Configured,
    /// The runtime that runs the chosen project on this computer without VS Code, as one that a user
    /// started in a terminal. It is on the canvas while it answers.
    Own,
}

/// The chosen project's own runtime: where it listens, and its token, as `trust-runtime ctl endpoint`
/// reports them (specification 11 §6.8.0a).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnRuntime {
    /// Its control endpoint.
    pub endpoint: String,
    /// Its token, when it has one.
    pub token: Option<Token>,
}

impl OwnRuntime {
    /// Reads the files of `project`; nothing is asked. `None` while they name no endpoint.
    #[must_use]
    pub fn of(project: &Path) -> Option<Self> {
        let found = resolve_control_target(Some(project), None, None).ok()?;
        Some(Self {
            endpoint: found.endpoint_text,
            token: found.auth_token.map(Token::new),
        })
    }
}

/// What names a target from one gather to the next.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TargetKey {
    /// Where the target comes from.
    pub origin: TargetOrigin,
    /// Its control endpoint.
    pub endpoint: String,
    /// A managed runtime's name.
    pub managed: Option<String>,
}

/// A runtime that a gather asks.
#[derive(Debug, Clone)]
pub struct Target {
    /// Where the target comes from.
    pub origin: TargetOrigin,
    /// Its control endpoint, trimmed.
    pub endpoint: String,
    /// Whether the endpoint is in use; a disabled endpoint is never contacted.
    pub enabled: bool,
    /// The token sent with each request. A managed runtime's token is read from its
    /// `runtime.toml` when it is asked.
    pub token: Option<Token>,
    /// The name that the user gave the endpoint.
    pub label: Option<String>,
    /// For a managed runtime, its fleet root and its entry there.
    pub managed: Option<ManagedTarget>,
    /// Whether to read the runtime's recent events: only for the selected runtime (decision O27).
    pub events: bool,
    /// The project whose simulated plants it is asked about, when it runs one that has any.
    pub plants: Option<String>,
}

/// A managed runtime: its fleet root, which is the chosen project's folder, and its entry in that
/// folder's `fleet.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagedTarget {
    /// The fleet root.
    pub fleet_root: PathBuf,
    /// The runtime's entry in `fleet.toml`.
    pub runtime: FleetManifestRuntime,
}

impl Target {
    /// The target's key.
    #[must_use]
    pub fn key(&self) -> TargetKey {
        TargetKey {
            origin: self.origin,
            endpoint: self.endpoint.clone(),
            managed: self
                .managed
                .as_ref()
                .map(|managed| managed.runtime.name.clone()),
        }
    }

    fn at(origin: TargetOrigin, endpoint: &str, token: Option<Token>, host: &HostFacts) -> Self {
        Self {
            origin,
            endpoint: endpoint.to_string(),
            enabled: true,
            token,
            label: host.label(endpoint).map(str::to_string),
            managed: None,
            events: false,
            plants: None,
        }
    }
}

/// The targets of one gather, in this order:
///
/// 1. In online mode, the runtime of the project's control endpoint. A blank or disabled endpoint
///    stays a target and is never contacted.
/// 2. The simulator, while a debug session exists that runs this project, and the extension set the
///    simulator's endpoint.
/// 3. Each runtime of `managed`, the `fleet.toml` of the fleet root `fleet_root`.
/// 4. Each additional endpoint: trimmed, without blank and repeated ones, and without the
///    project's and the simulator's endpoints, in any mode, as before.
/// 5. The project's own runtime on this computer, `own`, when none of these is it.
///
/// A blank endpoint in online mode follows `own` (specification 25 §5.1), and the token of the
/// project's files serves wherever that runtime is asked and VS Code keeps none for it.
#[must_use]
pub fn panel_targets(
    host: &HostFacts,
    fleet_root: Option<&Path>,
    managed: &[FleetManifestRuntime],
    own: Option<&OwnRuntime>,
) -> Vec<Target> {
    let settings = &host.settings;
    let named = settings.control_endpoint.trim();
    let primary = match own {
        Some(own) if named.is_empty() && settings.mode == RunMode::Online => own.endpoint.trim(),
        _ => named,
    };
    let token = |endpoint: &str| {
        let files = own.filter(|own| own.endpoint.trim() == endpoint);
        host.token(endpoint)
            .or_else(|| files.and_then(|own| own.token.as_ref()))
            .cloned()
    };
    let mut targets = Vec::new();
    if settings.mode == RunMode::Online {
        let mut project = Target::at(TargetOrigin::Project, primary, token(primary), host);
        project.enabled = settings.use_control_endpoint;
        targets.push(project);
    }
    let simulator = host.simulator.as_ref().filter(|simulator| {
        host.debug_session.is_some()
            && !simulator.endpoint.trim().is_empty()
            && !host.simulates_another(fleet_root)
    });
    if let Some(simulator) = simulator {
        targets.push(Target::at(
            TargetOrigin::Simulator,
            simulator.endpoint.trim(),
            simulator.token.clone(),
            host,
        ));
    }
    if let Some(fleet_root) = fleet_root {
        for runtime in managed {
            let mut target = Target::at(
                TargetOrigin::Managed,
                runtime.control_endpoint.trim(),
                None,
                host,
            );
            target.managed = Some(ManagedTarget {
                fleet_root: fleet_root.to_path_buf(),
                runtime: runtime.clone(),
            });
            targets.push(target);
        }
    }
    let mut covered = BTreeSet::new();
    if settings.mode == RunMode::Online {
        covered.insert(primary);
    }
    if let Some(simulator) = simulator {
        covered.insert(simulator.endpoint.trim());
    }
    for endpoint in &settings.additional_endpoints {
        let endpoint = endpoint.trim();
        if !endpoint.is_empty() && covered.insert(endpoint) {
            targets.push(Target::at(
                TargetOrigin::Configured,
                endpoint,
                token(endpoint),
                host,
            ));
        }
    }
    if let Some(own) = own.filter(|own| address::on_this_computer(&own.endpoint)) {
        let endpoint = own.endpoint.trim();
        if !targets.iter().any(|target| target.endpoint == endpoint) {
            targets.push(Target::at(
                TargetOrigin::Own,
                endpoint,
                token(endpoint),
                host,
            ));
        }
    }
    targets
}

/// Which target serves the panel's live data: the runtime of the project's
/// control endpoint when it answers `status`, otherwise the simulator when it answers `status`
/// with its token. A simulator that refuses the token or does not answer is not adopted, so a
/// debug session alone never makes the panel reachable.
#[must_use]
pub fn live_primary(
    project: Option<&TargetProbe>,
    simulator: Option<&TargetProbe>,
) -> Option<TargetOrigin> {
    if matches!(project, Some(TargetProbe::Reachable(_))) {
        Some(TargetOrigin::Project)
    } else if matches!(simulator, Some(TargetProbe::Reachable(_))) {
        Some(TargetOrigin::Simulator)
    } else {
        None
    }
}

#[cfg(test)]
mod tests;
