//! The controller bar against the table of specification 25 §6.1. Every expected word comes from
//! that section, written out by hand.

use serde_json::{json, Value};

use super::{
    bar, Absent, Bar, Control, Facts, Gate, Installed, Owner, Process, Request, TargetKind, Tone,
};

const NAME: &str = "Line 3";
const PROJECT: &str = "Bottling";
/// The endpoint of the connected runtime, on another computer.
const ENDPOINT: &str = "tcp://10.0.0.7:9000";

/// A `status` answer of a truST runtime that keeps control after Stop.
fn status(state: &str, role: &str) -> Value {
    json!({
        "state": state,
        "access": { "role": role },
        "program_control": "keeps_control",
        "debug_enabled": true,
        "debug_hold": null,
        "fault": null,
        "runtime_id": "runtime-1",
        "simulation_enabled": false,
    })
}

fn session(status: &Value, installed: Installed) -> Facts<'_> {
    Facts {
        owner: Owner::Session,
        name: NAME,
        endpoint: Some(ENDPOINT),
        process: Process::Unavailable,
        connected: true,
        status: Some(status),
        installed,
        debugging: false,
        saved_change: false,
        project: PROJECT,
        unsaved: 0,
        gate: Gate::default(),
        absent: None,
        failure: None,
        kind: TargetKind::Runtime,
    }
}

fn installed() -> Installed {
    Installed::Program {
        sequence: 3,
        sha256: "0123456789abcdef0123".to_owned(),
    }
}

fn request(kind: &'static str, params: Option<Value>) -> Request {
    Request { kind, params }
}

fn reason(control: &Control) -> &str {
    assert!(!control.enabled, "{} should be disabled", control.id);
    control.reason.as_deref().unwrap_or_default()
}

fn program_controls(bar: &Bar) -> [&Control; 6] {
    [
        &bar.start,
        &bar.stop,
        &bar.restart,
        &bar.download,
        &bar.online_change,
        &bar.debug,
    ]
}

#[test]
fn a_runtime_known_not_to_answer_waits_before_connect() {
    // Catches a bar that offers Connect, or says only "Not connected", for a runtime whose probe
    // failed or for the project's own runtime that is not running (specification 25 §5.1 and
    // §6.1): Connect is disabled with the reason, which the next-step line repeats, and the dot is
    // red for a target that does not answer. A runtime that is connected is read, whatever the
    // probe said before.
    let absent = Absent {
        state: "Not reachable",
        reason: "Not reachable — open Devices & Connections to start or diagnose this runtime.",
    };
    let facts = Facts {
        connected: false,
        status: None,
        absent: Some(absent),
        ..session(&Value::Null, Installed::Unknown)
    };
    let waiting = bar(&facts);
    assert_eq!(waiting.state, "Not reachable");
    assert_eq!(waiting.tone, Tone::Faulted);
    let connect = waiting.session.as_ref().expect("Connect");
    assert_eq!(connect.id, "connect");
    assert_eq!(reason(connect), absent.reason);
    assert!(!connect.primary);
    assert_eq!(waiting.next.as_deref(), Some(absent.reason));
    let read = status("running", "admin");
    let connected = bar(&Facts {
        absent: Some(absent),
        ..session(&read, installed())
    });
    assert_eq!(connected.state, "Running");
    assert_eq!(connected.tone, Tone::Running);
    assert_eq!(
        connected.session.as_ref().map(|control| control.id),
        Some("disconnect")
    );
}

#[test]
fn a_runtime_without_a_connection_offers_only_connect() {
    // Catches a bar that lets a control act on a runtime the extension holds no session to.
    let facts = Facts {
        connected: false,
        status: None,
        ..session(&Value::Null, Installed::Unknown)
    };
    let bar = bar(&facts);
    assert_eq!(bar.state, "Not connected");
    assert_eq!(bar.tone, Tone::Neutral);
    let connect = bar.session.as_ref().expect("a session control");
    assert_eq!((connect.id, connect.label), ("connect", "Connect"));
    assert!(connect.enabled && connect.primary);
    for control in program_controls(&bar) {
        assert_eq!(reason(control), "Connect to the target first.");
    }
    assert_eq!(
        bar.next.as_deref(),
        Some("Connect to see the program's state and control it.")
    );
}

