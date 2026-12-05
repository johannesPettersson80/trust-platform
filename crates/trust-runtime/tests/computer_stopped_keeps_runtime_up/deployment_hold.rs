//! The deployment hold on a computer (specification 34 §11.2, "The deployment hold"; specification 11
//! §6.8.2): while another client holds the runtime, its web interface refuses a deployment and a
//! rollback that do not name the hold, and the holder's deployment and its start go through.

use super::deploy_check::post_json as post;
use super::*;

/// The refusal text of a request that another client's hold refuses (specification 34 §11.2).
const HELD: &str =
    "another client is deploying to this runtime: try again when its deployment has ended";

#[test]
fn another_clients_hold_refuses_the_web_deployment_and_rollback_and_admits_the_holders() {
    // The program is stopped, and a client takes the runtime's first hold, "1". A deployment and a
    // rollback through the web interface that do not name it are refused with HTTP 200 and the
    // refusal of `program.install`, `deployment_held`, and change nothing: the program's file
    // stays, and the runtime stays stopped. A body whose `hold` is no string is malformed (400).
    // The holder's deployment with `restart: "cold"` installs the new program and starts it, and
    // its start ends hold 1, so the next hold is "2". Wrong behaviour: a second client deploys or
    // rolls back between the stop and the start of the holder's deployment, or the holder's own
    // deployment is refused, or its start leaves the runtime held.
    let runtime = ExampleRuntime::new(EXAMPLE).web().start();
    runtime.wait_for_snapshot(WAIT, "a running scan", |_| true);
    stop_the_program(&runtime);
    let program_before = fs::read(runtime.project().join("program.tpi")).expect("program.tpi");
    let hold = runtime.control_request(json!({"id": 3, "type": "deployment.hold"}));
    assert_eq!(result_of(&hold), &json!({"hold": "1"}), "{hold}");

    let step_two = step_two_program();
    let deployment = json!({
        "program_tpi_b64": base64::engine::general_purpose::STANDARD.encode(&step_two.program),
        "restart": "cold",
    });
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
        (200, held),
        "a rollback that names no hold"
    );
    let mut malformed = deployment.clone();
    malformed["hold"] = json!(1);
    assert_eq!(post(&runtime, "/api/deploy", &malformed).0, 400);
    assert_eq!(
        fs::read(runtime.project().join("program.tpi")).expect("program.tpi"),
        program_before,
        "the refused requests change nothing"
    );
    assert_eq!(runtime.status().state, "stopped");

    let mut holders = deployment;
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
    let next = runtime.control_request(json!({"id": 4, "type": "deployment.hold"}));
    assert_eq!(
        result_of(&next),
        &json!({"hold": "2"}),
        "the deployment's start ended hold 1: {next}"
    );
}
