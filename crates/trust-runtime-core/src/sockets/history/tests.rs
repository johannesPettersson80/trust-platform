//! Specification 49 §8 item 2: each expected value is worked out by hand from the item's rules, for
//! the link `tcp:Main.Client` of a block whose `Host` is `10.0.0.5` and `Port` 2000, its
//! connections reaching 10.0.0.5:2000 from 10.0.0.2:50312. Times are milliseconds of the runtime's
//! clock. Each test names the wrong behaviour it catches.

use super::*;
use alloc::vec;
use core::net::Ipv4Addr;

const ENDS: Ends = Ends {
    local: Some(SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 2), 50_312)),
    peer: SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 5), 2000),
};

const LOCAL: Option<SocketAddrV4> = ENDS.local;

fn enabled(at: u64) -> History {
    let mut history = History::new("tcp:Main.Client".to_string());
    history.order(&connect("10.0.0.5"), at, utc(at), Carried::default());
    history
}

fn connect(host: &str) -> Order {
    Order::Connect {
        host: host.to_string(),
        port: 2000,
    }
}

fn refused() -> Event {
    Event::Failed(Failure::refused("10.0.0.5", 2000))
}

/// A record of `kind` for the link with `peer` and no other member.
fn record(kind: Kind, peer: &str) -> Record {
    Record {
        link: "tcp:Main.Client".to_string(),
        kind,
        local: None,
        peer: peer.to_string(),
        address: None,
        error: None,
        text: None,
        attempts: None,
        down_ms: None,
        open_ms: None,
        carried: None,
        repeats: None,
    }
}

fn failed(cause: Cause, text: &str, attempts: u32) -> Record {
    Record {
        error: Some(cause),
        text: Some(text.to_string()),
        attempts: Some(attempts),
        ..record(Kind::Failed, "10.0.0.5:2000")
    }
}

fn connected(attempts: Option<u32>, down_ms: Option<u64>) -> Record {
    Record {
        local: LOCAL,
        attempts,
        down_ms,
        ..record(Kind::Connected, "10.0.0.5:2000")
    }
}

/// Specification 11 §6.8.1a, "Program socket blocks": a CODESYS program closes a socket whose
/// connection failed at once, and its address and the failure are still to be seen. Catches an
/// address that is gone with the socket, a socket that the program closed after it worked shown as
/// failed, and the old address kept while the block is switched on again.
#[test]
fn a_switched_off_block_keeps_where_it_was_used_and_whether_that_failed() {
    let mut history = History::new("tcp:Main.Client".to_string());
    assert_eq!(history.last_use(), None);
    let used = |failed| LastUse {
        target: ("10.0.0.5".to_string(), 2000),
        failed,
    };
    let close = |history: &mut History, at| {
        history.order(&Order::Close, at, utc(at), Carried::default());
    };

    history.order(&connect("10.0.0.5"), 0, utc(0), Carried::default());
    history.note(&refused(), 10, utc(10));
    assert_eq!(history.last_use(), None);
    close(&mut history, 20);
    assert_eq!(
        (history.target(), history.last_use()),
        (None, Some(&used(true)))
    );

    history.order(&connect("10.0.0.5"), 30, utc(30), Carried::default());
    history.note(&Event::Connected(ENDS), 40, utc(40));
    close(&mut history, 50);
    assert_eq!(history.last_use(), Some(&used(false)));
}

/// Catches a first connection given `attempts` or `down_ms`, which only follow failures, or one
/// without its local and remote address and port.
#[test]
fn a_first_connection_gives_its_addresses_alone() {
    let mut history = enabled(0);
    history.note(&Event::Connected(ENDS), 40, utc(40));
    assert_eq!(history.take(40), vec![connected(None, None)]);
}

