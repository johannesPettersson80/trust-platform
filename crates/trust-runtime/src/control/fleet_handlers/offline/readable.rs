//! What a runtime takes from the files of its project although one of them has a mistake
//! (specification 11 §6.8.1a, "A project with a mistake"). The reader of each file decides, entry by
//! entry: a refused entry keeps its place in the picture, with the reader's reason, and everything
//! beside it stays as it is. No reason shows a value of a credential.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use serde_json::json;
use smol_str::SmolStr;
use toml::{Table, Value};

use super::project_sidecar_path;
use crate::ads::AdsClientConfig;
use crate::config::{
    ads_toml_refusal, enip_toml_refusal, io_toml_refusal, opcua_client_toml_refusal,
    runtime_toml_refusal, s7_toml_refusal, ConfigRefusal, IoConfig, IoDriverConfig, RuntimeConfig,
};
use crate::error::RuntimeError;
use crate::fleet_topology::{FleetEndpoint, FleetProblem};
use crate::io::IoDriverRegistry;
use crate::opcua::OpcUaClientConfig;

/// What every runtime needs, for the parts that a refused `runtime.toml` leaves open.
const LEAST: &str = "[bundle]\nversion = 1\n[resource]\nname = \"runtime\"\n\
                     cycle_interval_ms = 100\n[runtime.control]\nmode = \"production\"\n\
                     debug_enabled = false\n[runtime.log]\nlevel = \"info\"\n[runtime.retain]\n\
                     mode = \"none\"\nsave_interval_ms = 1000\n[runtime.watchdog]\nenabled = false\n\
                     timeout_ms = 5000\naction = \"halt\"\n[runtime.fault]\npolicy = \"halt\"\n";

/// The keys whose values no reason shows.
const CREDENTIALS: [&str; 8] = [
    "password",
    "passwd",
    "secret",
    "token",
    "auth_token",
    "username",
    "private_key",
    "key_passphrase",
];

/// The health word of a connection that the runtime refuses.
pub(in crate::control::fleet_handlers) const REFUSED: &str = "refused";

type Refusal = fn(&str) -> Option<ConfigRefusal>;

/// An entry of a file's list.
pub(super) struct Entry {
    pub(super) table: Table,
    /// Why the runtime refuses it.
    pub(super) refusal: Option<String>,
}

impl Entry {
    pub(super) fn text(&self, key: &str) -> Option<&str> {
        let text = self.table.get(key)?.as_str()?.trim();
        (!text.is_empty()).then_some(text)
    }

    /// Where it goes, unless its address hides a login.
    fn address(&self) -> Option<&str> {
        ["endpoint_url", "host"]
            .into_iter()
            .find_map(|key| self.text(key))
            .filter(|address| !address.contains('@'))
    }

    /// The name that its card shows.
    pub(super) fn name(&self, otherwise: &str) -> String {
        self.text("name").unwrap_or(otherwise).to_owned()
    }
}

/// `runtime.toml` as far as the runtime takes it. A file that is missing makes the folder no project.
pub(super) fn runtime(
    project: &Path,
    problems: &mut Vec<FleetProblem>,
) -> Result<RuntimeConfig, String> {
    const FILE: &str = "runtime.toml";
    let text = fs::read_to_string(project.join(FILE))
        .map_err(|error| format!("failed to load {FILE}: {error}"))?;
    let Some(refused) = runtime_toml_refusal(&text) else {
        return RuntimeConfig::from_text(&text)
            .map_err(|error| format!("failed to load {FILE}: {error}"));
    };
    let mut taken: Table = LEAST.parse().unwrap_or_default();
    if let Some(folder) = project.file_name().and_then(|name| name.to_str()) {
        set(
            &mut taken,
            &["resource".into(), "name".into()],
            folder.into(),
        );
    }
    let written = text.parse::<Table>().unwrap_or_default();
    // A part can need another one, such as a web page with TLS the runtime's certificate.
    let mut left = parts(&written);
    loop {
        let before = left.len();
        left.retain(|(path, value)| {
            let mut next = taken.clone();
            set(&mut next, path, value.clone());
            let refused = runtime_toml_refusal(&next.to_string()).is_some();
            if !refused {
                taken = next;
            }
            refused
        });
        if left.is_empty() || left.len() == before {
            break;
        }
    }
    let before = problems.len();
    for (path, value) in left {
        let mut alone = taken.clone();
        set(&mut alone, &path, value);
        let alone = alone.to_string();
        if let Some(refused) = runtime_toml_refusal(&alone) {
            let message = match setting(&alone, &refused) {
                Some((table, key)) => format!("{table}.{key}: {}", refused.message),
                None => refused.message,
            };
            problems.push(problem(FILE, None, &message, &written));
        }
    }
    if problems.len() == before {
        problems.push(problem(
            FILE,
            line(&text, &refused),
            &refused.message,
            &written,
        ));
    }
    RuntimeConfig::from_text(&taken.to_string())
        .map_err(|error| format!("failed to load {FILE}: {error}"))
}

