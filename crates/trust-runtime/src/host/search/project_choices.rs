//! What a project remembers of Devices & Connections beside its configuration (specification 25 §2, §5.2
//! and §5.6): the sources of its searches, the finds that it ignores, the computers that the user put on
//! the canvas and the runtimes elsewhere that the project is for, in
//! `<project>/.trust-runtime/devices.toml`. This is the one reader and writer of that file: the panel and
//! `trust-runtime discover --project` both use it, so they agree on the choices.

use std::collections::BTreeSet;
use std::fs;
use std::net::{IpAddr, Ipv6Addr};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use trust_runtime_client::ControlEndpoint;

use crate::computer_install::target::SshTarget;

/// The folder of a project's state, which holds the file of the panel's choices.
const STATE_FOLDER: &str = ".trust-runtime";
/// The file of the panel's choices in that folder.
const FILE_NAME: &str = "devices.toml";

/// What a project remembers for its searches (specification 25 §2).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct Memory {
    /// The ticked source IDs of `Only search`; `None` until a tick is saved, which is the first run.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<Vec<super::SourceId>>")]
    pub protocols: Option<Vec<String>>,
    /// The device IDs that the project ignores, until they are undone.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub ignored: BTreeSet<String>,
}

/// A computer that the user put on the canvas of the project, with or without a runtime on it
/// (specification 25 §5.2).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Computer {
    /// Its host name or IP address, with the port of its SSH server when that is not 22.
    pub address: String,
    /// Its name on the canvas. Without one, its address is shown.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// The control endpoints of runtimes that run on it although they do not carry its address, such
    /// as a forwarded port.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub runtimes: Vec<String>,
}

/// Why an address names no computer.
const NO_COMPUTER: &str =
    "Enter a host name or an IP address, such as 192.168.1.30. Add its SSH port, \
                           such as :2222, only when that is not 22.";
/// Why an address names no runtime.
const NO_RUNTIME: &str = "Enter the address of the runtime, such as tcp://192.168.1.30:9901.";

impl Computer {
    /// The computer at the address `typed`, written one way however it was typed: without a user name
    /// and without SSH's own port 22.
    ///
    /// # Errors
    /// The text names no computer.
    pub fn at(typed: &str) -> Result<Self, String> {
        let typed = typed.trim().to_lowercase();
        let place = typed
            .rsplit_once('@')
            .map_or(typed.as_str(), |(_, place)| place);
        let place = match place.parse::<Ipv6Addr>() {
            Ok(address) => format!("[{address}]"),
            Err(_) => place.to_owned(),
        };
        let SshTarget { computer, port, .. } =
            SshTarget::parse(&format!("user@{place}")).map_err(|_| NO_COMPUTER)?;
        let address = match (port, computer.contains(':')) {
            (22, _) => computer,
            (_, true) => format!("[{computer}]:{port}"),
            (_, false) => format!("{computer}:{port}"),
        };
        Ok(Self {
            address,
            ..Self::default()
        })
    }

    /// Its host name or IP address without the port.
    #[must_use]
    pub fn host(&self) -> &str {
        let address = self.address.trim();
        if let Some(bracketed) = address.strip_prefix('[') {
            return bracketed
                .split_once(']')
                .map_or(bracketed, |(host, _)| host);
        }
        match address.split_once(':') {
            Some((host, port)) if !port.contains(':') => host,
            _ => address,
        }
    }

    /// The port of its SSH server, as its address says it; empty for SSH's own.
    fn port(&self) -> &str {
        let after = self.address.trim().rsplit_once(self.host());
        after.map_or("", |(_, port)| port.trim_start_matches([']', ':']))
    }

    /// Whether `other` is this computer: the same host behind the same SSH port, as one address can
    /// stand for several computers that it forwards ports to.
    #[must_use]
    pub fn is_same(&self, other: &Self) -> bool {
        self.port() == other.port() && self.is_at(other.host())
    }

    /// Whether `other`, a host name or an IP address, is this computer's. A name on the local network
    /// is the same with and without `.local`.
    #[must_use]
    pub fn is_at(&self, other: &str) -> bool {
        let (own, other) = (self.host(), other.trim());
        match (own.parse::<IpAddr>(), other.parse::<IpAddr>()) {
            (Ok(own), Ok(other)) => own == other,
            (Err(_), Err(_)) => {
                let name = |text: &str| {
                    let text = text.trim_end_matches('.').to_lowercase();
                    text.strip_suffix(".local")
                        .map_or(text.clone(), str::to_owned)
                };
                !other.is_empty() && name(own) == name(other)
            }
            _ => false,
        }
    }
}

/// The layout of the file.
#[derive(Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
struct File {
    /// The choices of the search.
    discover: Memory,
    /// The computers that the user put on the canvas, in their order there.
    computers: Vec<Computer>,
    /// The runtimes elsewhere that the project is for.
    runtimes: Vec<Elsewhere>,
}

