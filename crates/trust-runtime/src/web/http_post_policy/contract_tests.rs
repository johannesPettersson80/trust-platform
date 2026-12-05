use std::net::SocketAddr;

use serde_json::Value;
use tiny_http::{Header, Method, Request, TestRequest};

use super::*;

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).expect("valid header")
}

fn request(remote: &str, headers: &[(&str, &str)], body: &'static str) -> Request {
    let mut request = TestRequest::new()
        .with_method(Method::Post)
        .with_remote_addr(remote.parse::<SocketAddr>().expect("socket"))
        .with_body(body);
    for (name, value) in headers {
        request = request.with_header(header(name, value));
    }
    request.into()
}

fn response_json(response: Response<std::io::Cursor<Vec<u8>>>) -> Value {
    serde_json::from_slice(response.into_reader().get_ref()).expect("JSON response")
}

fn assert_json_content_type(response: &Response<std::io::Cursor<Vec<u8>>>) {
    assert!(response.headers().iter().any(|header| {
        header.field.equiv("Content-Type")
            && header
                .value
                .as_str()
                .eq_ignore_ascii_case("application/json")
    }));
}

fn accepted_policy(remote: &str, headers: &[(&str, &str)], tls: bool, require_json: bool) -> bool {
    api_post_policy_check(&request(remote, headers, ""), tls, require_json).is_ok()
}

#[test]
fn json_body_at_the_exact_byte_limit_is_parsed() {
    let mut request = request("127.0.0.1:4100", &[], "1234");
    let value: Value = read_json_body(&mut request, 4).expect("exact limit");
    assert_eq!(value, json!(1234));
}

#[test]
fn json_body_one_byte_over_the_limit_is_too_large() {
    let mut request = request("127.0.0.1:4100", &[], "1234");
    assert_eq!(
        read_json_body::<Value>(&mut request, 3),
        Err(JsonBodyError::TooLarge)
    );
}

#[test]
fn malformed_json_is_distinct_from_an_oversized_body() {
    let mut request = request("127.0.0.1:4100", &[], "{nope");
    assert_eq!(
        read_json_body::<Value>(&mut request, 32),
        Err(JsonBodyError::InvalidJson)
    );
}

#[test]
fn empty_json_body_is_invalid_json() {
    let mut request = request("127.0.0.1:4100", &[], "");
    assert_eq!(
        read_json_body::<Value>(&mut request, 32),
        Err(JsonBodyError::InvalidJson)
    );
}

