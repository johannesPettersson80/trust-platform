//! Where the computers and their runtimes stand (specification 25 §5.14): in the order in which they
//! were added, whatever they do and wherever the program goes.

use serde_json::json;
use trust_runtime_client::TargetProbe;

use super::fixtures::{
    answered, configured_project, gathered, host, managed, probed, project, report, request,
    runtime, status, NOW_MS,
};
use crate::gather::{ManagedState, TargetReport};
use crate::request::RunMode;
use crate::targets::TargetOrigin;
use crate::view::project as project_view;
use crate::view::types::DevicesView;

const FILLING: &str = "tcp://127.0.0.1:9900";
const CAPPING: &str = "tcp://127.0.0.1:9901";
/// Two PLCs that the user added by their addresses, the press first.
const PRESS: &str = "tcp://192.168.10.31:5680";
const PACKER: &str = "tcp://192.168.10.32:5680";

/// What the runtime at `endpoint`, on the computer `name`, answers.
fn answers(name: &str, ip: &str, endpoint: &str) -> (serde_json::Value, serde_json::Value) {
    let mut own = runtime(name, "RESOURCE", "connected", Vec::new());
    own["control_endpoint"] = json!(endpoint);
    let host = format!("host:{name}");
    (
        status("running", "admin"),
        report(&host, name, &[ip], vec![own]),
    )
}

/// The run target at `endpoint`, which answers when it `runs`.
fn run_target(name: &str, ip: &str, endpoint: &str, runs: bool) -> TargetReport {
    at(TargetOrigin::Project, name, ip, endpoint, runs)
}

fn at(origin: TargetOrigin, name: &str, ip: &str, endpoint: &str, runs: bool) -> TargetReport {
    if runs {
        let (status, topology) = answers(name, ip, endpoint);
        answered(origin, endpoint, None, status, topology)
    } else {
        probed(origin, endpoint, None, TargetProbe::Unreachable)
    }
}

/// The names of the runtimes of each computer, as the canvas shows them from left to right.
fn places(view: &DevicesView) -> Vec<(&str, Vec<&str>)> {
    view.computers
        .iter()
        .map(|computer| {
            let runtimes = computer.runtimes.iter();
            (
                computer.heading.as_str(),
                runtimes.map(|runtime| runtime.name.as_str()).collect(),
            )
        })
        .collect()
}

/// Two runtimes of `fleet.toml` stay where they are while one starts, the other starts, and the one
/// that was added last becomes the run target, running or not. Catches the two cards that change places
/// under the user's hand when they press `Start`.
#[test]
fn a_runtime_keeps_its_place_when_it_starts_or_becomes_the_run_target() {
    let line = |name: &str, endpoint: &str, runs: bool| {
        let state = if runs {
            ManagedState::Running
        } else {
            ManagedState::Stopped
        };
        let given = runs.then(|| answers("line-pc", "127.0.0.1", endpoint));
        managed(name, endpoint, state, given)
    };
    for (then, filling, capping, chosen) in [
        ("nothing runs", false, false, false),
        ("Filling runs", true, false, false),
        ("Capping runs", false, true, false),
        ("both run", true, true, false),
        ("Capping is the run target", true, true, true),
        ("the run target stopped", true, false, true),
    ] {
        let mut targets = vec![
            line("Filling", FILLING, filling),
            line("Capping", CAPPING, capping),
        ];
        let mut facts = host(RunMode::Simulate, "");
        if chosen {
            facts = host(RunMode::Online, CAPPING);
            targets.insert(0, run_target("line-pc", "127.0.0.1", CAPPING, capping));
        }
        let view = project_view(
            &gathered(project(configured_project()), targets),
            &request(facts),
            None,
            NOW_MS,
        );
        assert_eq!(
            places(&view),
            [("This computer", vec!["Simulator", "Filling", "Capping"])],
            "{then}"
        );
    }
}

/// This computer stands first and the others in the order in which their runtimes were added, also
/// when the last one is the run target and while one does not answer. Catches the computer that jumps
/// in front of this one as soon as the program goes there.
#[test]
fn a_computer_keeps_its_place_when_its_runtime_becomes_the_run_target() {
    let press =
        |origin, runs| -> TargetReport { at(origin, "press", "192.168.10.31", PRESS, runs) };
    let packer =
        |origin, runs| -> TargetReport { at(origin, "packer", "192.168.10.32", PACKER, runs) };
    let (project_target, added) = (TargetOrigin::Project, TargetOrigin::Configured);
    for (then, endpoint, targets) in [
        (
            "both run",
            "",
            vec![press(added, true), packer(added, true)],
        ),
        (
            "the press is off",
            "",
            vec![press(added, false), packer(added, true)],
        ),
        (
            "the packer is off",
            "",
            vec![press(added, true), packer(added, false)],
        ),
        (
            "the packer is the run target",
            PACKER,
            vec![packer(project_target, true), press(added, true)],
        ),
        (
            "the packer is the run target and the press is off",
            PACKER,
            vec![packer(project_target, true), press(added, false)],
        ),
        (
            "the press is the run target",
            PRESS,
            vec![press(project_target, true), packer(added, true)],
        ),
    ] {
        let mode = if endpoint.is_empty() {
            RunMode::Simulate
        } else {
            RunMode::Online
        };
        let mut facts = host(mode, endpoint);
        facts.settings.additional_endpoints = vec![PRESS.to_owned(), PACKER.to_owned()];
        let view = project_view(
            &gathered(project(configured_project()), targets),
            &request(facts),
            None,
            NOW_MS,
        );
        let headings: Vec<&str> = places(&view).iter().map(|(heading, _)| *heading).collect();
        assert_eq!(
            headings,
            [
                "This computer",
                "Computer 192.168.10.31",
                "Computer 192.168.10.32"
            ],
            "{then}"
        );
    }
}
