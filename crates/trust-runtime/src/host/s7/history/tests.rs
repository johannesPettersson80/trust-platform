//! The events of a connection's link as specification 51 §8 item 2 gives them, and its summary as §9
//! words it.

use trust_runtime_core::sockets::client::{Carried, Ends};
use trust_runtime_core::sockets::traffic::Direction;
use trust_s7::Cause;

use super::*;

fn ends() -> Ends {
    Ends {
        local: Some("10.0.1.20:51000".parse().unwrap()),
        peer: "10.0.1.7:102".parse().unwrap(),
    }
}

fn history() -> History {
    History::new("s7:press1".to_string(), "10.0.1.7", 102, 0)
}

fn failure(cause: Cause) -> Failure {
    Failure::new(cause, "text")
}

fn events(records: &[S7Record]) -> Vec<&'static str> {
    records.iter().map(|record| record.event).collect()
}

/// A connection that opens after failed attempts records how many failed and how long it was down:
/// three attempts from 1 s to 11 s, then opening at 16 s with the link down since the start, give
/// `attempts` 3 and `down_ms` 16,000, and the attempts of one cause are recorded once. Catches
/// an `attempts` counted from the wrong event, a `down_ms` from the first failure instead of the
/// link's going down, and a record for each attempt.
#[test]
fn a_connection_opening_after_failures_gives_its_attempts_and_down_time() {
    let mut history = history();
    for now in [1_000, 6_000, 11_000] {
        history.note(&Event::Failed(failure(Cause::Refused)), now);
    }
    history.note(&Event::Connected(ends(), 480), 16_000);
    let records = history.take(16_000);
    assert_eq!(events(&records), ["failed", "connected"]);
    let failed = &records[0];
    assert_eq!(failed.link, "s7:press1");
    assert_eq!(failed.peer, "10.0.1.7:102");
    assert_eq!(failed.error, Some("Refused"));
    assert_eq!(failed.attempts, Some(1));
    let connected = &records[1];
    assert_eq!(connected.local.as_deref(), Some("10.0.1.20:51000"));
    assert_eq!(connected.peer, "10.0.1.7:102");
    assert_eq!(connected.pdu, Some(480));
    assert_eq!(connected.attempts, Some(3));
    assert_eq!(connected.down_ms, Some(16_000));
    let counts = history.counts();
    assert_eq!((counts.failures, counts.connections), (3, 1));
}

/// A connection that opens without a failure before it gives neither `attempts` nor `down_ms`.
#[test]
fn a_connection_that_never_failed_gives_no_attempts() {
    let mut history = history();
    history.note(&Event::Connected(ends(), 960), 100);
    let records = history.take(100);
    assert_eq!((records[0].attempts, records[0].down_ms), (None, None));
}

/// A failed attempt of another cause is counted for the minute that follows the first, not
/// recorded at once, as every kind is (§8 item 2); at the wait's end it is recorded with the
/// attempts so far and `repeats` 1. Catches a second record at once, and a lost one.
#[test]
fn a_change_of_cause_waits_out_the_minute_of_its_kind() {
    let mut history = history();
    history.note(&Event::Failed(failure(Cause::Refused)), 0);
    history.note(&Event::Failed(failure(Cause::NoAnswer)), 5_000);
    assert_eq!(events(&history.take(5_000)), ["failed"]);
    assert!(history.take(59_999).is_empty());
    let records = history.take(60_000);
    assert_eq!(events(&records), ["failed"]);
    assert_eq!(records[0].error, Some("NoAnswer"));
    assert_eq!(records[0].attempts, Some(2));
    assert_eq!(records[0].repeats, Some(1));
}

/// A kind that repeats is recorded at once, counted for a minute and recorded with how many came,
/// and the wait doubles when the last of them came within a minute of its end: four requests at 0,
/// 10, 20 and 30 s leave the first and, at 60 s, the last with `repeats` 3; one at 70 s then waits
/// until 180 s, two minutes after the first wait ended, and is recorded with `repeats` 1; a
/// minute without one ends the doubling, so the next, at 200 s, is recorded at once.
#[test]
fn a_repeating_kind_is_counted_and_its_wait_doubles() {
    let mut history = history();
    let failed = |block: &str, now: u64, history: &mut History| {
        history.note(
            &Event::RequestFailed {
                block: block.to_string(),
                address: "DB1.DBB0".to_string(),
                failure: failure(Cause::NotPermitted),
            },
            now,
        );
    };
    for now in [0, 10_000, 20_000, 30_000] {
        failed("Main.Get", now, &mut history);
    }
    let first = history.take(30_000);
    assert_eq!(events(&first), ["request_failed"]);
    assert_eq!(first[0].block.as_deref(), Some("Main.Get"));
    assert_eq!(first[0].address.as_deref(), Some("DB1.DBB0"));
    assert_eq!(first[0].repeats, None);
    assert!(history.take(59_999).is_empty());
    let counted = history.take(60_000);
    assert_eq!(counted.len(), 1);
    assert_eq!(counted[0].repeats, Some(3));
    failed("Main.Get", 70_000, &mut history);
    assert!(history.take(179_999).is_empty());
    let again = history.take(180_000);
    assert_eq!(again.len(), 1);
    assert_eq!(again[0].repeats, Some(1));
    failed("Main.Get", 200_000, &mut history);
    let at_once = history.take(200_000);
    assert_eq!(at_once.len(), 1);
    assert_eq!(at_once[0].repeats, None);
}

