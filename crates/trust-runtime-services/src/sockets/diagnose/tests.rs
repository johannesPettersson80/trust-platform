//! `comm.diagnose` through the control request pipeline (specification 49 §8 item 4): the
//! answer's members, a link that no block has, its parameters and the Engineer role. The expected
//! answers are written out from the item's form of the answer.

use alloc::format;
use alloc::string::String;
use alloc::vec;

use serde_json::{json, Value};
use trust_runtime_core::sockets::diagnose::{Report, Step, StepKind};

use crate::access::AccessRole;
use crate::dispatch::prepare_line;
use crate::ports::Diagnosis;
use crate::tests::fake_host::FakeHost;

const LINK: &str = "tcp:Station.Scale";

/// The item's example: the port refuses the test connection.
fn refused() -> Report {
    Report {
        steps: vec![
            Step {
                kind: StepKind::List,
                result: String::from("allowed by \"10.0.1.0/24:102\""),
                ok: true,
                ms: 0,
            },
            Step {
                kind: StepKind::Port,
                result: String::from("connection refused by 10.0.1.7:102 (S7 communication)"),
                ok: false,
                ms: 1,
            },
        ],
        cause: String::from(
            "Nothing listens on port 102 (S7 communication) of 10.0.1.7: the host refused the \
             test connection in 1 ms.",
        ),
    }
}

fn host() -> FakeHost {
    host_answering(Diagnosis::Done(refused()))
}

/// A host whose one block's diagnosis is `diagnosis`.
fn host_answering(diagnosis: Diagnosis) -> FakeHost {
    FakeHost {
        diagnosis: Some((LINK, diagnosis)),
        ..FakeHost::running()
    }
}

fn answer(host: &FakeHost, line: &str) -> Value {
    serde_json::from_str(&prepare_line(line, host, Some("unix")).response).expect("response JSON")
}

/// Catches a step without its name, result, outcome or time, or a missing cause.
#[test]
fn comm_diagnose_answers_the_steps_and_the_cause() {
    let answer = answer(
        &host(),
        r#"{"id":1,"type":"comm.diagnose","params":{"link":"tcp:Station.Scale"}}"#,
    );
    assert_eq!(answer["ok"], json!(true), "{answer}");
    assert_eq!(
        answer["result"],
        json!({
            "steps": [
                {"step": "list", "result": "allowed by \"10.0.1.0/24:102\"", "ok": true, "ms": 0},
                {
                    "step": "port",
                    "result": "connection refused by 10.0.1.7:102 (S7 communication)",
                    "ok": false,
                    "ms": 1,
                },
            ],
            "cause": "Nothing listens on port 102 (S7 communication) of 10.0.1.7: the host \
                      refused the test connection in 1 ms.",
        })
    );
}

/// Catches a mistyped link answered as a diagnosis of nothing.
#[test]
fn a_link_that_no_tcp_or_udp_block_has_is_refused() {
    let answer = answer(
        &host(),
        r#"{"id":2,"type":"comm.diagnose","params":{"link":"tcp:Station.Other"}}"#,
    );
    assert_eq!(answer["ok"], json!(false));
    assert_eq!(
        answer["error"],
        json!("no block for 'tcp:Station.Other': no TCP or UDP block has this link")
    );
    assert_eq!(answer["error_code"], json!("no_block"));
}

/// Specification 11's `invalid params`. Catches a request without its link, or with a member
/// the request does not take, that runs.
#[test]
fn a_request_without_its_link_is_refused() {
    for params in [
        r"{}",
        r#"{"link":7}"#,
        r#"{"link":"tcp:Station.Scale","after":1}"#,
    ] {
        let line = format!(r#"{{"id":3,"type":"comm.diagnose","params":{params}}}"#);
        let answer = answer(&host(), &line);
        assert_eq!(answer["ok"], json!(false), "{params}: {answer}");
        let error = answer["error"].as_str().unwrap_or_default();
        assert!(error.starts_with("invalid params: "), "{params}: {answer}");
    }
}

/// §8 item 4: the diagnosis makes connections from the runtime's computer, which only the
/// Engineer role may ask for. Catches a Viewer that can.
#[test]
fn only_the_engineer_role_diagnoses() {
    let host = FakeHost {
        requires_auth: true,
        pairing: Some(("viewer-token", AccessRole::Viewer)),
        ..host()
    };
    let answer = answer(
        &host,
        r#"{"id":4,"type":"comm.diagnose","auth":"viewer-token","params":{"link":"tcp:Station.Scale"}}"#,
    );
    assert_eq!(answer["ok"], json!(false));
    assert_eq!(answer["error"], json!("forbidden: requires role engineer"));
}

/// Specification 34 PORT-05, "A diagnosis of a socket block": a runtime whose network is polled
/// between the scans accepts the request with `{"diagnosis": "running"}`, which its loop replaces by
/// the report when the steps end. Catches a deferred diagnosis that is refused, one answered with a
/// report of no steps, and an acceptance that says nothing of a diagnosis running.
#[test]
fn a_diagnosis_that_goes_on_over_several_passes_is_accepted_as_running() {
    let answer = answer(
        &host_answering(Diagnosis::Deferred),
        r#"{"id":5,"type":"comm.diagnose","params":{"link":"tcp:Station.Scale"}}"#,
    );
    assert_eq!(answer["ok"], json!(true), "{answer}");
    assert_eq!(answer["result"], json!({"diagnosis": "running"}));
}

/// Specification 49 §8 item 4: a diagnosis that finds another running is refused with a text that
/// says to ask again when it ended; two diagnoses never share the network's one question. Catches a
/// second diagnosis that is accepted and a refusal that names no remedy.
#[test]
fn a_diagnosis_asked_while_another_runs_is_refused() {
    let answer = answer(
        &host_answering(Diagnosis::Busy),
        r#"{"id":6,"type":"comm.diagnose","params":{"link":"tcp:Station.Scale"}}"#,
    );
    assert_eq!(answer["ok"], json!(false), "{answer}");
    assert_eq!(
        answer["error"],
        json!("a diagnosis is running: ask again when it has ended")
    );
}
