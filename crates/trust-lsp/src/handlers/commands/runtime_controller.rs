//! The controller bar's commands (specification 25 §6.1). The rules of the bar are
//! `trust_devices::controller`; this module holds the window's connection, reads the selected
//! target's facts from its control endpoint, and sends the control request the user chose after
//! reading the target again.
//!
//! - `controllerConnect` `{ endpoint, authToken?, problem?, targetLabel? }`: the checks of a
//!   Connect (§5.1); a runtime that passes them becomes the window's connection, which nothing
//!   else changes on it. The answer is `{ ok: true, outcome: "connected" }` or a failed Connect's.
//! - `controllerDisconnect` `{}`: ends the connection; nothing changes on the runtime.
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
//!
//! A request goes to the target's `endpoint` with its `authToken`; the Simulator without an
//! endpoint is reached at the control that the language server named for `folder` (§6.8), and a
//! runtime that the extension does not launch with the token that Connect authenticated with.

use std::path::Path;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{json, Value};
use trust_devices::controller::{bar, Control, Facts, Gate, Installed, Owner, Process};
use trust_devices::texts::controller as texts;

use super::run_targets::connect::{authenticate, ConnectArgs, Network};
use super::run_targets::request::{send, Outcome};
use super::run_targets::{decode, non_blank};
use crate::state::controller::Connection;
use crate::state::ServerState;

mod deploy;
#[cfg(test)]
mod tests;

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

/// The target's facts as they were read.
struct Observed {
    owner: Owner,
    connected: bool,
    status: Option<Value>,
    installed: Installed,
}

impl Observed {
    /// What the bar was drawn from: the runtime, the program's state and hold, and the installed
    /// program. A control acts only on the target it was drawn for.
    fn expected(&self) -> Value {
        let status = self.status.as_ref();
        let installed = match &self.installed {
            Installed::Program { sequence, .. } => json!(sequence),
            Installed::Empty => json!("empty"),
            Installed::Unknown => Value::Null,
        };
        json!({
            "connected": self.connected,
            "runtimeId": status.map_or(Value::Null, |status| status["runtime_id"].clone()),
            "state": status.map_or(Value::Null, |status| status["state"].clone()),
            "held": status.is_some_and(|status| !status["debug_hold"].is_null()),
            "installed": installed,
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

/// `controllerConnect`: the checks of a Connect, then the window's connection.
pub(super) fn connect(state: &ServerState, argument: Value) -> Result<Value, String> {
    let args: ConnectArgs = decode(argument)?;
    let _one = state.controller.command.try_lock().ok_or(texts::BUSY)?;
    let (endpoint, status) = match authenticate(&args, &Network) {
        Ok(answered) => answered,
        Err(failed) => return Ok(failed),
    };
    let runtime_id = non_blank(status["runtime_id"].as_str()).unwrap_or_default();
    *state.controller.connection.write() = Some(Connection {
        id: state.controller.next_id(),
        endpoint,
        runtime_id,
        auth_token: non_blank(args.auth_token.as_deref()),
    });
    Ok(json!({ "ok": true, "outcome": "connected" }))
}

/// `controllerDisconnect`: ends the window's connection.
pub(super) fn disconnect(state: &ServerState) -> Value {
    state.controller.connection.write().take();
    json!({ "ok": true })
}

/// `controller`: the bar of the selected target.
pub(super) fn answer(state: &ServerState, argument: Value) -> Result<Value, String> {
    let target: Target = decode(argument)?;
    let observed = observe(state, &target)?;
    let bar = bar(&facts(&target, &observed));
    Ok(json!({ "ok": true, "bar": bar, "expected": observed.expected() }))
}

/// `controllerAct`: the chosen control's request, after the target is read again.
pub(super) fn act(state: &ServerState, argument: Value) -> Result<Value, String> {
    let args: ActArgs = decode(argument)?;
    let _one = state.controller.command.try_lock().ok_or(texts::BUSY)?;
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
    match send(
        &endpoint,
        token.as_deref(),
        request.kind,
        request.params.clone(),
        ACT_TIMEOUT,
    ) {
        Outcome::Result(_) => Ok(json!({ "ok": true, "message": texts::done(control.id) })),
        Outcome::Refused { error, .. } => Err(texts::refused(&error)),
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
    if observed.expected() != *expected {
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
        process: process(target.process.as_deref()),
        connected: observed.connected,
        status: observed.status.as_ref(),
        installed: observed.installed.clone(),
        debugging: target.debugging,
        saved_change: target.saved_change,
        project: target.project.trim(),
        unsaved: target.unsaved,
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
    }
}

/// Reads the target's `status` and, for a connected runtime, `program.active`. A connected
/// runtime that does not answer `status`, or answers with another `runtime_id`, loses the
/// connection: the bar then offers Connect again.
fn observe(state: &ServerState, target: &Target) -> Result<Observed, String> {
    let owner = owner(target.owner.trim())?;
    let Reach { endpoint, token } = reach(state, target);
    let read = |kind: &str| match &endpoint {
        Some(endpoint) => match send(endpoint, token.as_deref(), kind, None, READ_TIMEOUT) {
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
    };
    match owner {
        Owner::Session => {
            let connection = state.controller.connection.read().clone();
            let Some(connection) = connection
                .filter(|connection| endpoint.as_deref() == Some(connection.endpoint.as_str()))
            else {
                return Ok(observed);
            };
            let status = read("status").filter(|status| {
                status["runtime_id"].as_str().unwrap_or_default().trim() == connection.runtime_id
            });
            let Some(status) = status else {
                state.controller.lose(connection.id);
                return Ok(observed);
            };
            observed.connected = true;
            let active = read("program.active");
            observed.installed =
                Installed::read(active.as_ref().and_then(|reply| reply.get("active")));
            observed.status = Some(status);
        }
        Owner::Simulator | Owner::Managed => {
            if process(target.process.as_deref()) == Process::Running {
                observed.status = read("status");
            }
        }
    }
    Ok(observed)
}
