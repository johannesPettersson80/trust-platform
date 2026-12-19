//! The `TwinCAT` cards of the Discover pane (specification 25 §2; old `DiscoverPane.tsx` lines 326-373 and
//! 400-408): the responding ports of an ADS find, the find that no port answered (left out), the text of an
//! identity that no port answered, the ports' buttons, and the card's action, `Choose tags` or
//! `Manage tags` once the canvas holds the device (the project mark of `discover_compare` says so).

use serde_json::{json, Value};

use crate::actions::plans::ads_responding_ports;
use crate::texts::discover as texts;
use crate::view::types::{Action, Emphasis, Op, Pane, UiOp};

/// The ports that an unconfigured search asks, which the old pane's default list gave
/// (`adsDiscoveryPorts.ts`, `DEFAULT_ADS_DISCOVERY_PORTS`).
pub(crate) const DEFAULT_PORTS: [u16; 6] = [301, 501, 851, 852, 853, 854];

/// The responding ports of an ADS find's parameters (`respondingAdsPorts`).
#[must_use]
pub(crate) fn responding_ports(params: &Value) -> Vec<u16> {
    params
        .as_object()
        .map_or_else(Vec::new, ads_responding_ports)
}

/// Whether a find is left out of the cards: an ADS find that no port answered (`DiscoverPane.tsx` lines
/// 131-134).
#[must_use]
pub(crate) fn unanswered(protocol: &str, params: &Value) -> bool {
    protocol == "ads" && responding_ports(params).is_empty()
}

/// The configured ports, sorted and without repeats, or the default ports when none is configured
/// (`adsDiscoveryPorts`).
#[must_use]
pub(crate) fn configured_ports(configured: &[u16]) -> Vec<u16> {
    let mut ports = configured.to_vec();
    ports.sort_unstable();
    ports.dedup();
    if ports.is_empty() {
        DEFAULT_PORTS.to_vec()
    } else {
        ports
    }
}

/// The source row's text when `TwinCAT` identity was found and no port answered (`discoveryController.ts`
/// lines 237-241). `identity_found` says that an ADS find came back; `answered` that one has a responding
/// port.
#[must_use]
pub(crate) fn unverified_text(
    identity_found: bool,
    answered: bool,
    configured: &[u16],
) -> Option<String> {
    (identity_found && !answered).then(|| texts::ads_unverified(&configured_ports(configured)))
}

/// The button of each responding port, which browses that port's tags of the found device (`DiscoverPane.tsx`
/// lines 358-373 showed the ports as chips; here they are buttons).
#[must_use]
pub(crate) fn port_actions(
    device_id: &str,
    params: &Value,
    ports: &[u16],
    owner: Option<&str>,
) -> Vec<Action> {
    ports
        .iter()
        .map(|port| Action {
            id: format!("ads_port_{port}"),
            label: port.to_string(),
            enabled: true,
            reason: None,
            emphasis: Emphasis::Secondary,
            confirm: None,
            op: browse_op(device_id, params, Some(*port), owner),
        })
        .collect()
}

/// A new device and a configured one both open the picker. Only a tag import
/// can create a connection, and the find retains the runtime that made it (§2).
#[must_use]
pub(crate) fn primary_action(
    device_id: &str,
    params: &Value,
    on_canvas: bool,
    owner: Option<&str>,
) -> Action {
    let (id, label) = if on_canvas {
        ("manage_tags", texts::MANAGE_TAGS)
    } else {
        ("choose_tags", texts::CHOOSE_TAGS)
    };
    let owner_missing = !on_canvas && owner.is_none();
    Action {
        id: id.to_owned(),
        label: label.to_owned(),
        enabled: !owner_missing,
        reason: owner_missing.then(|| texts::ADD_NEEDS_RUNTIME.to_owned()),
        emphasis: if owner_missing {
            Emphasis::Quiet
        } else {
            Emphasis::Primary
        },
        confirm: None,
        op: browse_op(device_id, params, None, owner),
    }
}

/// The browse of a found ADS device's tags, which runs against the device's own target (`BrowseSource`,
/// specification 25 §5.4); `port` names the one port to browse.
fn browse_op(device_id: &str, params: &Value, port: Option<u16>, owner: Option<&str>) -> Op {
    let mut request = json!({
        "source": { "found": device_id, "protocol": "ads", "target": params },
        "kind": "symbols",
        "trust_server_certificate": false,
    });
    if let Some(owner) = owner {
        request["source"]["runtime"] = json!(owner);
    }
    if let (Some(port), Some(object)) = (port, request.as_object_mut()) {
        object.insert("port".to_owned(), json!(port));
    }
    Op::Ui {
        ui: UiOp::Open {
            pane: Pane::Browse { request },
        },
    }
}
