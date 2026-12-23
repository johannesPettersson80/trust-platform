//! Specification 49 §9: each expected value is worked out by hand from the section's rules, for a
//! block whose `Host` is `plc.local` and `Port` 44818, its connections reaching 10.0.0.5:44818.
//! Times are milliseconds of the runtime's clock. Each test names the wrong behaviour it catches.

use super::*;
use crate::sockets::cause::Failure;
use crate::sockets::client::{Ends, Event, Order};
use crate::sockets::history::utc;
use alloc::string::ToString;
use core::net::{Ipv4Addr, SocketAddrV4};

const ENDS: Ends = Ends {
    local: Some(SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 2), 50_312)),
    peer: SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 5), 44_818),
};

fn connect(host: &str) -> Order {
    Order::Connect {
        host: host.to_string(),
        port: 44_818,
    }
}

/// The block switched on to `plc.local` at 0.
fn enabled() -> History {
    let mut history = History::new("tcp:Main.Logix.Client".to_string());
    history.order(&connect("plc.local"), 0, utc(0), Carried::default());
    history
}

fn refused() -> Event {
    Event::Failed(Failure::refused("plc.local", 44_818))
}

/// Catches the time or the bytes rounded to the nearest instead of down (`2 h 14 min`,
/// `381 kB`), and the block's `Host` given in place of the address the connection reached: open
/// at 1 s, 2 h 13 min 59.999 s later, with 1,234,567 bytes in and 380,999 out.
#[test]
fn a_connection_gives_the_address_it_reached_how_long_it_is_open_and_its_bytes() {
    let mut history = enabled();
    history.note(&Event::Connected(ENDS), 1_000, utc(1_000));
    let carried = Carried {
        bytes_in: 1_234_567,
        bytes_out: 380_999,
    };
    let now = 1_000 + 7_980_000 + 59_999;
    assert_eq!(
        history.detail(LinkState::Connected, now, carried, None, 0),
        "10.0.0.5:44818, open 2 h 13 min, 1.2 MB in, 380 kB out"
    );
}

/// Catches the attempts left out or counted from another time, the address the last connection
/// reached given in place of `Host`, and the time until the next attempt rounded down: 37
/// refusals 4 s apart, the last at 148 s with the next due at 152 s, read at 148 s, at 148.001 s
/// (3.999 s to go, which reads `4 s`), at 151.001 s, and at 152 s, when the attempt is due.
#[test]
fn a_failing_block_gives_its_attempts_and_when_the_next_comes() {
    let mut history = enabled();
    for attempt in 1..=37 {
        history.note(&refused(), attempt * 4_000, utc(attempt * 4_000));
    }
    let detail = |now| history.detail(LinkState::Failed, now, Carried::default(), Some(152_000), 0);
    assert_eq!(detail(148_000), "plc.local:44818, attempt 37, next in 4 s");
    assert_eq!(detail(148_001), "plc.local:44818, attempt 37, next in 4 s");
    assert_eq!(detail(151_001), "plc.local:44818, attempt 37, next in 1 s");
    assert_eq!(detail(152_000), "plc.local:44818, attempt 37, trying again");
}

/// Catches the attempts before the connection counted on after it ended, and attempts shown
/// before one failed: 3 refusals, connected at 20 s, lost at 50 s with the next attempt at 55 s,
/// refused again at 55 s with the next at 60 s.
#[test]
fn after_a_lost_connection_the_attempts_count_anew_from_the_first_that_fails() {
    let mut history = enabled();
    for at in [5_000, 10_000, 15_000] {
        history.note(&refused(), at, utc(at));
    }
    history.note(&Event::Connected(ENDS), 20_000, utc(20_000));
    history.note(
        &Event::Ended(
            Failure::closed_by_peer("plc.local", 44_818),
            Carried::default(),
        ),
        50_000,
        utc(50_000),
    );
    assert_eq!(
        history.detail(
            LinkState::Failed,
            50_000,
            Carried::default(),
            Some(55_000),
            0
        ),
        "plc.local:44818, next in 5 s"
    );
    history.note(&refused(), 55_000, utc(55_000));
    assert_eq!(
        history.detail(
            LinkState::Failed,
            55_000,
            Carried::default(),
            Some(60_000),
            0
        ),
        "plc.local:44818, attempt 1, next in 5 s"
    );
}

/// §4 item 3 and §9 (checklist G878): the next attempt, due at 55 s, waits for the program to take the 1,234
/// bytes that the lost connection left. Catches a link that says `trying again` while nothing is tried,
/// which hides that the program does not take its bytes, one that says so before the attempt is due, and one
/// that goes on saying so once the bytes are taken.
#[test]
fn an_attempt_that_waits_for_the_program_says_what_waits() {
    let history = enabled();
    let detail = |now, left| {
        let quiet = Carried::default();
        history.detail(LinkState::Failed, now, quiet, Some(55_000), left)
    };
    assert_eq!(detail(50_000, 1_234), "plc.local:44818, next in 5 s");
    assert_eq!(
        detail(55_000, 1_234),
        "plc.local:44818, 1.2 kB of the last connection wait for the program"
    );
    assert_eq!(detail(55_000, 0), "plc.local:44818, trying again");
}

/// Catches a connecting block without the address it tries, the old address kept after `Host`
/// changed, and words for a block that is switched off.
#[test]
fn a_connecting_block_gives_its_address_and_a_switched_off_one_nothing() {
    let mut history = enabled();
    assert_eq!(
        history.detail(LinkState::Connecting, 10, Carried::default(), None, 0),
        "plc.local:44818"
    );
    history.order(&connect("10.0.0.6"), 20, utc(20), Carried::default());
    assert_eq!(
        history.detail(LinkState::Connecting, 20, Carried::default(), None, 0),
        "10.0.0.6:44818"
    );
    history.order(&Order::Close, 30, utc(30), Carried::default());
    assert_eq!(
        history.detail(LinkState::Disabled, 30, Carried::default(), None, 0),
        ""
    );
}

/// Catches a time rounded to the nearest, a third unit, and the smaller unit given when it is 0
/// (`2 h 0 min`).
#[test]
fn a_time_is_given_in_its_two_largest_units() {
    for (ms, words) in [
        (0, "0 s"),
        (999, "0 s"),
        (45_000, "45 s"),
        (59_999, "59 s"),
        (60_000, "1 min"),
        (725_000, "12 min 5 s"),
        (7_980_000, "2 h 13 min"),
        (7_230_000, "2 h"),
        (259_200_000, "3 d"),
        (259_200_000 + 21_540_000, "3 d 5 h"),
    ] {
        assert_eq!(time(ms), words, "{ms} ms");
    }
}

/// Catches units of 1,024 bytes, a count rounded to the nearest (`10.0 kB`), and no decimal below
/// 10 (`1 MB`).
#[test]
fn bytes_are_given_in_the_largest_unit_with_one_decimal_below_10() {
    for (count, words) in [
        (0, "0 B"),
        (999, "999 B"),
        (1_000, "1.0 kB"),
        (9_999, "9.9 kB"),
        (10_000, "10 kB"),
        (380_999, "380 kB"),
        (999_999, "999 kB"),
        (1_000_000, "1.0 MB"),
        (1_234_567, "1.2 MB"),
        (12_345_678_901, "12 GB"),
    ] {
        assert_eq!(bytes(count), words, "{count} bytes");
    }
}
