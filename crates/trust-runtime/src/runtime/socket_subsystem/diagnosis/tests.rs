//! The diagnosis of a client beside its own attempts and connections (specification 49 §8 item
//! 4), on a listener of this computer, worked by hand from the item's words and §7's texts: a
//! connection that opened after the scan its link shows counts as open, so that no test
//! connection goes beside it, and once it closed the port is tested again; and the block makes no
//! attempt while its diagnosis tests the port.

use std::io::ErrorKind;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener};
use std::sync::Arc;
use std::time::Duration;

use rustc_hash::FxHashMap;
use smol_str::SmolStr;
use tokio::runtime::Runtime;
use trust_runtime_core::sockets::cause::{Cause, Failure};
use trust_runtime_core::sockets::client::{BlockKind, LinkState};
use trust_runtime_core::sockets::diagnose::{Probe, Report, Resolution};
use trust_runtime_core::sockets::history::Counts;
use trust_runtime_core::sockets::SocketAllowList;

use super::super::traffic::{LinkTimes, LinkView, TrafficStore};
use super::super::turn::Turn;
use super::{diagnose_link, diagnose_on, Network};

const LINK: &str = "tcp:P1.c";

/// The steps as `ctl diagnose` lists them, without their times: name, outcome and result.
fn steps(report: &Report) -> Vec<(&'static str, bool, String)> {
    report
        .steps
        .iter()
        .map(|step| (step.kind.name(), step.ok, step.result.clone()))
        .collect()
}

fn runtime() -> Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("a runtime")
}

/// A listener of this computer that the test accepts from, and its address and port.
fn listener() -> (TcpListener, SocketAddrV4) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a listener");
    listener
        .set_nonblocking(true)
        .expect("a listener that does not block");
    let SocketAddr::V4(address) = listener.local_addr().expect("its address") else {
        panic!("an IPv4 address");
    };
    (listener, address)
}

/// A store whose client `P1.c` the scan showed failing at `port` of this computer, its third
/// attempt refused, with the client's turn and the lists that allow the port.
fn failing_client(port: u16) -> (TrafficStore, Arc<Turn>, SocketAllowList) {
    let store = TrafficStore::default();
    let turn = Arc::new(Turn::default());
    store.retain(&FxHashMap::from_iter([(
        SmolStr::new(LINK),
        Arc::clone(&turn),
    )]));
    store.show(vec![LinkView {
        link: SmolStr::new(LINK),
        path: SmolStr::new("P1.c"),
        kind: BlockKind::TcpClient,
        of_layer: false,
        target: Some(("127.0.0.1".to_string(), port)),
        last_use: None,
        remote: None,
        answers: false,
        state: Some(LinkState::Failed),
        last_error: format!("connection refused by 127.0.0.1:{port}"),
        cause: Cause::Refused,
        detail: format!("127.0.0.1:{port}, attempt 3, next in 4 s"),
        counts: Counts {
            failures: 3,
            ..Counts::default()
        },
        times: Some(LinkTimes {
            timeout_ms: 2_000,
            timeout: "T#2s".to_string(),
            keep_alive: Some("T#30s".to_string()),
        }),
        open: None,
    }]);
    let entry = format!("127.0.0.1:{port}").parse().expect("an entry");
    (store, turn, SocketAllowList::new(vec![entry], Vec::new()))
}

