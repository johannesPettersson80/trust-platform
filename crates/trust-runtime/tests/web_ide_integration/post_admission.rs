//! Specification 11, section 6.9.7: every POST of the Web IDE takes the POST admission rules
//! before its session or authentication check. Before checklist G419c only `/api/ide/deploy` took
//! them, so another site's page could open sessions of an IDE in the default `local`
//! authentication, which admits the IDE's own computer, and push the IDE's own open session out of
//! its sixteen.

use super::*;

const JSON: (&str, &str) = ("Content-Type", "application/json");
const TEXT: (&str, &str) = ("Content-Type", "text/plain");
/// The `Origin` that a browser sends with a request of another site's page.
const FOREIGN_ORIGIN: (&str, &str) = ("Origin", "http://attacker.example");

/// Every POST route of the Web IDE.
const ROUTES: [&str; 26] = [
    "/api/ide/session",
    "/api/ide/io/config",
    "/api/ide/io/edit",
    "/api/ide/project/create",
    "/api/ide/project/open",
    "/api/ide/file",
    "/api/ide/fs/create",
    "/api/ide/fs/rename",
    "/api/ide/fs/move",
    "/api/ide/fs/delete",
    "/api/ide/frontend-telemetry",
    "/api/ide/diagnostics",
    "/api/ide/hover",
    "/api/ide/completion",
    "/api/ide/document-highlight",
    "/api/ide/definition",
    "/api/ide/references",
    "/api/ide/rename",
    "/api/ide/format",
    "/api/ide/runtime-toml/remove-key",
    "/api/ide/runtime-toml/edit",
    "/api/ide/sync-status",
    "/api/ide/deploy",
    "/api/ide/build",
    "/api/ide/test",
    "/api/ide/validate",
];

/// The status and JSON answer of a POST to `url` with exactly `headers` and the body `text`; an
/// answer that is not JSON is `Value::Null`.
fn post_with(url: &str, headers: &[(&str, &str)], text: &str) -> (u16, Value) {
    let mut request = ureq::post(url).config().http_status_as_error(false).build();
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let mut response = request.send(text).expect("web response");
    let status = response.status().as_u16();
    let body = response.body_mut().read_to_string().unwrap_or_default();
    (status, serde_json::from_str(&body).unwrap_or(Value::Null))
}

/// An Editor session that a program on the IDE's own computer opens, as every test here does.
fn editor_session(base: &str) -> String {
    let (status, answer) = request_json(
        "POST",
        &format!("{base}/api/ide/session"),
        Some(json!({ "role": "editor" })),
        &[],
    );
    assert_eq!(status, 200, "{answer}");
    answer["result"]["token"]
        .as_str()
        .expect("session token")
        .to_string()
}

/// The status of the project read with `session`: 200 while the session is open.
fn project_status(base: &str, session: &str) -> u16 {
    request_json(
        "GET",
        &format!("{base}/api/ide/project"),
        None,
        &[("X-Trust-Ide-Session", session)],
    )
    .0
}

/// Another site's page cannot open IDE sessions. It sends what it can send without asking the IDE
/// first, a `text/plain` body with its own `Origin`, sixteen times, as many as the IDE keeps
/// sessions. Worked from section 6.9.7: each request is refused with 415 and `contract_violation`,
/// and the IDE's own session stays open (its project read answers 200). Wrong behaviour caught: the
/// session route as it was, which read any body as JSON with no rules, issued sixteen sessions and
/// pushed the IDE's own, the oldest, out (its project read then answers 401).
#[test]
fn another_sites_page_cannot_open_sessions_or_push_out_the_ides_own() {
    let project = make_project("post-admission-sessions");
    let state = control_state(source_fixture(), ControlMode::Debug, None);
    let base = start_test_server(state, project.clone(), WebAuthMode::Local);
    let own = editor_session(&base);
    let answers: Vec<_> = (0..16)
        .map(|_| {
            let (status, answer) = post_with(
                &format!("{base}/api/ide/session"),
                &[TEXT, FOREIGN_ORIGIN],
                r#"{"role":"viewer"}"#,
            );
            (status, answer["denial_code"].clone())
        })
        .collect();
    let own_after = project_status(&base, &own);
    let _ = std::fs::remove_dir_all(&project);
    // One comparison, so that a failure shows both what another site's page got and whether the
    // IDE's own session is still open.
    assert_eq!(
        (answers, own_after),
        (vec![(415, json!("contract_violation")); 16], 200)
    );
}

