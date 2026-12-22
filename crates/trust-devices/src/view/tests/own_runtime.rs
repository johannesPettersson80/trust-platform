//! A runtime that answers is on the canvas, whoever started it and whatever it can tell of itself, and it is never
//! taken for the simulator (specification 25 §5.2 and §5.6).

use serde_json::json;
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
use crate::view::types::DevicesView;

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
    cell.live.topology = Some(Err(ControlError::Malformed("the answer is too long".into())));
    let view = view(vec![cell.clone()], host(RunMode::Simulate, ""));
    let shown = runtime_named(&view, "RESOURCE");
    assert_eq!(shown.state.word, "Running");
    assert_eq!(shown.address.as_deref(), Some("192.168.10.31:5680"));
    let offered = [&shown.inspector.primary, &shown.inspector.secondary].map(|actions| ids(actions));
    assert!(offered.concat().contains(&"connect"), "{offered:?}");
    let headings: Vec<&str> = view.computers.iter().map(|computer| computer.heading.as_str()).collect();
    assert!(headings.iter().any(|heading| heading.contains("192.168.10.31")), "{headings:?}");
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
    assert_eq!(names(&view), [("Simulator", "Stopped"), ("RESOURCE", "Running")]);
    assert_eq!(view.computers.len(), 1, "both are on this computer");
    let simulator = runtime_named(&view, "Simulator");
    assert_eq!(simulator.address, None, "nobody listens for the simulator there");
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
