//! The connection that every tool opens to a runtime (specification 11, 6.8.0b "One control
//! client", and 6.8.1): its waits, its checks of a response and its failed connections.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::time::Duration;

use serde_json::{json, Value};

use trust_test_support::tls_control::{runtime_sum, TlsControlRuntime};

use crate::{ControlClient, ControlEndpoint, ControlError};

fn endpoint(text: &str) -> ControlEndpoint {
    ControlEndpoint::parse(text).expect("a control endpoint")
}

/// A runtime's socket on this computer that reads `requests` requests and answers each with
/// `answer(request)`, `delay` after it read it; gives its endpoint.
fn answering(
    requests: usize,
    delay: Duration,
    answer: impl Fn(&Value) -> Value + Send + 'static,
) -> (ControlEndpoint, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind a local port");
    let endpoint = ControlEndpoint::Tcp(listener.local_addr().expect("local address").to_string());
    let server = std::thread::spawn(move || {
        let (stream, _) = listener.accept().expect("accept the requests");
        let mut writer = stream.try_clone().expect("clone the connection");
        let mut reader = BufReader::new(stream);
        for _ in 0..requests {
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                return;
            }
            let request: Value = serde_json::from_str(&line).expect("a JSON request line");
            std::thread::sleep(delay);
            // A client that gave up has closed the connection, so this write may fail.
            let _ = writeln!(writer, "{}", answer(&request));
        }
    });
    (endpoint, server)
}

fn ok_with_id(request: &Value) -> Value {
    json!({"id": request["id"], "ok": true, "result": {}})
}

#[test]
fn a_runtime_socket_on_this_computer_waits_750_ms_and_every_other_endpoint_5_s() {
    // Specification 11, 6.8.1: a TCP connection attempt to a runtime's socket on this computer
    // waits 500 milliseconds and each read and write 750; a chip's serial port, a `tcp://`
    // endpoint on another computer and a `tls://` endpoint wait 5 seconds. Wrong behaviour: a
    // runtime on another computer given up on after 750 milliseconds, or a local socket that
    // nothing answers held for 5 seconds.
    let local = (Duration::from_millis(500), Duration::from_millis(750));
    let remote = (Duration::from_secs(5), Duration::from_secs(5));
    for (text, waits) in [
        ("tcp://127.0.0.1:9901", local),
        ("tcp://[::1]:9901", local),
        ("tcp://192.168.4.23:9901", remote),
        ("tcp://bench-c6.local:9901", remote),
        ("tls://127.0.0.1:9901", remote),
        ("tls://plc.example:9901", remote),
    ] {
        assert_eq!(endpoint(text).waits(), waits, "{text}");
    }
    #[cfg(unix)]
    {
        assert_eq!(endpoint("unix:///run/trust/control.sock").waits(), local);
        assert_eq!(endpoint("serial:///dev/ttyACM0").waits(), remote);
    }
}

#[test]
fn a_connection_that_nothing_accepts_names_the_endpoint_and_keeps_the_error_kind() {
    // Specification 11, 6.8.0a: a client tells a runtime that is not running, where nothing
    // accepts the connection, from another failure by the operating system's error: the connection
    // is refused, or, as Windows retries a refused loopback connection, its connect wait ends.
    // Wrong behaviour: the failure without its endpoint, or a refused connection that reads as a
    // broken one.
    let closed = trust_test_support::refused_loopback_port();
    let address = format!("127.0.0.1:{}", closed.port());
    let Err(failed) = ControlClient::open(&endpoint(&format!("tcp://{address}")), None, None)
    else {
        panic!("nothing listens at {address}");
    };
    assert_eq!(failed.endpoint, format!("tcp://{address}"));
    assert!(
        matches!(
            failed.error.io_kind(),
            Some(std::io::ErrorKind::ConnectionRefused | std::io::ErrorKind::TimedOut)
        ),
        "{failed}"
    );
    assert!(
        failed
            .to_string()
            .starts_with(&format!("connect control endpoint tcp://{address}: ")),
        "{failed}"
    );
}

