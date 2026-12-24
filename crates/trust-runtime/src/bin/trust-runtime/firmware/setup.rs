//! What follows the firmware (specification 34 TARGET-04): the chip starts, gets the name and the
//! Wi-Fi network that the user chose, and the command says how it is reached.

use std::thread;
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail};
use serde_json::{json, Value};
use trust_runtime::config::validate_device_settings;
use trust_runtime::control::endpoint::generate_control_token;
use trust_runtime_client::device::{self, Network};
use trust_runtime_client::{ControlClient, ControlEndpoint, ControlError};

use super::Report;

/// How long a chip may take from its reset to its first answer.
const START_WAIT: Duration = Duration::from_secs(30);
/// How long a chip answers after it said that it restarts.
const RESTART_PAUSE: Duration = Duration::from_secs(1);
/// How long a chip may take to join its network and to get an address.
const JOIN_WAIT: Duration = Duration::from_secs(45);
/// How long a chip may go on trying after a first attempt failed: a second one often succeeds.
const RETRY_WAIT: Duration = Duration::from_secs(20);
/// How long the chip's new address may take to answer this computer.
const REACH_WAIT: Duration = Duration::from_secs(6);

/// What the user wants the chip to have beside its firmware.
#[derive(Default)]
pub(super) struct Wishes {
    /// What it is called in its network.
    name: Option<String>,
    /// The Wi-Fi network that it joins, and the password.
    wifi: Option<(String, String)>,
}

/// How the chip is reached now.
pub(super) struct Reached {
    /// The name of its runtime; empty when the chip told nothing.
    pub(super) runtime: String,
    /// Its control endpoint.
    pub(super) endpoint: String,
    /// The control token that it got.
    pub(super) token: Option<String>,
    /// Its truST version.
    pub(super) version: Option<String>,
    /// What did not go as the user wanted, although truST is on the chip.
    pub(super) note: Option<String>,
}

impl Wishes {
    /// The wishes of the command line, with the password that `password` asks for. Everything is
    /// checked before the chip is written.
    ///
    /// # Errors
    ///
    /// A name or a network that the chip would refuse, or a question that nobody answered.
    pub(super) fn ask(
        name: Option<String>,
        wifi: Option<String>,
        password: impl FnOnce(&str) -> Option<String>,
    ) -> anyhow::Result<Self> {
        let wifi = match wifi {
            None => None,
            Some(ssid) => {
                let password = password(&ssid).ok_or_else(|| {
                    anyhow!("the password of the Wi-Fi network {ssid} was not given")
                })?;
                Some((ssid, password))
            }
        };
        let wishes = Self { name, wifi };
        validate_device_settings(&wishes.on(json!({}))).map_err(anyhow::Error::msg)?;
        Ok(wishes)
    }

    fn is_empty(&self) -> bool {
        self.name.is_none() && self.wifi.is_none()
    }

    /// The settings `stored` with the wishes in them. What belongs to another Wi-Fi network, such
    /// as its fixed address, goes with that network.
    fn on(&self, mut stored: Value) -> Value {
        if let Some(name) = &self.name {
            stored["device"]["name"] = json!(name);
        }
        if let Some((ssid, password)) = &self.wifi {
            let wifi = &mut stored["network"]["wifi"];
            if wifi["ssid"] != json!(ssid) {
                *wifi = json!({ "ssid": ssid });
            }
            if let Some(wifi) = wifi.as_object_mut() {
                wifi.remove("password_set");
                wifi.insert("password".into(), json!(password));
            }
        }
        stored
    }

    /// What the chip does with them, for the person who waits.
    fn step(&self) -> &'static str {
        match (&self.name, &self.wifi) {
            (Some(_), Some(_)) => "Storing its name and its Wi-Fi network",
            (None, Some(_)) => "Storing its Wi-Fi network",
            _ => "Storing its name",
        }
    }
}

