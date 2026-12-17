//! What a Siemens S7 connection's link records in the event store (specification 51 §8 item 2): the
//! openings and ends of its connection, its failed attempts, the points the CPU refuses and the
//! requests of the blocks that fail.

use alloc::string::String;

use serde_json::json;
use trust_runtime_core::throttle::Repeats;
use trust_runtime_core::value::Duration;

/// An event of an S7 connection's link, with the members that apply to its kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct S7Record {
    /// The link's name, for example `s7:press1`.
    pub link: String,
    /// The kind: `connected`, `closed`, `failed`, `point_failed` or `request_failed`.
    pub event: &'static str,
    /// This runtime's address and port, for an opened or an ended connection.
    pub local: Option<String>,
    /// The address and port the connection reached; for `failed` the connection's `host` and
    /// `port`.
    pub peer: String,
    /// The PDU size of an opened connection.
    pub pdu: Option<u16>,
    /// The global of the point the CPU refused.
    pub point: Option<String>,
    /// The instance path of the block whose request failed.
    pub block: Option<String>,
    /// The address of the point or the request.
    pub address: Option<String>,
    /// The `ErrorID` name of the cause; `None` for a connection the runtime closed.
    pub error: Option<&'static str>,
    /// The cause in words, `LastError`.
    pub text: Option<String>,
    /// The failed attempts since the connection was last open.
    pub attempts: Option<u32>,
    /// How long the link was down before the connection opened, in milliseconds.
    pub down_ms: Option<u64>,
    /// How long the ended connection was open, in milliseconds.
    pub open_ms: Option<u64>,
    /// The bytes the ended connection received.
    pub bytes_in: Option<u64>,
    /// The bytes the ended connection sent.
    pub bytes_out: Option<u64>,
    /// How many of its kind came while the link counted them, the record being the last
    /// (specification 51 §8 item 2).
    pub repeats: Option<u32>,
}

impl Repeats for S7Record {
    fn set_repeats(&mut self, count: u32) {
        self.repeats = Some(count);
    }
}

/// The JSON form of an `s7` event: its type, the members that apply to its kind, and its time.
pub(super) fn s7_json(record: &S7Record, time: Duration) -> serde_json::Value {
    let mut members = serde_json::Map::new();
    members.insert(String::from("type"), json!("s7"));
    members.extend(s7_members(record));
    members.insert(String::from("time_ns"), json!(time.as_nanos()));
    serde_json::Value::Object(members)
}

/// The members of an S7 link's event that apply to its kind, and no others, which the event store
/// and the link's traffic give alike (specification 51 §8 items 2 and 3).
#[must_use]
pub fn s7_members(record: &S7Record) -> serde_json::Map<String, serde_json::Value> {
    let mut members = serde_json::Map::new();
    let mut put = |name: &str, value: serde_json::Value| {
        members.insert(String::from(name), value);
    };
    put("link", json!(record.link));
    put("event", json!(record.event));
    if let Some(local) = &record.local {
        put("local", json!(local));
    }
    put("peer", json!(record.peer));
    if let Some(pdu) = record.pdu {
        put("pdu", json!(pdu));
    }
    if let Some(point) = &record.point {
        put("point", json!(point));
    }
    if let Some(block) = &record.block {
        put("block", json!(block));
    }
    if let Some(address) = &record.address {
        put("address", json!(address));
    }
    if let Some(error) = record.error {
        put("error", json!(error));
    }
    if let Some(text) = &record.text {
        put("text", json!(text));
    }
    if let Some(attempts) = record.attempts {
        put("attempts", json!(attempts));
    }
    if let Some(down_ms) = record.down_ms {
        put("down_ms", json!(down_ms));
    }
    if let Some(open_ms) = record.open_ms {
        put("open_ms", json!(open_ms));
    }
    if let Some(bytes_in) = record.bytes_in {
        put("bytes_in", json!(bytes_in));
    }
    if let Some(bytes_out) = record.bytes_out {
        put("bytes_out", json!(bytes_out));
    }
    if let Some(repeats) = record.repeats {
        put("repeats", json!(repeats));
    }
    members
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(event: &'static str) -> S7Record {
        S7Record {
            link: String::from("s7:press1"),
            event,
            local: None,
            peer: String::from("10.0.1.7:102"),
            pdu: None,
            point: None,
            block: None,
            address: None,
            error: None,
            text: None,
            attempts: None,
            down_ms: None,
            open_ms: None,
            bytes_in: None,
            bytes_out: None,
            repeats: None,
        }
    }

    /// The example of specification 51 §8 item 2, member for member: a `point_failed` event gives
    /// its link, kind, peer, point, address, error and text, and its time, and no other member.
    /// Catches a member named otherwise, or one given for a kind it does not apply to.
    #[test]
    fn a_point_failed_event_is_the_specifications_example() {
        let event = S7Record {
            point: Some(String::from("press1_speed")),
            address: Some(String::from("DB10.DBD4")),
            error: Some("AddressOutOfRange"),
            text: Some(String::from(
                "DB10.DBD4 (press1_speed): address out of range (item error 0x05)",
            )),
            ..record("point_failed")
        };
        assert_eq!(
            s7_json(&event, Duration::from_nanos(8_016_000_000_000)),
            json!({
                "type": "s7",
                "link": "s7:press1",
                "event": "point_failed",
                "peer": "10.0.1.7:102",
                "point": "press1_speed",
                "address": "DB10.DBD4",
                "error": "AddressOutOfRange",
                "text": "DB10.DBD4 (press1_speed): address out of range (item error 0x05)",
                "time_ns": 8_016_000_000_000_u64,
            })
        );
    }

    /// A `closed` event gives its local address, how long it was open and the bytes each way, and
    /// a `connected` one its PDU size, as §8 item 2 lists them.
    #[test]
    fn a_connection_event_gives_the_members_of_its_kind() {
        let closed = S7Record {
            local: Some(String::from("10.0.1.20:51000")),
            error: Some("ConnectionLost"),
            open_ms: Some(8_000),
            bytes_in: Some(1_200),
            bytes_out: Some(380),
            repeats: Some(3),
            ..record("closed")
        };
        let members = s7_members(&closed);
        assert_eq!(members["local"], "10.0.1.20:51000");
        assert_eq!(members["open_ms"], 8_000);
        assert_eq!(members["bytes_in"], 1_200);
        assert_eq!(members["bytes_out"], 380);
        assert_eq!(members["repeats"], 3);
        assert!(!members.contains_key("pdu"));
        let connected = S7Record {
            pdu: Some(480),
            attempts: Some(2),
            down_ms: Some(9_000),
            ..record("connected")
        };
        let members = s7_members(&connected);
        assert_eq!(members["pdu"], 480);
        assert_eq!(members["attempts"], 2);
        assert_eq!(members["down_ms"], 9_000);
        assert!(!members.contains_key("bytes_in"));
    }
}
