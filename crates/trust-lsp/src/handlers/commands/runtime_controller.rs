//! The controller bar's commands (specification 25 §6.1). The rules of the bar are
//! `trust_devices::controller`; this module holds the window's connection, reads the selected
//! target's facts from its control endpoint, and sends the control request the user chose after
//! reading the target again.
//!
//! - `controllerConnect` `{ endpoint, selectionId, origin, authToken?, problem?, targetLabel? }`:
//!   the checks of a Connect (§5.1), staged as one authenticated candidate without changing the
//!   window's connection: `{ ok: true, outcome: "authenticated", attemptId }` or a failed
//!   Connect's, whose message names the target (`targetLabel`) and, for a runtime that does not
//!   answer, the next step.
//! - `controllerAccept` `{ attemptId, selectionId }`: accepts the staged candidate once when
//!   the selection and connection generation are unchanged, promoting it to the window's
//!   connection and returning the success shape plus the originating surface's effects.
//! - `controllerDisconnect` `{ endpoint? }`: ends the connection, or, given an `endpoint`, only
//!   the connection to it; nothing changes on the runtime.
//! - `controller` `{ owner, name, endpoint?, authToken?, process?, debugging?, savedChange?,
//!   project?, unsaved?, folder?, gate? }`:
//!   the bar of the selected target, `{ ok: true, bar, expected }`; `expected` names what the bar
//!   was drawn from, for `controllerAct`.
//! - `controllerAct` `{ …the same, control, expected, confirmed? }`: reads the target again and
//!   sends the control's request when the control is still available, the target is the one the
//!   bar was drawn for and a confirmation it asks was given. A request is sent once: a lost answer
//!   is never followed by the same request.
//! - `controllerDeploy` `{ …the same, control, expected, confirmed?, runtime }`: a Download or an
//!   Online Change (`deploy`), which builds the saved project in `folder` for the target first.
//! - `controllerSpeed` `{ …the same, expected, speed }`: the speed of a runtime that the window
//!   connects to, sent when the bar's speed row still offers a change for the target it was drawn
//!   for, then saved as the project's speed in `folder` (specification 35, B9.2).
//!
//! The bar's speed row of a target whose runtime gives no speed shows the speed that the project
//! in `folder` saves, which its next start runs at.
//!
//! Each of these takes `pointedAt` too, the endpoint of the runtime that the user pointed at in
//! Devices & Connections: a target that is another runtime is refused.
//!
//! A request goes to the target's `endpoint` with its `authToken`; the Simulator without an
//! endpoint is reached at the control that the language server named for `folder` (§6.8), and a
//! runtime that the extension does not launch with the token that Connect authenticated with.

use std::path::Path;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{json, Value};
use trust_devices::controller::download::{self, Devices};
use trust_devices::controller::{
    bar, speed_request, Absent, Bar, Control, Facts, Gate, Installed, Owner, Process, Sending,
    TargetKind,
};
use trust_devices::texts::controller as texts;
use trust_runtime::scheduler::validate_time_scale;

use super::project::{save_time_scale, saved_time_scale};
use super::run_targets::connect::{debug_disabled, debug_notice, OPEN_DEVICES};
use super::run_targets::request::{send, Outcome};
use super::run_targets::{decode, non_blank};
use crate::state::controller::{Connection, Pending};
use crate::state::ServerState;

mod connection;
mod deploy;
#[cfg(test)]
mod pending_tests;
#[cfg(test)]
mod program_read_tests;
#[cfg(test)]
mod speed_tests;
#[cfg(test)]
mod tests;

pub(super) use connection::{accept, stage};
pub(super) use deploy::deploy;

/// The controls whose control request `controllerAct` sends as the bar gives it. Download and
/// Online Change send a program, which their own command builds and confirms.
const SENT_AS_GIVEN: [&str; 5] = ["start", "resume", "stop", "warmRestart", "coldRestart"];
/// How long a read of the target's state waits.
const READ_TIMEOUT: Duration = Duration::from_secs(2);
/// How long a control request waits for its answer: a restart loads a program.
const ACT_TIMEOUT: Duration = Duration::from_secs(10);

