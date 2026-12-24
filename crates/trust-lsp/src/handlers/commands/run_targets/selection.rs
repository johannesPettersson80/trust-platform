//! The sidebar's run targets (specification 25 §5.1 and §6.1): the Simulator, then the runtimes
//! this computer manages, then the workspace project's own runtime while it runs outside VS Code,
//! then the runtimes added in `trust.runtime.fleetEndpoints`, then the runtime the extension is
//! online with when no entry names it. A target is named by its id: `simulator`, a managed
//! runtime's name, `project`, or a control endpoint. The extension launches and ends the processes
//! of the Simulator and of a managed runtime; any other runtime runs on its own, and the extension
//! connects to it.
//!
//! `selection` `{ snapshot, fleetEndpoints?, managed?, selectedId? }` answers `{ ok: true, options,
//! remotes, selected, selectionValid }`: each option's id, label (the runtime the extension is
//! connected to by the name the extension gave it), kind, the control endpoint that selecting it
//! points the runtime settings at and whether it is the project's own runtime; the
//! configured runtimes; the selected target (the Simulator when `selectedId` names none) with its
//! status, its status label and what the controller bar reads it from (`controller`: owner,
//! endpoint, process, and why a runtime known not to answer waits or why the Simulator's start
//! failed); and whether `selectedId` names an option. The project's control endpoint as
//! `selectedId` names the project's entry.
//!
//! `select` `{ snapshot, id, endpoint? }` answers what selecting target `id`, whose control
//! endpoint is `endpoint`, does (§5.1): `{ ok: true, changesTarget, settings, endpoint,
//! disconnectEndpoint }`. `changesTarget` says that it is another target than the one the runtime
//! settings are on, so a session ends first and a failure reported for the previous target is
//! forgotten. `disconnectEndpoint` is the previous runtime's control endpoint when the target
//! changes, so that its window connection ends too, and `null` when it stays or has none.
//! `settings` is `online` at `endpoint` (empty for the project's own runtime, so that each
//! connection asks for its endpoint again), `simulate`, or `keep`.
//!
//! `stop` `{ snapshot }` answers what Stop or Disconnect does while the extension holds no session
//! (§5.1): `{ ok: true, settings, message }`. A runtime the extension is connected to without a
//! session is left by turning the control endpoint off (`settings` `disableEndpoint`, `Runtime
//! endpoint disabled.`); with no runtime connected nothing changes (`keep`, `Runtime already
//! stopped.`).

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{json, Value};
use trust_devices::actions::managed_label;
use trust_devices::controller::names;
use trust_devices::topology::ManagedState;

use super::{decode, endpoint::remote_label, non_blank};

/// The id of the Simulator.
pub(super) const SIMULATOR: &str = "simulator";
/// The id of the workspace project's own runtime (specification 25 §5.1).
pub(super) const PROJECT: &str = "project";

/// The lifecycle snapshot of the extension: the runtime settings and the debug session.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Snapshot {
    #[serde(default)]
    pub(super) runtime_mode: String,
    #[serde(default)]
    pub(super) runtime_state: String,
    #[serde(default)]
    pub(super) endpoint: String,
    /// Whether Live Values probed the configured endpoint in this refresh; `endpoint_reachable` is
    /// a probe's answer only then.
    #[serde(default)]
    pub(super) endpoint_probed: bool,
    #[serde(default)]
    pub(super) endpoint_reachable: bool,
    #[serde(default)]
    pub(super) starting: bool,
    /// The launch owned by the Simulator. An empty id means there is no such launch.
    #[serde(default)]
    pub(super) simulator_session_id: Option<String>,
    /// The workspace project's own control endpoint, as `trust-runtime ctl --project <dir>
    /// endpoint --json` reports it (specification 11 §6.8.0a); empty when it reports none.
    #[serde(default)]
    pub(super) project_endpoint: String,
    /// Whether the project's own runtime answers at that endpoint.
    #[serde(default)]
    pub(super) project_reachable: bool,
    /// The name of the project's own runtime, as Live Values reported it (`project_name`).
    #[serde(default)]
    pub(super) project_label: Option<String>,
    /// The target name of the debug session, as the Simulator's launch or a Connect gave it.
    #[serde(default)]
    pub(super) target_label: Option<String>,
    /// The lifecycle's failure: for a runtime that answered Connect but keeps debugging disabled,
    /// its endpoint and the name that Connect was given.
    #[serde(default)]
    pub(super) failure: Option<Failure>,
}