/// A runtime on another computer or on a chip that the project is for: it got its program from here, or
/// a device was added to it before it had one (specification 25 §5.6).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct Elsewhere {
    /// Its control endpoint.
    pub address: String,
    /// The resource of the program that it got last from here; empty before its first.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub resource: String,
    /// The SHA-256 of that program.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub program: String,
    /// The devices that came with its last `Download` from here, each by its [`device_checksum`]: what a
    /// runtime runs with that gives no picture of itself, as a chip does not.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub devices: Vec<String>,
}

/// A program that a runtime got from the project.
#[derive(Debug, Clone, Copy)]
pub struct Delivered<'a> {
    /// The name of its resource.
    pub resource: &'a str,
    /// Its SHA-256; none where the runtime keeps the change in its memory only, so that a start after a
    /// stop runs the program that it had.
    pub program: Option<&'a str>,
    /// The devices that came along, each by its [`device_checksum`]; none with an Online Change, which brings
    /// the program alone.
    pub devices: Option<&'a [String]>,
}

/// What tells a device with these settings from every other one: the SHA-256 of its `protocol`, of whether it
/// is turned `off` and of its `settings`, in which every secret has to be blanked out before.
#[must_use]
pub fn device_checksum(protocol: &str, off: bool, settings: Option<&Value>) -> String {
    let device = json!([protocol, off, settings]).to_string();
    hex::encode(Sha256::digest(device.as_bytes()))
}

/// The same preferences used by device search, including offline device IDs.
#[must_use]
pub fn settings_schema() -> serde_json::Value {
    schemars::schema_for!(File).into()
}

/// Validate a draft without starting a search.
///
/// # Errors
/// A malformed preference or an unrecognised search source.
pub fn check_settings(text: &str) -> Result<(), String> {
    let file: File =
        toml::from_str(text).map_err(|_| "Check the saved search sources and ignored devices.")?;
    if let Some(sources) = file.discover.protocols {
        for name in sources {
            if !super::SourceId::ALL.iter().any(|id| id.as_str() == name) {
                return Err("Choose a listed device search source.".into());
            }
        }
    }
    if file
        .discover
        .ignored
        .iter()
        .any(|device| device.trim().is_empty())
    {
        return Err("Enter the ID of the device to ignore.".into());
    }
    check_computers(&file.computers)?;
    check_runtimes(&file.runtimes)
}

/// Whether each of `computers` has an address of its own.
fn check_computers(computers: &[Computer]) -> Result<(), String> {
    let mut known = BTreeSet::new();
    for computer in computers {
        let address = Computer::at(&computer.address)?.address;
        if !known.insert(address.clone()) {
            return Err(format!("The computer {address} is listed twice."));
        }
    }
    Ok(())
}

/// Whether each of `runtimes` has an address of its own.
fn check_runtimes(runtimes: &[Elsewhere]) -> Result<(), String> {
    let mut known = BTreeSet::new();
    for runtime in runtimes {
        let address = runtime.address.trim();
        if ControlEndpoint::parse(address).is_none() {
            return Err(NO_RUNTIME.to_owned());
        }
        if !known.insert(address) {
            return Err(format!("The runtime {address} is listed twice."));
        }
    }
    Ok(())
}

/// The file that remembers the choices of `project`.
#[must_use]
pub fn path(project: &Path) -> PathBuf {
    project.join(STATE_FOLDER).join(FILE_NAME)
}

/// What `project` remembers of its searches; nothing while its file does not exist yet.
///
/// # Errors
/// The file exists but cannot be read, or does not hold valid choices; the message names the file.
pub fn load(project: &Path) -> Result<Memory, String> {
    read(project).map(|file| file.discover)
}

/// The computers that the user put on the canvas of `project`, in their order there.
///
/// # Errors
/// As [`load`].
pub fn computers(project: &Path) -> Result<Vec<Computer>, String> {
    read(project).map(|file| file.computers)
}

/// The runtimes elsewhere that `project` is for, in the order in which it met them.
///
/// # Errors
/// As [`load`].
pub fn runtimes(project: &Path) -> Result<Vec<Elsewhere>, String> {
    read(project).map(|file| file.runtimes)
}

/// Remembers that `project` is for the runtime at `endpoint`, which got the program `delivered` from here.
/// Without one it keeps what it got before.
///
/// # Errors
/// As [`save`], and an address that is none of a runtime.
pub fn remember_runtime(
    project: &Path,
    endpoint: &str,
    delivered: Option<Delivered<'_>>,
) -> Result<(), String> {
    let address = endpoint.trim();
    if ControlEndpoint::parse(address).is_none() {
        return Err(NO_RUNTIME.to_owned());
    }
    change(project, "", |before, document| {
        let mut known = before.runtimes.iter();
        let place = known.position(|known| known.address.trim() == address);
        let list = document.entry("runtimes").or_insert_with(|| json!([]));
        let list = list.as_array_mut().ok_or("Expected a list of runtimes.")?;
        let place = place.unwrap_or_else(|| {
            list.push(json!({ "address": address }));
            list.len() - 1
        });
        if let Some(delivered) = delivered {
            list[place]["resource"] = json!(delivered.resource);
            if let Some(program) = delivered.program {
                list[place]["program"] = json!(program);
            }
            if let (Some(devices), Some(runtime)) = (delivered.devices, list[place].as_object_mut())
            {
                let any = !devices.is_empty();
                set(runtime, "devices", any.then(|| json!(devices)));
            }
        }
        Ok(())
    })
}

