//! Why a managed runtime did not start, in a form that a client can say and act on (specification
//! 11 §6.8.3): a port that another program on this computer holds, with a free one in its place,
//! or the first place in the project's sources that does not compile.

use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind;
use std::net::{SocketAddr, TcpListener};
use std::path::Path;

use anyhow::Context;
use serde::{Deserialize, Serialize};
use toml_edit::{DocumentMut, Item, TableLike, Value};

use super::{
    load_manifest, runtime_project_path, validate_manifest, FleetManifestRuntime,
    FLEET_MANIFEST_FILE,
};
use crate::config::{
    edit_runtime_toml_keys, validate_runtime_toml_text, RuntimeConfig, RuntimeTomlValue,
};
use crate::control::{write_project_files, ControlEndpoint};

/// Why a start did not reach a running runtime.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FleetStartFailure {
    /// What went wrong, in a sentence.
    pub reason: String,
    /// The first error of the project's sources.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<SourcePlace>,
    /// The ports of the runtime that other programs hold.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ports: Option<PortClash>,
}

/// A place in a project's sources.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourcePlace {
    /// The source file.
    pub file: String,
    /// The line, counted from 1.
    pub line: u32,
}

/// The ports of a managed runtime that other programs on this computer hold: at least one of the
/// two.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortClash {
    /// The port of its control endpoint.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control: Option<PortMove>,
    /// The port of its web page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub web: Option<PortMove>,
}

/// A port that another program holds, and a free one that can take its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortMove {
    /// The port that another program holds.
    pub taken: u16,
    /// A port that nothing holds.
    pub free: u16,
}

impl PortClash {
    /// The move of the control endpoint's port, else the web page's.
    #[must_use]
    pub fn first(self) -> Option<PortMove> {
        self.control.or(self.web)
    }
}

impl FleetStartFailure {
    /// A start that failed for `reason` alone.
    #[must_use]
    pub fn because(reason: impl Into<String>) -> Self {
        Self {
            reason: reason.into(),
            place: None,
            ports: None,
        }
    }

    /// A start whose ports other programs hold.
    #[must_use]
    pub fn ports(ports: PortClash) -> Self {
        let port = ports.first().map_or(0, |port| port.taken);
        Self {
            ports: Some(ports),
            ..Self::because(format!(
                "Port {port} is in use by another program on this computer, perhaps a runtime of \
                 another project."
            ))
        }
    }
}

/// The first port from `start` on that no program of this computer holds and that `used` does not
/// hold, which `used` holds from then on.
#[must_use]
pub fn free_port(start: u16, used: &mut BTreeSet<u16>) -> Option<u16> {
    let port = (start.max(1)..=u16::MAX)
        .find(|port| !used.contains(port) && TcpListener::bind(("127.0.0.1", *port)).is_ok())?;
    used.insert(port);
    Some(port)
}

/// The ports of `runtime` that another program holds while the runtime does not run; `None` when
/// both are free. No port of the fleet takes the place of another.
///
/// # Errors
///
/// The fleet's manifest or the runtime's `runtime.toml` cannot be read.
pub fn port_clash(
    fleet_root: &Path,
    runtime: &FleetManifestRuntime,
) -> anyhow::Result<Option<PortClash>> {
    let manifest = load_manifest(&fleet_root.join(FLEET_MANIFEST_FILE))?;
    let mut used: BTreeSet<u16> = manifest
        .runtime
        .iter()
        .flat_map(|runtime| {
            let control = control_address(&runtime.control_endpoint).map(|at| at.port());
            control.into_iter().chain([runtime.web_port])
        })
        .collect();
    let project = runtime_project_path(fleet_root, &runtime.path);
    let web = RuntimeConfig::load(project.join("runtime.toml"))?.web;
    let mut taken = |address: Option<SocketAddr>| {
        let address = address.filter(|address| held(*address))?;
        Some(PortMove {
            taken: address.port(),
            free: free_port(address.port(), &mut used)?,
        })
    };
    let clash = PortClash {
        control: taken(control_address(&runtime.control_endpoint)),
        web: taken(web.enabled.then(|| web.listen.parse().ok()).flatten()),
    };
    Ok(clash.first().is_some().then_some(clash))
}