/// The facts of a lifecycle failure that name a runtime.
#[derive(Debug, Clone, Default, Deserialize)]
pub(super) struct Failure {
    #[serde(default)]
    kind: String,
    #[serde(default)]
    endpoint: Option<String>,
    #[serde(default)]
    label: Option<String>,
    /// The failure's message, as the lifecycle shows it.
    #[serde(default)]
    message: Option<String>,
}

/// A managed runtime as the extension lists it.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Managed {
    pub(super) name: String,
    #[serde(default)]
    pub(super) control_endpoint: String,
    #[serde(default)]
    pub(super) state: Option<String>,
    /// The folder of its own project.
    #[serde(default)]
    pub(super) project_path: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Args {
    #[serde(default)]
    snapshot: Snapshot,
    #[serde(default)]
    fleet_endpoints: Vec<Option<String>>,
    #[serde(default)]
    managed: Vec<Managed>,
    #[serde(default)]
    selected_id: Option<String>,
    /// The names that the user gave runtimes in Devices & Connections, saved for this workspace
    /// by control endpoint (§5.1).
    #[serde(default)]
    endpoint_labels: BTreeMap<String, String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SelectArgs {
    #[serde(default)]
    snapshot: Snapshot,
    /// The selection and active debug session captured before the request.
    previous_id: Option<String>,
    previous_endpoint: Option<String>,
    session_id: Option<String>,
    #[serde(default)]
    id: String,
    #[serde(default)]
    endpoint: Option<String>,
}

#[derive(Deserialize)]
struct StopArgs {
    #[serde(default)]
    snapshot: Snapshot,
}

/// Who owns a target's process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Simulator,
    Local,
    Remote,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Simulator => "simulator",
            Self::Local => "local",
            Self::Remote => "remote",
        }
    }
}

/// One entry of the target list.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Target {
    id: String,
    label: String,
    kind: Kind,
    /// The control endpoint that selecting the target points the runtime settings at: none for the
    /// Simulator and for a managed runtime that does not run (specification 25 §5.1).
    run_endpoint: Option<String>,
    /// Whether this is the workspace project's own runtime, which selecting puts the runtime
    /// settings online with no endpoint of their own, so that each connection asks for it again.
    project: bool,
}

impl Target {
    /// Its label, and the endpoint whose place tells it apart from a target of the same label: the
    /// project's own runtime's is `project_endpoint`.
    fn labelled<'a>(&'a self, project_endpoint: &'a str) -> (&'a str, Option<&'a str>) {
        let remote = self.kind == Kind::Remote;
        let endpoint = if self.project {
            Some(project_endpoint.trim()).filter(|endpoint| !endpoint.is_empty())
        } else {
            self.run_endpoint.as_deref().filter(|_| remote)
        };
        (&self.label, endpoint)
    }
}

