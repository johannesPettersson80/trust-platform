//! The simulated plants on the canvas (specification 47 §5): where each is drawn, how it says how it is,
//! and what its panel offers.

use std::path::PathBuf;

use serde_json::{json, Value};

use super::fixtures::{
    action, answered, endpoint, gathered, host, open_project, project, report, request, runtime,
    runtime_named, status, with_simulator, NOW_MS, PROJECT, SIMULATOR,
};
use crate::gather::{Gathered, Plants};
use crate::plants::ProjectPlants;
use crate::request::RunMode;
use crate::targets::TargetOrigin;
use crate::view::project as project_view;
use crate::view::types::{
    Connection, DevicesView, HostEffect, Mark, Op, Pane, Runtime, Tone, UiOp,
};

/// A plant as `plant.topology` answers it.
fn plant(id: &str, name: &str, model: &str, states: &[&str]) -> Value {
    json!({
        "id": id, "projectId": "project:sha256:01", "displayName": name, "model": model,
        "enabled": !states.contains(&"Disabled"),
        "commandSources": ["%QD0"], "feedbackTargets": ["%ID0"],
        "statusAvailability": "available",
        "savedConfigurationRevision": "sha256:0123456789abcdef0123456789abcdef",
        "configuration": {"parameters": {}, "initialState": [0.0]},
        "states": states,
    })
}

fn plants(plants: &[Value]) -> ProjectPlants {
    serde_json::from_value(json!({"project_id": "project:sha256:01", "plants": plants}))
        .expect("plants")
}

/// The tank runs, the oven waits for a restart, the pump's calculation failed and the mixer is off.
fn running() -> ProjectPlants {
    let mut tank = plant("tank", "Buffer tank", "gravity_tank", &["Running"]);
    tank["activeConfigurationRevision"] = tank["savedConfigurationRevision"].clone();
    tank["liveSample"] = json!({"command": [0.5], "feedback": [1.25]});
    plants(&[
        tank,
        plant(
            "oven",
            "Oven",
            "first_order",
            &["Restart required", "Running"],
        ),
        plant("pump", "Pump", "second_order", &["Faulted"]),
        plant("mixer", "Mixer", "integrator", &["Disabled"]),
    ])
}

fn simulator(plants: Plants) -> Gathered {
    let topology = report(
        "host:line-pc",
        "line-pc",
        &["192.168.1.10"],
        vec![runtime(
            "RESOURCE",
            "RESOURCE",
            "connected",
            vec![endpoint(
                "RESOURCE",
                "modbus_tcp",
                "Level meter",
                "connected",
            )],
        )],
    );
    let targets = vec![answered(
        TargetOrigin::Simulator,
        SIMULATOR,
        None,
        status("running", "admin"),
        topology,
    )];
    Gathered {
        plants,
        ..gathered(open_project(), targets)
    }
}

/// The golden view of a project whose simulator runs four plants beside a device.
pub(super) fn simulated_plants() -> DevicesView {
    let live = [(SIMULATOR.to_owned(), running())].into();
    let gathered = simulator(Plants {
        live,
        ..Plants::default()
    });
    let facts = with_simulator(host(RunMode::Simulate, ""), false);
    project_view(&gathered, &request(facts), None, NOW_MS)
}

fn shown<'a>(runtime: &'a Runtime, name: &str) -> &'a Connection {
    runtime
        .connections
        .iter()
        .find(|connection| connection.name == name)
        .unwrap_or_else(|| panic!("a plant {name}"))
}

/// The issues of the view: whose each is, and what it says.
fn issues(view: &DevicesView) -> Vec<(&str, &str)> {
    view.issues
        .groups
        .iter()
        .flat_map(|group| {
            let whose = group.item_name.as_str();
            group
                .issues
                .iter()
                .map(move |issue| (whose, issue.text.as_str()))
        })
        .collect()
}

fn rows(connection: &Connection) -> Vec<(&str, &str)> {
    connection
        .inspector
        .sections
        .iter()
        .flat_map(|section| &section.rows)
        .map(|row| (row.label.as_str(), row.value.as_str()))
        .collect()
}

/// Catches plants that hang elsewhere than on the runtime that runs them, and a running plant
/// without its model or its values (specification 47 §5.1).
#[test]
fn a_running_plant_is_a_card_of_its_runtime() {
    let view = simulated_plants();
    let simulator = runtime_named(&view, "Simulator");
    let branch = simulator
        .branches
        .iter()
        .find(|branch| branch.protocol == "plant")
        .expect("a branch of the plants");
    assert_eq!(branch.label, "Simulated plant");
    // In the order of the project: the plant whose calculation failed keeps its place.
    let names: Vec<&str> = branch.cards.iter().map(|card| card.name.as_str()).collect();
    assert_eq!(names, ["Buffer tank", "Oven", "Pump", "Mixer"]);

    let tank = shown(simulator, "Buffer tank");
    assert_eq!(tank.state.word, "Running");
    assert_eq!(tank.state.tone, Tone::Ok);
    assert!(tank.live);
    assert_eq!(tank.address.as_deref(), Some("Gravity-drained tank"));
    assert_eq!(
        rows(tank),
        [
            ("Runtime", "Simulator"),
            ("Model", "Gravity-drained tank"),
            ("Takes its command from", "%QD0 = 0.5"),
            ("Writes its measurement to", "%ID0 = 1.25"),
        ]
    );
    assert_eq!(tank.inspector.problem, None);
}