#[test]
fn start_of_a_stopped_program_is_a_warm_restart() {
    // Catches a cold Start, which resets RETAIN at every Stop and Start (decision D1), and a
    // Start that is not the filled-primary control of a stopped program.
    let answer = status("stopped", "admin");
    let bar = bar(&session(&answer, installed()));
    assert_eq!(bar.state, "Stopped");
    assert_eq!(bar.session.as_ref().map(|c| c.id), Some("disconnect"));
    assert!(bar.start.enabled && bar.start.primary);
    assert_eq!(
        bar.start.request,
        Some(request("restart", Some(json!({ "mode": "warm" }))))
    );
    assert_eq!(bar.start.confirm, None, "Start asks nothing");
    assert_eq!(reason(&bar.stop), "The program is stopped.");
    assert!(bar.download.enabled);
    assert_eq!(bar.download.request, Some(request("program.install", None)));
    assert_eq!(
        reason(&bar.online_change),
        "The program is stopped. Download installs a program."
    );
    assert_eq!(reason(&bar.debug), "Start the program before you debug it.");
    assert_eq!(
        bar.next.as_deref(),
        Some("Start runs installed program #3 (0123456789ab).")
    );
}

#[test]
fn a_running_program_offers_stop_restart_online_change_and_debug() {
    // Catches a Stop without its confirmation, a Download offered while the program runs (an
    // install is refused unless the program is stopped, specification 34 §11.2), and a Restart
    // menu without the cold restart.
    let answer = status("running", "admin");
    let bar = bar(&session(&answer, installed()));
    assert_eq!((bar.state.as_str(), bar.tone), ("Running", Tone::Running));
    assert_eq!(reason(&bar.start), "The program is running.");
    assert_eq!(bar.stop.request, Some(request("shutdown", None)));
    assert_eq!(
        bar.stop.confirm.as_deref(),
        Some("Stop the program on Line 3? Its outputs take their stop state.")
    );
    assert!(bar.restart.enabled);
    let items: Vec<_> = bar
        .restart
        .items
        .iter()
        .map(|item| {
            (
                item.id,
                item.label,
                item.request.clone(),
                item.confirm.clone(),
            )
        })
        .collect();
    assert_eq!(
        items,
        vec![
            (
                "warmRestart",
                "Warm restart",
                Some(request("restart", Some(json!({ "mode": "warm" })))),
                Some(
                    "Restart the program on Line 3 warm? The RETAIN variables keep their values; \
                     every other variable takes its initial value."
                        .to_owned()
                ),
            ),
            (
                "coldRestart",
                "Cold restart",
                Some(request("restart", Some(json!({ "mode": "cold" })))),
                Some(
                    "Restart the program on Line 3 cold? Every variable, RETAIN included, takes \
                     its initial value."
                        .to_owned()
                ),
            ),
        ]
    );
    assert_eq!(
        reason(&bar.download),
        "Stop the program to download, or change it with Online Change."
    );
    assert_eq!(
        bar.online_change.request,
        Some(request("bytecode.reload", None))
    );
    assert!(bar.debug.enabled);
    assert_eq!(bar.debug.id, "debug");
    assert_eq!(bar.next, None);
    assert!(program_controls(&bar)
        .iter()
        .all(|control| !control.primary));
}

#[test]
fn a_paused_program_offers_resume_in_starts_place() {
    // Catches a paused program that offers only Stop, so that the user cannot continue it
    // without a debugger.
    let answer = status("paused", "operator");
    let bar = bar(&session(&answer, installed()));
    assert_eq!((bar.state.as_str(), bar.tone), ("Paused", Tone::Paused));
    assert_eq!((bar.start.id, bar.start.label), ("resume", "Resume"));
    assert!(bar.start.enabled && bar.start.primary);
    assert_eq!(bar.start.request, Some(request("resume", None)));
}