/// The settings of a `runtime.toml` that its reader can judge apart from each other.
fn parts(written: &Table) -> Vec<(Vec<String>, Value)> {
    let mut parts = Vec::new();
    for (name, value) in written {
        match value {
            Value::Table(section) => parts.extend(
                section
                    .iter()
                    .map(|(key, value)| (vec![name.clone(), key.clone()], value.clone())),
            ),
            other => parts.push((vec![name.clone()], other.clone())),
        }
    }
    parts
}

fn set(table: &mut Table, path: &[String], value: Value) {
    let Some((last, parents)) = path.split_last() else {
        return;
    };
    let mut table = table;
    for parent in parents {
        let entry = table
            .entry(parent.clone())
            .or_insert_with(|| Value::Table(Table::new()));
        let Value::Table(inner) = entry else {
            return;
        };
        table = inner;
    }
    table.insert(last.clone(), value);
}

/// The I/O drivers of `io.toml`, each with the reason why the runtime would not start with it.
pub(super) fn io_drivers(
    project: &Path,
    problems: &mut Vec<FleetProblem>,
) -> Vec<(IoDriverConfig, Option<String>)> {
    const FILE: &str = "io.toml";
    let Some(text) = text_of(&project.join(FILE), FILE, false, problems) else {
        return Vec::new();
    };
    let written = text.parse::<Table>().unwrap_or_default();
    let drivers = match IoConfig::from_text(&text) {
        Ok(config) => config
            .drivers
            .into_iter()
            .map(|driver| (driver, None))
            .collect(),
        Err(_) => entries(FILE, &text, &["io", "drivers"], io_toml_refusal, problems)
            .into_iter()
            .enumerate()
            .map(|(index, entry)| (driver_of(&entry, index), entry.refusal))
            .collect::<Vec<_>>(),
    };
    let registry = IoDriverRegistry::default_registry();
    drivers
        .into_iter()
        .map(|(driver, refusal)| {
            // The driver itself knows what its settings must hold. The files that they name lie where
            // the runtime runs, which may be another computer (specification 32 §3).
            let refusal = refusal.or_else(|| {
                let refused = driver.enabled.then(|| {
                    registry
                        .check_text(driver.name.as_str(), &driver.params)
                        .err()
                })??;
                Some(without_credentials(&reason(&refused), &written))
            });
            (driver, refusal)
        })
        .collect()
}

fn driver_of(entry: &Entry, index: usize) -> IoDriverConfig {
    IoDriverConfig {
        name: SmolStr::new(entry.name(&format!("driver {}", index + 1))),
        params: entry
            .table
            .get("params")
            .filter(|params| params.is_table())
            .cloned()
            .unwrap_or_else(|| Value::Table(Table::new())),
        enabled: entry
            .table
            .get("enabled")
            .and_then(Value::as_bool)
            .unwrap_or(true),
    }
}

/// The connections of a client file: what the runtime takes, and the entries that it refuses.
pub(super) struct Client<T> {
    pub(super) config: T,
    /// The entries that the runtime refuses, each with its place in the file.
    pub(super) refused: Vec<(usize, Entry)>,
}

impl<T> Client<T> {
    /// Whether the file holds no connection, taken or refused.
    pub(super) fn is_empty(&self, taken: usize) -> bool {
        taken == 0 && self.refused.is_empty()
    }

    /// Gives `endpoint` the connections that the runtime refuses, each with its reason. They stand
    /// beside the parameters, never in them: a form writes those back.
    pub(super) fn refuse(&self, endpoint: &mut FleetEndpoint) {
        let Some((_, first)) = self.refused.first() else {
            return;
        };
        endpoint.health = REFUSED.to_owned();
        endpoint.detail = format!(
            "{}: {}",
            first.name("connection"),
            first.refusal.as_deref().unwrap_or_default()
        );
        let refused: Vec<_> = self
            .refused
            .iter()
            .map(|(index, entry)| {
                json!({
                    "index": index,
                    "name": entry.name("connection"),
                    "address": entry.address(),
                    "reason": entry.refusal,
                })
            })
            .collect();
        if let Some(params) = endpoint.params.as_mut() {
            params["refused_connections"] = json!(refused);
        }
    }
}

