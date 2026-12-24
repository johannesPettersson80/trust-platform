//! `enip.toml`: the connections to Logix controllers and the points of each (specification 50 §5
//! item 2). Every key is checked when the file is read, and a refusal names the connection, the
//! point and the key.

use std::collections::BTreeSet;
use std::time::Duration;

use trust_enip::path;
use trust_enip::Writer;

use crate::config::Refused;
use crate::error::RuntimeError;

/// The TCP port of EtherNet/IP's explicit messages, the default of `port`.
pub const DEFAULT_PORT: u16 = trust_enip::encap::PORT;
/// The default of `cycle_ms`.
pub const DEFAULT_CYCLE_MS: u64 = 100;
/// The least `cycle_ms`.
pub const MIN_CYCLE_MS: u64 = 10;
/// The default of `timeout_ms`.
pub const DEFAULT_TIMEOUT_MS: u64 = 1_000;
/// The least `timeout_ms`.
pub const MIN_TIMEOUT_MS: u64 = 10;
/// The default of `retry_ms`.
pub const DEFAULT_RETRY_MS: u64 = 5_000;
/// The least `retry_ms`.
pub const MIN_RETRY_MS: u64 = 100;
/// The greatest of the three times, one hour, which no controller needs more of.
pub const MAX_MS: u64 = 3_600_000;

const CONNECTION_KEYS: [&str; 8] = [
    "name",
    "host",
    "port",
    "slot",
    "cycle_ms",
    "timeout_ms",
    "retry_ms",
    "points",
];
const POINT_KEYS: [&str; 4] = ["var", "tag", "type", "access"];
/// The types that a point's `type` names: those of a global that takes one value of a tag (§4 item
/// 2).
pub(crate) const POINT_TYPES: [&str; 16] = [
    "BOOL", "SINT", "INT", "DINT", "LINT", "USINT", "UINT", "UDINT", "ULINT", "REAL", "LREAL",
    "BYTE", "WORD", "DWORD", "LWORD", "STRING",
];

/// Inspector fields from the two key lists checked by the EtherNet/IP reader.
#[must_use]
pub fn enip_toml_schema() -> serde_json::Value {
    use serde_json::{json, Map};
    let points = POINT_KEYS
        .map(|key| {
            (
                key.to_owned(),
                match key {
                    "access" => json!({"type":"string","enum":["read","write","read_write"]}),
                    "type" => json!({"type":"string","enum":POINT_TYPES}),
                    _ => json!({"type":"string"}),
                },
            )
        })
        .into_iter()
        .collect::<Map<_, _>>();
    let connection = CONNECTION_KEYS.map(|key| (key.to_owned(), match key {
        "name" | "host" => json!({"type":"string"}),
        "points" => json!({"type":"array","items":{"type":"object","properties":points,"required":["var","tag"]}}),
        _ => json!({"type":"integer"}),
    })).into_iter().collect::<Map<_,_>>();
    json!({"type":"object","properties":{"connections":{"type":"array","items":{
        "type":"object","properties":connection,"required":["name","host","points"]
    }}}})
}

/// Which way a point's value goes (`access`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// From the controller into the global.
    Read,
    /// From the global to the controller.
    Write,
    /// Both ways.
    ReadWrite,
}

impl Access {
    /// Whether the controller's value goes into the global.
    #[must_use]
    pub fn reads(self) -> bool {
        matches!(self, Self::Read | Self::ReadWrite)
    }

    /// Whether the global's value goes to the controller.
    #[must_use]
    pub fn writes(self) -> bool {
        matches!(self, Self::Write | Self::ReadWrite)
    }
}

/// A point: a global of the program bound to a tag of the controller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnipPoint {
    /// The global's name.
    pub var: String,
    /// The tag's name, which §4 item 1 checked.
    pub tag: String,
    /// The type that truST declares the global with; `None` for one that the program declares
    /// itself.
    pub ty: Option<&'static str>,
    /// Which way the value goes.
    pub access: Access,
}

/// A connection to one controller and the points it exchanges.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnipConnection {
    /// The connection's name; its link is `enip:<name>`.
    pub name: String,
    /// The controller's address, or its Ethernet module's.
    pub host: String,
    /// The TCP port.
    pub port: u16,
    /// The controller's slot in the chassis.
    pub slot: u8,
    /// How often the points are exchanged.
    pub cycle: Duration,
    /// How long a connection attempt and a reply may take.
    pub timeout: Duration,
    /// How long the connection waits after a failure before it connects again.
    pub retry: Duration,
    /// The points, at least one.
    pub points: Vec<EnipPoint>,
}