/// What the bar of the selected target is read from: what the extension knows of the target.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Target {
    #[serde(default)]
    owner: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    endpoint: Option<String>,
    #[serde(default)]
    auth_token: Option<String>,
    #[serde(default)]
    process: Option<String>,
    #[serde(default)]
    debugging: bool,
    #[serde(default)]
    saved_change: bool,
    /// The project's name, as a Download's and an Online Change's confirmations name it.
    #[serde(default)]
    project: String,
    /// How many of the project's files have unsaved changes.
    #[serde(default)]
    unsaved: usize,
    /// The project's folder: the Simulator's control endpoint is the one named for it (§6.8), and
    /// a Download or an Online Change builds its saved files.
    #[serde(default)]
    folder: Option<String>,
    /// The compile gate's reasons, as `trust-lsp.compileGate` answered them (§6.6).
    #[serde(default)]
    gate: GateArgs,
    /// Why the runtime cannot be connected now, as the selection said it (`selected.controller`'s
    /// `absent`, §5.1).
    #[serde(default)]
    absent: Option<AbsentArgs>,
    /// Why the extension's last start of the Simulator failed (the selection's `failure`, §6.1).
    #[serde(default)]
    failure: Option<String>,
    /// Whether the target is the project's own runtime (the selection's `projectRuntime`, §6.1).
    #[serde(default)]
    project_runtime: bool,
    /// The control endpoint of the runtime that the user pointed at in Devices & Connections. The
    /// selection names a managed runtime by its name alone, which another project may use as well.
    #[serde(default)]
    pointed_at: Option<String>,
}

/// A runtime known not to answer: `{ state, reason }`.
#[derive(Debug, Deserialize)]
struct AbsentArgs {
    state: String,
    reason: String,
}

