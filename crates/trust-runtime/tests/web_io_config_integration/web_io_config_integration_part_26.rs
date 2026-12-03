//! Specification 11, §6.9.7: every state-changing route of the runtime's web API applies the POST
//! admission rules before it reads its body or acts. In the default `local` authentication a
//! loopback client is Admin with no credential, and a page that the user's browser shows is such a
//! client: the rules are what keeps a page of another site, which the browser sends with that
//! site's `Origin`, from deploying, rolling back, pairing or rewriting the I/O configuration. Every
//! request here comes from loopback, which the authentication admits, so a refusal can only be the
//! rules'. Checklist G419: these routes read their bodies with no admission at all.

use super::*;

const JSON: (&str, &str) = ("Content-Type", "application/json");
const TEXT: (&str, &str) = ("Content-Type", "text/plain");
/// The `Origin` that a browser sends with a request of another site's page.
const FOREIGN_ORIGIN: (&str, &str) = ("Origin", "http://evil.example");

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

/// The routes of the runtime's web API that change it, each with a body it would act on, and
/// whether the body must be JSON (§6.9.7: `/api/pair/start` takes no body and `/api/rollback` an
/// optional one).
fn routes(code: &str) -> [(&'static str, Value, bool); 7] {
    [
        (
            "/api/deploy",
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
    ]
}

/// The status and JSON answer of `POST <route>` with `headers` and `body`.
fn post(base: &str, route: &str, headers: &[(&str, &str)], body: &Value) -> (u16, Value) {
    let mut request = ureq::post(&format!("{base}{route}"))
        .config()
        .http_status_as_error(false)
        .build();
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let mut response = request
        .send(body.to_string().as_str())
        .unwrap_or_else(|error| panic!("POST {route}: {error}"));
    let status = response.status().as_u16();
    let text = response.body_mut().read_to_string().unwrap_or_default();
    (status, serde_json::from_str(&text).unwrap_or(Value::Null))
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

/// Every route that changes the runtime refuses another site's request, sent with the JSON it
/// would act on, with 403 and `permission_denied`, and none of them acts: the I/O configuration is
/// not saved, and the pending pairing code is neither replaced, as a start would, nor taken, as a
/// claim would, so its owner still claims it. Catches a route that reads its body with no
/// admission, as each of these did (G419).
#[test]
fn another_sites_request_is_refused_by_every_route_that_changes_the_runtime() {
    let (project, base, pairing, code) = local_runtime("post-admission-foreign-origin");
    let answers: Vec<_> = routes(&code)
        .into_iter()
        .map(|(route, body, _)| (route, post(&base, route, &[JSON, FOREIGN_ORIGIN], &body)))
        .collect();
    let io_saved = project.join("io.toml").exists();
    let claimed = pairing.claim(&code, None);
    let _ = std::fs::remove_dir_all(&project);
    for (route, (status, answer)) in answers {
        assert_eq!(
            (status, &answer["ok"], answer["denial_code"].as_str()),
            (403, &json!(false), Some("permission_denied")),
            "{route}: {answer}"
        );
    }
    assert!(!io_saved, "a refused request saved the I/O configuration");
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
    let claimed = pairing.claim(&code, None);
    let _ = std::fs::remove_dir_all(&project);
    assert_eq!(
        answers.len(),
        5,
        "deploy, claim, I/O save and both I/O tests"
    );
    for (route, (status, answer)) in answers {
        assert_eq!(
            (status, &answer["ok"], answer["denial_code"].as_str()),
            (415, &json!(false), Some("contract_violation")),
            "{route}: {answer}"
        );
    }
    assert!(!io_saved, "a refused request saved the I/O configuration");
    assert!(claimed.is_some(), "a refused claim took the code");
}

/// The runtime's own page, whose `Origin` is the runtime's, pairs and saves the I/O configuration,
/// and a program on the same computer, which sends no `Origin`, pairs: the rules refuse another
/// site, never the runtime's own clients. Catches rules that compare `Origin` with something other
/// than the request's own `Host`, or that require an `Origin` from loopback.
#[test]
fn the_runtimes_own_page_and_a_program_on_the_same_computer_are_admitted() {
    let (project, base, _pairing, _code) = local_runtime("post-admission-own-page");
    let own_origin = ("Origin", base.as_str());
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
    assert_eq!((started, code.len()), (200, 6), "{start}");
    assert_eq!(claimed, 200, "{claim}");
    assert_eq!(claim["token"].as_str().map(str::len), Some(43), "{claim}");
    assert_eq!(saved, 200);
    assert!(io_toml.contains("modbus-tcp"), "io.toml:\n{io_toml}");
    assert_eq!(local_start, 200, "{local}");
    assert_eq!(local["code"].as_str().map(str::len), Some(6), "{local}");
}