/// The connections of `enip.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EnipConfig {
    /// The connections, in the file's order.
    pub connections: Vec<EnipConnection>,
}

/// The configuration that `text`, the text of an `enip.toml`, gives.
///
/// # Errors
///
/// [`RuntimeError::InvalidConfig`] for text that is no TOML, a key that is not the file's, a
/// missing or duplicate name or `var`, a malformed tag and a value out of range, each naming the
/// connection, the point and the key.
pub fn parse_enip_toml(text: &str) -> Result<EnipConfig, RuntimeError> {
    read_enip_toml(text).map_err(|refused| match refused {
        Refused::Toml(error) => RuntimeError::InvalidConfig(format!("enip.toml: {error}").into()),
        Refused::Settings(RuntimeError::InvalidConfig(reason)) => {
            RuntimeError::InvalidConfig(format!("enip.toml: {reason}").into())
        }
        Refused::Settings(other) => other,
    })
}

/// `enip.toml`'s text as the runtime reads it, or how the reading failed.
pub(crate) fn read_enip_toml(text: &str) -> Result<EnipConfig, Refused> {
    let root: toml::Table = text.parse().map_err(Refused::Toml)?;
    config_of(&root).map_err(|reason| Refused::Settings(RuntimeError::InvalidConfig(reason.into())))
}

fn config_of(root: &toml::Table) -> Result<EnipConfig, String> {
    if let Some(key) = root.keys().find(|key| *key != "connections") {
        return Err(format!(
            "unknown key '{key}': the file holds [[connections]] only"
        ));
    }
    let connections = match root.get("connections") {
        Some(toml::Value::Array(connections)) if !connections.is_empty() => connections,
        _ => return Err("no [[connections]]: list at least one connection".into()),
    };
    let mut names = BTreeSet::new();
    let mut vars = BTreeSet::new();
    let mut parsed = Vec::with_capacity(connections.len());
    for (index, connection) in connections.iter().enumerate() {
        let table = connection
            .as_table()
            .ok_or_else(|| format!("connection #{}: expected a table", index + 1))?;
        let connection = parse_connection(table, index + 1, &mut names, &mut vars)?;
        parsed.push(connection);
    }
    Ok(EnipConfig {
        connections: parsed,
    })
}

fn parse_connection(
    table: &toml::Table,
    number: usize,
    names: &mut BTreeSet<String>,
    vars: &mut BTreeSet<String>,
) -> Result<EnipConnection, String> {
    let label = table
        .get("name")
        .and_then(toml::Value::as_str)
        .map_or_else(|| format!("#{number}"), |name| format!("'{name}'"));
    let fail = |reason: String| format!("connection {label}: {reason}");
    if let Some(key) = table
        .keys()
        .find(|key| !CONNECTION_KEYS.contains(&key.as_str()))
    {
        return Err(fail(format!(
            "unknown key '{key}', expected one of {}",
            CONNECTION_KEYS.join(", ")
        )));
    }
    let name = required_text(table, "name").map_err(fail)?;
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err(fail(format!(
            "name '{name}' may hold letters, digits, '_' and '-' only"
        )));
    }
    if !names.insert(name.clone()) {
        return Err(fail(format!("name '{name}' is used twice")));
    }
    let host = required_text(table, "host").map_err(fail)?;
    if host
        .chars()
        .any(|c| c.is_whitespace() || c == ':' || c == '/')
    {
        return Err(fail(format!(
            "host '{host}' is no IPv4 address or host name"
        )));
    }
    let port = integer(
        table,
        "port",
        u64::from(DEFAULT_PORT),
        1,
        u64::from(u16::MAX),
    )
    .map_err(fail)?;
    let slot = integer(table, "slot", 0, 0, 255).map_err(fail)?;
    let cycle = integer(table, "cycle_ms", DEFAULT_CYCLE_MS, MIN_CYCLE_MS, MAX_MS).map_err(fail)?;
    let timeout = integer(
        table,
        "timeout_ms",
        DEFAULT_TIMEOUT_MS,
        MIN_TIMEOUT_MS,
        MAX_MS,
    )
    .map_err(fail)?;
    let retry = integer(table, "retry_ms", DEFAULT_RETRY_MS, MIN_RETRY_MS, MAX_MS).map_err(fail)?;
    let points = match table.get("points") {
        Some(toml::Value::Array(points)) if !points.is_empty() => points,
        _ => {
            return Err(fail(
                "points: list at least one [[connections.points]]".into(),
            ))
        }
    };
    let mut parsed = Vec::with_capacity(points.len());
    for (index, point) in points.iter().enumerate() {
        let table = point
            .as_table()
            .ok_or_else(|| fail(format!("point #{}: expected a table", index + 1)))?;
        parsed.push(parse_point(table, index + 1, vars).map_err(fail)?);
    }
    Ok(EnipConnection {
        name,
        host,
        port: u16::try_from(port).unwrap_or(DEFAULT_PORT),
        slot: u8::try_from(slot).unwrap_or(0),
        cycle: Duration::from_millis(cycle),
        timeout: Duration::from_millis(timeout),
        retry: Duration::from_millis(retry),
        points: parsed,
    })
}