/// Catches an open connection shown open since the scan that took its opening, or since a time
/// worked out again from the runtime's clock, instead of since it opened (§8 item 4: `open since
/// <UTC>`): it opened at 4.2 s, while the scans were paused, and the scan at 5 s took it, so it
/// is open since 1,800,000,004,200,000 µs (the tests' clock starts at 1,800,000,000 s), at that
/// scan and at every later one.
#[test]
fn an_open_connection_is_open_since_it_opened_not_since_a_scan_took_it() {
    let mut history = enabled(0);
    history.note(&Event::Connected(ENDS), 5_000, utc(4_200));
    let opened = Some((ENDS.peer, 1_800_000_004_200_000));
    assert_eq!(history.open_connection(), opened);
    assert_eq!(history.take(9_000), vec![connected(None, None)]);
    assert_eq!(history.open_connection(), opened, "at a later scan");
}

/// Catches failed attempts not counted, the same cause recorded again, and `down_ms` measured
/// from another time than `Enable` going TRUE: enabled at 1 s, refused at 2, 7 and 12 s,
/// connected at 17 s, so 3 attempts and 16,000 ms down.
#[test]
fn a_connection_after_failures_gives_the_attempts_and_how_long_the_link_was_down() {
    let mut history = enabled(1_000);
    for at in [2_000, 7_000, 12_000] {
        history.note(&refused(), at, utc(at));
    }
    history.note(&Event::Connected(ENDS), 17_000, utc(17_000));
    assert_eq!(
        history.take(17_000),
        vec![
            failed(Cause::Refused, "connection refused by 10.0.0.5:2000", 1),
            connected(Some(3), Some(16_000)),
        ]
    );
}

/// Catches a change of cause not recorded, its `attempts` not those so far, and the failed attempts
/// of the same cause recorded: refused at 0 and 5 s, no answer at 70 s (after the minute, so at
/// once, attempt 3) and 75 s, refused at 80 s (attempt 5, within the minute of 70 s: counted, and
/// recorded when it ends at 130 s, as 1 repeat).
#[test]
fn each_change_of_the_cause_is_recorded_with_the_attempts_so_far() {
    let mut history = enabled(0);
    let no_answer = Event::Failed(Failure::no_answer("10.0.0.5", 2000, "T#5s"));
    history.note(&refused(), 0, utc(0));
    history.note(&refused(), 5_000, utc(5_000));
    history.note(&no_answer, 70_000, utc(70_000));
    history.note(&no_answer, 75_000, utc(75_000));
    history.note(&refused(), 80_000, utc(80_000));
    assert_eq!(
        history.take(129_999),
        vec![
            failed(Cause::Refused, "connection refused by 10.0.0.5:2000", 1),
            failed(
                Cause::NoAnswer,
                "no answer from 10.0.0.5:2000 within T#5s",
                3
            ),
        ]
    );
    assert_eq!(
        history.take(130_000),
        vec![Record {
            repeats: Some(1),
            ..failed(Cause::Refused, "connection refused by 10.0.0.5:2000", 5)
        }]
    );
}

/// Catches an ended connection without its cause, its time open or its bytes, and attempts after
/// it not counted anew from its end: open from 0.1 s to 60.1 s with 1,200 bytes in and 380 out,
/// then refused at 65.1 s (attempt 1) and connected at 70.1 s, 10,000 ms after the end.
#[test]
fn a_connection_that_ends_is_closed_with_its_cause_its_time_open_and_its_bytes() {
    let mut history = enabled(0);
    history.note(&Event::Connected(ENDS), 100, utc(100));
    let carried = Carried {
        bytes_in: 1_200,
        bytes_out: 380,
    };
    let closed = Failure::closed_by_peer("10.0.0.5", 2000);
    history.note(&Event::Ended(closed, carried), 60_100, utc(60_100));
    history.note(&refused(), 65_100, utc(65_100));
    history.note(&Event::Connected(ENDS), 70_100, utc(70_100));
    assert_eq!(
        history.take(70_100),
        vec![
            connected(None, None),
            Record {
                local: LOCAL,
                error: Some(Cause::ClosedByPeer),
                text: Some("closed by 10.0.0.5:2000".to_string()),
                open_ms: Some(60_000),
                carried: Some(carried),
                ..record(Kind::Closed, "10.0.0.5:2000")
            },
            failed(Cause::Refused, "connection refused by 10.0.0.5:2000", 1),
            connected(Some(1), Some(10_000)),
        ]
    );
}

