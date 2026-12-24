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
    /// Which chip it is.
    pub runtime_id: String,
    /// Whether its program is stopped, so that a save need not stop it.
    pub stopped: bool,
    /// The number of the settings, which tells a new password from the earlier one.
    pub sequence: Option<u64>,
    /// The settings without what is empty; a credential is the marker of one.
    pub values: Value,
}

/// Reads the settings of the chip at `endpoint`.
///
/// # Errors
///
/// The chip does not answer, or keeps no settings.
pub fn read(endpoint: &str, host: &HostFacts) -> Result<ChipSettings, String> {
    read_with(&mut connect(endpoint, host)?)
}

fn read_with(client: &mut ControlClient) -> Result<ChipSettings, String> {
    let stored = device::read(client).map_err(refusal)?;
    Ok(ChipSettings {
        runtime_id: stored.runtime_id,
        stopped: stored.stopped,
        sequence: stored.sequence,
        values: shown(stored.settings),
    })
}

/// Why a chip would refuse its settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The reader's words, which name the setting by its key.
    Reader(String),
    /// A credential that cannot be stored this way: its setting's key, and what to do about it.
    Credential(&'static str, String),
}

/// The setting that holds the password of the Wi-Fi network.
const PASSWORD: &str = "network.wifi.password";
/// The setting that holds the token of the control connection.
const CONTROL_TOKEN: &str = "control.token";

/// Whether the chip at `endpoint` takes `values` in the place of `stored`. A chip has no encrypted
/// connection, so a new credential goes to it over the cable only (specification 25 §5.9).
///
/// # Errors
///
/// The first setting that is wrong.
pub fn check(endpoint: &str, values: &Value, stored: &ChipSettings) -> Result<(), Refusal> {
    let network = |values: &Value| values.pointer("/network/wifi/ssid").cloned();
    let kept = values.pointer("/network/wifi/password") == Some(&json!(SECRET_MARKER));
    if kept && network(values) != network(&stored.values) {
        let name = network(values).unwrap_or_default();
        return Err(Refusal::Credential(
            PASSWORD,
            texts::password_of_another_network(name.as_str().unwrap_or_default()),
        ));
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
    validate_device_settings(&checked).map_err(Refusal::Reader)?;
    let typed = |(section, key, _): (&str, &str, &str)| {
        let credential = checked
            .pointer(section)
            .and_then(|section| section[key].as_str());
        credential.is_some_and(|text| !text.is_empty())
    };
    if write::travels_open(endpoint) {
        for (credential, setting) in CREDENTIALS.into_iter().zip([PASSWORD, CONTROL_TOKEN]) {
            if typed(credential) {
                return Err(Refusal::Credential(
                    setting,
                    texts::NEEDS_THE_CABLE.to_owned(),
                ));
            }
        }
    }
    Ok(())
}

/// Stores `values` in the chip whose settings were `stored`, and gives the settings that it has then. A
/// program that runs stops for it, and starts again with the chip, which uses the settings from then
/// on; a chip whose program is stopped uses them once it restarts.
///
/// # Errors
///
/// The chip does not answer or refuses the settings, another chip answers by now, or its settings or its
/// program's state changed. Then nothing is stored and nothing stops.
pub fn save(
    endpoint: &str,
    host: &HostFacts,
    values: &Value,
    stored: &ChipSettings,
) -> Result<ChipSettings, String> {
    let mut client = connect(endpoint, host)?;
    if read_with(&mut client)? != *stored {
        return Err(texts::CHANGED_MEANWHILE.to_owned());
    }
    let settings = sent(values.clone());
    let sequence = if stored.stopped {
        device::store(&mut client, &settings)
    } else {
        device::store_and_restart(&mut client, &settings)
    };
    Ok(ChipSettings {
        sequence: sequence.map_err(refusal)?,
        values: without_credentials(values.clone()),
        ..stored.clone()
    })
}

/// Whether the chip on the cable at the serial `port` is the one with the identity `runtime_id`, whose
/// runtime is known at `endpoint`: a chip has one token for all its connections.
///
/// # Errors
///
/// The chip on the cable does not say which one it is.
pub(crate) fn is_the_one(
    port: &str,
    runtime_id: &str,
    endpoint: &str,
    host: &HostFacts,
) -> Result<bool, String> {
    let token = host.token(endpoint).map(Token::secret);
    let mut client = write::connect_with_token(port, token, REPLY_WAIT)?;
    let status = client.request("status", None).map_err(write::error_text)?;
    Ok(status["runtime_id"] == runtime_id)
}

/// Restarts the chip at `endpoint`, whose program is stopped.
pub(crate) fn restart(endpoint: &str, host: &HostFacts) -> Result<(), String> {
    device::restart(&mut connect(endpoint, host)?).map_err(refusal)
}

fn connect(endpoint: &str, host: &HostFacts) -> Result<ControlClient, String> {
    write::connect_with_token(
        endpoint,
        host.token(endpoint).map(Token::secret),
        REPLY_WAIT,
    )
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
fn without_credentials(mut values: Value) -> Value {
    for (section, key, _) in CREDENTIALS {
        if let Some(section) = values.pointer_mut(section).and_then(Value::as_object_mut)
            && let Some(credential) = section.get_mut(key)
            && credential.as_str().is_some_and(|text| !text.is_empty())
        {
            *credential = json!(SECRET_MARKER);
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