/// Gives the runtime `name` a free port in the place of each that another program holds: in
/// `fleet.toml` and in the runtime's `runtime.toml`, whose other lines stay as they are. Answers
/// what it changed; `None` when the ports are free.
///
/// # Errors
///
/// The fleet has no such runtime, or one of the two files cannot be read or written.
pub fn use_free_ports(fleet_root: &Path, name: &str) -> anyhow::Result<Option<PortClash>> {
    let manifest_path = fleet_root.join(FLEET_MANIFEST_FILE);
    let manifest = load_manifest(&manifest_path)?;
    let runtime = manifest
        .runtime
        .iter()
        .find(|runtime| runtime.name == name)
        .with_context(|| format!("{} has no runtime {name}", manifest_path.display()))?;
    let Some(clash) = port_clash(fleet_root, runtime)? else {
        return Ok(None);
    };
    let settings_path = runtime_project_path(fleet_root, &runtime.path).join("runtime.toml");
    let settings = read(&settings_path)?;
    let mut keys = Vec::new();
    let mut entry: Vec<(&str, Value)> = Vec::new();
    if let Some(port) = clash.control {
        let endpoint = with_port(&runtime.control_endpoint, port.free);
        keys.push(key("runtime.control", "endpoint", &endpoint));
        entry.push(("control_endpoint", endpoint.into()));
    }
    if let Some(port) = clash.web {
        let listen = RuntimeConfig::load(&settings_path)?.web.listen;
        keys.push(key("runtime.web", "listen", &with_port(&listen, port.free)));
        entry.push(("web_port", i64::from(port.free).into()));
    }
    let settings = edit_runtime_toml_keys(&settings, &keys, &[])?;
    validate_runtime_toml_text(&settings)?;
    let mut document = read(&manifest_path)?
        .parse::<DocumentMut>()
        .with_context(|| format!("failed to parse {}", manifest_path.display()))?;
    set_entry(&mut document, name, entry)
        .with_context(|| format!("{} has no runtime {name}", manifest_path.display()))?;
    let document = document.to_string();
    validate_manifest(&toml::from_str(&document)?)?;
    write_project_files(&[
        (settings_path, Some(settings)),
        (manifest_path, Some(document)),
    ])
    .map_err(anyhow::Error::msg)?;
    Ok(Some(clash))
}

fn read(path: &Path) -> anyhow::Result<String> {
    fs::read_to_string(path).with_context(|| format!("failed to read {}", path.display()))
}

fn key(section: &str, key: &str, value: &str) -> RuntimeTomlValue {
    RuntimeTomlValue {
        section: section.to_owned(),
        key: key.to_owned(),
        value: value.into(),
    }
}

/// The TCP address of a control endpoint; a Unix socket has none.
fn control_address(endpoint: &str) -> Option<SocketAddr> {
    match ControlEndpoint::parse(endpoint).ok()? {
        ControlEndpoint::Tcp(address) | ControlEndpoint::Tls(address) => Some(address),
        #[cfg(unix)]
        ControlEndpoint::Unix(_) => None,
    }
}

/// Whether a program of this computer listens at `address`.
fn held(address: SocketAddr) -> bool {
    TcpListener::bind(address).is_err_and(|error| error.kind() == ErrorKind::AddrInUse)
}

/// `address`, which ends with a port, with `port` in its place.
fn with_port(address: &str, port: u16) -> String {
    let host = address
        .rsplit_once(':')
        .map_or(address, |(host, _)| host);
    format!("{host}:{port}")
}

/// Writes `values` at their keys in the entry of the runtime `name`, each comment kept.
fn set_entry(document: &mut DocumentMut, name: &str, values: Vec<(&str, Value)>) -> Option<()> {
    let named = |entry: &dyn TableLike| {
        entry.get("name").and_then(Item::as_str) == Some(name)
    };
    let entry: &mut dyn TableLike = match document.get_mut("runtime")? {
        Item::ArrayOfTables(entries) => entries.iter_mut().find(|entry| named(*entry))?,
        Item::Value(Value::Array(entries)) => entries
            .iter_mut()
            .filter_map(Value::as_inline_table_mut)
            .find(|entry| named(*entry))?,
        _ => return None,
    };
    for (key, mut value) in values {
        let old = entry.get_mut(key)?.as_value_mut()?;
        *value.decor_mut() = old.decor().clone();
        *old = value;
    }
    Some(())
}

#[cfg(test)]
mod tests;