/// Catches a connection the block closed given a cause or a text, or not recorded: open from 0.1 s,
/// `Enable` FALSE at 5.1 s with 10 bytes in and 20 out; then a change of `Host` while a new
/// connection is open closes it too.
#[test]
fn a_connection_the_block_closed_is_closed_with_no_cause() {
    let mut history = enabled(0);
    history.note(&Event::Connected(ENDS), 100, utc(100));
    let carried = Carried {
        bytes_in: 10,
        bytes_out: 20,
    };
    history.order(&Order::Close, 5_100, utc(5_100), carried);
    let by_the_block = |open_ms, carried| Record {
        local: LOCAL,
        error: Some(Cause::None),
        open_ms: Some(open_ms),
        carried: Some(carried),
        ..record(Kind::Closed, "10.0.0.5:2000")
    };
    assert_eq!(
        history.take(5_100),
        vec![connected(None, None), by_the_block(5_000, carried)]
    );

    history.order(
        &connect("10.0.0.5"),
        100_000,
        utc(100_000),
        Carried::default(),
    );
    history.note(&Event::Connected(ENDS), 100_050, utc(100_050));
    history.order(
        &connect("10.0.0.6"),
        101_050,
        utc(101_050),
        Carried::default(),
    );
    assert_eq!(
        history.take(101_050),
        vec![
            connected(None, None),
            by_the_block(1_000, Carried::default())
        ]
    );
}

/// Catches events of a block that is switched off recorded, and a close recorded for a connection
/// that is not open.
#[test]
fn a_switched_off_block_records_nothing() {
    let mut history = enabled(0);
    history.order(&Order::Close, 10, utc(10), Carried::default());
    history.note(&Event::Connected(ENDS), 20, utc(20));
    history.note(&refused(), 30, utc(30));
    assert_eq!(history.take(30), vec![]);
}

/// Catches attempts that a change of `Host` does not count anew, and a failure after it given the
/// old address: refused at 0 (attempt 1, recorded) and 5 s (attempt 2), `Host` changed to 10.0.0.6
/// at 70 s, and refused there at 75 s: the first failure after the change, recorded at once, the
/// minute of the first record having ended, as attempt 1 to 10.0.0.6:2000.
#[test]
fn a_changed_address_counts_its_attempts_anew() {
    let mut history = enabled(0);
    history.note(&refused(), 0, utc(0));
    history.note(&refused(), 5_000, utc(5_000));
    history.order(
        &connect("10.0.0.6"),
        70_000,
        utc(70_000),
        Carried::default(),
    );
    history.note(
        &Event::Failed(Failure::refused("10.0.0.6", 2000)),
        75_000,
        utc(75_000),
    );
    assert_eq!(
        history.take(75_000),
        vec![
            failed(Cause::Refused, "connection refused by 10.0.0.5:2000", 1),
            Record {
                peer: "10.0.0.6:2000".to_string(),
                ..failed(Cause::Refused, "connection refused by 10.0.0.6:2000", 1)
            },
        ]
    );
}

