//! Why the runtime refuses the text of one of its configuration files, in its own words and with
//! where in the text, as the language server shows it while the file is typed (specification 14
//! §6.6.12; specification 25 §12.3). The check is the one that the runtime makes of the file's
//! text when it loads the file, and its message for the file on disk is unchanged.

use std::fmt;
use std::ops::Range;

use crate::error::RuntimeError;
use crate::security::is_secret_param_key;

/// Why the runtime refuses a configuration file's text, in its own words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigRefusal {
    /// What the runtime says: TOML's message where TOML's reading refuses the text, else the
    /// runtime's message, which names the setting whose value it refuses.
    pub message: String,
    /// The bytes of the text that TOML's reading names, where it refuses the text: its syntax, a
    /// key that the file does not take, a value of the wrong kind or a setting that a table
    /// leaves out. `None` for a refusal of a setting's value.
    pub span: Option<Range<usize>>,
}

/// How the runtime's reading of a configuration file's text failed.
pub(crate) enum Refused {
    /// TOML's reading of the text into the file's settings.
    Toml(TomlRefusal),
    /// The runtime's check of the settings' values.
    Settings(RuntimeError),
}

/// TOML's refusal of a configuration file's text, which quotes no line of the text and no value of
/// a secret key (specification 11, "Runtime configuration loading and validation contract";
/// checklist G573). Its display is the refusal of the file on disk after the file's name:
/// `TOML parse error at line 10, column 14: …`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TomlRefusal {
    /// TOML's message; for the value of a secret key, the key and what TOML expected instead.
    message: String,
    /// The bytes of the text that TOML's reading names.
    span: Option<Range<usize>>,
    /// The line and the column, each from 1, where those bytes start.
    position: Option<(usize, usize)>,
}

impl TomlRefusal {
    /// The refusal of `text` that TOML's reading gives as `message` at the bytes `span`: the
    /// reading of a file's settings (`toml`), or of the document that an apply edits
    /// (`toml_edit`).
    pub(crate) fn new(message: &str, span: Option<Range<usize>>, text: &str) -> Self {
        let start = span.as_ref().map(|span| span.start);
        let message = message.trim_end();
        let message = match start.and_then(|start| value_key(text, start)) {
            Some(key) if is_secret_param_key(key) => secret_message(key, message),
            _ => message.to_owned(),
        };
        Self {
            message,
            position: start.map(|start| line_and_column(text, start)),
            span,
        }
    }
}

impl fmt::Display for TomlRefusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.position {
            Some((line, column)) => write!(
                formatter,
                "TOML parse error at line {line}, column {column}: {}",
                self.message
            ),
            None => write!(formatter, "TOML parse error: {}", self.message),
        }
    }
}

/// `text`, a configuration file's text, read into the settings `T`, or TOML's refusal of it.
pub(crate) fn from_toml<T: serde::de::DeserializeOwned>(text: &str) -> Result<T, Refused> {
    toml::from_str(text)
        .map_err(|error| Refused::Toml(TomlRefusal::new(error.message(), error.span(), text)))
}

/// The key whose value holds the byte `start` of `text`: the last key before the last `=` that
/// precedes `start` on its line, as `password` of `password = 1`, of `a.password = 1` and of
/// `params = { password = 1 }`; `None` where no `=` precedes `start` on its line.
fn value_key(text: &str, start: usize) -> Option<&str> {
    let before = text.get(..start)?;
    let line = &before[before.rfind('\n').map_or(0, |newline| newline + 1)..];
    let key = line[..line.rfind('=')?].trim_end();
    let key = key.rsplit(['{', ',', ' ', '\t', '.']).next()?;
    Some(key.trim_matches(['"', '\'']))
}

/// The refusal of the value of the secret key `key`: the key and what TOML's `message` says it
/// expected, without the value, which the message may quote (`invalid type: integer `5`, expected
/// a string`).
fn secret_message(key: &str, message: &str) -> String {
    match message.rfind(", expected ") {
        Some(at) => format!("the value of `{key}` is not valid: {}", &message[at + 2..]),
        None => format!("the value of `{key}` is not valid"),
    }
}

/// The line and the column, each from 1, of the byte `start` of `text`, the column counted in
/// characters, as TOML counts it.
fn line_and_column(text: &str, start: usize) -> (usize, usize) {
    let before = text.get(..start).unwrap_or(text);
    let line_start = before.rfind('\n').map_or(0, |newline| newline + 1);
    (
        before.matches('\n').count() + 1,
        before[line_start..].chars().count() + 1,
    )
}

impl From<Refused> for ConfigRefusal {
    fn from(refused: Refused) -> Self {
        match refused {
            Refused::Toml(refusal) => Self {
                message: refusal.message,
                span: refusal.span,
            },
            Refused::Settings(RuntimeError::InvalidConfig(message)) => Self {
                message: message.to_string(),
                span: None,
            },
            Refused::Settings(other) => Self {
                message: other.to_string(),
                span: None,
            },
        }
    }
}

/// The runtime's first refusal of `text`, a `runtime.toml`; `None` where it takes the text.
#[must_use]
pub fn runtime_toml_refusal(text: &str) -> Option<ConfigRefusal> {
    super::parser::read_runtime_toml(text)
        .err()
        .map(ConfigRefusal::from)
}

/// The runtime's first refusal of `text`, an `io.toml`; `None` where it takes the text.
#[must_use]
pub fn io_toml_refusal(text: &str) -> Option<ConfigRefusal> {
    super::parser::read_io_toml(text)
        .err()
        .map(ConfigRefusal::from)
}

/// The runtime's first refusal of `text`, an `ads.toml`; `None` where it takes the text.
#[must_use]
pub fn ads_toml_refusal(text: &str) -> Option<ConfigRefusal> {
    crate::ads::read_ads_toml(text)
        .err()
        .map(ConfigRefusal::from)
}

/// The runtime's first refusal of `text`, an `opcua_client.toml`; `None` where it takes the text.
#[must_use]
pub fn opcua_client_toml_refusal(text: &str) -> Option<ConfigRefusal> {
    crate::opcua::read_opcua_client_toml(text)
        .err()
        .map(ConfigRefusal::from)
}

/// The runtime's first refusal of `text`, a `simulation.toml`, as the simulation reads the file
/// when it starts; `None` where it takes the text.
#[must_use]
pub fn simulation_toml_refusal(text: &str) -> Option<ConfigRefusal> {
    crate::simulation::read_simulation_toml(text)
        .err()
        .map(ConfigRefusal::from)
}

#[cfg(test)]
#[path = "refusal_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "secret_refusal_tests.rs"]
mod secret_tests;
