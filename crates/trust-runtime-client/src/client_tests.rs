//! The client's protocol checks against a scripted runtime: the request written in one piece, the
//! response id, the response line limit and line end, credential failures by code, and the time
//! budget.

use std::io::{Cursor, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::fake_runtime;
use crate::{
    AuthFailure, ByteStream, ControlClient, ControlEndpoint, ControlError, RESPONSE_LINE_LIMIT,
};

/// Scheduling slack on a busy test machine; far below the budgets the tests tell apart.
const SLACK: Duration = Duration::from_millis(1500);

fn connect(endpoint: &str, token: Option<&str>, timeout: Duration) -> ControlClient {
    let endpoint = ControlEndpoint::parse(endpoint).expect("a control endpoint");
    ControlClient::connect(&endpoint, token, timeout).expect("connect to the fake runtime")
}

#[test]
fn client_rejects_a_mismatched_response_id() {
    let runtime = fake_runtime::answering(vec![
        // Request 1 gets the answer of request 2.
        r#"{"id":2,"ok":true,"result":{"state":"running"}}"#.to_string(),
        // Request 2 gets the refusal of request 1: neither its answer nor its refusal.
        r#"{"id":1,"ok":false,"error":"invalid auth token","error_code":"invalid_auth_token"}"#
            .to_string(),
        // Request 3 gets an id that is not a number.
        r#"{"id":"3","ok":true,"result":{"state":"running"}}"#.to_string(),
        // Request 4 gets its own answer.
        r#"{"id":4,"ok":true,"result":{"state":"running"}}"#.to_string(),
        // Request 5 gets an answer without an id, which can only be its own.
        r#"{"ok":true,"result":{"state":"stopped"}}"#.to_string(),
    ]);
    let mut client = connect(&runtime.endpoint, None, Duration::from_secs(2));
    for _ in 0..3 {
        let answer = client.request("status", None);
        assert!(
            matches!(answer, Err(ControlError::Malformed(_))),
            "{answer:?}"
        );
    }
    assert_eq!(
        client
            .request("status", None)
            .expect("the answer with its own id"),
        json!({"state": "running"})
    );
    assert_eq!(
        client
            .request("status", None)
            .expect("the answer without an id"),
        json!({"state": "stopped"})
    );
    drop(client);
    let ids = runtime
        .requests()
        .iter()
        .map(|request| request["id"].clone())
        .collect::<Vec<_>>();
    assert_eq!(ids, [json!(1), json!(2), json!(3), json!(4), json!(5)]);
}

#[test]
fn client_maps_missing_and_rejected_tokens() {
    let runtime = fake_runtime::answering(vec![
        r#"{"id":1,"ok":false,"error":"missing auth token","error_code":"missing_auth_token"}"#
            .to_string(),
        r#"{"id":2,"ok":false,"error":"invalid auth token","error_code":"invalid_auth_token"}"#
            .to_string(),
        // The words of a credential failure without its code do not make one.
        r#"{"id":3,"ok":false,"error":"invalid auth token"}"#.to_string(),
        r#"{"id":4,"ok":false,"error":"missing auth token","error_code":"forbidden"}"#.to_string(),
    ]);
    let mut client = connect(&runtime.endpoint, Some("token"), Duration::from_secs(2));
    let mut failure = || {
        client
            .request("status", None)
            .expect_err("the runtime refuses")
            .auth_failure()
    };
    assert_eq!(failure(), Some(AuthFailure::Missing));
    assert_eq!(failure(), Some(AuthFailure::Rejected));
    assert_eq!(failure(), None);
    assert_eq!(failure(), None);
    drop(client);
    let seen = runtime.requests();
    assert_eq!(seen.len(), 4);
    assert!(
        seen.iter().all(|request| request["auth"] == "token"),
        "the token goes with every request: {seen:?}"
    );
    // The same goes for a request that the runtime does not know, which older ones repeat.
    let refused = |error: &str| ControlError::Refused {
        error: error.into(),
        code: None,
        result: None,
    };
    for (error, unsupported) in [
        (refused("unsupported request"), true),
        (refused("unsupported request 'comm.search.start'"), true),
        (refused("unsupported runtime format"), false),
        (ControlError::transport("unsupported request"), false),
    ] {
        assert_eq!(error.is_unsupported(), unsupported, "{error:?}");
    }
    // Nor does it say that the runtime went away.
    assert!(!refused("the connection broke off").broke_off());
    // Only a refusal names a credential failure.
    for error in [
        ControlError::transport("missing_auth_token"),
        ControlError::Malformed("invalid_auth_token".into()),
    ] {
        assert_eq!(error.auth_failure(), None, "{error:?}");
    }
}

#[test]
fn client_bounds_the_response_size() {
    // A successful answer whose line, newline included, is `length` bytes long.
    let line = |id: u64, length: usize| {
        let head = format!(r#"{{"id":{id},"ok":true,"result":""#);
        let tail = r#""}"#;
        let padding = length - head.len() - tail.len() - 1;
        format!("{head}{}{tail}", "x".repeat(padding))
    };
    let overhead = r#"{"id":1,"ok":true,"result":""}"#.len() + 1;

    let runtime = fake_runtime::answering(vec![
        line(1, RESPONSE_LINE_LIMIT),
        line(2, RESPONSE_LINE_LIMIT + 1),
    ]);
    let mut client = connect(&runtime.endpoint, None, Duration::from_secs(5))
        .with_response_limit(RESPONSE_LINE_LIMIT);
    let at_limit = client
        .request("status", None)
        .expect("a line of exactly 1 MiB is read");
    assert_eq!(
        at_limit.as_str().map(str::len),
        Some(RESPONSE_LINE_LIMIT - overhead)
    );
    let over = client.request("status", None);
    assert!(
        matches!(&over, Err(ControlError::Malformed(reason)) if reason.contains("longer than")),
        "one byte over 1 MiB is malformed: {over:?}"
    );
    drop(client);
    assert_eq!(runtime.requests().len(), 2);

    // Without a limit the same line is read; a client that reads bulk results keeps that.
    let runtime = fake_runtime::answering(vec![line(1, RESPONSE_LINE_LIMIT + 1)]);
    let mut client = connect(&runtime.endpoint, None, Duration::from_secs(5));
    let unbounded: Value = client.request("status", None).expect("no limit by default");
    assert_eq!(
        unbounded.as_str().map(str::len),
        Some(RESPONSE_LINE_LIMIT + 1 - overhead)
    );
    drop(client);
    runtime.requests();
}

/// A stream that keeps each write it is given apart and answers with `answer`.
#[derive(Debug)]
struct Writes {
    writes: Arc<Mutex<Vec<Vec<u8>>>>,
    answer: Cursor<Vec<u8>>,
}

impl Read for Writes {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.answer.read(buf)
    }
}

impl Write for Writes {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.writes
            .lock()
            .expect("the lock is not poisoned")
            .push(buf.to_vec());
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl ByteStream for Writes {
    fn set_timeout(&self, _timeout: Duration) -> std::io::Result<()> {
        Ok(())
    }
}

/// Specification 11 §6.8.1 (Runtime control request, job, and state-surface contract): the request
/// line goes out in one write, its line end included. Catches the request written as its JSON and
/// then its line end: the TCP stack holds the line end until the runtime acknowledges the JSON, 41
/// to 44 ms a request on Linux.
#[test]
fn the_request_line_goes_out_in_one_write() {
    let writes = Arc::new(Mutex::new(Vec::new()));
    let stream = Writes {
        writes: Arc::clone(&writes),
        answer: Cursor::new(
            b"{\"id\":1,\"ok\":true,\"result\":{\"state\":\"running\"}}\n".to_vec(),
        ),
    };
    let mut client = ControlClient::from_stream(stream, Some("token"));

    client.request("status", None).expect("a valid exchange");

    let writes = writes.lock().expect("the lock is not poisoned").clone();
    assert_eq!(writes.len(), 1, "one write: {writes:?}");
    assert_eq!(writes[0].last(), Some(&b'\n'), "the line end goes with it");
    assert_eq!(
        serde_json::from_slice::<Value>(&writes[0]).expect("a JSON request line"),
        json!({"id": 1, "type": "status", "auth": "token"})
    );
}

/// Specification 11 §6.8.1: every read and write waits at most its bound, and a bound that runs out
/// fails as `no response from <endpoint> within <n> ms` with the kind `TimedOut` on every system,
/// as a serial port's does. Catches the operating system's words coming through: Unix gives a read
/// that its bound ends as `Resource temporarily unavailable (os error 11)` with the kind
/// `WouldBlock`, Windows its own words with `TimedOut`.
#[test]
fn a_runtime_that_does_not_answer_within_the_wait_is_named_with_the_wait() {
    use std::io::{BufRead, BufReader};

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind a local port");
    let address = listener.local_addr().expect("local address");
    let (done, finished) = std::sync::mpsc::channel::<()>();
    let server = std::thread::spawn(move || {
        let (stream, _) = listener.accept().expect("accept the client");
        let mut line = String::new();
        BufReader::new(stream.try_clone().expect("clone the connection"))
            .read_line(&mut line)
            .expect("read the request");
        // Never answers; holds the connection until the client gave up.
        let _ = finished.recv_timeout(Duration::from_secs(10));
        drop(stream);
    });
    let mut client = connect(
        &format!("tcp://{address}"),
        None,
        Duration::from_millis(200),
    );

    let answer = client.request("status", None);
    let _ = done.send(());
    server.join().expect("the fake runtime ends");

    let error = answer.expect_err("a runtime that never answers gives no result");
    assert_eq!(
        error.to_string(),
        format!("no response from tcp://{address} within 200 ms")
    );
    assert_eq!(error.io_kind(), Some(std::io::ErrorKind::TimedOut));
}

/// Specification 11 §6.8.1: a client over a stream that its caller connected names, in a wait that
/// runs out, the endpoint the caller gives, as a client that connected itself names its own; one
/// given no endpoint names only the wait. Catches the error without the endpoint, as `trust-runtime
/// ctl` printed it (`no response within 750 ms`, checklist G413).
#[test]
fn a_stream_client_names_the_endpoint_that_its_caller_gives() {
    use std::io::{BufRead, BufReader};

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind a local port");
    let address = listener.local_addr().expect("local address");
    let (done, finished) = std::sync::mpsc::channel::<()>();
    let server = std::thread::spawn(move || {
        let mut held = Vec::new();
        for _ in 0..2 {
            let (stream, _) = listener.accept().expect("accept the client");
            let mut line = String::new();
            BufReader::new(stream.try_clone().expect("clone the connection"))
                .read_line(&mut line)
                .expect("read the request");
            held.push(stream);
        }
        // Never answers; holds the connections until the clients gave up.
        let _ = finished.recv_timeout(Duration::from_secs(10));
        drop(held);
    });
    let ask = |name: Option<String>| {
        let stream = std::net::TcpStream::connect(address).expect("connect");
        let mut client = ControlClient::from_stream(stream, None);
        if let Some(name) = name {
            client = client.with_endpoint_name(name);
        }
        client
            .set_timeout(Duration::from_millis(200))
            .expect("the wait");
        client
            .request("status", None)
            .expect_err("a runtime that never answers gives no result")
    };

    let named = ask(Some(format!("tcp://{address}")));
    let unnamed = ask(None);
    let _ = done.send(());
    server.join().expect("the fake runtime ends");

    assert_eq!(
        named.to_string(),
        format!("no response from tcp://{address} within 200 ms")
    );
    assert_eq!(named.io_kind(), Some(std::io::ErrorKind::TimedOut));
    assert_eq!(unnamed.to_string(), "no response within 200 ms");
}

/// Specification 11 §6.8.1: the response must end with a newline. A runtime that stops while it
/// writes its answer, after a whole JSON object but before the line end, has given no answer.
/// Catches the line read up to the end of the connection taken as the answer.
#[test]
fn an_answer_that_the_connection_cuts_before_its_line_end_is_malformed() {
    use std::io::{BufRead, BufReader};

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind a local port");
    let endpoint = format!("tcp://{}", listener.local_addr().expect("local address"));
    let server = std::thread::spawn(move || {
        let (stream, _) = listener.accept().expect("accept the client");
        let mut writer = stream.try_clone().expect("clone the connection");
        let mut line = String::new();
        BufReader::new(stream)
            .read_line(&mut line)
            .expect("read the request");
        writer
            .write_all(br#"{"id":1,"ok":true,"result":{"state":"running"}}"#)
            .expect("answer without the line end");
        // Returning closes the connection.
    });
    let mut client = connect(&endpoint, None, Duration::from_secs(5));

    let answer = client.request("status", None);
    server.join().expect("the fake runtime ends");

    assert!(
        matches!(&answer, Err(ControlError::Malformed(reason)) if reason.contains("line end")),
        "{answer:?}"
    );
}

#[test]
fn client_times_out_within_its_budget() {
    let budget = Duration::from_millis(250);

    // A runtime that takes the request and never answers.
    let runtime = fake_runtime::answering(Vec::new());
    let mut client = connect(&runtime.endpoint, None, budget);
    let started = Instant::now();
    let answer = client.request("status", None);
    let waited = started.elapsed();
    assert!(
        matches!(answer, Err(ControlError::Transport { .. })),
        "{answer:?}"
    );
    assert!(waited < budget + SLACK, "waited {waited:?}");
    drop(client);
    assert_eq!(runtime.requests().len(), 1);

    // A budget set after connecting replaces the one of the connection.
    let runtime = fake_runtime::answering(Vec::new());
    let mut client = connect(&runtime.endpoint, None, Duration::from_secs(10));
    client.set_timeout(budget).expect("set the budget");
    let started = Instant::now();
    let answer = client.request("status", None);
    let waited = started.elapsed();
    assert!(
        matches!(answer, Err(ControlError::Transport { .. })),
        "{answer:?}"
    );
    assert!(waited < budget + SLACK, "waited {waited:?}");
    drop(client);
    runtime.requests();

    // Nothing listening: the connection fails within the budget too.
    let closed = trust_test_support::refused_loopback_port();
    let endpoint = ControlEndpoint::parse(&format!("tcp://127.0.0.1:{}", closed.port()))
        .expect("a control endpoint");
    let started = Instant::now();
    let refused = ControlClient::connect(&endpoint, None, budget);
    assert!(
        matches!(refused, Err(ControlError::Transport { .. })),
        "{refused:?}"
    );
    assert!(started.elapsed() < budget + SLACK);
}

#[test]
fn a_transport_failure_keeps_the_kind_of_its_io_error() {
    // A caller tells a connection that broke off, which it may ask again, from one that was never
    // made, by the kind of the operating system's error: a stop that reads the runtime's status asks
    // again when the read broke off (`fleet_manifest::status::interrupted_stop_probe`). Wrong
    // behaviour: a transport failure that is only a text, so that a caller cannot tell.
    use std::io::{BufRead, BufReader, ErrorKind};

    let budget = Duration::from_millis(250);

    // A runtime that takes the request and closes the connection without an answer.
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind a local port");
    let address = listener.local_addr().expect("local address");
    let server = std::thread::spawn(move || {
        let (stream, _) = listener.accept().expect("accept the request");
        let mut line = String::new();
        BufReader::new(&stream)
            .read_line(&mut line)
            .expect("read the request");
    });
    let endpoint = ControlEndpoint::parse(&format!("tcp://{address}")).expect("a control endpoint");
    let mut client = ControlClient::connect(&endpoint, None, budget).expect("connect");
    let closed = client
        .request("status", None)
        .expect_err("the runtime closed the connection");
    server.join().expect("the runtime");
    assert_eq!(
        closed.io_kind(),
        Some(ErrorKind::UnexpectedEof),
        "{closed:?}"
    );
    assert!(closed.broke_off());

    // A runtime that takes the request and never answers: the wait runs out.
    let runtime = fake_runtime::answering(Vec::new());
    let mut client = connect(&runtime.endpoint, None, budget);
    let silent = client.request("status", None).expect_err("no answer");
    assert!(
        matches!(
            silent.io_kind(),
            Some(ErrorKind::WouldBlock | ErrorKind::TimedOut)
        ),
        "{silent:?}"
    );
    assert!(!silent.broke_off(), "it can be there and need longer");
    drop(client);
    runtime.requests();

    // Nothing listening: the connection fails, with the kind the system gives (Windows can give
    // a timeout, because it tries a refused connection again).
    let closed_port = trust_test_support::refused_loopback_port();
    let endpoint = ControlEndpoint::parse(&format!("tcp://127.0.0.1:{}", closed_port.port()))
        .expect("a control endpoint");
    let refused = ControlClient::connect(&endpoint, None, budget).expect_err("nothing listens");
    assert!(refused.io_kind().is_some(), "{refused:?}");

    // A refusal by the runtime is no transport failure.
    let denied = ControlError::Refused {
        error: "denied".into(),
        code: None,
        result: None,
    };
    assert_eq!(denied.io_kind(), None);
}

/// The busy answer of a device that another client holds (specification 34 PORT-06).
const BUSY: &str = concat!(
    r#"{"id":1,"ok":false,"error":"server busy: the device serves one control connection at a "#,
    r#"time, and another client holds it","error_code":"server_busy"}"#
);

/// A fake device on a local port that answers the first request of each of its connections with
/// the next of `answers` and then closes that connection, and returns the requests it read.
fn device_answering(answers: Vec<&'static str>) -> (String, std::thread::JoinHandle<Vec<Value>>) {
    use std::io::{BufRead, BufReader, Write};

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind a local port");
    let endpoint = format!("tcp://{}", listener.local_addr().expect("local address"));
    let server = std::thread::spawn(move || {
        let mut requests = Vec::new();
        for answer in answers {
            let (stream, _) = listener.accept().expect("accept the client");
            let mut writer = stream.try_clone().expect("clone the connection");
            let mut line = String::new();
            BufReader::new(stream)
                .read_line(&mut line)
                .expect("read the request");
            requests.push(serde_json::from_str::<Value>(&line).expect("a JSON request line"));
            writer
                .write_all(format!("{answer}\n").as_bytes())
                .expect("answer the request");
        }
        requests
    });
    (endpoint, server)
}

/// A device still closing the connection of the client before answers `server_busy` and closes the
/// new one (specification 34 PORT-06): the client connects again, sends the same request again,
/// and returns the answer of the free device. Catches a tool run right after another, which the
/// chip, still closing the first connection while it stopped its program, told it was busy.
#[test]
fn a_busy_device_is_asked_again_on_a_new_connection() {
    let (endpoint, server) = device_answering(vec![
        BUSY,
        r#"{"id":1,"ok":true,"result":{"state":"running"}}"#,
    ]);
    let mut client = connect(&endpoint, Some("token-of-sixteen"), Duration::from_secs(2));
    let response = client
        .exchange("status", None)
        .expect("the second connection answers");
    assert_eq!(
        response,
        json!({"id": 1, "ok": true, "result": {"state": "running"}})
    );
    let requests = server.join().expect("the fake device ends");
    assert_eq!(requests.len(), 2, "one request on each connection");
    assert_eq!(requests[0], requests[1], "the same request again");
}

/// A device that stays busy is reported after the client connected again five times, within the
/// waits of 50, 100, 200, 400 and 800 ms, 1.55 s in all (specification 34 PORT-06). Catches a client
/// that waits for a busy device without end, and one that gives up at once.
#[test]
fn a_device_that_stays_busy_is_reported_after_the_waits() {
    let (endpoint, server) = device_answering(vec![BUSY; 6]);
    let mut client = connect(&endpoint, None, Duration::from_secs(2));
    let started = Instant::now();
    let refused = client.request("status", None);
    let elapsed = started.elapsed();
    assert!(
        matches!(
            &refused,
            Err(ControlError::Refused { code: Some(code), .. }) if code == "server_busy"
        ),
        "{refused:?}"
    );
    assert!(elapsed >= Duration::from_millis(1_550), "{elapsed:?}");
    assert!(
        elapsed < Duration::from_millis(1_550) + SLACK,
        "{elapsed:?}"
    );
    assert_eq!(server.join().expect("the fake device ends").len(), 6);
}

/// The busy answer to the version check, request 0: a busy device answers with the request's id
/// (specification 34 PORT-06).
const BUSY_TO_THE_CHECK: &str = concat!(
    r#"{"id":0,"ok":false,"error":"server busy: the device serves one control connection at a "#,
    r#"time, and another client holds it","error_code":"server_busy"}"#
);

/// The version check is the first request of a tool's connection, so a device that another client
/// still holds answers it `server_busy` (specification 34 PORT-06 and TARGET-05): the client
/// connects again and sends the check again, as request 0. Catches a client that asks again only a
/// request numbered 1: the check would take the busy answer, and the command's request would meet
/// the connection that the device closed.
#[test]
fn a_busy_device_is_asked_the_version_check_again() {
    let (endpoint, server) = device_answering(vec![
        BUSY_TO_THE_CHECK,
        r#"{"id":0,"ok":true,"result":{"version":"0.31.0"}}"#,
    ]);
    let mut client = connect(&endpoint, None, Duration::from_secs(2));
    let check = client
        .version_check()
        .expect("the second connection answers");
    assert_eq!(
        check,
        json!({"id": 0, "ok": true, "result": {"version": "0.31.0"}})
    );
    let requests = server.join().expect("the fake device ends");
    assert_eq!(requests, vec![json!({"id": 0, "type": "status"}); 2]);
}

/// The device's busy refusal is the answer to the request that the client sent: with `ok` false and
/// the request's id (specification 34 PORT-06, specification 11 6.8.1). An answer with another id is
/// a protocol failure at once, and an answer that is not a refusal is the answer. Catches a client
/// that sends a request again for an answer that belongs to another request or that is not a
/// refusal.
#[test]
fn only_a_refusal_of_this_request_is_asked_again() {
    for (answer, expected) in [
        (
            r#"{"id":99,"ok":false,"error":"busy","error_code":"server_busy"}"#,
            Err(ControlError::Malformed(
                "the answer to status carries id 99 instead of 1".into(),
            )),
        ),
        (
            r#"{"id":1,"ok":true,"result":{"state":"running"},"error_code":"server_busy"}"#,
            Ok(json!({"id": 1, "ok": true, "result": {"state": "running"},
                "error_code": "server_busy"})),
        ),
    ] {
        let (endpoint, server) = device_answering(vec![answer]);
        let mut client = connect(&endpoint, None, Duration::from_secs(2));
        let outcome = client.exchange("status", None);
        drop(client);
        assert_eq!(outcome, expected, "{answer}");
        assert_eq!(
            server.join().expect("the fake device ends").len(),
            1,
            "{answer}"
        );
    }
}