/// Catches a stop, a restart or an online change that loses what the link counted, or that leaves
/// the open connection without its `closed`: connected at 0.1 s, closed by the peer at 10.1 s,
/// connected again at 20.1 s (within the minute of the first, so counted), and the runtime closes
/// the connection at 30.1 s with 7 bytes in and 9 out. The two first events, recorded at once,
/// come first; then the counted connection with 1 repeat, and `closed` with no cause, open
/// 10,000 ms. The link records nothing after them.
#[test]
fn the_runtime_closing_the_connection_records_what_was_counted_and_the_close() {
    let mut history = enabled(0);
    history.note(&Event::Connected(ENDS), 100, utc(100));
    let closed = Failure::closed_by_peer("10.0.0.5", 2000);
    history.note(
        &Event::Ended(closed, Carried::default()),
        10_100,
        utc(10_100),
    );
    history.note(&Event::Connected(ENDS), 20_100, utc(20_100));
    let carried = Carried {
        bytes_in: 7,
        bytes_out: 9,
    };
    assert_eq!(
        history.finish(30_100, utc(30_100), carried),
        vec![
            connected(None, None),
            Record {
                local: LOCAL,
                error: Some(Cause::ClosedByPeer),
                text: Some("closed by 10.0.0.5:2000".to_string()),
                open_ms: Some(10_000),
                carried: Some(Carried::default()),
                ..record(Kind::Closed, "10.0.0.5:2000")
            },
            Record {
                repeats: Some(1),
                ..connected(None, None)
            },
            Record {
                local: LOCAL,
                error: Some(Cause::None),
                open_ms: Some(10_000),
                carried: Some(carried),
                ..record(Kind::Closed, "10.0.0.5:2000")
            },
        ]
    );
    history.note(&Event::Connected(ENDS), 30_200, utc(30_200));
    assert_eq!(history.finish(30_300, utc(30_300), carried), vec![]);
}

/// Catches a stop that loses a change of cause the link counted while no connection was open, or
/// that records `closed` with none open: refused at 0 (recorded, attempt 1), no answer at 5 s
/// (attempt 2, within the minute: counted), and the program stops at 6 s.
#[test]
fn the_runtime_stopping_a_failing_link_records_the_cause_it_counted() {
    let mut history = enabled(0);
    history.note(&refused(), 0, utc(0));
    let no_answer = Failure::no_answer("10.0.0.5", 2000, "T#5s");
    history.note(&Event::Failed(no_answer), 5_000, utc(5_000));
    assert_eq!(
        history.finish(6_000, utc(6_000), Carried::default()),
        vec![
            failed(Cause::Refused, "connection refused by 10.0.0.5:2000", 1),
            Record {
                repeats: Some(1),
                ..failed(
                    Cause::NoAnswer,
                    "no answer from 10.0.0.5:2000 within T#5s",
                    2
                )
            },
        ]
    );
}

/// Specification 49's example: a peer that goes away for a night leaves `closed` (`PeerSilent`),
/// `failed` (`NoAnswer`) and, in the morning, `connected` with the night's attempts and time
/// down. The connection opens at 1 s and is lost at 1 h; an attempt every 10 s from 1 h 10 s fails,
/// 3,599 of them, the last at 10 h 59 min 50 s, and the next, at 11 h, connects, 36,000,000 ms after
/// the loss.
#[test]
fn a_peer_away_for_a_night_leaves_three_events() {
    let mut history = enabled(0);
    history.note(&Event::Connected(ENDS), 1_000, utc(1_000));
    let silent = Failure::peer_silent("10.0.0.5", 2000, 45);
    history.note(
        &Event::Ended(silent, Carried::default()),
        3_600_000,
        utc(3_600_000),
    );
    let no_answer = Event::Failed(Failure::no_answer("10.0.0.5", 2000, "T#5s"));
    for attempt in 1..=3_599 {
        history.note(
            &no_answer,
            3_600_000 + attempt * 10_000,
            utc(3_600_000 + attempt * 10_000),
        );
    }
    history.note(&Event::Connected(ENDS), 39_600_000, utc(39_600_000));
    let recorded = history.take(39_600_000);
    assert_eq!(
        recorded
            .iter()
            .map(|record| (record.kind, record.error))
            .collect::<Vec<_>>(),
        vec![
            (Kind::Connected, None),
            (Kind::Closed, Some(Cause::PeerSilent)),
            (Kind::Failed, Some(Cause::NoAnswer)),
            (Kind::Connected, None),
        ]
    );
    assert_eq!(recorded[3], connected(Some(3_599), Some(36_000_000)));
}

