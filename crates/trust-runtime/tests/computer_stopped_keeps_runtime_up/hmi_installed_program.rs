//! The HMI's checks while an installed program waits for its start (specification 39 §16.2 item 2,
//! §16.4 item 6; specification 34 STATE-08): while the resource is Stopped, they read the installed
//! program, the one that the next start loads, and not the program that stopped.

use trust_runtime::hmi::bundle::HmiBundle;

use super::*;

/// The example's program with its variable `CounterLatched` renamed `name`, in its declarations and
/// in the configuration that maps it to `%QW0`.
fn renamed_latch(name: &str) -> BuiltProgram {
    build_program(
        EXAMPLE,
        &[
            ("src/Main.st", "CounterLatched", name),
            ("src/Configuration.st", "CounterLatched", name),
        ],
    )
}

/// The example's HMI with each `from` in its overview page replaced by `to`. Its overview binds
/// `P1.Counter` and `P1.CounterLatched`.
fn example_hmi(runtime: &Runtime, from: &str, to: &str) -> HmiBundle {
    let mut bundle = HmiBundle::read(runtime.project()).expect("read the example's HMI");
    let overview = bundle
        .files
        .get_mut("hmi/pages/overview.toml")
        .expect("the example's overview page");
    let text = String::from_utf8(overview.clone()).expect("a text page");
    assert!(text.contains(from), "the overview holds {from}");
    *overview = text.replace(from, to).into_bytes();
    bundle
}

/// POSTs `body` to the web interface's `path` with the administrator's local access and returns
/// the status and the JSON answer.
fn post_json(runtime: &Runtime, path: &str, body: &Value) -> (u16, Value) {
    let mut response = ureq::post(&format!("{}{path}", runtime.web_base()))
        .config()
        .http_status_as_error(false)
        .build()
        .header("Content-Type", "application/json")
        .send(body.to_string())
        .unwrap_or_else(|error| panic!("POST {path}: {error}"));
    let status = response.status().as_u16();
    let text = response
        .body_mut()
        .read_to_string()
        .expect("read the answer");
    (status, serde_json::from_str(&text).expect("a JSON answer"))
}

/// Worked by hand. The example runs `MainProgram` as `P1`, and its HMI binds `P1.Counter` and
/// `P1.CounterLatched`. While the resource is Stopped, `renamed` (`CounterLatched` renamed
/// `Previous`) is installed, accepting the binding of `P1.CounterLatched` that it breaks. Then,
/// before the start:
///
/// - an HMI that still binds `P1.CounterLatched` (only its title changed) is refused, since the
///   installed program lacks it;
/// - an HMI that binds `P1.Previous` is taken, since the installed program has it;
/// - `other` (`CounterLatched` renamed `Other`) breaks that HMI's `P1.Previous`, which the
///   installed program takes and `other` does not, so `program.install` refuses it with
///   `hmi_bindings_broken`, and so does a deployment through the web.
///
/// The start then runs `renamed`. Catches checks that read the program that stopped, as until 6
/// December 2026 (checklist G408): it lacks `P1.Previous` and has `P1.CounterLatched`, so the
/// first HMI was taken, the second refused, and `other` installed with nothing reported, and the
/// installed program started with bindings that no check had seen.
#[test]
fn while_stopped_the_hmi_is_checked_against_the_installed_program() {
    let runtime = ExampleRuntime::new(EXAMPLE).web().start();
    stop_the_program(&runtime);
    let renamed = renamed_latch("Previous");
    let encoded =
        |program: &BuiltProgram| base64::engine::general_purpose::STANDARD.encode(&program.program);
    let (status, installed) = post_json(
        &runtime,
        "/api/deploy",
        &json!({"program_tpi_b64": encoded(&renamed), "accept_broken_bindings": true}),
    );
    assert_eq!(
        (status, &installed["ok"]),
        (200, &json!(true)),
        "{installed}"
    );
    assert!(
        installed["broken"]
            .to_string()
            .contains("P1.CounterLatched"),
        "the installation breaks the latched binding: {installed}"
    );

    let latched = example_hmi(&runtime, "title = \"Overview\"", "title = \"Latched\"");
    let (status, refused) = post_json(&runtime, "/api/hmi/deploy", &latched.to_json());
    assert_eq!(status, 422, "{refused}");
    assert!(
        refused["problems"]
            .to_string()
            .contains("P1.CounterLatched"),
        "the installed program lacks P1.CounterLatched: {refused}"
    );
    let previous = example_hmi(&runtime, "P1.CounterLatched", "P1.Previous");
    let (status, taken) = post_json(&runtime, "/api/hmi/deploy", &previous.to_json());
    assert_eq!(status, 200, "{taken}");
    assert_eq!(taken["active"], json!(previous.short_version()));

    let other = renamed_latch("Other");
    let container =
        encode_image(1, &other.program, &other.record).expect("encode the container of `other`");
    let transfer = upload(&runtime, &container);
    let install = runtime.control_request(
        json!({"id": 30, "type": "program.install", "params": {"transfer": transfer}}),
    );
    assert_eq!(install["ok"], json!(false), "{install}");
    assert_eq!(
        install["error_code"],
        json!("hmi_bindings_broken"),
        "{install}"
    );
    assert!(
        install["error"]
            .as_str()
            .is_some_and(|error| error.contains("P1.Previous")),
        "the installed program takes P1.Previous and `other` does not: {install}"
    );
    let (status, deployed) = post_json(
        &runtime,
        "/api/deploy",
        &json!({"program_tpi_b64": encoded(&other)}),
    );
    assert_eq!(status, 409, "{deployed}");
    assert!(
        deployed["broken"].to_string().contains("P1.Previous"),
        "{deployed}"
    );

    let active = runtime.control_request(json!({"id": 31, "type": "program.active"}));
    assert_eq!(
        result_of(&active)["active"]["program_sha256"],
        json!(hex(&Sha256::digest(&renamed.program))),
        "nothing refused was installed"
    );
    start_the_program(&runtime);
}
