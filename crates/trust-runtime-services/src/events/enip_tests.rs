//! Specification 50 §8 item 2: the JSON form of an `enip` event in `events.tail`, its members those
//! that apply to its kind and no others. Each expected value is the specification's example, or
//! worked out by hand from the item's member list.

use alloc::string::{String, ToString};

use serde_json::json;
use trust_runtime_core::value::Duration;

use super::*;

fn record(event: EnipEvent, link: &str, peer: &str) -> EnipRecord {
    EnipRecord {
        link: link.to_string(),
        event,
        peer: peer.to_string(),
        slot: None,
        session: None,
        point: None,
        error: None,
        text: None,
        attempts: None,
        down_ms: None,
        open_ms: None,
        dropped: None,
    }
}

/// Catches a member missing from or renamed in the specification's own example of a `failed`
/// event, and a time that is not in nanoseconds.
#[test]
fn the_specifications_failed_event_has_its_exact_json() {
    let event = RuntimeEvent::Enip {
        record: Box::new(EnipRecord {
            slot: Some(3),
            error: Some(String::from("RouteFailed")),
            text: Some(String::from(
                "192.168.1.10 cannot reach slot 3: connection failure, link address not valid (16#01, 16#0312)",
            )),
            attempts: Some(1),
            ..record(EnipEvent::Failed, "enip:line1", "192.168.1.10:44818")
        }),
        time: Duration::from_secs(2),
    };
    assert_eq!(
        runtime_event_to_json(event),
        json!({"type": "enip", "link": "enip:line1", "event": "failed",
            "peer": "192.168.1.10:44818", "slot": 3, "error": "RouteFailed",
            "text": "192.168.1.10 cannot reach slot 3: connection failure, link address not valid (16#01, 16#0312)",
            "attempts": 1, "time_ns": 2_000_000_000_i64})
    );
}

/// Catches members that do not apply given as null or zero, and a name of an event that is not
/// the specification's: a session that opened after failures gives `session`, `attempts` and
/// `down_ms` and no `error`; one the runtime ended gives `open_ms` and neither `error` nor `text`;
/// a point's event gives its `point`; and the events a link left out are given as `dropped`.
#[test]
fn each_event_gives_only_the_members_that_apply() {
    let time = Duration::from_millis(5);
    let connected = RuntimeEvent::Enip {
        record: Box::new(EnipRecord {
            slot: Some(0),
            session: Some(0x1234_5678),
            attempts: Some(4),
            down_ms: Some(12_000),
            ..record(EnipEvent::Connected, "enip:line1", "10.0.0.5:44818")
        }),
        time,
    };
    assert_eq!(
        runtime_event_to_json(connected),
        json!({"type": "enip", "link": "enip:line1", "event": "connected",
            "peer": "10.0.0.5:44818", "slot": 0, "session": 305_419_896_u32,
            "attempts": 4, "down_ms": 12_000, "time_ns": 5_000_000_i64})
    );
    let closed = RuntimeEvent::Enip {
        record: Box::new(EnipRecord {
            slot: Some(0),
            open_ms: Some(8_013_000),
            ..record(EnipEvent::Closed, "enip:line1", "10.0.0.5:44818")
        }),
        time,
    };
    assert_eq!(
        runtime_event_to_json(closed),
        json!({"type": "enip", "link": "enip:line1", "event": "closed",
            "peer": "10.0.0.5:44818", "slot": 0, "open_ms": 8_013_000,
            "time_ns": 5_000_000_i64})
    );
    let point = RuntimeEvent::Enip {
        record: Box::new(EnipRecord {
            point: Some(String::from("line1_speed")),
            error: Some(String::from("TagNotFound")),
            text: Some(String::from("tag Speed not found in the controller")),
            dropped: Some(7),
            ..record(EnipEvent::PointFailed, "enip:line1", "10.0.0.5:44818")
        }),
        time,
    };
    assert_eq!(
        runtime_event_to_json(point),
        json!({"type": "enip", "link": "enip:line1", "event": "point_failed",
            "peer": "10.0.0.5:44818", "point": "line1_speed", "error": "TagNotFound",
            "text": "tag Speed not found in the controller", "dropped": 7,
            "time_ns": 5_000_000_i64})
    );
    let recovered = RuntimeEvent::Enip {
        record: Box::new(EnipRecord {
            point: Some(String::from("line1_speed")),
            ..record(EnipEvent::PointRecovered, "enip:line1", "10.0.0.5:44818")
        }),
        time,
    };
    assert_eq!(
        runtime_event_to_json(recovered),
        json!({"type": "enip", "link": "enip:line1", "event": "point_recovered",
            "peer": "10.0.0.5:44818", "point": "line1_speed", "time_ns": 5_000_000_i64})
    );
}
