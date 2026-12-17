//! The endpoint file and the target of a runtime at a `tls://` endpoint (specification 11, 6.8.0b,
//! "On the runtime's own computer").

use std::net::SocketAddr;

use serde_json::Value;

use super::file::PublishedEndpoint;
use super::test_support::{tcp, Scratch};
use super::{
    endpoint_file_path, resolve_with, ControlEndpoint, ControlTargetError, EndpointSource,
};

/// A certificate sum: 64 lowercase hexadecimal digits.
const SUM: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn tls(text: &str) -> ControlEndpoint {
    ControlEndpoint::Tls(text.parse::<SocketAddr>().expect("socket address"))
}

/// The endpoint file of `project` as JSON.
fn file_json(project: &Scratch) -> Value {
    let text = std::fs::read_to_string(endpoint_file_path(project.path())).expect("endpoint file");
    serde_json::from_str(&text).expect("the endpoint file is JSON")
}

// Specification 11, 6.8.0b: the endpoint file of a runtime at a `tls://` endpoint names its
// certificate's sum as `cert_sha256`, 64 lowercase hexadecimal digits, and keeps schema version 1;
// the field is absent for another endpoint. Catches a file without the sum, a client then
// pinning nothing; a schema version that moved, which makes older readers refuse the file; and a
// field that `tcp://` runtimes write as well, with a sum that is no certificate's.
#[test]
fn endpoint_file_of_a_tls_runtime_names_its_certificate_sum() {
    let project = Scratch::new("tls-file");
    let published =
        PublishedEndpoint::publish_certified(project.path(), &tls("0.0.0.0:4850"), None, Some(SUM))
            .expect("publish the endpoint file");
    let file = file_json(&project);
    assert_eq!(file["schema_version"], 1);
    assert_eq!(file["endpoint"], "tls://0.0.0.0:4850");
    assert_eq!(file["cert_sha256"], SUM);
    drop(published);

    let other = Scratch::new("tcp-file");
    let published = PublishedEndpoint::publish(other.path(), &tcp("127.0.0.1:5555"), None)
        .expect("publish the endpoint file");
    let file = file_json(&other);
    assert_eq!(file["schema_version"], 1);
    assert!(file.get("cert_sha256").is_none(), "{file}");
    drop(published);
}

// Specification 11, 6.8.0b: a client that takes its endpoint from the endpoint file pins the sum the
// file names, and where the endpoint is the unspecified address it connects to the loopback address
// of the same family: `127.0.0.1` for `0.0.0.0`, `[::1]` for `[::]`; any other address is kept.
// Catches a client that connects to `0.0.0.0`, which fails on some systems, one that takes the IPv4
// loopback for `[::]`, a runtime that listens on IPv6 only, and a client that drops the sum.
#[test]
fn a_project_client_pins_the_published_sum_and_reaches_the_loopback_address() {
    for (published, reached) in [
        ("0.0.0.0:4850", "tls://127.0.0.1:4850"),
        ("[::]:4850", "tls://[::1]:4850"),
        ("192.168.7.2:4850", "tls://192.168.7.2:4850"),
        ("127.0.0.1:4850", "tls://127.0.0.1:4850"),
    ] {
        let project = Scratch::new("tls-target");
        let _published =
            PublishedEndpoint::publish_certified(project.path(), &tls(published), None, Some(SUM))
                .expect("publish the endpoint file");

        let target = resolve_with(
            Some(project.path()),
            None,
            Some("a-token"),
            |_| Ok(tcp("127.0.0.1:9")),
            None,
        )
        .expect("the project's endpoint resolves");

        assert_eq!(target.source, EndpointSource::EndpointFile, "{published}");
        assert_eq!(target.endpoint_text, reached, "{published}");
        assert_eq!(target.cert_sha256.as_deref(), Some(SUM), "{published}");
        assert_eq!(target.auth_token.as_deref(), Some("a-token"), "{published}");
    }
}

// Specification 11, 6.8.0b: the sum is 64 hexadecimal digits. A file that names anything else is not
// trusted as a pin: it is an invalid endpoint file, which the target names. Catches a client that
// pins a text that no certificate has, and so refuses every connection without saying why.
#[test]
fn a_published_sum_that_is_not_64_hexadecimal_digits_is_an_invalid_endpoint_file() {
    let malformed = [
        "abc".to_string(),
        String::new(),
        SUM[1..].to_string(),
        format!("{SUM}0"),
        SUM.replace('0', "g"),
    ];
    for text in &malformed {
        let project = Scratch::new("tls-bad-sum");
        let _published = PublishedEndpoint::publish_certified(
            project.path(),
            &tls("0.0.0.0:4850"),
            None,
            Some(text.as_str()),
        )
        .expect("publish the endpoint file");

        let error = resolve_with(
            Some(project.path()),
            None,
            Some("a-token"),
            |_| Ok(tcp("127.0.0.1:9")),
            None,
        )
        .expect_err("a sum of another shape is refused");

        match error {
            ControlTargetError::EndpointFileInvalid(message) => {
                assert!(
                    message.contains("is not 64 hexadecimal digits"),
                    "{text:?}: {message}"
                );
            }
            other => panic!("{text:?}: expected an invalid endpoint file, got {other:?}"),
        }
    }
}
