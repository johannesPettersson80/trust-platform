//! The sidebar's run targets and the one action of the selected target (specification 25 §5.1 and
//! §6.1): the Simulator, then the runtimes this computer manages, then the workspace project's own
//! runtime while it runs outside VS Code, then the runtimes added in
//! `trust.runtime.fleetEndpoints`, then the runtime the extension is online with when no entry
//! names it. A target is named by its id: `simulator`, a managed runtime's name, `project`, or a
//! control endpoint. The extension owns the processes of the Simulator and of a managed runtime, so
//! they Start and Stop; it owns only the session of any other runtime, so that one Connects and
//! Disconnects and is never stopped.
//!
//! `selection` `{ snapshot, fleetEndpoints?, managed?, selectedId? }` answers `{ ok: true, options,
//! remotes, selected, selectionValid }`: each option's id, label (the runtime the extension is
//! connected to by the name the extension gave it), kind, the control endpoint that selecting it
//! points the runtime settings at and whether it is the project's own runtime; the
//! configured runtimes; the selected target (the Simulator when `selectedId` names none) with its
//! status, its status label, its primary action and what the controller bar reads it from
//! (`controller`: owner, endpoint, process); whether `selectedId` names an option; and,
//! while the extension is connected to a runtime (its session is attached, or the runtime answered
//! Connect but keeps debugging disabled), the name the status bar gives that runtime
//! (`connectedLabel`, `null` when it is connected to none, see [`runtime_name`]) and whether it
//! keeps debugging disabled (`connectedDebuggingDisabled`). A runtime that answers without a
//! session is not connected: the status bar shows the selected target's status, as the side panel
//! does (specification 25 §6.9). The project's control endpoint as `selectedId` names the project's
//! entry.
//!
//! `select` `{ snapshot, id, endpoint? }` answers what selecting target `id`, whose control
//! endpoint is `endpoint`, does (§5.1): `{ ok: true, changesTarget, settings, endpoint }`.
//! `changesTarget` says that it is another target than the one the runtime settings are on, so a
//! session ends first and a failure reported for the previous target is forgotten. `settings` is
//! `online` at `endpoint` (empty for the project's own runtime, so that each connection asks for
//! its endpoint again), `simulate`, or `keep`.
//!
//! `stop` `{ snapshot }` answers what Stop or Disconnect does while the extension holds no session
//! (§5.1): `{ ok: true, settings, message }`. A runtime the extension is connected to without a
//! session is left by turning the control endpoint off (`settings` `disableEndpoint`, `Runtime
//! endpoint disabled.`); with no runtime connected nothing changes (`keep`, `Runtime already
//! stopped.`).

use serde::Deserialize;
use serde_json::{json, Value};
use trust_devices::actions::managed_label;
use trust_devices::topology::ManagedState;

use super::{decode, endpoint::remote_label, non_blank};

/// The id of the Simulator.
pub(super) const SIMULATOR: &str = "simulator";
/// The id of the workspace project's own runtime (specification 25 §5.1).
pub(super) const PROJECT: &str = "project";
/// The name of the workspace project's own runtime.
pub(super) const PROJECT_LABEL: &str = "This project's runtime";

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
    /// The workspace project's own control endpoint, as `trust-runtime ctl --project <dir>
    /// endpoint --json` reports it (specification 11 §6.8.0a); empty when it reports none.
    #[serde(default)]
    pub(super) project_endpoint: String,
    /// Whether the project's own runtime answers at that endpoint.
    #[serde(default)]
    pub(super) project_reachable: bool,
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
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SelectArgs {
    #[serde(default)]
    snapshot: Snapshot,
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

/// The primary action of the selected target.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Primary {
    action: &'static str,
    label: &'static str,
    enabled: bool,
    hint: Option<&'static str>,
}

