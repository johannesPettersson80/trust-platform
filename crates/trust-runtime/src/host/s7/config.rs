//! `s7.toml`: the CPUs and the points of the S7 driver (specification 51 §4). The runtime reads the
//! whole file when it loads the project and refuses it before any connection opens when an entry is
//! wrong; the refusal names the connection, the point and what to write (§4 item 5).

use std::collections::HashSet;
use std::time::Duration;

use serde::Deserialize;
use smol_str::SmolStr;
use trust_s7::cotp::{ConnectionType, Tsaps};
use trust_s7::point::PointType;
use trust_s7::{Address, Width};

use crate::config::Refused;
use crate::error::RuntimeError;

/// The TCP port of ISO-on-TCP, which a connection uses unless it names another (§4 item 1).
pub const DEFAULT_PORT: u16 = 102;
/// The PDU size the runtime asks for unless the connection names another (§4 item 1).
pub const DEFAULT_PDU_SIZE: u16 = 960;
/// The smallest PDU size a CPU takes.
pub const SMALLEST_PDU_SIZE: u16 = 240;
/// How often the points are read unless the connection says (§4 item 1), in milliseconds.
pub const DEFAULT_CYCLE_MS: u64 = 100;
/// How long an attempt and each request may take unless the connection says (§4 item 1), in
/// milliseconds.
pub const DEFAULT_TIMEOUT_MS: u64 = 5_000;
/// How long the driver waits after a failure unless the connection says (§4 item 1), in
/// milliseconds.
pub const DEFAULT_RETRY_MS: u64 = 5_000;
/// The shortest wait after a failure, so that a connection that fails at once does not try a
/// thousand times a second (§4 item 1), in milliseconds.
pub const SHORTEST_RETRY_MS: u64 = 100;
/// The longest name of a connection.
const MAX_NAME: usize = 40;

/// What the runtime does with a point (§4 item 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// The runtime reads the value and the program sees it.
    Read,
    /// The program sets the value and the runtime writes it.
    Write,
}

/// One value of the CPU and the program's global that takes or gives it (§4 item 2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct S7Point {
    /// The name of the program's global.
    pub var: SmolStr,
    /// Where the value lies in the CPU, as `address` wrote it.
    pub address: Address,
    /// The address as the file wrote it, for texts.
    pub address_text: SmolStr,
    /// The global's IEC type, which gives the value's layout in the CPU.
    pub ty: PointType,
    /// What the runtime does with the point.
    pub access: Access,
}

/// How a connection names the CPU in the ISO connection request (§4 item 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    /// The rack and slot, from which the TSAPs follow.
    RackSlot {
        /// The rack, 0 to 7.
        rack: u8,
        /// The slot, 0 to 31.
        slot: u8,
        /// The kind of connection that the CPU counts it as.
        kind: ConnectionType,
    },
    /// Both TSAPs, for a device that takes them from its own configuration.
    Tsaps,
}

/// One CPU: where it is, how to reach it and its points (§4 item 1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct S7Connection {
    /// The connection's name; its link is `s7:<name>`.
    pub name: SmolStr,
    /// The CPU's IPv4 address or host name.
    pub host: String,
    /// The TCP port.
    pub port: u16,
    /// How the CPU was named.
    pub route: Route,
    /// The TSAPs of the ISO connection request.
    pub tsaps: Tsaps,
    /// The PDU size the runtime asks for.
    pub pdu_size: u16,
    /// How often the points are read, in milliseconds.
    pub cycle_ms: u64,
    /// How long an attempt and each request may take, in milliseconds.
    pub timeout_ms: u64,
    /// How long the driver waits after a failure, in milliseconds.
    pub retry_ms: u64,
    /// The points, in the file's order.
    pub points: Vec<S7Point>,
}

impl S7Connection {
    /// How often the points are read.
    #[must_use]
    pub fn cycle(&self) -> Duration {
        Duration::from_millis(self.cycle_ms)
    }

    /// How long an attempt and each request may take.
    #[must_use]
    pub fn timeout(&self) -> Duration {
        Duration::from_millis(self.timeout_ms)
    }

    /// How long the driver waits after a failure.
    #[must_use]
    pub fn retry(&self) -> Duration {
        Duration::from_millis(self.retry_ms)
    }

    /// What the CPU was named by, for `ConnectionRejected`'s text (§7): `rack 0, slot 1`, or
    /// `TSAP 0x0100/0x0300`.
    #[must_use]
    pub fn route_text(&self) -> String {
        match self.route {
            Route::RackSlot { rack, slot, .. } => format!("rack {rack}, slot {slot}"),
            Route::Tsaps => format!(
                "TSAP 0x{:04X}/0x{:04X}",
                self.tsaps.local, self.tsaps.remote
            ),
        }
    }
}