/// Waits until the chip at `usb` answers, and gives it `wishes`.
///
/// # Errors
///
/// The chip does not answer, or refuses the settings.
pub(super) fn start(usb: &str, wishes: &Wishes, report: &Report) -> anyhow::Result<Reached> {
    let endpoint =
        ControlEndpoint::parse(usb).ok_or_else(|| anyhow!("{usb} is not a serial port"))?;
    report.step("start", "Waiting for the chip to start");
    let (mut client, mut status) = match device::connect_when_started(&endpoint, None, START_WAIT) {
        Ok(answered) => answered,
        // It has a token from an earlier truST, which only its owner knows.
        Err(error) if error.auth_failure().is_some() => {
            return Ok(Reached {
                runtime: String::new(),
                endpoint: usb.to_owned(),
                token: None,
                version: None,
                note: Some(kept_token(wishes)),
            });
        }
        Err(error) => bail!(silent(&error)),
    };
    let mut token = None;
    if !wishes.is_empty() {
        report.step("settings", wishes.step());
        let mut settings = wishes.on(device::read(&mut client)?.settings);
        let has_token = settings.pointer("/control/token_set") == Some(&Value::Bool(true));
        // A chip serves nobody over its network without a token.
        if wishes.wifi.is_some() && !has_token {
            let new = generate_control_token()?;
            settings["control"]["token"] = json!(new);
            token = Some(new);
        }
        device::store_and_restart(&mut client, &settings).map_err(|error| {
            anyhow!("truST is on the chip, but it refused its settings: {error}")
        })?;
        drop(client);
        thread::sleep(RESTART_PAUSE);
        (client, status) = device::connect_when_started(&endpoint, token.as_deref(), START_WAIT)
            .map_err(|error| anyhow!(silent(&error)))?;
    }
    let text = |key: &str| status[key].as_str().map(str::to_owned);
    let mut reached = Reached {
        runtime: text("resource").unwrap_or_default(),
        endpoint: usb.to_owned(),
        version: text("version"),
        note: None,
        token,
    };
    if let Some((ssid, _)) = &wishes.wifi {
        report.step("network", &format!("Joining the Wi-Fi network {ssid}"));
        match joined(&mut client)? {
            Ok(address) => {
                // The chip serves one client at a time.
                drop(client);
                let network = ControlEndpoint::Tcp(address.clone());
                let token = reached.token.as_deref();
                if device::connect_when_started(&network, token, REACH_WAIT).is_ok() {
                    reached.endpoint = network.to_string();
                } else {
                    reached.note = Some(format!(
                        "It joined {ssid} at {address}, where this computer does not reach it, so \
                         it is connected over the USB cable."
                    ));
                }
            }
            Err(reason) => {
                reached.note = Some(format!(
                    "It did not join the Wi-Fi network {ssid}, so it is connected over the USB \
                     cable. Check the network's name and password in the chip's settings. ({reason})"
                ));
            }
        }
    }
    Ok(reached)
}

/// The address and the port of the chip's control connection once it has joined its network, else
/// why it did not.
fn joined(client: &mut ControlClient) -> Result<Result<String, String>, ControlError> {
    let start = Instant::now();
    let mut reason = None;
    loop {
        match device::network(client)? {
            None => return Ok(Err("the chip uses no network".to_owned())),
            Some(Network {
                address: Some(address),
                control_port: Some(port),
                ..
            }) => return Ok(Ok(format!("{address}:{port}"))),
            Some(network) => reason = network.error.or(reason),
        }
        let patience = if reason.is_some() {
            RETRY_WAIT
        } else {
            JOIN_WAIT
        };
        if start.elapsed() >= patience {
            return Ok(Err(
                reason.unwrap_or_else(|| "the network gave it no address".to_owned())
            ));
        }
        thread::sleep(Duration::from_millis(500));
    }
}

fn silent(error: &ControlError) -> String {
    format!(
        "truST is on the chip, but the chip does not answer yet. Unplug it, plug it in again and \
         connect it. ({error})"
    )
}

fn kept_token(wishes: &Wishes) -> String {
    let changed = if wishes.is_empty() {
        ""
    } else {
        " Its name and its network stay as they were."
    };
    format!("It asks for the control token that it had before.{changed}")
}

#[cfg(test)]
#[path = "setup_tests.rs"]
mod tests;