#[test]
fn a_sum_on_an_endpoint_without_tls_is_refused_before_a_connection() {
    // Specification 11, 6.8.0b: a certificate sum pins the certificate of a `tls://` endpoint.
    // Given for a `tcp://` endpoint, it pins nothing, and a connection without TLS that looked
    // pinned would deceive the tool. Wrong behaviour: the sum ignored and the plain connection
    // made.
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind a local port");
    listener
        .set_nonblocking(true)
        .expect("a listener that does not wait");
    let endpoint = ControlEndpoint::Tcp(listener.local_addr().expect("local address").to_string());
    let Err(failed) = ControlClient::open(&endpoint, None, Some(&"ab".repeat(32))) else {
        panic!("a sum on {endpoint} pins nothing");
    };
    assert_eq!(
        failed.to_string(),
        format!(
            "connect control endpoint {endpoint}: a certificate sum pins the certificate of a \
             tls:// endpoint, and {endpoint} has none"
        )
    );
    let accepted = listener.accept();
    assert!(
        matches!(&accepted, Err(error) if error.kind() == std::io::ErrorKind::WouldBlock),
        "the client connected: {accepted:?}"
    );
}

#[test]
fn the_reply_to_a_reload_is_awaited_longer_than_the_reply_to_another_request() {
    // Specification 11, 6.8.1: a client waits 750 milliseconds for a reply from a runtime's socket
    // on this computer, and 190 seconds for the reply to `bytecode.reload`, which the runtime gives
    // within 65 seconds and, on a computer with a program store, after the install of the change
    // (6.7.1). A runtime that answers two seconds after the request is too late for `status` and in
    // time for a reload. Wrong behaviour: a reload that the runtime may still apply reported as
    // failed after 750 milliseconds, or every request waiting as long as a reload.
    // The wait is the specification's: 70 seconds for the change and 120 for its install.
    assert_eq!(crate::RELOAD_REPLY_WAIT, Duration::from_secs(70 + 120));
    let delay = Duration::from_secs(2);
    let (endpoint, server) = answering(1, delay, ok_with_id);
    let mut client = ControlClient::open(&endpoint, None, None).expect("connect");
    let error = client
        .send(&json!({"type": "status"}))
        .expect_err("a reply two seconds late is too late for status");
    drop(client);
    server.join().expect("the runtime");
    assert_eq!(error.io_kind(), Some(std::io::ErrorKind::TimedOut));

    let (endpoint, server) = answering(1, delay, ok_with_id);
    let mut client = ControlClient::open(&endpoint, None, None).expect("connect");
    let response = client
        .send(&json!({"type": "bytecode.reload", "params": {"bytes": ""}}))
        .unwrap_or_else(|error| panic!("a reload answered after two seconds: {error}"));
    drop(client);
    server.join().expect("the runtime");
    assert_eq!(response, json!({"id": 1, "ok": true, "result": {}}));
}

#[test]
fn on_a_kept_connection_only_the_reload_waits_a_reloads_time() {
    // Specification 11, 6.8.1: the reply to `bytecode.reload` is awaited 190 seconds and every
    // other reply the connection's own wait, on a connection that a tool keeps for several
    // requests, as the `trust-runtime ui` console and the debug adapter keep theirs. A runtime
    // answers each request two seconds after it read it: the reload's reply is taken, and the
    // `status` after it on the same connection is given up on. Wrong behaviour: a connection left
    // with the reload's wait for every later request, which then waits 190 seconds for a runtime
    // that stopped answering.
    let (endpoint, server) = answering(2, Duration::from_secs(2), ok_with_id);
    let mut client = ControlClient::open(&endpoint, None, None).expect("connect");
    let reload = client
        .send(&json!({"type": "bytecode.reload", "params": {"bytes": ""}}))
        .unwrap_or_else(|error| panic!("a reload answered after two seconds: {error}"));
    assert_eq!(reload["id"], json!(1));
    client
        .send(&json!({"type": "status"}))
        .expect_err("a status answered after two seconds is too late");
    drop(client);
    server.join().expect("the runtime");
}

#[test]
fn a_reply_that_runs_out_names_the_endpoint_and_the_wait() {
    // Specification 11, 6.8.1: a read whose bound runs out fails as `no response from <endpoint>
    // within <n> ms`, with the endpoint as it was given, on every system. A runtime reads the
    // request and answers after the wait. Wrong behaviour: the error without the endpoint, as
    // `trust-runtime ctl` printed it (`no response within 750 ms`, checklist G413), or in the
    // operating system's words.
    let (endpoint, server) = answering(1, Duration::from_secs(2), ok_with_id);
    let mut client = ControlClient::open(&endpoint, None, None).expect("connect");
    let error = client
        .send(&json!({"type": "status"}))
        .expect_err("a runtime that answers late gives no result");
    drop(client);
    server.join().expect("the runtime");
    assert_eq!(
        error.to_string(),
        format!("no response from {endpoint} within 750 ms")
    );
}

