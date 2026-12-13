//! `comm.traffic` (Engineer): the traffic a TCP or UDP block keeps, oldest first, a part at a time
//! (specification 49 §8 item 3). A client follows it as it comes with `after`, the number of the
//! last piece it took, and learns from `lost` that pieces it had not taken were displaced.

use alloc::format;
use alloc::string::{String, ToString};

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use serde_json::{json, Map, Value as JsonValue};
use trust_runtime_core::sockets::traffic::{Content, Part, Piece};

use crate::events::socket_members;
use crate::ports::ResourcePort;
use crate::protocol::ControlResponse;
use crate::status::{invalid_params, validate_object_fields};

/// The code of the refusal for a link that no TCP or UDP block of the program has.
pub const NO_TRAFFIC: &str = "no_traffic";

/// Answers `comm.traffic` `{"link": "<name>", "after": <n>}`: the part of the block's traffic that
/// follows piece `after`, or that starts with its oldest piece.
#[must_use]
pub fn read<H: ResourcePort>(id: u64, params: Option<&JsonValue>, host: &H) -> ControlResponse {
    let (link, after) = match parse(params) {
        Ok(read) => read,
        Err(reason) => return invalid_params(id, &reason),
    };
    match host.traffic_part(&link, after) {
        Some(part) => ControlResponse::ok(id, part_json(&part)),
        None => ControlResponse::error_with_code(
            id,
            format!("no traffic for '{link}': no TCP or UDP block has this link"),
            NO_TRAFFIC,
        ),
    }
}

/// `comm.traffic`'s parameters: `link`, a link's name, and `after`, a piece's number.
fn parse(params: Option<&JsonValue>) -> Result<(String, Option<u64>), String> {
    let params = params.ok_or("missing params")?;
    validate_object_fields(params, &["link", "after"], &["link", "after"])?;
    let link = params
        .get("link")
        .ok_or("missing link")?
        .as_str()
        .ok_or("link must be a link's name")?;
    let after = match params.get("after") {
        None => None,
        Some(after) => Some(after.as_u64().ok_or("after must be a piece's number")?),
    };
    Ok((link.to_string(), after))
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
        Content::Bytes {
            direction,
            cycle,
            data,
        } => json!({
            "seq": piece.seq,
            "time_us": piece.time_us,
            "cycle": cycle,
            "direction": direction.name(),
            "data": STANDARD.encode(data),
        }),
        Content::Event(record) => json!({
            "seq": piece.seq,
            "time_us": piece.time_us,
            "event": JsonValue::Object(socket_members(record)),
        }),
    }
}

#[cfg(test)]
mod tests;
