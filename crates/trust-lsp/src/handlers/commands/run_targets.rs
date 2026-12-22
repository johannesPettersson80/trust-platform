//! The run targets of the extension and its requests to runtimes (specification 25 §4, §5.1,
//! §6.4 and §6.5; specification 35 A2). The extension sends what it holds (its settings, the debug
//! session's configuration, the lifecycle snapshot, the user's choice) and shows what these
//! commands answer; every rule about a target is here.
//!
//! - `trust-lsp.runtimeRequest` `{ action: "request" | "probe", endpoint, … }`: one control request
//!   to a runtime, its answer decoded, or whether the runtime's control endpoint accepts a
//!   connection (runtime protocol annex E0.1).
//! - `trust-lsp.runTargets` `{ action, … }`: the status of the configured target (§5.1), the
//!   sidebar's run targets and the selected one's action (§5.1, §6.1), what selecting a target
//!   does to the runtime settings and what Stop does without a session (§5.1), the managed
//!   runtimes of a fleet root (§6.5), the status
//!   that Live Values shows with the operations the session may use (§4.1, §4.2), the speed that a
//!   simulated runtime reports (specification 35 B9.2), the outcome of a Connect (§5.1, §6.4),
//!   the kind of a lifecycle failure (§5.10), what Live Values says when it has no session to read
//!   (§4.4) and the run target that the HMI Builder's Live mode and Deploy talk to (specification
//!   39 §11 item 6).
//! - `trust-lsp.runTargets` `{ action: "controller" | "controllerConnect" | "controllerAccept" |
//!   "controllerDisconnect" | "controllerAct" | "controllerDeploy" | "controllerSpeed", … }`: the
//!   controller bar of the selected target, the window's staged and accepted connection, the
//!   bar's checked control requests, Download and Online Change, and the speed of a runtime
//!   that the window connects to (§6.1).
//! - `trust-lsp.runTargets` `{ action: "liveIo" | "liveIoAct" | "runningValues", … }`: Live Values
//!   read, written, forced and released, and a source's running values (specification 14 §7.1.3),
//!   over the window's connection, without a debug session (§4.1).
//!
//! Each answer is an object with `ok`; a refused request answers `ok: false` and an `error` text.

use serde::de::DeserializeOwned;
use serde_json::{json, Value};

use super::{live_io, running_values, runtime_controller};
use crate::state::ServerState;

pub(super) mod connect;
mod endpoint;
mod hmi_target;
mod live_values;
mod managed;
mod project_name;
// One control request to a runtime; HMI Deploy asks its runtime's topology through it.
pub(super) mod request;
mod selection;
pub(super) use selection::is_project_runtime;
mod simulator_lifecycle;
mod target;
mod unavailable;

/// One control request to a runtime, or a probe of its endpoint.
pub const RUNTIME_REQUEST_COMMAND: &str = "trust-lsp.runtimeRequest";
/// The run targets and their rules.
pub const RUN_TARGETS_COMMAND: &str = "trust-lsp.runTargets";

/// The run-target commands, in the order the server advertises them. Each name is one camel-case
/// segment after `trust-lsp.`, so it never collides with an extension command.
pub const RUN_TARGET_COMMANDS: [&str; 2] = [RUNTIME_REQUEST_COMMAND, RUN_TARGETS_COMMAND];

/// Whether `command` is a run-target command.
pub(super) fn is_command(command: &str) -> bool {
    RUN_TARGET_COMMANDS.contains(&command)
}

/// The answer of the run-target command `command` to `arguments` (one object).
pub(super) fn execute(state: &ServerState, command: &str, arguments: Vec<Value>) -> Value {
    let Ok([argument]) = <[Value; 1]>::try_from(arguments) else {
        return refused(&format!("{command} expects one argument object."));
    };
    if !argument.is_object() {
        return refused(&format!("{command} expects one argument object."));
    }
    let answer = match command {
        RUNTIME_REQUEST_COMMAND => request::answer(argument),
        RUN_TARGETS_COMMAND => run_targets(state, argument),
        _ => Err(format!("{command} is not a run-target command.")),
    };
    answer.unwrap_or_else(|message| refused(&message))
}

/// `trust-lsp.runTargets` by its `action`.
fn run_targets(state: &ServerState, argument: Value) -> Result<Value, String> {
    let action = argument
        .get("action")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    match action.as_str() {
        "target" => target::answer(argument),
        "selection" => selection::answer(argument, &state.devices.runtime_names()),
        "simulatorLifecycle" => simulator_lifecycle::answer(argument),
        "select" => selection::select(argument),
        "stop" => selection::stop(argument),
        "hmiTarget" => hmi_target::answer(argument),
        "managed"
        | "managedLifecycle"
        | "managedLogs"
        | "managedStopEndsSession"
        | "simulatorChecked" => managed::answer(&state.devices, &action, argument),
        "liveValues" | "speed" => live_values::answer(state, &action, argument),
        "liveIo" => live_io::read(state, argument),
        "liveIoAct" => live_io::act(state, argument),
        "runningValues" => running_values::read(state, argument),
        "connect" | "failure" => connect::answer(state, &action, argument),
        "controller" => runtime_controller::answer(state, argument),
        "controllerConnect" => runtime_controller::stage(state, argument),
        "controllerAccept" => runtime_controller::accept(state, argument),
        "controllerDisconnect" => Ok(runtime_controller::disconnect(state, &argument)),
        "controllerInspector" => runtime_controller::inspector::prepare(state, argument),
        "controllerInspectorAccept" => runtime_controller::inspector::accept(state, argument),
        "controllerAct" => runtime_controller::act(state, argument),
        "controllerDeploy" => runtime_controller::deploy(state, argument),
        "controllerSpeed" => runtime_controller::speed(state, argument),
        "unavailable" => unavailable::answer(state, argument),
        "" => Err("trust-lsp.runTargets needs an action.".to_owned()),
        other => Err(format!("trust-lsp.runTargets has no action {other}.")),
    }
}

/// The arguments of a command, decoded into `T`.
pub(super) fn decode<T: DeserializeOwned>(argument: Value) -> Result<T, String> {
    serde_json::from_value(argument).map_err(|error| format!("Invalid arguments: {error}."))
}

/// A refused request.
fn refused(message: &str) -> Value {
    json!({ "ok": false, "error": message })
}

/// `value` trimmed, `None` when nothing is left.
pub(super) fn non_blank(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

#[cfg(test)]
pub(super) mod fake_runtime;
#[cfg(test)]
mod tests;
