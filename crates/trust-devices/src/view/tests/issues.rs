//! The issues list, the summary strip and the banner (specification 25 §5.10 and §5.11).
//! The simulator's failed start appears once.

use serde_json::json;
use trust_runtime_client::ControlError;

use super::fixtures::{
    answered, host, report, runtime, runtime_named, status, with_failed_start, with_simulator,
};
use super::peers::{peer, plain, view_of, PEER};
use crate::request::RunMode;
use crate::targets::TargetOrigin;
use crate::topology::tests::fixtures::fleet_topology;
use crate::view::types::{HostEffect, Op, Pane, Severity, Tone, UiOp};

/// The start failure of the TypeScript test.
const PORT_IN_USE: &str = "The runtime port is already in use.";

#[test]
fn issues_list_every_fault_once_grouped_by_item() {
    let mut topology = fleet_topology();
    let modbus = &mut topology["hosts"][0]["runtimes"][0]["endpoints"][0];
    modbus["health"] = json!("error");
    modbus["detail"] = json!("Unit 1 does not answer.");
    let view = view_of(
        vec![peer(PEER, "running", topology, None)],
        with_failed_start(host(RunMode::Simulate, ""), "port_conflict", PORT_IN_USE),
        plain(),
    );
    let listed: Vec<_> = view
        .issues
        .groups
        .iter()
        .flat_map(|group| {
            group.issues.iter().map(move |issue| {
                (
                    group.item_name.as_str(),
                    issue.text.as_str(),
                    issue.severity,
                )
            })
        })
        .collect();
    assert_eq!(
        listed,
        [
            ("Simulator", "It did not start", Severity::Error),
            (
                "Modbus meter",
                "The device does not answer",
                Severity::Error
            ),
            (
                "MQTT broker",
                "The broker refuses the connection",
                Severity::Warning
            ),
            ("truST mesh", "The mesh does not run", Severity::Warning),
        ],
        "every fault once, grouped by item in the order of the canvas"
    );
    assert_eq!(
        runtime_named(&view, "Line runtime").state.word,
        "Running",
        "a failing device does not hide that the program runs"
    );
    for group in &view.issues.groups {
        let item = group.item.clone().expect("each issue belongs to its item");
        for issue in &group.issues {
            assert_eq!(
                issue.show.as_ref().map(|show| &show.op),
                Some(&Op::Ui {
                    ui: UiOp::Focus { item: item.clone() }
                }),
                "{}: Show zooms to its item",
                issue.text
            );
        }
    }
    let retry = view.issues.groups[0].issues[0]
        .recovery
        .as_ref()
        .expect("the failed start's recovery");
    assert_eq!(
        (retry.label.as_str(), &retry.op),
        (
            "Start",
            &Op::Host {
                effect: HostEffect::StartSimulator
            }
        )
    );
    let button = &view.issues.button;
    assert_eq!(
        (
            button.text.as_str(),
            button.tone,
            button.faults,
            button.warnings
        ),
        ("4 problems", Tone::Error, 2, 2)
    );
}

#[test]
fn issue_severity_has_its_word_and_tone() {
    // A runtime whose Modbus meter does not answer and whose MQTT broker connection is degraded,
    // with the simulator's failed start: a fault and a warning, each with the word and tone of
    // its severity (specification 25 §5.11).
    let mut topology = fleet_topology();
    let modbus = &mut topology["hosts"][0]["runtimes"][0]["endpoints"][0];
    modbus["health"] = json!("error");
    modbus["detail"] = json!("Unit 1 does not answer.");
    let view = view_of(
        vec![peer(PEER, "running", topology, None)],
        with_failed_start(host(RunMode::Simulate, ""), "port_conflict", PORT_IN_USE),
        plain(),
    );
    let listed: Vec<(&str, &str, Tone)> = view
        .issues
        .groups
        .iter()
        .flat_map(|group| &group.issues)
        .map(|issue| {
            (
                issue.text.as_str(),
                issue.severity_word.as_str(),
                issue.severity_tone,
            )
        })
        .collect();
    assert_eq!(
        listed,
        [
            ("It did not start", "Fault", Tone::Error),
            ("The device does not answer", "Fault", Tone::Error),
            (
                "The broker refuses the connection",
                "Warning",
                Tone::Warning
            ),
            ("The mesh does not run", "Warning", Tone::Warning),
        ],
        "each issue carries the word and tone of its own severity"
    );
}

#[test]
fn summary_counts_running_faults_and_warnings() {
    let packer = report(
        "host:packer",
        "packer",
        &["192.168.77.20"],
        vec![runtime("packer", "Packer", "stopped", Vec::new())],
    );
    let targets = || {
        vec![
            peer(PEER, "running", fleet_topology(), None),
            peer("tcp://192.168.77.20:5680", "stopped", packer.clone(), None),
        ]
    };
    let view = view_of(targets(), host(RunMode::Simulate, ""), plain());
    let summary = &view.summary;
    assert_eq!(
        (
            summary.computers,
            summary.runtimes,
            summary.connections,
            summary.running,
            summary.faults,
            summary.warnings
        ),
        (3, 3, 3, 1, 0, 2)
    );
    assert_eq!(
        (
            summary.text.as_str(),
            summary.problems.word.as_str(),
            summary.problems.tone
        ),
        ("1 of 3 runtimes running", "2 warnings", Tone::Warning),
        "nothing is said of the faults that are not there"
    );
    assert_eq!(
        summary.open_issues.op,
        Op::Ui {
            ui: UiOp::Open { pane: Pane::Issues }
        },
        "the summary strip opens the issues list"
    );
    let simulating = view_of(
        targets(),
        with_simulator(host(RunMode::Simulate, ""), false),
        plain(),
    );
    assert_eq!(
        simulating.summary.text, "2 of 3 runtimes running",
        "a running runtime counts while one of its connections is degraded"
    );
}

#[test]
fn the_banner_shows_only_reports_that_could_not_be_read() {
    // The simulator's state is on its own card, so that no banner repeats it.
    for quiet in [
        with_failed_start(host(RunMode::Simulate, ""), "port_conflict", PORT_IN_USE),
        host(RunMode::Simulate, ""),
        with_simulator(host(RunMode::Simulate, ""), false),
    ] {
        assert_eq!(view_of(Vec::new(), quiet, plain()).banner, None);
    }

    let mut unread = answered(
        TargetOrigin::Configured,
        "tcp://192.168.77.12:5680",
        None,
        status("running", "admin"),
        json!({}),
    );
    unread.live.topology = Some(Err(ControlError::transport("connection reset")));
    let view = view_of(vec![unread], host(RunMode::Simulate, ""), plain());
    let text = "The devices of tcp://192.168.77.12:5680 cannot be read: connection reset";
    let banner = view.banner.as_ref().expect("a banner");
    assert_eq!(
        (banner.tone, banner.text.clone()),
        (Tone::Error, text.to_owned())
    );
    let general = &view.issues.groups[0];
    assert_eq!(
        (
            general.item.as_ref(),
            general.item_name.as_str(),
            general.issues[0].text.as_str()
        ),
        (None, "General", text),
        "a report of no item is listed first, under General"
    );
}