/// A target's status, its status label and, for a runtime known not to answer, why Connect waits
/// (specification 25 §5.1).
type Status = (&'static str, &'static str, Option<&'static str>);

/// Devices & Connections' names by control endpoint: the names that the user saved for this
/// workspace first, then those of the open panels for the other endpoints.
pub(super) fn with_saved_names(
    saved: &BTreeMap<String, String>,
    shown: &[(String, String)],
) -> Vec<(String, String)> {
    let mut names: Vec<(String, String)> = saved
        .iter()
        .filter(|(_, name)| !name.trim().is_empty())
        .map(|(endpoint, name)| (endpoint.trim().to_owned(), name.trim().to_owned()))
        .collect();
    let others: Vec<(String, String)> = shown
        .iter()
        .filter(|(endpoint, _)| !names.iter().any(|(saved, _)| saved == endpoint))
        .cloned()
        .collect();
    names.extend(others);
    names
}

// A managed project also registers its control address in the workspace
// fleet. The address and the project have one lifecycle and one Target.
fn managed_at<'a>(managed: &'a [Managed], endpoint: &str) -> Option<&'a Managed> {
    let endpoint = endpoint.trim();
    if endpoint.is_empty() {
        return None;
    }
    managed
        .iter()
        .find(|local| local.control_endpoint.trim() == endpoint)
}

/// `{ ok: true, options, remotes, selected, selectionValid }` for `argument`, a runtime named as
/// Devices & Connections names it in `names` and two of one name told apart (§5.1).
pub(super) fn answer(argument: Value, names: &[(String, String)]) -> Result<Value, String> {
    let args: Args = decode(argument)?;
    let names = with_saved_names(&args.endpoint_labels, names);
    let mut remotes = remotes(&args.fleet_endpoints);
    remotes.retain(|(id, _)| managed_at(&args.managed, id).is_none());
    let saved = args.selected_id.as_deref().unwrap_or_default();
    let requested = managed_at(&args.managed, saved).map_or(saved, |local| local.name.as_str());
    let mut options = options(&remotes, &args.managed, &args.snapshot, requested, &names);
    let project_endpoint = args.snapshot.project_endpoint.as_str();
    let labels = names::placed(
        options
            .iter()
            .map(|option| option.labelled(project_endpoint)),
    );
    for (option, label) in options.iter_mut().zip(labels) {
        option.label = label;
    }
    // A Connect stores the endpoint it connected to; the project's endpoint is its runtime's entry.
    let chosen = options
        .iter()
        .find(|option| option.id == requested)
        .or_else(|| {
            names_project(&args.snapshot, requested)
                .then(|| options.iter().find(|option| option.project))
                .flatten()
        });
    let valid = chosen.is_some();
    let chosen = chosen.unwrap_or(&options[0]);
    let (status, status_label, waits) = match chosen.kind {
        Kind::Remote if chosen.project => project(&args.snapshot),
        Kind::Remote => remote(&chosen.id, &args.snapshot),
        Kind::Local => managed(chosen, &args.managed),
        Kind::Simulator => simulator(&args.snapshot),
    };
    let mut controller = controller(chosen, &args.managed, &args.snapshot, status);
    // A runtime known not to answer waits before Connect, with the same words (§5.1, §6.1).
    if let Some(reason) = waits {
        controller["absent"] = json!({ "state": status_label, "reason": reason });
    }
    Ok(json!({
        "ok": true,
        "options": options.iter().map(option_json).collect::<Vec<_>>(),
        "remotes": remotes
            .iter()
            .map(|(id, label)| json!({ "id": id, "label": label }))
            .collect::<Vec<_>>(),
        "selected": {
            "id": chosen.id,
            "label": chosen.label,
            "kind": chosen.kind.name(),
            "runEndpoint": chosen.run_endpoint,
            "status": status,
            "statusLabel": status_label,
            "controller": controller,
        },
        "selectionValid": valid,
    }))
}

