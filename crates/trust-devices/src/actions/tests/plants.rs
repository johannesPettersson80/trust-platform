//! The actions of a simulated plant against a project in a folder of its own (specification 47 §13
//! and §16).

use std::time::Instant;

use serde_json::{json, Value};

use super::config::{named, request};
use super::undo::button;
use crate::actions::act;
use crate::plants::{read_stopped, FILE};
use crate::request::{ActRequest, RunMode};
use crate::session::Sessions;
use crate::test_project::TempFolder;
use crate::view::tests::fixtures as fx;
use crate::view::types::{DevicesView, HostEffect, Op, Pane, UiOp};

const TANK: &str = "[simulation]\nenabled = true\n\n[[plants]]\nid = \"tank\"\n\
    name = \"Buffer tank\"\nmodel = \"static_gain\"\ncommand_sources = [\"%QW0\"]\n\
    feedback_targets = [\"%IW0\"]\n\n[plants.parameters]\ngain = 1.0\n";

/// A panel that shows the simulator of the project in `folder` with its plants.
fn seen(folder: &TempFolder) -> (Sessions, DevicesView) {
    let mut project = fx::open_project();
    project.projects = vec![folder.path.clone()];
    project.chosen = Some(folder.path.clone());
    let mut gathered = fx::gathered(project, Vec::new());
    gathered.plants.saved = [(folder.path.clone(), read_stopped(&folder.path))].into();
    let view = crate::view::project(
        &gathered,
        &fx::request(fx::host(RunMode::Simulate, "")),
        None,
        fx::NOW_MS,
    );
    let mut panel = Sessions::default();
    panel
        .session("dc-test", Instant::now())
        .remember(&gathered, &view);
    (panel, view)
}

fn save(payload: Value, plant: Value) -> ActRequest {
    let mut save = request("plant.save", payload);
    save.values.insert("plant".to_owned(), plant);
    save
}

fn names(folder: &TempFolder) -> Vec<String> {
    read_stopped(&folder.path)
        .expect("the plants")
        .plants
        .into_iter()
        .map(|plant| plant.display_name)
        .collect()
}

/// Catches a plant that is saved into another project, a window that stays open, and a save that
/// nobody can take back.
#[test]
fn a_saved_plant_is_selected_and_can_be_undone() {
    let folder = TempFolder::new("plant-act-save");
    folder.write(FILE, TANK);
    let (mut panel, view) = seen(&folder);
    let simulator = named(&view, "Simulator");
    let session = panel.session("dc-test", Instant::now());
    let heater = json!({
        "id": "heater", "name": "Heater", "enabled": true, "model": "static_gain",
        "command_sources": ["%QW2"], "feedback_targets": ["%IW2"], "parameters": {"gain": 2.0}
    });

    let reply = act(
        session,
        save(json!({"runtime": simulator.id, "pane": "plant"}), heater),
    );

    assert!(reply.ok, "{reply:?}");
    assert!(reply.close_pane);
    let item = crate::plants::item(&simulator.id, "heater");
    let notice = reply.notice.expect("a notice");
    assert_eq!(notice.pane, format!("inspector:{}", item.as_str()));
    assert_eq!(notice.text, "Heater is saved");
    assert_eq!(reply.effects, [HostEffect::Select { item }]);
    assert_eq!(names(&folder), ["Buffer tank", "Heater"]);

    let undone = act(session, request("project.undo", button(Some(&notice))));
    assert!(undone.ok, "{undone:?}");
    assert_eq!(names(&folder), ["Buffer tank"]);
}

/// Catches a save over somebody else's change, and a window that then has no way on.
#[test]
fn a_plant_that_changed_meanwhile_is_not_written_over() {
    let folder = TempFolder::new("plant-act-conflict");
    folder.write(FILE, TANK);
    let (mut panel, view) = seen(&folder);
    let simulator = named(&view, "Simulator");
    let item = crate::plants::item(&simulator.id, "tank");
    let opened = read_stopped(&folder.path).expect("plants").plants[0]
        .saved_configuration_revision
        .clone();
    folder.write(FILE, &TANK.replace("gain = 1.0", "gain = 3.0"));
    let tank = json!({
        "id": "tank", "name": "Buffer tank", "enabled": true, "model": "static_gain",
        "command_sources": ["%QW0"], "feedback_targets": ["%IW0"], "parameters": {"gain": 2.0}
    });

    let reply = act(
        panel.session("dc-test", Instant::now()),
        save(
            json!({"runtime": simulator.id, "plant": item, "revision": opened, "pane": "plant"}),
            tank,
        ),
    );

    assert!(!reply.ok);
    assert!(!reply.close_pane);
    let notice = reply.notice.expect("a notice");
    assert_eq!(notice.pane, "plant");
    assert_eq!(
        notice.text,
        "The saved plant changed since you opened this window"
    );
    assert_eq!(
        notice.actions[0].op,
        Op::Ui {
            ui: UiOp::Open {
                pane: Pane::Plant {
                    runtime: simulator.id.clone(),
                    plant: Some(item),
                }
            }
        }
    );
    let text = std::fs::read_to_string(folder.join(FILE)).expect("the file");
    assert!(text.contains("gain = 3.0"), "{text}");
}

/// Catches the wrong plant removed, and a removal that nobody can take back.
#[test]
fn a_removed_plant_leaves_the_project_and_comes_back_with_undo() {
    let folder = TempFolder::new("plant-act-remove");
    folder.write(FILE, TANK);
    let (mut panel, view) = seen(&folder);
    let simulator = named(&view, "Simulator");
    let item = crate::plants::item(&simulator.id, "tank");
    let session = panel.session("dc-test", Instant::now());

    let reply = act(
        session,
        request(
            "plant.remove",
            json!({"runtime": simulator.id, "connection": item}),
        ),
    );

    assert!(reply.ok, "{reply:?}");
    let notice = reply.notice.expect("a notice");
    assert_eq!(notice.text, "Buffer tank is removed");
    assert_eq!(names(&folder), Vec::<String>::new());
    let undone = act(session, request("project.undo", button(Some(&notice))));
    assert!(undone.ok, "{undone:?}");
    assert_eq!(names(&folder), ["Buffer tank"]);
}
