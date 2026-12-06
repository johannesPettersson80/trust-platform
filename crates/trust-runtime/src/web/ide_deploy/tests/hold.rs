//! The deployment hold in the web IDE's deploy task (specification 11, "Unified Web IDE deploy
//! contract", step 4; specification 34 §11.2): the task takes the runtime's hold before it stops
//! anything, names it in its deployment and in the warm start of the program that ran before, and
//! gives it back whenever it ends without the new program running.

use super::*;

/// The refusal of a hold while another client holds the runtime (specification 34 §11.2).
const HELD: &str =
    "another client is deploying to this runtime: try again when its deployment has ended";

/// The first requests of a task to a running program: up to its hold.
fn up_to_the_hold() -> Vec<String> {
    vec![
        "status".to_string(),
        check_request(),
        "deployment.hold".to_string(),
    ]
}

#[test]
fn another_clients_hold_ends_the_task_before_anything_is_stopped() {
    // Step 4: while another client holds the runtime, the runtime refuses the task's hold with
    // `deployment_held`, and the task ends with the refusal before the stop, so the program keeps
    // running and the other client's deployment goes on. Wrong behaviour: the task stops the
    // program in the middle of another client's deployment, and then has its own refused.
    let runtime = FakeRuntime::new("linux-x86_64", &["running"], json!({ "ok": true }))
        .failing("deployment.hold", HELD);
    let run = run(&runtime, false);
    assert_eq!(
        run.outcome,
        Err(format!(
            "the runtime did not give the deployment its hold: {HELD}; nothing was stopped or \
             deployed"
        ))
    );
    assert_eq!(runtime.requests(), up_to_the_hold());
}

#[test]
fn a_hold_that_the_runtime_does_not_answer_or_gives_without_an_id_stops_nothing() {
    // Step 4: a hold whose answer does not come, and one that the runtime answers without an id,
    // end the task with the error before the stop. Wrong behaviour: the program stopped and the
    // deployment sent without the hold that the runtime may hold for the task, which then refuses
    // the deployment with the program stopped.
    let unanswered = FakeRuntime::new("linux-x86_64", &["running"], json!({ "ok": true }))
        .failing("deployment.hold", "proxy request failed: timed out");
    let without_id = FakeRuntime::new("linux-x86_64", &["running"], json!({ "ok": true }))
        .with_hold_answer(json!({ "released": true }));
    for (runtime, error) in [
        (unanswered, "proxy request failed: timed out"),
        (without_id, "its answer {\"released\":true} has no hold"),
    ] {
        let run = run(&runtime, false);
        assert_eq!(
            run.outcome,
            Err(format!(
                "the runtime did not give the deployment its hold: {error}; nothing was stopped \
                 or deployed"
            ))
        );
        assert_eq!(runtime.requests(), up_to_the_hold(), "{error}");
    }
}

#[test]
fn a_runtime_of_an_earlier_release_is_named_so_and_deployed_to_without_a_hold() {
    // Step 4: a runtime of an earlier release answers `deployment.hold` as every request it does
    // not serve, `unsupported request`. The task says that it cannot hold such a runtime and
    // deploys as before: its deployment and the warm start of a refused one name no hold, and it
    // gives none back. Wrong behaviour: the IDE no longer deploys to an older runtime, or names a
    // hold that it was never given.
    let unheld = |states: &[&'static str], answer: Value| {
        FakeRuntime::new("linux-x86_64", states, answer)
            .failing("deployment.hold", UNSUPPORTED_REQUEST)
    };
    let deployed = unheld(&["running", "stopped", "running"], json!({ "ok": true }));
    let refused = unheld(
        &["running", "stopped"],
        json!({ "ok": false, "error": "invalid image" }),
    );

    let run_deployed = run(&deployed, false);
    let run_refused = run(&refused, false);

    assert_eq!(run_deployed.outcome, Ok(()));
    let unnamed = format!(
        "deploy {}",
        json!({ "program_tpi_b64": IMAGE_B64, "restart": "cold" })
    );
    let mut expected = up_to_the_hold();
    expected.extend([
        "shutdown".to_string(),
        "status".to_string(),
        unnamed.clone(),
        "status".to_string(),
    ]);
    assert_eq!(deployed.requests(), expected);
    assert_eq!(
        run_deployed.log[4],
        "The runtime cannot hold a deployment, as a runtime of an earlier release cannot, so \
         another client could deploy to it between the stop and the start."
    );
    let mut expected = up_to_the_hold();
    expected.extend([
        "shutdown".to_string(),
        "status".to_string(),
        unnamed,
        format!("restart {}", json!({ "mode": "warm" })),
    ]);
    assert_eq!(refused.requests(), expected);
    assert_eq!(
        run_refused.outcome,
        Err(String::from(
            "the runtime refused the deployment: invalid image"
        ))
    );
}

