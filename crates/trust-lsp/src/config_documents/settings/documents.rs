//! The project files that Devices & Connections edits (specification 25 §5.9): where each one is, the
//! schema of its reader, its values with the credentials masked, and the check of a new text by the
//! same reader that the runtime uses.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use serde_json::{json, Value};
use trust_runtime::bundle_builder::io_variables::{self, Refusal};
use trust_runtime::config::{edit_project_lists, fleet_manifest, ConfigRefusal};
use trust_runtime::hmi::access::password;
use trust_runtime::io::link_protocol;
use trust_runtime::security::SECRET_MARKER;

use super::super::{refusal, FILES};
use super::fields::{self, Field};
use super::revision::Revision;
use super::tree::entries;
use super::{Change, Problem};
use trust_devices::panes::forms::CatalogProtocol;
use trust_devices::words;

/// Readers without hover and completion of their own in an open document take part all the same.
/// The list names files only: every key and every rule comes from the reader.
#[cfg(test)]
const EXTRA: [&str; 7] = [
    ".trust-runtime/devices.toml",
    "registry.toml",
    "hmi/screen.toml",
    "plant.toml",
    "s7.toml",
    "enip.toml",
    "security/deploy-keys.toml",
];

/// The devices and their settings.
pub(super) const IO: &str = "io.toml";
/// The package registry's file, whose folder the user chooses.
pub(super) const REGISTRY: &str = "registry.toml";

/// Every file, by the name that `docs/public/reference/config` documents.
#[cfg(test)]
pub(super) fn files() -> impl Iterator<Item = &'static str> {
    FILES.iter().map(|file| file.names[0]).chain(EXTRA)
}

/// The schema of the reader of `name`.
pub(super) fn schema(name: &str) -> Option<Value> {
    Some(match name {
        ".trust-runtime/devices.toml" => trust_runtime::search::project_choices::settings_schema(),
        REGISTRY => trust_runtime::registry::registry_settings_schema(),
        "hmi/screen.toml" => trust_runtime::hmi::page_files::screen_settings_schema(),
        "plant.toml" => schemars::schema_for!(crate::handlers::PlantDesign).into(),
        "s7.toml" => trust_runtime::s7::s7_toml_schema(),
        "enip.toml" => trust_runtime::enip::enip_toml_schema(),
        "security/deploy-keys.toml" => trust_runtime::web::deploy_keys_schema(),
        _ => FILES.iter().find(|f| f.names[0] == name)?.schema.clone(),
    })
}

/// What a value of a Modbus device is on the device.
struct ModbusValue<'a> {
    /// The kind of a value of this device that says none itself.
    of_device: &'a str,
    /// Its own kind.
    function: &'a str,
}

/// One file of a project, as it is on disk.
pub(super) struct Document {
    /// Its name.
    pub(super) name: &'static str,
    /// Where it is.
    pub(super) path: PathBuf,
    /// The folder that owns it: the project's, or the package registry's.
    root: PathBuf,
    /// Its text; `None` for a file that is not there yet.
    stored: Option<String>,
    /// The text that an edit changes: the stored one with the credentials of `io.toml` masked.
    shown: String,
    /// The schema of its reader.
    schema: Value,
    /// Its values, with the credentials masked.
    pub(super) values: Value,
    /// What a new entry of a list starts with, by the key of the list.
    starts: BTreeMap<String, Vec<(String, String)>>,
}

impl Document {
    /// Its text with the edits, and with the credentials of `io.toml` masked.
    pub(super) fn text(&self) -> &str {
        &self.shown
    }

