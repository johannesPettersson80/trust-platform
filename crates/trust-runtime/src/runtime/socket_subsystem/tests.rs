//! The timing a block's inputs give its attempts (specification 49 §4 item 1), and a replay, which
//! has no network (§11).

use std::net::TcpListener;
use std::time::Duration;

use smol_str::SmolStr;
use trust_runtime_core::sockets::{ConnectEntry, SocketAllowList};
use trust_runtime_services::trace::requests::{RecordRequest, TraceName, TraceState, Until};

use super::timing;
use crate::harness::TestHarness;
use crate::value::Duration as PlcTime;

const ALARM: &str = include_str!("../../../../../libraries/alarm/src/alarm.st");
const COMM: &str = include_str!("../../../../../libraries/comm/src/comm.st");

/// The `Timeout` and `RetryTime` attempts take from the block's `Timeout` and `RetryTime`.
fn times(timeout_ms: i64, retry_ms: i64) -> (Duration, Duration) {
    let timing = timing((
        PlcTime::from_millis(timeout_ms),
        PlcTime::from_millis(retry_ms),
    ));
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
    let timing = timing((PlcTime::from_millis(300), PlcTime::from_millis(5_000)));
    assert_eq!(timing.timeout_text, "T#300ms");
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