/// §8 item 2's `point_failed`: recorded when the point's quality turns `Error` and when its cause
/// changes, not at each refused read; and again after the point was `Good` in between. The record
/// names the global and the address, and the text puts the global after the address (§7 item 3).
#[test]
fn a_point_is_recorded_when_it_fails_and_not_at_each_refused_read() {
    let mut history = history();
    let refused = || Event::PointFailed {
        point: "press1_speed".to_string(),
        address: "DB10.DBD4".to_string(),
        failure: Failure::item(0x05, "DB10.DBD4", Some("press1_speed")),
    };
    history.note(&refused(), 0);
    history.note(&refused(), 1_000);
    history.note(&refused(), 2_000);
    let records = history.take(2_000);
    assert_eq!(records.len(), 1);
    let record = &records[0];
    assert_eq!(record.event, "point_failed");
    assert_eq!(record.peer, "10.0.1.7:102");
    assert_eq!(record.point.as_deref(), Some("press1_speed"));
    assert_eq!(record.address.as_deref(), Some("DB10.DBD4"));
    assert_eq!(record.error, Some("AddressOutOfRange"));
    assert_eq!(
        record.text.as_deref(),
        Some("DB10.DBD4 (press1_speed): address out of range (item error 0x05)")
    );
    assert!(history.take(120_000).is_empty());
    history.note(&Event::PointGood("press1_speed".to_string()), 130_000);
    history.note(&refused(), 131_000);
    assert_eq!(events(&history.take(131_000)), ["point_failed"]);
}

/// An open connection that ends records `closed` with its cause, how long it was open and the
/// bytes each way (§8 item 2), and counts a failure; the link is then down from that time, so
/// the next opening gives `down_ms` from it.
#[test]
fn an_ended_connection_records_its_cause_time_and_bytes() {
    let mut history = history();
    history.note(&Event::Connected(ends(), 480), 1_000);
    history.note(
        &Event::Ended(
            failure(Cause::ConnectionLost),
            Carried {
                bytes_in: 1_200,
                bytes_out: 380,
            },
        ),
        9_000,
    );
    let records = history.take(9_000);
    assert_eq!(events(&records), ["connected", "closed"]);
    let closed = &records[1];
    assert_eq!(closed.error, Some("ConnectionLost"));
    assert_eq!(closed.open_ms, Some(8_000));
    assert_eq!(
        (closed.bytes_in, closed.bytes_out),
        (Some(1_200), Some(380))
    );
    assert_eq!(closed.peer, "10.0.1.7:102");
    assert_eq!(history.counts().failures, 1);
    // The link is down from the end, 9 s: an attempt that fails at 12 s and a connection that
    // opens at 20 s give `down_ms` 11,000 from it, and `attempts` 1. The second `connected` is the
    // second of its kind within the minute that the first began, so it is counted and recorded
    // with its wait's end.
    history.note(&Event::Failed(failure(Cause::Refused)), 12_000);
    history.note(&Event::Connected(ends(), 480), 20_000);
    assert_eq!(events(&history.take(20_000)), ["failed"]);
    let records = history.take(61_000);
    assert_eq!(events(&records), ["connected"]);
    assert_eq!(records[0].attempts, Some(1));
    assert_eq!(records[0].down_ms, Some(11_000));
    assert_eq!(records[0].repeats, Some(1));
}

