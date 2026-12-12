//! The causes a computer gives, each with its `ErrorID` and its text (specification 49 §3 and §7).

use std::net::TcpListener;

use smol_str::SmolStr;
use trust_runtime::value::{Duration as PlcTime, Value};

use super::{closing_server, entry, Plc};

/// The code this operating system names a refused connection with (§7 item 2).
#[cfg(target_os = "linux")]
const REFUSED: i32 = 111;
#[cfg(target_os = "macos")]
const REFUSED: i32 = 61;
#[cfg(windows)]
const REFUSED: i32 = 10061;

/// The code this operating system names a reset connection with (§7 item 2).
#[cfg(target_os = "linux")]
const RESET: i32 = 104;
#[cfg(target_os = "macos")]
const RESET: i32 = 54;
#[cfg(windows)]
const RESET: i32 = 10054;

/// A loopback listener that takes no connection by itself, and its port: a connection made to it
/// waits in its queue, where the test finds it.
fn quiet_listener() -> (TcpListener, u16) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a listener");
    listener
        .set_nonblocking(true)
        .expect("a listener that does not wait");
    let port = listener.local_addr().expect("its address").port();
    (listener, port)
}

/// Catches an address the list does not allow that the runtime connects to, or refuses with
/// another cause or text (§3, §7).
#[test]
fn an_address_not_in_the_connect_list_is_not_allowed_and_not_reached() {
    let (listener, port) = quiet_listener();
    let mut plc = Plc::new(&[]);
    plc.set("port", Value::UInt(port));
    plc.set("enable", Value::Bool(true));
    assert_eq!(
        plc.failure(),
        (
            ("NotAllowed".to_string(), 1),
            format!("not allowed: 127.0.0.1:{port} is not in [runtime.sockets] connect")
        )
    );
    assert!(
        listener.accept().is_err(),
        "no connection to a refused address"
    );
}

/// Catches a `Host` that is no host name, here with a NUL in it, which the runtime resolves,
/// connects to or fails on otherwise than as a name no entry can allow (§3 items 1 and 2): the
/// list allows the address the text starts with, and nothing reaches it.
#[test]
fn a_host_with_a_nul_in_it_is_not_allowed_and_not_reached() {
    let (listener, port) = quiet_listener();
    let mut plc = Plc::new(&[entry(port)]);
    plc.set("host", Value::String(SmolStr::new("127.0.0.1\u{0}")));
    plc.set("port", Value::UInt(port));
    plc.set("enable", Value::Bool(true));
    let ((cause, value), _) = plc.failure();
    assert_eq!((cause.as_str(), value), ("NotAllowed", 1));
    assert!(listener.accept().is_err(), "no connection for that Host");
}

/// Catches a name resolved before the lists are checked (§3 item 2): a name under `.invalid`
/// never resolves (RFC 6761), so a runtime that queried the resolver for a name no entry can allow
/// would report `CannotResolve` rather than `NotAllowed`. The list's one entry names another port.
#[test]
fn a_name_no_entry_can_allow_is_refused_before_it_is_resolved() {
    let mut plc = Plc::new(&["127.0.0.1:2001".to_string()]);
    plc.set("host", Value::String(SmolStr::new("nothing.invalid")));
    plc.set("port", Value::UInt(2000));
    plc.set("enable", Value::Bool(true));
    assert_eq!(
        plc.failure(),
        (
            ("NotAllowed".to_string(), 1),
            "not allowed: nothing.invalid:2000 is not in [runtime.sockets] connect".to_string()
        )
    );
}

/// Catches a final dot taken for another host (§3 item 1: `nothing.invalid.` names the same host
/// as `nothing.invalid`, in an entry and in a block's `Host`). A runtime that compared the names as
/// written would refuse each pair with `NotAllowed`; as the entry allows the name, the runtime asks
/// the resolver, and a name under `.invalid` never resolves (RFC 6761), so the attempt fails with
/// `CannotResolve` and §7's text, `cannot resolve <host>` with the block's `Host`.
#[test]
fn a_final_dot_names_the_same_host_in_an_entry_and_in_host() {
    for (listed, host) in [
        ("nothing.invalid", "nothing.invalid."),
        ("nothing.invalid.", "nothing.invalid"),
    ] {
        let mut plc = Plc::new(&[format!("{listed}:2000")]);
        plc.set("host", Value::String(SmolStr::new(host)));
        plc.set("port", Value::UInt(2000));
        plc.set("enable", Value::Bool(true));
        assert_eq!(
            plc.failure(),
            (
                ("CannotResolve".to_string(), 2),
                format!("cannot resolve {host}")
            ),
            "entry {listed}, Host {host}"
        );
    }
}

