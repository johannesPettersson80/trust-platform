//! `comm.traffic` (Engineer): the traffic a TCP or UDP block keeps, oldest first, a part at a time
//! (specification 49 §8 item 3). A client follows it as it comes with `after`, the number of the
//! last piece it took, and learns from `lost` that pieces it had not taken were displaced. With
//! `"format": "pcapng"` the runtime takes the traffic kept at that moment as a pcapng file, its
//! capture, whose bytes a client then reads in parts, as `trace.read` answers a trace's.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use serde_json::{json, Map, Value as JsonValue};
use trust_runtime_core::deployment::sha256;
use trust_runtime_core::sockets::history::Record;
use trust_runtime_core::sockets::pcapng;
use trust_runtime_core::sockets::traffic::{Content, Part, Piece};

use crate::events::socket_members;
use crate::ports::{ResourcePort, StatusPort};
use crate::protocol::ControlResponse;
use crate::status::{invalid_params, validate_object_fields};
use crate::trace::requests::{part_json as file_part_json, PART_BYTES};
use crate::transfer::wire::hex_text;

/// The code of the refusal for a link that no TCP or UDP block of the program has.
pub const NO_TRAFFIC: &str = "no_traffic";

/// The code of the refusal for a capture that the runtime does not keep.
pub const UNKNOWN_CAPTURE: &str = "unknown_capture";

/// What a `comm.traffic` request asks.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Request {
    /// The part of a block's traffic that follows a piece, or that starts with its oldest piece.
    Part { link: String, after: Option<u64> },
    /// The block's traffic kept now, as a pcapng file.
    Capture { link: String },
    /// The bytes of a capture's file from an offset.
    CapturePart { capture: u64, offset: usize },
}

/// Answers `comm.traffic`: `{"link": "<name>", "after": <n>}` with the part of the block's traffic
/// that follows piece `after`, or that starts with its oldest piece; `{"link": "<name>",
/// "format": "pcapng"}` with the capture of its traffic, `{"capture": <id>, "bytes": L, "sha256":
/// "..."}`; `{"capture": <id>, "offset": o}` with the bytes of that capture's file from `o`.
#[must_use]
pub fn read<H: ResourcePort + StatusPort>(
    id: u64,
    params: Option<&JsonValue>,
    host: &H,
) -> ControlResponse {
    let request = match parse(params) {
        Ok(request) => request,
        Err(reason) => return invalid_params(id, &reason),
    };
    match request {
        Request::Part { link, after } => match host.traffic_part(&link, after) {
            Some(part) => ControlResponse::ok(id, part_json(&part)),
            None => no_traffic(id, &link),
        },
        Request::Capture { link } => capture(id, &link, host),
        Request::CapturePart { capture, offset } => capture_part(id, capture, offset, host),
    }
}

/// Takes the traffic of the block whose link is `link`, as the runtime keeps it now, as a pcapng
/// file, which the runtime keeps as its capture in place of the one before.
fn capture<H: ResourcePort>(id: u64, link: &str, host: &H) -> ControlResponse {
    let Some(pieces) = host.traffic_pieces(link) else {
        return no_traffic(id, link);
    };
    let file = pcapng::write(link, &pieces, &event_text);
    let bytes = file.len();
    let digest = hex_text(&sha256(&file));
    match host.keep_capture(file) {
        Some(capture) => ControlResponse::ok(
            id,
            json!({ "capture": capture, "bytes": bytes, "sha256": digest }),
        ),
        None => ControlResponse::error(
            id,
            "this runtime keeps no capture of the traffic".to_string(),
        ),
    }
}

/// The bytes of the file of the capture `capture` from `offset`, at most as many as a part of a
/// trace's file, as `trace.read` answers them.
fn capture_part<H: ResourcePort + StatusPort>(
    id: u64,
    capture: u64,
    offset: usize,
    host: &H,
) -> ControlResponse {
    let Some(bytes) = host.capture_bytes(capture) else {
        return unknown_capture(id, capture);
    };
    if offset >= bytes {
        return invalid_params(
            id,
            &format!("offset {offset} is past the capture's {bytes} bytes"),
        );
    }
    let part_bytes = host.trace_part_bytes().clamp(1, PART_BYTES);
    let mut part = vec![0; part_bytes.min(bytes - offset)];
    match host.capture_part(capture, offset, &mut part) {
        Some(read) if read == part.len() => ControlResponse::ok(id, file_part_json(offset, &part)),
        _ => unknown_capture(id, capture),
    }
}