/// What the controller bar reads the selected target from (specification 25 §6.1, `controller`):
/// who owns its process, its control endpoint, and the state of the process that the extension
/// owns, by `status` (`simulator`, `managed` or `session`; `null` for a runtime that the extension
/// does not launch); the project's own runtime has `projectRuntime`, and a managed runtime
/// `folder`, that of its own project, whatever project is open. A runtime known not to
/// answer also has `absent`, `{ state, reason }`, and a stopped Simulator whose last start failed
/// has `failure`, the lifecycle's message. The Simulator's endpoint is the one that the language
/// server named for its folder (§6.8), which the bar finds itself; the project's own runtime is at
/// the endpoint that trust-runtime reports for it.
fn controller(chosen: &Target, managed: &[Managed], snapshot: &Snapshot, status: &str) -> Value {
    match chosen.kind {
        // The lifecycle's failure, other than a runtime's disabled debugging, is the Simulator's
        // failed start, which the bar shows while it stays stopped.
        Kind::Simulator => {
            let failure = snapshot
                .failure
                .as_ref()
                .filter(|failure| failure.kind != "debug_disabled" && status == "stopped")
                .and_then(|failure| non_blank(failure.message.as_deref()));
            let mut controller =
                json!({ "owner": "simulator", "endpoint": null, "process": status });
            if let Some(id) = non_blank(snapshot.simulator_session_id.as_deref()) {
                controller["simulatorSessionId"] = json!(id);
            }
            if let Some(failure) = failure {
                controller["failure"] = json!(failure);
            }
            controller
        }
        Kind::Local => {
            let local = managed.iter().find(|local| local.name == chosen.id);
            let endpoint = local.and_then(|local| non_blank(Some(local.control_endpoint.as_str())));
            let mut controller =
                json!({ "owner": "managed", "endpoint": endpoint, "process": status });
            if let Some(folder) = local.and_then(|local| non_blank(local.project_path.as_deref())) {
                controller["folder"] = json!(folder);
            }
            controller
        }
        Kind::Remote => {
            let endpoint = if chosen.project {
                non_blank(Some(snapshot.project_endpoint.as_str()))
            } else {
                Some(chosen.id.clone())
            };
            let mut controller = json!({ "owner": "session", "endpoint": endpoint });
            controller["process"] = Value::Null;
            if chosen.project {
                controller["projectRuntime"] = json!(true);
            }
            controller
        }
    }
}

/// `{ ok: true, changesTarget, settings, endpoint }` for selecting the target in `argument`.
pub(super) fn select(argument: Value) -> Result<Value, String> {
    let args: SelectArgs = decode(argument)?;
    let id = args.id.trim();
    if id.is_empty() {
        return Err("Selecting a target needs its id.".to_owned());
    }
    let snapshot = &args.snapshot;
    let online = (snapshot.runtime_mode == "online").then(|| snapshot.endpoint.trim());
    let endpoint = args.endpoint.as_deref().map(str::trim).unwrap_or_default();
    // The settings that name the target: the project's runtime is followed with no endpoint of
    // their own, a runtime with an endpoint is named, and a target without one leaves online mode.
    let (same, settings, named) = if id == PROJECT {
        let project = snapshot.project_endpoint.trim();
        (!project.is_empty() && online == Some(project), "online", "")
    } else if !endpoint.is_empty() {
        (online == Some(endpoint), "online", endpoint)
    } else if online.is_some() {
        (false, "simulate", "")
    } else {
        (id == SIMULATOR, "keep", "")
    };
    // Keep the existing target-change rule. A different debug session can take focus
    // while the editor asks, so bind the end request to the session of the old target.
    let previous = args.previous_id.as_deref().unwrap_or_default();
    let end_session = if same {
        None
    } else if previous == SIMULATOR {
        non_blank(snapshot.simulator_session_id.as_deref())
    } else {
        let endpoint = args.previous_endpoint.as_deref().unwrap_or_else(|| {
            if previous == PROJECT {
                snapshot.project_endpoint.as_str()
            } else {
                previous
            }
        });
        if snapshot.runtime_state == "connected"
            && !endpoint.is_empty()
            && snapshot.endpoint.trim() == endpoint
        {
            non_blank(args.session_id.as_deref())
        } else {
            None
        }
    };
    let disconnect_endpoint = if same || previous == SIMULATOR {
        None
    } else {
        non_blank(args.previous_endpoint.as_deref()).or_else(|| {
            let project = (previous == PROJECT || names_project(snapshot, previous))
                .then(|| non_blank(Some(snapshot.project_endpoint.as_str())))
                .flatten();
            project.or_else(|| {
                online
                    .filter(|endpoint| !endpoint.is_empty() && *endpoint == previous)
                    .map(str::to_owned)
            })
        })
    };
    Ok(json!({
        "ok": true,
        "endSessionId": end_session,
        "disconnectEndpoint": disconnect_endpoint,
        "changesTarget": !same,
        "settings": settings,
        "endpoint": named,
    }))
}

