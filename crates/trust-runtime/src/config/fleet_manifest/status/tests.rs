//! The control exchange of the fleet commands: the response checks, the line limit, the line end
//! and the transport errors that a stop asks again after (specification 11, 6.8.1 and 6.8.3).

use std::io::{BufRead, BufReader, Write};

use super::*;

/// A runtime's socket that reads one request and answers it with exactly `answer`, then closes the
/// connection; gives its endpoint.
fn answering(answer: Vec<u8>) -> (String, std::thread::JoinHandle<()>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind control listener");
    let endpoint = format!("tcp://{}", listener.local_addr().expect("listener address"));
    let server = std::thread::spawn(move || {
        let (stream, _) = listener.accept().expect("accept control request");
        let mut writer = stream.try_clone().expect("clone fake stream");
        let mut request = String::new();
        BufReader::new(stream)
            .read_line(&mut request)
            .expect("read control request");
        // The client may have closed the connection already, so this write may fail.
        let _ = writer.write_all(&answer);
    });
    (endpoint, server)
}

/// The error of a status request that the runtime answers with exactly `answer`.
fn control_error_for(answer: Vec<u8>) -> anyhow::Error {
    let (endpoint, server) = answering(answer);
    let error = request_control(&endpoint, Some("token"), "status")
        .expect_err("the answer must be refused");
    server.join().expect("join fake control server");
    error
}

#[test]
fn control_request_rejects_a_mismatched_response_id() {
    let error = control_error_for(b"{\"id\":99,\"ok\":true,\"result\":{}}\n".to_vec());
    assert!(
        format!("{error:#}").contains("carries id 99 instead of 1"),
        "unexpected error: {error:#}"
    );
}