pub(super) fn ads(
    project: &Path,
    path: &Path,
    problems: &mut Vec<FleetProblem>,
) -> Client<AdsClientConfig> {
    client(project, path, "ADS", ads_toml_refusal, problems, |text| {
        crate::ads::parse_ads_toml(text)
            .ok()
            .unwrap_or(AdsClientConfig {
                connections: Vec::new(),
            })
    })
}

pub(super) fn opcua(
    project: &Path,
    path: &Path,
    problems: &mut Vec<FleetProblem>,
) -> Client<OpcUaClientConfig> {
    client(
        project,
        path,
        "OPC UA client",
        opcua_client_toml_refusal,
        problems,
        |text| {
            crate::opcua::parse_opcua_client_toml(text)
                .ok()
                .unwrap_or(OpcUaClientConfig {
                    connections: Vec::new(),
                })
        },
    )
}

fn client<T>(
    project: &Path,
    path: &Path,
    label: &str,
    refusal: Refusal,
    problems: &mut Vec<FleetProblem>,
    read: impl Fn(&str) -> T,
) -> Client<T> {
    let Some((file, text)) = sidecar(project, path, label, problems) else {
        return Client {
            config: read(""),
            refused: Vec::new(),
        };
    };
    if refusal(&text).is_none() {
        return Client {
            config: read(&text),
            refused: Vec::new(),
        };
    }
    let (refused, taken): (Vec<_>, Vec<_>) =
        entries(&file, &text, &["connections"], refusal, problems)
            .into_iter()
            .enumerate()
            .partition(|(_, entry)| entry.refusal.is_some());
    let mut readable = Table::new();
    readable.insert(
        "connections".to_owned(),
        Value::Array(
            taken
                .into_iter()
                .map(|(_, entry)| Value::Table(entry.table))
                .collect(),
        ),
    );
    Client {
        config: read(&readable.to_string()),
        refused,
    }
}

/// The connections of `s7.toml` or `enip.toml`.
pub(super) fn industrial(
    project: &Path,
    path: &Path,
    protocol: &str,
    problems: &mut Vec<FleetProblem>,
) -> Vec<Entry> {
    let (label, refusal): (_, Refusal) = if protocol == "s7" {
        ("S7", s7_toml_refusal)
    } else {
        ("EtherNet/IP", enip_toml_refusal)
    };
    let Some((file, text)) = sidecar(project, path, label, problems) else {
        return Vec::new();
    };
    entries(&file, &text, &["connections"], refusal, problems)
}

/// The name that the problems of a client file give it, and its text; `None` when it cannot be read,
/// which is a problem of its own.
fn sidecar(
    project: &Path,
    path: &Path,
    label: &str,
    problems: &mut Vec<FleetProblem>,
) -> Option<(String, String)> {
    let text = match project_sidecar_path(project, path, label) {
        Ok(file) => text_of(&file, &path.display().to_string(), true, problems),
        Err(message) => {
            problems.push(FleetProblem {
                file: "runtime.toml".to_owned(),
                line: None,
                message,
            });
            None
        }
    }?;
    Some((path.display().to_string(), text))
}

fn text_of(
    path: &Path,
    file: &str,
    needed: bool,
    problems: &mut Vec<FleetProblem>,
) -> Option<String> {
    match fs::read_to_string(path) {
        Ok(text) => Some(text),
        Err(error) if error.kind() == ErrorKind::NotFound && !needed => None,
        Err(error) => {
            problems.push(FleetProblem {
                file: file.to_owned(),
                line: None,
                message: if error.kind() == ErrorKind::NotFound {
                    "the file is missing".to_owned()
                } else {
                    format!("the file cannot be read: {error}")
                },
            });
            None
        }
    }
}

