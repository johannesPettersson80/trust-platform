//! `Update truST` at an older runtime (specification 25 §5.12).

use serde_json::json;

use std::path::PathBuf;

use super::fixtures::{
    answered, gathered, host, keeps_control, managed, open_project, report, request, runtime,
    runtime_named, status, with_simulator, NOW_MS, SIMULATOR,
};
use super::runtimes::remote;
use crate::gather::ManagedState;
use crate::panes::forms;
use crate::request::RunMode;
use crate::targets::TargetOrigin;
use crate::view::project;
use crate::view::types::{Action, HostEffect, Op, RunTarget};

/// An older runtime offers its update where that can be done from here (specification 25 §5.12): a
/// computer over SSH, a chip by the form that installs it. Catches a hint without a way to follow
/// it, an update that would bring an older truST, and one over SSH for a computer that has none.
#[test]
fn an_older_runtime_offers_its_update() {
    let update = |version: &str, platform: &str| {
        let mut answer = status("running", "admin");
        answer["version"] = json!(version);
        answer["platform"] = json!(platform);
        answer["runtime_id"] = json!("esp32c6-0a1b2c");
        let view = remote(answer, host(RunMode::Online, ""));
        let actions = &runtime_named(&view, "cell").inspector.secondary;
        actions.iter().find(|action| action.id == "update").cloned()
    };
    let computer = update("0.24.70", "linux-aarch64").expect("a computer's update");
    assert_eq!(computer.label, "Update truST");
    assert_eq!(
        computer.op,
        Op::Host {
            effect: HostEffect::UpdateComputer {
                ssh: "192.168.10.31".to_owned()
            }
        }
    );
    assert_eq!(
        computer.confirm.expect("a question").text,
        "Update truST on 192.168.10.31? Every program that runs there stops. Download each one again \
         afterwards: a program of the older truST does not start on the new one. RETAIN variables keep \
         their values."
    );
    let chip = update("0.24.70", "esp32c6").expect("a chip's update");
    let at = "tcp://192.168.10.31:5680";
    assert_eq!(
        chip.op,
        forms::update_chip("esp32c6", "cell", at, "esp32c6-0a1b2c")
    );
    for (version, platform) in [
        ("0.24.75", "linux-aarch64"),
        ("0.25.0", "linux-aarch64"),
        ("0.24.70", "windows-x86_64"),
        ("0.24.70", "stm32u5a9"),
    ] {
        assert_eq!(update(version, platform), None, "{version} {platform}");
    }
}

/// Specification 25 §5.12: `More` has one order, with what a user looks for most often first. Catches an update that
/// stands in front of everything, and one behind the entry that takes the runtime off the canvas.
#[test]
fn more_has_one_order() {
    let mut answer = keeps_control(status("running", "admin"));
    answer["version"] = json!("0.24.70");
    answer["platform"] = json!("linux-aarch64");
    let mut facts = host(RunMode::Online, "");
    facts.settings.additional_endpoints = vec!["tcp://192.168.10.31:5680".to_owned()];
    let view = remote(answer, facts);
    let more = &runtime_named(&view, "cell").inspector.secondary;
    let labels: Vec<&str> = more.iter().map(|action| action.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Set as run target",
            "Restart",
            "Identify",
            "Connect",
            "Update truST",
            "Remove from the canvas"
        ]
    );
    // Nobody here knows whether a runtime elsewhere saves its values, so that the question promises none.
    let restart = more[1].confirm.as_ref().expect("a question");
    assert!(
        restart
            .text
            .ends_with("RETAIN variables keep their values where the runtime saves them."),
        "{}",
        restart.text
    );
}

const PACKING: &str = "tcp://127.0.0.1:9902";

