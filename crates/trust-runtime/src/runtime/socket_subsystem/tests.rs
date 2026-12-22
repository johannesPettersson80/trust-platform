//! The timing a block's inputs give its attempts and its connections (specification 49 §4 item 1,
//! §8 item 6), a replay, which has no network (§11), and the turn a block's diagnosis takes (§8
//! item 4).

mod arrivals;
mod recording;
mod recording_udp;
mod topology;

use std::net::TcpListener;
use std::time::Duration;

use smol_str::SmolStr;
use trust_runtime_core::sockets::{ConnectEntry, SocketAllowList};
use trust_runtime_services::trace::requests::{RecordRequest, TraceName, TraceState, Until};

use super::{timing, Times};
use crate::harness::TestHarness;
use crate::value::Duration as PlcTime;
use crate::RestartMode;

const ALARM: &str = include_str!("../../../../../libraries/alarm/src/alarm.st");
const COMM: &str = include_str!("../../../../../libraries/comm/src/comm.st");

/// A block's times in milliseconds, its `KeepAlive` the default 30 s.
fn block_times(timeout_ms: i64, retry_ms: i64) -> Times {
    Times {
        timeout: PlcTime::from_millis(timeout_ms),
        retry: PlcTime::from_millis(retry_ms),
        keep_alive: PlcTime::from_millis(30_000),
    }
}

/// The `Timeout` and `RetryTime` attempts take from the block's `Timeout` and `RetryTime`.
fn times(timeout_ms: i64, retry_ms: i64) -> (Duration, Duration) {
    let timing = timing(block_times(timeout_ms, retry_ms));
    (timing.timeout, timing.retry)
}

#[test]
fn timeout_counts_as_at_least_1_ms_and_retry_time_as_at_least_100_ms() {
    // Specification 49 §4 item 1: a `Timeout` below 1 ms counts as 1 ms, and a `RetryTime` below
    // 100 ms as 100 ms; longer times count as they are. Catches a block whose attempts fail at
    // once trying more than ten times a second, an attempt given no time at all, and a floor that
    // shortens or lengthens a longer time.
    let (millisecond, floor) = (Duration::from_millis(1), Duration::from_millis(100));
    assert_eq!(times(0, 0), (millisecond, floor));
    assert_eq!(times(-5_000, -5_000), (millisecond, floor));
    assert_eq!(times(1, 99), (millisecond, floor));
    assert_eq!(
        times(2, 101),
        (Duration::from_millis(2), Duration::from_millis(101))
    );
    assert_eq!(
        times(5_000, 30_000),
        (Duration::from_secs(5), Duration::from_secs(30))
    );
}

#[test]
fn a_missing_answers_text_gives_the_blocks_timeout() {
    // Specification 49 §7: `no answer from <host>:<port> within <Timeout>`, the block's `Timeout`
    // as a `TIME` literal. Catches the text of another unit or of the floor of §4 item 1.
    let timing = timing(block_times(300, 5_000));
    assert_eq!(timing.timeout_text, "T#300ms");
}

#[test]
fn keep_alive_counts_in_whole_seconds_rounded_up_and_none_at_0_s() {
    // Specification 49 §8 item 6: `KeepAlive` is counted in whole seconds, rounded up, at most
    // 32,767 s; `T#0s`, or a negative time, sends no probes. Worked by hand: T#30s is 30 s,
    // T#1500ms 2 s, T#1ms 1 s, T#10h (36,000 s) 32,767 s, and T#0s and T#-5s none. Catches a time
    // cut down to whole seconds (T#1500ms as 1 s, T#1ms as none), a value Linux refuses past
    // 32,767 s, and probes at 0 s.
    let keep_alive = |millis: i64| {
        timing(Times {
            keep_alive: PlcTime::from_millis(millis),
            ..block_times(5_000, 5_000)
        })
        .keep_alive
    };
    let seconds = |seconds: u64| Some(Duration::from_secs(seconds));
    assert_eq!(keep_alive(30_000), seconds(30));
    assert_eq!(keep_alive(1_500), seconds(2));
    assert_eq!(keep_alive(1), seconds(1));
    assert_eq!(keep_alive(36_000_000), seconds(32_767));
    assert_eq!(keep_alive(0), None);
    assert_eq!(keep_alive(-5_000), None);
}

/// A program whose client connects to `port` of this computer from its first call, in a task of
/// 10 ms.
fn connecting_program(port: u16) -> String {
    format!(
        "
PROGRAM Main
VAR
    c : Comm.TcpClient;
    rx : ARRAY[0..15] OF BYTE;
    tx : ARRAY[0..15] OF BYTE;
END_VAR
    c(Enable := TRUE, Host := '127.0.0.1', Port := {port}, RxBuffer := rx, TxBuffer := tx);
END_PROGRAM
CONFIGURATION Plant
RESOURCE Probe ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM P1 WITH Fast : Main;
END_RESOURCE
END_CONFIGURATION
"
    )
}