/// §8 item 2: the points of a connection count apart. `press1_speed` refused at 0 s is recorded at
/// once, and so is `press1_setpoint` refused at 10 s, within the minute of the first, with its own
/// name; `press1_speed` refused again at 20 s with another cause is counted, and recorded with
/// `repeats` 1 when its minute ends, at 60 s, while nothing of `press1_setpoint` is due; that
/// point's own minute ended at 70 s with nothing counted, so its next refusal, at 80 s, is
/// recorded at once again. Catches one throttle for all the points, which would count the second
/// point's first refusal and hide its name for a minute, and a count that is lost with the point.
#[test]
fn the_points_of_a_connection_count_apart() {
    let mut history = history();
    let refused = |var: &str, code: u8| Event::PointFailed {
        point: var.to_string(),
        address: "DB10.DBD4".to_string(),
        failure: Failure::item(code, "DB10.DBD4", Some(var)),
    };
    history.note(&refused("press1_speed", 0x05), 0);
    history.note(&refused("press1_setpoint", 0x05), 10_000);
    let first = history.take(10_000);
    let points: Vec<_> = first.iter().map(|record| record.point.as_deref()).collect();
    assert_eq!(points, [Some("press1_speed"), Some("press1_setpoint")]);
    assert!(first.iter().all(|record| record.repeats.is_none()));

    history.note(&refused("press1_speed", 0x03), 20_000);
    assert!(history.take(59_999).is_empty());
    let counted = history.take(60_000);
    assert_eq!(counted.len(), 1);
    assert_eq!(counted[0].point.as_deref(), Some("press1_speed"));
    assert_eq!(counted[0].error, Some("AccessDenied"));
    assert_eq!(counted[0].repeats, Some(1));
    assert!(history.take(70_000).is_empty());

    history.note(&refused("press1_setpoint", 0x03), 80_000);
    let again = history.take(80_000);
    assert_eq!(again.len(), 1);
    assert_eq!(again[0].point.as_deref(), Some("press1_setpoint"));
    assert_eq!(again[0].repeats, None);
}

/// §8 item 2: the blocks of a connection count apart. A request of `Main.Get` that fails at 0 s is
/// recorded at once, the same block's at 10 s is counted, and `Main.Put`'s at 20 s, within the
/// minute of the first block, is recorded at once with its own path; at 60 s the first block's
/// counted request comes with `repeats` 1. Catches one throttle for all the blocks, which would
/// hide the second block's failure for a minute.
#[test]
fn the_blocks_of_a_connection_count_apart() {
    let mut history = history();
    let failed = |block: &str, now: u64, history: &mut History| {
        history.note(
            &Event::RequestFailed {
                block: block.to_string(),
                address: "DB1.DBB0".to_string(),
                failure: failure(Cause::NotPermitted),
            },
            now,
        );
    };
    failed("Main.Get", 0, &mut history);
    failed("Main.Get", 10_000, &mut history);
    failed("Main.Put", 20_000, &mut history);
    let first = history.take(20_000);
    let blocks: Vec<_> = first.iter().map(|record| record.block.as_deref()).collect();
    assert_eq!(blocks, [Some("Main.Get"), Some("Main.Put")]);
    assert!(history.take(59_999).is_empty());
    let counted = history.take(60_000);
    assert_eq!(counted.len(), 1);
    assert_eq!(counted[0].block.as_deref(), Some("Main.Get"));
    assert_eq!(counted[0].repeats, Some(1));
}

/// Closing the connection records the last event that each point and each block counted, each with
/// its `repeats`, and then `closed` (§8 item 2): two points refused twice and a block failed twice
/// within their minutes leave, after the events recorded at once, three records with `repeats` 1,
/// in the order of kind and name, and `closed` with the cause `None`. Catches a close that keeps
/// only the last counted event of a kind and loses the other points' and blocks'.
#[test]
fn finishing_records_what_each_point_and_block_counted() {
    let mut history = history();
    history.note(&Event::Connected(ends(), 480), 0);
    let refused = |var: &str, code: u8| Event::PointFailed {
        point: var.to_string(),
        address: "DB10.DBD4".to_string(),
        failure: Failure::item(code, "DB10.DBD4", Some(var)),
    };
    history.note(&refused("press1_speed", 0x05), 0);
    history.note(&refused("press1_speed", 0x03), 1_000);
    history.note(&refused("press1_setpoint", 0x05), 2_000);
    history.note(&refused("press1_setpoint", 0x03), 3_000);
    let failed = Event::RequestFailed {
        block: "Main.Get".to_string(),
        address: "DB1.DBB0".to_string(),
        failure: failure(Cause::NotPermitted),
    };
    history.note(&failed, 4_000);
    history.note(&failed, 5_000);
    assert_eq!(
        events(&history.take(5_000)),
        [
            "connected",
            "point_failed",
            "point_failed",
            "request_failed"
        ]
    );
    let records = history.finish(
        10_000,
        Carried {
            bytes_in: 1,
            bytes_out: 2,
        },
    );
    assert_eq!(
        events(&records),
        ["point_failed", "point_failed", "request_failed", "closed"]
    );
    assert_eq!(records[0].point.as_deref(), Some("press1_setpoint"));
    assert_eq!(records[1].point.as_deref(), Some("press1_speed"));
    assert_eq!(records[2].block.as_deref(), Some("Main.Get"));
    for counted in &records[..3] {
        assert_eq!(counted.repeats, Some(1), "{counted:?}");
    }
    assert_eq!(records[3].error, Some("None"));
    assert_eq!(records[3].repeats, None);
}