    /// The file `name` of `project`. The registry's folder is `registry`, which only the user's own
    /// choice names.
    pub(super) fn open(
        project: &Path,
        name: &'static str,
        registry: Option<&Path>,
    ) -> Result<Self, String> {
        let schema = schema(name).ok_or("This file has no settings.")?;
        let root = match registry.filter(|_| name == REGISTRY) {
            Some(folder) => folder
                .canonicalize()
                .map_err(|_| "Choose a registry folder that exists.")?,
            None => project.to_owned(),
        };
        if name == REGISTRY && root.join(name).is_symlink() {
            return Err("Choose the folder of the original registry file, not of a link.".into());
        }
        let path = document_path(&root, name)?;
        let stored = source(&path)?;
        let text = stored.as_deref().unwrap_or_default();
        if name == REGISTRY {
            trust_runtime::registry::check_registry_settings(&root, text)?;
        }
        let shown = if name == IO {
            trust_runtime::web::masked_io_settings(text).map_err(|error| error.to_string())?
        } else {
            text.to_owned()
        };
        let values = masked_values(name, &shown)?;
        Ok(Self {
            name,
            path,
            root,
            stored,
            shown,
            schema,
            values,
            starts: BTreeMap::new(),
        })
    }

    /// The document with lists whose new entries start as they do in `form`, which adds such a device: a new
    /// value of a Modbus device is a holding register (specification 25 §5.14).
    pub(super) fn starting_as(mut self, form: Option<&CatalogProtocol>) -> Self {
        let fields = form.map(|form| form.fields.as_slice()).unwrap_or_default();
        for field in fields {
            let template = field
                .list
                .as_ref()
                .and_then(|list| list.item_template.as_object());
            let Some(template) = template else {
                continue;
            };
            let start = |(key, value): (&String, &Value)| {
                let text = value.as_str().filter(|text| !text.is_empty())?;
                Some((key.clone(), text.to_owned()))
            };
            let starts = template.iter().filter_map(start).collect();
            self.starts.insert(field.id.clone(), starts);
        }
        self
    }

    /// Its text as it was read.
    pub(super) fn stored(&self) -> &str {
        self.stored.as_deref().unwrap_or_default()
    }

    /// The settings `values` that a chip keeps itself. No file holds them.
    pub(super) fn of_chip(values: Value) -> Self {
        Self {
            name: super::chip::DOCUMENT,
            path: PathBuf::new(),
            root: PathBuf::new(),
            stored: None,
            shown: String::new(),
            schema: trust_runtime::config::device_settings_schema(),
            values,
            starts: BTreeMap::new(),
        }
    }

    /// Its settings, in the reader's order.
    pub(super) fn rows(&self) -> Vec<Field> {
        let mut rows = fields::fields(&self.schema, &self.values);
        for row in &mut rows {
            if let Some(on) = self.is_on_without(&row.key) {
                row.default = Some(on.to_string());
            }
            if let Some(value) = self.modbus_value(&row.path) {
                match row.path.last().map(String::as_str) {
                    // truST finds a place for a value that has none.
                    Some("image_offset") => (row.required, row.removable) = (false, row.present),
                    Some("function") => row.default = Some(value.of_device.to_owned()),
                    Some("data_type") => {
                        let bits = entries::is_on_or_off(value.function);
                        row.default = Some(if bits { "bool" } else { "u16" }.to_owned());
                    }
                    _ => {}
                }
            }
        }
        rows
    }

