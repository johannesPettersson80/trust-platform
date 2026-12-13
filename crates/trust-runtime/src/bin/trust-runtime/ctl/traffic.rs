//! `trust-runtime ctl traffic <link>`: prints the traffic that a socket block keeps, oldest first,
//! a piece per line, or with `--pcapng` saves it as a pcapng file (specification 49 §8 item 3).
//!
//! `comm.traffic` answers the traffic in parts: each next request asks for the pieces after the
//! last one answered, until an answer holds none. With `"format": "pcapng"` the runtime takes the
//! traffic kept at that moment as its capture, whose file is then read part by part as a trace's
//! is, each part's CRC-32 and the whole file's SHA-256 checked before the file is written.

use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Context as _};
use base64::Engine as _;
use serde_json::{json, Value};
use trust_runtime_client::trace::{read_parts, File};
use trust_runtime_client::ControlClient;

use super::install::{connect, step_failed};
use super::record::now_utc_secs;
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

/// Saves the traffic that the block whose link is `link` keeps now, of the runtime at `target`, as
/// a pcapng file in `out`, by default `traffic-<UTC date and time>.pcapng` in the current folder.
///
/// # Errors
///
/// A request the runtime refuses, such as for a link that no TCP or UDP block has, a part of the
/// file that is not whole, a file with another length or SHA-256 than the runtime gave, and a file
/// that cannot be written.
pub(super) fn capture(
    target: &ResolvedControlTarget,
    link: &str,
    out: Option<&Path>,
) -> anyhow::Result<()> {
    let (mut client, _) = connect(&target.endpoint, target.auth_token.as_deref())?;
    let answer = client
        .request(
            "comm.traffic",
            Some(json!({ "link": link, "format": "pcapng" })),
        )
        .map_err(|error| step_failed("comm.traffic", &error))?;
    let taken = taken(&answer)?;
    let file = read_parts(
        &mut client,
        &File {
            name: "the capture",
            request: "comm.traffic",
            params: [(String::from("capture"), json!(taken.capture))]
                .into_iter()
                .collect(),
            bytes: taken.bytes,
            sha256: &taken.sha256,
        },
    )
    .map_err(|error| step_failed("comm.traffic", &error))?;
    let path = out.map_or_else(|| default_file(now_utc_secs()), Path::to_path_buf);
    std::fs::write(&path, &file).with_context(|| format!("cannot write {}", path.display()))?;
    outln!(
        "saved the traffic of {link} to {}, {} bytes",
        path.display(),
        file.len()
    );
    Ok(())
}

/// The capture that the runtime took: its id, its file's length and its file's SHA-256.
#[derive(Debug, PartialEq, Eq)]
struct Taken {
    capture: u64,
    bytes: usize,
    sha256: String,
}

/// The capture that an answer of `comm.traffic` with `"format": "pcapng"` names.
fn taken(answer: &Value) -> anyhow::Result<Taken> {
    let capture = answer.get("capture").and_then(Value::as_u64);
    let bytes = answer
        .get("bytes")
        .and_then(Value::as_u64)
        .and_then(|bytes| usize::try_from(bytes).ok());
    let sha256 = answer.get("sha256").and_then(Value::as_str);
    match (capture, bytes, sha256) {
        (Some(capture), Some(bytes), Some(sha256)) => Ok(Taken {
            capture,
            bytes,
            sha256: sha256.to_string(),
        }),
        _ => bail!("comm.traffic answered no capture: {answer}"),
    }
}

/// `traffic-<UTC date and time>.pcapng` for the UTC time `utc_secs`, named as a trace's file is.
fn default_file(utc_secs: i64) -> PathBuf {
    PathBuf::from(trust_runtime::control::utc_file_name(
        "traffic", "pcapng", utc_secs,
    ))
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
