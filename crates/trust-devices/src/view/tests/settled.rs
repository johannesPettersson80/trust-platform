//! What stays while the plant changes (specification 25 §5.6): an item keeps its identity through
//! start, stop and loss, so that its place on the canvas, its selection and what was typed for it
//! stay; and a runtime that no longer answers keeps the devices that it last showed.

use std::time::Duration;

use serde_json::{json, Value};
use trust_runtime::control::offline_comm_schema_json;
use trust_runtime_client::TargetProbe;

use super::fixtures::{
    action, answered, attached, configured_project, endpoint, gathered, host, keeps_control,
    managed, no_project, project, report, request, runtime, runtime_named, status, unanswered,
    with_simulator, NOW_MS, SIMULATOR,
};
use crate::gather::{ManagedState, ProjectInputs, Reach, TargetReport};
use crate::request::{HostFacts, RunMode};
use crate::targets::TargetOrigin;
use crate::view::project as project_view;
use crate::view::types::{DevicesView, Emphasis, Mark, Op, Runtime, Severity, Tone};

/// The control endpoint of the line's PLC.
const PLC: &str = "tcp://192.168.10.31:5680";

fn view_of(targets: Vec<TargetReport>, host: HostFacts) -> DevicesView {
    let project = ProjectInputs {
        catalog: offline_comm_schema_json(None),
        ..project(line_project())
    };
    project_view(&gathered(project, targets), &request(host), None, NOW_MS)
}

/// The project of the line: one runtime with a Modbus drive, which the project's file describes.
fn line_project() -> Value {
    let mut configured = configured_project();
    configured["hosts"][0]["runtimes"][0]["endpoints"] =
        json!([drive("RESOURCE", "configured_policy")]);
    configured
}

fn drive(runtime: &str, health: &str) -> Value {
    let mut drive = endpoint(runtime, "modbus_tcp", "Conveyor drive", health);
    drive["params"] = json!({ "address": "192.168.10.61:502", "unit_id": 1 });
    drive
}

/// The PLC of the line, whose program is in `state`, as the project's run target.
fn plc(state: &str) -> TargetReport {
    let health = if state == "running" {
        "connected"
    } else {
        "stopped"
    };
    let mut line = runtime(
        "plc-7",
        "Line PLC",
        "connected",
        vec![drive("plc-7", health)],
    );
    line["control_endpoint"] = json!("tcp://0.0.0.0:5680");
    answered(
        TargetOrigin::Project,
        PLC,
        None,
        keeps_control(status(state, "admin")),
        report("host:line-plc", "line-plc", &["192.168.10.31"], vec![line]),
    )
}

/// The PLC that `reach` describes now, with the picture that it gave before.
fn lost(reach: Reach) -> TargetReport {
    let mut report = plc("running");
    report.reach = reach;
    report.live.silent_for = Some(Duration::from_secs(90));
    report
}

/// The IDs of the PLC and of its drive.
fn identity(view: &DevicesView, name: &str) -> (String, String) {
    let plc = runtime_named(view, name);
    let drive = plc
        .connections
        .iter()
        .find(|connection| connection.protocol == "modbus_tcp")
        .unwrap_or_else(|| panic!("the drive of {name}"));
    (plc.id.as_str().to_owned(), drive.id.as_str().to_owned())
}

/// Specification 25 §5.6: the run target and its devices keep their identities from the first
/// drawing out of the project's files, through running, stopped and lost, to its return. Catches
/// the card that jumps to another place and loses its selection as soon as the PLC answers.
#[test]
fn a_run_target_keeps_its_identity_through_start_stop_and_loss() {
    let online = || host(RunMode::Online, PLC);
    let running = view_of(vec![plc("running")], online());
    let settled = identity(&running, "Line PLC");
    for (then, name, target) in [
        ("stopped", "Line PLC", plc("stopped")),
        (
            "lost",
            "Line PLC",
            lost(Reach::Probe(TargetProbe::Unreachable)),
        ),
        ("late", "Line PLC", lost(Reach::Unanswered)),
        (
            "never seen",
            "RESOURCE",
            unanswered(TargetOrigin::Project, PLC),
        ),
    ] {
        let view = view_of(vec![target], online());
        assert_eq!(identity(&view, name), settled, "{then}");
    }
}