/// The program stopping closes an open connection with the cause `None` (§8 item 2) and gives the
/// last event of each kind that was counted; the link records nothing after it.
#[test]
fn finishing_closes_the_connection_with_no_cause_and_flushes_what_was_counted() {
    let mut history = history();
    history.note(&Event::Connected(ends(), 960), 0);
    let request = |now, history: &mut History| {
        history.note(
            &Event::RequestFailed {
                block: "Main.Put".to_string(),
                address: "DB2.DBB0".to_string(),
                failure: failure(Cause::AccessDenied),
            },
            now,
        );
    };
    for now in [0, 10_000, 20_000] {
        request(now, &mut history);
    }
    assert_eq!(
        events(&history.take(20_000)),
        ["connected", "request_failed"]
    );
    let records = history.finish(
        30_000,
        Carried {
            bytes_in: 5,
            bytes_out: 7,
        },
    );
    assert_eq!(events(&records), ["request_failed", "closed"]);
    assert_eq!(records[0].repeats, Some(2));
    let closed = &records[1];
    assert_eq!(closed.error, Some("None"));
    assert_eq!(closed.text, None);
    assert_eq!(closed.open_ms, Some(30_000));
    assert_eq!((closed.bytes_in, closed.bytes_out), (Some(5), Some(7)));
    assert!(history.finish(40_000, Carried::default()).is_empty());
}

/// Each way's bytes and the time bytes last went, the requests and the failures, from the start
/// (§8 item 7); nothing that went is no piece.
#[test]
fn the_counters_count_bytes_requests_and_when_bytes_last_went() {
    let mut history = history();
    history.piece(Direction::Out, 19, 1_000);
    history.piece(Direction::In, 25, 2_000);
    history.piece(Direction::In, 0, 9_000);
    history.piece(Direction::Out, 31, 3_000);
    history.request();
    history.request();
    let counts = history.counts();
    assert_eq!((counts.bytes_in, counts.bytes_out), (25, 50));
    assert_eq!(
        (counts.last_in_us, counts.last_out_us),
        (Some(2_000), Some(3_000))
    );
    assert_eq!(counts.requests, 2);
}

/// §9's `Detail`, with its own examples: open, `10.0.1.7:102, PDU 480, open 2 h 13 min, 1.2 MB in,
/// 38 kB out, 2 points failed`; connecting, `10.0.1.7:102`; failing, `10.0.1.7:102, attempt 37,
/// next in 4 s`, and `trying again` once the attempt is due.
#[test]
fn the_detail_is_worded_as_the_specification_words_it() {
    let mut history = history();
    assert_eq!(
        history.detail(None, false, 0, Carried::default(), 0, None),
        "10.0.1.7:102"
    );
    for now in 0..37 {
        history.note(&Event::Failed(failure(Cause::Refused)), now * 5_000);
    }
    let now = 36 * 5_000;
    assert_eq!(
        history.detail(None, true, now, Carried::default(), 0, Some(now + 3_200)),
        "10.0.1.7:102, attempt 37, next in 4 s"
    );
    assert_eq!(
        history.detail(None, true, now, Carried::default(), 0, Some(now)),
        "10.0.1.7:102, attempt 37, trying again"
    );
    history.note(&Event::Connected(ends(), 480), 1_000);
    let carried = Carried {
        bytes_in: 1_200_000,
        bytes_out: 38_000,
    };
    let later = 1_000 + (2 * 60 + 13) * 60_000;
    assert_eq!(
        history.detail(Some(480), false, later, carried, 2, None),
        "10.0.1.7:102, PDU 480, open 2 h 13 min, 1.2 MB in, 38 kB out, 2 points failed"
    );
    assert_eq!(
        history.detail(Some(480), false, later, carried, 1, None),
        "10.0.1.7:102, PDU 480, open 2 h 13 min, 1.2 MB in, 38 kB out, 1 point failed"
    );
    assert_eq!(
        history.detail(Some(480), false, 1_000, Carried::default(), 0, None),
        "10.0.1.7:102, PDU 480, open 0 s, 0 B in, 0 B out"
    );
}
