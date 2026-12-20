//! The controls of a runtime node of the canvas (specification 25 §5.5): which ones it offers, the
//! primary one first, and whether each can run now.

use serde::Serialize;

/// One control a runtime node offers (specification 25 §5.5 and §5.12): the message the canvas
/// sends, its Rust-supplied label, its kind, whether it can run now and, when disabled, why not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RuntimeNodeControl {
    /// `startLocalSimulator`, `stopLocalSimulator`, `managedStart`, `managedStop`,
    /// `runtimeConnect`, `runtimeDisconnect`, `setAuthToken`, `setAsRunTarget`, `openRuntimeLogs`,
    /// `openRuntimeSettings`, `none` for a control that shows progress only, or for the controller
    /// projection `start`, `resume`, `stop`, `debug`, `endDebug` and `liveValues`.
    pub action: &'static str,
    /// The button's text, as the Rust decision supplies it.
    pub label: String,
    /// `primary`, `secondary` or `controller`.
    pub kind: &'static str,
    /// Whether it can run now.
    pub enabled: bool,
    /// Why it is disabled, when it is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// Whose process a runtime node stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NodeOwner {
    /// The extension's own simulator, which the extension starts and stops.
    Simulator,
    /// A runtime this computer manages (`fleet.toml`), started and stopped through its fleet.
    Managed,
    /// Any other runtime: the extension owns only its session.
    Session,
}

/// What decides a runtime node's controls.
pub(super) struct NodeFacts<'a> {
    /// Whose process the node stands for.
    pub(super) owner: NodeOwner,
    /// Its health word.
    pub(super) health: &'a str,
    /// Whether the extension holds a session to it.
    pub(super) attached: bool,
    /// The control endpoint it is reached through.
    pub(super) control_endpoint: Option<&'a str>,
    /// Whether its last Connect needs a token: none was given or the one given was refused.
    pub(super) auth_token_required: bool,
}

/// The controls of a runtime node (specification 25 §5.5), the primary one first. A runtime whose
/// process the extension owns, its simulator or a managed runtime, is started and stopped; any
/// other runtime keeps its Connect/Disconnect session control here, never a remote process stop.
/// Its `keeps_control` program controls, Debug and Live Values come from the controller bar
/// projection (`canvas::topology::controller`) as `controller` controls. A Connect that needs a
/// token makes Set auth token the primary control, with Connect kept as the retry. Every node can
/// be set as the run target and opens its settings; logs exist for the simulator and managed
/// runtimes.
pub(super) fn runtime_controls(node: &NodeFacts<'_>) -> Vec<RuntimeNodeControl> {
    let control = |action, label: &str, kind, enabled| RuntimeNodeControl {
        action,
        label: label.to_owned(),
        kind,
        enabled,
        reason: None,
    };
    let primary = if node.owner == NodeOwner::Managed {
        match node.health {
            "connected" => control("managedStop", "Stop", "primary", true),
            "stopped" => control("managedStart", "Start", "primary", true),
            "pending" => control("none", "Updating…", "primary", false),
            _ => control("managedStart", "Start", "primary", false),
        }
    } else if node.owner == NodeOwner::Simulator {
        match node.health {
            "pending" => control("none", "Starting…", "primary", false),
            "connected" => control("stopLocalSimulator", "Stop", "primary", true),
            _ => control("startLocalSimulator", "Start", "primary", true),
        }
    } else if node.attached {
        control("runtimeDisconnect", "Disconnect", "primary", true)
    } else if node.auth_token_required && node.control_endpoint.is_some() {
        control("setAuthToken", "Set auth token", "primary", true)
    } else {
        control(
            "runtimeConnect",
            "Connect",
            "primary",
            node.control_endpoint.is_some(),
        )
    };
    let mut controls = Vec::new();
    if node.auth_token_required && node.control_endpoint.is_some() {
        controls.push(if primary.action == "setAuthToken" {
            control("runtimeConnect", "Connect", "secondary", true)
        } else {
            control("setAuthToken", "Set auth token", "secondary", true)
        });
    }
    controls.insert(0, primary);
    controls.push(control(
        "setAsRunTarget",
        "Set as run target",
        "secondary",
        true,
    ));
    if node.owner != NodeOwner::Session {
        controls.push(control("openRuntimeLogs", "Logs", "secondary", true));
    }
    controls.push(control(
        "openRuntimeSettings",
        "Settings",
        "secondary",
        true,
    ));
    controls
}

#[cfg(test)]
#[path = "fleet_controls_tests.rs"]
mod controls_tests;