/// The compile gate's reasons, `{ start, update, debug }`, each a reason or `null`.
#[derive(Debug, Default, Deserialize)]
struct GateArgs {
    #[serde(default)]
    start: Option<String>,
    #[serde(default)]
    update: Option<String>,
    #[serde(default)]
    debug: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ActArgs {
    #[serde(flatten)]
    target: Target,
    #[serde(default)]
    control: String,
    #[serde(default)]
    expected: Value,
    #[serde(default)]
    confirmed: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SpeedArgs {
    #[serde(flatten)]
    target: Target,
    #[serde(default)]
    expected: Value,
    speed: i64,
}

/// The target's facts as they were read.
struct Observed {
    owner: Owner,
    connected: bool,
    status: Option<Value>,
    installed: Installed,
    /// The connection whose `status` and `program.active` this observation belongs to.
    connection_id: Option<u64>,
    transition: Option<Process>,
    /// What a Download does with the devices, for its question.
    devices: Devices,
}

impl Observed {
    /// What the bar was drawn from: the connection, the runtime, the program's state and hold, the
    /// installed program, and what the question of a Download says of the devices. A control acts
    /// only on the target it was drawn for.
    fn expected(&self) -> Value {
        let status = self.status.as_ref();
        json!({
            "connected": self.connected,
            "connectionId": self.connection_id,
            "runtimeId": status.map_or(Value::Null, |status| status["runtime_id"].clone()),
            "state": status.map_or(Value::Null, |status| status["state"].clone()),
            "held": status.is_some_and(|status| !status["debug_hold"].is_null()),
            "installed": self.installed.identity(),
            "devicesThere": self.devices.set_up,
            "openPasswords": self.devices.open_passwords,
        })
    }
}

fn owner(word: &str) -> Result<Owner, String> {
    match word {
        "simulator" => Ok(Owner::Simulator),
        "managed" => Ok(Owner::Managed),
        "session" => Ok(Owner::Session),
        other => Err(format!("A controller target has no owner {other}.")),
    }
}

fn process(word: Option<&str>) -> Process {
    match word.unwrap_or_default() {
        "stopped" => Process::Stopped,
        "starting" => Process::Starting,
        "running" => Process::Running,
        "stopping" => Process::Stopping,
        _ => Process::Unavailable,
    }
}

/// Existing tests call Connect directly: stage and accept with a default selection and the
/// sidebar origin, through the same production paths.
#[cfg(test)]
pub(super) fn connect(state: &ServerState, argument: Value) -> Result<Value, String> {
    let mut argument = argument;
    let selection_id = argument
        .get("selectionId")
        .and_then(Value::as_str)
        .unwrap_or("test-selection")
        .to_owned();
    if let Some(object) = argument.as_object_mut() {
        object
            .entry("selectionId")
            .or_insert_with(|| json!(selection_id));
        object.entry("origin").or_insert_with(|| json!("sidebar"));
    }
    let staged = stage(state, argument)?;
    if staged["outcome"] != "authenticated" {
        return Ok(staged);
    }
    accept(
        state,
        json!({ "attemptId": staged["attemptId"], "selectionId": selection_id }),
    )
}

/// A failed Connect as the bar's message line shows it: the target and the reason, and the step
/// that Devices & Connections offers for a runtime that does not answer (§6.1).
fn in_the_bar(mut failed: Value, target: Option<&str>) -> Value {
    let failure = &mut failed["failure"];
    if let Some(reason) = failure["message"].as_str() {
        let target = non_blank(target).unwrap_or_else(|| "the target".to_owned());
        let mut message = texts::connect_failed(&target, reason);
        if failure["remedy"] == OPEN_DEVICES {
            message = format!("{message} {}", texts::OPEN_DEVICES_STEP);
        }
        failure["message"] = json!(message);
    }
    failed
}

/// Makes the runtime at `endpoint`, which answered `status` with `token`, the window's
/// connection: Connect from the bar or from any other surface makes it so (§5.1, §6.1).
pub(super) fn keep(
    state: &ServerState,
    endpoint: &str,
    status: &Value,
    token: Option<&str>,
) -> Connection {
    let connection = Connection {
        id: state.controller.next_id(),
        endpoint: endpoint.to_owned(),
        runtime_id: non_blank(status["runtime_id"].as_str()).unwrap_or_default(),
        auth_token: non_blank(token),
        debug_disabled: debug_disabled(status),
        pending: None,
    };
    *state.controller.connection.write() = Some(connection.clone());
    connection
}

/// The window's connection to the runtime at `endpoint` that a debug session of this window is
/// attached to, made as Connect makes it when the runtime answers `status` (§6.1).
fn adopt(state: &ServerState, endpoint: Option<&str>, token: Option<&str>) -> Option<Connection> {
    let endpoint = endpoint?;
    match send(endpoint, token, "status", None, READ_TIMEOUT) {
        Outcome::Result(status) => Some(keep(state, endpoint, &status, token)),
        _ => None,
    }
}

/// `controllerDisconnect`: ends the window's connection, or, given an `endpoint`, the connection
/// to that endpoint only, as Devices & Connections' Disconnect of one runtime ends it. With an
/// `expected.connectionId`, the endpoint and connection generation must both match; `{}` remains
/// the explicit reset of the window's connection.
pub(super) fn disconnect(state: &ServerState, argument: &Value) -> Value {
    let endpoint = non_blank(argument.get("endpoint").and_then(Value::as_str));
    let expected = argument.get("expected").filter(|value| !value.is_null());
    let mut connection = state.controller.connection.write();
    match expected {
        Some(expected) => {
            let expected_id = expected.get("connectionId").and_then(Value::as_u64);
            let matches = connection.as_ref().is_some_and(|kept| {
                expected_id == Some(kept.id) && endpoint.as_deref() == Some(kept.endpoint.as_str())
            });
            if matches {
                connection.take();
            }
        }
        None => {
            if argument.get("endpoint").is_none()
                || connection.as_ref().map(|kept| kept.endpoint.as_str()) == endpoint.as_deref()
            {
                connection.take();
            }
        }
    }
    json!({ "ok": true })
}

/// `controller`: the bar of the selected target.
pub(super) fn answer(state: &ServerState, argument: Value) -> Result<Value, String> {
    let target: Target = decode(argument)?;
    let observed = observe(state, &target)?;
    let mut bar = bar(&facts(&target, &observed));
    with_saved_speed(&mut bar, &target);
    // A missing status cannot take away Stop of a launch. Tell the operator about the read
    // while the controller bar keeps following the session.
    if observed.owner == Owner::Simulator
        && process(target.process.as_deref()) == Process::Running
        && observed.status.is_none()
        && reach(state, &target).endpoint.is_some()
    {
        bar.next = Some(texts::STATUS_UNAVAILABLE.to_owned());
    }
    let mut reply = json!({ "ok": true, "bar": bar, "expected": observed.expected() });
    if observed.connected
        && observed.status.as_ref().is_some_and(debug_disabled)
        && let Some(endpoint) = non_blank(target.endpoint.as_deref())
    {
        reply["notice"] = debug_notice(&endpoint, Some(target.name.as_str()));
    }
    Ok(reply)
}

/// The speed row of a target whose runtime gives no speed shows the speed that the project in the
/// target's folder saves, which its next start runs at (specification 35, B9.2).
fn with_saved_speed(bar: &mut Bar, target: &Target) {
    let Some(row) = bar
        .speed
        .as_mut()
        .filter(|row| row.text.is_none() && row.reason.is_none())
    else {
        return;
    };
    let scale = non_blank(target.folder.as_deref())
        .map_or(1, |folder| saved_time_scale(Path::new(&folder)));
    row.text = Some(texts::speed("", scale));
    row.scale = Some(scale);
}

/// `controllerSpeed`: the speed of a runtime that the window connects to, sent after the target is
/// read again, then saved as the project's speed.
pub(super) fn speed(state: &ServerState, argument: Value) -> Result<Value, String> {
    let args: SpeedArgs = decode(argument)?;
    let scale = validate_time_scale(args.speed)
        .map_err(|message| format!("The simulation speed {message}."))?;
    let _one = state.controller.command.try_lock().ok_or(texts::BUSY)?;
    let _sending = sending(state, &args.target)?;
    let observed = observe(state, &args.target)?;
    if observed.owner != Owner::Session {
        return Err(texts::OWN_COMMAND.to_owned());
    }
    if observed.expected() != args.expected {
        return Err(texts::CHANGED.to_owned());
    }
    let row = bar(&facts(&args.target, &observed))
        .speed
        .ok_or(texts::CHANGED)?;
    if let Some(reason) = row.reason {
        return Err(reason);
    }
    let Reach { endpoint, token } = reach(state, &args.target);
    let endpoint = endpoint.ok_or(texts::CHANGED)?;
    let request = speed_request(scale);
    match send(
        &endpoint,
        token.as_deref(),
        request.kind,
        request.params,
        ACT_TIMEOUT,
    ) {
        Outcome::Result(_) => {}
        Outcome::Refused { error, .. } => return Err(texts::refused(&error)),
        Outcome::Transport(_) | Outcome::Malformed(_) => return Err(texts::NO_ANSWER.to_owned()),
    }
    if let Some(folder) = non_blank(args.target.folder.as_deref()) {
        save_time_scale(Path::new(&folder), scale)?;
    }
    Ok(json!({ "ok": true, "message": texts::speed_changed(scale) }))
}

/// `controllerAct`: the chosen control's request, after the target is read again.
pub(super) fn act(state: &ServerState, argument: Value) -> Result<Value, String> {
    let args: ActArgs = decode(argument)?;
    let _one = state.controller.command.try_lock().ok_or(texts::BUSY)?;
    let _sending = sending(state, &args.target)?;
    let observed = observe(state, &args.target)?;
    let control = enabled_control(&args.target, &observed, &args.control, &args.expected)?;
    let request = control
        .request
        .as_ref()
        .filter(|_| SENT_AS_GIVEN.contains(&control.id))
        .ok_or(texts::OWN_COMMAND)?;
    if control.confirm.is_some() && !args.confirmed {
        return Err(texts::CONFIRM_FIRST.to_owned());
    }
    let Reach { endpoint, token } = reach(state, &args.target);
    let endpoint = endpoint.ok_or(texts::CHANGED)?;
    let transition = match control.id {
        "start" => Some(Pending::Starting),
        "stop" => {
            let status = observed.status.as_ref();
            let previous_fault = status.and_then(|status| non_blank(status["fault"].as_str()));
            let previously_faulted = status.is_some_and(|status| status["state"] == "faulted")
                || previous_fault.is_some();
            Some(Pending::Stopping {
                previous_fault,
                previously_faulted,
            })
        }
        _ => None,
    };
    let pending_id = transition
        .map(|pending| {
            let id = observed.connection_id.ok_or(texts::CHANGED)?;
            state
                .controller
                .transition(id, Some(pending))
                .ok_or(texts::CHANGED)
        })
        .transpose()?;
    match send(
        &endpoint,
        token.as_deref(),
        request.kind,
        request.params.clone(),
        ACT_TIMEOUT,
    ) {
        Outcome::Result(_) => Ok(json!({
            "ok": true, "message": texts::done(control.id), "pending": pending_id.is_some()
        })),
        Outcome::Refused { error, .. } => {
            if let Some(id) = pending_id {
                state.controller.transition(id, None);
            }
            Err(texts::refused(&error))
        }
        Outcome::Transport(_) | Outcome::Malformed(_) => Err(texts::NO_ANSWER.to_owned()),
    }
}

/// The control `id` of the bar drawn from `observed`, when the target is still the one that the
/// bar was shown for (`expected`) and the control is enabled.
fn enabled_control(
    target: &Target,
    observed: &Observed,
    id: &str,
    expected: &Value,
) -> Result<Control, String> {
    let same_target = if id == "stop" {
        stop_expected_matches(observed, expected)
    } else {
        observed.expected() == *expected
    };
    if !same_target {
        return Err(texts::CHANGED.to_owned());
    }
    let bar = bar(&facts(target, observed));
    let control = bar
        .control(id)
        .ok_or_else(|| format!("The controller bar has no control {id}."))?;
    if !control.enabled {
        return Err(control
            .reason
            .clone()
            .unwrap_or_else(|| texts::CHANGED.to_owned()));
    }
    Ok(control.clone())
}

/// A Stop still acts when only the installed program lookup failed since the bar was drawn, or
/// recovered after it: an unreadable lookup must not block Stop. The connection, runtime
/// identity, state and hold that the bar was drawn from must still match.
fn stop_expected_matches(observed: &Observed, expected: &Value) -> bool {
    let mut actual = observed.expected();
    if actual == *expected {
        return true;
    }
    if !expected.is_object() {
        return false;
    }
    let unavailable = Installed::Unavailable.identity();
    if observed.installed != Installed::Unavailable
        && expected.get("installed") != Some(&unavailable)
    {
        return false;
    }
    let mut wanted = expected.clone();
    actual["installed"] = Value::Null;
    wanted["installed"] = Value::Null;
    actual == wanted
}

/// The right to send to the target's runtime (specification 25 §6.1), taken before the target is
/// read again, so that Devices & Connections sends nothing to it until this request ends. A target
/// without an endpoint is sent nothing and needs none.
fn sending(state: &ServerState, target: &Target) -> Result<Option<Sending>, String> {
    match reach(state, target).endpoint {
        Some(endpoint) => Sending::take(&endpoint)
            .map(Some)
            .ok_or_else(|| texts::RUNTIME_BUSY.to_owned()),
        None => Ok(None),
    }
}

/// Where a target's requests go, and the token they carry.
struct Reach {
    endpoint: Option<String>,
    token: Option<String>,
}

/// The endpoint and token of the target's requests: those that the extension gives; for the
/// Simulator without an endpoint, those that the language server named for its project folder
/// (§6.8); for a runtime that the extension does not launch, the token of the window's connection
/// to that endpoint, which Connect authenticated with.
fn reach(state: &ServerState, target: &Target) -> Reach {
    let endpoint = non_blank(target.endpoint.as_deref());
    let token = non_blank(target.auth_token.as_deref());
    match target.owner.trim() {
        "simulator" if endpoint.is_none() => {
            let named = non_blank(target.folder.as_deref())
                .and_then(|folder| state.simulator_controls().for_document(Path::new(&folder)));
            match named {
                Some(control) => Reach {
                    endpoint: Some(control.endpoint),
                    token: token.or(Some(control.auth_token)),
                },
                None => Reach { endpoint, token },
            }
        }
        "session" => {
            let kept = endpoint.as_ref().and_then(|endpoint| {
                let connection = state.controller.connection.read();
                connection
                    .as_ref()
                    .filter(|connection| connection.endpoint == *endpoint)
                    .and_then(|connection| connection.auth_token.clone())
            });
            Reach {
                endpoint,
                token: token.or(kept),
            }
        }
        _ => Reach { endpoint, token },
    }
}

fn facts<'a>(target: &'a Target, observed: &'a Observed) -> Facts<'a> {
    Facts {
        owner: observed.owner,
        name: target.name.trim(),
        endpoint: target.endpoint.as_deref(),
        process: match observed.owner {
            Owner::Session => observed.transition.unwrap_or(Process::Unavailable),
            _ => process(target.process.as_deref()),
        },
        connected: observed.connected,
        status: observed.status.as_ref(),
        installed: observed.installed.clone(),
        debugging: target.debugging,
        saved_change: target.saved_change,
        project: target.project.trim(),
        unsaved: target.unsaved,
        devices: observed.devices.clone(),
        gate: Gate {
            start: target
                .gate
                .start
                .as_deref()
                .filter(|reason| !reason.trim().is_empty()),
            update: target
                .gate
                .update
                .as_deref()
                .filter(|reason| !reason.trim().is_empty()),
            debug: target
                .gate
                .debug
                .as_deref()
                .filter(|reason| !reason.trim().is_empty()),
        },
        absent: target.absent.as_ref().map(|absent| Absent {
            state: absent.state.trim(),
            reason: absent.reason.trim(),
        }),
        failure: target
            .failure
            .as_deref()
            .map(str::trim)
            .filter(|reason| !reason.is_empty()),
        kind: if target.project_runtime {
            TargetKind::ProjectRuntime
        } else {
            TargetKind::Runtime
        },
    }
}

/// What a Download to the runtime at `endpoint`, which answered `status`, does with the devices
/// (specification 25 §6.1). Only a program that stands still can be replaced. `topology` asks the
/// runtime for its devices, which a chip gets with its program alone.
fn devices(
    target: &Target,
    endpoint: &str,
    status: &Value,
    topology: impl FnOnce() -> Option<Value>,
) -> Devices {
    if status["state"] != "stopped" {
        return Devices::default();
    }
    let platform = status["platform"].as_str().unwrap_or_default();
    let folder = non_blank(target.folder.as_deref());
    Devices {
        set_up: !download::is_a_chip(platform)
            && topology().is_some_and(|report| download::set_up_there(&report)),
        open_passwords: folder.map_or_else(Vec::new, |folder| {
            download::open_passwords(Path::new(&folder), endpoint, platform)
        }),
    }
}

/// Reads `program.active` and maps its answer: a result through `Installed::from_result`, a
/// refusal through `Installed::refused`, and no answer or a malformed one to
/// `Installed::Unavailable`, which fails closed until the program can be read again.
fn installed(endpoint: Option<&str>, token: Option<&str>) -> Installed {
    let Some(endpoint) = endpoint else {
        return Installed::Unknown;
    };
    match send(endpoint, token, "program.active", None, READ_TIMEOUT) {
        Outcome::Result(reply) => Installed::from_result(&reply),
        Outcome::Refused { error, code, .. } => Installed::refused(&error, code.as_deref()),
        Outcome::Transport(_) | Outcome::Malformed(_) => Installed::Unavailable,
    }
}

/// Reads the target's `status` and, for a connected runtime, `program.active`. A runtime that a
/// debug session of this window is attached to is connected as after a Connect, with the
/// session's credential. A connected runtime that does not answer `status`, or answers with
/// another `runtime_id`, loses the connection: the bar then offers Connect again. A read that
/// began before a pending transition changed is discarded and read again.
fn observe(state: &ServerState, target: &Target) -> Result<Observed, String> {
    let owner = owner(target.owner.trim())?;
    let Reach { endpoint, token } = reach(state, target);
    let pointed_at = non_blank(target.pointed_at.as_deref());
    if pointed_at.is_some() && pointed_at != endpoint {
        return Err(texts::CHANGED.to_owned());
    }
    let read = |endpoint: Option<&str>, token: Option<&str>, kind: &str| match endpoint {
        Some(endpoint) => match send(endpoint, token, kind, None, READ_TIMEOUT) {
            Outcome::Result(result) => Some(result),
            _ => None,
        },
        None => None,
    };
    let mut observed = Observed {
        owner,
        connected: false,
        status: None,
        installed: Installed::Unknown,
        connection_id: None,
        transition: None,
        devices: Devices::default(),
    };
    match owner {
        Owner::Session => {
            // The read guard ends with this statement: adopting a debug session writes the
            // connection.
            let kept = state.controller.connection.read().clone();
            let connection = kept
                .filter(|connection| endpoint.as_deref() == Some(connection.endpoint.as_str()))
                .or_else(|| {
                    target
                        .debugging
                        .then(|| adopt(state, endpoint.as_deref(), token.as_deref()))
                        .flatten()
                });
            let Some(connection) = connection else {
                return Ok(observed);
            };
            // A command may finish while status is in flight. Read the new generation
            // once more, then let the next refresh handle any further change.
            let mut connection = connection;
            for attempt in 0..2 {
                // An explicit session credential belongs to the original read only.
                // A retry after reconnect uses the replacement connection's credential.
                let explicit = (attempt == 0)
                    .then(|| non_blank(target.auth_token.as_deref()))
                    .flatten();
                let attempt_token = explicit.as_deref().or(connection.auth_token.as_deref());
                let status = read(endpoint.as_deref(), attempt_token, "status");
                let valid = status.as_ref().is_some_and(|s| {
                    s["runtime_id"].as_str().unwrap_or_default().trim() == connection.runtime_id
                });
                let program = valid.then(|| installed(endpoint.as_deref(), attempt_token));
                let current = state.controller.connection.read().clone();
                let Some(current) = current.filter(|c| {
                    c.endpoint == connection.endpoint && c.runtime_id == connection.runtime_id
                }) else {
                    return Ok(observed);
                };
                if current.id != connection.id {
                    if attempt != 0 {
                        return Err(texts::CHANGED.to_owned());
                    }
                    connection = current;
                    continue;
                }
                let (Some(status), Some(installed)) = (status, program) else {
                    state.controller.lose(connection.id);
                    return Ok(observed);
                };
                let mut id = connection.id;
                if let Some(pending) = &connection.pending {
                    if pending.finished(&status) {
                        id = state
                            .controller
                            .transition(id, None)
                            .ok_or(texts::CHANGED)?;
                    } else {
                        observed.transition = Some(match pending {
                            Pending::Starting => Process::Starting,
                            Pending::Stopping { .. } => Process::Stopping,
                        });
                    }
                }
                observed.connected = true;
                observed.devices = devices(target, &connection.endpoint, &status, || {
                    // A program brought the devices that stand beside it.
                    (installed == Installed::Empty)
                        .then(|| read(endpoint.as_deref(), attempt_token, "fleet.topology"))
                        .flatten()
                });
                observed.installed = installed;
                observed.status = Some(status);
                observed.connection_id = Some(id);
                break;
            }
        }
        Owner::Managed => {
            if process(target.process.as_deref()) == Process::Running {
                observed.status = read(endpoint.as_deref(), token.as_deref(), "status");
                if observed.status.is_some() {
                    observed.installed = installed(endpoint.as_deref(), token.as_deref());
                }
            }
        }
        Owner::Simulator => {
            if process(target.process.as_deref()) == Process::Running {
                observed.status = read(endpoint.as_deref(), token.as_deref(), "status");
            }
        }
    }
    Ok(observed)
}