/// Catches a network entry that allows its own broadcast address, or a refusal worded otherwise
/// than §7 gives it (§3 item 1): `127.0.0.0/24` has 256 addresses, its last one `127.0.0.255`.
#[test]
fn a_network_entry_does_not_allow_its_broadcast_address() {
    let mut plc = Plc::new(&["127.0.0.0/24:2000".to_string()]);
    plc.set("host", Value::String(SmolStr::new("127.0.0.255")));
    plc.set("port", Value::UInt(2000));
    plc.set("enable", Value::Bool(true));
    assert_eq!(
        plc.failure(),
        (
            ("NotAllowed".to_string(), 1),
            "not allowed: 127.0.0.255 is a broadcast address; name it in [runtime.sockets] connect"
                .to_string()
        )
    );
}

/// Catches a name that does not resolve reported with another cause or text (§7): a name under
/// `.invalid` never resolves (RFC 6761).
#[test]
fn a_name_that_does_not_resolve_cannot_resolve() {
    let mut plc = Plc::new(&["nothing.invalid:2000".to_string()]);
    plc.set("host", Value::String(SmolStr::new("nothing.invalid")));
    plc.set("port", Value::UInt(2000));
    plc.set("enable", Value::Bool(true));
    assert_eq!(
        plc.failure(),
        (
            ("CannotResolve".to_string(), 2),
            "cannot resolve nothing.invalid".to_string()
        )
    );
}

/// Catches a port nothing listens on reported with another cause, or a text without the system's
/// code (§7). Windows reports the refusal only after its own retries, about 2 s (§4 item 1), so
/// the attempt has a `Timeout` well beyond them.
#[test]
fn a_port_nothing_listens_on_refuses_the_connection() {
    let refused = trust_test_support::refused_loopback_port();
    let port = refused.port();
    let mut plc = Plc::new(&[entry(port)]);
    plc.set("timeout", Value::Time(PlcTime::from_millis(10_000)));
    plc.set("port", Value::UInt(port));
    plc.set("enable", Value::Bool(true));
    assert_eq!(
        plc.failure(),
        (
            ("Refused".to_string(), 3),
            format!("connection refused by 127.0.0.1:{port} (os error {REFUSED})")
        )
    );
}

/// Catches an attempt that waits past its `Timeout`, or a missing answer reported with another
/// cause or text (§4 item 1, §7): Linux drops an attempt that finds a listener's queue full.
#[cfg(target_os = "linux")]
#[test]
fn an_attempt_without_an_answer_fails_at_its_timeout() {
    let unanswered = trust_test_support::unanswered_loopback_port();
    let port = unanswered.port();
    let mut plc = Plc::new(&[entry(port)]);
    plc.set("timeout", Value::Time(PlcTime::from_millis(300)));
    plc.set("port", Value::UInt(port));
    plc.set("enable", Value::Bool(true));
    assert_eq!(
        plc.failure(),
        (
            ("NoAnswer".to_string(), 4),
            format!("no answer from 127.0.0.1:{port} within T#300ms")
        )
    );
}

/// Catches a connection the server ends reported with another cause or text than `ClosedByPeer`
/// (§7).
#[test]
fn a_connection_the_server_ends_is_closed_by_peer() {
    let (server, close, _) = closing_server();
    let mut plc = Plc::new(&[entry(server.port)]);
    plc.set("retry", Value::Time(PlcTime::from_millis(10_000)));
    plc.connect(server.port);
    close.send(false).expect("the server waits");
    assert_eq!(
        plc.failure(),
        (
            ("ClosedByPeer".to_string(), 6),
            format!("closed by 127.0.0.1:{}", server.port)
        )
    );
}

/// Catches a connection the server resets reported with another cause, or a text without the
/// system's reason and code (§7).
#[test]
fn a_connection_the_server_resets_is_lost() {
    let (server, close, _) = closing_server();
    let mut plc = Plc::new(&[entry(server.port)]);
    plc.set("retry", Value::Time(PlcTime::from_millis(10_000)));
    plc.connect(server.port);
    close.send(true).expect("the server waits");
    let ((cause, value), text) = plc.failure();
    assert_eq!((cause.as_str(), value), ("ConnectionLost", 7));
    let start = format!("connection lost to 127.0.0.1:{}: ", server.port);
    assert!(text.starts_with(&start), "{text}");
    assert!(text.ends_with(&format!("(os error {RESET})")), "{text}");
}
