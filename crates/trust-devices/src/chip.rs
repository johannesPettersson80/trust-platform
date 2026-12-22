//! The settings that a chip keeps of its own (specification 34 TARGET-02), over the control
//! connection of its runtime. The chip never tells a credential: the settings show that one is
//! there, and a save sends that back, so that the chip keeps it.

use std::time::Duration;

use serde_json::{json, Value};
use trust_runtime::config::validate_device_settings;
use trust_runtime::security::SECRET_MARKER;
use trust_runtime_client::device;
use trust_runtime_client::{ControlClient, ControlError};

use crate::actions::write;
use crate::request::{HostFacts, Token};
use crate::texts::chips as texts;

/// How long each answer of a chip may take: it writes its flash before it answers.
const REPLY_WAIT: Duration = Duration::from_secs(5);
/// Where the credentials are, and what the chip tells in their place.
const CREDENTIALS: [(&str, &str, &str); 2] = [
    ("/network/wifi", "password", "password_set"),
    ("/control", "token", "token_set"),
];

/// The settings of a chip, as the user sees them.
#[derive(Debug, Clone, PartialEq)]
pub struct ChipSettings {
    /// Whether its program is stopped, so that a save need not stop it.
    pub stopped: bool,
    /// The settings without what is empty; a credential is the marker of one.
    pub values: Value,
}

/// Reads the settings of the chip at `endpoint`.
///
/// # Errors
///
/// The chip does not answer, or keeps no settings.
pub fn read(endpoint: &str, host: &HostFacts) -> Result<ChipSettings, String> {
    let stored = device::read(&mut connect(endpoint, host)?).map_err(refusal)?;
    Ok(ChipSettings {
        stopped: stored.stopped,
        values: shown(stored.settings),
    })
}

/// Why a chip would refuse its settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The reader's words, which name the setting by its key.
    Reader(String),
    /// The chip has only the password of its current network: what to do about it.
    PasswordMissing(String),
}

/// The setting that holds the password of the Wi-Fi network.
pub const PASSWORD: &str = "network.wifi.password";

/// Whether the chip takes `values` in the place of `stored`.
///
/// # Errors
///
/// The first setting that is wrong.
pub fn check(values: &Value, stored: &ChipSettings) -> Result<(), Refusal> {
    let network = |values: &Value| values.pointer("/network/wifi/ssid").cloned();
    let kept = values.pointer("/network/wifi/password") == Some(&json!(SECRET_MARKER));
    if kept && network(values) != network(&stored.values) {
        let name = network(values).unwrap_or_default();
        return Err(Refusal::PasswordMissing(texts::password_of_another_network(
            name.as_str().unwrap_or_default(),
        )));
    }
    // A credential that the chip keeps passed this check when it was stored.
    let mut checked = values.clone();
    for (section, key, _) in CREDENTIALS {
        if let Some(section) = checked.pointer_mut(section).and_then(Value::as_object_mut)
            && section.get(key) == Some(&json!(SECRET_MARKER))
        {
            section.remove(key);
        }
    }
    validate_device_settings(&checked).map_err(Refusal::Reader)
}

/// Stores `values` in the chip. A program that runs stops for it, and starts again with the chip,
/// which uses the settings from then on; a chip whose program is stopped uses them once it restarts.
///
/// # Errors
///
/// The chip does not answer or refuses the settings.
pub fn save(endpoint: &str, host: &HostFacts, values: &Value, stopped: bool) -> Result<(), String> {
    let mut client = connect(endpoint, host)?;
    let settings = sent(values.clone());
    if stopped {
        device::store(&mut client, &settings).map_err(refusal)
    } else {
        device::store_and_restart(&mut client, &settings).map_err(refusal)
    }
}

/// Restarts the chip at `endpoint`, whose program is stopped.
pub(crate) fn restart(endpoint: &str, host: &HostFacts) -> Result<(), String> {
    device::restart(&mut connect(endpoint, host)?).map_err(refusal)
}

fn connect(endpoint: &str, host: &HostFacts) -> Result<ControlClient, String> {
    write::connect_with_token(endpoint, host.token(endpoint).map(Token::secret), REPLY_WAIT)
}

fn refusal(error: ControlError) -> String {
    if error.auth_failure().is_some() {
        return texts::WANTS_TOKEN.to_owned();
    }
    let text = write::error_text(error);
    if text == "unsupported request" {
        return texts::KEEPS_NONE.to_owned();
    }
    // A firmware from before 0.48 does not know the two marks.
    if text.contains("unknown field `password_set`") || text.contains("unknown field `token_set`") {
        return texts::CREDENTIALS_AGAIN.to_owned();
    }
    text
}

/// The chip's report as the user sees it: a credential that is there as its marker, and nothing that
/// is empty.
fn shown(mut settings: Value) -> Value {
    for (section, key, mark) in CREDENTIALS {
        if let Some(section) = settings.pointer_mut(section).and_then(Value::as_object_mut)
            && section.remove(mark) == Some(Value::Bool(true))
        {
            section.insert(key.to_owned(), json!(SECRET_MARKER));
        }
    }
    without_empty(settings)
}

/// `values` with the marker in the place of every credential, as the chip reports them from now on.
#[must_use]
pub fn without_credentials(mut values: Value) -> Value {
    for (section, key, _) in CREDENTIALS {
        if let Some(section) = values.pointer_mut(section).and_then(Value::as_object_mut)
            && let Some(credential) = section.get_mut(key)
        {
            if credential.as_str().is_some_and(|text| !text.is_empty()) {
                *credential = json!(SECRET_MARKER);
            }
        }
    }
    without_empty(values)
}

/// `values` as the chip takes them: a marker says that the chip keeps the credential.
fn sent(mut values: Value) -> Value {
    for (section, key, mark) in CREDENTIALS {
        if let Some(section) = values.pointer_mut(section).and_then(Value::as_object_mut)
            && section.get(key) == Some(&json!(SECRET_MARKER))
        {
            section.remove(key);
            section.insert(mark.to_owned(), json!(true));
        }
    }
    without_empty(values)
}

/// `value` without the tables, lists and texts that hold nothing, which say the same as none.
fn without_empty(value: Value) -> Value {
    let holds = |value: &Value| match value {
        Value::Null => false,
        Value::Object(table) => !table.is_empty(),
        Value::Array(list) => !list.is_empty(),
        Value::String(text) => !text.is_empty(),
        _ => true,
    };
    match value {
        Value::Object(table) => table
            .into_iter()
            .map(|(key, value)| (key, without_empty(value)))
            .filter(|(_, value)| holds(value))
            .collect(),
        other => other,
    }
}

#[cfg(test)]
#[path = "chip/tests.rs"]
mod tests;
