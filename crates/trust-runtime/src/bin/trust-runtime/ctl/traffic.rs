//! `trust-runtime ctl traffic <link>`: prints the traffic that a socket block keeps, oldest first,
//! a piece per line (specification 49 §8 item 3).
//!
//! `comm.traffic` answers the traffic in parts: each next request asks for the pieces after the
//! last one answered, until an answer holds none.

use anyhow::{anyhow, bail};
use base64::Engine as _;
use serde_json::{json, Value};
use trust_runtime_client::ControlClient;

use super::install::{connect, step_failed};
use super::ResolvedControlTarget;

/// A part of the traffic as the command prints it.
#[derive(Debug, PartialEq, Eq)]
struct Part {
    /// Its pieces, a line each.
    lines: Vec<String>,
    /// The number of its last piece, which the next request follows on from.
    next: u64,
    /// Whether pieces after the requested one were displaced before the request.
    lost: bool,
}

/// Prints the traffic of the block whose link is `link`, of the runtime at `target`.
///
/// # Errors
///
/// A request the runtime refuses, such as for a link that no TCP or UDP block has, and an answer
/// that is not a part of the traffic.
pub(super) fn run(target: &ResolvedControlTarget, link: &str) -> anyhow::Result<()> {
    let (mut client, _) = connect(&target.endpoint, target.auth_token.as_deref())?;
    let mut after = None;
    loop {
        let part = read(&mut client, link, after)?;
        if part.lost {
            eprintln!(
                "pieces after {} were displaced before they were read",
                after.unwrap_or(0)
            );
        }
        if part.lines.is_empty() {
            return Ok(());
        }
        for line in &part.lines {
            outln!("{line}");
        }
        after = Some(part.next);
    }
}

/// The part of the traffic of `link` after piece `after`, or from its oldest piece.
fn read(client: &mut ControlClient, link: &str, after: Option<u64>) -> anyhow::Result<Part> {
    let mut params = json!({ "link": link });
    if let Some(after) = after {
        params["after"] = json!(after);
    }
    let answer = client
        .request("comm.traffic", Some(params))
        .map_err(|error| step_failed("comm.traffic", &error))?;
    part(&answer)
}

/// The lines of an answer of `comm.traffic`, with its `next` and its `lost`.
fn part(answer: &Value) -> anyhow::Result<Part> {
    let (Some(pieces), Some(next)) = (
        answer.get("pieces").and_then(Value::as_array),
        answer.get("next").and_then(Value::as_u64),
    ) else {
        bail!("comm.traffic answered no part of the traffic: {answer}");
    };
    Ok(Part {
        lines: pieces.iter().map(line).collect::<anyhow::Result<_>>()?,
        next,
        lost: answer.get("lost").and_then(Value::as_bool) == Some(true),
    })
}

/// A piece as a line: its number and its time in UTC with microseconds, then for bytes its cycle,
/// `in` or `out`, its length and its bytes in hexadecimal and as text, a byte outside printable
/// ASCII as `.`; for an event its members.
fn line(piece: &Value) -> anyhow::Result<String> {
    let number = |key: &str| piece.get(key).and_then(Value::as_u64);
    let (Some(seq), Some(time_us)) = (number("seq"), number("time_us")) else {
        bail!("comm.traffic answered a piece without its number or its time: {piece}");
    };
    let time = utc(time_us);
    if let Some(event) = piece.get("event") {
        return Ok(format!("{seq} {time} {event}"));
    }
    let (Some(cycle), Some(direction), Some(data)) = (
        number("cycle"),
        piece.get("direction").and_then(Value::as_str),
        piece.get("data").and_then(Value::as_str),
    ) else {
        bail!("comm.traffic answered a piece without its cycle, direction or bytes: {piece}");
    };
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .map_err(|error| anyhow!("comm.traffic answered bytes that are not base64: {error}"))?;
    let hex: Vec<String> = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    let text: String = bytes
        .iter()
        .map(|&byte| {
            if (0x20..=0x7e).contains(&byte) {
                char::from(byte)
            } else {
                '.'
            }
        })
        .collect();
    Ok(format!(
        "{seq} {time} cycle {cycle} {direction} {} {} |{text}|",
        bytes.len(),
        hex.join(" ")
    ))
}

/// `time_us`, microseconds since 1970, as ISO 8601 in UTC with microseconds:
/// `2026-12-13T10:15:42.123456Z`.
fn utc(time_us: u64) -> String {
    let at = time::OffsetDateTime::from_unix_timestamp_nanos(i128::from(time_us) * 1_000)
        .unwrap_or(time::OffsetDateTime::UNIX_EPOCH);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:06}Z",
        at.year(),
        u8::from(at.month()),
        at.day(),
        at.hour(),
        at.minute(),
        at.second(),
        at.microsecond()
    )
}

#[cfg(test)]
#[path = "traffic_tests.rs"]
mod tests;
