//! A block's turn on the network (specification 49 §8 item 4), worked by hand from the item's
//! words: a diagnosis waits for the block's attempt, the block's next attempt waits for the
//! diagnosis, two diagnoses of one block run one after the other, and a diagnosis sees the
//! block's open connection. Each test names the wrong behaviour it catches.

use std::future::Future;
use std::net::SocketAddrV4;
use std::sync::{mpsc, Arc};
use std::time::Duration;

use tokio::runtime::Runtime;
use tokio::sync::oneshot;
use tokio::time::timeout;

use super::super::traffic::utc_us;
use super::{Attempt, Turn};

/// Long enough for a step that must not come to have come, had it come.
const NOT_YET: Duration = Duration::from_millis(200);
/// Long enough for a step that must come.
const SOON: Duration = Duration::from_secs(5);

/// The address and since when of an open connection, as a diagnosis finds it.
type Open = Option<(SocketAddrV4, u64)>;

fn runtime() -> Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("a runtime")
}

fn address(text: &str) -> SocketAddrV4 {
    text.parse().expect("an address and a port")
}

/// What `future` gives on `runtime` before `time` passes; none once it passed. The timer is made
/// on the runtime, which drives it.
fn within<T>(runtime: &Runtime, time: Duration, future: impl Future<Output = T>) -> Option<T> {
    runtime.block_on(async { timeout(time, future).await.ok() })
}

/// An attempt of the block's connection, which starts at once while no diagnosis runs.
fn attempt<'a>(runtime: &Runtime, turn: &'a Turn) -> Attempt<'a> {
    within(runtime, SOON, turn.attempt()).expect("an attempt starts while no diagnosis runs")
}

/// A diagnosis of the block on a thread of its own, as a control client's runs: it gives the
/// open connection it found as it starts, and ends once the sender is dropped.
fn diagnosis(turn: &Arc<Turn>) -> (mpsc::Receiver<Open>, mpsc::Sender<()>) {
    let (started, starts) = mpsc::channel();
    let (end, ends) = mpsc::channel::<()>();
    let turn = Arc::clone(turn);
    std::thread::spawn(move || {
        let testing = turn.test();
        let _ = started.send(testing.open());
        let _ = ends.recv();
        drop(testing);
    });
    (starts, end)
}

/// The open connection a diagnosis that starts within [`SOON`] finds; it ends at once.
fn diagnosed(turn: &Arc<Turn>) -> Open {
    let (starts, _end) = diagnosis(turn);
    starts.recv_timeout(SOON).expect("the diagnosis starts")
}

/// Catches a test connection made while the block's attempt runs, an attempt made while the
/// diagnosis tests, either of which a device that serves one connection at a time could refuse
/// or answer by dropping the other, and an attempt that waited for a diagnosis and is never woken
/// when it ends.
#[test]
fn a_diagnosis_waits_for_the_blocks_attempt_whose_next_attempt_waits_for_the_diagnosis() {
    let runtime = runtime();
    let turn = Arc::new(Turn::default());
    let running = attempt(&runtime, &turn);
    let (starts, end) = diagnosis(&turn);
    assert!(
        starts.recv_timeout(NOT_YET).is_err(),
        "the diagnosis waits while the attempt runs"
    );
    drop(running);
    assert_eq!(
        starts.recv_timeout(SOON),
        Ok(None),
        "the diagnosis starts once the attempt failed, with no connection open"
    );

    let (began, mut begins) = oneshot::channel();
    let next = Arc::clone(&turn);
    runtime.spawn(async move {
        let _attempt = next.attempt().await;
        let _ = began.send(());
    });
    assert!(
        within(&runtime, NOT_YET, &mut begins).is_none(),
        "the next attempt waits while the diagnosis runs"
    );
    drop(end);
    within(&runtime, SOON, begins)
        .expect("the next attempt starts once the diagnosis ended")
        .expect("the attempt's task ran");
}

/// Catches two diagnoses of one block run at once, whose test connections a device that serves
/// one connection at a time could refuse, and the block's attempt let through by the first one's
/// end while the second still tests.
#[test]
fn two_diagnoses_of_one_block_run_one_after_the_other() {
    let turn = Arc::new(Turn::default());
    let (first, end_first) = diagnosis(&turn);
    assert_eq!(first.recv_timeout(SOON), Ok(None), "the first starts");
    let (second, end_second) = diagnosis(&turn);
    assert!(
        second.recv_timeout(NOT_YET).is_err(),
        "the second waits while the first runs"
    );
    drop(end_first);
    assert_eq!(
        second.recv_timeout(SOON),
        Ok(None),
        "the second starts once the first ended"
    );
    drop(end_second);
}

/// A connection the scan closed may still end its attempt, or its open connection, as the
/// block's next one starts. Catches the end of the closed one taken for the end of every one: a
/// diagnosis would then test beside the block's attempt that still runs, or beside its open
/// connection.
#[test]
fn the_end_of_a_closed_connection_leaves_the_blocks_next_attempt_and_connection() {
    let runtime = runtime();
    let turn = Arc::new(Turn::default());
    let closed = attempt(&runtime, &turn);
    let next = attempt(&runtime, &turn);
    let (starts, end) = diagnosis(&turn);
    drop(closed);
    assert!(
        starts.recv_timeout(NOT_YET).is_err(),
        "the diagnosis waits while the next attempt runs"
    );
    drop(next);
    assert_eq!(starts.recv_timeout(SOON), Ok(None));
    drop(end);

    let before = utc_us();
    let closed = attempt(&runtime, &turn).opened(address("10.0.1.7:102"));
    let next = attempt(&runtime, &turn).opened(address("10.0.1.8:102"));
    let after = utc_us();
    let (reached, since) = diagnosed(&turn).expect("an open connection");
    assert_eq!(reached, address("10.0.1.8:102"), "the latest one");
    assert!(
        (before..=after).contains(&since),
        "{since} is when it opened, between {before} and {after}"
    );
    drop(closed);
    assert_eq!(
        diagnosed(&turn).map(|(reached, _)| reached),
        Some(address("10.0.1.8:102")),
        "the next connection stays open"
    );
    drop(next);
    assert_eq!(diagnosed(&turn), None, "no connection is open");
}
