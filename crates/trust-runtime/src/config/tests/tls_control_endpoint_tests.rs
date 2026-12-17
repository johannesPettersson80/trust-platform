//! A `tls://` control endpoint is served with `[runtime.tls]` and needs the control token for every
//! request, so a configuration that names one without them is refused at load (specification 11,
//! 6.8.0b, "What it needs").

use super::*;
use crate::error::RuntimeError;

const NEEDS_TLS: &str =
    "a tls:// control endpoint needs [runtime.tls] with a certificate and a key";
const NEEDS_TOKEN: &str = "a tls:// control endpoint needs [runtime.control] auth_token";
const TLS_SECTION: &str =
    "[runtime.tls]\nmode = \"self-managed\"\ncert_path = \"cert.pem\"\nkey_path = \"key.pem\"\n";

/// [`runtime_toml`] with the control endpoint `tls://0.0.0.0:4850`, the control token `token` when
/// there is one, and `extra` after the other sections.
fn tls_endpoint_toml(token: Option<&str>, extra: &str) -> String {
    let control = match token {
        Some(token) => format!("endpoint = \"tls://0.0.0.0:4850\"\nauth_token = \"{token}\""),
        None => "endpoint = \"tls://0.0.0.0:4850\"".to_string(),
    };
    let text = runtime_toml().replace("endpoint = \"unix:///tmp/trust-runtime.sock\"", &control);
    format!("{text}\n{extra}\n")
}

/// The message that `text` is refused with, after the name of the file that the loader puts before
/// every message of a configuration that it refuses.
fn refusal(text: &str) -> String {
    match parse_runtime_toml_from_text(text, "runtime.toml") {
        Err(RuntimeError::InvalidConfig(message)) => message
            .strip_prefix("runtime.toml: ")
            .unwrap_or_else(|| panic!("the refusal does not name its file: {message}"))
            .to_string(),
        Err(other) => panic!("the configuration was refused as another kind of error: {other}"),
        Ok(_) => panic!("the configuration was accepted"),
    }
}

// Specification 11, 6.8.0b: a `tls://` endpoint with `[runtime.tls]` absent, or with `mode =
// "disabled"`, is refused with the stated message. Catches a runtime that loads such a
// configuration and then serves the endpoint without a certificate, or not at all.
#[test]
fn tls_endpoint_without_tls_materials_is_refused() {
    assert_eq!(
        refusal(&tls_endpoint_toml(Some("a-control-token"), "")),
        NEEDS_TLS
    );
    assert_eq!(
        refusal(&tls_endpoint_toml(
            Some("a-control-token"),
            "[runtime.tls]\nmode = \"disabled\"\n"
        )),
        NEEDS_TLS
    );
}

// Specification 11, 6.8.0b: a `tls://` endpoint without `[runtime.control] auth_token` is refused
// with the stated message, since every request on it needs a credential. Catches a runtime that
// serves the endpoint with a token it did not get from its configuration.
#[test]
fn tls_endpoint_without_a_token_is_refused() {
    assert_eq!(refusal(&tls_endpoint_toml(None, TLS_SECTION)), NEEDS_TOKEN);
}

// Specification 11, 6.8.0b: with a certificate and a key and a control token a `tls://` endpoint
// is loaded as it is written. Catches a refusal that is too wide, and an endpoint that the loader
// rewrites.
#[test]
fn tls_endpoint_with_tls_materials_and_a_token_is_accepted() {
    let config = parse_runtime_toml_from_text(
        &tls_endpoint_toml(Some("a-control-token"), TLS_SECTION),
        "runtime.toml",
    )
    .expect("a valid tls endpoint configuration");
    assert_eq!(
        config.control_endpoint.as_deref(),
        Some("tls://0.0.0.0:4850")
    );
    assert_eq!(
        config.control_auth_token.as_deref(),
        Some("a-control-token")
    );
}

// Specification 11, 6.8.0b names the `tls://` scheme only: the other endpoints keep their own
// rules, so a `unix://` endpoint needs neither a token nor TLS. Catches a check that applies to
// every endpoint.
#[test]
fn tls_rules_leave_the_other_endpoints_alone() {
    parse_runtime_toml_from_text(&runtime_toml(), "runtime.toml")
        .expect("a unix endpoint needs no TLS and no token");
}
