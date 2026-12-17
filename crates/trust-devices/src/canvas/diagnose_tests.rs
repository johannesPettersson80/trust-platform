//! `diagnose` of `trust-lsp.devicesCanvasAct` (specification 25 §5.13 and §5.15): a socket block's
//! link tested at a scripted runtime, whose steps the drawer shows as `trust-runtime ctl diagnose`
//! prints them. The expected values are worked out from the example of specification 49 §8 item 4.

use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::canvas::{act, CanvasActRequest, LiveRuntime};
use crate::fake_runtime::{FakeRuntime, Reply, Script};

const LINK: &str = "tcp:Station.Scale";

/// The `diagnose` action for the block `LINK`, sent to `runtime`, or with no runtime.
fn request(runtime: Option<&FakeRuntime>) -> CanvasActRequest {
    CanvasActRequest {
        op: "diagnose".to_string(),
        project: None,
        runtime: runtime.map(|runtime| LiveRuntime {
            endpoint: runtime.endpoint.clone(),
            token: None,
        }),
        args: json!({ "link": LINK }),
    }
}

/// The drawer's result of `request`; the reply changes nothing, refreshes nothing and has no
/// notice, as the drawer shows the result.
fn result(request: &CanvasActRequest) -> Value {
    let reply = act(request).expect("diagnose is an action of the canvas");
    assert!(!reply.applied && !reply.refresh, "{reply:?}");
    assert_eq!(reply.notice, None);
    reply.result.expect("the drawer's result")
}

/// The answer of `comm.diagnose` in specification 49 §8 item 4's example of `ctl diagnose`.
fn example_answer() -> Value {
    json!({
        "steps": [
            {"step": "name", "result": "scale.plant.local resolves to 10.0.1.7", "ok": true, "ms": 3},
            {"step": "list", "result": "10.0.1.7 allowed by \"10.0.1.0/24:4001\"", "ok": true, "ms": 0},
            {"step": "route", "result": "10.0.1.7 from 10.0.1.2", "ok": true, "ms": 0},
            {"step": "port", "result": "connection refused by 10.0.1.7:4001 (os error 111)", "ok": false, "ms": 1},
            {"step": "connection", "result": "Failed · scale.plant.local:4001, attempt 37, next in 4 s", "ok": false, "ms": 0}
        ],
        "cause": "Nothing listens on port 4001 of 10.0.1.7: the host refused the test connection in 1 ms."
    })
}

/// Catches steps in other words than `ctl diagnose` prints (`ok` or `failed`, `3 ms`), a step's
/// outcome lost, which colours a failed step as working, the cause dropped, a diagnosis read as
/// working while a step failed, and a request for another block or of another type.
#[test]
fn a_diagnosis_answers_each_step_as_ctl_diagnose_prints_it_and_the_cause() {
    let runtime = FakeRuntime::start(
        Script::default().answer("comm.diagnose", Reply::Result(example_answer())),
    );
    assert_eq!(
        result(&request(Some(&runtime))),
        json!({
            "steps": [
                {"step": "name", "outcome": "ok", "time": "3 ms", "result": "scale.plant.local resolves to 10.0.1.7", "ok": true},
                {"step": "list", "outcome": "ok", "time": "0 ms", "result": "10.0.1.7 allowed by \"10.0.1.0/24:4001\"", "ok": true},
                {"step": "route", "outcome": "ok", "time": "0 ms", "result": "10.0.1.7 from 10.0.1.2", "ok": true},
                {"step": "port", "outcome": "failed", "time": "1 ms", "result": "connection refused by 10.0.1.7:4001 (os error 111)", "ok": false},
                {"step": "connection", "outcome": "failed", "time": "0 ms", "result": "Failed · scale.plant.local:4001, attempt 37, next in 4 s", "ok": false}
            ],
            "cause": "Nothing listens on port 4001 of 10.0.1.7: the host refused the test connection in 1 ms.",
            "ok": false
        })
    );
    let asked: Vec<(Value, Value)> = runtime
        .requests()
        .into_iter()
        .map(|request| (request["type"].clone(), request["params"].clone()))
        .collect();
    assert_eq!(asked, [(json!("comm.diagnose"), json!({ "link": LINK }))]);
}

/// Catches the 4 seconds that a read of the traffic waits: a block's `Timeout` may be longer, and
/// its port step waits for it (specification 49 §8 item 4), so such a diagnosis would show an
/// error in place of its steps. The runtime answers after 4.5 seconds.
#[test]
fn the_drawer_waits_for_a_diagnosis_that_takes_longer_than_a_read() {
    let working = json!({
        "steps": [{"step": "connection", "result": "Connected · 10.0.1.7:4001", "ok": true, "ms": 0}],
        "cause": "The link works."
    });
    let runtime = FakeRuntime::start(
        Script::default()
            .answer("comm.diagnose", Reply::Result(working))
            .delayed(Duration::from_millis(4_500)),
    );
    let started = Instant::now();
    let answered = result(&request(Some(&runtime)));
    assert!(started.elapsed() >= Duration::from_millis(4_500));
    assert_eq!(
        answered,
        json!({
            "steps": [{"step": "connection", "outcome": "ok", "time": "0 ms", "result": "Connected · 10.0.1.7:4001", "ok": true}],
            "cause": "The link works.",
            "ok": true
        })
    );
}

/// Catches a diagnosis sent without the block's runtime, and a drawer left without a reason. The
/// runtime's refusal shows as it is: the fake runtime refuses with the code `no_block`, whose text
/// it gives as `no block`.
#[test]
fn without_steps_the_drawer_shows_why() {
    assert_eq!(
        result(&request(None)),
        json!({ "error": "No runtime to diagnose tcp:Station.Scale: start or connect the block's runtime." })
    );
    let refusing =
        FakeRuntime::start(Script::default().answer("comm.diagnose", Reply::Refuse("no_block")));
    assert_eq!(
        result(&request(Some(&refusing))),
        json!({ "error": "no block" })
    );
    let gone = {
        let runtime = FakeRuntime::start(Script::default());
        runtime.endpoint.clone()
    };
    let unreachable = CanvasActRequest {
        runtime: Some(LiveRuntime {
            endpoint: gone,
            token: None,
        }),
        ..request(None)
    };
    let answered = result(&unreachable);
    assert_eq!(answered.as_object().map(serde_json::Map::len), Some(1));
    assert!(
        answered["error"]
            .as_str()
            .is_some_and(|text| !text.is_empty()),
        "{answered}"
    );
}