/// Catches a state that needs the user said in grey, and one without a way out.
#[test]
fn a_plant_in_trouble_says_what_helps() {
    let view = simulated_plants();
    let simulator = runtime_named(&view, "Simulator");
    let oven = shown(simulator, "Oven");
    let problem = oven.inspector.problem.as_ref().expect("a problem");
    assert_eq!(problem.tone, Tone::Neutral);
    assert_eq!(problem.title, "Saved, not in use yet");
    assert_eq!(
        problem.text.as_deref(),
        Some("The Simulator keeps running with its current settings until you restart it.")
    );
    assert_eq!(problem.fix[0].id, "restart");
    // It still runs, with the settings of before.
    assert_eq!(oven.state.word, "Running");

    let pump = shown(simulator, "Pump");
    let problem = pump.inspector.problem.as_ref().expect("a problem");
    assert_eq!(pump.state.word, "Failed");
    assert_eq!(problem.tone, Tone::Error);
    assert_eq!(problem.title, "The plant's calculation failed");
    let fixes: Vec<&str> = problem.fix.iter().map(|fix| fix.id.as_str()).collect();
    assert_eq!(fixes, ["settings", "restart"]);
    assert!(issues(&view).contains(&("Pump", "The plant's calculation failed")));

    let mixer = shown(simulator, "Mixer");
    assert_eq!(mixer.marks, [Mark::Disabled]);
    assert_eq!(mixer.state.word, "Turned off");
    assert_eq!(mixer.state.tone, Tone::Neutral);
}

/// Catches a plant without its window, its Control Studio or its removal, and one that is removed
/// without a question.
#[test]
fn a_plants_panel_opens_its_window_and_control_studio() {
    let view = simulated_plants();
    let simulator = runtime_named(&view, "Simulator");
    let tank = shown(simulator, "Buffer tank");
    let settings = action(&tank.inspector.primary, "settings");
    assert!(settings.enabled, "{settings:?}");
    assert_eq!(
        settings.op,
        Op::Ui {
            ui: UiOp::Open {
                pane: Pane::Plant {
                    runtime: simulator.id.clone(),
                    plant: Some(tank.id.clone()),
                }
            }
        }
    );
    let studio = action(&tank.inspector.secondary, "control_studio");
    assert_eq!(
        studio.op,
        Op::Host {
            effect: HostEffect::OpenControlStudio {
                project_id: "project:sha256:01".to_owned(),
                runtime_id: simulator.id.clone(),
                plant_id: "tank".to_owned(),
                saved_configuration_revision: "sha256:0123456789abcdef0123456789abcdef".to_owned(),
                active_configuration_digest: Some(
                    "sha256:0123456789abcdef0123456789abcdef".to_owned()
                ),
            }
        }
    );
    let remove = action(&tank.inspector.secondary, "remove");
    let question = remove.confirm.as_ref().expect("a question");
    assert_eq!(
        question.text,
        "Remove Buffer tank from the project? Its settings go with it."
    );
}

/// Catches a stopped project without its plants, and a broken file that nobody hears of.
#[test]
fn a_stopped_project_shows_what_it_has_saved() {
    let saved = plants(&[plant(
        "tank",
        "Buffer tank",
        "gravity_tank",
        &["Configured"],
    )]);
    let mut stopped = gathered(open_project(), Vec::new());
    stopped.plants.saved = [(PathBuf::from(PROJECT), Ok(saved))].into();
    let view = project_view(
        &stopped,
        &request(host(RunMode::Simulate, "")),
        None,
        NOW_MS,
    );
    let tank = shown(runtime_named(&view, "Simulator"), "Buffer tank");
    assert_eq!(tank.state.word, "Stopped");
    assert_eq!(
        tank.inspector.about.as_deref(),
        Some("The Simulator is stopped. The plant runs with it.")
    );

    stopped.plants.saved = [(PathBuf::from(PROJECT), Err("line 3".to_owned()))].into();
    let view = project_view(
        &stopped,
        &request(host(RunMode::Simulate, "")),
        None,
        NOW_MS,
    );
    let unreadable = "The simulated plants of this project could not be read: line 3";
    assert!(issues(&view).iter().any(|(_, text)| *text == unreadable));
}

/// Catches the plants of this computer's project shown on a runtime that runs an earlier copy of it.
#[test]
fn a_runtime_with_a_copy_shows_only_the_plants_that_it_knows() {
    const LINE: &str = "tls://192.168.1.30:9901";
    let topology = report(
        "host:line",
        "line",
        &["192.168.1.30"],
        vec![runtime("Line", "Line", "connected", Vec::new())],
    );
    let targets = vec![answered(
        TargetOrigin::Project,
        LINE,
        None,
        status("running", "admin"),
        topology.clone(),
    )];
    let mut copy = gathered(project(topology), targets);
    copy.plants.saved = [(PathBuf::from(PROJECT), Ok(running()))].into();
    let shown_there = |gathered: &Gathered| {
        let view = project_view(
            gathered,
            &request(host(RunMode::Online, LINE)),
            None,
            NOW_MS,
        );
        let there = view
            .computers
            .iter()
            .flat_map(|computer| &computer.runtimes)
            .find(|runtime| runtime.control_endpoint.as_deref() == Some(LINE))
            .expect("the runtime on the line")
            .clone();
        there
            .connections
            .iter()
            .filter(|connection| connection.protocol == "plant")
            .count()
    };
    assert_eq!(shown_there(&copy), 0);
    copy.plants.live = [(LINE.to_owned(), running())].into();
    assert_eq!(shown_there(&copy), 4);
}