#[test]
fn control_request_rejects_malformed_or_ambiguous_response_envelopes() {
    for (answer, refusal) in [
        ("not-json", "not a control response"),
        (r#"{"id":1}"#, "control request failed"),
        (
            r#"{"id":1,"ok":"true","result":{}}"#,
            "control request failed",
        ),
    ] {
        let error = control_error_for(format!("{answer}\n").into_bytes());
        assert!(
            format!("{error:#}").contains(refusal),
            "unexpected error for {answer:?}: {error:#}"
        );
    }
}

#[test]
fn control_request_rejects_an_oversized_line_and_one_cut_before_its_line_end() {
    // Specification 11, 6.8.1: a response line is at most 1 MiB and ends with a newline. Catches the
    // fleet's own reader, which took a line that the end of the connection cut as complete.
    for (answer, refusal) in [
        (vec![b'x'; 1024 * 1024 + 1], "longer than 1048576 bytes"),
        (
            b"{\"id\":1,\"ok\":true,\"result\":{}}".to_vec(),
            "ends before its line end",
        ),
    ] {
        let error = control_error_for(answer);
        assert!(
            format!("{error:#}").contains(refusal),
            "{refusal}: {error:#}"
        );
    }
}

#[test]
fn only_transport_boundary_errors_are_inconclusive_stop_probes() {
    // Specification 11, 6.8.3: a connection reset, broken pipe, aborted connection, empty EOF or a
    // read or write that waited out is inconclusive during a stop confirmation; the same kind of
    // I/O error outside the control exchange is not, nor is any other transport failure.
    for kind in [
        std::io::ErrorKind::ConnectionReset,
        std::io::ErrorKind::ConnectionAborted,
        std::io::ErrorKind::BrokenPipe,
        std::io::ErrorKind::UnexpectedEof,
        std::io::ErrorKind::TimedOut,
        std::io::ErrorKind::WouldBlock,
    ] {
        let transport = anyhow::Error::from(ControlError::io(&std::io::Error::from(kind)));
        assert!(interrupted_stop_probe(
            &transport.context("control exchange")
        ));
        let configuration = anyhow::Error::from(std::io::Error::from(kind));
        assert!(!interrupted_stop_probe(&configuration));
    }
    let other = anyhow::Error::from(ControlError::io(&std::io::Error::from(
        std::io::ErrorKind::InvalidData,
    )));
    assert!(!interrupted_stop_probe(&other));
}

#[test]
fn a_status_read_that_the_runtime_broke_off_is_an_inconclusive_probe() {
    // Specification 11, 6.8.3: a runtime that took the status request and closed the connection
    // without an answer, as one that stops does, leaves the stop to ask again. Catches the kind of
    // the end of the connection lost on the way through the shared client.
    let error = control_error_for(Vec::new());
    assert!(interrupted_stop_probe(&error), "{error:#}");
}

#[cfg(unix)]
#[test]
fn a_relative_unix_path_is_read_as_the_manifest_reads_it() {
    // Specification 11, 6.8.0a: the fleet reaches a managed runtime at the endpoint its manifest
    // names, which the manifest's validation reads with the runtime's own parser, a relative
    // `unix://` path included. Nothing listens at this one, so the runtime is not reachable. Wrong
    // behaviour: the endpoint refused as unreadable, as a parser that takes only absolute paths
    // refuses it, so that a fleet that worked stops working.
    let error = request_control("unix://run/no-such-control.sock", None, "status")
        .expect_err("nothing listens there");
    assert!(
        format!("{error:#}").starts_with("failed to connect to unix://run/no-such-control.sock: "),
        "{error:#}"
    );
}

#[test]
fn a_runtime_that_answers_with_another_certificate_is_not_taken_for_a_stopped_one() {
    // Specification 11, 6.8.0a and 6.8.3: only a connection that nothing accepts means that a
    // managed runtime is not running. A runtime at a `tls://` endpoint whose certificate the client
    // does not trust answers the connection: the fleet reports the failure, so that a stop never
    // takes a runtime that still runs for one that stopped and forgets its process. Wrong
    // behaviour: the failed handshake read as `Unreachable`, the status `stopped`.
    let runtime = trust_test_support::tls_control::TlsControlRuntime::serve(
        1,
        |_| serde_json::json!({"state": "running"}),
    );
    let outcome = exchange_control(&runtime.endpoint, None, "status", None);
    let requests = runtime.requests();
    match outcome {
        Err(error) => assert!(
            format!("{error:#}").starts_with("connect control endpoint tls://127.0.0.1:"),
            "{error:#}"
        ),
        Ok(ControlExchange::Unreachable(error)) => panic!("taken for stopped: {error}"),
        Ok(ControlExchange::Response(result)) => panic!("an untrusted runtime answered: {result}"),
    }
    assert!(requests.is_empty(), "no request reaches it: {requests:?}");
}

#[test]
fn a_managed_runtime_on_every_interface_is_reached_and_named_as_written() {
    // Specification 11, 6.8.0b and 6.8.1: a managed runtime whose `tls://` endpoint is the
    // unspecified address listens on every interface. The fleet passes the endpoint on as it is
    // written; the client reaches it at loopback (its dial is pinned on every system by the
    // client's `the_unspecified_address_is_dialled_at_loopback`) and names it as it was given.
    // Wrong behaviour: the endpoint rewritten or named otherwise; on Windows, which refuses a
    // connection to `0.0.0.0`, also the runtime not reached, so that no handshake takes place.
    let runtime = trust_test_support::tls_control::TlsControlRuntime::serve(
        1,
        |_| serde_json::json!({"state": "running"}),
    );
    let port = runtime
        .endpoint
        .rsplit_once(':')
        .map(|(_, port)| port.to_string())
        .expect("the runtime's port");
    let outcome = exchange_control(&format!("tls://0.0.0.0:{port}"), None, "status", None);
    let requests = runtime.requests();
    let Err(error) = outcome else {
        panic!("the fixture's certificate is trusted only by its sum");
    };
    let error = format!("{error:#}");
    assert!(
        error.starts_with(&format!(
            "connect control endpoint tls://0.0.0.0:{port}: the TLS handshake with \
             0.0.0.0:{port} failed: "
        )),
        "{error}"
    );
    assert!(requests.is_empty(), "no request reaches it: {requests:?}");
}

#[test]
fn a_stop_asks_again_a_runtime_whose_tls_handshake_does_not_finish() {
    // Specification 11, 6.8.0a and 6.8.3: a managed runtime that accepted the connection and does
    // not finish its TLS handshake within the wait listens. It is neither `Unreachable`, which a
    // stop reads as stopped and so forgets the process of a runtime that runs, nor a failure that
    // ends the stop: the stop asks again. Wrong behaviour: the handshake's wait taken for a
    // connection that nothing accepted, or the client's error lost from the error chain, so that
    // `interrupted_stop_probe` cannot see that the transport broke off.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind a local port");
    let address = listener.local_addr().expect("local address");
    let outcome = exchange_control(&format!("tls://{address}"), None, "status", None);
    let error = match outcome {
        Err(error) => error,
        Ok(ControlExchange::Unreachable(error)) => panic!("taken for stopped: {error}"),
        Ok(ControlExchange::Response(result)) => panic!("answered: {result}"),
    };
    assert_eq!(
        format!("{error:#}"),
        format!(
            "connect control endpoint tls://{address}: no response from tls://{address} within \
             5000 ms"
        )
    );
    assert!(interrupted_stop_probe(&error), "{error:#}");
}
