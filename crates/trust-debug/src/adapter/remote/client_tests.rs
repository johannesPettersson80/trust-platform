//! The waits and checks of the shared control client that the debugger's remote session goes
//! through (specification 11, 6.8.1).

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::mpsc;
use std::time::Duration;

use super::{RemoteEndpoint, RemoteSession};

/// A runtime's socket that reads one request, waits `delay`, writes `answer` and closes the
/// connection; gives its endpoint.
fn answering(answer: Vec<u8>, delay: Duration) -> (RemoteEndpoint, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind a local port");
    let endpoint = RemoteEndpoint::Tcp(listener.local_addr().expect("local address").to_string());
    let server = std::thread::spawn(move || {
        let (stream, _) = listener.accept().expect("accept the request");
        let mut writer = stream.try_clone().expect("clone the connection");
        let mut line = String::new();
        BufReader::new(stream)
            .read_line(&mut line)
            .expect("read the request");
        std::thread::sleep(delay);
        // A client that gave up has closed the connection, so this write may fail.
        let _ = writer.write_all(&answer);
    });
    (endpoint, server)
}

#[test]
fn an_answer_with_another_requests_id_or_cut_before_its_line_end_is_refused() {
    // Specification 11, 6.8.1: a response ends with a newline and carries its request's id.
    // Catches the debugger's own client, which took an answer that a stopping runtime cut before its
    // line end, or one written for another request, as the reply.
    for (answer, refusal) in [
        (
            b"{\"id\":7,\"ok\":true,\"result\":{}}\n".to_vec(),
            "carries id 7 instead of 1",
        ),
        (
            b"{\"id\":1,\"ok\":true,\"result\":{}}".to_vec(),
            "ends before its line end",
        ),
    ] {
        let (endpoint, server) = answering(answer, Duration::ZERO);
        let mut session = RemoteSession::connect(endpoint, None).expect("connect");
        let Err(error) = session.pause() else {
            panic!("{refusal}: the answer was taken");
        };
        server.join().expect("the runtime");
        assert!(error.contains(refusal), "{refusal}: {error}");
    }
}

#[test]
fn a_runtime_that_does_not_answer_is_given_up_on() {
    // Specification 11, 6.8.1: a reply that is not a reload's is awaited 750 milliseconds. Catches
    // the debugger's own client, which had no wait: a runtime that took a request and never answered
    // held the debug session indefinitely.
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind a local port");
    let endpoint = RemoteEndpoint::Tcp(listener.local_addr().expect("local address").to_string());
    let (release, released) = mpsc::channel::<()>();
    let server = std::thread::spawn(move || {
        let (stream, _) = listener.accept().expect("accept the request");
        let mut line = String::new();
        BufReader::new(stream.try_clone().expect("clone the connection"))
            .read_line(&mut line)
            .expect("read the request");
        // Hold the connection without an answer until the test is done.
        let _ = released.recv_timeout(Duration::from_secs(30));
        drop(stream);
    });
    let (done, outcome) = mpsc::channel();
    let caller = std::thread::spawn(move || {
        let mut session = RemoteSession::connect(endpoint, None).expect("connect");
        let _ = done.send(session.pause());
    });
    let result = outcome.recv_timeout(Duration::from_secs(10));
    release.send(()).expect("release the runtime");
    server.join().expect("the runtime");
    caller.join().expect("the caller");
    let Ok(Err(_)) = result else {
        panic!("the request was not given up within 10 seconds: {result:?}");
    };
}

#[test]
fn a_reload_reply_two_seconds_after_the_request_is_taken() {
    // Specification 11, 6.8.1: the reply to `bytecode.reload` is awaited 70 seconds, because the
    // runtime may take 65 to answer it (6.7.1). Catches the debugger's online change given the 750
    // milliseconds of its other requests, which reports a change that the runtime still applies as
    // failed.
    let (endpoint, server) = answering(
        b"{\"id\":1,\"ok\":true,\"result\":{\"status\":\"reloaded\"}}\n".to_vec(),
        Duration::from_secs(2),
    );
    let mut session = RemoteSession::connect(endpoint, None).expect("connect");
    session
        .reload_program(&[])
        .unwrap_or_else(|error| panic!("a reload answered after two seconds: {error}"));
    server.join().expect("the runtime");
}

#[test]
fn a_request_after_a_reply_that_came_too_late_is_asked_on_a_new_connection() {
    // Specification 11, 6.8.1: the debugger's attach session and its pollers share one
    // connection, so after an exchange that failed the next request opens a new connection: a
    // reply that came too late still waits on the old one. The runtime answers `debug.state` on
    // its first connection after 1.5 s, beyond the 750 ms wait, with `paused: false`, and at once
    // on any later connection with `paused: true`. Wrong behaviour: the second request read the
    // first one's late reply and failed its id check, as every later request of the session would.
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind a local port");
    let endpoint = RemoteEndpoint::Tcp(listener.local_addr().expect("local address").to_string());
    let connections = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let accepted = std::sync::Arc::clone(&connections);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { return };
            let first = accepted.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0;
            std::thread::spawn(move || {
                let mut writer = stream.try_clone().expect("clone the connection");
                for line in BufReader::new(stream).lines() {
                    let Ok(line) = line else { return };
                    let request: serde_json::Value =
                        serde_json::from_str(&line).expect("a request");
                    let result = if request["type"] == "debug.state" {
                        if first {
                            std::thread::sleep(Duration::from_millis(1500));
                        }
                        serde_json::json!({"paused": !first, "last_stop": null})
                    } else {
                        serde_json::json!({})
                    };
                    let reply =
                        serde_json::json!({"id": request["id"], "ok": true, "result": result});
                    // A client that gave up has closed the connection, so this write may fail.
                    if writer.write_all(format!("{reply}\n").as_bytes()).is_err() {
                        return;
                    }
                }
            });
        }
    });
    let mut session = RemoteSession::connect(endpoint, None).expect("connect");
    assert!(
        session.debug_state().is_err(),
        "the first reply comes after the wait"
    );
    let state = session
        .debug_state()
        .expect("the next request is answered on a new connection");
    assert!(state.paused, "the answer of the new connection");
    assert_eq!(
        connections.load(std::sync::atomic::Ordering::SeqCst),
        2,
        "one new connection after the failed exchange"
    );
}
