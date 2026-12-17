//! The I/O state as Live Values shows it (specification 25 §4.3), read from a runtime's `io.read`
//! answer: the debug adapter shows it in a debug session, and the language server over the
//! editor's connection to a runtime (§4.1), so both show one scan the same way.
//!
//! The answer writes each value in its debug form (`Bool(true)`, `DInt(5)`); Live Values shows a
//! truth value as `TRUE` or `FALSE` and a number as its digits, a value type in capitals, and an
//! entry whose type the runtime does not name with the type its direct address names by its size.
//! An entry without an address or a value is left out, and the globals that an ADS tag binds (a
//! `global:` address whose source begins with `ADS`) are listed apart from the process image's
//! inputs, outputs and memory.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{IoAddress, IoSize};

/// One entry of the I/O state: a location of the process image or a global.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct IoRow {
    /// The name of the variable bound to the entry.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Its direct address, or `global:<name>` for a global.
    pub address: String,
    /// Where its value comes from, such as `ADS line1.speed`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// The value's type.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_type: Option<String>,
    /// The value.
    pub value: String,
    /// Whether a force holds the value.
    #[serde(default)]
    pub forced: bool,
    /// Whether the program lets the value be written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub writable: Option<bool>,
}

/// The I/O state of one scan, as `io.read` gives it.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct IoSnapshot {
    /// The number of the scan, when the runtime names it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scan: Option<u64>,
    /// The inputs.
    pub inputs: Vec<IoRow>,
    /// The outputs.
    pub outputs: Vec<IoRow>,
    /// The memory.
    pub memory: Vec<IoRow>,
}

/// The I/O state of one scan, as Live Values shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IoRows {
    /// The scan the values are from, when the runtime names it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scan: Option<u64>,
    /// The inputs.
    pub inputs: Vec<IoRow>,
    /// The outputs.
    pub outputs: Vec<IoRow>,
    /// The memory.
    pub memory: Vec<IoRow>,
    /// The globals that ADS tags bind.
    pub ads: Vec<IoRow>,
}

impl IoSnapshot {
    /// The snapshot of an `io.read` answer, `{"snapshot": …}`: empty before the first scan, when
    /// the snapshot is `null`. An entry without an address or a value is left out.
    #[must_use]
    pub fn from_read(answer: &Value) -> Self {
        let snapshot = answer.get("snapshot").unwrap_or(&Value::Null);
        let entries = |part: &str| -> Vec<IoRow> {
            snapshot
                .get(part)
                .and_then(Value::as_array)
                .map(|entries| entries.iter().filter_map(read_row).collect())
                .unwrap_or_default()
        };
        Self {
            scan: snapshot.get("scan").and_then(Value::as_u64),
            inputs: entries("inputs"),
            outputs: entries("outputs"),
            memory: entries("memory"),
        }
    }

    /// The snapshot as Live Values shows it.
    #[must_use]
    pub fn shown(&self) -> IoRows {
        let mut ads = Vec::new();
        let mut part = |entries: &[IoRow]| {
            let mut kept = Vec::new();
            for entry in entries.iter().filter_map(shown_row) {
                if is_ads_global(&entry) {
                    ads.push(entry);
                } else {
                    kept.push(entry);
                }
            }
            kept
        };
        let inputs = part(&self.inputs);
        let outputs = part(&self.outputs);
        let memory = part(&self.memory);
        IoRows {
            scan: self.scan,
            inputs,
            outputs,
            memory,
            ads,
        }
    }
}

/// An entry of an `io.read` snapshot; `None` without an address or a value.
fn read_row(entry: &Value) -> Option<IoRow> {
    let text = |key: &str| entry.get(key).and_then(Value::as_str).map(str::to_owned);
    let value = entry.get("value")?;
    Some(IoRow {
        name: text("name"),
        address: text("address")?,
        source: text("source"),
        value_type: text("valueType")
            .or_else(|| text("value_type"))
            .or_else(|| text("type")),
        value: value
            .as_str()
            .map_or_else(|| value.to_string(), str::to_owned),
        forced: entry
            .get("forced")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        writable: entry.get("writable").and_then(Value::as_bool),
    })
}

/// `entry` as Live Values shows it; `None` without an address or a value.
fn shown_row(entry: &IoRow) -> Option<IoRow> {
    if entry.address.is_empty() || entry.value.is_empty() {
        return None;
    }
    Some(IoRow {
        name: entry.name.clone(),
        address: entry.address.clone(),
        source: entry.source.clone(),
        value_type: entry
            .value_type
            .as_deref()
            .map(str::to_ascii_uppercase)
            .or_else(|| address_type(&entry.address)),
        value: shown_value(&entry.value),
        forced: entry.forced,
        writable: entry.writable,
    })
}

/// The type that a direct address names by its size (IEC 61131-3 §6.5.5, Table 16): `X` or no size
/// prefix `BOOL`, `B` `BYTE`, `W` `WORD`, `D` `DWORD`, `L` `LWORD`; none for a byte window or a
/// text that is no direct address, such as `global:Speed`.
fn address_type(address: &str) -> Option<String> {
    let name = match IoAddress::parse(address).ok()?.size {
        IoSize::Bit => "BOOL",
        IoSize::Byte => "BYTE",
        IoSize::Word => "WORD",
        IoSize::DWord => "DWORD",
        IoSize::LWord => "LWORD",
        IoSize::Bytes(_) => return None,
    };
    Some(name.to_owned())
}

/// The numeric value kinds whose debug form `Kind(digits)` shows as its digits.
const NUMERIC_KINDS: [&str; 14] = [
    "SINT", "INT", "DINT", "LINT", "USINT", "UINT", "UDINT", "ULINT", "REAL", "LREAL", "BYTE",
    "WORD", "DWORD", "LWORD",
];

/// A value in IEC text: `Bool(true)` as `TRUE`, `DInt(5)` as `5`; any other value as it is.
fn shown_value(raw: &str) -> String {
    let trimmed = raw.trim();
    let Some((kind, rest)) = trimmed.split_once('(') else {
        return raw.to_owned();
    };
    let Some(inner) = rest.strip_suffix(')') else {
        return raw.to_owned();
    };
    let kind = kind.to_ascii_uppercase();
    if kind == "BOOL" {
        if inner.eq_ignore_ascii_case("true") {
            return "TRUE".to_owned();
        }
        if inner.eq_ignore_ascii_case("false") {
            return "FALSE".to_owned();
        }
    }
    if NUMERIC_KINDS.contains(&kind.as_str()) {
        return inner.to_owned();
    }
    raw.to_owned()
}

/// Whether `entry` is a global that an ADS tag binds.
fn is_ads_global(entry: &IoRow) -> bool {
    let source = entry.source.as_deref().unwrap_or_default().trim();
    let ads = source
        .get(..3)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("ADS"))
        && source[3..].chars().next().is_none_or(char::is_whitespace);
    entry.address.starts_with("global:") && ads
}

#[cfg(test)]
#[path = "live_rows_tests.rs"]
mod tests;
