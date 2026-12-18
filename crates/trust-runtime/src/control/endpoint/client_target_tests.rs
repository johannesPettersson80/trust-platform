//! The runtime that a tool connects to, for every endpoint kind that the one control client
//! reaches (specification 11, 6.8.0a, 6.8.0b "One control client" and 6.8.1).

use serde_json::json;
use trust_runtime_client::ControlEndpoint as ClientEndpoint;
use trust_test_support::tls_control::{other_sum, runtime_sum, TlsControlRuntime};

use super::file::PublishedEndpoint;
use super::test_support::Scratch;
use super::{resolve_client_target, ControlEndpoint, EndpointSource};

/// A certificate sum: 64 lowercase hexadecimal digits.
const SUM: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

#[test]
fn an_endpoint_on_another_computer_is_reached_as_it_is_named() {
    // Specification 11, 6.8.0b "One control client": no tool refuses an endpoint kind that the
    // client reaches. A `tls://` endpoint by host name, as an install over SSH records it, a
    // `tcp://` endpoint on another computer and a chip's serial port are reached as they are named,
    // with the token that the tool was given; the sum that the tool was given pins a `tls://`
    // runtime only. Wrong behaviour: a host name refused because the runtime's own endpoints take a
    // numeric address, or a sum passed on to an endpoint without TLS.
    let named = vec![
        (
            "tls://plc.example:9901",
            ClientEndpoint::Tls("plc.example:9901".into()),
            Some(SUM),
        ),
        (
            "tls://192.168.7.2:9901",
            ClientEndpoint::Tls("192.168.7.2:9901".into()),
            Some(SUM),
        ),
        (
            "tcp://192.168.4.23:9901",
            ClientEndpoint::Tcp("192.168.4.23:9901".into()),
            None,
        ),
        (
            "tcp://bench-c6.local:9901",
            ClientEndpoint::Tcp("bench-c6.local:9901".into()),
            None,
        ),
    ];
    // A text IPv6 address that is not the unspecified one stays as it is written, so that the sum
    // that known runtimes record for that text is found.
    let named = [
        named,
        vec![(
            "tls://[0:0:0:0:0:0:0:1]:9901",
            ClientEndpoint::Tls("[0:0:0:0:0:0:0:1]:9901".into()),
            Some(SUM),
        )],
        #[cfg(unix)]
        vec![(
            "serial:///dev/ttyACM0",
            ClientEndpoint::Serial("/dev/ttyACM0".into()),
            None,
        )],
    ]
    .concat();
    for (text, endpoint, pinned) in named {
        let target = resolve_client_target(None, Some(text), Some("given"), Some(SUM))
            .unwrap_or_else(|error| panic!("{text}: {error:#}"));
        assert_eq!(target.endpoint, endpoint, "{text}");
        assert_eq!(target.endpoint_text(), text, "{text}");
        assert_eq!(target.auth_token.as_deref(), Some("given"), "{text}");
        assert_eq!(target.cert_sha256.as_deref(), pinned, "{text}");
        assert!(
            target.local.is_none(),
            "{text} is not the project's runtime"
        );
    }
}

#[test]
fn a_loopback_endpoint_is_the_project_runtime_on_this_computer() {
    // Specification 11, 6.8.0a: an explicit loopback endpoint is a runtime's socket on this
    // computer, found by the project's resolver, which words a connection that nothing answers.
    // Wrong behaviour: a local socket treated as a computer elsewhere, so that a runtime that is not
    // running reads as a plain connection failure.
    let target = resolve_client_target(None, Some("tcp://127.0.0.1:9"), Some("given"), Some(SUM))
        .expect("a loopback endpoint");
    assert_eq!(target.endpoint, ClientEndpoint::Tcp("127.0.0.1:9".into()));
    assert_eq!(target.cert_sha256, None, "a sum pins no `tcp://` runtime");
    let local = target.local.expect("the project's resolver found it");
    assert_eq!(local.source, EndpointSource::Explicit);
}

#[test]
fn an_endpoint_that_does_not_read_is_refused_with_its_forms() {
    // Specification 11, 6.8.1: a `tcp://` endpoint names an address, and a `tls://` endpoint a host
    // and a port. Wrong behaviour: an empty address taken, or a refusal that does not show the
    // accepted forms.
    let error = resolve_client_target(None, Some("tls://"), None, None).expect_err("no host");
    assert_eq!(
        error.to_string(),
        "'tls://' is not a tls endpoint (tls://host:port, or tls://[::1]:port)"
    );
    resolve_client_target(None, Some("tcp://"), None, None).expect_err("no address");
}