/// The connections of an `s7.toml`, in the file's order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct S7Config {
    /// The connections; a file with none is valid and opens none (§4 item 5).
    pub connections: Vec<S7Connection>,
}

/// Why `s7.toml` is refused: the whole text of the refusal, which starts with the file's name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct S7ConfigError(pub String);

impl std::fmt::Display for S7ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for S7ConfigError {}

/// The project inspector reads the same keys that the S7 client accepts.
#[must_use]
pub fn s7_toml_schema() -> serde_json::Value {
    schemars::schema_for!(RawFile).into()
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct RawFile {
    #[serde(default)]
    connections: Vec<RawConnection>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct RawConnection {
    name: Option<String>,
    host: Option<String>,
    port: Option<i64>,
    rack: Option<i64>,
    slot: Option<i64>,
    connection_type: Option<String>,
    local_tsap: Option<i64>,
    remote_tsap: Option<i64>,
    pdu_size: Option<i64>,
    cycle_ms: Option<i64>,
    timeout_ms: Option<i64>,
    retry_ms: Option<i64>,
    #[serde(default)]
    points: Vec<RawPoint>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct RawPoint {
    var: Option<String>,
    address: Option<String>,
    #[serde(rename = "type")]
    ty: Option<String>,
    access: Option<String>,
}

/// Reads the text of an `s7.toml`.
///
/// # Errors
///
/// [`S7ConfigError`] for text that is no TOML, a key the file does not know, or an entry that
/// breaks a rule of specification 51 §4; the text names the connection, the point and what to
/// write.
pub fn parse_s7_toml(text: &str) -> Result<S7Config, S7ConfigError> {
    read_s7_toml(text).map_err(|refused| {
        S7ConfigError(match refused {
            Refused::Toml(error) => format!("s7.toml: {error}"),
            Refused::Settings(RuntimeError::InvalidConfig(message)) => {
                format!("s7.toml: {message}")
            }
            Refused::Settings(other) => other.to_string(),
        })
    })
}

/// `s7.toml`'s text as the runtime reads it, or how the reading failed.
pub(crate) fn read_s7_toml(text: &str) -> Result<S7Config, Refused> {
    let raw: RawFile = toml::from_str(text).map_err(Refused::Toml)?;
    config_of(raw).map_err(|error| Refused::Settings(RuntimeError::InvalidConfig(error.0.into())))
}

/// The configuration of the file, checked; a refusal names the connection.
fn config_of(raw: RawFile) -> Result<S7Config, S7ConfigError> {
    let mut names = HashSet::new();
    let mut variables = HashSet::new();
    let mut connections = Vec::with_capacity(raw.connections.len());
    for (index, connection) in raw.connections.into_iter().enumerate() {
        let label = connection.name.as_deref().map_or_else(
            || format!("connection {}", index + 1),
            |name| format!("connection '{name}'"),
        );
        let refuse = |message: String| S7ConfigError(format!("{label}: {message}"));
        let connection = connection_of(connection, &refuse, &mut variables)?;
        if !names.insert(connection.name.to_ascii_lowercase()) {
            return Err(refuse(
                "the name is used by another connection: names are unique in the file, without regard to case"
                    .to_string(),
            ));
        }
        connections.push(connection);
    }
    Ok(S7Config { connections })
}

/// A connection of the file, checked; `refuse` words a refusal that names it, and `variables`
/// holds the globals that the points before it bind (§4 item 2).
fn connection_of(
    raw: RawConnection,
    refuse: &dyn Fn(String) -> S7ConfigError,
    variables: &mut HashSet<String>,
) -> Result<S7Connection, S7ConfigError> {
    let name = raw
        .name
        .clone()
        .ok_or_else(|| refuse("name is required: the link is s7:<name>".to_string()))?;
    let valid_name = !name.is_empty()
        && name.chars().count() <= MAX_NAME
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if !valid_name {
        return Err(refuse(format!(
            "the name is 1 to {MAX_NAME} letters, digits, _ and -"
        )));
    }
    let host = raw
        .host
        .as_deref()
        .map(str::trim)
        .filter(|host| !host.is_empty())
        .map(str::to_string)
        .ok_or_else(|| {
            refuse("host is required: the CPU's IPv4 address or host name".to_string())
        })?;
    check_host(&host).map_err(refuse)?;
    let port = ranged(raw.port, "port", 1, 65_535, DEFAULT_PORT.into(), refuse)?;
    let port = u16::try_from(port).unwrap_or(DEFAULT_PORT);
    let (route, tsaps) = route_of(&raw, refuse)?;
    let pdu_size = ranged(
        raw.pdu_size,
        "pdu_size",
        SMALLEST_PDU_SIZE.into(),
        DEFAULT_PDU_SIZE.into(),
        DEFAULT_PDU_SIZE.into(),
        refuse,
    )?;
    let cycle_ms = ranged(
        raw.cycle_ms,
        "cycle_ms",
        1,
        i64::MAX,
        to_i64(DEFAULT_CYCLE_MS),
        refuse,
    )?;
    let timeout_ms = ranged(
        raw.timeout_ms,
        "timeout_ms",
        1,
        i64::MAX,
        to_i64(DEFAULT_TIMEOUT_MS),
        refuse,
    )?;
    let retry_ms = ranged(
        raw.retry_ms,
        "retry_ms",
        to_i64(SHORTEST_RETRY_MS),
        i64::MAX,
        to_i64(DEFAULT_RETRY_MS),
        refuse,
    )?;
    let mut points = Vec::with_capacity(raw.points.len());
    for (index, point) in raw.points.into_iter().enumerate() {
        points.push(point_of(point, index, refuse, variables)?);
    }
    Ok(S7Connection {
        name: SmolStr::new(name),
        host,
        port,
        route,
        tsaps,
        pdu_size: u16::try_from(pdu_size).unwrap_or(DEFAULT_PDU_SIZE),
        cycle_ms: u64::try_from(cycle_ms).unwrap_or(DEFAULT_CYCLE_MS),
        timeout_ms: u64::try_from(timeout_ms).unwrap_or(DEFAULT_TIMEOUT_MS),
        retry_ms: u64::try_from(retry_ms).unwrap_or(DEFAULT_RETRY_MS),
        points,
    })
}

/// `value`, or `default` when absent, which must be `smallest` to `largest` (§4 item 1).
fn ranged(
    value: Option<i64>,
    key: &str,
    smallest: i64,
    largest: i64,
    default: i64,
    refuse: &dyn Fn(String) -> S7ConfigError,
) -> Result<i64, S7ConfigError> {
    match value {
        None => Ok(default),
        Some(value) if (smallest..=largest).contains(&value) => Ok(value),
        Some(value) if largest == i64::MAX => Err(refuse(format!(
            "{key} = {value} is too small: write {smallest} or more"
        ))),
        Some(value) => Err(refuse(format!(
            "{key} = {value} is out of range: write {smallest} to {largest}"
        ))),
    }
}

fn to_i64(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

/// The host's spelling: an IPv4 address of four numbers, or a host name of letters, digits, `.`,
/// `-` and `_`. A port that is part of it is refused with what to write instead.
fn check_host(host: &str) -> Result<(), String> {
    if let Some((name, port)) = host.rsplit_once(':')
        && port.chars().all(|c| c.is_ascii_digit())
    {
        return Err(format!(
            "host '{host}' holds a port: write host = \"{name}\" and port = {port}"
        ));
    }
    let name = host
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_');
    if !name {
        return Err(format!(
            "host '{host}' is no IPv4 address or host name: write letters, digits, . and -"
        ));
    }
    let digits_and_dots = host.chars().all(|c| c.is_ascii_digit() || c == '.');
    if digits_and_dots && host.parse::<std::net::Ipv4Addr>().is_err() {
        return Err(format!(
            "host '{host}' is no IPv4 address: write four numbers from 0 to 255 with dots, such as 10.0.1.7"
        ));
    }
    Ok(())
}

/// How the connection names the CPU, and the TSAPs that follow (§4 item 1).
fn route_of(
    raw: &RawConnection,
    refuse: &dyn Fn(String) -> S7ConfigError,
) -> Result<(Route, Tsaps), S7ConfigError> {
    let tsap = |value: i64, key: &str| {
        u16::try_from(value)
            .map_err(|_| refuse(format!("{key} = {value} is out of range: write 0 to 65535")))
    };
    match (raw.local_tsap, raw.remote_tsap) {
        (Some(local), Some(remote)) => {
            if raw.rack.is_some() || raw.slot.is_some() || raw.connection_type.is_some() {
                return Err(refuse(
                    "give rack, slot and connection_type, or both TSAPs, not both: the TSAPs replace them"
                        .to_string(),
                ));
            }
            let tsaps = Tsaps {
                local: tsap(local, "local_tsap")?,
                remote: tsap(remote, "remote_tsap")?,
            };
            Ok((Route::Tsaps, tsaps))
        }
        (Some(_), None) | (None, Some(_)) => Err(refuse(
            "local_tsap and remote_tsap come together: write both, or rack and slot".to_string(),
        )),
        (None, None) => {
            let rack = ranged(raw.rack, "rack", 0, 7, 0, refuse)?;
            let slot = raw.slot.ok_or_else(|| {
                refuse(
                    "slot is required: 1 for an S7-1200 or S7-1500, 2 for an S7-300; an S7-400's slot is in its hardware configuration"
                        .to_string(),
                )
            })?;
            let slot = ranged(Some(slot), "slot", 0, 31, 0, refuse)?;
            let kind = match raw.connection_type.as_deref() {
                None => ConnectionType::Pg,
                Some(name) => ConnectionType::from_name(&name.to_ascii_lowercase()).ok_or_else(|| {
                    refuse(format!(
                        "connection_type '{name}' is no kind of connection: write \"pg\", \"op\" or \"basic\""
                    ))
                })?,
            };
            let rack = u8::try_from(rack).unwrap_or(0);
            let slot = u8::try_from(slot).unwrap_or(0);
            let tsaps = Tsaps::of_rack_and_slot(kind, rack, slot)
                .ok_or_else(|| refuse("rack or slot out of range".to_string()))?;
            Ok((Route::RackSlot { rack, slot, kind }, tsaps))
        }
    }
}

/// A point of the file, checked (§4 item 2 to 4).
fn point_of(
    raw: RawPoint,
    index: usize,
    refuse_connection: &dyn Fn(String) -> S7ConfigError,
    variables: &mut HashSet<String>,
) -> Result<S7Point, S7ConfigError> {
    let label = raw.var.as_deref().map_or_else(
        || format!("point {}", index + 1),
        |var| format!("point '{var}'"),
    );
    let refuse = |message: String| refuse_connection(format!("{label}: {message}"));
    let var = raw
        .var
        .ok_or_else(|| refuse("var is required: the name of the program's global".to_string()))?;
    let identifier = var
        .chars()
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && var.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !identifier {
        return Err(refuse(format!(
            "var '{var}' is no name of a global: write letters, digits and _, not starting with a digit"
        )));
    }
    if !variables.insert(var.to_ascii_lowercase()) {
        return Err(refuse(
            "the global is bound by another point: a global is bound once in the whole file"
                .to_string(),
        ));
    }
    let address_text = raw
        .address
        .map(|text| text.trim().to_string())
        .ok_or_else(|| {
            refuse(
                "address is required: where the value lies in the CPU, such as DB10.DBD4"
                    .to_string(),
            )
        })?;
    let address = address_text
        .parse::<Address>()
        .map_err(|why| refuse(format!("address '{address_text}': {why}")))?;
    let type_text = raw.ty.ok_or_else(|| {
        refuse("type is required: the global's IEC type, such as REAL".to_string())
    })?;
    let ty =
        PointType::parse(&type_text).map_err(|why| refuse(format!("type '{type_text}': {why}")))?;
    if !ty.accepts(address.width) {
        return Err(refuse(width_mismatch(&address_text, address, ty)));
    }
    let access = match raw
        .access
        .as_deref()
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        None | Some("read") => Access::Read,
        Some("write") => Access::Write,
        Some(other) => {
            return Err(refuse(format!(
                "access '{other}' is no access: write \"read\" or \"write\""
            )));
        }
    };
    Ok(S7Point {
        var: SmolStr::new(var),
        address,
        address_text: SmolStr::new(address_text),
        ty,
        access,
    })
}

/// The refusal of an address whose width is not the type's, with the address to write instead
/// (§4 item 5): `address 'DB10.DBW4' is a word and REAL takes a double word: write DB10.DBD4`.
fn width_mismatch(text: &str, address: Address, ty: PointType) -> String {
    let found = match address.width {
        Width::Bit(_) => "a bit",
        Width::Byte => "a byte",
        Width::Word => "a word",
        Width::DoubleWord => "a double word",
    };
    let wanted = match ty.width() {
        Width::Bit(_) => "a bit".to_string(),
        Width::Word => "a word".to_string(),
        Width::DoubleWord => "a double word".to_string(),
        Width::Byte if ty.size() > 1 => {
            format!("a byte address, the first of its {} bytes", ty.size())
        }
        Width::Byte => "a byte".to_string(),
    };
    let instead = Address {
        width: ty.width(),
        ..address
    };
    format!("address '{text}' is {found} and {ty} takes {wanted}: write {instead}")
}

#[cfg(test)]
mod tests;
