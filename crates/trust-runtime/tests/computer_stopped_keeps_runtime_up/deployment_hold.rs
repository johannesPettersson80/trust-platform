//! The deployment hold on a computer (specification 34 §11.2, "The deployment hold"; specification 11
//! §6.8.2): while another client holds the runtime, its web interface refuses a deployment and a
//! rollback that do not name the hold, and the holder's deployment and its start go through; a
//! deployment or a rollback that names no hold holds the runtime itself until it has been answered.

use super::deploy_check::post_json as post;
use super::*;

/// The refusal text of a request that another client's hold refuses (specification 34 §11.2).
const HELD: &str =
    "another client is deploying to this runtime: try again when its deployment has ended";

/// The id of the hold that `deployment.hold`, sent as request `id`, gives on `runtime`.
fn take_hold(runtime: &Runtime, id: u64) -> Value {
    let hold = runtime.control_request(json!({"id": id, "type": "deployment.hold"}));
    result_of(&hold)["hold"].clone()
}

/// Releases the hold `hold` of `runtime` with request `id`, which must end it.
fn release(runtime: &Runtime, id: u64, hold: &str) {
    let released = runtime
        .control_request(json!({"id": id, "type": "deployment.release", "params": {"hold": hold}}));
    assert_eq!(result_of(&released), &json!({"released": true}));
}

/// The body of a deployment of step two's program, started cold.
fn deployment_of_step_two() -> (BuiltProgram, Value) {
    let step_two = step_two_program();
    let deployment = json!({
        "program_tpi_b64": base64::engine::general_purpose::STANDARD.encode(&step_two.program),
        "restart": "cold",
    });
    (step_two, deployment)
}

#[test]
fn another_clients_hold_refuses_the_web_deployment_and_rollback_and_admits_the_holders() {
    // The program is stopped, and a client takes the runtime's first hold, "1". A deployment and a
    // rollback through the web interface that do not name it are refused with HTTP 200 and the
    // refusal of `program.install`, `deployment_held`, and change nothing: the program's file
    // stays, and the runtime stays stopped. A body whose `hold` is no string, `null` among them, is
    // malformed (400), and the check of a deployment is answered whoever holds the runtime. The
    // holder's rollback is admitted and goes on to the project's links, which this example does
    // not have. The holder's deployment with `restart: "cold"` installs the new program and starts
    // it, and its start ends hold 1, so the next hold is "2"; while hold 2 lasts, a deployment
    // that does not name it is refused before the state of the running resource is checked. Wrong
    // behaviour: a second client deploys or rolls back between the stop and the start of the
    // holder's deployment, or the holder's own deployment or rollback is refused, or its start
    // leaves the runtime held.
    let runtime = ExampleRuntime::new(EXAMPLE).web().start();
    runtime.wait_for_snapshot(WAIT, "a running scan", |_| true);
    stop_the_program(&runtime);
    let program_before = fs::read(runtime.project().join("program.tpi")).expect("program.tpi");
    assert_eq!(take_hold(&runtime, 3), json!("1"));

    let (step_two, deployment) = deployment_of_step_two();
    let held = json!({"ok": false, "error": HELD, "error_code": "deployment_held"});
    assert_eq!(
        post(&runtime, "/api/deploy", &deployment),
        (200, held.clone()),
        "a deployment that names no hold"
    );
    let mut another = deployment.clone();
    another["hold"] = json!("2");
    assert_eq!(
        post(&runtime, "/api/deploy", &another),
        (200, held.clone()),
        "a deployment that names another hold"
    );
    assert_eq!(
        post(&runtime, "/api/rollback", &json!({"restart": "cold"})),
        (200, held.clone()),
        "a rollback that names no hold"
    );
    for (route, not_text) in [
        ("/api/deploy", json!(1)),
        ("/api/deploy", Value::Null),
        ("/api/rollback", json!(1)),
        ("/api/rollback", Value::Null),
    ] {
        let mut body = if route == "/api/deploy" {
            deployment.clone()
        } else {
            json!({})
        };
        body["hold"] = not_text.clone();
        assert_eq!(
            post(&runtime, route, &body).0,
            400,
            "{route} with the hold {not_text}"
        );
    }
    assert_eq!(
        post(&runtime, "/api/deploy/check", &deployment),
        (200, json!({"ok": true})),
        "the check of a deployment is answered whoever holds the runtime"
    );
    assert_eq!(
        fs::read(runtime.project().join("program.tpi")).expect("program.tpi"),
        program_before,
        "the refused requests change nothing"
    );
    assert_eq!(runtime.status().state, "stopped");

    let (status, rolled_back) = post(&runtime, "/api/rollback", &json!({"hold": "1"}));
    assert_eq!(status, 200, "{rolled_back}");
    assert_ne!(
        rolled_back["error_code"],
        json!("deployment_held"),
        "the holder's rollback is admitted: {rolled_back}"
    );

    let mut holders = deployment.clone();
    holders["hold"] = json!("1");
    let (status, deployed) = post(&runtime, "/api/deploy", &holders);
    assert_eq!((status, &deployed["ok"]), (200, &json!(true)), "{deployed}");
    runtime.wait_until(WAIT, "the running state", || {
        runtime.status().state == "running"
    });
    assert_eq!(
        fs::read(runtime.project().join("program.tpi")).expect("program.tpi"),
        step_two.program,
        "the holder's deployment installs its program"
    );
    assert_eq!(
        take_hold(&runtime, 4),
        json!("2"),
        "the deployment's start ended hold 1"
    );
    assert_eq!(
        post(&runtime, "/api/deploy", &deployment),
        (200, held),
        "a deployment while the program runs is refused for the hold first"
    );
    release(&runtime, 5, "2");
}

