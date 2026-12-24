//! The speed row (specification 25 §6.1; specification 35, B9.2), as the owner approved it on 14
//! December 2026: `Simulation speed` with the speed as a button, or with the step that makes the
//! speed changeable (`Connect first`, `Download first`, `Start first`, `1× · Paused`).

use serde_json::{json, Value};

use super::super::download::Devices;
use super::super::{bar, Absent, Facts, Gate, Installed, Owner, Process, TargetKind};
use super::{speed_request, SpeedRow};

fn status(state: &str, role: &str) -> Value {
    json!({
        "state": state,
        "access": { "role": role },
        "program_control": "keeps_control",
        "debug_enabled": true,
        "debug_hold": null,
        "fault": null,
        "runtime_id": "runtime-1",
        "simulation_enabled": true,
        "simulated": true,
        "simulation_time_scale": 1,
        "simulation_speed_text": "",
    })
}

fn facts(owner: Owner, status: Option<&Value>, installed: Installed) -> Facts<'_> {
    Facts {
        owner,
        name: "Sorting Conveyor",
        endpoint: Some("tcp://127.0.0.1:9129"),
        process: Process::Unavailable,
        connected: owner == Owner::Session && status.is_some(),
        status,
        installed,
        debugging: false,
        saved_change: false,
        project: "Sorting Conveyor",
        unsaved: 0,
        devices: Devices::default(),
        gate: Gate::default(),
        absent: None,
        failure: None,
        kind: TargetKind::Runtime,
    }
}

fn program() -> Installed {
    Installed::Program {
        sequence: 3,
        sha256: "0123456789abcdef0123".to_owned(),
    }
}

fn row(text: Option<&str>, scale: Option<u32>, reason: Option<&str>) -> SpeedRow {
    SpeedRow {
        text: text.map(str::to_owned),
        scale,
        reason: reason.map(str::to_owned),
    }
}

#[test]
fn a_connected_runtime_shows_the_step_that_makes_its_speed_changeable() {
    // Catches a speed row that hides itself, or offers a speed change, before the runtime runs a
    // program: the approved bar says `Connect first`, `Download first` and `Start first`.
    let none = facts(Owner::Session, None, Installed::Unknown);
    assert_eq!(
        bar(&none).speed,
        Some(row(None, None, Some("Connect first")))
    );
    let absent = Facts {
        absent: Some(Absent {
            state: "Not reachable",
            reason: "The runtime does not answer.",
        }),
        ..facts(Owner::Session, None, Installed::Unknown)
    };
    assert_eq!(
        bar(&absent).speed,
        Some(row(None, None, Some("Connect first")))
    );
    let stopped = status("stopped", "admin");
    assert_eq!(
        bar(&facts(Owner::Session, Some(&stopped), Installed::Empty)).speed,
        Some(row(None, None, Some("Download first")))
    );
    assert_eq!(
        bar(&facts(Owner::Session, Some(&stopped), program())).speed,
        Some(row(None, None, Some("Start first")))
    );
}

#[test]
fn a_running_simulation_shows_its_speed_as_the_button() {
    // Catches the runtime's own words shown as they come (`×5`), a blank speed at 1×, where the
    // runtime gives no words, and a speed that is not a button while the program runs.
    let mut running = status("running", "engineer");
    assert_eq!(
        bar(&facts(Owner::Session, Some(&running), program())).speed,
        Some(row(Some("1×"), Some(1), None))
    );
    running["simulation_time_scale"] = json!(5);
    running["simulation_speed_text"] = json!("×5");
    assert_eq!(
        bar(&facts(Owner::Session, Some(&running), program())).speed,
        Some(row(Some("5×"), Some(5), None))
    );
    running["simulation_speed_text"] = json!("×3.2 of ×5");
    assert_eq!(
        bar(&facts(Owner::Session, Some(&running), program())).speed,
        Some(row(Some("3.2× of 5×"), Some(5), None)),
        "a runtime that falls behind says how fast it runs"
    );
}

#[test]
fn a_paused_program_or_a_viewer_keeps_the_speed_but_cannot_change_it() {
    // Catches a speed change offered while a debugger holds the scan (the approved `1× · Paused`)
    // and one offered to a connection whose role the runtime would refuse.
    let mut held = status("paused", "admin");
    held["debug_hold"] = json!({ "reason": "breakpoint" });
    assert_eq!(
        bar(&facts(Owner::Session, Some(&held), program())).speed,
        Some(row(Some("1×"), Some(1), Some("Paused")))
    );
    let faulted = status("faulted", "admin");
    assert_eq!(
        bar(&facts(Owner::Session, Some(&faulted), program())).speed,
        Some(row(Some("1×"), Some(1), Some("Faulted")))
    );
    let viewer = status("running", "viewer");
    assert_eq!(
        bar(&facts(Owner::Session, Some(&viewer), program())).speed,
        Some(row(Some("1×"), Some(1), Some("Engineer access required")))
    );
}

#[test]
fn a_real_clock_or_real_io_runs_in_real_time_only() {
    // Catches a speed change offered for a physical PLC or for real I/O under a simulated clock,
    // and a guessed speed for a runtime that reports none.
    let mut physical = status("running", "admin");
    physical["simulation_enabled"] = json!(false);
    assert_eq!(
        bar(&facts(Owner::Session, Some(&physical), program())).speed,
        Some(row(Some("1×"), Some(1), Some("Real time only")))
    );
    let mut real_io = status("running", "admin");
    real_io["simulated"] = json!(false);
    assert_eq!(
        bar(&facts(Owner::Session, Some(&real_io), program())).speed,
        Some(row(Some("1×"), Some(1), Some("Real time only")))
    );
    let mut unknown = status("running", "admin");
    unknown["simulation_time_scale"] = Value::Null;
    assert_eq!(
        bar(&facts(Owner::Session, Some(&unknown), program())).speed,
        Some(row(None, None, Some("Speed unavailable")))
    );
}

#[test]
fn the_simulator_always_changes_its_speed() {
    // Catches a Simulator without its speed row, or one whose speed cannot change while it does
    // not run: the change is saved for its next start. Its speed then is the project's saved
    // speed, which the language server reads, so the row has no words of its own.
    let stopped = Facts {
        process: Process::Stopped,
        ..facts(Owner::Simulator, None, Installed::Unknown)
    };
    assert_eq!(bar(&stopped).speed, Some(row(None, None, None)));
    let mut running = status("running", "admin");
    running["simulation_time_scale"] = json!(2);
    running["simulation_speed_text"] = json!("×2");
    let running = Facts {
        process: Process::Running,
        ..facts(Owner::Simulator, Some(&running), Installed::Unknown)
    };
    assert_eq!(bar(&running).speed, Some(row(Some("2×"), Some(2), None)));
    let mut physical = status("running", "admin");
    physical["simulation_enabled"] = json!(false);
    let managed = Facts {
        process: Process::Running,
        ..facts(Owner::Managed, Some(&physical), Installed::Unknown)
    };
    assert_eq!(
        bar(&managed).speed,
        None,
        "a launched runtime with a real clock has no speed row"
    );
}

#[test]
fn the_speed_request_sets_the_simulated_clock() {
    // Catches a speed sent under another key, which the runtime would refuse or ignore.
    let request = speed_request(5);
    assert_eq!(request.kind, "config.set");
    assert_eq!(request.params, Some(json!({ "simulation.time_scale": 5 })));
}