/// `{ ok: true, options, remotes, selected, selectionValid }` for `argument`.
pub(super) fn answer(argument: Value) -> Result<Value, String> {
    let args: Args = decode(argument)?;
    let remotes = remotes(&args.fleet_endpoints);
    let requested = args.selected_id.as_deref().unwrap_or_default();
    let options = options(&remotes, &args.managed, &args.snapshot, requested);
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
    let (status, status_label, primary) = match chosen.kind {
        Kind::Remote if chosen.project => project(&args.snapshot),
        Kind::Remote => remote(&chosen.id, &args.snapshot),
        Kind::Local => managed(chosen, &args.managed),
        Kind::Simulator => simulator(&args.snapshot),
    };
    let controller = controller(chosen, &args.managed, &args.snapshot, status);
    // A runtime known not to answer waits before Connect, with the same words (§5.1, §6.1).
    let controller = match (status, primary.hint) {
        ("unreachable", Some(reason)) if chosen.kind == Kind::Remote => {
            let mut controller = controller;
            controller["absent"] = json!({ "state": status_label, "reason": reason });
            controller
        }
        _ => controller,
    };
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
            "primary": {
                "action": primary.action,
                "label": primary.label,
                "enabled": primary.enabled,
                "hint": primary.hint,
                // The compile gate blocks only an enabled Start (specification 25 §6.6).
                "gateable": primary.action == "start" && primary.enabled,
            },
            "controller": controller,
        },
        "selectionValid": valid,
        "connectedLabel": connected(&args.snapshot).then(|| {
            runtime_name(&args.snapshot, options.iter().any(|option| option.project))
        }),
        "connectedDebuggingDisabled": connected(&args.snapshot) && debugging_disabled(&args.snapshot),
    }))
}