/// The entries of the list at `path`, each read alone and then beside those before it: of two with the
/// same name the later one is refused. What the reader refuses about the file apart from one entry is a
/// problem of the file.
fn entries(
    file: &str,
    text: &str,
    path: &[&str],
    refusal: Refusal,
    problems: &mut Vec<FleetProblem>,
) -> Vec<Entry> {
    let written = text.parse::<Table>().unwrap_or_default();
    let list = path
        .iter()
        .try_fold(None, |value: Option<&Value>, key| {
            Some(Some(match value {
                None => written.get(*key)?,
                Some(value) => value.get(key)?,
            }))
        })
        .flatten()
        .and_then(Value::as_array);
    let judged = |entries: &[&Table], own: &Table| {
        let text = holding(path, entries).to_string();
        let refused = refusal(&text)?;
        let message = match setting(&text, &refused) {
            Some((_, key)) => format!("{key}: {}", refused.message),
            None => of_entry(&refused.message).to_owned(),
        };
        Some(without_credentials(&message, own))
    };
    let mut entries: Vec<Entry> = list
        .into_iter()
        .flatten()
        .filter_map(Value::as_table)
        .map(|table| Entry {
            table: table.clone(),
            refusal: judged(&[table], table),
        })
        .collect();
    let all: Vec<&Table> = entries.iter().map(|entry| &entry.table).collect();
    if entries.iter().all(|entry| entry.refusal.is_none()) && judged(&all, &written).is_some() {
        let mut taken: Vec<Table> = Vec::new();
        for entry in &mut entries {
            let beside: Vec<&Table> = taken.iter().chain([&entry.table]).collect();
            entry.refusal = judged(&beside, &entry.table);
            if entry.refusal.is_none() {
                taken.push(entry.table.clone());
            }
        }
    }
    if entries.iter().all(|entry| entry.refusal.is_none())
        && let Some(refused) = refusal(text)
    {
        problems.push(problem(
            file,
            line(text, &refused),
            &refused.message,
            &written,
        ));
    }
    entries
}

/// A file whose list at `path` holds `entries` and nothing else.
fn holding(path: &[&str], entries: &[&Table]) -> Table {
    let list = entries.iter().map(|entry| Value::Table((*entry).clone()));
    let (Some((last, parents)), list) = (path.split_last(), Value::Array(list.collect())) else {
        return Table::new();
    };
    let within = Table::from_iter([((*last).to_owned(), list)]);
    parents.iter().rev().fold(within, |inner, key| {
        Table::from_iter([((*key).to_owned(), Value::Table(inner))])
    })
}

/// A reason without the name of the only entry that it can speak of.
fn of_entry(message: &str) -> &str {
    let message = message.trim();
    if !message.starts_with("connection ") {
        return message;
    }
    message
        .split_once(": ")
        .map_or(message, |(_, reason)| reason)
}

fn reason(error: &RuntimeError) -> String {
    match error {
        RuntimeError::InvalidConfig(message) => message.to_string(),
        other => other.to_string(),
    }
}

fn problem(file: &str, line: Option<usize>, message: &str, written: &Table) -> FleetProblem {
    FleetProblem {
        file: file.to_owned(),
        line,
        message: without_credentials(message, written),
    }
}

/// The table and the key of the setting whose value is of the wrong kind: TOML's reading says where
/// it stands in `text`, and not what it is called. The text is one that TOML wrote itself.
fn setting<'a>(text: &'a str, refused: &ConfigRefusal) -> Option<(&'a str, &'a str)> {
    let at = refused.span.as_ref()?.start;
    let before = text.get(..at)?;
    let start = before.rfind('\n').map_or(0, |end| end + 1);
    // What the reading says of a key names it.
    let (key, _) = before.get(start..)?.split_once(" = ")?;
    let table = before.lines().rev().find(|line| line.starts_with('['))?;
    Some((table.trim_matches(['[', ']']), key))
}

/// The line where TOML's reading of `text` stopped.
fn line(text: &str, refused: &ConfigRefusal) -> Option<usize> {
    let at = refused.span.as_ref()?.start;
    Some(text.get(..at)?.matches('\n').count() + 1)
}

/// `message` without a value that `written` keeps under the name of a credential, and without a
/// login that an address holds.
fn without_credentials(message: &str, written: &Table) -> String {
    let mut hidden = Vec::new();
    collect(written, false, &mut hidden);
    // The longest first: a value can hold another one.
    hidden.sort_by_key(|value| std::cmp::Reverse(value.len()));
    hidden.iter().fold(message.to_owned(), |message, value| {
        message.replace(value.as_str(), "…")
    })
}

fn collect(table: &Table, credential: bool, hidden: &mut Vec<String>) {
    for (key, value) in table {
        let credential = credential || CREDENTIALS.contains(&key.to_ascii_lowercase().as_str());
        for value in value
            .as_array()
            .map_or(std::slice::from_ref(value), Vec::as_slice)
        {
            match value {
                Value::Table(inner) => collect(inner, credential, hidden),
                Value::String(text) if credential => hidden.push(text.trim().to_owned()),
                Value::String(text) => hidden.extend(
                    text.rsplit_once('@')
                        .map(|(login, _)| login.rsplit('/').next().unwrap_or(login).to_owned()),
                ),
                other if credential => hidden.push(other.to_string()),
                _ => {}
            }
        }
    }
    hidden.retain(|value| !value.is_empty());
}
