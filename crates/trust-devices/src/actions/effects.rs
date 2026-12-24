//! The host effects of the runtime actions (specification 25 §5.11): the VS Code calls that the
//! extension runs, in order, after `act` answers. Each function returns only effects; the rules
//! that choose them are in [`crate::actions::runtimes`].

use serde_json::json;

use crate::request::HostFacts;
use crate::view::types::{HostEffect, ItemId, SettingTarget};

/// The setting that holds the runtimes added with `Connect existing runtime`.
pub(crate) const FLEET_ENDPOINTS: &str = "trust.runtime.fleetEndpoints";
/// The setting that holds the run target's control endpoint.
const CONTROL_ENDPOINT: &str = "trust.runtime.controlEndpoint";

/// The name a managed runtime is shown with in an attach: `<name> (this computer)`,
/// which tells it apart from the Simulator and from remotes. The sidebar and the canvas name a managed runtime with it too.
#[must_use]
pub fn managed_label(name: &str) -> String {
    format!("{name} (this computer)")
}

/// Stores the token that was typed into `field` for `endpoint` in VS Code's secret store.
#[must_use]
pub(crate) fn store_secret(endpoint: &str, field: &str) -> HostEffect {
    HostEffect::StoreSecret {
        endpoint: endpoint.to_owned(),
        field: field.to_owned(),
    }
}

/// Stores the friendly name `label` of `endpoint`.
#[must_use]
pub(crate) fn store_label(endpoint: &str, label: &str) -> HostEffect {
    HostEffect::StoreLabel {
        endpoint: endpoint.to_owned(),
        label: label.to_owned(),
    }
}

/// Writes the whole `trust.runtime.fleetEndpoints` list, which the extension keeps in the
/// workspace (specification 25:333-334).
#[must_use]
pub(crate) fn write_fleet_endpoints(endpoints: &[String]) -> HostEffect {
    HostEffect::WriteSetting {
        key: FLEET_ENDPOINTS.to_owned(),
        value: json!(endpoints),
        target: SettingTarget::Workspace,
    }
}

/// Keeps the run target the same runtime when its control endpoint `old` gets the port `port`.
#[must_use]
pub(crate) fn follow_endpoint(host: &HostFacts, old: &str, port: u16) -> Option<HostEffect> {
    if host.settings.control_endpoint.trim() != old.trim() {
        return None;
    }
    let (address, _) = old.trim().rsplit_once(':')?;
    Some(HostEffect::WriteSetting {
        key: CONTROL_ENDPOINT.to_owned(),
        value: json!(format!("{address}:{port}")),
        target: SettingTarget::Workspace,
    })
}

/// Selects the item, which the webview draws as selected and focused (specification 25:89-90).
#[must_use]
pub(crate) fn select(item: ItemId) -> HostEffect {
    HostEffect::Select { item }
}
