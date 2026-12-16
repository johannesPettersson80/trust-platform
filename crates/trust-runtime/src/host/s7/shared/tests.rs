//! The state a connection's worker and the scan share, against specification 51 §5 and §9.

use std::time::Duration;

use trust_runtime_core::sockets::traffic::Direction;
use trust_s7::Cause;

use super::super::config::parse_s7_toml;
use super::*;

fn connection() -> S7Connection {
    let text = r#"
[[connections]]
name = "press1"
host = "10.0.1.7"
slot = 1

[[connections.points]]
var = "speed"
address = "DB10.DBD4"
type = "REAL"

[[connections.points]]
var = "setpoint"
address = "DB10.DBD8"
type = "REAL"
access = "write"
"#;
    parse_s7_toml(text).unwrap().connections.remove(0)
}

fn ends() -> Ends {
    Ends {
        local: Some("10.0.1.20:51000".parse().unwrap()),
        peer: "10.0.1.7:102".parse().unwrap(),
    }
}

fn piece(direction: Direction, len: usize) -> Piece {
    Piece {
        direction,
        time_us: 7,
        bytes: vec![0; len],
    }
}

/// §5 item 4: after each new connection every write point is written once with the latest value, so
/// the CPU holds what the program holds; a write point whose program never handed a value over has
/// none to write. Catches a reconnect that leaves the CPU with its old value, and a write of
/// zeros for a global that was never set.
#[test]
fn a_new_connection_writes_every_write_point_that_has_a_value() {
    let connection = connection();
    let shared = Shared::new(&connection);
    let mut state = shared.lock();
    state.hand_over(1, vec![0x42, 0xC8, 0, 0]);
    state.points[1].dirty = false;
    state.opened(10, ends(), 480);
    assert_eq!(state.phase, Phase::Open);
    assert!(state.points[1].dirty);
    assert!(!state.points[0].dirty);
    assert_eq!(state.opened.unwrap().pdu, 480);
}

/// A value handed over while another is being written is not lost: the worker clears `dirty` only
/// for the version it wrote, so the newer value is written next (§5 item 4, the latest value
/// wins).
#[test]
fn a_newer_value_stays_to_be_written() {
    let connection = connection();
    let shared = Shared::new(&connection);
    let mut state = shared.lock();
    state.hand_over(1, vec![1, 0, 0, 0]);
    let written = state.points[1].version;
    state.hand_over(1, vec![2, 0, 0, 0]);
    state.written(5, 1, written, &connection.points);
    assert!(
        state.points[1].dirty,
        "the newer value is still to be written"
    );
    assert_eq!(state.points[1].latest.as_deref(), Some(&[2, 0, 0, 0][..]));
    let newer = state.points[1].version;
    state.written(6, 1, newer, &connection.points);
    assert!(!state.points[1].dirty);
    assert_eq!(state.points[1].quality, Quality::Good);
}

/// What the worker takes to write next: the place, the version and the bytes of each dirty write
/// point, as `write_handed_over` reads them.
fn to_write(state: &State) -> Vec<(usize, u64, Vec<u8>)> {
    state
        .points
        .iter()
        .enumerate()
        .filter(|(_, point)| point.dirty)
        .filter_map(|(index, point)| Some((index, point.version, point.latest.clone()?)))
        .collect()
}

/// A value handed over while an older one is being written is not lost when the CPU refuses the
/// older one: the refusal clears `dirty` only for the version it carried, as a success does, so the
/// newer value is written next (§5 item 4, the latest value wins). Catches a refusal that clears
/// `dirty` whatever version it carried: the scan hands a value over once and never again until the
/// global changes, so the newer value would not be tried until then or until the connection opens
/// anew, and the CPU would keep the value before it. The worker takes A, version 1; the program
/// hands over B, version 2; the CPU refuses A: the point is `Error` and stays `dirty` with B, and the
/// next write carries version 2 and B. The CPU refuses B too, and nothing newer came: `dirty` clears,
/// as it does for a refusal of the latest value, so that B is not tried again.
#[test]
fn older_write_refusal_keeps_newer_value_pending() {
    let connection = connection();
    let shared = Shared::new(&connection);
    let mut state = shared.lock();
    state.hand_over(1, vec![1, 0, 0, 0]);
    assert_eq!(
        to_write(&state),
        [(1, 1, vec![1, 0, 0, 0])],
        "value A, version 1"
    );
    state.hand_over(1, vec![2, 0, 0, 0]);
    let refusal = Failure::item(0x03, "DB10.DBD8", Some("setpoint"));
    state.refused(20, 1, 1, &connection.points[1], refusal.clone());
    assert_eq!(state.points[1].quality, Quality::Error, "the CPU refused A");
    assert_eq!(
        to_write(&state),
        [(1, 2, vec![2, 0, 0, 0])],
        "value B, version 2, is still to be written"
    );
    state.refused(30, 1, 2, &connection.points[1], refusal);
    assert!(to_write(&state).is_empty(), "B is not tried again");
}