#[test]
fn a_response_without_the_requests_id_is_a_protocol_failure() {
    // Specification 11, 6.8.1: the response contains the same non-negative integer `id` as its
    // request; a missing, noninteger or mismatched id is a protocol failure. Wrong behaviour: an
    // answer without an id, or with the id as text, taken as this request's, as the client's own
    // exchange takes an answer without one.
    for (answer, refused) in [
        (
            json!({"ok": true, "result": {}}),
            ControlError::transport(
                "control response id is missing or does not match request id 1",
            ),
        ),
        (
            json!({"id": "1", "ok": true, "result": {}}),
            ControlError::Malformed(r#"the answer to status carries id "1" instead of 1"#.into()),
        ),
    ] {
        let (endpoint, server) = answering(1, Duration::ZERO, move |_| answer.clone());
        let mut client = ControlClient::open(&endpoint, None, None).expect("connect");
        let Err(error) = client.send(&json!({"type": "status"})) else {
            panic!("an answer without the request's id is refused");
        };
        drop(client);
        server.join().expect("the runtime");
        assert_eq!(error, refused);
    }
}

#[test]
fn a_request_carries_the_token_the_connection_was_opened_with() {
    // Specification 11, 6.8.1: each request carries the resolved token in `auth`; the client sends
    // the token that it was opened with and numbers the requests itself. Wrong behaviour: a token
    // or an id that the request object carried sent in their place.
    let (seen, read) = std::sync::mpsc::channel();
    let (endpoint, server) = answering(1, Duration::ZERO, move |request| {
        let _ = seen.send(request.clone());
        ok_with_id(request)
    });
    let mut client = ControlClient::open(&endpoint, Some("opened"), None).expect("connect");
    client
        .send(&json!({"id": 7, "type": "status", "auth": "carried"}))
        .expect("the status");
    drop(client);
    server.join().expect("the runtime");
    let request = read.recv().expect("the request");
    assert_eq!(request["auth"], json!("opened"));
    assert_eq!(request["id"], json!(1));
    assert_eq!(request["type"], json!("status"));
}

#[test]
fn a_reload_that_a_busy_device_takes_on_a_new_connection_keeps_the_reloads_wait() {
    // Specification 11, 6.8.1, and specification 34 PORT-06: a device that another client still
    // holds answers a connection's first request `server_busy` and closes it, and the client sends
    // the request again on a new connection. That connection waits for the reply as long as the
    // request's own wait, 190 seconds for `bytecode.reload`, not the half second that opening a
    // connection to a local socket waits. The device answers the reload two seconds after it read
    // it. Wrong behaviour: the new connection left with the connect wait, so that the reload is
    // reported as failed while the device applies it.
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind a local port");
    let endpoint = ControlEndpoint::Tcp(listener.local_addr().expect("local address").to_string());
    let server = std::thread::spawn(move || {
        let mut requests = Vec::new();
        for answer_after in [None, Some(Duration::from_secs(2))] {
            let (stream, _) = listener.accept().expect("accept the client");
            let mut writer = stream.try_clone().expect("clone the connection");
            let mut line = String::new();
            BufReader::new(stream)
                .read_line(&mut line)
                .expect("read the request");
            let request: Value = serde_json::from_str(&line).expect("a JSON request line");
            let answer = match answer_after {
                None => json!({"id": request["id"], "ok": false, "error": "busy",
                    "error_code": "server_busy"}),
                Some(delay) => {
                    std::thread::sleep(delay);
                    ok_with_id(&request)
                }
            };
            requests.push(request);
            // A client that gave up has closed the connection, so this write may fail.
            let _ = writeln!(writer, "{answer}");
        }
        requests
    });
    let mut client = ControlClient::open(&endpoint, None, None).expect("connect");
    let reload = client.send(&json!({"type": "bytecode.reload", "params": {"bytes": ""}}));
    drop(client);
    let requests = server.join().expect("the device");
    let reload = reload.unwrap_or_else(|error| panic!("the reload on the new connection: {error}"));
    assert_eq!(reload, json!({"id": 1, "ok": true, "result": {}}));
    assert_eq!(requests.len(), 2, "{requests:?}");
    assert_eq!(requests[0], requests[1], "the same request again");
}

#[test]
fn another_programs_install_is_awaited_as_long_as_a_reload() {
    // Specification 34, PORT-05, "The client: a link that another program holds": the holder awaits
    // the replies to `bytecode.reload`, `program.install` and `firmware.install` of another program
    // for 190 seconds. Here each comes a second after its request, later than the 750 milliseconds of
    // the other replies. Wrong behaviour: an install given up while the chip writes it, and the
    // holder's connection closed.
    let (endpoint, server) = answering(3, Duration::from_secs(1), ok_with_id);
    let mut holder = ControlClient::open_to_lend(&endpoint, None, None).expect("connect");
    for (id, kind) in [
        (5, "program.install"),
        (6, "firmware.install"),
        (7, "bytecode.reload"),
    ] {
        assert_eq!(
            holder.relay(&json!({"id": id, "type": kind})),
            Ok(json!({"id": id, "ok": true, "result": {}})),
            "{kind}"
        );
    }
    drop(holder);
    server.join().expect("the runtime");
}

#[test]
fn a_reload_over_tls_is_awaited_longer_than_the_remote_wait() {
    // Specification 11, 6.8.1: a `tls://` endpoint waits five seconds for a reply, and the reply to
    // `bytecode.reload` 190 seconds, 70 for the change and 120 for its install (6.7.1). A runtime
    // that answers a reload six seconds after the request is in time. Wrong behaviour: a reload over
    // TLS given the five seconds of the endpoint's other replies, so that a reload that the runtime
    // still applies is reported as failed.
    let runtime = TlsControlRuntime::serve(1, |request| {
        if request["type"] == "bytecode.reload" {
            std::thread::sleep(Duration::from_secs(6));
        }
        json!({"status": "reloaded"})
    });
    let endpoint = ControlEndpoint::parse(&runtime.endpoint).expect("a tls endpoint");
    let mut client = ControlClient::open(&endpoint, None, Some(&runtime_sum())).expect("connect");
    let reload = client.send(&json!({"type": "bytecode.reload", "params": {"bytes": ""}}));
    drop(client);
    let requests = runtime.requests();
    let reload =
        reload.unwrap_or_else(|error| panic!("a reload answered after six seconds: {error}"));
    assert_eq!(reload["result"]["status"], "reloaded");
    assert_eq!(requests.len(), 1, "{requests:?}");
}

#[test]
fn a_tls_handshake_that_runs_out_of_time_is_not_a_connection_that_nothing_accepted() {
    // Specification 11, 6.8.0a and 6.8.3: only a connection that nothing accepts, refused, missing
    // or timed out, tells a runtime that is not running. A runtime that accepted the connection and
    // does not finish the TLS handshake listens: its wait that ran out is a read that waited out
    // (`WouldBlock`), which a stop asks again after. Wrong behaviour: the handshake's wait read as a
    // connection that nothing accepted (`TimedOut`), so that the fleet takes a runtime that is still
    // running for a stopped one, or read as no transport failure, so that a stop gives up.
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind a local port");
    let address = listener.local_addr().expect("local address");
    let endpoint = ControlEndpoint::Tls(address.to_string());
    let Err(error) = ControlClient::connect(&endpoint, None, Duration::from_millis(300)) else {
        panic!("a runtime that does not answer the handshake is not reached");
    };
    assert_eq!(
        error,
        ControlError::Transport {
            message: format!("no response from tls://{address} within 300 ms"),
            kind: Some(std::io::ErrorKind::WouldBlock),
        }
    );
}

#[test]
fn a_network_endpoint_names_a_host_and_a_port() {
    // Specification 11, 6.8.1: a `tcp://` or `tls://` endpoint names a host and a port, an IPv6
    // host in brackets or, as a host name never holds a colon, without them. Wrong behaviour: an
    // endpoint without a port or without a host taken as one that a tool can reach, so that a
    // deployment goes to this computer instead.
    for (endpoint, expected) in [
        (
            ControlEndpoint::Tcp("192.168.1.20:9000".into()),
            Some(("192.168.1.20", 9000)),
        ),
        (
            ControlEndpoint::Tls("plc.example:9901".into()),
            Some(("plc.example", 9901)),
        ),
        (
            ControlEndpoint::Tls("[::1]:9901".into()),
            Some(("::1", 9901)),
        ),
        (
            ControlEndpoint::Tls("::ffff:192.0.2.1:9901".into()),
            Some(("::ffff:192.0.2.1", 9901)),
        ),
        (ControlEndpoint::Tls("plc.example".into()), None),
        (ControlEndpoint::Tls("plc.example:".into()), None),
        (ControlEndpoint::Tls("plc.example:99999".into()), None),
        (ControlEndpoint::Tls("[::1]".into()), None),
        (ControlEndpoint::Tls("[]:9901".into()), None),
        (ControlEndpoint::Tcp(":9901".into()), None),
        (ControlEndpoint::Serial("/dev/ttyACM0".into()), None),
    ] {
        assert_eq!(endpoint.host_and_port(), expected, "{endpoint}");
    }
}

#[test]
fn a_tls_endpoint_on_every_interface_is_reached_at_loopback() {
    // Specification 11, 6.8.0b: a `tls://` endpoint on the unspecified address is a runtime's own
    // endpoint that listens on every interface, reached from its computer at the loopback address
    // of its family; any other endpoint as it is written. Wrong behaviour: a connection to
    // `0.0.0.0`, which Windows refuses, or the known runtime's sum looked up for the unspecified
    // address instead of the loopback endpoint that it was recorded for.
    for (given, reached) in [
        ("0.0.0.0:9901", "127.0.0.1:9901"),
        ("[::]:9901", "[::1]:9901"),
        ("[0:0:0:0:0:0:0:1]:9901", "[0:0:0:0:0:0:0:1]:9901"),
        ("plc.example:9901", "plc.example:9901"),
    ] {
        assert_eq!(
            ControlEndpoint::Tls(given.into()).reached_from_this_computer(),
            ControlEndpoint::Tls(reached.into()),
            "{given}"
        );
    }
    assert_eq!(
        ControlEndpoint::Tcp("0.0.0.0:9901".into()).reached_from_this_computer(),
        ControlEndpoint::Tcp("0.0.0.0:9901".into()),
        "only a tls:// runtime listens on every interface"
    );
}

#[test]
fn a_wait_that_runs_out_names_the_endpoint_as_it_was_given() {
    // Specification 11, 6.8.1: a reply that does not come within the wait is reported as "no
    // response from <endpoint> within <n> ms", the endpoint as the tool was given it, also when
    // the client reached a runtime on every interface at loopback (6.8.0b). Wrong behaviour: the
    // loopback endpoint named, which the person never gave.
    let runtime = TlsControlRuntime::serve(1, |_| {
        std::thread::sleep(Duration::from_secs(2));
        json!({})
    });
    let port = runtime
        .endpoint
        .rsplit_once(':')
        .map(|(_, port)| port.to_string())
        .expect("the runtime's port");
    let given = ControlEndpoint::Tls(format!("0.0.0.0:{port}"));
    let mut client =
        ControlClient::connect_pinned(&given, None, Duration::from_millis(500), &runtime_sum())
            .expect("the runtime is reached at loopback");
    let Err(error) = client.request("status", None) else {
        panic!("the runtime answered within the wait");
    };
    drop(client);
    let _ = runtime.requests();
    assert_eq!(
        error.to_string(),
        format!("no response from tls://0.0.0.0:{port} within 500 ms")
    );
}

#[test]
fn a_handshake_that_runs_out_names_the_endpoint_as_it_was_given() {
    // Specification 11, 6.8.1 and 6.8.0b: a runtime on every interface that accepts the
    // connection and never answers its TLS handshake is reported as "no response from
    // tls://0.0.0.0:<port> within <n> ms", the endpoint as the tool gave it, although the client
    // reached it at loopback. Wrong behaviour: `tls://127.0.0.1:<port>` named.
    let silent = TcpListener::bind("127.0.0.1:0").expect("bind a local port");
    let port = silent.local_addr().expect("its address").port();
    let given = ControlEndpoint::Tls(format!("0.0.0.0:{port}"));
    let Err(error) =
        ControlClient::connect_pinned(&given, None, Duration::from_millis(300), &runtime_sum())
    else {
        panic!("a handshake that nothing answers completed");
    };
    assert_eq!(
        error.to_string(),
        format!("no response from tls://0.0.0.0:{port} within 300 ms")
    );
}
