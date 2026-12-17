//! A socket block's traffic as a client reads it (specification 49 §8 item 3). `comm.traffic`
//! answers it in parts, each holding the pieces after the one the client read last; with
//! `"format": "pcapng"` the runtime takes the traffic kept at that moment as a capture, whose file
//! the client reads part by part as it reads a trace's. `trust-runtime ctl traffic` prints the
//! rows, and Devices & Connections lists them and saves the capture (specification 25 §5.15).

use base64::Engine as _;
use serde::Serialize;
use serde_json::{json, Value};

use crate::trace::{read_parts, File};
use crate::{ControlClient, ControlError};

/// The control request that answers a block's traffic.
pub const REQUEST: &str = "comm.traffic";

/// A part of a block's traffic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Part {
    /// Its pieces, a row each, oldest first.
    pub rows: Vec<Row>,
    /// The number of its last piece, which the next request follows on from.
    pub next: u64,
    /// Whether pieces after the requested one were displaced before the request.
    pub lost: bool,
}

/// A piece of the traffic as a row of the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Row {
    /// Its number, from the one count of every block.
    pub seq: u64,
    /// Its time in UTC with microseconds, in ISO 8601: `2026-12-13T10:15:42.123456Z`.
    pub time: String,
    /// Its bytes or its event.
    #[serde(flatten)]
    pub held: Held,
}

/// What a piece holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum Held {
    /// Bytes that went one way.
    Bytes {
        /// The number of the scan they belong to.
        cycle: u64,
        /// `in` or `out`.
        direction: String,
        /// For a UDP datagram, the address and port it came from (`in`) or went to (`out`), such
        /// as `10.0.1.7:5005`; none for the bytes of a TCP connection.
        #[serde(skip_serializing_if = "Option::is_none")]
        peer: Option<String>,
        /// How many bytes.
        length: usize,
        /// The bytes in hexadecimal, two digits a byte, separated by spaces.
        hex: String,
        /// The bytes as text, a byte outside printable ASCII as `.`.
        text: String,
    },
    /// An event of the block's connection.
    Event {
        /// The event's members, as the runtime gives them.
        event: String,
    },
}

impl Row {
    /// The row as `trust-runtime ctl traffic` prints it: its number and its time, then for bytes
    /// their cycle, direction, for a datagram `from` or `to` its peer, then length, hexadecimal and
    /// text; for an event its members.
    #[must_use]
    pub fn line(&self) -> String {
        let Self { seq, time, held } = self;
        match held {
            Held::Bytes {
                cycle,
                direction,
                peer,
                length,
                hex,
                text,
            } => {
                let between = match (peer, direction.as_str()) {
                    (Some(peer), "in") => format!(" from {peer}"),
                    (Some(peer), _) => format!(" to {peer}"),
                    (None, _) => String::new(),
                };
                format!("{seq} {time} cycle {cycle} {direction}{between} {length} {hex} |{text}|")
            }
            Held::Event { event } => format!("{seq} {time} {event}"),
        }
    }
}

/// A capture's pcapng file, read whole and checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Capture {
    /// The file's bytes.
    pub file: Vec<u8>,
    /// The file's SHA-256 in hexadecimal, as the runtime gave it and the file matched it.
    pub sha256: String,
}

/// The part of the traffic of the block whose link is `link` after piece `after`, or from its
/// oldest piece.
///
/// # Errors
///
/// The runtime's refusal, such as for a link that no TCP or UDP block has, a failed transport, and
/// an answer that is no part of the traffic.
pub fn read(
    client: &mut ControlClient,
    link: &str,
    after: Option<u64>,
) -> Result<Part, ControlError> {
    let mut params = json!({ "link": link });
    if let Some(after) = after {
        params["after"] = json!(after);
    }
    part(&client.request(REQUEST, Some(params))?)
}

/// The most parts that [`read_kept`] reads at once: what a computer keeps of one block's traffic,
/// 4,096 pieces or 64 KiB, in parts of at most 256 pieces or 4 KiB (specification 49 §8 item 3).
pub const KEPT_PARTS: usize = 16;

