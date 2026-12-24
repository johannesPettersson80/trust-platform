//! A connection's worker against a CPU stand-in on 127.0.0.1 (specification 51 §3 item 2 and §5
//! item 7): how fast it ends, and what it does with a change of the list while it is connected.
//! Each test names the wrong behaviour it would catch.

use trust_runtime_core::sockets::ConnectEntry;
use trust_s7::address::Address;
use trust_s7::Cause;

use super::super::blocks::Order;
use super::super::bridge::{Binding, Bridge};
use super::super::config::parse_s7_toml;
use super::super::fake::{Behaviour, FakeCpu, Seen, DATA_BLOCK, FLAGS};
use super::super::shared::{LinkKind, Quality, State};
use super::*;
use crate::runtime::{BoundGlobal, NamedGlobals};
use crate::value::Value;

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

/// The connection to `127.0.0.1:port` as it is right after somebody added the PLC.
fn without_points(port: u16) -> Arc<S7Connection> {
    let text = format!(
        "[[connections]]\nname = \"press1\"\nhost = \"127.0.0.1\"\nport = {port}\nslot = 1\n\
         timeout_ms = 500\nretry_ms = 60000\npoints = []\n"
    );
    let mut file = parse_s7_toml(&text).expect("the file is valid");
    Arc::new(file.connections.remove(0))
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
    // Nothing listens on this port, which the test holds to its end, so the first attempt is
    // refused at once and the worker waits for a minute.
    let refused = trust_test_support::refused_loopback_port();
    let port = refused.port();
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

/// Specification 51 §5 item 2: a connection without read points asks the CPU for one byte of its
/// flags every second, so that a CPU that is gone shows there too, and an answer that refuses the
/// read keeps the connection. Catches a PLC that was added without variables, or whose variables
/// are only written, and that stays `Connected` after it was switched off.
#[test]
fn a_connection_without_read_points_sees_that_the_cpu_is_gone() {
    let cpu = FakeCpu::start(Behaviour {
        header_error: Some((0x81, 0x04)),
        ..Behaviour::default()
    });
    let port = cpu.port();
    let connection = without_points(port);
    let shared = Arc::new(Shared::new(&connection));
    let allow = Arc::new(AllowList::default());
    allow.set(allowing(port));
    let worker =
        spawn(Arc::clone(&connection), Arc::clone(&shared), allow).expect("a thread starts");
    let asked = || {
        let flags = Seen::Read(vec![(FLAGS, 0, 0, 1)]);
        cpu.seen().into_iter().filter(|seen| *seen == flags).count()
    };
    wait_until(&shared, |_| asked() == 2);
    assert!(shared.lock().opened.is_some(), "a refusal is an answer");
    assert_eq!(cpu.connections(), 1);

    let lost = Instant::now();
    cpu.drop_connections();
    wait_until(&shared, |state| state.opened.is_none());
    assert!(lost.elapsed() < Duration::from_secs(3));
    shared.close();
    worker.join().expect("the worker ends");
}

/// Specification 51 §5 requires the latest write on every connection. A restart with no reads
/// and no new writes catches a worker that leaves DB10.DBD4 at zero instead of restoring REAL 100.
#[test]
fn an_idle_write_point_restores_the_area_after_the_cpu_restarts() {
    let cpu = FakeCpu::start(Behaviour::default());
    cpu.set(DATA_BLOCK, 10, &[0; 8]);
    let mut connection = connection(cpu.port(), 100);
    Arc::make_mut(&mut connection).points[0].access = crate::s7::Access::Write;
    let shared = Arc::new(Shared::new(&connection));
    shared.lock().hand_over(0, vec![0x42, 0xC8, 0, 0]);
    let allow = Arc::new(AllowList::default());
    allow.set(allowing(cpu.port()));
    let worker = spawn(connection, Arc::clone(&shared), allow).expect("a thread starts");
    wait_until(&shared, |state| state.points[0].quality == Quality::Good);
    cpu.set(DATA_BLOCK, 10, &[0; 8]);
    cpu.drop_connections();
    wait_until(&shared, |state| {
        state.history.counts().connections >= 2 && state.points[0].quality == Quality::Good
    });
    shared.close();
    worker.join().expect("the worker ends");

    let state = shared.lock();
    assert_eq!(cpu.connections(), 2);
    assert_eq!(state.history.counts().requests, 2);
    assert!(matches!(
        state.last_error.as_ref().map(Failure::cause),
        Some(Cause::ClosedByPeer | Cause::ConnectionLost)
    ));
    assert_eq!(cpu.get(DATA_BLOCK, 10), [0, 0, 0, 0, 0x42, 0xC8, 0, 0]);
}

/// Specification 51 §5 item 4: the CPU restarts while the program is faulted. Catches a worker that gives it
/// the REAL 100 of before the fault at once, and a scan that changes nothing and leaves the CPU without it.
#[test]
fn a_cpu_that_connects_while_the_program_is_faulted_waits_for_a_scan() {
    let cpu = FakeCpu::start(Behaviour::default());
    cpu.set(DATA_BLOCK, 10, &[0; 8]);
    let mut connection = connection(cpu.port(), 100);
    Arc::make_mut(&mut connection).points[0].access = crate::s7::Access::Write;
    let shared = Arc::new(Shared::new(&connection));
    let speed = Binding {
        point: 0,
        ty: connection.points[0].ty,
        access: crate::s7::Access::Write,
        target: BoundGlobal("speed".into()),
        quality: None,
    };
    let mut bridge = Bridge::new(&connection, vec![speed], Arc::clone(&shared));
    let globals = NamedGlobals([("speed", Value::Real(100.0))].into());
    bridge.capture_outputs(&globals);
    let allow = Arc::new(AllowList::default());
    allow.set(allowing(cpu.port()));
    let worker = spawn(connection, Arc::clone(&shared), allow).expect("a thread starts");
    let good = |state: &State| state.points[0].quality == Quality::Good;
    wait_until(&shared, good);

    shared.lock().standstill.begins();
    cpu.set(DATA_BLOCK, 10, &[0; 8]);
    cpu.drop_connections();
    wait_until(&shared, |state| state.history.counts().connections >= 2);
    // Five of the worker's cycles.
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(cpu.get(DATA_BLOCK, 10), [0; 8]);
    assert_eq!(shared.lock().points[0].quality, Quality::Stale);

    bridge.capture_outputs(&globals);
    wait_until(&shared, good);
    assert_eq!(cpu.get(DATA_BLOCK, 10), [0, 0, 0, 0, 0x42, 0xC8, 0, 0]);
    shared.close();
    worker.join().expect("the worker ends");
}

/// Specification 51 §7 item 6 at the host, worked by hand. The CPU holds data block 10, and the
/// worker panics as it takes a block's request for 4 bytes at `DB10.DBB4`, so that it ends holding
/// the request and answering none; the runtime did not close the connection. When the scan finds
/// it (`worker_stopped`), the request ends with `Other` and `the connection's worker stopped`, the
/// link is `Failed` with the same latest error and its point is `Stale`, and the events are, in
/// this order, `connected` from the start, `request_failed` for the block `Main.Get` and `closed`
/// with the cause `Other`, since the connection was open. The next worker waits the retry, 600 ms,
/// before its first attempt: the stand-in sees no second connection for 200 ms, and the second
/// connection opens after at least 600 ms. Catches a request that never ends, which keeps its
/// block `Busy` for ever; a connection that stays `Connected` or a point that stays `Good` after
/// its worker is gone; a failure of another cause or text; and a replacement that connects at once
/// and would take the CPU's few connections one after the other if a defect stops it again.
#[test]
fn a_worker_that_stopped_fails_what_it_held_and_its_successor_waits_the_retry() {
    let cpu = FakeCpu::start(Behaviour::default());
    cpu.set(DATA_BLOCK, 10, &(0..16).collect::<Vec<u8>>());
    let port = cpu.port();
    let connection = connection(port, 600);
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

    shared.panic_on_next_request();
    let address: Address = "DB10.DBB4".parse().expect("an address");
    let id = shared.lock().blocks.add("Main.Get", address, Order::Get(4));
    shared.notify();
    let started = Instant::now();
    while !worker.is_finished() {
        assert!(started.elapsed() < WAIT, "the worker panics on the request");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(worker.join().is_err(), "the worker ended by a panic");
    assert!(
        !shared.stopping(),
        "the runtime did not close the connection"
    );
    assert!(
        shared.lock().blocks.outcome(id).is_none(),
        "the stopped worker answered nothing"
    );

    let now = shared.now_ms();
    shared.lock().worker_stopped(now, connection.retry());
    {
        let mut state = shared.lock();
        let failure = state
            .blocks
            .outcome(id)
            .expect("the request ended")
            .expect_err("it failed");
        assert_eq!(failure.cause(), Cause::Other);
        assert_eq!(failure.text(), "the connection's worker stopped");
        assert_eq!(state.link(), LinkKind::Failed);
        assert!(state.opened.is_none());
        assert_eq!(state.points[0].quality, Quality::Stale);
        let latest = state.last_error.clone().expect("a latest error");
        assert_eq!(latest.cause(), Cause::Other);
        assert_eq!(latest.text(), "the connection's worker stopped");
        let records = state.take_records(now);
        let events: Vec<_> = records.iter().map(|record| record.event).collect();
        assert_eq!(events, ["connected", "request_failed", "closed"]);
        assert_eq!(records[1].block.as_deref(), Some("Main.Get"));
        assert_eq!(records[1].address.as_deref(), Some("DB10.DBB4"));
        assert_eq!(records[1].error, Some("Other"));
        assert_eq!(records[2].error, Some("Other"));
        assert_eq!(
            records[2].text.as_deref(),
            Some("the connection's worker stopped")
        );
    }

    let before = Instant::now();
    let successor = respawn(
        Arc::clone(&connection),
        Arc::clone(&shared),
        Arc::clone(&allow),
    )
    .expect("a thread starts");
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(cpu.connections(), 1, "no attempt before the retry");
    wait_until(&shared, |state| state.opened.is_some());
    assert!(
        before.elapsed() >= Duration::from_millis(600),
        "the first attempt came after {:?}, not after the retry",
        before.elapsed()
    );
    assert_eq!(cpu.connections(), 2);
    shared.close();
    successor.join().expect("the worker ends");
}
