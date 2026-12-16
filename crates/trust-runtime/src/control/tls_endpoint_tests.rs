//! The grammar of the `tls://` control endpoint (specification 11, 6.8.0b), and what stays with
//! `tcp://`: its loopback rule (6.9.5).

use std::net::{IpAddr, Ipv6Addr, SocketAddr};

use super::ControlEndpoint;
use crate::error::RuntimeError;

/// The address of the `tls://` endpoint `text` names, or the way the text was parsed otherwise.
fn tls_address(text: &str) -> SocketAddr {
    match ControlEndpoint::parse(text) {
        Ok(ControlEndpoint::Tls(address)) => address,
        other => panic!("{text} was read as {other:?}, not as a tls endpoint"),
    }
}

/// The message of the error that `text` is refused with.
fn refusal(text: &str) -> String {
    match ControlEndpoint::parse(text) {
        Err(RuntimeError::ControlError(message)) => message.to_string(),
        other => panic!("{text} was read as {other:?}, not refused"),
    }
}

// Specification 11, 6.8.0b, "Grammar": any address is admitted, a loopback one, one of the
// computer's own, and the unspecified `0.0.0.0` and `[::]`, which listen on every interface. Catches
// a `tls://` endpoint that is held to the loopback rule of `tcp://`, which refuses all but the first.
#[test]
fn tls_endpoint_admits_every_address() {
    assert_eq!(
        tls_address("tls://0.0.0.0:4850"),
        SocketAddr::from(([0, 0, 0, 0], 4850))
    );
    assert_eq!(
        tls_address("tls://192.168.7.2:4850"),
        SocketAddr::from(([192, 168, 7, 2], 4850))
    );
    assert_eq!(
        tls_address("tls://[::]:4850"),
        SocketAddr::new(IpAddr::V6(Ipv6Addr::UNSPECIFIED), 4850)
    );
    assert_eq!(
        tls_address("tls://127.0.0.1:0"),
        SocketAddr::from(([127, 0, 0, 1], 0))
    );
    assert_eq!(
        tls_address("tls://[::1]:4850"),
        SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), 4850)
    );
}

// Specification 11, 6.8.0b, "Grammar": the rules of `tcp://` apply except for the address: a numeric
// address, a required port, no other text, the scheme in lowercase and no whitespace. Catches a
// `tls://` endpoint that takes a host name, a missing port, trailing text, an upper-case scheme or
// leading whitespace, which `tcp://` refuses.
#[test]
fn tls_endpoint_grammar_refuses_what_tcp_refuses() {
    for text in [
        "tls://host:1",
        "tls://1.2.3.4",
        "tls://1.2.3.4:1x",
        "tls://1.2.3.4:1 ",
    ] {
        let message = refusal(text);
        assert!(
            message.starts_with("invalid tls endpoint: "),
            "{text}: {message}"
        );
    }
    for text in ["TLS://1.2.3.4:1", " tls://1.2.3.4:1", "Tls://1.2.3.4:1"] {
        assert_eq!(
            refusal(text),
            format!("unsupported endpoint '{text}'"),
            "{text}"
        );
    }
    // The same texts are refused for `tcp://`, with a loopback address so that only the grammar
    // can be the reason.
    for text in [
        "tcp://localhost:1",
        "tcp://127.0.0.1",
        "tcp://127.0.0.1:1x",
        "tcp://127.0.0.1:1 ",
    ] {
        assert!(
            refusal(text).starts_with("invalid tcp endpoint: "),
            "{text}"
        );
    }
}

// Specification 11, 6.8.0b: `tcp://` stays this computer's own, and admits a loopback address only
// (6.9.5). Catches the loopback rule dropped for `tcp://` when `tls://` was added: a `tcp://`
// endpoint on another computer's address would then be served without TLS.
#[test]
fn tcp_endpoint_still_refuses_another_computer() {
    for text in [
        "tcp://192.168.7.2:4850",
        "tcp://0.0.0.0:4850",
        "tcp://[::]:4850",
    ] {
        assert_eq!(
            refusal(text),
            "tcp endpoint must be loopback (use unix:// for local sockets)",
            "{text}"
        );
    }
    assert!(matches!(
        ControlEndpoint::parse("tcp://127.0.0.1:4850"),
        Ok(ControlEndpoint::Tcp(_))
    ));
}

// Specification 11, 6.8.0b: an endpoint is shown as it was written, `tls://` and the address.
// Catches a `tls://` endpoint that is shown or published as another scheme, which a client of the
// endpoint file would then read as a `tcp://` endpoint.
#[test]
fn tls_endpoint_is_shown_as_it_was_written() {
    for text in [
        "tls://0.0.0.0:4850",
        "tls://[::]:4850",
        "tls://192.168.7.2:1",
    ] {
        let endpoint = ControlEndpoint::parse(text).expect("a tls endpoint");
        assert_eq!(endpoint.to_string(), text);
    }
}