#[test]
fn a_project_tls_runtime_is_trusted_by_its_endpoint_file_sum_unless_the_tool_gives_one() {
    // Specification 11, 6.8.0b: the client trusts the sum that it was given, else, for an endpoint
    // taken from a runtime's endpoint file, that file's sum. Wrong behaviour: the file's sum
    // dropped, so that a runtime on this computer is checked against roots that never signed its
    // certificate, or the file's sum preferred to the one that the person gave.
    let project = Scratch::new("client-target-tls");
    let address = "127.0.0.1:4850".parse().expect("an address");
    let _published = PublishedEndpoint::publish_certified(
        project.path(),
        &ControlEndpoint::Tls(address),
        None,
        Some(SUM),
    )
    .expect("publish the endpoint file");

    let target = resolve_client_target(Some(project.path()), None, Some("t"), None)
        .expect("the project's endpoint");
    assert_eq!(
        target.endpoint,
        ClientEndpoint::Tls("127.0.0.1:4850".into())
    );
    assert_eq!(target.cert_sha256.as_deref(), Some(SUM));

    let given = "ab".repeat(32);
    let target = resolve_client_target(Some(project.path()), None, Some("t"), Some(&given))
        .expect("the project's endpoint");
    assert_eq!(target.cert_sha256.as_deref(), Some(given.as_str()));
}

#[test]
fn a_tool_reaches_a_tls_runtime_by_its_endpoint_file_and_refuses_another_certificate() {
    // Specification 11, 6.8.0b "One control client": a tool reaches the project's runtime at a
    // `tls://` endpoint through the one client, trusting the sum that the endpoint file names, and
    // refuses a runtime that presents another certificate before a request is written. Wrong
    // behaviour: a tool that refuses the `tls://` endpoint, as the debug adapter and the console
    // did, or that trusts any certificate.
    for (sum, reached) in [(runtime_sum(), true), (other_sum(), false)] {
        let runtime = TlsControlRuntime::serve(1, |_| json!({"state": "running"}));
        let address = runtime
            .endpoint
            .trim_start_matches("tls://")
            .parse()
            .expect("the runtime's address");
        let project = Scratch::new("client-target-reach");
        let _published = PublishedEndpoint::publish_certified(
            project.path(),
            &ControlEndpoint::Tls(address),
            Some("file-token"),
            Some(&sum),
        )
        .expect("publish the endpoint file");
        let target = resolve_client_target(Some(project.path()), None, None, None)
            .expect("the project's endpoint");
        let outcome = target
            .open()
            .and_then(|mut client| Ok(client.send(&json!({"type": "status"}))?));
        match (reached, outcome) {
            (true, Ok(response)) => assert_eq!(response["result"]["state"], "running"),
            (false, Err(error)) => assert_eq!(
                error.to_string(),
                format!(
                    "connect control endpoint {}: the runtime's certificate is {}, not the \
                     expected {sum}; check the computer before you trust it",
                    runtime.endpoint,
                    runtime_sum()
                )
            ),
            (reached, outcome) => panic!("reached {reached}: {outcome:?}"),
        }
        let requests = runtime.requests();
        if reached {
            assert_eq!(requests.len(), 1, "{requests:?}");
            assert_eq!(requests[0]["auth"], "file-token");
        } else {
            assert!(requests.is_empty(), "no request reaches it: {requests:?}");
        }
    }
}

#[test]
fn a_tls_endpoint_on_every_interface_is_passed_on_as_it_was_given() {
    // Specification 11, 6.8.0b and 6.8.1: a runtime whose `tls://` endpoint is the unspecified
    // address listens on every interface; the console that a runtime starts for its own endpoint
    // is given it so. The client reaches it at the loopback address of its family and names it as
    // it was given, so the resolver passes it on unchanged, with its sum. Wrong behaviour: the
    // endpoint rewritten here, so that an error names an endpoint that the tool was not given.
    for (text, reached) in [
        ("tls://0.0.0.0:9901", "0.0.0.0:9901"),
        ("tls://[::]:9901", "[::]:9901"),
    ] {
        let target = resolve_client_target(None, Some(text), Some("t"), Some(SUM))
            .unwrap_or_else(|error| panic!("{text}: {error:#}"));
        assert_eq!(
            target.endpoint,
            ClientEndpoint::Tls(reached.into()),
            "{text}"
        );
        assert_eq!(target.cert_sha256.as_deref(), Some(SUM), "{text}");
    }
}