    /// The value of a Modbus device that the setting at `path` of an `io.toml` belongs to.
    fn modbus_value(&self, path: &[String]) -> Option<ModbusValue<'_>> {
        let io = Some(&self.values["io"]).filter(|_| self.name == IO)?;
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        let (device, list, at) = match path[..] {
            ["io", "drivers", device, "params", list, at, _] => {
                (&io["drivers"][device.parse::<usize>().ok()?], list, at)
            }
            ["io", "params", list, at, _] => (io, list, at),
            _ => return None,
        };
        let driver = device["name"]
            .as_str()
            .or_else(|| device["driver"].as_str())?;
        let (function, otherwise) = match (link_protocol(driver)?, list) {
            ("modbus_tcp", "input_points") => ("input_function", "read_input_registers"),
            ("modbus_tcp", "output_points") => ("output_function", "write_multiple_registers"),
            _ => return None,
        };
        let params = &device["params"];
        let of_device = params[function].as_str().unwrap_or(otherwise);
        let own = params[list][at.parse::<usize>().ok()?]["function"].as_str();
        Some(ModbusValue {
            of_device,
            function: own.unwrap_or(of_device),
        })
    }

    /// Whether a switch that the file does not mention is on, where another setting decides that.
    fn is_on_without(&self, key: &str) -> Option<bool> {
        let values = &self.values;
        match (self.name, key) {
            ("runtime.toml", "runtime.control.debug_enabled") => {
                Some(values["runtime"]["control"]["mode"] == "debug")
            }
            (
                "trust-lsp.toml",
                "diagnostics.warn_implicit_conversion" | "diagnostics.warn_missing_else",
            ) => Some(
                values["project"]["vendor_profile"] != "siemens"
                    && values["diagnostics"]["rule_pack"] != "siemens-safety",
            ),
            // A computer keeps the text; only a chip has no room for it.
            ("trust-lsp.toml", "build.embed_source")
            // It runs as soon as the file holds something to simulate.
            | ("simulation.toml", "simulation.enabled") => Some(true),
            _ => None,
        }
    }

    /// Adds it to `revision`, so that a save refuses a text that is no longer the one that the user saw.
    pub(super) fn identify(&self, revision: &mut Revision) {
        let mut text = vec![u8::from(self.stored.is_some())];
        text.extend(self.stored.as_deref().unwrap_or_default().bytes());
        let file = self.path.as_os_str().as_encoded_bytes();
        revision.add(self.name, file, &text, &self.values);
    }

    /// Makes `changes` in its values, to save them (`saving`) or only to show them. Nothing is written.
    pub(super) fn apply(&mut self, changes: &[&Change], saving: bool) -> Result<(), Problem> {
        if self.stored.is_none() && !changes.is_empty() {
            match self.name {
                "plant.toml" => {
                    self.values["format"] = json!(crate::handlers::PlantDesign::default().format);
                }
                "hmi/screen.toml" => {
                    self.values["format"] = json!(trust_runtime::hmi::page_files::SUPPORTED_FORMAT);
                }
                _ => {}
            }
        }
        let refused = |text: String, id: Option<&str>| Problem {
            document: self.name.to_owned(),
            id: id.map(str::to_owned),
            text,
        };
        let mut rows = self.rows();
        for (index, change) in changes.iter().enumerate() {
            let Some(row) = rows.iter().find(|row| row.id == change.id) else {
                return Err(refused(
                    "This setting is no longer in the file. Reopen the settings.".into(),
                    None,
                ));
            };
            let follows = row.selects_driver();
            // The file keeps the hash of a display user's password. A strong one takes a computer a
            // moment, so what is only shown while the user types gets a weak one.
            let iterations = if saving {
                password::DEFAULT_ITERATIONS
            } else {
                password::MIN_ITERATIONS
            };
            let kept = if row.is_display_password() && !change.text().is_empty() {
                password::stored(change.text(), iterations)
                    .map(Cow::Owned)
                    .map_err(|text| refused(text, Some(&change.id)))?
            } else {
                Cow::Borrowed(change.text())
            };
            row.edit(&mut self.values, &change.op, &kept)
                .map_err(|text| refused(text, Some(&change.id)))?;
            // A run of plain values shares one description of the file. An added or removed entry,
            // and another driver, change which settings there are.
            let list = (change.op == "add").then(|| row.path.clone());
            if change.op != "set"
                || follows
                || changes.get(index + 1).is_none_or(|next| next.op != "set")
            {
                rows = self.rows();
            }
            if let Some(list) = list {
                self.start(&list, &rows);
                rows = self.rows();
            }
        }
        Ok(())
    }

    /// Gives the new entry, which is the last one of the list at `list`, the values that it starts with.
    fn start(&mut self, list: &[String], rows: &[Field]) {
        let starts = list.last().and_then(|key| self.starts.get(key));
        let Some(starts) = starts.filter(|starts| !starts.is_empty()) else {
            return;
        };
        let is_entry =
            |row: &&Field| row.path.len() == list.len() + 1 && row.path.starts_with(list);
        let Some(entry) = rows.iter().rev().find(is_entry).map(|entry| &entry.path) else {
            return;
        };
        for (key, text) in starts {
            let row = rows
                .iter()
                .find(|row| row.path.split_last() == Some((key, entry.as_slice())));
            // What the form says in another spelling than the file stays empty, as every other setting.
            if let Some(row) = row {
                let _ = row.edit(&mut self.values, "set", text);
            }
        }
    }

    /// Its new text after `changes`, checked by its reader; `None` when the text stays as it is.
    pub(super) fn edited(&self, changes: &[&Change]) -> Result<Option<String>, Problem> {
        let stored = self.stored.as_deref().unwrap_or_default();
        let problem = |text: String| Problem {
            document: self.name.to_owned(),
            id: None,
            text: self.without_credentials(changes, text),
        };
        let removed: Vec<Vec<String>> = changes
            .iter()
            .filter(|change| change.op == "remove")
            .filter_map(|change| serde_json::from_str(&change.id).ok())
            .collect();
        let mut values = self.values.clone();
        if self.name == "opcua_client.toml" {
            trust_runtime::control::restore_project_client_logins(stored, &mut values)
                .map_err(problem)?;
        }
        let table = |values: &Value| {
            values
                .as_object()
                .cloned()
                .ok_or_else(|| problem("The settings are not a table.".into()))
        };
        let mut text =
            edit_project_lists(&self.shown, &table(&values)?, &removed).map_err(problem)?;
        if text == self.shown {
            return Ok(None);
        }
        if self.name == IO {
            // What the reader says about the form of the file names the setting; the reason of a
            // credential that belongs to another device comes after it.
            io_form(&text).map_err(problem)?;
            let resolved = trust_runtime::web::restore_io_settings(&text, stored)
                .map_err(|error| problem(words::reason(&error.to_string())))?;
            let resolved = json!(resolved
                .parse::<toml::Table>()
                .map_err(|_| problem("Check the I/O settings.".into()))?);
            text = edit_project_lists(stored, &table(&resolved)?, &removed).map_err(problem)?;
            if let Some(refused) = self.refused_value(&text) {
                return Err(Problem {
                    id: refused.id,
                    ..problem(refused.text)
                });
            }
        }
        if let Err(message) = self.check(&text) {
            // A file that was refused before the change is not made right by blaming the change.
            if self.stored.is_some() && self.check(stored).as_ref() == Err(&message) {
                return Err(problem(format!(
                    "{} already had an error before this change: {message}",
                    self.name
                )));
            }
            // Several settings can change at once. Name one only when the reader's message can
            // mean no other.
            let rows = self.rows();
            let mut named = rows.iter().filter(|row| {
                changes.iter().any(|change| change.id == row.id)
                    && (changes.len() == 1 || row.named_in(&message))
            });
            let id = named
                .next()
                .filter(|_| named.next().is_none())
                .map(|row| row.id.clone());
            return Err(Problem {
                id,
                ..problem(message)
            });
        }
        Ok(Some(text))
    }

    /// The mistake that the file has as it stands, at the setting that it is about; `None` when its reader takes
    /// the file, or when what it says can mean several settings. It repeats no credential of the changes that wait.
    pub(super) fn mistake(&self, waiting: &[&Change]) -> Option<Problem> {
        let message = self.check(self.stored.as_deref()?).err()?;
        let rows = self.rows();
        let mut named = rows.iter().filter(|row| row.named_in(&message));
        let row = named.next().filter(|_| named.next().is_none())?;
        Some(Problem {
            document: self.name.to_owned(),
            id: Some(row.id.clone()),
            text: self.without_credentials(waiting, message),
        })
    }

    /// The first value in `text`, a new `io.toml`, that the program cannot have as its variable
    /// (specification 11, "Values by name").
    fn refused_value(&self, text: &str) -> Option<Problem> {
        let refused = io_variables::refusals(&self.root, self.stored.as_deref(), text);
        let Refusal {
            driver,
            key,
            message,
        } = refused.into_iter().next()?;
        let key = key.replace('[', ".").replace(']', "");
        let keys = [
            format!("io.drivers.{driver}.params.{key}"),
            format!("io.params.{key}"),
        ];
        let id = self
            .rows()
            .into_iter()
            .find(|row| keys.contains(&row.key))
            .map(|row| row.id);
        Some(Problem {
            document: self.name.to_owned(),
            id,
            text: message,
        })
    }

    /// Whether the file on disk is still the one that was read.
    pub(super) fn is_current(&self) -> bool {
        source(&self.path).is_ok_and(|now| now == self.stored)
            && document_path(&self.root, self.name).is_ok_and(|path| path == self.path)
    }

    fn check(&self, text: &str) -> Result<(), String> {
        let checked = if self.name == REGISTRY {
            trust_runtime::registry::check_registry_settings(&self.root, text)
        } else {
            check(self.name, text)
        };
        checked.map_err(|message| words::reason(&message))
    }

    /// `message` when it repeats no credential of the file or of `changes`: a reader quotes the value
    /// that it refuses.
    fn without_credentials(&self, changes: &[&Change], message: String) -> String {
        let mut credentials: Vec<String> = changes
            .iter()
            .filter_map(|change| change.secret.clone())
            .collect();
        if let Ok(table) = self
            .stored
            .as_deref()
            .unwrap_or_default()
            .parse::<toml::Table>()
        {
            fields::credentials(&json!(table), false, &mut credentials);
        }
        if credentials
            .iter()
            .any(|credential| !credential.trim().is_empty() && message.contains(credential.trim()))
        {
            "A credential has a value that this setting does not take.".to_owned()
        } else {
            message
        }
    }
}