#[test]
fn a_debugger_hold_leaves_resume_to_the_debug_toolbar() {
    // Catches a second way to continue a held scan beside VS Code's debug toolbar, and an Online
    // Change offered while the debugger holds the scan.
    let mut answer = status("paused", "admin");
    answer["debug_hold"] = json!({ "reason": "breakpoint" });
    let facts = Facts {
        debugging: true,
        ..session(&answer, installed())
    };
    let bar = bar(&facts);
    assert_eq!(bar.state, "Paused in the debugger · Debugging");
    assert_eq!(bar.start.id, "resume");
    assert_eq!(
        reason(&bar.start),
        "The debugger holds the program. Continue it in the debug toolbar."
    );
    assert!(bar.stop.enabled, "a stop ends a debugger hold");
    assert_eq!(
        reason(&bar.online_change),
        "Continue the held scan before an Online Change."
    );
    assert_eq!((bar.debug.id, bar.debug.label), ("endDebug", "End Debug"));
    assert!(bar.debug.enabled);
}

#[test]
fn an_empty_store_points_to_download() {
    // Catches a Start offered with nothing installed, and a store that `program.active` reports
    // empty shown as a stopped program.
    let answer = status("stopped", "admin");
    let bar = bar(&session(&answer, Installed::Empty));
    assert_eq!(bar.state, "No program");
    assert_eq!(
        reason(&bar.start),
        "No program is installed. Download one first."
    );
    assert_eq!(
        reason(&bar.restart),
        "No program is installed. Download one first."
    );
    assert!(bar.download.enabled && bar.download.primary);
    assert_eq!(
        bar.next.as_deref(),
        Some("No program is installed. Download installs the saved project.")
    );
}

#[test]
fn a_faulted_program_names_its_fault() {
    // Catches a fault that the bar shows without its reason, and a Start that would restart a
    // faulted program behind the user's back.
    let mut answer = status("faulted", "admin");
    answer["fault"] = json!("division by zero");
    let bar = bar(&session(&answer, installed()));
    assert_eq!((bar.state.as_str(), bar.tone), ("Faulted", Tone::Faulted));
    assert_eq!(
        reason(&bar.start),
        "The program faulted. Stop it first, or restart it."
    );
    assert!(bar.stop.enabled && bar.restart.enabled && bar.online_change.enabled);
    assert_eq!(
        bar.next.as_deref(),
        Some("The program faulted: division by zero. Stop it, or restart it.")
    );
}

#[test]
fn a_role_below_the_request_disables_with_the_role_reason() {
    // Catches a control that offers a request the runtime refuses for the connection's role
    // (shutdown needs Admin, restart Operator, specification 11 §6.9).
    let answer = status("running", "viewer");
    let bar = bar(&session(&answer, installed()));
    assert_eq!(
        reason(&bar.stop),
        "Stopping the program needs the Admin role; this connection has the Viewer role."
    );
    assert_eq!(
        reason(&bar.restart),
        "Restarting the program needs the Operator role; this connection has the Viewer role."
    );
    assert_eq!(
        reason(&bar.online_change),
        "Changing the running program needs the Admin role; this connection has the Viewer role."
    );
    let answer = status("stopped", "operator");
    let bar = super::bar(&session(&answer, installed()));
    assert!(bar.start.enabled, "an operator starts the program");
    assert_eq!(
        reason(&bar.download),
        "Installing a program needs the Admin role; this connection has the Operator role."
    );
}