/// What the controller bar reads the selected target from (specification 25 §6.1, `controller`):
/// who owns its process, its control endpoint, and the state of the process that the extension
/// owns, by `status` (`simulator`, `managed` or `session`; `null` for a runtime that the extension
/// does not launch). A runtime known not to answer also has `absent`, `{ state, reason }`, and a
/// stopped Simulator whose last start failed has `failure`, the lifecycle's message. The
/// Simulator's endpoint is the one that the language server named for its
/// folder (§6.8), which the bar finds itself; the project's own runtime is at the endpoint that
/// trust-runtime reports for it.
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
            if let Some(failure) = failure {
                controller["failure"] = json!(failure);
            }
            controller
        }
        Kind::Local => {
            let endpoint = managed
                .iter()
                .find(|local| local.name == chosen.id)
                .and_then(|local| non_blank(Some(local.control_endpoint.as_str())));
            json!({ "owner": "managed", "endpoint": endpoint, "process": status })
        }
        Kind::Remote => {
            let endpoint = if chosen.project {
                non_blank(Some(snapshot.project_endpoint.as_str()))
            } else {
                Some(chosen.id.clone())
            };
            json!({ "owner": "session", "endpoint": endpoint, "process": null })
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
    Ok(json!({
        "ok": true,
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

/// Whether the extension is connected to a runtime: its session is attached, or the runtime answered
/// Connect but keeps debugging disabled and still answers. A runtime that answers without a session
/// is `Not connected` with Connect in the side panel, and the status bar says the same (§6.9).
fn connected(snapshot: &Snapshot) -> bool {
    snapshot.runtime_state == "connected"
        || (snapshot.runtime_mode == "online"
            && snapshot.endpoint_reachable
            && debugging_disabled(snapshot))
}

/// The name of the runtime the extension is connected to, as the side panel's list, the status
/// bar and the HMI Builder give it (specification 25 §6.9): the project's own runtime by that name
/// when `project_listed` and the endpoint is its, else the name the extension gave it
/// ([`given_name`]), else `runtime` for another local control socket or no endpoint, else the
/// endpoint without its scheme.
pub(super) fn runtime_name(snapshot: &Snapshot, project_listed: bool) -> String {
    let endpoint = snapshot.endpoint.trim();
    if project_listed && is_project_runtime(endpoint, &snapshot.project_endpoint) {
        return PROJECT_LABEL.to_owned();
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

/// Whether the runtime at `endpoint` is the workspace project's own, whose control endpoint is
/// `project_endpoint`: it has that runtime's name on every surface (§6.9).
pub(super) fn is_project_runtime(endpoint: &str, project_endpoint: &str) -> bool {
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
/// project's runtime.
fn options(
    remotes: &[(String, String)],
    managed: &[Managed],
    snapshot: &Snapshot,
    selected: &str,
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
            label: PROJECT_LABEL.to_owned(),
            kind: Kind::Remote,
            run_endpoint: None,
            project: true,
        });
    }
    // The runtime the extension is connected to has the name the extension gave it (§6.9).
    let named = |id: &str, label: String| {
        if id == snapshot.endpoint.trim() {
            given_name(snapshot).unwrap_or(label)
        } else {
            label
        }
    };
    for (id, label) in remotes {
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
        && !managed.iter().any(|local| local.control_endpoint == online)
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

/// A managed runtime: its process is the extension's, so Start and Stop by its reported state.
fn managed(option: &Target, managed: &[Managed]) -> (&'static str, &'static str, Primary) {
    let state = managed
        .iter()
        .find(|local| local.name == option.id)
        .map_or(ManagedState::Unavailable, state_of);
    match state {
        ManagedState::Running => ("running", "Running", enabled("stop", "Stop")),
        ManagedState::Stopped => ("stopped", "Stopped", enabled("start", "Start")),
        ManagedState::Starting => ("starting", "Starting…", transition("Starting…")),
        ManagedState::Stopping => ("stopping", "Stopping…", transition("Stopping…")),
        ManagedState::Unavailable => (
            "unavailable",
            "Status unavailable",
            Primary {
                action: "start",
                label: "Start",
                enabled: false,
                hint: Some("Status unavailable — refresh managed runtimes before starting."),
            },
        ),
    }
}

/// The Simulator: its debug process is the extension's, so Start and Stop by the session.
fn simulator(snapshot: &Snapshot) -> (&'static str, &'static str, Primary) {
    if snapshot.starting {
        return ("starting", "Starting…", transition("Starting…"));
    }
    if snapshot.runtime_mode == "simulate" && snapshot.runtime_state == "running" {
        return ("running", "Running", enabled("stop", "Stop"));
    }
    ("stopped", "Stopped", enabled("start", "Start"))
}

/// Whether `id` is the control endpoint of the project's own runtime.
fn names_project(snapshot: &Snapshot, id: &str) -> bool {
    let endpoint = snapshot.project_endpoint.trim();
    !endpoint.is_empty() && id.trim() == endpoint
}

/// The status and the action of the project's own runtime: not running while it does not answer,
/// else those of a runtime at its endpoint that answers.
fn project(snapshot: &Snapshot) -> (&'static str, &'static str, Primary) {
    let endpoint = snapshot.project_endpoint.trim();
    let connected = snapshot.runtime_state == "connected" && snapshot.endpoint.trim() == endpoint;
    if endpoint.is_empty() || !(snapshot.project_reachable || connected) {
        return (
            "unreachable",
            "Not running",
            Primary {
                action: "connect",
                label: "Connect",
                enabled: false,
                hint: Some("This project's runtime is not running."),
            },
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

/// Any other runtime at `endpoint`: only its session is the extension's, so Connect and Disconnect,
/// and Connect disabled with its reason while the runtime is known not to answer: its probe in this
/// refresh failed (specification 25 §5.1).
fn remote(endpoint: &str, snapshot: &Snapshot) -> (&'static str, &'static str, Primary) {
    let active = snapshot.endpoint.trim() == endpoint;
    if active && snapshot.runtime_mode == "online" && snapshot.runtime_state == "connected" {
        return (
            "connected",
            "Connected",
            enabled("disconnect", "Disconnect"),
        );
    }
    if active && snapshot.starting {
        return ("starting", "Connecting…", transition("Connecting…"));
    }
    if active && snapshot.endpoint_probed && !snapshot.endpoint_reachable {
        return (
            "unreachable",
            "Not reachable",
            Primary {
                action: "connect",
                label: "Connect",
                enabled: false,
                hint: Some(
                    "Not reachable — open Devices & Connections to start or diagnose this runtime.",
                ),
            },
        );
    }
    if active && debugging_disabled(snapshot) {
        // It answered Connect but keeps debugging disabled: the status bar and Live Values say so
        // (§4.4), and Connect stays for when debugging is enabled.
        return (
            "disconnected",
            "Debugging disabled",
            enabled("connect", "Connect"),
        );
    }
    (
        "disconnected",
        "Not connected",
        enabled("connect", "Connect"),
    )
}

fn enabled(action: &'static str, label: &'static str) -> Primary {
    Primary {
        action,
        label,
        enabled: true,
        hint: None,
    }
}

/// A target in transition: no action, its progress as the label.
fn transition(label: &'static str) -> Primary {
    Primary {
        action: "none",
        label,
        enabled: false,
        hint: None,
    }
}

#[cfg(test)]
#[path = "selection_tests.rs"]
mod tests;