/// Whether `io.toml` has the form that its reader takes, before its drivers are asked.
fn io_form(text: &str) -> Result<(), String> {
    match trust_runtime::config::io_toml_refusal(text) {
        Some(refused) => Err(words::reason(
            refusal::named(text, &refused)
                .lines()
                .next()
                .unwrap_or("Check the I/O settings."),
        )),
        None => Ok(()),
    }
}

fn source(path: &Path) -> Result<Option<String>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("The file could not be read. {error}")),
    }
}

/// A client file or the key file can have a name of its own in `runtime.toml`. A path that leaves the
/// project, itself or through a link, is refused.
fn document_path(project: &Path, name: &str) -> Result<PathBuf, String> {
    let mut path = match name {
        "trust-lsp.toml" => {
            crate::config::find_config_file(project).unwrap_or_else(|| project.join(name))
        }
        "ads.toml"
        | "opcua_client.toml"
        | "s7.toml"
        | "enip.toml"
        | "security/deploy-keys.toml" => {
            let config = source(&project.join("runtime.toml"))?.unwrap_or_default();
            let table = config
                .parse::<toml::Table>()
                .map_err(|_| "runtime.toml has an error. Correct it first.")?;
            let (section, key) = if name == "security/deploy-keys.toml" {
                ("deploy", "keyring_path")
            } else {
                (name.trim_end_matches(".toml"), "config_path")
            };
            let configured = table
                .get("runtime")
                .and_then(|runtime| runtime.get(section))
                .and_then(|client| client.get(key))
                .and_then(toml::Value::as_str)
                .unwrap_or(name);
            let path = Path::new(configured);
            if path
                .components()
                .any(|part| matches!(part, Component::ParentDir))
            {
                return Err("runtime.toml names a file outside this project.".into());
            }
            project.join(path)
        }
        _ => project.join(name),
    };
    if path.exists() {
        path = path
            .canonicalize()
            .map_err(|error| format!("The file could not be opened. {error}"))?;
    } else {
        let closest = path
            .ancestors()
            .find(|p| p.exists())
            .and_then(|p| p.canonicalize().ok())
            .ok_or("The project folder could not be opened.")?;
        if !closest.starts_with(project) || !closest.is_dir() {
            return Err("The file is outside this project.".into());
        }
    }
    if !path.starts_with(project) || path.extension().is_none_or(|ext| ext != "toml") {
        return Err("The file is outside this project.".into());
    }
    Ok(path)
}