#[test]
fn every_task_that_ends_without_the_new_program_running_gives_the_hold_back() {
    // Specification 11: once the task took the hold, it releases it whenever it ends without the
    // new program running: a program that does not stop within 10 seconds, a stop and a
    // deployment that the runtime does not answer, a refused deployment to a stopped program, and
    // a new program that faults at its start, whose start has ended the hold already. Wrong
    // behaviour: the runtime held for a minute after a failed deployment, so that the user's next
    // Deploy, and every other client's, is refused as another client's.
    let cases = [
        (
            "no stop",
            FakeRuntime::new("linux-x86_64", &["running"], json!({ "ok": true })),
        ),
        (
            "an unanswered stop",
            FakeRuntime::new(
                "linux-x86_64",
                &["running", "stopped"],
                json!({ "ok": true }),
            )
            .failing("shutdown", "no response within 5000 ms"),
        ),
        (
            "an unanswered deployment",
            FakeRuntime::new(
                "linux-x86_64",
                &["running", "stopped", "running"],
                json!({ "ok": true }),
            )
            .failing("deploy", "proxy request failed: timed out"),
        ),
        (
            "a refused deployment to a stopped program",
            FakeRuntime::new(
                "linux-x86_64",
                &["stopped"],
                json!({ "ok": false, "error": "invalid image" }),
            ),
        ),
        (
            "a new program that faults",
            FakeRuntime::new(
                "linux-x86_64",
                &["stopped", "faulted"],
                json!({ "ok": true }),
            ),
        ),
    ];
    for (case, runtime) in cases {
        let run = run(&runtime, false);
        assert!(run.outcome.is_err(), "{case}");
        assert_eq!(
            runtime.requests().last(),
            Some(&release_request()),
            "{case}"
        );
        assert_eq!(runtime.held(), None, "{case}");
    }
}

#[test]
fn the_output_says_whether_the_runtime_released_the_hold() {
    // Specification 11: the task's output says that the runtime released the hold, and names a
    // release that the runtime does not answer with the error, as the hold then lapses on its own
    // 60 seconds after the runtime last received a request that named it; either way the task ends
    // with what ended it. Wrong behaviour: a failed release that the output does not name, so that
    // the user cannot tell why the next Deploy is refused for a minute.
    let refused = json!({ "ok": false, "error": "invalid image" });
    let released = FakeRuntime::new("linux-x86_64", &["stopped"], refused.clone());
    let unanswered = FakeRuntime::new("linux-x86_64", &["stopped"], refused)
        .failing("deployment.release", "connection refused");
    for (runtime, line) in [
        (released, "The runtime's deployment hold is released."),
        (
            unanswered,
            "The runtime did not release its deployment hold: connection refused; the hold \
             lapses 60 seconds after the runtime last received a request that named it.",
        ),
    ] {
        let run = run(&runtime, false);
        assert_eq!(
            run.outcome,
            Err(String::from(
                "the runtime refused the deployment: invalid image"
            ))
        );
        assert_eq!(run.log.last().map(String::as_str), Some(line));
    }
}
