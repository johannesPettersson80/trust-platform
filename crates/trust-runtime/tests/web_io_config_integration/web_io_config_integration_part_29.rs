//! Specification 11 §6.9.7: "JSON body admission is inclusive at the route's byte limit", 1 MiB,
//! or 256 MiB for `POST /api/deploy`; "a larger body returns HTTP 413. Empty or malformed JSON
//! returns HTTP 400", except that §6.8.2 takes an empty body of `POST /api/rollback` as the
//! request without a restart. Every request here comes from loopback without `Origin`, which the
//! default `local` authentication makes Admin and the admission rules admit, so each answer is the
//! route's own. The test runtime's resource is Ready, never started, so a deployment or rollback
//! that gets as far as the resource state is refused with `resource_not_running` (specification
//! 34 §11.2). Checklist G430: these routes read their bodies without a limit, and the rollback took
//! a malformed body as the request without a restart.

use std::io::{Read, Write};
use std::net::TcpStream;

use super::web_io_config_integration_part_27::{post_text, JSON};
use super::*;

const MIB: usize = 1024 * 1024;

/// The routes whose JSON body may hold at most 1 MiB and that the G430 change bounded.
const ONE_MIB_ROUTES: [&str; 5] = [
    "/api/rollback",
    "/api/io/config",
    "/api/io/modbus-test",
    "/api/io/mqtt-test",
    "/api/setup/apply",
];

/// The status and JSON answer of `POST <route>` with a JSON body of `len` bytes: `head`, then
/// spaces, which JSON allows after a value. The body is written as it goes, so that the test holds
/// no copy of it; an answer that is not JSON is `Value::Null`.
fn post_padded(base: &str, route: &str, head: &str, len: usize) -> (u16, Value) {
    let address = base.trim_start_matches("http://");
    let mut stream = TcpStream::connect(address).expect("connect to the test runtime");
    write!(
        stream,
        "POST {route} HTTP/1.1\r\nHost: {address}\r\nContent-Type: application/json\r\n\
         Content-Length: {len}\r\nConnection: close\r\n\r\n{head}"
    )
    .expect("send the request's head");
    let spaces = [b' '; 64 * 1024];
    let mut left = len - head.len();
    while left > 0 {
        let part = left.min(spaces.len());
        stream.write_all(&spaces[..part]).expect("send the body");
        left -= part;
    }
    let mut answer = String::new();
    stream.read_to_string(&mut answer).expect("read the answer");
    let status = answer
        .split(' ')
        .nth(1)
        .and_then(|code| code.parse().ok())
        .unwrap_or(0);
    let body = answer.split_once("\r\n\r\n").map_or("", |(_, body)| body);
    (status, serde_json::from_str(body).unwrap_or(Value::Null))
}

/// The status, `denial_code` and `error` of an answer.
fn refusal((status, answer): &(u16, Value)) -> (u16, Option<&str>, Option<&str>) {
    (
        *status,
        answer["denial_code"].as_str(),
        answer["error"].as_str(),
    )
}

/// §6.9.7: each 1 MiB route refuses a body one byte over its limit with 413 and
/// `contract_violation`, and acts on nothing: the I/O configuration is not saved and setup writes
/// no `runtime.toml`. The body is `{}` and spaces, so a route that read it all would act on `{}`
/// or refuse it for its content, never with 413: setup would set the project up, the rollback
/// would reach the resource state. Catches a route that reads its body without the limit, as these
/// did (G430).
#[test]
fn a_body_one_byte_over_a_routes_limit_is_refused_and_nothing_acts() {
    let project = make_project("body-limit-over");
    let base = start_test_server(control_state(source_fixture()), project.clone());
    let answers: Vec<_> = ONE_MIB_ROUTES
        .iter()
        .map(|route| (route, post_padded(&base, route, "{}", MIB + 1)))
        .collect();
    let io_saved = project.join("io.toml").exists();
    let set_up = project.join("runtime.toml").exists();
    let _ = std::fs::remove_dir_all(&project);
    let statuses: Vec<_> = answers
        .iter()
        .map(|(route, (status, _))| (**route, *status))
        .collect();
    let expected: Vec<_> = ONE_MIB_ROUTES.iter().map(|route| (*route, 413)).collect();
    assert_eq!(statuses, expected, "each route refuses the oversized body");
    for (route, answer) in &answers {
        assert_eq!(
            refusal(answer),
            (
                413,
                Some("contract_violation"),
                Some("request body exceeds maximum size")
            ),
            "{route}: {}",
            answer.1
        );
    }
    assert!(!io_saved, "an oversized body saved the I/O configuration");
    assert!(!set_up, "an oversized body applied setup");
}