/// What Stop or Disconnect does while the extension holds no session (§5.1): a runtime it is
/// connected to is left by turning the control endpoint off; with none connected, nothing changes.
pub(super) fn stop(argument: Value) -> Result<Value, String> {
    let args: StopArgs = decode(argument)?;
    let (settings, message) = if args.snapshot.runtime_state == "connected" {
        ("disableEndpoint", "Runtime endpoint disabled.")
    } else {
        ("keep", "Runtime already stopped.")
    };
    Ok(json!({ "ok": true, "settings": settings, "message": message }))
}

/// The name of the runtime the extension is connected to, as HMI Live gives it, and as the side
/// panel's list and the status bar name its entry (specification 25 §6.9): the project's own
/// runtime by its own name ([`project_label`]) when `project_listed` and the endpoint is its, else
/// the name the extension gave it ([`given_name`]), else `runtime` for another local control
/// socket or no endpoint, else the endpoint without its scheme.
pub(super) fn runtime_name(snapshot: &Snapshot, project_listed: bool) -> String {
    let endpoint = snapshot.endpoint.trim();
    if project_listed && is_project_runtime(endpoint, &snapshot.project_endpoint) {
        return project_label(snapshot, &[]);
    }
    if let Some(name) = given_name(snapshot) {
        return name;
    }
    let socket = endpoint
        .get(..7)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("unix://"));
    if endpoint.is_empty() || socket {
        "runtime".to_owned()
    } else {
        remote_label(endpoint)
    }
}

/// The name of the workspace project's own runtime (§5.1), which a project of several runtimes
/// lists by its own name: the name `shown` (Devices & Connections' names by control endpoint)
/// gives its endpoint, else the name Live Values reported for it, else its endpoint without the
/// scheme, else `runtime`.
fn project_label(snapshot: &Snapshot, shown: &[(String, String)]) -> String {
    let endpoint = snapshot.project_endpoint.trim();
    let named = (!endpoint.is_empty())
        .then(|| names::devices_name(shown, endpoint))
        .flatten()
        .map(str::to_owned);
    named
        .or_else(|| non_blank(snapshot.project_label.as_deref()))
        .unwrap_or_else(|| {
            if endpoint.is_empty() {
                "runtime".to_owned()
            } else {
                remote_label(endpoint)
            }
        })
}

/// Whether the runtime at `endpoint` is the workspace project's own, whose control endpoint is
/// `project_endpoint`: it has that runtime's name on every surface (§6.9).
pub(in crate::handlers::commands) fn is_project_runtime(
    endpoint: &str,
    project_endpoint: &str,
) -> bool {
    let endpoint = endpoint.trim();
    !endpoint.is_empty() && endpoint == project_endpoint.trim()
}

/// The name the extension gave the runtime it is connected to: the debug session's target name,
/// else the name a Connect was given for a runtime that keeps debugging disabled.
pub(super) fn given_name(snapshot: &Snapshot) -> Option<String> {
    non_blank(snapshot.target_label.as_deref()).or_else(|| {
        debugging_disabled(snapshot)
            .then(|| {
                snapshot
                    .failure
                    .as_ref()
                    .and_then(|failure| non_blank(failure.label.as_deref()))
            })
            .flatten()
    })
}

