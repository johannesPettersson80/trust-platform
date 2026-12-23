//! A runtime that answers is on the canvas, whoever started it and whatever it can tell of itself, and it is never
//! taken for the simulator (specification 25 §5.2 and §5.6).

use serde_json::{json, Value};
use trust_runtime_client::{AuthFailure, ControlError, TargetProbe};

use super::fixtures::{
    answered, configured_project, gathered, host, probed, project, report, request, runtime,
    runtime_named, status, with_simulator, CONFIGURED_CONTROL, NOW_MS, SIMULATOR,
};
use super::peers::value;
use super::runtimes::{ids, view, CELL};
use crate::gather::TargetReport;
use crate::request::{HostFacts, RunMode};
use crate::targets::TargetOrigin;
use crate::view::project as project_view;
use crate::view::types::{DevicesView, Op, Severity, UiOp};

fn names(view: &DevicesView) -> Vec<(&str, &str)> {
    view.computers
        .iter()
        .flat_map(|computer| &computer.runtimes)
        .map(|runtime| (runtime.name.as_str(), runtime.state.word.as_str()))
        .collect()
}

/// The view of the open project, whose files name `CONFIGURED_CONTROL`, with `targets` asked.
fn of_the_project(targets: Vec<TargetReport>, host: HostFacts) -> DevicesView {
    let gathered = gathered(project(configured_project()), targets);
    project_view(&gathered, &request(host), None, NOW_MS)
}

/// The project's own runtime, which somebody started in a terminal.
fn own(state: &str) -> TargetReport {
    let mut resource = runtime("RESOURCE", "RESOURCE", "connected", Vec::new());
    resource["control_endpoint"] = json!(CONFIGURED_CONTROL);
    answered(
        TargetOrigin::Own,
        CONFIGURED_CONTROL,
        None,
        status(state, "admin"),
        report("host:line-pc", "line-pc", &["127.0.0.1"], vec![resource]),
    )
}

/// Catches a runtime that vanishes from the canvas because its picture is too large for one answer: it runs,
/// and the user must still be able to connect to it and to stop it.
#[test]
fn a_runtime_without_a_readable_picture_is_drawn_from_its_status() {
    let mut cell = probed(
        TargetOrigin::Configured,
        CELL,
        None,
        TargetProbe::Reachable(status("running", "admin")),
    );
    cell.live.topology = Some(Err(ControlError::Malformed(
        "the answer is too long".into(),
    )));
    let view = view(vec![cell.clone()], host(RunMode::Simulate, ""));
    let shown = runtime_named(&view, "RESOURCE");
    assert_eq!(shown.state.word, "Running");
    assert_eq!(shown.address.as_deref(), Some("192.168.10.31:5680"));
    let offered =
        [&shown.inspector.primary, &shown.inspector.secondary].map(|actions| ids(actions));
    assert!(offered.concat().contains(&"connect"), "{offered:?}");
    let headings: Vec<&str> = view
        .computers
        .iter()
        .map(|computer| computer.heading.as_str())
        .collect();
    assert!(
        headings
            .iter()
            .any(|heading| heading.contains("192.168.10.31")),
        "{headings:?}"
    );
    // The name that the user gave it comes before the one of its program.
    cell.target.label = Some("Press".to_owned());
    let view = super::runtimes::view(vec![cell], host(RunMode::Simulate, ""));
    assert_eq!(runtime_named(&view, "Press").state.word, "Running");
}

/// Owner, 19 December 2026: "all existing runtimes shall be shown automatically". Catches a runtime of the open
/// project that runs in a terminal and is nowhere on the canvas, and one that is taken for the simulator, which
/// then seems to run, or to stop at the runtime's address.
#[test]
fn the_projects_own_runtime_stands_beside_the_simulator_while_it_answers() {
    let view = of_the_project(vec![own("running")], host(RunMode::Simulate, ""));
    assert_eq!(
        names(&view),
        [("Simulator", "Stopped"), ("RESOURCE", "Running")]
    );
    assert_eq!(view.computers.len(), 1, "both are on this computer");
    let simulator = runtime_named(&view, "Simulator");
    assert_eq!(
        simulator.address, None,
        "nobody listens for the simulator there"
    );
    assert_eq!(value(&simulator.inspector.sections, "Address"), None);

    // It was there because it ran: nothing is left of it after that.
    for silent in [
        TargetProbe::Unreachable,
        TargetProbe::AuthFailed(AuthFailure::Rejected),
    ] {
        let gone = probed(TargetOrigin::Own, CONFIGURED_CONTROL, None, silent);
        let view = of_the_project(vec![gone], host(RunMode::Simulate, ""));
        assert_eq!(names(&view), [("Simulator", "Stopped")]);
    }
}

