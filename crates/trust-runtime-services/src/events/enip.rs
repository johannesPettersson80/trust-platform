//! The `enip` event: what a link of the EtherNet/IP driver recorded, and its JSON form in
//! `events.tail` (specification 50 §8 item 2).

use alloc::string::String;

use serde_json::json;
use trust_runtime_core::throttle::Repeats;
use trust_runtime_core::value::Duration;

/// What an EtherNet/IP link recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnipEvent {
    /// A session opened.
    Connected,
    /// A failure: the first after the link was up or started, and each change of its cause.
    Failed,
    /// A session ended.
    Closed,
    /// A cyclic point's quality became `Error`.
    PointFailed,
    /// A cyclic point in `Error` became `Good` again.
    PointRecovered,
}

impl EnipEvent {
    /// The name in the event's `event` member.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Connected => "connected",
            Self::Failed => "failed",
            Self::Closed => "closed",
            Self::PointFailed => "point_failed",
            Self::PointRecovered => "point_recovered",
        }
    }
}

/// An event an EtherNet/IP link records, with the members that apply to its kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnipRecord {
    /// The link's name, `enip:<name>` for a cyclic connection or `enip_msg:<path>` for a block.
    pub link: String,
    /// What happened.
    pub event: EnipEvent,
    /// The controller's address and port, `<host>:<port>`.
    pub peer: String,
    /// The controller's slot.
    pub slot: Option<u8>,
    /// The session handle, for an opened session.
    pub session: Option<u32>,
    /// The variable of a cyclic point, for a point's event.
    pub point: Option<String>,
    /// The cause's name, `RouteFailed`; none when the runtime ended the session.
    pub error: Option<String>,
    /// The cause's text, the link's `LastError`.
    pub text: Option<String>,
    /// The failed attempts since the link was last up, after a failure.
    pub attempts: Option<u32>,
    /// How long the link was down before the session opened, after a failure.
    pub down_ms: Option<u64>,
    /// How long the ended session was open.
    pub open_ms: Option<u64>,
    /// How many events of its kind came while the link counted them, the record being the last
    /// (specification 50 §8 item 2).
    pub repeats: Option<u32>,
}

impl Repeats for EnipRecord {
    fn set_repeats(&mut self, count: u32) {
        self.repeats = Some(count);
    }
}

/// The JSON form of an `enip` event: its type, the members that apply to its kind, and its time.
pub(super) fn json(record: &EnipRecord, time: Duration) -> serde_json::Value {
    let mut members = serde_json::Map::new();
    members.insert(String::from("type"), json!("enip"));
    members.extend(members_of(record));
    members.insert(String::from("time_ns"), json!(time.as_nanos()));
    serde_json::Value::Object(members)
}

/// The members of an `enip` event that apply to its kind, and no others.
#[must_use]
pub fn members_of(record: &EnipRecord) -> serde_json::Map<String, serde_json::Value> {
    let mut members = serde_json::Map::new();
    let mut put = |name: &str, value: serde_json::Value| {
        members.insert(String::from(name), value);
    };
    put("link", json!(record.link));
    put("event", json!(record.event.name()));
    put("peer", json!(record.peer));
    if let Some(slot) = record.slot {
        put("slot", json!(slot));
    }
    if let Some(session) = record.session {
        put("session", json!(session));
    }
    if let Some(point) = &record.point {
        put("point", json!(point));
    }
    if let Some(error) = &record.error {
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
    if let Some(repeats) = record.repeats {
        put("repeats", json!(repeats));
    }
    members
}