#[test]
fn a_runtime_that_keeps_debugging_disabled_says_so() {
    // Catches a Debug that fails only after the user pressed it.
    let mut answer = status("running", "admin");
    answer["debug_enabled"] = json!(false);
    let bar = bar(&session(&answer, installed()));
    assert_eq!(reason(&bar.debug), "Debugging is disabled on this runtime.");
    assert_eq!(
        bar.next.as_deref(),
        Some("Debugging is disabled on this runtime.")
    );
}

#[test]
fn a_runtime_whose_stop_ends_its_process_is_never_stopped_from_the_bar() {
    // Catches a Stop of a runtime that nothing could start again (specification 25 §5.1).
    let mut answer = status("running", "admin");
    answer["program_control"] = Value::Null;
    let bar = bar(&session(&answer, installed()));
    let process = "This runtime ends its process at Stop, so nothing could start it again.";
    assert_eq!(reason(&bar.stop), process);
    assert_eq!(reason(&bar.restart), process);
    assert!(
        bar.online_change.enabled,
        "an online change keeps the process"
    );
}

#[test]
fn the_simulator_launches_and_has_no_download() {
    // Catches a Connect or a Download offered for the Simulator, whose Start always runs the
    // newest build, and a speed row missing from a simulated target.
    let facts = Facts {
        owner: Owner::Simulator,
        name: "Simulator",
        endpoint: None,
        process: Process::Stopped,
        connected: false,
        status: None,
        installed: Installed::Unknown,
        debugging: false,
        saved_change: true,
        project: PROJECT,
        unsaved: 0,
        gate: Gate::default(),
        absent: None,
        failure: None,
        kind: TargetKind::Runtime,
    };
    let bar = bar(&facts);
    assert_eq!(bar.state, "Stopped");
    assert!(bar.session.is_none());
    assert!(bar.start.enabled && bar.start.primary);
    assert_eq!(
        bar.start.request, None,
        "the extension launches the Simulator"
    );
    assert_eq!(reason(&bar.download), "Start runs the saved project.");
    assert_eq!(reason(&bar.online_change), "Start it first.");
    assert!(
        bar.debug.enabled,
        "Debug launches the Simulator under the debugger"
    );
    assert!(bar.speed);

    let running = Facts {
        process: Process::Running,
        ..facts.clone()
    };
    let bar = super::bar(&running);
    assert_eq!(bar.state, "Running");
    assert!(bar.stop.enabled);
    assert_eq!(bar.stop.confirm, None, "the Simulator's Stop asks nothing");
    assert!(bar.online_change.enabled);
    assert_eq!(bar.online_change.request, None, "§6.3's update runs it");
    assert_eq!(
        reason(&bar.debug),
        "The Simulator runs under the debugger.",
        "a running Simulator is a debug session: Debug cannot attach another"
    );
    let unchanged = Facts {
        saved_change: false,
        ..running
    };
    assert_eq!(
        reason(&super::bar(&unchanged).online_change),
        "There is no saved change to apply."
    );
}

#[test]
fn only_a_simulated_clock_shows_the_speed_row() {
    // Catches a speed row on a physical PLC.
    let answer = status("running", "admin");
    assert!(!bar(&session(&answer, installed())).speed);
    let mut simulated = answer.clone();
    simulated["simulation_enabled"] = json!(true);
    assert!(bar(&session(&simulated, installed())).speed);
}

#[test]
fn program_active_names_an_empty_store_apart_from_an_unknown_one() {
    // Catches a runtime without a program store read as an empty one, which would send the user
    // to Download for a program that is there.
    assert_eq!(Installed::read(Some(&Value::Null)), Installed::Empty);
    assert_eq!(Installed::read(None), Installed::Unknown);
    assert_eq!(
        Installed::read(Some(&json!({ "sequence": "3" }))),
        Installed::Unknown
    );
    assert_eq!(
        Installed::read(Some(&json!({ "sequence": 3, "program_sha256": "ab" }))),
        Installed::Program {
            sequence: 3,
            sha256: "ab".to_owned()
        }
    );
}

