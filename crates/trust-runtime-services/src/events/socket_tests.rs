//! Specification 49 §8 item 2: the JSON form of a `socket` event in `events.tail`, its members those
//! that apply to its kind and no others. Each expected value is the specification's example, or
//! worked out by hand from the item's member list.

use alloc::string::{String, ToString};

use serde_json::json;
use trust_runtime_core::sockets::cause::{Cause, Failure};
use trust_runtime_core::sockets::client::Carried;
use trust_runtime_core::sockets::history::Kind;
use trust_runtime_core::value::Duration;

use super::*;

fn record(kind: Kind, link: &str, peer: &str) -> SocketRecord {
    SocketRecord {
        link: link.to_string(),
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

/// Catches a member missing from or renamed in the specification's example of a `closed` event,
/// its bytes not split into `bytes_in` and `bytes_out`, and its time not in nanoseconds.
#[test]
fn the_specifications_closed_event_has_its_exact_json() {
    let silent = Failure::peer_silent("10.0.0.5", 44818, 45).with_os_code(110);
    let event = RuntimeEvent::Socket {
        record: Box::new(SocketRecord {
            local: Some("10.0.0.2:50312".parse().expect("an address")),
            error: Some(silent.cause()),
            text: Some(String::from(silent.text())),
            open_ms: Some(8_013_000),
            carried: Some(Carried {
                bytes_in: 1_200_512,
                bytes_out: 380_226,
            }),
            ..record(Kind::Closed, "tcp:Main.Logix.Client", "10.0.0.5:44818")
        }),
        time: Duration::from_secs(8_016),
    };
    assert_eq!(
        runtime_event_to_json(event),
        json!({"type": "socket", "link": "tcp:Main.Logix.Client", "event": "closed",
            "local": "10.0.0.2:50312", "peer": "10.0.0.5:44818", "error": "PeerSilent",
            "text": "10.0.0.5:44818 (EtherNet/IP) answered nothing for 45 s (os error 110)",
            "open_ms": 8_013_000, "bytes_in": 1_200_512, "bytes_out": 380_226,
            "time_ns": 8_016_000_000_000_i64})
    );
}

/// Catches members that do not apply given as null or zero: a failed attempt has no `local`,
/// `open_ms` or bytes; a connection the block closed has its `error` `None` and no `text`; a
/// connection after failures gives `attempts` and `down_ms`.
#[test]
fn each_kind_gives_only_the_members_that_apply() {
    let time = Duration::from_millis(5);
    let failed = RuntimeEvent::Socket {
        record: Box::new(SocketRecord {
            error: Some(Cause::CannotResolve),
            text: Some("cannot resolve plc7.plant.local".to_string()),
            attempts: Some(4),
            repeats: Some(3),
            ..record(Kind::Failed, "tcp:Main.Ads", "plc7.plant.local:48898")
        }),
        time,
    };
    assert_eq!(
        runtime_event_to_json(failed),
        json!({"type": "socket", "link": "tcp:Main.Ads", "event": "failed",
            "peer": "plc7.plant.local:48898", "error": "CannotResolve",
            "text": "cannot resolve plc7.plant.local", "attempts": 4, "repeats": 3,
            "time_ns": 5_000_000})
    );

    let by_the_block = RuntimeEvent::Socket {
        record: Box::new(SocketRecord {
            local: Some("10.0.0.2:50313".parse().expect("an address")),
            error: Some(Cause::None),
            open_ms: Some(2_000),
            carried: Some(Carried::default()),
            ..record(Kind::Closed, "tcp:Main.Client", "10.0.0.5:2000")
        }),
        time,
    };
    assert_eq!(
        runtime_event_to_json(by_the_block),
        json!({"type": "socket", "link": "tcp:Main.Client", "event": "closed",
            "local": "10.0.0.2:50313", "peer": "10.0.0.5:2000", "error": "None",
            "open_ms": 2_000, "bytes_in": 0, "bytes_out": 0, "time_ns": 5_000_000})
    );

    let connected = RuntimeEvent::Socket {
        record: Box::new(SocketRecord {
            local: Some("10.0.0.2:50314".parse().expect("an address")),
            attempts: Some(37),
            down_ms: Some(185_000),
            ..record(Kind::Connected, "tcp:Main.Client", "10.0.0.5:2000")
        }),
        time,
    };
    assert_eq!(
        runtime_event_to_json(connected),
        json!({"type": "socket", "link": "tcp:Main.Client", "event": "connected",
            "local": "10.0.0.2:50314", "peer": "10.0.0.5:2000", "attempts": 37,
            "down_ms": 185_000, "time_ns": 5_000_000})
    );
}

/// Catches a failed attempt to a name given without the address the name resolved to, which the
/// attempt tried last, or given it in another form than the `peer`'s address and port (§8 item 2).
#[test]
fn a_failed_attempt_to_a_name_gives_the_address_it_tried() {
    let failed = RuntimeEvent::Socket {
        record: Box::new(SocketRecord {
            address: Some("10.0.1.7:4001".parse().expect("an address")),
            error: Some(Cause::Refused),
            text: Some("connection refused by scale.plant.local:4001".to_string()),
            attempts: Some(1),
            ..record(Kind::Failed, "tcp:P1.Scale", "scale.plant.local:4001")
        }),
        time: Duration::from_millis(5),
    };
    assert_eq!(
        runtime_event_to_json(failed),
        json!({"type": "socket", "link": "tcp:P1.Scale", "event": "failed",
            "peer": "scale.plant.local:4001", "address": "10.0.1.7:4001", "error": "Refused",
            "text": "connection refused by scale.plant.local:4001", "attempts": 1,
            "time_ns": 5_000_000})
    );
}
