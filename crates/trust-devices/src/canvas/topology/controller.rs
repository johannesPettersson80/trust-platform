//! The sidebar controller's current view projected onto the active canvas inspector
//! (specification 25 §5.1, §5.12, §5.15 and §6.1). The extension host passes the Rust-generated
//! controller bar and expected identity; the canvas uses the bar's own controls, labels, reasons
//! and status line instead of deciding them again. No credential or confirmation crosses this
//! projection.

use serde::Deserialize;

use super::{Answer, CanvasTopologyRequest};
use crate::canvas::controls::RuntimeNodeControl;
use crate::inputs::Facts;
use crate::texts::connections as connection_texts;
use crate::texts::controller as controller_texts;
use crate::texts::graph as texts;
use crate::topology::{Runtime, RuntimeOrigin};
use crate::view::lifecycle::Owner;
use crate::view::status::{ProgramControl, RuntimeStatus};
use crate::view::types::Row;

/// The top-level `controller` field of `trust-lsp.devicesTopology`: the extension's
/// `controllerModel.current()` answer, with only the fields the projection needs.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CanvasController {
    /// The selected target's control endpoint.
    pub endpoint: String,
    /// What the controller bar was drawn from.
    pub expected: ControllerExpected,
    /// The Rust-generated controller bar.
    pub bar: Option<ControllerBar>,
}

/// The identity facts of the controller bar that the projection checks against the canvas's own
/// runtime status.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ControllerExpected {
    /// Whether the extension window holds a connection to the runtime.
    pub connected: bool,
    /// The `runtime_id` that the bar was drawn for, when the runtime reports one.
    pub runtime_id: Option<String>,
}

/// The parts of the controller bar the runtime inspector uses.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ControllerBar {
    pub(crate) transition: Option<crate::controller::Transition>,
    /// `Start`, or `Resume` while the program is paused.
    pub start: ControllerControl,
    /// `Stop`.
    pub stop: ControllerControl,
    /// `Debug`, or `End Debug` while a debug session is attached.
    pub debug: ControllerControl,
    /// The bar's status line, such as `Connected · Running`.
    pub line: String,
}

/// One control of the controller bar, with its lowercase action id, Rust-supplied label, enabled
/// state and disabled reason.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ControllerControl {
    /// The action id: `start`, `resume`, `stop`, `debug` or `endDebug`.
    pub id: String,
    /// The label the sidebar shows.
    pub label: String,
    /// Whether the control is available.
    pub enabled: bool,
    /// Why the control is disabled.
    pub reason: Option<String>,
}

/// A projection only describes one endpoint. A reused address must not inherit the
/// previous controller's connection, permissions or debugger.
pub(in crate::canvas) fn resolve(request: &CanvasTopologyRequest) -> Option<&CanvasController> {
    let controller = request.controller.as_ref()?;
    let endpoint = controller.endpoint.trim();
    if endpoint.is_empty()
        || request.simulator_endpoint.as_deref().map(str::trim) == Some(endpoint)
        || request
            .managed
            .iter()
            .any(|m| m.control_endpoint.trim() == endpoint)
    {
        return None;
    }
    let report = request
        .primary
        .iter()
        .chain(&request.peers)
        .find(|r| r.endpoint.trim() == endpoint)?;
    let Answer::Ok(value) = report.control_status.as_ref()? else {
        return None;
    };
    let expected = &controller.expected;
    // Before Connect there is no verified identity. This projection can only disable actions.
    if expected.connected {
        let actual = RuntimeStatus::read(value);
        let id = expected
            .runtime_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if actual.runtime_id.as_deref() != id {
            return None;
        }
    }
    Some(controller)
}

/// Only a matched connection can mark its own runtime card as changing state.
pub(in crate::canvas) fn transition(
    controller: Option<&CanvasController>,
    runtime: &Runtime,
    endpoint: Option<&str>,
) -> Option<crate::controller::Transition> {
    let controller = controller?;
    if runtime.attached
        && controller.expected.connected
        && endpoint == Some(controller.endpoint.trim())
    {
        controller.bar.as_ref()?.transition
    } else {
        None
    }
}

fn button(
    action: &'static str,
    label: &str,
    enabled: bool,
    reason: Option<&str>,
) -> RuntimeNodeControl {
    RuntimeNodeControl {
        action,
        label: label.to_owned(),
        kind: "controller",
        enabled,
        reason: reason.map(str::to_owned),
    }
}

impl ControllerControl {
    fn button(&self, allowed: &[&'static str], connected: bool) -> Option<RuntimeNodeControl> {
        let action = allowed.iter().copied().find(|action| *action == self.id)?;
        let reason = self
            .reason
            .as_deref()
            .or_else(|| (!connected).then_some(controller_texts::CONNECT_FIRST));
        Some(button(
            action,
            &self.label,
            connected && self.enabled,
            reason,
        ))
    }
}

/// Display the bar's decisions on the corresponding live runtime. The simulator,
/// managed runtimes and offline project keep their own lifecycle controls.
pub(in crate::canvas) fn project_node(
    controller: Option<&CanvasController>,
    runtime: &Runtime,
    owner: Owner<'_>,
    endpoint: Option<&str>,
    facts: &Facts,
    controls: &mut Vec<RuntimeNodeControl>,
    summary: &mut Vec<Row>,
) {
    if owner != Owner::Session
        || runtime.managed.is_some()
        || matches!(
            runtime.origin,
            RuntimeOrigin::Simulator | RuntimeOrigin::SimulatorFallback
        )
        || (facts.separate_project && runtime.origin == RuntimeOrigin::Configured)
    {
        return;
    }
    let Some(endpoint) = endpoint else { return };
    let Some(status) = facts.statuses.get(endpoint) else {
        return;
    };
    let keeps_control = status.program_control == ProgramControl::KeepsControl;
    let selected = controller.filter(|c| c.endpoint.trim() == endpoint);
    let Some(bar) = selected.and_then(|c| c.bar.as_ref()) else {
        if keeps_control && !runtime.attached {
            let why = Some(controller_texts::CONNECT_FIRST);
            controls.push(button("start", controller_texts::START, false, why));
            controls.push(button("stop", controller_texts::STOP, false, why));
        }
        return;
    };
    let connected = runtime.attached && selected.is_some_and(|c| c.expected.connected);
    if keeps_control {
        controls.extend(bar.start.button(&["start", "resume"], connected));
        controls.extend(bar.stop.button(&["stop"], connected));
    }
    controls.extend(bar.debug.button(&["debug", "endDebug"], connected));
    controls.push(button(
        "liveValues",
        texts::LIVE_VALUES,
        connected,
        (!connected).then_some(texts::LIVE_VALUES_CONNECT),
    ));
    if bar.line.is_empty() {
        return;
    }
    if connected && let Some(row) = summary.iter_mut().find(|row| row.label == texts::ROW_STATE) {
        row.value.clone_from(&bar.line);
    } else if !summary.iter().any(|row| row.value == bar.line) {
        summary.push(Row {
            label: connection_texts::ROW_CONNECTION.to_owned(),
            value: bar.line.clone(),
            tone: None,
            wide: false,
            copy: None,
        });
    }
}

#[cfg(test)]
#[path = "controller_tests.rs"]
mod tests;