/// A record of the throttle's tests, numbered by its `attempts`.
fn numbered(number: u32) -> Record {
    Record {
        attempts: Some(number),
        ..record(Kind::Failed, "10.0.0.5:2000")
    }
}

/// The record numbered `number`, which the connection did at `ms` on the runtime's clock.
fn numbered_at(number: u32, ms: u64) -> Timed {
    Timed {
        record: numbered(number),
        time_us: utc(ms),
    }
}

/// Catches a kind recorded more than once a minute, a counted event lost or recorded with the
/// wrong count, and a wait that does not double: events at 0, 10 and 20 s; the first is recorded
/// at once, the last at 60 s with 2 repeats, and the next wait lasts 2 min, to 180 s.
#[test]
fn a_kind_is_recorded_at_once_then_counted_for_a_minute() {
    let mut throttle = Throttle::default();
    let mut given = Given::default();
    throttle.offer(numbered_at(1, 0), 0, &mut given);
    throttle.offer(numbered_at(2, 10_000), 10_000, &mut given);
    throttle.offer(numbered_at(3, 20_000), 20_000, &mut given);
    throttle.flush(59_999, &mut given);
    assert_eq!(given.recorded, vec![numbered(1)]);
    throttle.flush(60_000, &mut given);
    assert_eq!(
        given.recorded,
        vec![
            numbered(1),
            Record {
                repeats: Some(2),
                ..numbered(3)
            }
        ]
    );
    assert_eq!((throttle.wait, throttle.until), (120_000, Some(180_000)));
}

/// Catches waits that do not double, that pass an hour, or a link that records thousands of
/// events of a kind: an event every 10 s for 24 h is recorded at once, then when the waits end,
/// at 1, 3, 7, 15, 31 and 63 min and then every hour, at 123 to 1,383 min: 1 + 6 + 22 = 29.
#[test]
fn a_kind_that_repeats_all_day_is_recorded_29_times() {
    let mut throttle = Throttle::default();
    let mut given = Given::default();
    for (number, at) in (0..=8_640u32).zip((0..=86_400_000u64).step_by(10_000)) {
        throttle.offer(numbered_at(number, at), at, &mut given);
    }
    // Event n comes at n × 10 s, so the last before the end of minute m is 6m - 1.
    let minutes: Vec<u64> = given.recorded[1..]
        .iter()
        .map(|record| u64::from(record.attempts.unwrap_or(0)) / 6 + 1)
        .collect();
    assert_eq!(given.recorded.len(), 29);
    assert_eq!(&minutes[..7], &[1, 3, 7, 15, 31, 63, 123]);
    assert_eq!(minutes.last(), Some(&1_383));
    assert_eq!(throttle.wait, HOUR);
}

/// Catches a doubling that a minute without an event does not end, and one that ends while events
/// keep coming: after the wait from 60 to 180 s with no event, the event at 200 s is recorded at
/// once; the wait from 260 to 380 s, whose last event came at 300 s, 80 s before it ended, ends
/// the doubling too, so the event at 400 s is recorded at once and the next wait is a minute; but
/// the wait from 200 to 260 s, whose last event came 50 s before it ended, doubles.
#[test]
fn a_minute_without_one_ends_the_doubling() {
    let mut throttle = Throttle::default();
    let mut given = Given::default();
    throttle.offer(numbered_at(1, 0), 0, &mut given);
    throttle.offer(numbered_at(2, 10_000), 10_000, &mut given);
    throttle.flush(180_000, &mut given);
    throttle.offer(numbered_at(3, 200_000), 200_000, &mut given);
    assert_eq!(
        given.recorded,
        vec![
            numbered(1),
            Record {
                repeats: Some(1),
                ..numbered(2)
            },
            numbered(3)
        ]
    );

    throttle.offer(numbered_at(4, 210_000), 210_000, &mut given);
    throttle.offer(numbered_at(5, 300_000), 300_000, &mut given);
    throttle.offer(numbered_at(6, 400_000), 400_000, &mut given);
    assert_eq!(
        given.recorded[3..],
        [
            Record {
                repeats: Some(1),
                ..numbered(4)
            },
            Record {
                repeats: Some(1),
                ..numbered(5)
            },
            numbered(6),
        ]
    );
    assert_eq!((throttle.wait, throttle.until), (MINUTE, Some(460_000)));
}

