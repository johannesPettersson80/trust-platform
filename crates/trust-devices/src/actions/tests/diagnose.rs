//! `Diagnose` of a socket block against a scripted runtime (specification 25 §5.13; specification 49
//! §8 item 4).

use std::time::Instant;

use serde_json::json;
use trust_runtime_client::TargetProbe;

use super::config::{project_target_with, request, seen};
use crate::actions::act;
use crate::fake_runtime::{FakeRuntime, Reply, Script};
use crate::view::tests::fixtures as fx;
use crate::view::types::{Connection, DevicesView, Tone};

/// The topology of a runtime whose program has one TCP client.
fn topology() -> serde_json::Value {
    let mut block = fx::endpoint("Line", "tcp", "Main.Scale", "error");
    block["kind"] = json!("client");
    block["role"] = json!("client");
    block["owned"] = json!(false);
    block["params"] = json!({"link": "tcp:Main.Scale"});
    block["live"] = json!({"connections": 0, "failures": 3, "bytes_in": 0, "bytes_out": 0});
    fx::report(
        "host:line",
        "line",
        &["192.168.1.30"],
        vec![fx::runtime("Line", "Line", "connected", vec![block])],
    )
}

fn block(view: &DevicesView) -> &Connection {
    view.computers
        .iter()
        .flat_map(|computer| &computer.runtimes)
        .flat_map(|runtime| &runtime.connections)
        .find(|connection| connection.protocol == "tcp")
        .expect("the TCP client")
}

/// Catches a socket block without its diagnosis, a diagnosis of another block, a failed step that
/// reads as one that worked, and a result that stands in another panel than its connection's.
#[test]
fn a_diagnosis_lists_what_was_tried_in_the_connections_own_panel() {
    let runtime = FakeRuntime::start(Script::running().answer(
        "comm.diagnose",
        Reply::Result(json!({
            "steps": [
                {"step": "name", "result": "scale.local resolves to 10.0.1.7", "ok": true, "ms": 3},
                {"step": "port", "result": "connection refused by 10.0.1.7:4001", "ok": false, "ms": 1}
            ],
            "cause": "Nothing listens on port 4001 of 10.0.1.7."
        })),
    ));
    let (mut panel, view) = seen(None, vec![project_target_with(&runtime, topology())]);
    let block = block(&view);
    assert!(block.inspector.activity, "its traffic can be read");
    // The block does not connect, so its problem offers what helps.
    let problem = block.inspector.problem.as_ref().expect("its problem");
    let button = problem
        .fix
        .iter()
        .find(|action| action.id == "diagnose")
        .expect("Diagnose");
    let crate::view::types::Op::Rust { action, payload } = &button.op else {
        panic!("{button:?}");
    };

    let reply = act(
        panel.session("dc-test", Instant::now()),
        request(action, payload.clone()),
    );

    assert!(!reply.ok);
    let notice = reply.notice.expect("a notice");
    assert_eq!(notice.pane, format!("inspector:{}", block.id.as_str()));
    assert_eq!(notice.tone, Tone::Error);
    assert_eq!(notice.text, "Nothing listens on port 4001 of 10.0.1.7.");
    let steps: Vec<_> = notice
        .steps
        .iter()
        .map(|step| (step.label.as_str(), step.value.as_str(), step.tone))
        .collect();
    assert_eq!(
        steps,
        [
            (
                "Name",
                "scale.local resolves to 10.0.1.7 (3 ms)",
                Some(Tone::Ok)
            ),
            (
                "Port",
                "connection refused by 10.0.1.7:4001 (1 ms)",
                Some(Tone::Error)
            ),
        ]
    );
    let asked = runtime
        .requests()
        .into_iter()
        .find(|request| request["type"] == "comm.diagnose")
        .expect("the request");
    assert_eq!(asked["params"], json!({"link": "tcp:Main.Scale"}));
}

/// Catches a diagnosis offered while nothing runs the program that opens the connection.
#[test]
fn a_runtime_that_does_not_answer_diagnoses_nothing() {
    let mut silent = fx::probed(
        crate::targets::TargetOrigin::Project,
        "tls://192.168.1.30:9901",
        None,
        TargetProbe::Unreachable,
    );
    silent.live.topology = Some(Ok(topology()));
    let (_panel, view) = seen(None, vec![silent]);
    let block = block(&view);
    assert!(!block.inspector.activity);
}