/// The panels of the runtime `Packing` of this computer, whose own project has `src/main.st`, and of the
/// Simulator beside it, both with the program in `state`. `debugged` are the endpoints that a debug session
/// of the window is attached to.
fn panels(state: &str, debugged: &[&str]) -> [Vec<Action>; 2] {
    let said = |name: &str| {
        let picture = report(
            "host:line-pc",
            "line-pc",
            &["127.0.0.1"],
            vec![runtime(name, name, "connected", Vec::new())],
        );
        (status(state, "admin"), picture)
    };
    let (answer, picture) = said("RESOURCE");
    let simulator = answered(TargetOrigin::Simulator, SIMULATOR, None, answer, picture);
    let packing = managed(
        "Packing",
        PACKING,
        ManagedState::Running,
        Some(said("Packing")),
    );
    let mut project_files = open_project();
    let source = PathBuf::from("/work/line1/runtimes/Packing/src/main.st");
    (project_files.managed_sources).insert("Packing".to_owned(), source);
    let mut facts = with_simulator(host(RunMode::Simulate, ""), false);
    facts.debugged = debugged.iter().map(|&at| at.to_owned()).collect();
    let view = project(
        &gathered(project_files, vec![simulator, packing]),
        &request(facts),
        None,
        NOW_MS,
    );
    ["Packing", "Simulator"].map(|name| {
        let panel = &runtime_named(&view, name).inspector;
        panel
            .primary
            .iter()
            .chain(&panel.secondary)
            .cloned()
            .collect()
    })
}

/// Specification 25 §5.12: a runtime that this computer runs from a folder of its own runs the program there, and
/// nothing on the canvas said which one that is. Catches a panel without the way to that program, one that
/// opens the source of the open project, and the entry at the Simulator, which runs the open project.
#[test]
fn a_runtime_of_this_computer_opens_its_own_program() {
    let [packing, simulator] = panels("running", &[]);
    let open = packing.iter().find(|action| action.id == "open_program");
    let open = open.expect("the way to its program");
    assert_eq!((open.label.as_str(), open.enabled), ("Open program", true));
    assert_eq!(
        open.op,
        Op::Host {
            effect: HostEffect::OpenDocument {
                path: "/work/line1/runtimes/Packing/src/main.st".to_owned(),
                line: None,
            }
        }
    );
    assert!(simulator.iter().all(|action| action.id != "open_program"));
}

/// Specification 25 §5.2, §5.12 and §6.1: what the user changed in the own program of such a runtime is brought to it
/// while it runs, by the button that the side panel has for it. Catches the panel that offered only a restart, the
/// button at a program that does not run, which gets every change with its next `Start`, and a `Download`, which such
/// a runtime does not take.
#[test]
fn a_runtime_of_this_computer_gets_a_change_of_its_running_program() {
    for (state, runs) in [
        ("running", true),
        ("paused", true),
        ("faulted", true),
        ("stopped", false),
    ] {
        let [packing, simulator] = panels(state, &[]);
        let change = packing
            .iter()
            .find(|action| action.id == "transfer")
            .map(|action| (action.label.as_str(), action.enabled, action.op.clone()));
        let op = Op::Host {
            effect: HostEffect::Control {
                target: RunTarget {
                    id: "Packing".to_owned(),
                    endpoint: Some(PACKING.to_owned()),
                    label: "Packing".to_owned(),
                },
                control: "onlineChange".to_owned(),
            },
        };
        assert_eq!(
            change,
            runs.then_some(("Online Change", true, op)),
            "{state}"
        );
        assert!(simulator.iter().all(|action| action.id != "transfer"));
    }
}

/// Specification 25 §6.1: `Debug` is `End Debug` while the debugger is attached, in the panel of that runtime as in
/// the side panel. Catches the panel of 23 December 2026, which offered `Debug` to a runtime that was being
/// debugged, and one that ends the session of another runtime.
#[test]
fn the_panel_ends_the_debug_session_of_its_runtime() {
    let debugging = |debugged: &[&str]| {
        let [packing, _] = panels("running", debugged);
        let named = |label: &str| packing.iter().any(|action| action.label == label);
        (named("Debug"), named("End Debug"))
    };
    assert_eq!(debugging(&[]), (true, false));
    assert_eq!(debugging(&["tcp://127.0.0.1:9903"]), (true, false));
    assert_eq!(debugging(&[PACKING]), (false, true));
}
