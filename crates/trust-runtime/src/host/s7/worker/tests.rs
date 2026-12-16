//! A connection's worker against a CPU stand-in on 127.0.0.1 (specification 51 §3 item 2 and §5
//! item 7): how fast it ends, and what it does with a change of the list while it is connected.
//! Each test names the wrong behaviour it would catch.

use std::net::TcpListener;

use trust_runtime_core::sockets::ConnectEntry;
use trust_s7::Cause;

use super::super::config::parse_s7_toml;
use super::super::fake::{Behaviour, FakeCpu};
use super::super::shared::State;
use super::*;

/// How long a test waits for the stand-in and the worker.
const WAIT: Duration = Duration::from_secs(20);

/// The connection to `127.0.0.1:port` with one read point, a cycle every 20 ms and a retry every
/// `retry_ms`.
fn connection(port: u16, retry_ms: u64) -> Arc<S7Connection> {
    let text = format!(
        "[[connections]]\nname = \"press1\"\nhost = \"127.0.0.1\"\nport = {port}\nslot = 1\n\
         cycle_ms = 20\ntimeout_ms = 500\nretry_ms = {retry_ms}\n\n\
         [[connections.points]]\nvar = \"speed\"\naddress = \"DB10.DBD4\"\ntype = \"REAL\"\n"
    );
    Arc::new(
        parse_s7_toml(&text)
            .expect("the file is valid")
            .connections
            .remove(0),
    )
}

/// `[runtime.sockets] connect` allowing `127.0.0.1:port`.
fn allowing(port: u16) -> SocketAllowList {
    let entry = format!("127.0.0.1:{port}")
        .parse::<ConnectEntry>()
        .expect("an entry");
    SocketAllowList::new(vec![entry], Vec::new())
}

/// Waits until `done` holds of the shared state.
fn wait_until(shared: &Shared, done: impl Fn(&State) -> bool) {
    let started = Instant::now();
    while !done(&shared.lock()) {
        assert!(
            started.elapsed() < WAIT,
            "the state that the test waits for did not come"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Specification 51 §5 item 7: closing ends a worker that waits for its next attempt within a
/// fraction of a second, not after `retry_ms`. Catches a worker that sleeps the whole wait, which
/// would hold the stop or the restart of the program for a minute.
#[test]
fn closing_ends_a_worker_that_waits_to_retry() {
    // Nothing listens on this port, so the first attempt is refused at once and the worker waits
    // for a minute.
    let port = TcpListener::bind("127.0.0.1:0")
        .expect("a free port")
        .local_addr()
        .expect("its address")
        .port();
    let connection = connection(port, 60_000);
    let shared = Arc::new(Shared::new(&connection));
    let allow = Arc::new(AllowList::default());
    allow.set(allowing(port));
    let worker =
        spawn(Arc::clone(&connection), Arc::clone(&shared), allow).expect("a thread starts");
    wait_until(&shared, |state| state.last_error.is_some());

    let closing = Instant::now();
    shared.close();
    worker.join().expect("the worker ends");

    assert!(
        closing.elapsed() < Duration::from_secs(2),
        "the worker took {:?} to end",
        closing.elapsed()
    );
}

/// Specification 51 §3 item 2: a change of `[runtime.sockets]` applies from the next attempt on,
/// and the connection that is open stays open. Catches a worker that closes at once on a change,
/// which would take the program's values away for a list edit that still allows the CPU, and one
/// that never asks the list again, which would go on reaching a CPU that the list no longer allows.
#[test]
fn a_change_of_the_list_applies_from_the_next_attempt() {
    let cpu = FakeCpu::start(Behaviour::default());
    let port = cpu.port();
    let connection = connection(port, 100);
    let shared = Arc::new(Shared::new(&connection));
    let allow = Arc::new(AllowList::default());
    allow.set(allowing(port));
    let worker = spawn(
        Arc::clone(&connection),
        Arc::clone(&shared),
        Arc::clone(&allow),
    )
    .expect("a thread starts");
    wait_until(&shared, |state| state.opened.is_some());

    allow.set(SocketAllowList::default());
    std::thread::sleep(Duration::from_millis(300));
    assert!(
        shared.lock().opened.is_some(),
        "the open connection stays open"
    );
    assert_eq!(cpu.connections(), 1);

    cpu.drop_connections();
    wait_until(&shared, |state| {
        state
            .last_error
            .as_ref()
            .is_some_and(|failure| failure.cause() == Cause::NotAllowed)
    });
    shared.close();
    worker.join().expect("the worker ends");

    assert_eq!(
        cpu.connections(),
        1,
        "the worker did not reach the CPU again after the list took it away"
    );
}
