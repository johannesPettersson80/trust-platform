//! Specification 11, §6.9.7: every state-changing route applies the POST admission rules before it
//! reads its body or acts, also the routes of the standalone IDE (`trust-runtime ide serve`). They
//! edit the runtime projects of a workspace: their configuration, I/O configuration and sources,
//! the runtimes themselves and the live targets. The standalone IDE serves with `local`
//! authentication, in which a loopback client is Admin with no credential, and a page that the
//! user's browser shows is such a client: the rules are what keeps another site's page from
//! rewriting a project. Every request here comes from loopback, which the authentication admits,
//! so a refusal can only be the rules'. Checklist G419: these routes, but for
//! `/api/runtime-cloud/io/config`, read their bodies with no admission at all.

use super::web_io_config_integration_part_21::{create_runtime_project, io_toml, runtime_toml};
use super::*;
use std::path::Path;

pub(super) const JSON: (&str, &str) = ("Content-Type", "application/json");
pub(super) const TEXT: (&str, &str) = ("Content-Type", "text/plain");
/// The `Origin` that a browser sends with a request of another site's page.
pub(super) const FOREIGN_ORIGIN: (&str, &str) = ("Origin", "http://evil.example");
/// The program that a source write would save.
const CHANGED_SOURCE: &str = "PROGRAM Main\nVAR\n  x : INT := 42;\nEND_VAR\nEND_PROGRAM\n";
/// The parameters of the Modbus TCP driver that an I/O write would save.
const MODBUS_PARAMS: &str =
    r#"{ address = "127.0.0.1:502", unit_id = 1, input_start = 0, output_start = 0 }"#;