/// Specification 25 §5.1: a PLC that is lost keeps its card, its name and the devices it last
/// showed. It says how long it has been silent and what to check; its devices claim nothing.
/// Catches the plant that vanishes when a cable is pulled, and a device that still reads
/// `Connected` although nobody can know.
#[test]
fn a_lost_run_target_keeps_its_devices_and_claims_nothing() {
    // A switched-off PLC refuses the question or swallows it, and may do both in turn: the card
    // does not change with it.
    for (network, reach) in [
        ("refuses", Reach::Probe(TargetProbe::Unreachable)),
        ("swallows", Reach::Unanswered),
    ] {
        let view = view_of(vec![lost(reach)], host(RunMode::Online, PLC));
        let plc = runtime_named(&view, "Line PLC");
        assert_eq!(plc.state.word, "Not reachable", "{network}");
        let problem = plc.inspector.problem.as_ref().expect("a problem");
        assert_eq!(
            problem.title, "Nothing answers at 192.168.10.31:5680",
            "{network}"
        );
        assert_eq!(
            problem
                .fix
                .iter()
                .map(|fix| fix.id.as_str())
                .collect::<Vec<_>>(),
            ["try_again"],
            "{network}"
        );
        let drive = &plc.connections[0];
        assert_eq!(drive.name, "Conveyor drive");
        assert_eq!(
            (
                drive.state.word.as_str(),
                drive.state.tone,
                drive.state.live
            ),
            ("Runtime not reachable", Tone::Neutral, false),
            "{network}"
        );
        assert_eq!(view.summary.running, 0, "{network}");
        let computer = view
            .computers
            .iter()
            .find(|computer| {
                computer
                    .runtimes
                    .iter()
                    .any(|runtime| runtime.name == "Line PLC")
            })
            .expect("the computer of the PLC");
        assert_eq!(
            (
                computer.reachability.word.as_str(),
                computer.reachability.tone
            ),
            ("Not reachable", Tone::Warning),
            "{network}: what it said before is no contact now"
        );
        assert_eq!(
            view.issues.groups.len(),
            1,
            "{network}: the loss is one issue, not one for each device"
        );
    }
    let view = view_of(
        vec![lost(Reach::Probe(TargetProbe::Unreachable))],
        host(RunMode::Online, PLC),
    );
    let text = runtime_named(&view, "Line PLC")
        .inspector
        .problem
        .as_ref()
        .and_then(|problem| problem.text.clone())
        .unwrap_or_default();
    assert!(
        text.starts_with("It last answered 1 min ago. "),
        "it says how long it has been silent: {text}"
    );
}

/// Specification 25 §5.6: the simulator is one card with one identity, whether it runs or not.
/// Catches a second `Simulator`, and a card that jumps when it starts.
#[test]
fn the_simulator_keeps_its_identity_when_it_starts() {
    let stopped = view_of(Vec::new(), host(RunMode::Simulate, ""));
    let mut answer = runtime(
        "RESOURCE",
        "RESOURCE",
        "connected",
        vec![drive("RESOURCE", "connected")],
    );
    answer["control_endpoint"] = json!(SIMULATOR);
    let running = view_of(
        vec![answered(
            TargetOrigin::Simulator,
            SIMULATOR,
            None,
            status("running", "admin"),
            report("host:line-pc", "line-pc", &["127.0.0.1"], vec![answer]),
        )],
        with_simulator(host(RunMode::Simulate, ""), false),
    );
    assert_eq!(
        identity(&running, "Simulator"),
        identity(&stopped, "Simulator")
    );
}

