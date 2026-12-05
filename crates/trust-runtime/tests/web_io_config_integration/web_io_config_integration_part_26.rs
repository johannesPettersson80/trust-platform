//! Specification 11, §6.9.7: every state-changing route of the runtime's web API applies the POST
//! admission rules before it reads its body or acts. In the default `local` authentication a
//! loopback client is Admin with no credential, and a page that the user's browser shows is such a
//! client: the rules are what keeps a page of another site, which the browser sends with that
//! site's `Origin`, from deploying, rolling back, pairing, rewriting the I/O configuration or
//! applying setup. Every request here comes from loopback, which the authentication admits, so a
//! refusal can only be the rules'. Checklist G419: these routes read their bodies with no admission
//! at all.

use super::web_io_config_integration_part_27::{post, post_text, FOREIGN_ORIGIN, JSON, TEXT};
use super::*;

/// The I/O configuration that `POST /api/io/config` would save, one Modbus TCP driver.
fn io_config() -> Value {
    json!({
        "drivers": [{
            "name": "modbus-tcp",
            "params": {
                "address": "127.0.0.1:502",
                "unit_id": 1,
                "input_start": 0,
                "output_start": 0
            }
        }],
        "safe_state": [],
        "use_system_io": false
    })
}

/// The routes of the runtime's web API that change it, and the check of a deployment, which runs
/// the deployment's checks on its body, each with a body it would act on, and whether the body must
/// be JSON (§6.9.7: `/api/pair/start` takes no body and `/api/rollback` an optional one).
/// `/api/setup/apply` would set up the runtime's own project, which then holds a `runtime.toml`.
fn routes(code: &str) -> [(&'static str, Value, bool); 9] {
    [
        (
            "/api/deploy",
            json!({ "sources": [{ "path": "main.st", "content": "PROGRAM Main\nEND_PROGRAM\n" }] }),
            true,
        ),
        (
            "/api/deploy/check",
            json!({ "sources": [{ "path": "main.st", "content": "PROGRAM Main\nEND_PROGRAM\n" }] }),
            true,
        ),
        ("/api/rollback", json!({ "restart": "warm" }), false),
        ("/api/pair/start", json!({}), false),
        ("/api/pair/claim", json!({ "code": code }), true),
        ("/api/io/config", io_config(), true),
        (
            "/api/io/modbus-test",
            json!({ "address": "127.0.0.1:502", "timeout_ms": 100 }),
            true,
        ),
        (
            "/api/io/mqtt-test",
            json!({ "broker": "127.0.0.1:1883", "timeout_ms": 100 }),
            true,
        ),
        (
            "/api/setup/apply",
            json!({ "resource_name": "Res", "cycle_ms": 100, "driver": "loopback" }),
            true,
        ),
    ]
}

/// A `local` runtime on a project of its own, with a pairing store whose pending code is the
/// second value.
fn local_runtime(name: &str) -> (PathBuf, String, Arc<PairingStore>, String) {
    let project = make_project(name);
    let pairing = Arc::new(PairingStore::load(project.join("pairings.json")));
    let code = pairing.start_pairing().code;
    let base = start_test_server_with_options(
        control_state(source_fixture()),
        project.clone(),
        None,
        Some(pairing.clone()),
        WebAuthMode::Local,
    );
    (project, base, pairing, code)
}

/// Every route that changes the runtime refuses another site's request with 403 and
/// `permission_denied`, both when it carries the JSON that the route would act on and when its body
/// is not JSON at all, which a route that parsed its body before the rules would answer with 400
/// (§6.9.7: the rules apply "before parsing or dispatch"). None of them acts: the I/O configuration
/// is not saved, setup writes no `runtime.toml`, and the pending pairing code is neither replaced,
/// as a start would, nor taken, as a claim would, so its owner still claims it. Catches a route
/// that reads its body with no admission, as each of these did (G419), or before it.
#[test]
fn another_sites_request_is_refused_by_every_route_that_changes_the_runtime() {
    let (project, base, pairing, code) = local_runtime("post-admission-foreign-origin");
    let mut answers = Vec::new();
    for (route, body, _) in routes(&code) {
        let foreign = [JSON, FOREIGN_ORIGIN];
        answers.push((route, "its JSON", post(&base, route, &foreign, &body)));
        answers.push((
            route,
            "a body that is not JSON",
            post_text(&base, route, &foreign, "{"),
        ));
    }
    let io_saved = project.join("io.toml").exists();
    let set_up = project.join("runtime.toml").exists();
    let claimed = pairing.claim(&code, None);
    let _ = std::fs::remove_dir_all(&project);
    assert_eq!(answers.len(), 18, "nine routes, two bodies each");
    for (route, body, (status, answer)) in answers {
        assert_eq!(
            (status, &answer["ok"], answer["denial_code"].as_str()),
            (403, &json!(false), Some("permission_denied")),
            "{route} with {body}: {answer}"
        );
    }
    assert!(!io_saved, "a refused request saved the I/O configuration");
    assert!(!set_up, "a refused request applied setup");
    assert!(
        claimed.is_some(),
        "a refused request replaced or took the code"
    );
}

/// A route whose body is JSON refuses a body of another type, as a page's form or no-cors request
/// sends without asking the runtime first, with 415 and `contract_violation`, also from a program
/// on the same computer, which sends no `Origin`, and does not act. Catches a route that reads a
/// text body as JSON, as these did (G419).
#[test]
fn a_route_whose_body_is_json_refuses_another_content_type() {
    let (project, base, pairing, code) = local_runtime("post-admission-content-type");
    let answers: Vec<_> = routes(&code)
        .into_iter()
        .filter(|(_, _, json_body)| *json_body)
        .map(|(route, body, _)| (route, post(&base, route, &[TEXT], &body)))
        .collect();
    let io_saved = project.join("io.toml").exists();
    let set_up = project.join("runtime.toml").exists();
    let claimed = pairing.claim(&code, None);
    let _ = std::fs::remove_dir_all(&project);
    assert_eq!(
        answers.len(),
        7,
        "deploy, its check, claim, I/O save, both I/O tests and setup"
    );
    for (route, (status, answer)) in answers {
        assert_eq!(
            (status, &answer["ok"], answer["denial_code"].as_str()),
            (415, &json!(false), Some("contract_violation")),
            "{route}: {answer}"
        );
    }
    assert!(!io_saved, "a refused request saved the I/O configuration");
    assert!(!set_up, "a refused request applied setup");
    assert!(claimed.is_some(), "a refused claim took the code");
}

/// The runtime's own page, whose `Origin` is the runtime's, and a program on the same computer,
/// which sends no `Origin`, reach every route that changes the runtime: the rules refuse another
/// site, never the runtime's own clients. Each answer is the route's own:
///
/// - a body that is not JSON reaches each route that takes JSON, which refuses it with 400 (§6.9.7:
///   "Empty or malformed JSON returns HTTP 400"), so nothing is deployed or set up;
/// - a rollback without a body or a `Content-Type` reaches the rollback, which refuses it with
///   `resource_not_running`, because the test runtime's resource is Ready, never started, and a
///   rollback needs it Stopped (specification 34 §11.2, decision Q11);
/// - the page pairs, claims the code and saves the I/O configuration, and the program pairs.
///
/// Catches rules that compare `Origin` with something other than the request's own `Host`, that
/// require an `Origin` from loopback, or that require JSON of the rollback, whose body is optional.
#[test]
fn the_runtimes_own_page_and_a_program_on_the_same_computer_are_admitted() {
    let (project, base, _pairing, code) = local_runtime("post-admission-own-page");
    let own_origin = ("Origin", base.as_str());
    let mut parsed = Vec::new();
    for (route, _, json_body) in routes(&code) {
        if json_body {
            for (client, headers) in [("page", &[JSON, own_origin][..]), ("program", &[JSON][..])] {
                parsed.push((route, client, post_text(&base, route, headers, "{")));
            }
        }
    }
    let rollbacks = [("page", &[own_origin][..]), ("program", &[][..])]
        .map(|(client, headers)| (client, post_text(&base, "/api/rollback", headers, "")));
    let (started, start) = post(&base, "/api/pair/start", &[own_origin], &json!({}));
    let code = start["code"].as_str().unwrap_or_default().to_string();
    let (claimed, claim) = post(
        &base,
        "/api/pair/claim",
        &[JSON, own_origin],
        &json!({ "code": code }),
    );
    let (saved, _) = post(&base, "/api/io/config", &[JSON, own_origin], &io_config());
    let io_toml = std::fs::read_to_string(project.join("io.toml")).unwrap_or_default();
    let (local_start, local) = post(&base, "/api/pair/start", &[], &json!({}));
    let _ = std::fs::remove_dir_all(&project);
    assert_eq!(
        parsed.len(),
        14,
        "seven routes that take JSON, from the page and the program"
    );
    for (route, client, (status, answer)) in parsed {
        assert_eq!(status, 400, "{route} from the {client}: {answer}");
    }
    for (client, (status, answer)) in rollbacks {
        assert_eq!(
            (status, &answer["ok"], answer["error_code"].as_str()),
            (200, &json!(false), Some("resource_not_running")),
            "the rollback from the {client}: {answer}"
        );
    }
    assert_eq!((started, code.len()), (200, 6), "{start}");
    assert_eq!(claimed, 200, "{claim}");
    assert_eq!(claim["token"].as_str().map(str::len), Some(43), "{claim}");
    assert_eq!(saved, 200);
    assert!(io_toml.contains("modbus-tcp"), "io.toml:\n{io_toml}");
    assert_eq!(local_start, 200, "{local}");
    assert_eq!(local["code"].as_str().map(str::len), Some(6), "{local}");
}