/// A workspace with two runtimes, `runtime-a` and `runtime-b`, served by the standalone IDE, and the
/// IDE's address. The IDE deletes no workspace's last runtime, so `runtime-b` is one it would delete.
fn served_workspace(name: &str) -> (PathBuf, String) {
    let workspace = make_project(name);
    for (runtime, host_group) in [
        ("runtime-a", "cell-a-edge-ipc"),
        ("runtime-b", "cell-b-edge-ipc"),
    ] {
        create_runtime_project(
            &workspace,
            runtime,
            runtime_toml(runtime, host_group, "").as_str(),
            io_toml("mqtt", r#"{ broker = "10.24.10.50:1883" }"#).as_str(),
        );
    }
    let state = control_state_named(source_fixture(), "runtime-a");
    let base = start_test_server_config_ui(state, workspace.clone());
    (workspace, base)
}

/// The JSON answer of `GET <route>`.
fn get(base: &str, route: &str) -> Value {
    let body = ureq::get(&format!("{base}{route}"))
        .call()
        .unwrap_or_else(|error| panic!("GET {route}: {error}"))
        .body_mut()
        .read_to_string()
        .unwrap_or_else(|error| panic!("GET {route}: {error}"));
    serde_json::from_str(&body).unwrap_or_else(|error| panic!("GET {route}: {error}"))
}

/// The status and JSON answer of `POST <route>` with `headers` and `body`.
pub(super) fn post(
    base: &str,
    route: &str,
    headers: &[(&str, &str)],
    body: &Value,
) -> (u16, Value) {
    post_text(base, route, headers, &body.to_string())
}

/// The status and JSON answer of `POST <route>` with `headers` and the body `text`, which need not
/// be JSON; an answer that is not JSON is `Value::Null`.
pub(super) fn post_text(
    base: &str,
    route: &str,
    headers: &[(&str, &str)],
    text: &str,
) -> (u16, Value) {
    let mut request = ureq::post(&format!("{base}{route}"))
        .config()
        .http_status_as_error(false)
        .build();
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let mut response = request
        .send(text)
        .unwrap_or_else(|error| panic!("POST {route}: {error}"));
    let status = response.status().as_u16();
    let text = response.body_mut().read_to_string().unwrap_or_default();
    (status, serde_json::from_str(&text).unwrap_or(Value::Null))
}

/// What the standalone IDE writes in the workspace: `runtime-a`'s configuration, I/O
/// configuration and program, and whether `runtime-b` and `runtime-c` exist.
fn workspace_files(workspace: &Path) -> (String, String, String, bool, bool) {
    let read = |file: &str| {
        std::fs::read_to_string(workspace.join("runtime-a").join(file)).unwrap_or_default()
    };
    (
        read("runtime.toml"),
        read("io.toml"),
        read("src/main.st"),
        workspace.join("runtime-b").exists(),
        workspace.join("runtime-c").exists(),
    )
}

/// The POST routes of the standalone IDE, each with the JSON body it would act on. Every write
/// names the revision that the IDE reports, so that an admitted write would be saved.
fn routes(base: &str) -> Vec<(&'static str, Value)> {
    let runtime = get(base, "/api/config-ui/runtime/config?runtime_id=runtime-a");
    let io = get(base, "/api/config-ui/io/config?runtime_id=runtime-a");
    let files = get(base, "/api/config-ui/st/files?runtime_id=runtime-a");
    let source_revision = files["files"]
        .as_array()
        .and_then(|files| files.iter().find(|file| file["path"] == "main.st"))
        .map(|file| file["revision"].clone())
        .expect("main.st's revision");
    let drivers = json!([{
        "name": "modbus-tcp",
        "params": { "address": "127.0.0.1:502", "unit_id": 1, "input_start": 0, "output_start": 0 }
    }]);
    vec![
        (
            "/api/config-ui/runtime/lifecycle",
            json!({ "runtime_id": "runtime-a", "action": "stop" }),
        ),
        (
            "/api/config-ui/live/targets",
            json!({ "target": "http://127.0.0.1:9", "label": "another site's" }),
        ),
        (
            "/api/config-ui/live/targets/remove",
            json!({ "target": "http://127.0.0.1:9" }),
        ),
        (
            "/api/config-ui/live/connect",
            json!({ "target": "http://127.0.0.1:9" }),
        ),
        (
            "/api/config-ui/runtime/create",
            json!({ "runtime_id": "runtime-c", "host_group": "cell-c-edge-ipc" }),
        ),
        (
            "/api/config-ui/runtime/delete",
            json!({ "runtime_id": "runtime-b" }),
        ),
        (
            "/api/config-ui/runtime/config",
            json!({
                "runtime_id": "runtime-a",
                "text": format!("{}# changed\n", runtime["text"].as_str().unwrap_or_default()),
                "expected_revision": runtime["revision"],
            }),
        ),
        (
            "/api/config-ui/io/config",
            json!({
                "runtime_id": "runtime-a",
                "text": io_toml("modbus-tcp", MODBUS_PARAMS),
                "expected_revision": io["revision"],
            }),
        ),
        (
            "/api/config-ui/io/edit",
            json!({
                "runtime_id": "runtime-a",
                "expected_revision": io["revision"],
                "edit": {
                    "set": { "driver": 0, "name": "mqtt", "params": { "broker": "127.0.0.1:1883" } }
                },
            }),
        ),
        (
            "/api/config-ui/st/file",
            json!({
                "runtime_id": "runtime-a",
                "path": "main.st",
                "text": CHANGED_SOURCE,
                "expected_revision": source_revision,
            }),
        ),
        (
            "/api/config-ui/st/validate",
            json!({ "runtime_id": "runtime-a" }),
        ),
        (
            "/api/io/config",
            json!({ "drivers": drivers, "safe_state": [], "use_system_io": false }),
        ),
        (
            "/api/runtime-cloud/io/config",
            json!({
                "api_version": "1",
                "actor": "operator",
                "target_runtime": "runtime-a",
                "drivers": drivers,
                "safe_state": [],
                "use_system_io": false,
            }),
        ),
    ]
}

/// Every POST route of the standalone IDE refuses another site's request, sent with the JSON it
/// would act on, with 403 and `permission_denied`, and none of them changes the workspace: no file
/// of `runtime-a` is written, `runtime-b` is not deleted and `runtime-c` is not created. Catches a
/// route that reads its body with no admission, as each of these but the last did (G419).
#[test]
fn another_sites_request_is_refused_by_every_route_of_the_standalone_ide() {
    let (workspace, base) = served_workspace("config-ui-post-admission-foreign-origin");
    let before = workspace_files(&workspace);
    let answers: Vec<_> = routes(&base)
        .into_iter()
        .map(|(route, body)| (route, post(&base, route, &[JSON, FOREIGN_ORIGIN], &body)))
        .collect();
    let after = workspace_files(&workspace);
    let _ = std::fs::remove_dir_all(&workspace);
    assert!(
        before.2.contains("x : INT := 0;") && before.3 && !before.4,
        "{before:?}"
    );
    assert_eq!(answers.len(), 13);
    for (route, (status, answer)) in answers {
        assert_eq!(
            (status, &answer["ok"], answer["denial_code"].as_str()),
            (403, &json!(false), Some("permission_denied")),
            "{route}: {answer}"
        );
    }
    assert_eq!(after, before, "a refused request changed the workspace");
}

/// Every POST route of the standalone IDE takes JSON and refuses a body of another type, as a
/// page's form or no-cors request sends without asking the IDE first, with 415 and
/// `contract_violation`, also from a program on the same computer, which sends no `Origin`, and
/// changes nothing. Catches a route that reads a text body as JSON (G419).
#[test]
fn a_route_of_the_standalone_ide_refuses_a_body_that_is_not_json() {
    let (workspace, base) = served_workspace("config-ui-post-admission-content-type");
    let before = workspace_files(&workspace);
    let answers: Vec<_> = routes(&base)
        .into_iter()
        .map(|(route, body)| (route, post(&base, route, &[TEXT], &body)))
        .collect();
    let after = workspace_files(&workspace);
    let _ = std::fs::remove_dir_all(&workspace);
    for (route, (status, answer)) in answers {
        assert_eq!(
            (status, &answer["ok"], answer["denial_code"].as_str()),
            (415, &json!(false), Some("contract_violation")),
            "{route}: {answer}"
        );
    }
    assert_eq!(after, before, "a refused request changed the workspace");
}

/// The standalone IDE's own page, whose `Origin` is the IDE's address, saves the runtime's
/// configuration and its I/O configuration: the rules refuse another site, never the IDE's own
/// page. Catches rules that compare `Origin` with something other than the request's own `Host`,
/// or with the wrong scheme. A program on the same computer, which sends no `Origin`, writes in
/// the tests of part 21.
#[test]
fn the_standalone_ides_own_page_saves_the_configuration() {
    let (workspace, base) = served_workspace("config-ui-post-admission-own-page");
    let own_origin = ("Origin", base.as_str());
    let routes = routes(&base);
    let body = |name: &str| {
        routes
            .iter()
            .find(|(route, _)| *route == name)
            .map(|(_, body)| body.clone())
            .unwrap_or_else(|| panic!("{name}"))
    };
    let runtime_route = "/api/config-ui/runtime/config";
    let (runtime_saved, runtime_answer) = post(
        &base,
        runtime_route,
        &[JSON, own_origin],
        &body(runtime_route),
    );
    let io_route = "/api/config-ui/io/config";
    let (io_saved, io_answer) = post(&base, io_route, &[JSON, own_origin], &body(io_route));
    let (runtime_text, io_text, ..) = workspace_files(&workspace);
    let _ = std::fs::remove_dir_all(&workspace);
    assert_eq!(runtime_saved, 200, "{runtime_answer}");
    assert!(
        runtime_text.ends_with("# changed\n"),
        "runtime.toml:\n{runtime_text}"
    );
    assert_eq!(io_saved, 200, "{io_answer}");
    assert!(io_text.contains("modbus-tcp"), "io.toml:\n{io_text}");
}

/// Every POST route of the standalone IDE reads at most 1 MiB of its body (§6.9.7: "JSON body
/// admission is inclusive at the route's byte limit. The limit is 1 MiB", "a larger body returns
/// HTTP 413 with `contract_violation`", and malformed JSON returns 400 with `contract_violation`).
/// A program on the same computer sends each route a JSON string of exactly 1,048,576 bytes, which
/// the route reads and refuses as a request that is not its own (400, `contract_violation`,
/// `invalid json`), and one of a byte more, which it refuses unread (413, `contract_violation`);
/// the workspace is unchanged. Catches a route that reads its body without a limit, as
/// `POST /api/io/config` did before checklist G510: it answered both 400 with `invalid_json`, after
/// reading all of either.
#[test]
fn every_route_of_the_standalone_ide_reads_at_most_1_mib_of_its_body() {
    let (workspace, base) = served_workspace("config-ui-post-body-limit");
    let before = workspace_files(&workspace);
    let string_of = |size: usize| format!("\"{}\"", "x".repeat(size - 2));
    let bodies = [string_of(1_048_576), string_of(1_048_577)];
    let routes = routes(&base);
    let answers: Vec<_> = routes
        .iter()
        .flat_map(|(route, _)| {
            bodies
                .iter()
                .map(|body| {
                    let (status, answer) = post_text(&base, route, &[JSON], body);
                    (
                        *route,
                        status,
                        answer["denial_code"].clone(),
                        answer["error"].clone(),
                    )
                })
                .collect::<Vec<_>>()
        })
        .collect();
    let after = workspace_files(&workspace);
    let _ = std::fs::remove_dir_all(&workspace);
    let expected: Vec<_> = routes
        .iter()
        .flat_map(|(route, _)| {
            [
                (
                    *route,
                    400,
                    json!("contract_violation"),
                    json!("invalid json"),
                ),
                (
                    *route,
                    413,
                    json!("contract_violation"),
                    json!("request body exceeds maximum size"),
                ),
            ]
        })
        .collect();
    assert_eq!(answers, expected);
    assert_eq!(after, before, "a refused request changed the workspace");
}
