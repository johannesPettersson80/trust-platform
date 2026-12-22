//! Why the runtime refuses the text of one of its configuration files, in its own words and with
//! where in the text, as the language server shows it while the file is typed (specification 14
//! §6.6.12; specification 25 §12.3). The check is the one that the runtime makes of the file's
//! text when it loads the file, and its message for the file on disk is unchanged.

use std::ops::Range;

use crate::error::RuntimeError;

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
    Toml(toml::de::Error),
    /// The runtime's check of the settings' values.
    Settings(RuntimeError),
}

impl From<Refused> for ConfigRefusal {
    fn from(refused: Refused) -> Self {
        match refused {
            Refused::Toml(error) => Self {
                message: error.message().to_owned(),
                span: error.span(),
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

/// The runtime's first refusal of `text`, an `s7.toml`; `None` where it takes the text.
#[must_use]
pub fn s7_toml_refusal(text: &str) -> Option<ConfigRefusal> {
    crate::s7::read_s7_toml(text).err().map(ConfigRefusal::from)
}

/// The runtime's first refusal of `text`, an `enip.toml`; `None` where it takes the text.
#[must_use]
pub fn enip_toml_refusal(text: &str) -> Option<ConfigRefusal> {
    crate::enip::read_enip_toml(text)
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