fn parse_point(
    table: &toml::Table,
    number: usize,
    vars: &mut BTreeSet<String>,
) -> Result<EnipPoint, String> {
    let label = table
        .get("var")
        .and_then(toml::Value::as_str)
        .map_or_else(|| format!("#{number}"), |var| format!("'{var}'"));
    let fail = |reason: String| format!("point {label}: {reason}");
    if let Some(key) = table.keys().find(|key| !POINT_KEYS.contains(&key.as_str())) {
        return Err(fail(format!(
            "unknown key '{key}', expected one of {}",
            POINT_KEYS.join(", ")
        )));
    }
    let var = required_text(table, "var").map_err(fail)?;
    let mut characters = var.chars();
    let starts = characters
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_');
    if !starts || !characters.all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(fail(format!("var '{var}' is no name of a global")));
    }
    if !vars.insert(var.to_ascii_lowercase()) {
        return Err(fail(format!("var '{var}' is bound twice in the file")));
    }
    let tag = required_text(table, "tag").map_err(fail)?;
    if let Err(error) = check_tag(&tag) {
        return Err(fail(format!("tag '{tag}' is not a tag name: {error}")));
    }
    let ty = match table.get("type") {
        None => None,
        Some(toml::Value::String(text)) => Some(
            POINT_TYPES
                .into_iter()
                .find(|name| name.eq_ignore_ascii_case(text.trim()))
                .ok_or_else(|| {
                    fail(format!(
                        "type '{text}': write one of {}",
                        POINT_TYPES.join(", ")
                    ))
                })?,
        ),
        Some(_) => return Err(fail("type: expected a text".into())),
    };
    let access = match table.get("access") {
        None => Access::Read,
        Some(toml::Value::String(text)) => match text.as_str() {
            "read" => Access::Read,
            "write" => Access::Write,
            "read_write" => Access::ReadWrite,
            other => {
                return Err(fail(format!(
                    "access '{other}': write read, write or read_write"
                )))
            }
        },
        Some(_) => return Err(fail("access: expected a text".into())),
    };
    Ok(EnipPoint {
        var,
        tag,
        ty,
        access,
    })
}

/// Checks `tag` against the rules of §4 item 1, as the controller's path is built from it.
///
/// # Errors
///
/// Why the name breaks them, in words.
pub fn check_tag(tag: &str) -> Result<(), String> {
    let mut scratch = [0u8; 1024];
    path::write_tag(&mut Writer::new(&mut scratch), tag).map_err(|error| error.to_string())
}

fn required_text(table: &toml::Table, key: &str) -> Result<String, String> {
    match table.get(key) {
        Some(toml::Value::String(text)) if !text.trim().is_empty() => Ok(text.trim().to_string()),
        Some(toml::Value::String(_)) => Err(format!("{key}: is empty")),
        Some(_) => Err(format!("{key}: expected a text")),
        None => Err(format!("{key}: is required")),
    }
}

fn integer(
    table: &toml::Table,
    key: &str,
    default: u64,
    min: u64,
    max: u64,
) -> Result<u64, String> {
    match table.get(key) {
        None => Ok(default),
        Some(toml::Value::Integer(value)) => match u64::try_from(*value) {
            Ok(value) if (min..=max).contains(&value) => Ok(value),
            _ => Err(format!("{key} {value}: write a number from {min} to {max}")),
        },
        Some(_) => Err(format!("{key}: expected a whole number")),
    }
}