#[test]
fn a_replay_connects_to_nothing() {
    // Specification 49 §11: a replay has no network. The recording's runtime allows the block
    // nothing, so it connects nowhere; the replay's runtime allows the port of a listener the test
    // holds, and the replayed cycles call the block, which a runtime that ran its blocks in a
    // replay would connect there within milliseconds. Catches a replay that reaches the network.
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let program = connecting_program(port);
    let sources = [ALARM, COMM, program.as_str()];

    let mut recorder = TestHarness::from_sources(&sources).unwrap();
    recorder.cycle();
    let traces = crate::runtime::new_traces();
    let request = RecordRequest {
        until: Until::Cycles(2),
        task: None,
    };
    recorder
        .runtime_mut()
        .start_trace(&request, (&SmolStr::new("hmi"), "test"), &traces)
        .unwrap();
    for _ in 0..2 {
        recorder.advance_time(PlcTime::from_millis(10));
        recorder.cycle();
    }
    let file = {
        let slot = crate::runtime::lock_traces(&traces);
        let TraceState::Ended { bytes, .. } = slot.state(TraceName::Id(1)) else {
            panic!("the recording of 2 cycles has ended");
        };
        let mut file = vec![0; bytes];
        assert_eq!(slot.part(TraceName::Id(1), 0, &mut file), Some(bytes));
        file
    };

    let mut replayer = TestHarness::from_sources(&sources).unwrap();
    let allowed = format!("127.0.0.1:{port}").parse::<ConnectEntry>().unwrap();
    replayer
        .runtime_mut()
        .set_socket_allow_list(SocketAllowList::new(vec![allowed], Vec::new()));
    let report = replayer.runtime_mut().replay_trace(&file).unwrap();
    assert_eq!(report.cycles, 2, "{report:?}");
    std::thread::sleep(Duration::from_millis(500));
    assert!(listener.accept().is_err(), "the replay connected");
}

#[test]
fn the_turn_a_diagnosis_takes_is_the_one_the_blocks_connection_takes() {
    // Specification 49 §8 item 4: the block's next attempt waits while its diagnosis runs. The
    // diagnosis takes the turn that the traffic store gives for the block's link; while the test
    // holds it, the scan that starts the client's attempt to a listener of this computer makes no
    // connection within 300 ms, 30 times the task's interval; once it is let go, the client
    // connects. Catches a block whose connections take a turn of their own, beside which a
    // diagnosis would test while the block attempts.
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let program = connecting_program(port);
    let mut harness = TestHarness::from_sources(&[ALARM, COMM, program.as_str()]).unwrap();
    let allowed = format!("127.0.0.1:{port}").parse::<ConnectEntry>().unwrap();
    harness
        .runtime_mut()
        .set_socket_allow_list(SocketAllowList::new(vec![allowed], Vec::new()));
    let store = crate::runtime::new_traffic();
    harness.runtime_mut().set_socket_traffic(store.clone());
    // The first scan finds the block, before the program calls it.
    harness.cycle();
    let turn = store.turn("tcp:P1.c").expect("the client's turn");
    let testing = turn.test();
    harness.cycle();
    std::thread::sleep(Duration::from_millis(300));
    assert!(
        listener.accept().is_err(),
        "no attempt while the diagnosis runs"
    );
    drop(testing);
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while listener.accept().is_err() {
        assert!(std::time::Instant::now() < deadline, "the client connects");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_block_found_again_after_a_restart_waits_for_the_diagnosis_that_still_runs() {
    // Specification 49 §8 item 4: the block's attempts never overlap its diagnosis, also when the
    // resource restarts while the diagnosis runs. The test holds the turn the traffic store gave
    // for the client's link, as a diagnosis that tests the port does, and restarts the resource,
    // which closes the client and forgets it; the first scan after it finds the client again and
    // the second starts its attempt to a listener of this computer, which makes no connection
    // within 300 ms, 30 times the task's interval; once the diagnosis ends, the client connects.
    // Catches a block found again with a new turn, whose connection would open beside the
    // diagnosis's test connection.
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let program = connecting_program(port);
    let mut harness = TestHarness::from_sources(&[ALARM, COMM, program.as_str()]).unwrap();
    let allowed = format!("127.0.0.1:{port}").parse::<ConnectEntry>().unwrap();
    harness
        .runtime_mut()
        .set_socket_allow_list(SocketAllowList::new(vec![allowed], Vec::new()));
    let store = crate::runtime::new_traffic();
    harness.runtime_mut().set_socket_traffic(store.clone());
    harness.cycle();
    let turn = store.turn("tcp:P1.c").expect("the client's turn");
    let testing = turn.test();
    harness.runtime_mut().restart(RestartMode::Warm).unwrap();
    harness.cycle();
    harness.cycle();
    std::thread::sleep(Duration::from_millis(300));
    assert!(
        listener.accept().is_err(),
        "no attempt while the diagnosis runs"
    );
    drop(testing);
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while listener.accept().is_err() {
        assert!(std::time::Instant::now() < deadline, "the client connects");
        std::thread::sleep(Duration::from_millis(5));
    }
}