/// Specification 25 §5.1 and §5.6: a runtime of the project's `fleet.toml` shows the devices of its
/// own project before it was ever started, and keeps its identity through every state. Catches the
/// empty card of a stopped runtime, which hides what it will do, and a card that is replaced when
/// it starts.
#[test]
fn a_managed_runtime_shows_its_project_and_keeps_its_identity() {
    const CELL: &str = "tcp://127.0.0.1:9902";
    let own_project = || {
        let mut own = line_project();
        own["hosts"][0]["runtimes"][0]["control_endpoint"] = json!(CELL);
        own
    };
    let draw = |target: TargetReport| -> DevicesView {
        let mut inputs = project(configured_project());
        inputs
            .managed_topologies
            .insert("cell1".to_owned(), own_project());
        project_view(
            &gathered(inputs, vec![target]),
            &request(host(RunMode::Simulate, "")),
            None,
            NOW_MS,
        )
    };
    let mut live = runtime(
        "r1",
        "RESOURCE",
        "connected",
        vec![drive("r1", "connected")],
    );
    live["control_endpoint"] = json!(CELL);
    let running = draw(managed(
        "cell1",
        CELL,
        ManagedState::Running,
        Some((
            status("running", "admin"),
            report("host:line-pc", "line-pc", &["127.0.0.1"], vec![live]),
        )),
    ));
    let settled = identity(&running, "cell1");
    for state in [
        ManagedState::Stopped,
        ManagedState::Starting,
        ManagedState::Stopping,
        ManagedState::Unavailable,
    ] {
        let view = draw(managed("cell1", CELL, state, None));
        assert_eq!(identity(&view, "cell1"), settled, "{state:?}");
        let drive = &runtime_named(&view, "cell1").connections[0];
        assert_eq!(drive.name, "Conveyor drive", "{state:?}");
        assert!(!drive.state.live, "{state:?}");
    }
}

/// Specification 25 §5.12: a server that is on in the project stands on its runtime's card also while the
/// runtime is stopped, and one that the user turned off does not. Catches the server that somebody adds to
/// a stopped runtime and then finds nowhere on the canvas, and a card that grows with every start.
#[test]
fn a_server_stands_on_the_card_of_a_stopped_runtime() {
    const CELL: &str = "tcp://127.0.0.1:9902";
    let on_the_card = |state: ManagedState, health: &str| -> Vec<(String, String)> {
        let mut own = line_project();
        own["hosts"][0]["runtimes"][0]["control_endpoint"] = json!(CELL);
        let mut server = endpoint("RESOURCE", "opcua", "OPC UA server", health);
        server["role"] = json!("server");
        own["hosts"][0]["runtimes"][0]["endpoints"] = json!([server]);
        let mut inputs = project(configured_project());
        inputs.managed_topologies.insert("cell1".to_owned(), own);
        let view = project_view(
            &gathered(inputs, vec![managed("cell1", CELL, state, None)]),
            &request(host(RunMode::Simulate, "")),
            None,
            NOW_MS,
        );
        runtime_named(&view, "cell1")
            .services
            .iter()
            .map(|service| (service.label.clone(), service.state.word.clone()))
            .collect()
    };
    let server = |word: &str| vec![("OPC UA server".to_owned(), word.to_owned())];
    for state in [ManagedState::Stopped, ManagedState::Starting] {
        assert_eq!(on_the_card(state, "configured_policy"), server("Off"));
        assert_eq!(on_the_card(state, "disabled"), []);
    }
}

/// The line whose PLC runs and reports its drive as `change` leaves it.
fn plc_with(change: impl FnOnce(&mut Value)) -> DevicesView {
    let mut target = plc("running");
    let Some(Ok(topology)) = &mut target.live.topology else {
        panic!("the PLC gives its topology");
    };
    change(&mut topology["hosts"][0]["runtimes"][0]["endpoints"][0]);
    view_of(vec![target], attached(host(RunMode::Online, PLC), PLC))
}

fn first_connection(runtime: &Runtime) -> &crate::view::types::Connection {
    &runtime.connections[0]
}