/// The comment of an event in the capture: its members, as `trust-runtime ctl traffic` prints
/// them.
fn event_text(record: &Record) -> String {
    JsonValue::Object(socket_members(record)).to_string()
}

fn no_traffic(id: u64, link: &str) -> ControlResponse {
    ControlResponse::error_with_code(
        id,
        format!("no traffic for '{link}': no TCP or UDP block has this link"),
        NO_TRAFFIC,
    )
}

fn unknown_capture(id: u64, capture: u64) -> ControlResponse {
    ControlResponse::error_with_code(
        id,
        format!("no capture {capture}: the runtime keeps its latest capture only"),
        UNKNOWN_CAPTURE,
    )
}

/// `comm.traffic`'s parameters: `link` with `after` or with `"format": "pcapng"`, or `capture`
/// with `offset`.
fn parse(params: Option<&JsonValue>) -> Result<Request, String> {
    const FIELDS: [&str; 5] = ["link", "after", "format", "capture", "offset"];
    let params = params.ok_or("missing params")?;
    validate_object_fields(params, &FIELDS, &FIELDS)?;
    let has = |field: &str| params.get(field).is_some();
    if let Some(capture) = params.get("capture") {
        if has("link") || has("after") || has("format") {
            return Err("capture goes with offset alone".to_string());
        }
        let capture = capture.as_u64().ok_or("capture must be a capture's id")?;
        let offset = params
            .get("offset")
            .ok_or("missing offset")?
            .as_u64()
            .and_then(|offset| usize::try_from(offset).ok())
            .ok_or("offset must be a whole number of bytes")?;
        return Ok(Request::CapturePart { capture, offset });
    }
    if has("offset") {
        return Err("offset goes with capture".to_string());
    }
    let link = params
        .get("link")
        .ok_or("missing link")?
        .as_str()
        .ok_or("link must be a link's name")?
        .to_string();
    let after = match params.get("after") {
        None => None,
        Some(after) => Some(after.as_u64().ok_or("after must be a piece's number")?),
    };
    match params.get("format") {
        None => Ok(Request::Part { link, after }),
        Some(format) if format.as_str() == Some("pcapng") => match after {
            None => Ok(Request::Capture { link }),
            Some(_) => Err("after goes without format".to_string()),
        },
        Some(_) => Err("format must be \"pcapng\"".to_string()),
    }
}

/// A part as `comm.traffic` answers it: its pieces, `next`, and `lost` only when pieces were
/// displaced.
#[must_use]
pub fn part_json(part: &Part) -> JsonValue {
    let mut answer = Map::new();
    answer.insert(
        String::from("pieces"),
        part.pieces.iter().map(piece_json).collect(),
    );
    answer.insert(String::from("next"), json!(part.next));
    if part.lost {
        answer.insert(String::from("lost"), json!(true));
    }
    JsonValue::Object(answer)
}

/// A piece: its bytes, with their cycle and direction and in base64, or an event with the members
/// of the event store's `socket` event (§8 item 2).
fn piece_json(piece: &Piece) -> JsonValue {
    match &piece.content {
        Content::Bytes(bytes) => {
            let mut members = json!({
                "seq": piece.seq,
                "time_us": piece.time_us,
                "cycle": bytes.cycle,
                "direction": bytes.direction.name(),
                "data": STANDARD.encode(&bytes.data),
            });
            // A UDP socket's piece is a datagram, which says where it came from or went to.
            if bytes.datagram {
                members["peer"] = JsonValue::String(bytes.ends.peer.to_string());
            }
            members
        }
        Content::Event(record) => json!({
            "seq": piece.seq,
            "time_us": piece.time_us,
            "event": JsonValue::Object(socket_members(record)),
        }),
    }
}

#[cfg(test)]
mod tests;
