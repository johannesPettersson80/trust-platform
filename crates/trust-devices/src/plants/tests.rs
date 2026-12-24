//! The plants of a project in a folder of their own: what the panel reads of them, the draft that
//! the setup window opens, and what a save writes (specification 47).

use serde_json::{json, Value};

use super::{
    answer, ask, item, model_name, read, read_stopped, remove, save, status_params, tables,
    PlantOperation, PlantRequest, Site, FILE,
};
use crate::request::{HostFacts, IoValue};
use crate::test_project::TempFolder;
use crate::view::types::ItemId;

/// A tank whose level follows a pump with a time constant of five seconds.
const TANK: &str = r#"# The tank of the filling line.
[simulation]
enabled = true

[[plants]]
id = "tank"
name = "Buffer tank"
model = "first_order"
command_sources = ["%QW0"]
feedback_targets = ["%IW0"]

[plants.parameters]
gain = 1.0
time_constant_s = 5.0
"#;

fn project(name: &str) -> TempFolder {
    let folder = TempFolder::new(name);
    folder.write(FILE, TANK);
    folder
}

fn site(folder: &TempFolder, plant: Option<&str>) -> Site {
    Site {
        folder: folder.path.clone(),
        id: "runtime-a".to_owned(),
        name: "Simulator".to_owned(),
        plant: plant.map(str::to_owned),
    }
}

fn request(operation: PlantOperation) -> PlantRequest {
    PlantRequest {
        session: "dc-test".to_owned(),
        runtime: "runtime-a".to_owned(),
        plant: None,
        operation,
        draft: None,
        action: None,
        signals: None,
        host: HostFacts::default(),
    }
}

/// Catches a stopped project whose plants read as lost instead of ready (specification 47 §5.2).
#[test]
fn the_plants_of_a_stopped_project_are_configured() {
    let folder = project("plants-stopped");
    let plants = read_stopped(&folder.path).expect("the plants");
    let [tank] = plants.plants.as_slice() else {
        panic!("one plant: {plants:?}");
    };
    assert_eq!(tank.id, "tank");
    assert_eq!(tank.display_name, "Buffer tank");
    assert_eq!(tank.model, "first_order");
    assert_eq!(tank.states, ["Configured"]);
    assert_eq!(tank.command_sources, ["%QW0"]);
    assert_eq!(tank.feedback_targets, ["%IW0"]);
    assert_eq!(tank.live_sample, None);
}

/// Catches a running plant without its values, and one read from another project's answer.
#[test]
fn a_runtimes_answer_gives_the_state_and_the_values() {
    let folder = project("plants-running");
    let saved = read_stopped(&folder.path).expect("the plants");
    let status = json!({
        "contract": "trust.plant",
        "schema_version": 1,
        "operation": "plant.status",
        "project_id": saved.project_id,
        "available": true,
        "active_configuration_revision": saved.plants[0].saved_configuration_revision,
        "plants": [{
            "id": "tank", "operating_state": "running", "simulation_time_ns": "1000000",
            "command": [0.5], "published_feedback": [0.25]
        }]
    });
    let running = read(&folder.path, &status).expect("the plants");
    assert_eq!(running.plants[0].states, ["Running"]);
    let sample = running.plants[0].live_sample.as_ref().expect("its values");
    assert_eq!(sample.command, [0.5]);
    assert_eq!(sample.feedback, [0.25]);
    assert_eq!(
        status_params(&saved.project_id),
        json!({"contract": "trust.plant", "schema_version": 1, "project_id": saved.project_id})
    );
}

/// Catches a file that nobody can read shown as a project without plants.
#[test]
fn a_broken_file_is_an_error() {
    let folder = TempFolder::new("plants-broken");
    folder.write(FILE, "[[plants]\nid = ");
    assert!(read_stopped(&folder.path).is_err());
}

/// Catches the kind of a model shown where its name belongs.
#[test]
fn a_model_has_its_product_name() {
    assert_eq!(model_name("first_order"), "First order");
    assert_eq!(model_name("gravity_tank"), "Gravity-drained tank");
    assert_eq!(model_name("some_new_model"), "some new model");
    assert!(tables()["models"]
        .as_array()
        .is_some_and(|models| models.len() >= 10));
}

