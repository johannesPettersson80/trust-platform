//! A `Comm.TcpClient` as a link (specification 49 §9; specification 42 §3 item 4 and §4): the
//! program's `Comm.Link` named `tcp:Main.c` shows the block's state, its `LastError`, its counters
//! and its `Detail`, while the link's own `Enable` and `Test` do not reach the block; a block the
//! program no longer holds runs no link.

use std::time::Duration;

use trust_runtime::value::{Duration as PlcTime, Value};

use super::{echo, entry, Plc, Server};

/// A program that calls one client as the test's variables say, and shows its link with a
/// `Comm.Link` whose `Enable` is FALSE.
const LINKED: &str = r#"
PROGRAM Main
VAR
    c : Comm.TcpClient;
    l : Comm.Link;
    enable : BOOL;
    host : STRING[80] := '127.0.0.1';
    port : UINT;
    timeout : TIME := T#10s;
    retry : TIME := T#30s;
    send : BOOL;
    tx_length : UDINT;
    test : BOOL;
    rx : ARRAY[0..15] OF BYTE;
    tx : ARRAY[0..15] OF BYTE := [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
END_VAR
    c(Enable := enable, Host := host, Port := port, Timeout := timeout, RetryTime := retry,
      TxLength := tx_length, Send := send, RxBuffer := rx, TxBuffer := tx);
    l(Name := 'tcp:Main.c', Enable := FALSE, Test := test);
END_PROGRAM
"#;

/// The program after an online change that removed the client.
const UNLINKED: &str = r#"
PROGRAM Main
VAR
    l : Comm.Link;
END_VAR
    l(Name := 'tcp:Main.c', Enable := FALSE);
END_PROGRAM
"#;

/// The whole seconds in `detail` between `before` and `after`, which must begin and end it.
fn seconds_between(detail: &str, before: &str, after: &str) -> u64 {
    detail
        .strip_prefix(before)
        .and_then(|rest| rest.strip_suffix(after))
        .and_then(|seconds| seconds.parse().ok())
        .unwrap_or_else(|| panic!("{detail:?} is {before:?}, whole seconds, {after:?}"))
}

/// Catches a link that `Comm.Link` does not know or shows in another state, a `Detail` without
/// the address the connection reached, how long it is open or the bytes it carried, a link's
/// `Enable` that switches the block off, and a `Test` that tries the block or calls it unknown:
/// the client connects to an echo server and sends 4 bytes, which come back; the link's `Enable`
/// is FALSE all along and its `Test` rises once.
#[test]
fn a_connected_block_shows_its_address_how_long_it_is_open_and_its_bytes() {
    let server = Server::start(echo);
    let mut plc = Plc::with_program(LINKED, &[entry(server.port)]);
    plc.connect(server.port);
    plc.set("tx_length", Value::UDInt(4));
    plc.set("send", Value::Bool(true));
    let (bytes, _) = plc.receive("rx", 4);
    assert_eq!(bytes, [1, 2, 3, 4], "the echo of the send");
    plc.scan();

    assert_eq!(plc.word("l.State"), ("Connected".to_string(), 2));
    assert!(plc.bool("l.Known") && plc.bool("l.Connected") && !plc.bool("l.Disabled"));
    assert_eq!(plc.text("l.LastError"), "");
    assert_eq!(plc.count("l.Failures"), 0);
    assert!(plc.count("l.Exchanges") > 0, "the scans connected count");
    assert_eq!(
        plc.get("l.ResponseTime"),
        Value::Time(PlcTime::from_millis(0))
    );
    let open = seconds_between(
        &plc.text("l.Detail"),
        &format!("127.0.0.1:{}, open ", server.port),
        " s, 4 B in, 4 B out",
    );
    assert!(open < 10, "open {open} s");

    plc.set("test", Value::Bool(true));
    plc.scan_until("the test's outcome", |plc| {
        !plc.text("l.TestResult").is_empty()
    });
    assert_eq!(
        plc.text("l.TestResult"),
        "a TCP or UDP block is not tested this way"
    );
    assert!(
        plc.bool("c.Connected"),
        "the link's Enable FALSE and its Test leave the block connected"
    );
    assert_eq!(server.connections(), 1);
}

/// Catches a failed block shown otherwise than `Failed`, its `LastError` not the link's, its
/// attempts left out, and no time until the next attempt, or a time not measured from the failure:
/// the client is switched on to a port nothing listens on, with `RetryTime` 30 s.
#[test]
fn a_refused_block_shows_its_attempts_and_when_the_next_comes() {
    let refused = trust_test_support::refused_loopback_port();
    let mut plc = Plc::with_program(LINKED, &[entry(refused.port())]);
    plc.set("port", Value::UInt(refused.port()));
    plc.set("enable", Value::Bool(true));
    let (_, text) = plc.failure();

    assert_eq!(plc.word("l.State"), ("Failed".to_string(), 4));
    assert!(plc.bool("l.Known") && !plc.bool("l.Connected"));
    assert_eq!(plc.text("l.LastError"), text);
    assert!(plc.count("l.Failures") > 0, "the scans failed count");
    let next = seconds_between(
        &plc.text("l.Detail"),
        &format!("127.0.0.1:{}, attempt 1, next in ", refused.port()),
        " s",
    );
    assert!(
        (25..=30).contains(&next),
        "next in {next} s, RetryTime 30 s"
    );
}

/// Catches a switched-off block that `Comm.Link` does not know or gives words, and the link of a
/// block that an online change removed kept with its last state: the client is called with
/// `Enable` FALSE, then the program changes to one without it.
#[test]
fn a_switched_off_block_is_disabled_and_a_removed_one_unknown() {
    let mut plc = Plc::with_program(LINKED, &[]);
    plc.scan();
    plc.scan();
    assert_eq!(plc.word("l.State"), ("Disabled".to_string(), 5));
    assert!(plc.bool("l.Known") && plc.bool("l.Disabled"));
    assert_eq!(plc.text("l.Detail"), "");

    plc.change_to(UNLINKED);
    plc.scan_until("the link unknown", |plc| plc.word("l.State").0 == "Unknown");
    assert!(!plc.bool("l.Known"));
    assert_eq!(
        plc.text("l.LastError"),
        "no link tcp:Main.c in this runtime"
    );
    plc.scan_for(Duration::from_millis(50));
    assert_eq!(plc.text("l.Detail"), "");
}
