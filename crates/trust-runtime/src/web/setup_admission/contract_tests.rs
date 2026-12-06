//! Specification 22, "Browser setup admission": the wizard admits only a local client when setup
//! needs no token, and every `POST` takes the runtime's POST admission rules (specification 11,
//! §6.9.7). Each expected status is worked from those rules.

use std::io::Read;
use std::net::SocketAddr;

use tiny_http::{Header, Method, Request, TestRequest};

use super::*;

fn request(method: Method, remote: &str, headers: &[(&str, &str)]) -> Request {
    let mut request = TestRequest::new()
        .with_method(method)
        .with_remote_addr(remote.parse::<SocketAddr>().expect("socket"));
    for (name, value) in headers {
        request = request.with_header(
            Header::from_bytes(name.as_bytes(), value.as_bytes()).expect("valid header"),
        );
    }
    request.into()
}

/// The status that refuses the request, or `None` when the wizard admits it.
fn refusal(
    token_required: bool,
    method: Method,
    remote: &str,
    headers: &[(&str, &str)],
) -> Option<u16> {
    browser_setup_admission(&request(method, remote, headers), token_required)
        .err()
        .map(|response| response.status_code().0)
}

const JSON: (&str, &str) = ("Content-Type", "application/json");

/// A request's headers with the status that refuses it, or `None` when the wizard admits it.
type Case<'a> = (&'a [(&'a str, &'a str)], Option<u16>);

/// Without a token, the setup page opened as `localhost`, a loopback address or `[::1]` is
/// admitted, and so is a program that names no `Host`. Wrong behaviour caught: a rule that refuses
/// the address the wizard prints, `http://localhost:<port>/setup`.
#[test]
fn without_a_token_the_setup_page_on_this_computer_is_admitted() {
    for host in ["localhost:8080", "127.0.0.1:8080", "[::1]:8080"] {
        assert_eq!(
            refusal(false, Method::Get, "127.0.0.1:50000", &[("Host", host)]),
            None,
            "{host}"
        );
    }
    assert_eq!(refusal(false, Method::Get, "127.0.0.1:50000", &[]), None);
}

/// Without a token, a request that names this computer otherwise is refused with 403, whatever it
/// asks: a page of another site renamed to this computer's address (DNS rebinding) reads the
/// defaults and applies with its own `Origin`, which then matches its `Host`. Wrong behaviour
/// caught: the wizard as it was, which admitted every request when it needed no token.
#[test]
fn without_a_token_a_page_that_names_this_computer_otherwise_is_refused() {
    let rebound = [("Host", "attacker.example:8080")];
    assert_eq!(
        refusal(false, Method::Get, "127.0.0.1:50000", &rebound),
        Some(403)
    );
    assert_eq!(
        refusal(
            false,
            Method::Post,
            "127.0.0.1:50000",
            &[
                ("Host", "attacker.example:8080"),
                ("Origin", "http://attacker.example:8080"),
                JSON,
            ],
        ),
        Some(403)
    );
}

/// Every `POST` takes the runtime's POST admission rules, with or without a token. Worked from
/// specification 11, §6.9.7:
///
/// - a body that is not JSON, as a form or a `no-cors` request sends it, is refused with 415;
/// - another site's `Origin`, `null` and an `https` `Origin` on the plain HTTP wizard are refused
///   with 403;
/// - the setup page's own `Origin` is admitted, and so is a loopback program without one;
/// - with a token, a client on another computer without `Origin` is refused with 403.
///
/// Wrong behaviour caught: an apply route that takes any body from any page, as it did.
#[test]
fn every_post_takes_the_runtimes_post_admission_rules() {
    let local = "127.0.0.1:50000";
    let host = ("Host", "localhost:8080");
    for token_required in [false, true] {
        let cases: [Case; 7] = [
            (&[host, ("Content-Type", "text/plain")], Some(415)),
            (
                &[host, ("Content-Type", "application/x-www-form-urlencoded")],
                Some(415),
            ),
            (
                &[host, JSON, ("Origin", "http://attacker.example")],
                Some(403),
            ),
            (&[host, JSON, ("Origin", "null")], Some(403)),
            (
                &[host, JSON, ("Origin", "https://localhost:8080")],
                Some(403),
            ),
            (&[host, JSON, ("Origin", "http://localhost:8080")], None),
            (&[host, JSON], None),
        ];
        for (headers, expected) in cases {
            assert_eq!(
                refusal(token_required, Method::Post, local, headers),
                expected,
                "token required {token_required}: {headers:?}"
            );
        }
    }
    let remote = "192.0.2.10:50000";
    let device = ("Host", "192.0.2.20:8080");
    assert_eq!(
        refusal(true, Method::Post, remote, &[device, JSON]),
        Some(403)
    );
    assert_eq!(
        refusal(
            true,
            Method::Post,
            remote,
            &[device, JSON, ("Origin", "http://192.0.2.20:8080")]
        ),
        None
    );
}

/// With a token, as with remote access, a client on another computer reaches the wizard's own
/// token check: the token, not the address, protects remote setup. Wrong behaviour caught: the
/// local rule applied to remote setup, which would refuse every remote browser.
#[test]
fn with_a_token_a_client_on_another_computer_is_left_to_the_token_check() {
    assert_eq!(
        refusal(
            true,
            Method::Get,
            "192.0.2.10:50000",
            &[("Host", "plc-a.local:8080")]
        ),
        None
    );
}

/// The limit of a body that the wizard reads, as the runtime's routes have it: 1 MiB.
const LIMIT: usize = 1_048_576;

/// The status and the denial code that refuse the body `body`, or `None` when the wizard reads it.
fn body_refusal(body: String) -> Option<(u16, String)> {
    let body: &'static str = Box::leak(body.into_boxed_str());
    let mut request: Request = TestRequest::new()
        .with_method(Method::Post)
        .with_body(body)
        .into();
    let refusal = browser_setup_body::<serde_json::Value>(&mut request).err()?;
    let status = refusal.status_code().0;
    let mut text = String::new();
    refusal
        .into_reader()
        .read_to_string(&mut text)
        .expect("the refusal's body");
    let refusal: serde_json::Value = serde_json::from_str(&text).expect("a refusal in JSON");
    Some((
        status,
        refusal["denial_code"].as_str().unwrap_or("").to_string(),
    ))
}

/// A JSON object padded with spaces, which JSON allows, to `length` bytes.
fn padded(length: usize) -> String {
    let object = r#"{"resource_name":"plc"}"#;
    format!("{object}{}", " ".repeat(length - object.len()))
}

/// Specification 11 §6.9.7, inclusive at the limit: a body of exactly 1 MiB is read, and one byte
/// more is refused with 413 and `contract_violation`. Catches a wizard that reads a body of any
/// size (checklist G433), and a limit one byte off either way.
#[test]
fn a_body_is_read_up_to_1_mib_and_refused_with_413_beyond() {
    assert_eq!(body_refusal(padded(LIMIT)), None);
    assert_eq!(
        body_refusal(padded(LIMIT + 1)),
        Some((413, "contract_violation".to_string()))
    );
}

/// An empty body, and one that is not JSON, are refused with 400 and `contract_violation`.
/// Catches a wizard that applies its defaults for a body that it cannot read.
#[test]
fn a_body_that_is_not_json_is_refused_with_400() {
    for body in ["", "{", "project_path=/srv/plc"] {
        assert_eq!(
            body_refusal(body.to_string()),
            Some((400, "contract_violation".to_string())),
            "{body:?}"
        );
    }
}
