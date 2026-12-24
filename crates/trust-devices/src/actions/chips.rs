//! The actions on a chip: truST installed on it over USB (specification 34 TARGET-04), and its
//! restart with the settings that it keeps (TARGET-02).

use serde_json::{json, Value};
use trust_runtime::config::validate_device_settings;

use super::{payload_text, typed};
use crate::chip;
use crate::request::{ActRequest, ChipInstall, HostFacts};
use crate::session::Session;
use crate::texts::chips as texts;
use crate::texts::settings::NOT_SHOWN;
use crate::view::types::{ActReply, HostEffect, Refresh, Tone};

/// `chip.install`: installs truST on the chip that the payload names, with the typed name and
/// network. Everything is checked before the chip is written.
#[must_use]
pub(crate) fn install(request: &ActRequest) -> ActReply {
    let pane = super::pane(request);
    let said = |key: &str| typed(request, key).or_else(|| payload_text(&request.op.payload, key));
    let Some(chip) = said("chip") else {
        return super::error(&pane, NOT_SHOWN);
    };
    // The network's name and password are taken as they are typed: a space can be part of them.
    let exactly = |key: &str| {
        let text = request.values.get(key).and_then(Value::as_str);
        text.filter(|text| !text.is_empty()).map(str::to_owned)
    };
    let chip = ChipInstall {
        chip,
        port: said("port"),
        name: typed(request, "name"),
        wifi: exactly("wifi"),
        folder: typed(request, "folder"),
        reset: request.values.get("reset") == Some(&Value::Bool(true)),
    };
    if chip.port.is_none() && request.values.contains_key("port") {
        return super::field_error(&pane, "port", texts::PORT_MISSING);
    }
    if let Some(updates) = request.op.payload.get("updates")
        && let Err(reason) = is_on_the_cable(updates, chip.port.as_deref(), &request.host)
    {
        return super::error(&pane, &reason);
    }
    let password = exactly("password");
    if let Some((field, reason)) = wrong(&chip, password.as_deref()) {
        return super::field_error(&pane, field, reason);
    }
    let computer = match &chip.port {
        Some(port) => format!("{}@{port}", chip.chip),
        None => chip.chip.clone(),
    };
    let effects = vec![HostEffect::InstallChip { computer, chip }];
    super::reply(true, None, effects, true, Refresh::Now)
}

/// Whether the chip at `port` is the one that `updates` names: the canvas reaches that one over its
/// network, and any chip can be on the cable.
fn is_on_the_cable(updates: &Value, port: Option<&str>, host: &HostFacts) -> Result<(), String> {
    let said = |key: &str| updates[key].as_str().unwrap_or_default();
    let name = said("name");
    let port = port.ok_or_else(|| texts::connect_first(name))?;
    match chip::is_the_one(
        &format!("serial://{port}"),
        said("id"),
        said("endpoint"),
        host,
    ) {
        Ok(true) => Ok(()),
        Ok(false) => Err(texts::another_chip(name)),
        Err(_) => Err(texts::says_nothing(name)),
    }
}

/// The field that the chip would refuse, and why.
fn wrong(chip: &ChipInstall, password: Option<&str>) -> Option<(&'static str, &'static str)> {
    let takes = |settings: Value| validate_device_settings(&settings).is_ok();
    let network = |ssid: &str, password: &str| json!({ "network": { "wifi": { "ssid": ssid, "password": password } } });
    if let Some(name) = &chip.name
        && !takes(json!({ "device": { "name": name } }))
    {
        return Some(("name", texts::NAME_WRONG));
    }
    let Some(wifi) = &chip.wifi else {
        return password.map(|_| ("wifi", texts::WIFI_MISSING));
    };
    if !takes(network(wifi, "")) {
        return Some(("wifi", texts::WIFI_WRONG));
    }
    (!takes(network(wifi, password.unwrap_or_default())))
        .then_some(("password", texts::WIFI_PASSWORD_WRONG))
}

/// `chip.restart`: the chip restarts, uses the settings that it has stored, and starts its program.
#[must_use]
pub(crate) fn restart(session: &Session, request: &ActRequest) -> ActReply {
    let pane = super::pane(request);
    let known = payload_text(&request.op.payload, "computer").and_then(|id| session.chip(&id));
    let Some(known) = known else {
        return super::error(&pane, NOT_SHOWN);
    };
    match chip::restart(&known.endpoint, &request.host) {
        Ok(()) => {
            let notice = super::notice(Tone::Ok, &pane, texts::restarts(&known.model));
            super::reply(true, Some(notice), Vec::new(), false, Refresh::Soon)
        }
        Err(reason) => super::error(&pane, &reason),
    }
}