/// Whether the runtime at the snapshot's endpoint answered Connect but keeps debugging disabled:
/// no session is attached, and the lifecycle's failure says so for that endpoint (§4.4).
pub(super) fn debugging_disabled(snapshot: &Snapshot) -> bool {
    snapshot.runtime_state != "connected"
        && snapshot.failure.as_ref().is_some_and(|failure| {
            failure.kind == "debug_disabled"
                && failure.endpoint.as_deref().map(str::trim) == Some(snapshot.endpoint.trim())
        })
}

fn option_json(option: &Target) -> Value {
    json!({
        "id": option.id,
        "label": option.label,
        "kind": option.kind.name(),
        "runEndpoint": option.run_endpoint,
        "project": option.project,
    })
}

/// The runtimes of `trust.runtime.fleetEndpoints`: each endpoint trimmed, once, blank ones left out,
/// with the name its endpoint gives it.
fn remotes(endpoints: &[Option<String>]) -> Vec<(String, String)> {
    let mut remotes: Vec<(String, String)> = Vec::new();
    for raw in endpoints {
        let endpoint = raw.as_deref().unwrap_or_default().trim();
        if endpoint.is_empty() || remotes.iter().any(|(id, _)| id == endpoint) {
            continue;
        }
        remotes.push((endpoint.to_owned(), remote_label(endpoint)));
    }
    remotes
}

/// The target list: the Simulator, the managed runtimes, the project's own runtime while it
/// answers or while `selected` names it, the configured runtimes, and the runtime the extension is
/// online with when no entry names it, no managed runtime has its endpoint and it is not the
/// project's runtime. `shown` are the names of Devices & Connections, by control endpoint.
fn options(
    remotes: &[(String, String)],
    managed: &[Managed],
    snapshot: &Snapshot,
    selected: &str,
    shown: &[(String, String)],
) -> Vec<Target> {
    let mut options = vec![Target {
        id: SIMULATOR.to_owned(),
        label: "Simulator".to_owned(),
        kind: Kind::Simulator,
        run_endpoint: None,
        project: false,
    }];
    for local in managed {
        let running = state_of(local) == ManagedState::Running;
        options.push(Target {
            id: local.name.clone(),
            label: managed_label(&local.name),
            kind: Kind::Local,
            run_endpoint: (running && !local.control_endpoint.trim().is_empty())
                .then(|| local.control_endpoint.trim().to_owned()),
            project: false,
        });
    }
    let project_endpoint = snapshot.project_endpoint.trim();
    let project_listed = (snapshot.project_reachable && !project_endpoint.is_empty())
        || selected == PROJECT
        || names_project(snapshot, selected);
    if project_listed {
        options.push(Target {
            id: PROJECT.to_owned(),
            label: project_label(snapshot, shown),
            kind: Kind::Remote,
            run_endpoint: None,
            project: true,
        });
    }
    // A runtime has its name in Devices & Connections, else the runtime the extension is connected
    // to the name the extension gave it (§5.1, §6.9).
    let named = |id: &str, label: String| {
        let given = || (id == snapshot.endpoint.trim()).then(|| given_name(snapshot));
        let name = names::devices_name(shown, id).map(str::to_owned);
        name.or_else(|| given().flatten()).unwrap_or(label)
    };
    // A configured runtime at the project's endpoint is the project's runtime, listed once.
    for (id, label) in remotes
        .iter()
        .filter(|(id, _)| !(project_listed && id == project_endpoint))
    {
        options.push(Target {
            id: id.clone(),
            label: named(id, label.clone()),
            kind: Kind::Remote,
            run_endpoint: Some(id.clone()),
            project: false,
        });
    }
    let online = if snapshot.runtime_mode == "online" {
        snapshot.endpoint.trim()
    } else {
        ""
    };
    if !online.is_empty()
        && !options.iter().any(|option| option.id == online)
        && managed_at(managed, online).is_none()
        && !(project_listed && online == project_endpoint)
    {
        options.push(Target {
            id: online.to_owned(),
            label: named(online, remote_label(online)),
            kind: Kind::Remote,
            run_endpoint: Some(online.to_owned()),
            project: false,
        });
    }
    options
}

