//! The bar's controls as the panel of Devices & Connections offers them for any runtime that
//! answered (specification 25 §5.12 and §6.1), so that the panel and the bar are one rule set.

use serde_json::{json, Value};

use super::download::Devices;
use super::{
    debug, download, online_change, restart, start, stop, Control, Facts, Gate, Installed, Owner,
    Phase, Process, TargetKind,
};
use crate::view::status::{ProgramState, RuntimeStatus};

/// The controls of a runtime that answered `status`, as Devices & Connections offers them.
#[derive(Debug, Clone)]
pub(crate) struct ProgramBar {
    /// `Start`, or `Resume` of a paused program.
    pub(crate) start: Control,
    /// `Stop` of the program.
    pub(crate) stop: Control,
    /// Whether the program can be restarted, and why not.
    pub(crate) restart: Control,
    /// The install of the saved project.
    pub(crate) download: Control,
    /// The change of the running program.
    pub(crate) online_change: Control,
    /// The attach of a debug session.
    pub(crate) debug: Control,
    /// The state that the controls were decided from.
    pub(crate) expected: Value,
}

/// The bar's controls of a runtime that the extension does not launch and that answered `status`
/// with its endpoint's credential (specification 25 §5.1), decided from that answer as the bar
/// decides them for a connected runtime. A stopped runtime's `program.active` distinguishes a
/// program that can start from an empty store. `debugging` says whether a debug session of the
/// window is attached to it.
#[must_use]
pub(crate) fn program_bar(name: &str, status: &RuntimeStatus, debugging: bool) -> ProgramBar {
    let facts = Facts {
        owner: Owner::Session,
        name,
        endpoint: None,
        process: Process::Unavailable,
        connected: true,
        status: None,
        installed: status.installed.clone(),
        debugging,
        saved_change: false,
        project: "",
        unsaved: 0,
        devices: Devices::default(),
        gate: Gate::default(),
        absent: None,
        failure: None,
        kind: TargetKind::Runtime,
    };
    let phase = Phase::of(&facts, Some(status));
    ProgramBar {
        start: start(&facts, phase, Some(status)),
        stop: stop(&facts, phase, Some(status)),
        restart: restart(&facts, phase, Some(status)),
        download: download(&facts, phase, Some(status)),
        online_change: online_change(&facts, phase, Some(status)),
        debug: debug(&facts, phase, Some(status)),
        expected: program_expected(status),
    }
}

/// A control acts only while the runtime reports the same controller, state, hold and installed
/// program.
#[must_use]
pub(crate) fn program_expected(status: &RuntimeStatus) -> Value {
    let mut expected = json!({
        "state": status.state.map(ProgramState::word),
        "held": status.hold.is_some(),
    });
    if let Some(runtime_id) = &status.runtime_id {
        expected["runtimeId"] = json!(runtime_id);
    }
    if status.installed != Installed::Unknown {
        expected["installed"] = status.installed.identity();
    }
    expected
}