/// §6.9.7: `POST /api/deploy` carries a program image of up to 64 MiB as base64, an HMI bundle and
/// the sources, so its limit is 256 MiB. A deployment of nothing, `{}` and spaces, one byte over
/// 1 MiB is parsed and refused by the deployment's own checks, as this project has no
/// `runtime.toml` for its preflight to read (specification 11, `POST /api/deploy`); one byte over
/// 256 MiB is refused with 413. Catches the general 1 MiB limit on the deployment, which would
/// refuse a program whose image is larger than about 750 KiB, and a deployment read without a
/// limit.
#[test]
fn a_deployment_takes_a_body_of_up_to_256_mib() {
    let project = make_project("body-limit-deploy");
    let base = start_test_server(control_state(source_fixture()), project.clone());
    let (status, answer) = post_padded(&base, "/api/deploy", "{}", MIB + 1);
    let oversized = post_padded(&base, "/api/deploy", "{}", 256 * MIB + 1);
    let _ = std::fs::remove_dir_all(&project);
    assert_eq!(
        (
            status,
            &answer["ok"],
            answer["error"]
                .as_str()
                .is_some_and(|error| error.contains("deploy preflight requires runtime.toml")),
        ),
        (200, &json!(false), true),
        "a deployment over 1 MiB: {answer}"
    );
    assert_eq!(
        refusal(&oversized),
        (
            413,
            Some("contract_violation"),
            Some("request body exceeds maximum size")
        ),
        "a deployment over 256 MiB: {}",
        oversized.1
    );
}

/// §6.9.7: "Empty or malformed JSON returns HTTP 400", with `contract_violation`, on each of the
/// six routes, and §6.8.2: a malformed rollback is refused before anything rolls back, while an
/// empty body asks for no restart and reaches the resource state. Catches a rollback that takes a
/// malformed body as the request without a restart, as it did (G430), and one that refuses the
/// empty body that a program sends.
#[test]
fn malformed_json_is_refused_and_an_empty_rollback_asks_for_no_restart() {
    let project = make_project("body-limit-malformed");
    let base = start_test_server(control_state(source_fixture()), project.clone());
    let answers: Vec<_> = std::iter::once("/api/deploy")
        .chain(ONE_MIB_ROUTES)
        .map(|route| (route, post_text(&base, route, &[JSON], "{")))
        .collect();
    let (status, empty) = post_text(&base, "/api/rollback", &[], "");
    let _ = std::fs::remove_dir_all(&project);
    let statuses: Vec<_> = answers
        .iter()
        .map(|(route, (status, _))| (*route, *status))
        .collect();
    let expected: Vec<_> = std::iter::once("/api/deploy")
        .chain(ONE_MIB_ROUTES)
        .map(|route| (route, 400))
        .collect();
    assert_eq!(statuses, expected, "each route refuses `{{` with 400");
    for (route, answer) in &answers {
        assert_eq!(
            refusal(answer),
            (400, Some("contract_violation"), Some("invalid json")),
            "{route}: {}",
            answer.1
        );
    }
    assert_eq!(
        (status, &empty["ok"], empty["error_code"].as_str()),
        (200, &json!(false), Some("resource_not_running")),
        "an empty rollback: {empty}"
    );
}