#[test]
fn nested_json_shape_is_preserved() {
    let mut request = request("127.0.0.1:4100", &[], r#"{"a":[true,null,3]}"#);
    let value: Value = read_json_body(&mut request, 64).expect("nested JSON");
    assert_eq!(value, json!({"a": [true, null, 3]}));
}

#[test]
fn maximum_usize_limit_does_not_overflow() {
    let mut request = request("127.0.0.1:4100", &[], "null");
    let value: Value = read_json_body(&mut request, usize::MAX).expect("overflow-safe limit");
    assert_eq!(value, Value::Null);
}

/// Specification 11 §6.8.2: an empty body of `POST /api/rollback` is the request without a
/// restart. Catches a reader that refuses it as malformed JSON, as [`read_json_body`] does.
#[test]
fn an_empty_optional_body_is_the_default_request() {
    let mut request = request("127.0.0.1:4100", &[], "");
    let rollback: RollbackRequest = read_optional_json_body(&mut request, 32).expect("empty body");
    assert_eq!(rollback.restart, None);
}

/// §6.8.2 and §6.9.7: a body that is not empty is JSON, so a malformed rollback is refused rather
/// than taken as the request without a restart, as it was (checklist G430).
#[test]
fn a_malformed_optional_body_is_invalid_json() {
    let mut request = request("127.0.0.1:4100", &[], "{");
    assert_eq!(
        read_optional_json_body::<Value>(&mut request, 32),
        Err(JsonBodyError::InvalidJson)
    );
}

/// §6.9.7: an optional body keeps the byte limit, inclusive. `{"restart":"warm"}` is 18 bytes, so
/// it is parsed at a limit of 18 and too large at 17.
#[test]
fn an_optional_body_keeps_the_byte_limit() {
    let mut exact = request("127.0.0.1:4100", &[], r#"{"restart":"warm"}"#);
    let rollback: RollbackRequest = read_optional_json_body(&mut exact, 18).expect("exact limit");
    assert_eq!(rollback.restart.as_deref(), Some("warm"));
    let mut over = request("127.0.0.1:4100", &[], r#"{"restart":"warm"}"#);
    assert_eq!(
        read_optional_json_body::<Value>(&mut over, 17),
        Err(JsonBodyError::TooLarge)
    );
}

#[test]
fn required_json_content_type_accepts_exact_media_type() {
    assert!(accepted_policy(
        "127.0.0.1:4100",
        &[("Content-Type", "application/json")],
        false,
        true
    ));
}

#[test]
fn required_json_content_type_is_ascii_case_insensitive() {
    assert!(accepted_policy(
        "127.0.0.1:4100",
        &[("content-type", "Application/JSON")],
        false,
        true
    ));
}

#[test]
fn required_json_content_type_accepts_media_type_parameters() {
    assert!(accepted_policy(
        "127.0.0.1:4100",
        &[("Content-Type", "application/json; charset=utf-8")],
        false,
        true
    ));
}

#[test]
fn required_json_content_type_rejects_missing_header() {
    let response = api_post_policy_check(&request("127.0.0.1:4100", &[], ""), false, true)
        .expect_err("missing media type");
    assert_eq!(response.status_code(), StatusCode(415));
    assert_json_content_type(&response);
    assert_eq!(
        response_json(response),
        json!({
            "ok": false,
            "denial_code": "contract_violation",
            "error": "Content-Type must be application/json"
        })
    );
}

#[test]
fn required_json_content_type_rejects_unrelated_media_type() {
    assert!(!accepted_policy(
        "127.0.0.1:4100",
        &[("Content-Type", "text/plain")],
        false,
        true
    ));
}

#[test]
fn required_json_content_type_rejects_prefix_and_suffix_lookalikes() {
    for value in ["application/jsonx", "application/json-patch+json"] {
        let response = api_post_policy_check(
            &request("127.0.0.1:4100", &[("Content-Type", value)], ""),
            false,
            true,
        )
        .expect_err("lookalike media type");
        assert_eq!(response.status_code(), StatusCode(415), "{value}");
    }
}

#[test]
fn optional_json_policy_does_not_require_content_type() {
    assert!(accepted_policy("127.0.0.1:4100", &[], false, false));
}

#[test]
fn missing_origin_is_allowed_for_ipv4_loopback() {
    assert!(accepted_policy(
        "127.0.0.1:4100",
        &[("Content-Type", "application/json")],
        false,
        true
    ));
}

#[test]
fn missing_origin_is_allowed_for_ipv6_loopback() {
    assert!(accepted_policy(
        "[::1]:4100",
        &[("Content-Type", "application/json")],
        false,
        true
    ));
}

#[test]
fn missing_origin_is_denied_for_non_loopback() {
    let response = api_post_policy_check(
        &request(
            "192.0.2.10:4100",
            &[("Content-Type", "application/json")],
            "",
        ),
        false,
        true,
    )
    .expect_err("non-loopback requires Origin");
    assert_eq!(response.status_code(), StatusCode(403));
    assert_json_content_type(&response);
    assert_eq!(
        response_json(response),
        json!({
            "ok": false,
            "denial_code": "permission_denied",
            "error": "missing Origin header"
        })
    );
}

#[test]
fn matching_http_origin_is_allowed() {
    assert!(accepted_policy(
        "192.0.2.10:4100",
        &[
            ("Content-Type", "application/json"),
            ("Origin", "http://runtime.example:8080"),
            ("Host", "runtime.example:8080"),
        ],
        false,
        true
    ));
}

#[test]
fn matching_https_origin_is_allowed_when_tls_is_enabled() {
    assert!(accepted_policy(
        "192.0.2.10:4100",
        &[
            ("Content-Type", "application/json"),
            ("Origin", "https://runtime.example"),
            ("Host", "runtime.example"),
        ],
        true,
        true
    ));
}

#[test]
fn origin_comparison_normalizes_ascii_case_and_one_trailing_slash() {
    assert!(accepted_policy(
        "192.0.2.10:4100",
        &[
            ("Content-Type", "application/json"),
            ("Origin", "HTTP://RUNTIME.EXAMPLE:8080/"),
            ("Host", "runtime.example:8080"),
        ],
        false,
        true
    ));
}

#[test]
fn opaque_null_origin_is_denied() {
    let response = api_post_policy_check(
        &request(
            "127.0.0.1:4100",
            &[
                ("Content-Type", "application/json"),
                ("Origin", "null"),
                ("Host", "runtime.example"),
            ],
            "",
        ),
        false,
        true,
    )
    .expect_err("opaque origin");
    assert_eq!(response.status_code(), StatusCode(403));
    assert_eq!(response_json(response)["denial_code"], "permission_denied");
}

#[test]
fn supplied_origin_requires_host() {
    let response = api_post_policy_check(
        &request(
            "127.0.0.1:4100",
            &[
                ("Content-Type", "application/json"),
                ("Origin", "http://runtime.example"),
            ],
            "",
        ),
        false,
        true,
    )
    .expect_err("missing Host");
    assert_eq!(response.status_code(), StatusCode(400));
    assert_eq!(
        response_json(response),
        json!({
            "ok": false,
            "denial_code": "contract_violation",
            "error": "missing Host header"
        })
    );
}

#[test]
fn mismatched_host_is_denied() {
    assert!(!accepted_policy(
        "192.0.2.10:4100",
        &[
            ("Content-Type", "application/json"),
            ("Origin", "http://attacker.example"),
            ("Host", "runtime.example"),
        ],
        false,
        true
    ));
}

#[test]
fn mismatched_scheme_is_denied() {
    assert!(!accepted_policy(
        "192.0.2.10:4100",
        &[
            ("Content-Type", "application/json"),
            ("Origin", "https://runtime.example"),
            ("Host", "runtime.example"),
        ],
        false,
        true
    ));
}

#[test]
fn mismatched_port_is_denied() {
    assert!(!accepted_policy(
        "192.0.2.10:4100",
        &[
            ("Content-Type", "application/json"),
            ("Origin", "http://runtime.example:9000"),
            ("Host", "runtime.example:8080"),
        ],
        false,
        true
    ));
}

#[test]
fn origin_prefix_attack_is_denied() {
    assert!(!accepted_policy(
        "192.0.2.10:4100",
        &[
            ("Content-Type", "application/json"),
            ("Origin", "http://runtime.example.attacker.invalid"),
            ("Host", "runtime.example"),
        ],
        false,
        true
    ));
}

#[test]
fn origin_with_a_path_is_denied() {
    assert!(!accepted_policy(
        "192.0.2.10:4100",
        &[
            ("Content-Type", "application/json"),
            ("Origin", "http://runtime.example/control"),
            ("Host", "runtime.example"),
        ],
        false,
        true
    ));
}

#[test]
fn invalid_body_response_has_stable_contract() {
    let response = json_body_error_response(JsonBodyError::InvalidBody);
    assert_eq!(response.status_code(), StatusCode(400));
    assert_json_content_type(&response);
    assert_eq!(
        response_json(response),
        json!({
            "ok": false,
            "denial_code": "contract_violation",
            "error": "invalid body"
        })
    );
}

#[test]
fn oversized_body_response_has_stable_contract() {
    let response = json_body_error_response(JsonBodyError::TooLarge);
    assert_eq!(response.status_code(), StatusCode(413));
    assert_json_content_type(&response);
    assert_eq!(
        response_json(response),
        json!({
            "ok": false,
            "denial_code": "contract_violation",
            "error": "request body exceeds maximum size"
        })
    );
}

#[test]
fn invalid_json_response_has_stable_contract() {
    let response = json_body_error_response(JsonBodyError::InvalidJson);
    assert_eq!(response.status_code(), StatusCode(400));
    assert_json_content_type(&response);
    assert_eq!(
        response_json(response),
        json!({
            "ok": false,
            "denial_code": "contract_violation",
            "error": "invalid json"
        })
    );
}

/// Specification 11, the POST admission rules and "Unified Web IDE deploy contract": a POST that
/// this runtime proxies to another one (`/api/control/proxy`, the IDE's deploy task) names that
/// runtime in `Host` and `Origin`, so that the other runtime admits it from another computer. Worked
/// from the rules: a peer at 192.168.1.20, which is no loopback, is admitted only with the Origin
/// `http://<Host>`. Wrong behaviour caught: a proxied POST without `Origin`, which a runtime on
/// another computer refuses with 403 `missing Origin header` (checklist G395's review).
#[test]
fn a_proxied_post_names_the_other_runtime_so_that_it_admits_it_from_another_computer() {
    use std::io::{BufRead, BufReader, Read, Write};

    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a listener");
    let address = listener.local_addr().expect("its address");
    let other_runtime = std::thread::spawn(move || {
        let (stream, _) = listener.accept().expect("the proxied request");
        let mut reader = BufReader::new(stream);
        let mut head = Vec::new();
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).expect("a header line");
            if line.trim_end().is_empty() {
                break;
            }
            head.push(line.trim_end().to_string());
        }
        let length = head
            .iter()
            .find_map(|line| {
                let (name, value) = line.split_once(':')?;
                name.eq_ignore_ascii_case("Content-Length")
                    .then(|| value.trim().parse::<usize>().ok())?
            })
            .unwrap_or(0);
        let mut body = vec![0; length];
        reader.read_exact(&mut body).expect("the request body");
        let answer = "{\"ok\":true}";
        write!(
            reader.get_mut(),
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
            answer.len()
        )
        .expect("the answer");
        head
    });
    let (status, _) = crate::web::aux_routes::proxy_remote_post(
        &ureq::tls::TlsConfig::default(),
        &address.to_string(),
        "/api/control",
        None,
        None,
        &serde_json::json!({ "type": "status" }),
        5_000,
    )
    .expect("the proxy posts");
    assert_eq!(status, 200);
    let head = other_runtime.join().expect("the other runtime's thread");
    // The head is replayed below without its body, so without the body's length.
    let headers: Vec<(&str, &str)> = head
        .iter()
        .skip(1)
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim(), value.trim()))
        .filter(|(name, _)| !name.eq_ignore_ascii_case("Content-Length"))
        .collect();
    let origin = format!("http://{address}");
    assert!(
        headers
            .iter()
            .any(|(name, value)| name.eq_ignore_ascii_case("Origin") && *value == origin),
        "{head:?}"
    );
    assert!(
        accepted_policy("192.168.1.20:5000", &headers, false, true),
        "{head:?}"
    );
}