/// `Select` calls the project's own runtime `project`, wherever it listens. Catches a run target that no card has.
#[test]
fn the_projects_own_runtime_is_the_selected_one() {
    let mut selected = host(RunMode::Simulate, "");
    selected.run_target = Some("project".to_owned());
    let view = of_the_project(vec![own("running")], selected);
    assert!(runtime_named(&view, "RESOURCE").run_target);
    assert!(!runtime_named(&view, "Simulator").run_target);
}

/// Specification 35 B9.2: the simulator names its speed in its own words while it runs. Catches a simulator at ten
/// times the speed that looks like one in real time.
#[test]
fn a_running_simulator_names_its_speed() {
    let speed = |words: &str| {
        let mut answer = status("running", "admin");
        answer["simulation_speed_text"] = json!(words);
        let mut resource = runtime("RESOURCE", "RESOURCE", "simulate", Vec::new());
        resource["control_endpoint"] = json!(SIMULATOR);
        let simulator = answered(
            TargetOrigin::Simulator,
            SIMULATOR,
            None,
            answer,
            report("host:line-pc", "line-pc", &["127.0.0.1"], vec![resource]),
        );
        let view = view(
            vec![simulator],
            with_simulator(host(RunMode::Simulate, ""), false),
        );
        let sections = &runtime_named(&view, "Simulator").inspector.sections;
        value(sections, "Speed").map(str::to_owned)
    };
    assert_eq!(speed("×7 of ×10").as_deref(), Some("×7 of ×10"));
    assert_eq!(speed(""), None, "real time needs no word");
}

/// Specification 25 §5.9 and §5.11. Catches a canvas that says `No devices yet` and counts no fault
/// because it could not read the file that holds the devices, a card whose only offer is a start
/// that fails, and a reason in the words of a programmer.
#[test]
fn a_file_with_a_mistake_is_on_the_card_and_in_the_count() {
    let with = |mistake: Value| {
        let mut files = configured_project();
        let own = &mut files["hosts"][0]["runtimes"][0];
        own["endpoints"] = json!([]);
        own["problems"] = json!([mistake]);
        let view = project_view(
            &gathered(project(files), Vec::new()),
            &request(host(RunMode::Simulate, "")),
            None,
            NOW_MS,
        );
        let simulator = runtime_named(&view, "Simulator");
        let problem = simulator.inspector.problem.clone().expect("the mistake");
        let short = simulator.mistake.clone().expect("on the card");
        assert!(problem.title.starts_with(&short), "{short}");
        assert!(simulator.empty_hint.is_none());
        let faults: Vec<_> = view
            .issues
            .groups
            .iter()
            .flat_map(|group| &group.issues)
            .map(|issue| (issue.text.clone(), issue.severity))
            .collect();
        assert_eq!(faults, [(problem.title.clone(), Severity::Error)]);
        let next = simulator.next.clone().expect("the way to it");
        let find = match next.op {
            Op::Ui {
                ui: UiOp::Settings { find, .. },
            } => find,
            _ => None,
        };
        (
            problem.title,
            problem.text.unwrap_or_default(),
            next.label,
            find,
        )
    };
    assert_eq!(
        with(json!({
            "file": "io.toml", "line": 52, "message": "key with no value, expected `=`",
        })),
        (
            "io.toml has a mistake in line 52".to_owned(),
            "Key with no value, expected \"=\". The Simulator does not start until this is corrected."
                .to_owned(),
            "Open io.toml".to_owned(),
            None,
        )
    );
    assert_eq!(
        with(json!({
            "file": "runtime.toml",
            "message": "resource.cycle_interval_ms: invalid type: string \"fast\", expected u64",
        })),
        (
            "runtime.toml has a mistake".to_owned(),
            "Cycle time must be a whole number, not \"fast\". The Simulator does not start until this \
             is corrected."
                .to_owned(),
            "Settings".to_owned(),
            Some("Cycle time".to_owned()),
        )
    );
}
