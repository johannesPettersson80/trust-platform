//! A socket block's link tested step by step, as a client reads it (specification 49 §8 item 4):
//! answers of `comm.diagnose` written out by hand, and the lines `trust-runtime ctl diagnose`
//! prints, as the item's example prints them.

use serde_json::json;

use crate::diagnose::{diagnosis, Diagnosis, Step};
use crate::ControlError;

fn step(name: &str, ok: bool, ms: u64, result: &str) -> Step {
    Step {
        step: name.to_string(),
        result: result.to_string(),
        ok,
        ms,
    }
}

/// The item's example of `ctl diagnose`. Catches columns other than the example's, which a reader
/// lines up by eye, and `ok` or `failed` swapped.
#[test]
fn the_steps_print_in_the_columns_of_the_example() {
    let lines: Vec<String> = [
        step("name", true, 3, "scale.plant.local resolves to 10.0.1.7"),
        step("list", true, 0, "10.0.1.7 allowed by \"10.0.1.0/24:4001\""),
        step("route", true, 0, "10.0.1.7 from 10.0.1.2"),
        step("port", false, 1, "connection refused by 10.0.1.7:4001"),
        step("connection", false, 0, "Failed · scale.plant.local:4001"),
    ]
    .iter()
    .map(Step::line)
    .collect();
    assert_eq!(
        lines,
        [
            "name        ok        3 ms  scale.plant.local resolves to 10.0.1.7",
            "list        ok        0 ms  10.0.1.7 allowed by \"10.0.1.0/24:4001\"",
            "route       ok        0 ms  10.0.1.7 from 10.0.1.2",
            "port        failed    1 ms  connection refused by 10.0.1.7:4001",
            "connection  failed    0 ms  Failed · scale.plant.local:4001",
        ]
    );
}

/// Catches a step's outcome or time lost from the answer, and a diagnosis read as working when a
/// step failed, which `ctl diagnose` would end with 0.
#[test]
fn an_answer_is_read_step_by_step_and_fails_with_any_failed_step() {
    let answer = json!({
        "steps": [
            {"step": "list", "result": "allowed by \"10.0.1.0/24:102\"", "ok": true, "ms": 0},
            {"step": "port", "result": "connection refused by 10.0.1.7:102", "ok": false, "ms": 1},
        ],
        "cause": "Nothing listens on port 102 of 10.0.1.7.",
    });
    let read = diagnosis(&answer).expect("a diagnosis");
    assert_eq!(
        read,
        Diagnosis {
            steps: vec![
                step("list", true, 0, "allowed by \"10.0.1.0/24:102\""),
                step("port", false, 1, "connection refused by 10.0.1.7:102"),
            ],
            cause: "Nothing listens on port 102 of 10.0.1.7.".into(),
        }
    );
    assert!(!read.ok());
    let working = Diagnosis {
        steps: vec![step("connection", true, 0, "open")],
        cause: String::new(),
    };
    assert!(working.ok());
}

/// Catches an answer without its cause, or with a step that lacks a member, read as a diagnosis.
#[test]
fn an_answer_that_is_no_diagnosis_is_refused() {
    for answer in [
        json!({"steps": []}),
        json!({"steps": [{"step": "port", "result": "x", "ok": true}], "cause": "c"}),
        json!({"cause": "c"}),
    ] {
        assert!(
            matches!(diagnosis(&answer), Err(ControlError::Malformed(_))),
            "{answer}"
        );
    }
}