fn read(project: &Path) -> Result<File, String> {
    let file = path(project);
    let text = stored(&file)?.unwrap_or_default();
    toml::from_str(&text).map_err(|error| format!("{}: {error}", file.display()))
}

/// The text of `file`; `None` while it does not exist.
fn stored(file: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(file) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("{}: {error}", file.display())),
    }
}

/// Saves what `project` remembers of its searches. The text is written to a temporary file and renamed
/// over the old file, so a reader never sees half of it.
///
/// # Errors
/// The folder or the file cannot be written; the message names the file.
pub fn save(project: &Path, memory: &Memory) -> Result<(), String> {
    change(project, "[discover]\n", |before, document| {
        let next = json!(memory);
        let settings = document
            .entry("discover")
            .or_insert_with(|| json!({}))
            .as_object_mut()
            .ok_or("Expected a discover table.")?;
        for (field, changed) in [
            ("protocols", before.discover.protocols != memory.protocols),
            ("ignored", before.discover.ignored != memory.ignored),
        ] {
            if changed {
                set(settings, field, next.get(field).cloned());
            }
        }
        Ok(())
    })
}

/// Saves the computers on the canvas of `project`, as [`save`] saves its choices.
///
/// # Errors
/// As [`save`], and an address that names no computer or is there twice.
pub fn save_computers(project: &Path, computers: &[Computer]) -> Result<(), String> {
    check_computers(computers)?;
    change(project, "", |before, document| {
        if before.computers != computers {
            let kept = document.get("computers").and_then(Value::as_array).cloned();
            let kept = kept.unwrap_or_default();
            let list: Vec<Value> = (computers.iter().enumerate())
                .map(|(place, computer)| written(computer, place, computers.len(), &kept))
                .collect();
            set(
                document,
                "computers",
                (!list.is_empty()).then(|| json!(list)),
            );
        }
        Ok(())
    })
}

/// The entry of `computer`, the one at `place` of `many`: the entry that it has among those `kept` in
/// the file, with what another version of truST or the user wrote there, else a new one. A computer
/// whose address changed is at the same place of as many.
fn written(computer: &Computer, place: usize, many: usize, kept: &[Value]) -> Value {
    let own = kept
        .iter()
        .find(|entry| entry["address"] == computer.address)
        .or_else(|| kept.get(place).filter(|_| kept.len() == many));
    let mut entry = own.and_then(Value::as_object).cloned().unwrap_or_default();
    let fields = json!(computer);
    for key in ["address", "name", "runtimes"] {
        set(&mut entry, key, fields.get(key).cloned());
    }
    Value::Object(entry)
}

fn set(table: &mut Map<String, Value>, key: &str, value: Option<Value>) {
    match value {
        Some(value) => {
            table.insert(key.to_owned(), value);
        }
        None => {
            table.remove(key);
        }
    }
}

/// The change of such a file that this process makes: each reads what the one before it wrote.
static ONE_CHANGE: Mutex<()> = Mutex::new(());

/// Changes the file of `project`, which starts as `empty`: every other setting and every comment of it
/// stays, and it is written only when something changed.
fn change(
    project: &Path,
    empty: &str,
    change: impl FnOnce(&File, &mut Map<String, Value>) -> Result<(), String>,
) -> Result<(), String> {
    let _one = ONE_CHANGE.lock().unwrap_or_else(PoisonError::into_inner);
    let file = path(project);
    let stored_text = stored(&file)?;
    let source = stored_text.as_deref().unwrap_or(empty);
    let before = toml::from_str::<File>(source).map_err(|error| error.message().to_owned())?;
    let table = source
        .parse::<toml::Table>()
        .map_err(|error| error.message().to_owned())?;
    let mut document = json!(table);
    let document = document
        .as_object_mut()
        .ok_or("Expected a TOML document.")?;
    change(&before, document)?;
    let text = crate::config::edit_project_settings(source, document)?;
    if text == source {
        return Ok(());
    }
    if stored(&file)? != stored_text {
        return Err("The discovery choices changed. Reopen search and try again.".to_owned());
    }
    crate::control::write_project_files(&[(file, Some(text))])
}

#[cfg(test)]
#[path = "project_choices_tests.rs"]
mod tests;