#[test]
fn a_web_deployment_or_rollback_that_names_no_hold_holds_the_runtime_until_it_has_been_answered() {
    // Specification 34 §11.2: a deployment or a rollback that names no hold while none lasts takes a
    // hold for itself, numbered as the holds that `deployment.hold` gives, names it in its restart
    // and holds it until it has been answered. The deployment with `restart: "cold"` takes hold 1,
    // and its start ends it, so the program runs and the next hold is "2". A rollback that the
    // running resource refuses takes hold 3 and ends it once it has been answered, so the next hold
    // is "4". Wrong behaviour: a client is given the hold in the middle of another client's
    // deployment, whose write then lands between the holder's install and its start; or the
    // deployment's own hold refuses its start; or a hold that a request took outlives it.
    let runtime = ExampleRuntime::new(EXAMPLE).web().start();
    runtime.wait_for_snapshot(WAIT, "a running scan", |_| true);
    stop_the_program(&runtime);

    let (step_two, deployment) = deployment_of_step_two();
    let (status, deployed) = post(&runtime, "/api/deploy", &deployment);
    assert_eq!((status, &deployed["ok"]), (200, &json!(true)), "{deployed}");
    runtime.wait_until(WAIT, "the running state", || {
        runtime.status().state == "running"
    });
    assert_eq!(
        fs::read(runtime.project().join("program.tpi")).expect("program.tpi"),
        step_two.program
    );
    assert_eq!(
        take_hold(&runtime, 3),
        json!("2"),
        "the deployment took hold 1, and its start ended it"
    );
    release(&runtime, 4, "2");

    let (status, refused) = post(&runtime, "/api/rollback", &json!({}));
    assert_eq!(
        (status, &refused["error_code"]),
        (200, &json!("resource_not_running")),
        "{refused}"
    );
    assert_eq!(
        take_hold(&runtime, 5),
        json!("4"),
        "the rollback took hold 3, and ended it once it had been answered"
    );
}

#[cfg(unix)]
#[test]
fn a_web_rollback_that_names_no_hold_starts_the_previous_program_under_the_hold_it_took() {
    // Specification 34 §11.2 and 11 §6.8.2: a rollback that names no hold while none lasts takes a
    // hold for itself and names it in its restart. The runtime runs a program store whose first
    // bundle holds step one's program, which climbs `%MW0` by one in each scan. Stopped, it
    // installs step two: the install takes hold 1 and ends it once it has been answered, `current`
    // names the new bundle and `previous` the first. A rollback with `restart: "cold"` then takes
    // hold 2 and moves `current` back to the first bundle; its restart names hold 2, so it is
    // accepted, starts step one's program again and ends the hold, and the next hold is "3". Wrong
    // behaviour: the rollback's restart names no hold, the rollback's own hold refuses it, and the
    // runtime stays stopped after a rollback that answered `ok`.
    let runtime = ExampleRuntime::new(EXAMPLE).web().store().start();
    let before = run_until_the_counter_is_high(&runtime);
    stop_the_program(&runtime);
    let step_two = step_two_program();
    let container = encode_image(1, &step_two.program, &step_two.record)
        .expect("encode the container of step two");
    let transfer = upload(&runtime, &container);
    let installed = runtime.control_request(
        json!({"id": 30, "type": "program.install", "params": {"transfer": transfer}}),
    );
    assert_eq!(result_of(&installed)["sequence"], json!(1));

    let (status, rolled_back) = post(&runtime, "/api/rollback", &json!({"restart": "cold"}));
    assert_eq!(
        (status, &rolled_back["ok"]),
        (200, &json!(true)),
        "{rolled_back}"
    );
    runtime.wait_until(WAIT, "the running state", || {
        runtime.status().state == "running"
    });
    assert_climbs_by(&runtime, before, 1);
    assert_eq!(
        take_hold(&runtime, 31),
        json!("3"),
        "the install took hold 1, the rollback hold 2, and the rollback's start ended it"
    );
}