/// Specification 25 §5.12: a connection can be turned off without losing its settings, and turned on
/// again from the same place. Catches a Turn off that deletes, and a device that cannot be turned
/// on again.
#[test]
fn a_connection_is_turned_off_and_on_in_the_same_place() {
    let with_health = |health: &str| plc_with(|drive: &mut Value| drive["health"] = json!(health));
    let on = with_health("connected");
    let drive = first_connection(runtime_named(&on, "Line PLC"));
    let turn_off = action(&drive.inspector.secondary, "disable");
    assert_eq!(
        (turn_off.label.as_str(), turn_off.enabled),
        ("Turn off", true)
    );
    let off = with_health("disabled");
    let drive = first_connection(runtime_named(&off, "Line PLC"));
    assert_eq!(
        (drive.state.word.as_str(), drive.state.tone),
        ("Turned off", Tone::Neutral)
    );
    assert_eq!(
        drive.inspector.about.as_deref(),
        Some("It stays in the project and is not used.")
    );
    assert_eq!(drive.inspector.problem, None, "off is no fault");
    let turn_on = action(&drive.inspector.primary, "enable");
    assert_eq!(
        (turn_on.label.as_str(), turn_on.emphasis),
        ("Turn on", Emphasis::Primary)
    );
    let Op::Rust {
        action: name,
        payload,
    } = &turn_on.op
    else {
        panic!("Turn on is a Rust action");
    };
    assert_eq!(name, "connection.enable");
    assert_eq!(payload["connection"], json!(drive.id.as_str()));
}

/// Specification 25 §5.5: settings that a running runtime has not taken over are neither working nor
/// broken. Catches the green dot of A3, and the yellow one that sends the user looking for a fault.
#[test]
fn saved_settings_that_are_not_used_yet_say_so_and_offer_the_restart() {
    let view = plc_with(|drive| {
        drive["health"] = json!("configured_policy");
        drive["detail"] = json!("Configured in io.toml; restart the runtime to apply this change.");
    });
    let plc = runtime_named(&view, "Line PLC");
    let drive = first_connection(plc);
    assert_eq!(
        (drive.state.word.as_str(), drive.state.tone),
        ("Not active yet", Tone::Neutral)
    );
    let problem = drive.inspector.problem.as_ref().expect("a hint");
    assert_eq!(problem.title, "Saved, not in use yet");
    assert_eq!(
        problem.text.as_deref(),
        Some("The runtime Line PLC keeps running with its current settings until you restart it.")
    );
    assert_eq!(problem.tone, Tone::Neutral);
    let issue = &view.issues.groups[0].issues[0];
    assert_eq!(
        (issue.text.as_str(), issue.severity),
        ("Saved, not in use yet", Severity::Info),
        "the list of what is open names it"
    );
    assert_eq!(
        (view.summary.faults, view.summary.warnings),
        (0, 0),
        "what waits for a restart is neither a fault nor a warning"
    );
}

/// A workspace without a project shows no card and no fault. Catches an empty canvas that claims a
/// simulator without a program.
#[test]
fn without_a_project_nothing_is_drawn() {
    let view = project_view(
        &gathered(no_project(), Vec::new()),
        &request(host(RunMode::Simulate, "")),
        None,
        NOW_MS,
    );
    assert!(view.computers.is_empty() && view.issues.groups.is_empty());
}

/// Specification 25 §5.5: a device that the program switched off with its `Comm.Link` says so. It is no
/// fault, and the user can still turn it off in the project. Catches a card that reads `Connected` while
/// nothing is exchanged, and one that offers `Turn on` for what only the program switches on.
#[test]
fn a_device_that_the_program_switched_off_says_so() {
    let view = plc_with(|drive| drive["health"] = json!("switched_off"));
    let drive = first_connection(runtime_named(&view, "Line PLC"));
    assert_eq!(
        (drive.state.word.as_str(), drive.state.tone),
        ("Switched off", Tone::Neutral)
    );
    assert_eq!(
        drive.inspector.about.as_deref(),
        Some("The program has switched it off.")
    );
    assert_eq!(drive.inspector.problem, None, "that is no fault");
    assert_eq!(drive.marks, [Mark::Disabled], "its card is pale");
    let turn_off = action(&drive.inspector.secondary, "disable");
    assert_eq!(turn_off.label, "Turn off");
    assert_eq!((view.summary.faults, view.summary.warnings), (0, 0));
}