/// Catches a test connection made beside a connection that opened after the scan the link shows,
/// which a device that serves one connection at a time could refuse, or answer by dropping the
/// block's; a working link reported as failed; and a port left untested once that connection
/// closed.
#[test]
fn a_connection_that_opened_after_the_scan_counts_as_open_until_it_closes() {
    let (listener, address) = listener();
    let port = address.port();
    let (store, turn, allow) = failing_client(port);
    let refused = format!("connection refused by 127.0.0.1:{port}");
    // The block's fourth attempt connected after the scan.
    let open = runtime().block_on(turn.attempt()).opened(address);

    let report = diagnose_link(&store, LINK, &allow).expect("the block's diagnosis");
    let found = steps(&report);
    assert_eq!(
        found[..3],
        [
            ("list", true, format!("allowed by \"127.0.0.1:{port}\"")),
            ("route", true, "127.0.0.1 from 127.0.0.1".to_string()),
            (
                "port",
                true,
                format!("not tested: the block's connection to 127.0.0.1:{port} is open")
            ),
        ]
    );
    let (name, ok, connection) = &found[3];
    assert_eq!((*name, *ok), ("connection", true));
    assert!(
        connection.starts_with("open since ")
            && connection.ends_with(&format!(
                " to 127.0.0.1:{port}, keep-alive T#30s; 0 connections, 3 failures, 0 B in, 0 B \
                 out"
            )),
        "{connection}"
    );
    assert_eq!(
        report.cause,
        format!("The link works: its connection to 127.0.0.1:{port} is open.")
    );
    assert_eq!(
        listener.accept().map(|_| ()).map_err(|error| error.kind()),
        Err(ErrorKind::WouldBlock),
        "no test connection beside the open connection"
    );

    drop(open);
    let report = diagnose_link(&store, LINK, &allow).expect("the block's diagnosis");
    let found = steps(&report);
    assert_eq!(
        found[2..],
        [
            (
                "port",
                true,
                format!("127.0.0.1:{port} accepted the test connection")
            ),
            (
                "connection",
                false,
                format!(
                    "Failed · 127.0.0.1:{port}, attempt 3, next in 4 s; {refused}; 0 \
                     connections, 3 failures, 0 B in, 0 B out"
                )
            ),
        ]
    );
    assert_eq!(
        report.cause,
        format!(
            "The port accepts a test connection, but the block's own connection is not open: \
             {refused}."
        )
    );
    assert!(
        listener.accept().is_ok(),
        "the test connection reached the port"
    );
    assert!(diagnose_link(&store, "tcp:P1.nothing", &allow).is_none());
}

/// This computer's network as a diagnosis asks it, which notes, as each test connection is made,
/// whether the block's attempt could start then.
struct Watched<'a> {
    network: Network,
    turn: &'a Turn,
    runtime: Runtime,
    could_attempt: Vec<bool>,
}

impl Probe for Watched<'_> {
    fn now_ms(&mut self) -> u64 {
        self.network.now_ms()
    }

    fn resolve(&mut self, name: &str, port: u16, within_ms: u64) -> Resolution {
        self.network.resolve(name, port, within_ms)
    }

    fn route(&mut self, to: Ipv4Addr) -> Result<Ipv4Addr, Option<i32>> {
        self.network.route(to)
    }

    fn test(&mut self, to: SocketAddrV4, within_ms: u64, timeout: &str) -> Result<(), Failure> {
        let turn = self.turn;
        let attempt = self.runtime.block_on(async move {
            tokio::time::timeout(Duration::from_millis(200), turn.attempt()).await
        });
        self.could_attempt.push(attempt.is_ok());
        drop(attempt);
        self.network.test(to, within_ms, timeout)
    }
}

/// Catches a diagnosis that lets go of the block's turn before its steps end: the block's attempt
/// would then come beside the test connection, which a device that serves one connection at a
/// time could refuse, or answer by refusing the attempt.
#[test]
fn the_block_makes_no_attempt_while_its_diagnosis_tests_the_port() {
    let (listener, address) = listener();
    let port = address.port();
    let (store, turn, allow) = failing_client(port);
    let mut watched = Watched {
        network: Network {
            start: std::time::Instant::now(),
        },
        turn: &turn,
        runtime: runtime(),
        could_attempt: Vec::new(),
    };
    let report = diagnose_on(&store, LINK, &allow, &mut watched).expect("the block's diagnosis");
    assert_eq!(
        steps(&report)[2],
        (
            "port",
            true,
            format!("127.0.0.1:{port} accepted the test connection")
        )
    );
    assert_eq!(
        watched.could_attempt,
        [false],
        "the attempt waits while the diagnosis tests the port"
    );
    assert!(
        listener.accept().is_ok(),
        "the test connection reached the port"
    );
    let attempt = watched
        .runtime
        .block_on(async { tokio::time::timeout(Duration::from_secs(5), turn.attempt()).await });
    assert!(
        attempt.is_ok(),
        "the attempt starts once the diagnosis ended"
    );
}