/// §5 item 5: a read point is `Good` while its last good answer is no older than `cycle_ms` plus
/// `timeout_ms`, here 100 + 5,000 ms, and `Stale` after; it shows its bytes only while `Good`. The
/// limit itself is still `Good`, so that an answer that comes just in time is not lost.
#[test]
fn a_read_point_goes_stale_after_cycle_plus_timeout() {
    let connection = connection();
    let shared = Shared::new(&connection);
    let mut state = shared.lock();
    state.opened(0, ends(), 480);
    let mut answers = BTreeMap::new();
    answers.insert(0, Ok(vec![0x42, 0xC8, 0, 0]));
    state.read_answers(1_000, &connection.points, answers);
    let limit = Duration::from_millis(5_100);
    let good = state.reading(0, 6_100, limit);
    assert_eq!(good.quality, Quality::Good);
    assert_eq!(good.bytes.as_deref(), Some(&[0x42, 0xC8, 0, 0][..]));
    let stale = state.reading(0, 6_101, limit);
    assert_eq!(stale.quality, Quality::Stale);
    assert_eq!(stale.bytes, None);
}

/// Before the first answer a point is `Stale`, and a connection that ends makes every point
/// `Stale` again, with the connection's cause as its latest error, which the connection keeps
/// after it opens again (§5 item 5, §7 item 5, §9).
#[test]
fn an_ended_connection_makes_every_point_stale_and_keeps_its_error() {
    let connection = connection();
    let shared = Shared::new(&connection);
    let mut state = shared.lock();
    assert_eq!(
        state.reading(0, 0, Duration::from_secs(5)).quality,
        Quality::Stale
    );
    state.opened(0, ends(), 480);
    let mut answers = BTreeMap::new();
    answers.insert(0, Ok(vec![0, 0, 0, 0]));
    state.read_answers(10, &connection.points, answers);
    assert_eq!(state.points[0].quality, Quality::Good);
    state.ended(
        20,
        Failure::new(Cause::PeerSilent, "silent"),
        Duration::from_secs(5),
    );
    assert_eq!(state.phase, Phase::Failed);
    assert_eq!(state.points[0].quality, Quality::Stale);
    assert_eq!(state.next_attempt_ms, Some(5_020));
    assert_eq!(
        state.last_error.as_ref().unwrap().cause(),
        Cause::PeerSilent
    );
    state.opened(6_000, ends(), 480);
    assert_eq!(
        state.last_error.as_ref().unwrap().cause(),
        Cause::PeerSilent,
        "the latest error stays after the connection opens again"
    );
}

/// A refused point is `Error` and counts as a failed point; its cause becomes the connection's
/// latest error (§7 item 5); a refused write is not tried again until the program hands over
/// another value; a point answered again is `Good`.
#[test]
fn a_refused_point_is_error_until_the_cpu_answers_it_again() {
    let connection = connection();
    let shared = Shared::new(&connection);
    let mut state = shared.lock();
    state.opened(0, ends(), 480);
    let mut answers = BTreeMap::new();
    answers.insert(0, Err(Failure::item(0x05, "DB10.DBD4", Some("speed"))));
    state.read_answers(10, &connection.points, answers);
    assert_eq!(state.points[0].quality, Quality::Error);
    assert_eq!(state.failed_points(), 1);
    assert_eq!(
        state.last_error.as_ref().unwrap().cause(),
        Cause::AddressOutOfRange
    );
    state.hand_over(1, vec![0; 4]);
    state.refused(
        20,
        1,
        1,
        &connection.points[1],
        Failure::item(0x03, "DB10.DBD8", Some("setpoint")),
    );
    assert!(!state.points[1].dirty);
    assert_eq!(state.failed_points(), 2);
    let mut answers = BTreeMap::new();
    answers.insert(0, Ok(vec![0, 0, 0, 1]));
    state.read_answers(30, &connection.points, answers);
    assert_eq!(state.points[0].quality, Quality::Good);
    assert_eq!(state.failed_points(), 1);
    state.hand_over(1, vec![1; 4]);
    assert!(state.points[1].dirty);
}

/// The packets are counted by direction into what the open connection carried, kept for the scan
/// and held to a bound so that a scan that never takes them does not fill the memory.
#[test]
fn the_packets_are_counted_and_the_kept_ones_are_bounded() {
    let connection = connection();
    let shared = Shared::new(&connection);
    let mut state = shared.lock();
    state.account(vec![piece(Direction::Out, 22), piece(Direction::In, 22)]);
    state.account(vec![piece(Direction::Out, 25)]);
    assert_eq!(state.carried.bytes_out, 47);
    assert_eq!(state.carried.bytes_in, 22);
    assert_eq!(state.counts().bytes_out, 47);
    assert_eq!(state.pieces.len(), 3);
    state.account(vec![piece(Direction::In, 1); MOST_PIECES + 10]);
    assert_eq!(state.pieces.len(), MOST_PIECES);
}

/// The link's clock only goes forward and starts near 0.
#[test]
fn the_clock_starts_at_zero_and_goes_forward() {
    let shared = Shared::new(&connection());
    let first = shared.now_ms();
    assert!(first < 1_000);
    std::thread::sleep(Duration::from_millis(5));
    assert!(shared.now_ms() > first);
}