/// The traffic of the block whose link is `link` after piece `after`, or from its oldest piece, as
/// one part: read part by part until a part holds no piece, or until [`KEPT_PARTS`] parts were
/// read, so that traffic that keeps coming never holds the reader. Its `next` is the last part's,
/// and `lost` says whether any part had pieces displaced before it was read.
///
/// # Errors
///
/// As [`read`] for any of the parts.
pub fn read_kept(
    client: &mut ControlClient,
    link: &str,
    after: Option<u64>,
) -> Result<Part, ControlError> {
    let mut kept = Part {
        rows: Vec::new(),
        next: after.unwrap_or(0),
        lost: false,
    };
    let mut after = after;
    for _ in 0..KEPT_PARTS {
        let part = read(client, link, after)?;
        kept.next = part.next;
        kept.lost |= part.lost;
        if part.rows.is_empty() {
            break;
        }
        kept.rows.extend(part.rows);
        after = Some(part.next);
    }
    Ok(kept)
}

/// Takes the traffic that the block whose link is `link` keeps now as a capture, and reads its
/// file part by part, each part's CRC-32 and the whole file's length and SHA-256 checked.
///
/// # Errors
///
/// The runtime's refusal, such as for a link that no TCP or UDP block has, a failed transport, an
/// answer that names no capture, and a part or a file that does not check.
pub fn capture(client: &mut ControlClient, link: &str) -> Result<Capture, ControlError> {
    let answer = client.request(REQUEST, Some(json!({ "link": link, "format": "pcapng" })))?;
    let taken = taken(&answer)?;
    let file = read_parts(
        client,
        &File {
            name: "the capture",
            request: REQUEST,
            params: [(String::from("capture"), json!(taken.capture))]
                .into_iter()
                .collect(),
            bytes: taken.bytes,
            sha256: &taken.sha256,
        },
    )?;
    Ok(Capture {
        file,
        sha256: taken.sha256,
    })
}

/// The capture that the runtime took: its id, its file's length and its file's SHA-256.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Taken {
    pub(crate) capture: u64,
    pub(crate) bytes: usize,
    pub(crate) sha256: String,
}

/// The capture that an answer of `comm.traffic` with `"format": "pcapng"` names.
pub(crate) fn taken(answer: &Value) -> Result<Taken, ControlError> {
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
        _ => Err(ControlError::Malformed(format!(
            "{REQUEST} answered no capture: {answer}"
        ))),
    }
}

/// The rows of an answer of `comm.traffic`, with its `next` and its `lost`.
pub(crate) fn part(answer: &Value) -> Result<Part, ControlError> {
    let (Some(pieces), Some(next)) = (
        answer.get("pieces").and_then(Value::as_array),
        answer.get("next").and_then(Value::as_u64),
    ) else {
        return Err(ControlError::Malformed(format!(
            "{REQUEST} answered no part of the traffic: {answer}"
        )));
    };
    Ok(Part {
        rows: pieces.iter().map(row).collect::<Result<_, _>>()?,
        next,
        lost: answer.get("lost").and_then(Value::as_bool) == Some(true),
    })
}

/// A piece of an answer as a row.
pub(crate) fn row(piece: &Value) -> Result<Row, ControlError> {
    let malformed =
        |what: &str| ControlError::Malformed(format!("{REQUEST} answered a piece {what}: {piece}"));
    let number = |key: &str| piece.get(key).and_then(Value::as_u64);
    let (Some(seq), Some(time_us)) = (number("seq"), number("time_us")) else {
        return Err(malformed("without its number or its time"));
    };
    let time = utc(time_us);
    if let Some(event) = piece.get("event") {
        return Ok(Row {
            seq,
            time,
            held: Held::Event {
                event: event.to_string(),
            },
        });
    }
    let (Some(cycle), Some(direction), Some(data)) = (
        number("cycle"),
        piece.get("direction").and_then(Value::as_str),
        piece.get("data").and_then(Value::as_str),
    ) else {
        return Err(malformed("without its cycle, direction or bytes"));
    };
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .map_err(|_| malformed("whose bytes are not base64"))?;
    let hex: Vec<String> = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    let text = bytes
        .iter()
        .map(|&byte| {
            if (0x20..=0x7e).contains(&byte) {
                char::from(byte)
            } else {
                '.'
            }
        })
        .collect();
    Ok(Row {
        seq,
        time,
        held: Held::Bytes {
            cycle,
            direction: direction.to_string(),
            peer: piece
                .get("peer")
                .and_then(Value::as_str)
                .map(str::to_string),
            length: bytes.len(),
            hex: hex.join(" "),
            text,
        },
    })
}

/// `time_us`, microseconds since 1970, as ISO 8601 in UTC with microseconds:
/// `2026-12-13T10:15:42.123456Z`. Devices & Connections gives when a link's bytes last went so too
/// (specification 49 §8 item 7).
#[must_use]
pub fn utc(time_us: u64) -> String {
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
