//! Specification 49 §5, §8 item 2 and §9 for a `Comm.TcpServer`: each expected value is worked
//! out by hand from the items' rules, for the link `tcp_server:Main.Server` of a block on port
//! 2000, whose client 10.0.0.9:51000 reaches this computer at 10.0.0.2:2000. Times are
//! milliseconds of the runtime's clock. Each test names the wrong behaviour it catches.

use super::*;
use crate::sockets::client::LinkState;
use alloc::vec;
use core::net::Ipv4Addr;

const LINK: &str = "tcp_server:Main.Server";

const ENDS: Ends = Ends {
    local: Some(SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 2), 2000)),
    peer: SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 9), 51_000),
};

/// The server switched on at `at`, on `local_host`, empty for every interface, and port 2000.
fn switched_on(local_host: &str, at: u64) -> History {
    let mut history = History::new(LINK.to_string());
    let order = Order::Listen {
        host: local_host.to_string(),
        port: 2000,
    };
    history.order(&order, at, utc(at), Carried::default());
    history
}

fn in_use() -> Event {
    Event::Failed(Failure::port_in_use(2000))
}

/// A record of `kind` for the link with `peer` and no other member.
fn record(kind: Kind, peer: &str) -> Record {
    Record {
        link: LINK.to_string(),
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

/// `failed` for port 2000 in use on every interface, the `attempts`-th attempt.
fn in_use_failed(attempts: u32) -> Record {
    Record {
        error: Some(Cause::PortInUse),
        text: Some("port 2000 is in use".to_string()),
        attempts: Some(attempts),
        ..record(Kind::Failed, "every interface, port 2000")
    }
}

/// `listening` on every interface, after `attempts` failed attempts and `down_ms` down.
fn listening(attempts: Option<u32>, down_ms: Option<u64>) -> Record {
    Record {
        attempts,
        down_ms,
        ..record(Kind::Listening, "every interface, port 2000")
    }
}

/// Catches a server's listening or its failure given in a client's `<Host>:<Port>` form (`:2000`
/// for every interface), or naming no address where the block gives one.
#[test]
fn listening_and_its_failure_name_where_the_server_listens() {
    let mut history = switched_on("", 0);
    history.note(&Event::Listening, 0, utc(0));
    history.note(&in_use(), 10, utc(10));
    assert_eq!(
        history.take(10),
        vec![listening(None, None), in_use_failed(1)]
    );

    let mut history = switched_on("192.168.10.5", 0);
    history.note(&in_use(), 0, utc(0));
    assert_eq!(
        history.take(0),
        vec![Record {
            peer: "192.168.10.5, port 2000".to_string(),
            ..in_use_failed(1)
        }]
    );
}

/// Catches `down_ms` counted from `Enable` going TRUE once the port had listened, attempts not
/// counted anew after the port listened, and the same cause not recorded when the port fails
/// again: switched on at 1 s, in use at 1, 6 and 11 s, listening at 16 s (3 attempts, 15,000 ms
/// down); in use again at 80 and 82 s, listening at 85 s (2 attempts, 5,000 ms since 80 s). Each
/// minute's wait has ended, with nothing counted, before the next record of its kind.
#[test]
fn listening_after_failures_gives_the_attempts_and_how_long_the_port_was_down() {
    let mut history = switched_on("", 1_000);
    for at in [1_000, 6_000, 11_000] {
        history.note(&in_use(), at, utc(at));
    }
    history.note(&Event::Listening, 16_000, utc(16_000));
    assert_eq!(
        history.take(16_000),
        vec![in_use_failed(1), listening(Some(3), Some(15_000))]
    );
    history.note(&in_use(), 80_000, utc(80_000));
    history.note(&in_use(), 82_000, utc(82_000));
    history.note(&Event::Listening, 85_000, utc(85_000));
    assert_eq!(
        history.take(85_000),
        vec![in_use_failed(1), listening(Some(2), Some(5_000))]
    );
}

/// Catches a block that records its port's listening again when another block joins the port,
/// or that records the port's failure or its listening while it serves a client, which it does
/// not show (§5 item 1). A second `listening` within the minute would be counted, so the minute's
/// end, at 60 s, must record nothing either.
#[test]
fn a_block_records_only_the_listening_it_shows() {
    let connected = Record {
        local: ENDS.local,
        ..record(Kind::Connected, "10.0.0.9:51000")
    };
    let mut history = switched_on("", 0);
    history.note(&Event::Listening, 0, utc(0));
    history.note(&Event::Listening, 100, utc(100));
    history.note(&Event::Connected(ENDS), 200, utc(200));
    history.note(&in_use(), 300, utc(300));
    history.note(&Event::Listening, 400, utc(400));
    assert_eq!(
        history.take(400),
        vec![listening(None, None), connected.clone()]
    );
    assert_eq!(history.take(60_200), vec![], "nothing was counted");

    // A client handed over before the block heard that its port listens.
    let mut history = switched_on("", 0);
    history.note(&Event::Connected(ENDS), 200, utc(200));
    history.note(&Event::Listening, 300, utc(300));
    assert_eq!(history.take(300), vec![connected]);
}

/// Catches a client turned away recorded without its address or this computer's end, every one
/// recorded, or one recorded by a block that is switched off: turned away at 0.05, 0.07 and
/// 0.08 s, so the last two are counted and recorded when the minute ends at 60.05 s, as 2, and the
/// next wait, doubled, ends at 180.05 s.
#[test]
fn a_client_turned_away_is_recorded_with_both_ends() {
    let mut history = switched_on("", 0);
    let turned_away = Record {
        local: ENDS.local,
        ..record(Kind::TurnedAway, "10.0.0.9:51000")
    };
    for at in [50, 70, 80] {
        history.turned_away(ENDS, at, utc(at));
    }
    assert_eq!(history.take(60_049), vec![turned_away.clone()]);
    assert_eq!(
        history.take(60_050),
        vec![Record {
            repeats: Some(2),
            ..turned_away
        }]
    );
    // After the doubled wait has ended (at 180.05 s), a switched-off block would record at once.
    history.order(&Order::Close, 60_100, utc(60_100), Carried::default());
    history.turned_away(ENDS, 300_000, utc(300_000));
    assert_eq!(history.take(300_000), vec![]);
}

/// §9: catches a server shown in a client's `<Host>:<Port>` form, without `listening on`, with
/// its `LocalHost` where it has a client, or failing without its attempts and the next: open at
/// 1 s, 65 s later with 1,500 bytes in and 380 out; in use at 0, 5 and 10 s, the next attempt at
/// 15 s, seen at 11 s.
#[test]
fn a_servers_detail_says_where_it_listens_or_gives_its_client() {
    let quiet = Carried::default();
    let history = switched_on("", 0);
    assert_eq!(
        history.detail(LinkState::Connecting, 0, quiet, None, 0),
        "listening on every interface, port 2000"
    );
    let mut history = switched_on("192.168.10.5", 0);
    assert_eq!(
        history.detail(LinkState::Connecting, 0, quiet, None, 0),
        "listening on 192.168.10.5, port 2000"
    );
    history.note(&Event::Connected(ENDS), 1_000, utc(1_000));
    let carried = Carried {
        bytes_in: 1_500,
        bytes_out: 380,
    };
    assert_eq!(
        history.detail(LinkState::Connected, 66_000, carried, None, 0),
        "10.0.0.9:51000, open 1 min 5 s, 1.5 kB in, 380 B out"
    );

    let mut history = switched_on("", 0);
    for at in [0, 5_000, 10_000] {
        history.note(&in_use(), at, utc(at));
    }
    assert_eq!(
        history.detail(LinkState::Failed, 11_000, quiet, Some(15_000), 0),
        "every interface, port 2000, attempt 3, next in 4 s"
    );
}

/// §4 item 3 and §9 (checklist G878): a server's next client waits for the program to take the 120 bytes that
/// the last one left. Catches a server that only says that it listens while it serves nobody, and one that
/// says it of a port that cannot listen, whose next attempt waits for no bytes.
#[test]
fn a_server_whose_next_client_waits_for_the_program_says_what_waits() {
    let quiet = Carried::default();
    let mut history = switched_on("", 0);
    assert_eq!(
        history.detail(LinkState::Connecting, 0, quiet, None, 120),
        "listening on every interface, port 2000, 120 B of the last connection wait for the program"
    );
    history.note(&in_use(), 0, utc(0));
    assert_eq!(
        history.detail(LinkState::Failed, 5_000, quiet, Some(5_000), 120),
        "every interface, port 2000, attempt 1, trying again"
    );
}

/// §8 items 2 and 3: catches the traffic given only the openings and ends that the link records,
/// so that the bytes of the counted connections would read as the first one's; catches them given
/// at the time the runtime took them, not when the connection did them, or given with a record
/// that counts them; and catches the event store given each of them. A device connects for each
/// request at 1, 2 and 3 s and leaves 200 ms later, each taken by the scan 30 ms after it. The link
/// records the first opening and the first end at once and counts the others; its waits, from
/// 1.03 and 1.23 s, end at 61.03 and 61.23 s, when it records each count, 2.
#[test]
fn a_device_that_connects_for_each_request_leaves_each_connection_in_the_traffic() {
    let mut history = switched_on("", 0);
    let carried = Carried {
        bytes_in: 3,
        bytes_out: 9,
    };
    for at in [1_000, 2_000, 3_000] {
        history.note(&Event::Connected(ENDS), at + 30, utc(at));
        let left = Failure::closed_by_peer("10.0.0.9", 51_000);
        history.note(&Event::Ended(left, carried), at + 230, utc(at + 200));
    }
    let connected = Record {
        local: ENDS.local,
        ..record(Kind::Connected, "10.0.0.9:51000")
    };
    let closed = Record {
        local: ENDS.local,
        error: Some(Cause::ClosedByPeer),
        text: Some("closed by 10.0.0.9:51000".to_string()),
        open_ms: Some(200),
        carried: Some(carried),
        ..record(Kind::Closed, "10.0.0.9:51000")
    };
    assert_eq!(
        history.take_traffic(3_230),
        vec![
            (connected.clone(), utc(1_000)),
            (closed.clone(), utc(1_200)),
            (connected.clone(), utc(2_000)),
            (closed.clone(), utc(2_200)),
            (connected.clone(), utc(3_000)),
            (closed.clone(), utc(3_200)),
        ]
    );
    assert_eq!(history.take(3_230), vec![connected.clone(), closed.clone()]);
    assert_eq!(
        history.take(61_230),
        vec![
            Record {
                repeats: Some(2),
                ..connected
            },
            Record {
                repeats: Some(2),
                ..closed
            },
        ]
    );
    assert_eq!(history.take_traffic(61_230), vec![]);
}