/// Specification 25 §5.5: a device that no variable of the program uses has not been asked, so it is
/// neither connected nor broken, and the panel says how it comes into use. Catches the green dot of
/// a new project's Modbus device that is switched off or has a wrong address.
#[test]
fn a_device_that_no_variable_uses_is_never_green() {
    let view = plc_with(|drive| drive["health"] = json!("idle"));
    let drive = first_connection(runtime_named(&view, "Line PLC"));
    assert_eq!(
        (
            drive.state.word.as_str(),
            drive.state.tone,
            drive.state.live
        ),
        ("Not used yet", Tone::Neutral, false)
    );
    let problem = drive.inspector.problem.as_ref().expect("a hint");
    assert_eq!(problem.title, "Your program does not use it yet");
    assert_eq!(problem.tone, Tone::Neutral);
    assert_eq!((view.summary.faults, view.summary.warnings), (0, 0));
}

/// Specification 25 §5.10: a runtime whose program still runs devices as they were before the last
/// change says so and offers the restart, unless a device of it needs attention, which comes first.
/// Catches a removed or changed device that goes on being read without a word about it.
#[test]
fn a_runtime_that_runs_earlier_devices_offers_the_restart() {
    let with_health = |health: &str| {
        let mut target = plc("running");
        target.reach = Reach::Probe(TargetProbe::Reachable(keeps_control(status(
            "running", "admin",
        ))));
        let Some(Ok(topology)) = &mut target.live.topology else {
            panic!("the PLC gives its topology");
        };
        let runtime = &mut topology["hosts"][0]["runtimes"][0];
        runtime["restart_to_apply"] = json!(true);
        runtime["endpoints"][0]["health"] = json!(health);
        view_of(vec![target], attached(host(RunMode::Online, PLC), PLC))
    };
    let view = with_health("connected");
    let plc = runtime_named(&view, "Line PLC");
    let problem = plc.inspector.problem.as_ref().expect("a hint");
    assert_eq!(
        (problem.title.as_str(), problem.tone),
        ("Your changes are saved, not in use yet", Tone::Neutral)
    );
    assert_eq!(problem.fix[0].id, "restart");

    let view = with_health("error");
    let plc = runtime_named(&view, "Line PLC");
    let problem = plc
        .inspector
        .problem
        .as_ref()
        .expect("the device's trouble");
    assert_eq!(problem.tone, Tone::Error);
}

/// Specification 13 and specification 25 §5.5: the simulator runs none of the services by which
/// others reach a runtime, and the panel says so and what does. Catches `Not active yet` with a
/// restart that changes nothing, and a project whose services count as open issues for ever.
#[test]
fn a_service_that_the_simulator_leaves_out_says_what_runs_it() {
    let service = |runtime: &str| endpoint(runtime, "opcua", "OPC UA server", "configured_policy");
    let mut configured = configured_project();
    configured["hosts"][0]["runtimes"][0]["endpoints"] = json!([service("RESOURCE")]);
    let mut answer = runtime(
        "RESOURCE",
        "RESOURCE",
        "connected",
        vec![service("RESOURCE")],
    );
    answer["control_endpoint"] = json!(SIMULATOR);
    let simulator = answered(
        TargetOrigin::Simulator,
        SIMULATOR,
        None,
        status("running", "admin"),
        report("host:line-pc", "line-pc", &["127.0.0.1"], vec![answer]),
    );
    let project = ProjectInputs {
        catalog: offline_comm_schema_json(None),
        ..project(configured)
    };
    let view = project_view(
        &gathered(project, vec![simulator]),
        &request(with_simulator(host(RunMode::Simulate, ""), false)),
        None,
        NOW_MS,
    );

    let own = &runtime_named(&view, "Simulator").services;
    assert!(
        own.is_empty(),
        "its card does not promise a server: {own:?}"
    );
    let server = first_connection(runtime_named(&view, "Simulator"));
    assert_eq!(
        (server.state.word.as_str(), server.state.tone),
        ("Off", Tone::Neutral)
    );
    assert_eq!(
        server.inspector.about.as_deref(),
        Some(
            "The Simulator leaves it out. A truST runtime on a device or on this computer runs it."
        )
    );
    assert_eq!(server.inspector.primary[0].label, "Add runtime");
    assert!(view.issues.groups.is_empty(), "{:?}", view.issues.groups);
}
