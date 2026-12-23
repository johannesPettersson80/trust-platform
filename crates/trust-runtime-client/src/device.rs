//! What a chip keeps of its own: its settings, `device.toml`, and how it is connected to its network
//! (specification 34 TARGET-02; specification 11, the device settings contract). The settings are
//! stored while the program is stopped, and the chip uses them from its next start.

use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::{ControlClient, ControlEndpoint, ControlError};

/// How long a program may take to stop, with its retained values saved.
const STOP_WAIT: Duration = Duration::from_secs(10);
/// How long each answer of a chip that starts may take.
const START_REPLY_WAIT: Duration = Duration::from_secs(3);
/// The pause between two questions of a wait.
const PAUSE: Duration = Duration::from_millis(250);
/// The state of a runtime whose program is stopped.
const STOPPED: &str = "stopped";

/// A chip's own settings, as the chip reports them.
#[derive(Debug, Clone, PartialEq)]
pub struct Stored {
    /// Which chip it is (`runtime_id`).
    pub runtime_id: String,
    /// Whether its program is stopped, which storing settings needs.
    pub stopped: bool,
    /// The number of the stored settings, which every change of them raises; `None` while none are
    /// stored.
    pub sequence: Option<u64>,
    /// The settings, with `password_set` and `token_set` in the place of the credentials; an empty
    /// object while none are stored.
    pub settings: Value,
}

/// Reads the settings of the chip behind `client`.
///
/// # Errors
///
/// The chip refuses the request, as a runtime that keeps no settings of its own does, or the
/// connection fails.
pub fn read(client: &mut ControlClient) -> Result<Stored, ControlError> {
    let status = client.request("status", None)?;
    let reply = client.request("device.get", None)?;
    let settings = reply
        .get("settings")
        .filter(|settings| settings.is_object());
    Ok(Stored {
        runtime_id: text(&status, "runtime_id"),
        stopped: text(&status, "state") == STOPPED,
        sequence: sequence(&reply),
        settings: settings.cloned().unwrap_or_else(|| json!({})),
    })
}

/// Stores `settings` in a chip whose program is stopped, and gives their number. The chip uses them
/// from its next start.
///
/// # Errors
///
/// The chip refuses the settings, or its program runs.
pub fn store(client: &mut ControlClient, settings: &Value) -> Result<Option<u64>, ControlError> {
    client
        .request("device.set", Some(json!({ "settings": settings })))
        .map(|reply| sequence(&reply))
}

/// Starts the chip again, whose program is stopped. It starts its program with it.
///
/// # Errors
///
/// The chip refuses, as it does while its program runs.
pub fn restart(client: &mut ControlClient) -> Result<(), ControlError> {
    client.request("device.reset", None).map(|_| ())
}

/// Stores `settings`, gives their number, and restarts the chip, which uses them from then on. A
/// program that runs stops for it and starts again with the chip, also when the chip refuses the
/// settings: then it goes on with the ones that it had.
///
/// # Errors
///
/// The program does not stop, or the chip refuses the settings or the restart.
pub fn store_and_restart(
    client: &mut ControlClient,
    settings: &Value,
) -> Result<Option<u64>, ControlError> {
    let running = !is_stopped(client)?;
    if running {
        client.request("shutdown", None)?;
        let end = Instant::now() + STOP_WAIT;
        while !is_stopped(client)? {
            if Instant::now() >= end {
                return Err(ControlError::transport(
                    "the program did not stop within 10 seconds",
                ));
            }
            thread::sleep(PAUSE);
        }
    }
    let stored = store(client, settings);
    if stored.is_ok() || running {
        restart(client)?;
    }
    stored
}

/// Connects to a chip that starts at this moment, and gives its `status` with it.
///
/// # Errors
///
/// The chip does not answer within `wait`, or refuses the credential `auth`.
pub fn connect_when_started(
    endpoint: &ControlEndpoint,
    auth: Option<&str>,
    wait: Duration,
) -> Result<(ControlClient, Value), ControlError> {
    let end = Instant::now() + wait;
    loop {
        let answered =
            ControlClient::connect(endpoint, auth, START_REPLY_WAIT).and_then(|mut client| {
                let status = client.request("status", None)?;
                Ok((client, status))
            });
        match answered {
            Err(error) if error.auth_failure().is_none() && Instant::now() < end => {
                thread::sleep(PAUSE);
            }
            settled => return settled,
        }
    }
}

/// How a chip is connected to its network, as its `capabilities` say.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Network {
    /// Its IPv4 address, while it has one.
    pub address: Option<String>,
    /// The TCP port of its control connection; none while it serves none over its network, as
    /// without a control token.
    pub control_port: Option<u16>,
    /// Why its last attempt to join failed.
    pub error: Option<String>,
}

/// The network of the chip behind `client`; `None` for a chip that uses none.
///
/// # Errors
///
/// The chip refuses the request, or the connection fails.
pub fn network(client: &mut ControlClient) -> Result<Option<Network>, ControlError> {
    let capabilities = client.request("capabilities", None)?;
    let Some(network) = capabilities
        .get("network")
        .filter(|network| network.is_object())
    else {
        return Ok(None);
    };
    let text = |key: &str| network.get(key).and_then(Value::as_str).map(str::to_owned);
    Ok(Some(Network {
        address: text("address").map(|address| match address.split_once('/') {
            Some((address, _)) => address.to_owned(),
            None => address,
        }),
        control_port: network
            .get("control_port")
            .and_then(Value::as_u64)
            .and_then(|port| u16::try_from(port).ok()),
        error: text("error"),
    }))
}

fn is_stopped(client: &mut ControlClient) -> Result<bool, ControlError> {
    let status = client.request("status", None)?;
    Ok(text(&status, "state") == STOPPED)
}

fn text(reply: &Value, key: &str) -> String {
    let text = reply.get(key).and_then(Value::as_str);
    text.unwrap_or_default().to_owned()
}

fn sequence(reply: &Value) -> Option<u64> {
    reply.get("sequence").and_then(Value::as_u64)
}
