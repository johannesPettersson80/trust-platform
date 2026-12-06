//! The check of a deployment through the web interface (specification 11, `POST
//! /api/deploy/check`): it answers while the program runs as the deployment would be answered once
//! the program is stopped, and it changes nothing, so the web IDE's deploy task learns of a refusal
//! before it stops the program (checklist G420).

use super::*;

/// The example's TLS section, and the same with a deployment signature policy before it, which
/// refuses an unsigned deployment (specification 11, deployment signature policy).
const TLS: &str = "[runtime.tls]";
const SIGNED_DEPLOYS_AND_TLS: &str = "[runtime.deploy]\nrequire_signed = true\nkeyring_path = \
                                      \"security/deploy-keys.toml\"\n\n[runtime.tls]";

/// POSTs `body` to `route` of the web interface and returns the HTTP status and the JSON answer,
/// `null` for an answer that is not JSON.
pub(super) fn post_json(runtime: &Runtime, route: &str, body: &Value) -> (u16, Value) {
    let mut response = ureq::post(&format!("{}{route}", runtime.web_base()))
        .config()
        .http_status_as_error(false)
        .build()
        .header("Content-Type", "application/json")
        .send(body.to_string())
        .unwrap_or_else(|error| panic!("POST {route}: {error}"));
    let status = response.status().as_u16();
    let text = response.body_mut().read_to_string().unwrap_or_default();
    (status, serde_json::from_str(&text).unwrap_or(Value::Null))
}

/// The body of a deployment of the program image `image`, started cold, as the web IDE sends it.
fn deployment_of(image: &[u8]) -> Value {
    json!({
        "program_tpi_b64": base64::engine::general_purpose::STANDARD.encode(image),
        "restart": "cold",
    })
}

/// Waits until the program has run three more scans than `scan`, so it still runs.
fn assert_still_runs(runtime: &Runtime, scan: u64) {
    runtime.wait_for_snapshot(WAIT, "three more scans after the checks", |snapshot| {
        snapshot.scan() >= scan + 3
    });
    assert_eq!(runtime.status().state, "running");
}

#[test]
fn a_deployment_check_answers_while_the_program_runs_and_changes_nothing() {
    // While the program runs, the check of a program that the runtime admits answers `{"ok":
    // true}`, and the check of a payload that is no program image answers the refusal that the
    // deployment of that payload gets once the program is stopped. The runtime serves the
    // example's HMI, so the check of its bindings reads the image first and refuses one that
    // cannot be read with 422 (specification 39 §16.4 item 6). The program keeps running, and its
    // files stay as they were. Wrong behaviour: the check refused as the deployment is while the
    // resource runs (`resource_not_running`), a check that installs the program or stops the one
    // that runs, or a check whose answer differs from the deployment's.
    let runtime = ExampleRuntime::new(EXAMPLE).web().start();
    runtime.wait_for_snapshot(WAIT, "a running scan", |_| true);
    let program_before = fs::read(runtime.project().join("program.tpi")).expect("program.tpi");
    let not_an_image = deployment_of(&[1, 2, 3]);

    let admitted = post_json(
        &runtime,
        "/api/deploy/check",
        &deployment_of(&step_two_program().program),
    );
    let refused = post_json(&runtime, "/api/deploy/check", &not_an_image);
    let scan = runtime.scan();

    assert_eq!(admitted, (200, json!({ "ok": true })));
    assert_eq!(
        (refused.0, &refused.1["ok"]),
        (422, &json!(false)),
        "{refused:?}"
    );
    assert_still_runs(&runtime, scan);
    assert_eq!(
        fs::read(runtime.project().join("program.tpi")).expect("program.tpi"),
        program_before,
        "a check writes nothing"
    );
    stop_the_program(&runtime);
    assert_eq!(
        post_json(&runtime, "/api/deploy", &not_an_image),
        refused,
        "the deployment, once the program is stopped, is refused as its check was"
    );
}

#[test]
fn a_deployment_check_refuses_an_unsigned_program_before_the_stop() {
    // A runtime whose installed policy requires a signed deployment: the check of an unsigned
    // deployment answers the policy's refusal while the program runs, the program keeps running,
    // and the deployment, once the program is stopped, is refused as its check was. Wrong
    // behaviour: the refusal that the web IDE's deploy task got only after it had stopped the
    // program, so that the plant restarted warm and its non-RETAIN values reset (G420).
    let runtime = ExampleRuntime::new(EXAMPLE)
        .edit_source("runtime.toml", TLS, SIGNED_DEPLOYS_AND_TLS)
        .web()
        .start();
    runtime.wait_for_snapshot(WAIT, "a running scan", |_| true);
    let unsigned = deployment_of(&step_two_program().program);

    let checked = post_json(&runtime, "/api/deploy/check", &unsigned);
    let scan = runtime.scan();
    assert_still_runs(&runtime, scan);
    stop_the_program(&runtime);
    let deployed = post_json(&runtime, "/api/deploy", &unsigned);

    let policy = "signed deploy required by runtime.deploy.require_signed";
    assert_eq!(
        (
            checked.0,
            &checked.1["ok"],
            checked.1["error"]
                .as_str()
                .is_some_and(|error| error.contains(policy)),
        ),
        (200, &json!(false), true),
        "{checked:?}"
    );
    assert_eq!(
        checked, deployed,
        "the deployment, once the program is stopped, is refused as its check was"
    );
}