/// Whether the reader of `name` accepts `text`; else its reason, without the line of the file, which
/// can hold a password.
pub(super) fn check(name: &str, text: &str) -> Result<(), String> {
    let first_line = |message: &str, otherwise: &str| {
        message
            .lines()
            .next()
            .filter(|line| !line.trim().is_empty())
            .unwrap_or(otherwise)
            .to_owned()
    };
    match name {
        ".trust-runtime/devices.toml" => {
            return trust_runtime::search::project_choices::check_settings(text);
        }
        "hmi/screen.toml" => {
            return trust_runtime::hmi::page_files::parse_screen(name, text)
                .map(|_| ())
                .map_err(|issues| {
                    let message = issues.first().map_or("", |issue| issue.message.as_str());
                    first_line(message, "Check the display settings.")
                });
        }
        "plant.toml" => {
            return crate::handlers::PlantDesign::parse(text)
                .map(|_| ())
                .map_err(|error| first_line(&error, "Check the equipment design."));
        }
        IO => {
            io_form(text)?;
            return trust_runtime::web::check_io_settings(text).map_err(|error| error.to_string());
        }
        _ => {}
    }
    let reader: Option<fn(&str) -> Option<ConfigRefusal>> = match name {
        "s7.toml" => Some(trust_runtime::config::s7_toml_refusal),
        "enip.toml" => Some(trust_runtime::config::enip_toml_refusal),
        _ => FILES
            .iter()
            .find(|file| file.names[0] == name)
            .and_then(|file| file.check.as_ref())
            .map(|check| check.refusal),
    };
    if let Some(refusal_of) = reader {
        return match refusal_of(text) {
            Some(error) => Err(first_line(
                &refusal::named(text, &error),
                "Check this setting.",
            )),
            None => Ok(()),
        };
    }
    match name {
        "security/deploy-keys.toml" => trust_runtime::web::validate_deploy_keys(text),
        "fleet.toml" => {
            let fleet = toml::from_str(text).map_err(|error: toml::de::Error| {
                first_line(error.message(), "Check the names, folders and ports.")
            })?;
            fleet_manifest::validate_manifest(&fleet).map_err(|e| e.to_string())
        }
        "trust-lsp.toml" => match crate::config::configuration_issues(text).first() {
            Some(issue) => Err(first_line(&issue.message, "Check this project setting.")),
            None => Ok(()),
        },
        "trust.toml" => {
            let table = text
                .parse::<toml::Table>()
                .map_err(|error| first_line(error.message(), "Check the project settings."))?;
            trust_runtime::native::rust_pous::layout_from_settings(&table).map(|_| ())
        }
        _ => Err("This file has no reader.".into()),
    }
}

fn masked_values(name: &str, input: &str) -> Result<Value, String> {
    let mut values = json!(input.parse::<toml::Table>().map_err(|error| {
        // The parser's own text shows the line, which can hold a password.
        format!(
            "{name} is not valid TOML: {}.",
            error.message().trim_end_matches('.')
        )
    })?);
    if name == "opcua_client.toml"
        && let Some(entries) = values.get_mut("connections").and_then(Value::as_array_mut)
    {
        for entry in entries {
            if entry["password"].is_string() {
                entry["password"] = SECRET_MARKER.into();
            }
        }
    }
    Ok(values)
}