#[test]
fn a_transfer_confirms_the_target_and_the_project() {
    // Catches a Download or an Online Change sent without the question that names where the saved
    // project goes, a faulted program's change that does not say that it clears the fault, and
    // unsaved editors that the build leaves out without a word.
    let stopped = status("stopped", "admin");
    let bar = bar(&session(&stopped, installed()));
    assert_eq!(
        bar.download.confirm.as_deref(),
        Some(
            "Download project Bottling to Line 3? It replaces the installed program, and the \
             program stays stopped."
        )
    );

    let running = status("running", "admin");
    let bar = super::bar(&session(&running, installed()));
    assert_eq!(
        bar.online_change.confirm.as_deref(),
        Some(
            "Change the running program on Line 3 to project Bottling? The change takes effect \
             between two cycles, without a stop."
        )
    );

    let mut faulted = status("faulted", "admin");
    faulted["fault"] = json!("division by zero");
    let facts = Facts {
        unsaved: 2,
        ..session(&faulted, installed())
    };
    assert_eq!(
        super::bar(&facts).online_change.confirm.as_deref(),
        Some(
            "Change the running program on Line 3 to project Bottling? The change takes effect \
             between two cycles, without a stop. The change also clears the fault and runs the \
             changed program. 2 files have unsaved changes; the saved files are built."
        )
    );
    let one = Facts {
        unsaved: 1,
        ..session(&stopped, installed())
    };
    assert_eq!(
        super::bar(&one).download.confirm.as_deref(),
        Some(
            "Download project Bottling to Line 3? It replaces the installed program, and the \
             program stays stopped. 1 file has unsaved changes; the saved files are built."
        )
    );
}

#[test]
fn the_location_names_this_computer_the_host_and_port_or_the_serial_port() {
    // Catches a socket path shown to the user, a runtime on this computer named by its loopback
    // address, and a remote runtime shown without its host and port (specification 25 §6.1
    // item 1).
    let status = status("running", "admin");
    let at = |endpoint: &'static str| {
        let facts = Facts {
            endpoint: Some(endpoint),
            ..session(&status, installed())
        };
        super::bar(&facts).location
    };
    assert_eq!(at("tcp://10.0.0.7:9000").as_deref(), Some("10.0.0.7:9000"));
    assert_eq!(
        at("tcp://plc-line3.local:9000").as_deref(),
        Some("plc-line3.local:9000")
    );
    for local in [
        "tcp://127.0.0.1:9000",
        "tcp://localhost:9000",
        "tcp://[::1]:9000",
    ] {
        assert_eq!(at(local).as_deref(), Some("on this computer"), "{local}");
    }
    #[cfg(unix)]
    {
        assert_eq!(
            at("unix:///run/trust/line3.sock").as_deref(),
            Some("on this computer")
        );
        assert_eq!(
            at("serial:///dev/ttyACM0").as_deref(),
            Some("on serial port /dev/ttyACM0")
        );
    }
    #[cfg(not(unix))]
    assert_eq!(at("serial://COM5").as_deref(), Some("on serial port COM5"));
    assert_eq!(at("not an endpoint"), None);
    let simulator = Facts {
        owner: Owner::Simulator,
        endpoint: None,
        ..session(&status, installed())
    };
    assert_eq!(
        super::bar(&simulator).location.as_deref(),
        Some("on this computer")
    );
}

#[test]
fn the_project_runtime_names_its_resource_before_where_it_runs() {
    // Catches the project's runtime shown without the resource it runs, another runtime given a
    // resource line, and a blank resource shown as ` · on this computer` (specification 25 §6.1
    // item 1).
    let mut status = status("running", "admin");
    status["resource"] = json!("RESOURCE");
    let local = |kind: TargetKind, status: &Value| {
        let facts = Facts {
            endpoint: Some("tcp://127.0.0.1:9000"),
            kind,
            ..session(status, installed())
        };
        super::bar(&facts).location
    };
    assert_eq!(
        local(TargetKind::ProjectRuntime, &status).as_deref(),
        Some("RESOURCE · on this computer")
    );
    assert_eq!(
        local(TargetKind::Runtime, &status).as_deref(),
        Some("on this computer")
    );
    status["resource"] = json!("  ");
    assert_eq!(
        local(TargetKind::ProjectRuntime, &status).as_deref(),
        Some("on this computer")
    );
}