/// Catches a window that opens another plant, one that loses a saved value, and one that offers no
/// variable of the program.
#[test]
fn the_window_opens_with_the_saved_plant_and_the_programs_signals() {
    let folder = project("plants-open");
    let compiled = json!({
        "ok": true,
        "variables": [],
        "commands": [],
        "feedbacks": []
    });
    let mut open = request(PlantOperation::Open);
    open.host.io_state = vec![IoValue {
        name: "Level".to_owned(),
        address: "%IW0".to_owned(),
        value: "7".to_owned(),
    }];
    let opened = answer(&site(&folder, Some("tank")), &open, Some(&compiled)).expect("the window");
    let draft = &opened["draft"];
    assert_eq!(draft["plantId"], "tank");
    assert_eq!(draft["originalPlantId"], "tank");
    assert_eq!(draft["displayName"], "Buffer tank");
    assert_eq!(draft["model"], "first_order");
    assert_eq!(draft["parameters"]["time_constant_s"], 5.0);
    assert_eq!(draft["persisted"], true);
    // Save goes over the state that was opened, and says so in the window.
    let save = &opened["save"];
    assert_eq!(save["label"], "Save");
    assert_eq!(save["op"]["action"], "plant.save");
    assert_eq!(save["op"]["payload"]["pane"], "plant");
    assert_eq!(
        save["op"]["payload"]["revision"],
        draft["savedConfigurationRevision"]
    );
    assert!(draft["savedConfigurationRevision"].is_string());
    assert_eq!(draft["dirty"], false);
    assert_eq!(
        draft["savedConfigurationRevision"],
        json!(read_stopped(&folder.path).expect("plants").plants[0].saved_configuration_revision)
    );
    assert!(opened["tables"]["models"].is_array());
    assert!(opened["signals"]["status"].is_string(), "{opened}");
}

/// Catches a check of a draft that changes the project.
#[test]
fn a_new_plant_is_checked_and_nothing_is_written() {
    let folder = project("plants-new");
    let new = site(&folder, None);
    let opened = answer(&new, &request(PlantOperation::Open), None).expect("the window");
    assert_eq!(opened["draft"]["persisted"], false);
    let mut edit = request(PlantOperation::Edit);
    edit.draft = Some(opened["draft"].clone());
    edit.action = Some(json!({ "kind": "open" }));
    edit.signals = Some(opened["signals"].clone());
    let checked = answer(&new, &edit, None).expect("the check");
    assert!(checked["draft"].is_object());
    assert_eq!(checked["can_save"], false);
    assert_eq!(
        std::fs::read_to_string(folder.join(FILE)).expect("the file"),
        TANK
    );
}

/// The plant that the setup window saves.
fn heater() -> Value {
    json!({
        "id": "heater",
        "name": "Heater",
        "enabled": true,
        "model": "static_gain",
        "command_sources": ["%QW2"],
        "feedback_targets": ["%IW2"],
        "parameters": { "gain": 2.0 }
    })
}

/// Catches a save that loses the plants or the comments of the project, one that writes over
/// somebody else's change, and one that is not found again.
#[test]
fn a_save_keeps_what_the_project_has_and_refuses_an_old_state() {
    let folder = project("plants-save");
    let before = read_stopped(&folder.path).expect("the plants");
    let opened = before.plants[0].saved_configuration_revision.clone();
    save(&folder.path, &heater(), None).expect("a save");
    let text = std::fs::read_to_string(folder.join(FILE)).expect("the file");
    assert!(
        text.starts_with("# The tank of the filling line."),
        "{text}"
    );
    let after = read_stopped(&folder.path).expect("the plants");
    let names: Vec<&str> = after
        .plants
        .iter()
        .map(|plant| plant.display_name.as_str())
        .collect();
    assert_eq!(names, ["Buffer tank", "Heater"]);

    let refused = save(&folder.path, &heater(), opened.as_deref()).expect_err("an old state");
    assert_eq!(refused.code, "revision_conflict");

    remove(&folder.path, "heater", None).expect("a removal");
    let left = read_stopped(&folder.path).expect("the plants");
    assert_eq!(left.plants.len(), 1);
}

/// Catches two plants of one name on two runtimes under one identity.
#[test]
fn a_plant_is_told_apart_by_its_runtime() {
    let of = |runtime: &str| item(&ItemId(runtime.to_owned()), "tank");
    assert_ne!(of("a"), of("b"));
    assert_eq!(of("a"), of("a"));
}

/// Catches a request for an operation that the runtime does not know answered as a success.
#[test]
fn an_unknown_operation_is_refused() {
    let folder = project("plants-unknown");
    let refused = ask(&folder.path, "plant.fly", json!({})).expect_err("a refusal");
    assert_eq!(refused.code, "unsupported_operation");
}