/// Every POST route of the Web IDE refuses another site's page and a body that is not JSON before
/// its session check, with the IDE's own Editor session in the request. Worked from section 6.9.7:
/// JSON with another site's `Origin` gets 403 and `permission_denied`, and `text/plain` from a
/// program on the same computer, which may omit `Origin`, gets 415 and `contract_violation`. The
/// body names the project's `main.st`, which the routes that write would change, rename or delete;
/// it is unchanged. Wrong behaviour caught: a route that acts before the rules, or that the rules
/// do not reach, such as each of these but the deployment before G419c.
#[test]
fn every_ide_post_refuses_another_sites_page_and_a_body_that_is_not_json() {
    let project = make_project("post-admission-routes");
    let main_st = std::fs::read_to_string(project.join("main.st")).expect("read main.st");
    let state = control_state(source_fixture(), ControlMode::Debug, None);
    let base = start_test_server(state, project.clone(), WebAuthMode::Local);
    let session = editor_session(&base);
    let body = json!({
        "path": "main.st",
        "src_path": "main.st",
        "dst_path": "moved.st",
        "content": "",
        "expected_version": 1
    })
    .to_string();
    let answers: Vec<_> = ROUTES
        .iter()
        .flat_map(|route| {
            let url = format!("{base}{route}");
            let ide_session = ("X-Trust-Ide-Session", session.as_str());
            [
                (
                    route,
                    post_with(&url, &[JSON, FOREIGN_ORIGIN, ide_session], &body),
                ),
                (route, post_with(&url, &[TEXT, ide_session], &body)),
            ]
        })
        .map(|(route, (status, answer))| (*route, status, answer["denial_code"].clone()))
        .collect();
    let main_st_after = std::fs::read_to_string(project.join("main.st")).ok();
    let _ = std::fs::remove_dir_all(&project);
    let expected: Vec<_> = ROUTES
        .iter()
        .flat_map(|route| {
            [
                (*route, 403, json!("permission_denied")),
                (*route, 415, json!("contract_violation")),
            ]
        })
        .collect();
    assert_eq!(answers, expected);
    assert_eq!(main_st_after.as_deref(), Some(main_st.as_str()));
}

/// The IDE's own page, which sends its own `Origin` and JSON, opens a session and uses it: the
/// session route answers 200 with a token, and a POST with that session, the formatting of
/// `main.st`, answers 200. Wrong behaviour caught: rules that refuse the IDE's own page, or that
/// compare its `Origin` with something other than the request's `Host`.
#[test]
fn the_ides_own_page_opens_a_session_and_uses_it() {
    let project = make_project("post-admission-own-page");
    let state = control_state(source_fixture(), ControlMode::Debug, None);
    let base = start_test_server(state, project.clone(), WebAuthMode::Local);
    let own_page = ("Origin", base.as_str());
    let (opened, answer) = post_with(
        &format!("{base}/api/ide/session"),
        &[JSON, own_page],
        r#"{"role":"editor"}"#,
    );
    let session = answer["result"]["token"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let (formatted, formatting) = post_with(
        &format!("{base}/api/ide/format"),
        &[JSON, own_page, ("X-Trust-Ide-Session", session.as_str())],
        &json!({ "path": "main.st", "content": "PROGRAM Main\nEND_PROGRAM\n" }).to_string(),
    );
    let _ = std::fs::remove_dir_all(&project);
    assert_eq!(opened, 200, "{answer}");
    assert!(!session.is_empty(), "{answer}");
    assert_eq!(formatted, 200, "{formatting}");
}

/// A JSON string of exactly `size` bytes: JSON that no route takes as its request.
fn json_string_of(size: usize) -> String {
    format!("\"{}\"", "x".repeat(size - 2))
}

/// Every POST route of the Web IDE reads at most 1 MiB of its body. Worked from section 6.9.7:
/// "JSON body admission is inclusive at the route's byte limit. The limit is 1 MiB", "a larger
/// body returns HTTP 413 with `contract_violation`", and malformed JSON returns 400 with
/// `contract_violation`. Each route, with the IDE's own Editor session, gets a JSON string of
/// exactly 1,048,576 bytes, which it reads and refuses as a request that is not its own (400,
/// `contract_violation`, `invalid json`), and one of a byte more, which it refuses unread (413,
/// `contract_violation`). Nothing else happens, since no route takes a string. Wrong behaviour
/// caught: a route that reads its body without a limit, as the session, project, file, analysis,
/// telemetry and `runtime.toml` key routes did before checklist G510; they answered both bodies
/// 400 without a `denial_code`, after reading all of either.
#[test]
fn every_ide_post_reads_at_most_1_mib_of_its_body() {
    let project = make_project("post-admission-body-limit");
    let state = control_state(source_fixture(), ControlMode::Debug, None);
    let base = start_test_server(state, project.clone(), WebAuthMode::Local);
    let session = editor_session(&base);
    let headers = [JSON, ("X-Trust-Ide-Session", session.as_str())];
    let bodies = [json_string_of(1_048_576), json_string_of(1_048_577)];
    let answers: Vec<_> = ROUTES
        .iter()
        .flat_map(|route| {
            let url = format!("{base}{route}");
            bodies
                .iter()
                .map(|body| {
                    let (status, answer) = post_with(&url, &headers, body);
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
    let _ = std::fs::remove_dir_all(&project);
    let expected: Vec<_> = ROUTES
        .iter()
        .flat_map(|route| {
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
}