#[test]
fn the_compile_gate_holds_back_what_builds_or_debugs_the_saved_project_here() {
    // Catches a Simulator started, updated or debugged with errors in Problems, a gated Start
    // still filled-primary or without its reason in the next-step line, and a connected runtime's
    // Start, which builds nothing, held back by local errors (specification 25 §6.6).
    let gate = Gate {
        start: Some("Fix 2 errors to start."),
        update: Some("Fix 2 errors to update."),
        debug: Some("Fix 2 errors to debug."),
    };
    let simulator = |process: Process| Facts {
        owner: Owner::Simulator,
        name: "Simulator",
        endpoint: None,
        process,
        connected: false,
        status: None,
        installed: Installed::Unknown,
        debugging: false,
        saved_change: true,
        project: PROJECT,
        unsaved: 0,
        gate,
        absent: None,
        failure: None,
        kind: TargetKind::Runtime,
    };
    let stopped = bar(&simulator(Process::Stopped));
    assert_eq!(reason(&stopped.start), "Fix 2 errors to start.");
    assert!(!stopped.start.primary);
    assert_eq!(stopped.next.as_deref(), Some("Fix 2 errors to start."));
    assert_eq!(reason(&stopped.debug), "Fix 2 errors to debug.");
    let read = status("running", "admin");
    let running = bar(&Facts {
        status: Some(&read),
        ..simulator(Process::Running)
    });
    assert_eq!(reason(&running.online_change), "Fix 2 errors to update.");
    assert!(running.stop.enabled, "Stop runs no build");
    assert!(
        running.restart.enabled,
        "Restart runs the program that runs"
    );

    let status = status("stopped", "admin");
    let connected = bar(&Facts {
        gate,
        ..session(&status, installed())
    });
    assert!(connected.start.enabled && connected.start.primary);
    assert_eq!(
        connected.next.as_deref(),
        Some("Start runs installed program #3 (0123456789ab).")
    );
    assert!(
        connected.download.enabled,
        "its own build names its first error"
    );
}

/// Specification 25 §6.1: a Simulator whose last Start failed stays Stopped, in red, and its
/// next-step line gives the lifecycle's reason until it runs. Catches a failed Start that the bar
/// shows as an ordinary stop, so that the user who pressed Start in Live Values or the sidebar
/// sees no reason, and a reason that outlives the run that followed.
#[test]
fn a_simulator_whose_start_failed_says_why_while_it_stays_stopped() {
    let reason = "The simulator stopped while it started.";
    let mut facts = Facts {
        owner: Owner::Simulator,
        name: "Simulator",
        endpoint: None,
        process: Process::Stopped,
        connected: false,
        status: None,
        installed: Installed::Unknown,
        debugging: false,
        saved_change: false,
        project: PROJECT,
        unsaved: 0,
        gate: Gate::default(),
        absent: None,
        failure: Some(reason),
        kind: TargetKind::Runtime,
    };
    let failed = bar(&facts);
    assert_eq!(failed.state, "Stopped");
    assert_eq!(failed.tone, Tone::Faulted);
    assert_eq!(
        failed.next.as_deref(),
        Some("Could not start: The simulator stopped while it started.")
    );
    assert!(
        failed.start.enabled && failed.start.primary,
        "Start tries again"
    );

    facts.process = Process::Running;
    let running = bar(&facts);
    assert_eq!(
        running.tone,
        Tone::Running,
        "a running Simulator is not red"
    );
    assert_ne!(
        running.next.as_deref(),
        failed.next.as_deref(),
        "the reason does not outlive the run"
    );
}
