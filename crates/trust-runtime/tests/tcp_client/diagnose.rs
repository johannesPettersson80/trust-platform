//! The diagnosis of a `Comm.TcpClient`'s link (specification 49 §8 item 4), run by the real
//! `trust-runtime` and printed by `ctl diagnose`: the steps and the cause, in the item's columns
//! and words, and its end with 1 when a step failed.

use std::net::TcpListener;
use std::process::Output;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use super::runtime_process::{describe, ExampleRuntime, Runtime};

const WAIT: Duration = Duration::from_secs(30);

/// The runtime of the events' project, whose client `P1.c` connects to `port` of this computer,
/// which `[runtime.sockets]` allows.
fn runtime(name: &'static str, port: u16) -> Runtime {
    ExampleRuntime::written(name, super::events::project(port))
        .library("libraries/alarm")
        .library("libraries/comm")
        .start()
}

/// A server that takes each connection as it comes and holds it open to the end of the test,
/// counting it: a connection beside one it holds is counted too, where [`super::Server`] takes the
/// next connection only once the one it serves ends.
struct Holding {
    port: u16,
    connections: Arc<AtomicUsize>,
}

impl Holding {
    fn start() -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a listener");
        let port = listener.local_addr().expect("its address").port();
        let connections = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&connections);
        thread::spawn(move || {
            let mut held = Vec::new();
            for stream in listener.incoming().flatten() {
                counted.fetch_add(1, Ordering::SeqCst);
                held.push(stream);
            }
        });
        Self { port, connections }
    }

    /// The connections the server took.
    fn connections(&self) -> usize {
        self.connections.load(Ordering::SeqCst)
    }
}

/// `ctl diagnose tcp:P1.c`, once a line of the answer is `shown`. The connection step shows the
/// block as the scans last showed it, and a connection that opened after that scan as open, with
/// the counters as that scan left them (specification 49 §8 item 4).
fn diagnosed(runtime: &Runtime, what: &str, shown: impl Fn(&str) -> bool) -> Output {
    let mut output = None;
    runtime.wait_until(WAIT, what, || {
        let diagnosis = runtime.ctl(&["diagnose", "tcp:P1.c"]);
        let found = String::from_utf8_lossy(&diagnosis.stdout)
            .lines()
            .any(&shown);
        output = Some(diagnosis);
        found
    });
    output.expect("a diagnosis")
}

/// Catches a refusal named at another step or in other words than §8 item 4's, a route or a test
/// connection reported without the entry that allows the address, and `ctl diagnose` ending with
/// 0 when a step failed: the client connects to a port of this computer where nothing listens.
#[test]
fn ctl_diagnose_names_a_port_where_nothing_listens() {
    // A port that refuses every connection at once, held for the whole test (specification 22).
    let held = trust_test_support::refused_loopback_port();
    let port = held.port();
    let runtime = runtime("tcp-client-diagnose-refused", port);
    let connection = format!("connection  failed    0 ms  Failed · 127.0.0.1:{port}, attempt ");
    let output = diagnosed(&runtime, &connection, |line| line.starts_with(&connection));
    assert_eq!(output.status.code(), Some(1), "{}", describe(&output));
    let printed = String::from_utf8_lossy(&output.stdout);
    let lines: Vec<&str> = printed.lines().collect();
    assert_eq!(lines.len(), 5, "{printed}");
    assert_eq!(
        lines[0],
        format!("list        ok        0 ms  allowed by \"127.0.0.1:{port}\"")
    );
    assert!(
        lines[1].starts_with("route       ok ")
            && lines[1].ends_with(" ms  127.0.0.1 from 127.0.0.1"),
        "{printed}"
    );
    assert!(
        lines[2].starts_with("port        failed ")
            && lines[2].contains(&format!(" ms  connection refused by 127.0.0.1:{port}")),
        "{printed}"
    );
    let cause = format!(
        "Nothing listens on port {port} of 127.0.0.1: the host refused the test connection in "
    );
    assert!(
        lines[4].starts_with(&cause) && lines[4].ends_with(" ms."),
        "{printed}"
    );
}

/// Catches a test connection beside the block's open connection, which a device that serves one
/// connection at a time could answer by dropping the block's, a working link reported as failed,
/// and a link that no block has diagnosed as nothing: the client holds its connection to the
/// test's server, which counts every connection it takes, one beside another too.
#[test]
fn ctl_diagnose_tests_no_port_beside_the_open_connection() {
    let server = Holding::start();
    let port = server.port;
    let runtime = runtime("tcp-client-diagnose-open", port);
    // The block's connection first: a diagnosis before the block's first attempt tests the port
    // itself, as the block has no connection yet (§8 item 4). No diagnosis ran so far, so the
    // first connection that the server takes is the block's.
    runtime.wait_until(WAIT, "the block's connection", || server.connections() == 1);
    // A diagnosis between the connection's opening and the next scan shows it open with that
    // earlier scan's counters, 0 connections: wait for the scan that counted it.
    let output = diagnosed(&runtime, "the scan that counted the connection", |line| {
        line.starts_with("connection  ok ") && line.contains("; 1 connection, ")
    });
    assert_eq!(output.status.code(), Some(0), "{}", describe(&output));
    let printed = String::from_utf8_lossy(&output.stdout);
    let lines: Vec<&str> = printed.lines().collect();
    assert_eq!(lines.len(), 5, "{printed}");
    assert_eq!(
        lines[2],
        format!("port        ok        0 ms  not tested: the block's connection to 127.0.0.1:{port} is open")
    );
    assert!(
        lines[3].starts_with("connection  ok        0 ms  open since ")
            && lines[3].ends_with(&format!(
                " to 127.0.0.1:{port}, keep-alive T#30s; 1 connection, 0 failures, 0 B in, 0 B out"
            )),
        "{printed}"
    );
    assert_eq!(
        lines[4],
        format!("The link works: its connection to 127.0.0.1:{port} is open.")
    );
    assert_eq!(server.connections(), 1, "the block's connection alone");

    let unknown = runtime.ctl(&["diagnose", "tcp:P1.nothing"]);
    assert!(!unknown.status.success(), "{}", describe(&unknown));
    assert!(
        String::from_utf8_lossy(&unknown.stderr).contains(
            "comm.diagnose failed: no block for 'tcp:P1.nothing': no TCP or UDP block has this \
             link (no_block)"
        ),
        "{}",
        describe(&unknown)
    );
}