/// §8 item 3: catches a record that counts repeated events given to the traffic at the time the
/// link recorded it, not when the last of them came, which it records; and catches each failed
/// attempt given to the traffic, which the link counts. Refused at 0 s, no answer at 5 s and
/// refused at 10 s, each taken 40 ms later: the first is recorded at once, the two changes of
/// cause are counted, and the minute from 0.04 s has ended when the runtime takes them at 75 s.
#[test]
fn a_record_that_counts_failed_attempts_has_the_time_of_the_last_of_them() {
    let mut history = enabled(0);
    let no_answer = Event::Failed(Failure::no_answer("10.0.0.5", 2000, "T#5s"));
    history.note(&refused(), 40, utc(0));
    history.note(&no_answer, 5_040, utc(5_000));
    history.note(&refused(), 10_040, utc(10_000));
    let first = failed(Cause::Refused, "connection refused by 10.0.0.5:2000", 1);
    assert_eq!(history.take_traffic(10_040), vec![(first.clone(), utc(0))]);
    let counted = Record {
        repeats: Some(2),
        ..failed(Cause::Refused, "connection refused by 10.0.0.5:2000", 3)
    };
    assert_eq!(
        history.take_traffic(75_000),
        vec![(counted.clone(), utc(10_000))]
    );
    assert_eq!(history.take(75_000), vec![first, counted]);
}

/// §8 item 2: catches a failed attempt to a name recorded without the address that the attempt
/// tried last, an attempt to an address given `address` beside its `peer`, which gives it, and an
/// attempt that tried no address given one. The block's `Host` is `plc.local`, which resolved to
/// 10.0.0.7.
#[test]
fn a_failed_attempt_to_a_name_gives_the_address_it_tried_last() {
    let to_name = || {
        let mut history = History::new("tcp:Main.Client".to_string());
        history.order(&connect("plc.local"), 0, utc(0), Carried::default());
        history
    };
    let tried = SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 7), 2000);
    let mut history = to_name();
    let refused_at = Failure::refused("plc.local", 2000).at(tried);
    history.note(&Event::Failed(refused_at), 10, utc(10));
    assert_eq!(
        history.take(10),
        vec![Record {
            peer: "plc.local:2000".to_string(),
            address: Some(tried),
            ..failed(Cause::Refused, "connection refused by plc.local:2000", 1)
        }]
    );

    let mut history = to_name();
    history.note(
        &Event::Failed(Failure::cannot_resolve("plc.local")),
        10,
        utc(10),
    );
    assert_eq!(
        history.take(10),
        vec![Record {
            peer: "plc.local:2000".to_string(),
            ..failed(Cause::CannotResolve, "cannot resolve plc.local", 1)
        }]
    );

    let mut history = enabled(0);
    let reached = SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 5), 2000);
    history.note(
        &Event::Failed(Failure::refused("10.0.0.5", 2000).at(reached)),
        10,
        utc(10),
    );
    assert_eq!(
        history.take(10),
        vec![failed(
            Cause::Refused,
            "connection refused by 10.0.0.5:2000",
            1
        )]
    );
}
