//! The project files that Devices & Connections edits (specification 25 §5.9): where each one is, the
//! schema of its reader, its values with the credentials masked, and the check of a new text by the
//! same reader that the runtime uses.

use std::path::{Component, Path, PathBuf};

use serde_json::{json, Value};
use trust_runtime::config::{edit_project_lists, fleet_manifest};
use trust_runtime::security::SECRET_MARKER;

use super::super::FILES;
use super::fields::{self, Field};
use super::revision::Revision;
use super::{Change, Problem};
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
}

impl Document {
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
        let shown = if name == "io.toml" {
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
        })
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
        }
    }

    /// Its settings, in the reader's order.
    pub(super) fn rows(&self) -> Vec<Field> {
        fields::fields(&self.schema, &self.values)
    }

    /// Adds it to `revision`, so that a save refuses a text that is no longer the one that the user saw.
    pub(super) fn identify(&self, revision: &mut Revision) {
        let mut text = vec![u8::from(self.stored.is_some())];
        text.extend(self.stored.as_deref().unwrap_or_default().bytes());
        let file = self.path.as_os_str().as_encoded_bytes();
        revision.add(self.name, file, &text, &self.values);
    }

    /// Makes `changes` in its values. Nothing is written.
    pub(super) fn apply(&mut self, changes: &[&Change]) -> Result<(), Problem> {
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
            row.edit(&mut self.values, &change.op, change.text())
                .map_err(|text| refused(text, Some(&change.id)))?;
            // A run of plain values shares one description of the file. An added or removed entry,
            // and another driver, change which settings there are.
            if change.op != "set"
                || follows
                || changes.get(index + 1).is_none_or(|next| next.op != "set")
            {
                rows = fields::fields(&self.schema, &self.values);
            }
        }
        Ok(())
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
        if self.name == "io.toml" {
            // What the reader says about the form of the file names the setting; the reason of a
            // credential that belongs to another device comes after it.
            io_form(&text).map_err(problem)?;
            let resolved = trust_runtime::web::restore_io_settings(&text, stored)
                .map_err(|error| problem(words::reason(&error.to_string())))?;
            let resolved = json!(resolved
                .parse::<toml::Table>()
                .map_err(|_| problem("Check the I/O settings.".into()))?);
            text = edit_project_lists(stored, &table(&resolved)?, &removed).map_err(problem)?;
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
            refused
                .message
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
        "io.toml" => {
            io_form(text)?;
            return trust_runtime::web::check_io_settings(text).map_err(|error| error.to_string());
        }
        _ => {}
    }
    if let Some(refused) = FILES
        .iter()
        .find(|f| f.names[0] == name)
        .and_then(|file| file.check.as_ref())
    {
        return match (refused.refusal)(text) {
            Some(error) => Err(first_line(&error.message, "Check this setting.")),
            None => Ok(()),
        };
    }
    match name {
        "security/deploy-keys.toml" => trust_runtime::web::validate_deploy_keys(text),
        "s7.toml" => trust_runtime::s7::parse_s7_toml(text)
            .map(|_| ())
            .map_err(|e| e.to_string()),
        "enip.toml" => trust_runtime::enip::parse_enip_toml(text)
            .map(|_| ())
            .map_err(|e| e.to_string()),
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
            for key in ["username", "password"] {
                if entry[key].is_string() {
                    entry[key] = SECRET_MARKER.into();
                }
            }
        }
    }
    Ok(values)
}