/// The state of a managed runtime as its fleet status names it; an unknown or missing one is
/// `Unavailable`, never stopped (specification 25 §6.5).
fn state_of(local: &Managed) -> ManagedState {
    ManagedState::from_status(local.state.as_deref())
}

/// A managed runtime: its state as its fleet status reports it; an unknown one is `Status
/// unavailable`, never stopped.
fn managed(option: &Target, managed: &[Managed]) -> Status {
    let state = managed
        .iter()
        .find(|local| local.name == option.id)
        .map_or(ManagedState::Unavailable, state_of);
    let (status, label) = match state {
        ManagedState::Running => ("running", "Running"),
        ManagedState::Stopped => ("stopped", "Stopped"),
        ManagedState::Starting => ("starting", "Starting…"),
        ManagedState::Stopping => ("stopping", "Stopping…"),
        ManagedState::Unavailable => ("unavailable", "Status unavailable"),
    };
    (status, label, None)
}

/// The Simulator, by the extension's session.
fn simulator(snapshot: &Snapshot) -> Status {
    if non_blank(snapshot.simulator_session_id.as_deref()).is_some() {
        return ("running", "Running", None);
    }
    if snapshot.starting {
        return ("starting", "Starting…", None);
    }
    // Older clients only report the active session. An explicit empty id supersedes it.
    if snapshot.simulator_session_id.is_none()
        && snapshot.runtime_mode == "simulate"
        && snapshot.runtime_state == "running"
    {
        return ("running", "Running", None);
    }
    ("stopped", "Stopped", None)
}

/// Whether `id` is the control endpoint of the project's own runtime.
fn names_project(snapshot: &Snapshot, id: &str) -> bool {
    let endpoint = snapshot.project_endpoint.trim();
    !endpoint.is_empty() && id.trim() == endpoint
}

/// The status of the project's own runtime: not running while it does not answer, else that of a
/// runtime at its endpoint that answers.
fn project(snapshot: &Snapshot) -> Status {
    let endpoint = snapshot.project_endpoint.trim();
    let connected = snapshot.runtime_state == "connected" && snapshot.endpoint.trim() == endpoint;
    if endpoint.is_empty() || !(snapshot.project_reachable || connected) {
        return (
            "unreachable",
            "Not running",
            Some("The selected runtime is not running."),
        );
    }
    // The project's own probe tells whether it answers: the configured endpoint is not probed while
    // `runtime.controlEndpointEnabled` is off, even when it is the project's.
    remote(
        endpoint,
        &Snapshot {
            endpoint_reachable: true,
            ..snapshot.clone()
        },
    )
}

/// Any other runtime at `endpoint`: known not to answer while its probe in this refresh failed,
/// when Connect waits with that reason (specification 25 §5.1).
fn remote(endpoint: &str, snapshot: &Snapshot) -> Status {
    let active = snapshot.endpoint.trim() == endpoint;
    if active && snapshot.runtime_mode == "online" && snapshot.runtime_state == "connected" {
        return ("connected", "Connected", None);
    }
    if active && snapshot.starting {
        return ("starting", "Connecting…", None);
    }
    if active && snapshot.endpoint_probed && !snapshot.endpoint_reachable {
        return (
            "unreachable",
            "Not reachable",
            Some("Not reachable — open Devices & Connections to start or diagnose this runtime."),
        );
    }
    if active && debugging_disabled(snapshot) {
        // It answered Connect but keeps debugging disabled: Live Values says so (§4.4).
        return ("disconnected", "Debugging disabled", None);
    }
    ("disconnected", "Not connected", None)
}

#[cfg(test)]
#[path = "selection_tests.rs"]
mod tests;
