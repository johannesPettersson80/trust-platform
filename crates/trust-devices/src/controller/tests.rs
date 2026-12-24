//! The controller bar against the table of specification 25 §6.1. Every expected word comes from
//! that section, written out by hand.

mod identity;

use serde_json::{json, Value};

use super::download::Devices;
use super::{
    bar, Absent, Bar, Control, DebuggerMark, Facts, Gate, Installed, Owner, Process, Request,
    TargetKind, Tone,
};

const NAME: &str = "Line 3";
const PROJECT: &str = "Bottling";
/// The endpoint of the connected runtime, on another computer.
const ENDPOINT: &str = "tcp://10.0.0.7:9000";
/// A complete SHA-256, 64 ASCII hexadecimal digits.
const SHA256: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
/// The reason a failed `program.active` lookup gives to Start, Download and Online Change.
const UNVERIFIED: &str = "Cannot verify the installed program. Check the connection and try again.";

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
        devices: Devices::default(),
        gate: Gate::default(),
        absent: None,
        failure: None,
        kind: TargetKind::Runtime,
    }
}

fn installed() -> Installed {
    Installed::Program {
        sequence: 3,
        sha256: SHA256.to_owned(),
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
    // §6.1): Connect is disabled with the reason, which the attention line repeats, and the dot is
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
    // The approved bar says what to do first in the speed row (`Connect first`), not in a line
    // of its own, and its dot is grey until Connect (owner, 14 December 2026).
    assert_eq!(bar.next, None);
    assert_eq!(bar.dot, Tone::Neutral);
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
    assert_eq!(bar.next, None, "the speed row says Start first");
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
fn a_restart_accepted_during_a_debugger_hold_is_queued() {
    // Catches a report that the program already restarted while the debugger still holds the
    // scan (specification 11 §6.9, specification 25 §6.1).
    let mut answer = status("paused", "admin");
    answer["debug_hold"] = json!({ "reason": "breakpoint" });
    let bar = bar(&Facts {
        debugging: true,
        ..session(&answer, installed())
    });
    for (id, message) in [
        ("warmRestart", "Warm restart queued."),
        ("coldRestart", "Cold restart queued."),
    ] {
        let control = bar.control(id).expect("restart menu item");
        assert!(control.enabled);
        assert_eq!(super::texts::done(control.id), message);
    }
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
    assert_eq!(bar.next, None, "the speed row says Download first");
}

#[test]
fn a_restart_that_cannot_run_keeps_both_restarts_with_the_reason() {
    // Catches a Warm Restart or Cold Restart of the side panel's title menu or the Command Palette
    // that does nothing and says nothing while the target cannot be restarted (specification 25
    // §6.1): Restart's menu keeps its two restarts, each disabled with Restart's reason and
    // sending nothing.
    let empty = status("stopped", "admin");
    let cases = [
        (
            Facts {
                connected: false,
                status: None,
                ..session(&Value::Null, Installed::Unknown)
            },
            "Connect to the target first.",
        ),
        (
            session(&empty, Installed::Empty),
            "No program is installed. Download one first.",
        ),
    ];
    for (facts, expected) in &cases {
        let bar = bar(facts);
        assert_eq!(reason(&bar.restart), *expected);
        let ids: Vec<_> = bar.restart.items.iter().map(|item| item.id).collect();
        assert_eq!(ids, ["warmRestart", "coldRestart"]);
        for item in &bar.restart.items {
            assert_eq!(reason(item), *expected, "{} says why", item.id);
            assert_eq!(item.request, None, "{} sends nothing", item.id);
        }
    }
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
    // A chip whose program could not start: the reason, without the words that a runtime puts around it.
    answer["fault"] = json!(
        "control error 'no installed program: the installed application uses the loopback driver, which the C6 \
         does not carry out'"
    );
    let bar = super::bar(&session(&answer, installed()));
    assert_eq!(
        bar.next.as_deref(),
        Some(
            "The program faulted: the installed application uses the loopback driver, which the C6 does not \
             carry out. Stop it, or restart it."
        )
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
    assert_eq!(
        reason(&bar.debug),
        "Debugging is turned off on this runtime. Turn on Allow debugging in its settings."
    );
    assert_eq!(
        bar.next.as_deref(),
        Some("Debugging is turned off on this runtime. Turn on Allow debugging in its settings.")
    );
}

#[test]
fn a_runtime_whose_stop_ends_its_process_is_never_stopped_from_the_bar() {
    // Catches a Stop of a runtime that nothing could start again (specification 25 §5.1).
    let mut answer = status("running", "admin");
    answer["program_control"] = Value::Null;
    let bar = bar(&session(&answer, installed()));
    let process = "If it stops, nothing can start it again from here.";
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
        devices: Devices::default(),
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
    assert!(bar.speed.is_some(), "the Simulator has its speed row");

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
fn a_physical_plc_shows_that_it_runs_in_real_time_only() {
    // Catches a speed change offered for a physical PLC: its row says why its speed stays 1×.
    let answer = status("running", "admin");
    let speed = bar(&session(&answer, installed()))
        .speed
        .expect("the speed row");
    assert_eq!(
        (speed.text.as_deref(), speed.reason.as_deref()),
        (Some("1×"), Some("Real time only"))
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
            "Download project Bottling to Line 3? It replaces the installed program and its \
             devices, and the program stays stopped."
        )
    );

    // Specification 25 §6.1: a controller without a program has nothing to replace, so the first
    // Download asks only about files that the build leaves out. Catches a question about a program
    // that is not there, at the first thing that a user does with a new controller.
    let empty = session(&stopped, Installed::Empty);
    let first = super::bar(&empty).download;
    assert!(first.enabled);
    assert_eq!(first.confirm, None);
    let unsaved = Facts {
        unsaved: 1,
        ..session(&stopped, Installed::Empty)
    };
    assert_eq!(
        super::bar(&unsaved).download.confirm.as_deref(),
        Some(
            "Download project Bottling to Line 3? 1 file has unsaved changes; the saved files are \
             built."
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
            "Download project Bottling to Line 3? It replaces the installed program and its \
             devices, and the program stays stopped. 1 file has unsaved changes; the saved files \
             are built."
        )
    );
}

#[test]
fn a_download_asks_about_devices_and_open_passwords() {
    // Specification 25 §6.1. Catches devices that somebody set up on a runtime without a program and
    // that a first Download replaces without a word, and a password that leaves this computer without
    // encryption although nothing was asked.
    let stopped = status("stopped", "admin");
    let asks = |installed: Installed, set_up: bool, open: &[&str], unsaved: usize| {
        let facts = Facts {
            unsaved,
            devices: Devices {
                set_up,
                open_passwords: open.iter().map(|name| (*name).to_owned()).collect(),
            },
            ..session(&stopped, installed)
        };
        super::bar(&facts).download.confirm
    };
    let password =
        "goes to Line 3 without encryption, and whoever can read the network can read it.";
    assert_eq!(
        asks(Installed::Empty, true, &[], 0).as_deref(),
        Some("Download project Bottling to Line 3? It replaces the devices that are set up there.")
    );
    assert_eq!(
        asks(Installed::Empty, false, &["Tank server"], 0),
        Some(format!(
            "Download project Bottling to Line 3? The password of Tank server {password}"
        ))
    );
    assert_eq!(
        asks(Installed::Empty, false, &["Tank server", "Broker"], 2),
        Some(format!(
            "Download project Bottling to Line 3? 2 files have unsaved changes; the saved files are \
             built. The password of Tank server and Broker {password}"
        ))
    );
    assert_eq!(
        asks(installed(), true, &["Broker"], 0),
        Some(format!(
            "Download project Bottling to Line 3? It replaces the installed program and its \
             devices, and the program stays stopped. The password of Broker {password}"
        ))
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
fn a_runtime_reached_over_tls_is_located_as_one_over_tcp() {
    // Catches a runtime on another computer, reached over `tls://`, shown without its host and
    // port, and one on this computer named by its loopback address (specification 25 §6.1 item 1;
    // specification 11, 6.8.0b).
    let status = status("running", "admin");
    let at = |endpoint: &'static str| {
        let facts = Facts {
            endpoint: Some(endpoint),
            ..session(&status, installed())
        };
        super::bar(&facts).location
    };
    assert_eq!(
        at("tls://192.168.7.2:9901").as_deref(),
        Some("192.168.7.2:9901")
    );
    assert_eq!(
        at("tls://[2001:db8::5]:9901").as_deref(),
        Some("[2001:db8::5]:9901")
    );
    assert_eq!(
        at("tls://127.0.0.1:9901").as_deref(),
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
    // still marked primary or without its reason in the attention line, and a connected runtime's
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
        devices: Devices::default(),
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
    assert_eq!(connected.next, None, "no compile error holds it back");
    assert!(
        connected.download.enabled,
        "its own build names its first error"
    );
}

/// Specification 25 §6.1: a Simulator whose last Start failed stays Stopped, in red, and its
/// attention line gives the lifecycle's reason until it runs. Catches a failed Start that the bar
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
        devices: Devices::default(),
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

#[test]
fn the_toolbar_places_follow_the_program() {
    // Catches a toolbar that offers Start for a running program, Download for a program that runs
    // (so that the user would stop it to change it), or Stop in place of Resume for a paused one:
    // Start or Stop share one place, Download or Online Change another (specification 25 §6.1).
    let cases = [
        (
            "stopped",
            installed(),
            "start",
            "download",
            "Connected · Stopped",
        ),
        (
            "stopped",
            Installed::Empty,
            "start",
            "download",
            "Connected · Empty",
        ),
        (
            "running",
            installed(),
            "stop",
            "onlineChange",
            "Connected · Running",
        ),
        (
            "paused",
            installed(),
            "start",
            "onlineChange",
            "Connected · Paused",
        ),
        (
            "faulted",
            installed(),
            "stop",
            "onlineChange",
            "Connected · Faulted",
        ),
    ];
    for (state, program, run, transfer, line) in cases {
        let answer = status(state, "admin");
        let bar = bar(&session(&answer, program));
        assert_eq!(
            (bar.run, bar.transfer, bar.line.as_str()),
            (run, transfer, line),
            "{state}"
        );
        assert_eq!(bar.debugger, None, "{state}: no debugger is attached");
    }
}

#[test]
fn a_runtime_without_a_connection_keeps_start_and_download_in_their_places() {
    // Catches a status line that says Connected before Connect (the approved `Disconnected`),
    // and empty toolbar places.
    let answer = status("running", "admin");
    let facts = Facts {
        connected: false,
        status: None,
        ..session(&answer, installed())
    };
    let bar = bar(&facts);
    assert_eq!(
        (bar.run, bar.transfer, bar.line.as_str()),
        ("start", "download", "Disconnected")
    );
    assert_eq!(
        bar.state, "Not connected",
        "the status bar's words stay the state's"
    );
}

#[test]
fn the_status_line_marks_the_debugger_apart_from_the_state() {
    // Catches "Paused in the debugger · Debugging" squeezed into the status line, and a debugger
    // that the line does not show: the state stays plain and the mark names the debugger
    // (specification 25 §6.1), while the status bar keeps both (§6.9).
    let running = status("running", "admin");
    let attached = bar(&Facts {
        debugging: true,
        ..session(&running, installed())
    });
    assert_eq!(attached.line, "Connected · Running");
    assert_eq!(
        attached.debugger,
        Some(DebuggerMark {
            kind: "attached",
            label: "Debugger attached"
        })
    );
    assert_eq!(attached.state, "Running · Debugging");
    let mut held = status("paused", "admin");
    held["debug_hold"] = json!({ "reason": "breakpoint" });
    let at_breakpoint = bar(&Facts {
        debugging: true,
        ..session(&held, installed())
    });
    assert_eq!(
        (
            at_breakpoint.line.as_str(),
            at_breakpoint.run,
            at_breakpoint.transfer
        ),
        ("Connected · Paused", "stop", "onlineChange")
    );
    assert_eq!(
        at_breakpoint.debugger,
        Some(DebuggerMark {
            kind: "breakpoint",
            label: "Breakpoint"
        })
    );
    // The debugger's pause holds the program too, but it is no breakpoint: the mark stays
    // `Debugger attached` (owner, 13 and 14 December 2026).
    held["debug_hold"] = json!({ "reason": "pause" });
    let paused = bar(&Facts {
        debugging: true,
        ..session(&held, installed())
    });
    assert_eq!(paused.line, "Connected · Paused");
    assert_eq!(
        paused.debugger,
        Some(DebuggerMark {
            kind: "attached",
            label: "Debugger attached"
        })
    );
}

#[test]
fn the_simulator_has_the_same_toolbar_places() {
    // Catches a Simulator toolbar whose places differ from a runtime's, and a Simulator status
    // line that says Connected, which only a runtime that the window connects to says.
    let stopped = Facts {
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
        devices: Devices::default(),
        gate: Gate::default(),
        absent: None,
        failure: None,
        kind: TargetKind::Runtime,
    };
    let idle = bar(&stopped);
    assert_eq!(
        (idle.run, idle.transfer, idle.line.as_str()),
        ("start", "download", "Stopped")
    );
    let running = bar(&Facts {
        process: Process::Running,
        ..stopped
    });
    assert_eq!(
        (running.run, running.transfer, running.line.as_str()),
        ("stop", "onlineChange", "Running")
    );
}

#[test]
fn an_owned_running_process_keeps_stop_even_when_the_scan_is_not_running() {
    // Specification 25 §6.1: neither a start gate, a paused scan, nor an unavailable status
    // should replace the Stop of a launched process with a disabled Start or Stop.
    for owner in [Owner::Simulator, Owner::Managed] {
        let answers = [
            Some(status("boot", "admin")),
            Some(status("ready", "admin")),
            Some(status("paused", "admin")),
            Some(json!({"state": "paused", "debug_hold": {"reason": "breakpoint"}})),
            None,
        ];
        for answer in &answers {
            let bar = bar(&Facts {
                owner,
                process: Process::Running,
                status: answer.as_ref(),
                ..session(&Value::Null, Installed::Unknown)
            });
            assert_eq!(bar.run, "stop", "{owner:?} {answer:?}");
            assert!(bar.stop.enabled, "{owner:?} {answer:?}");
            assert_eq!(bar.stop.request, None, "Stop ends the process");
            assert_eq!(bar.stop.confirm, None);
        }
    }
}

#[test]
fn the_dot_of_a_connected_runtime_is_green_whatever_its_program_does() {
    // Specification 25 §6.1 (owner, 14 December 2026: the approved bar): a runtime that the window
    // connects to has a grey dot before Connect and a green one while it is connected, also while
    // its program is empty, stopped or held at a breakpoint; red when its program faulted or it
    // does not answer. Any other target's dot has its state's colour. Catches a connected,
    // stopped runtime drawn with a grey dot, as if it were not connected, and a faulted program
    // drawn green.
    let disconnected = bar(&Facts {
        connected: false,
        status: None,
        ..session(&Value::Null, Installed::Unknown)
    });
    assert_eq!(disconnected.dot, Tone::Neutral);
    let absent = Absent {
        state: "Not reachable",
        reason: "Not reachable — open Devices & Connections to start or diagnose this runtime.",
    };
    let unreachable = bar(&Facts {
        connected: false,
        status: None,
        absent: Some(absent),
        ..session(&Value::Null, Installed::Unknown)
    });
    assert_eq!(unreachable.dot, Tone::Faulted);
    let stopped = status("stopped", "admin");
    let mut held = status("paused", "admin");
    held["debug_hold"] = json!({ "reason": "breakpoint" });
    let running = status("running", "admin");
    for (answer, installed, line) in [
        (&stopped, Installed::Empty, "Connected · Empty"),
        (&stopped, installed(), "Connected · Stopped"),
        (&running, installed(), "Connected · Running"),
        (&held, installed(), "Connected · Paused"),
    ] {
        let connected = bar(&session(answer, installed));
        assert_eq!(
            (connected.line.as_str(), connected.dot),
            (line, Tone::Running)
        );
    }
    let mut faulted = status("faulted", "admin");
    faulted["fault"] = json!("division by zero");
    assert_eq!(bar(&session(&faulted, installed())).dot, Tone::Faulted);
    let simulator = |process| Facts {
        owner: Owner::Simulator,
        name: "Simulator",
        endpoint: None,
        process,
        connected: false,
        status: None,
        installed: Installed::Unknown,
        debugging: false,
        saved_change: false,
        project: PROJECT,
        unsaved: 0,
        devices: Devices::default(),
        gate: Gate::default(),
        absent: None,
        failure: None,
        kind: TargetKind::Runtime,
    };
    assert_eq!(bar(&simulator(Process::Stopped)).dot, Tone::Neutral);
    assert_eq!(bar(&simulator(Process::Running)).dot, Tone::Running);
}