/// Specification 11 §6.9.7: what `post_to_runtime` names for an address of another runtime, worked
/// from the rules: `Host` is the URL's host with its port as written, an IPv6 address in brackets,
/// and `Origin` its scheme with that host, so a peer at 192.168.1.20, which is no loopback, is
/// admitted by a runtime with TLS for `https` and without for `http`. A URL without a host names
/// nothing. Wrong behaviour caught: an IPv6 host without brackets or an `Origin` with another
/// scheme, which the other runtime refuses with 403.
#[test]
fn a_post_to_another_runtime_names_its_host_and_origin_as_its_rules_compare_them() {
    for (url, host, origin, tls) in [
        (
            "http://192.0.2.10:8080/api/control",
            "192.0.2.10:8080",
            "http://192.0.2.10:8080",
            false,
        ),
        (
            "http://[2001:db8::1]:8080/api/io/config",
            "[2001:db8::1]:8080",
            "http://[2001:db8::1]:8080",
            false,
        ),
        (
            "https://plc.example/api/control",
            "plc.example",
            "https://plc.example",
            true,
        ),
    ] {
        assert_eq!(
            host_and_origin(url),
            Some((host.to_string(), origin.to_string())),
            "{url}"
        );
        assert!(
            accepted_policy(
                "192.168.1.20:5000",
                &[
                    ("Content-Type", "application/json"),
                    ("Host", host),
                    ("Origin", origin)
                ],
                tls,
                true
            ),
            "{url}"
        );
    }
    assert_eq!(host_and_origin("/api/control"), None);
}
