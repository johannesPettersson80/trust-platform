use super::*;

use crate::bundle_builder::io_variables::DevicePlaces;
use crate::value::format_user_value;

/// How many of its values a driver reports; Live Values has every one.
const MOST_VALUES: usize = 64;

pub(super) fn configured_io_drivers(state: &ControlState) -> Vec<IoDriverConfig> {
    let Some(root) = state.project_root.as_ref() else {
        return Vec::new();
    };
    IoConfig::load(root.join("io.toml"))
        .map(|config| config.drivers)
        .unwrap_or_default()
}

/// The running driver of each driver of `drivers`, the saved ones, in their order: the first of its
/// protocol that no earlier one has taken and that runs with the saved settings. A driver that runs
/// with other settings, as after a change of the file, says nothing about the saved one, and a
/// disabled driver runs nowhere.
pub(super) fn running_drivers<'a>(
    io_health: &'a [IoDriverStatus],
    drivers: &[IoDriverConfig],
) -> Vec<Option<&'a IoDriverStatus>> {
    let mut free: Vec<&IoDriverStatus> = io_health.iter().collect();
    drivers
        .iter()
        .map(|driver| {
            if !driver.enabled {
                return None;
            }
            let saved = driver.settings_number();
            let at = free.iter().position(|running| {
                same_driver_name(running.name.as_str(), driver.name.as_str())
                    && running.settings.is_none_or(|settings| settings == saved)
            })?;
            Some(free.remove(at))
        })
        .collect()
}

/// Which of `drivers`, the saved ones, are turned off in the file while the program still runs them: one of
/// their protocol runs with exactly their settings, and it belongs to no saved driver that is on.
pub(super) fn waiting_for_their_end(
    io_health: &[IoDriverStatus],
    drivers: &[IoDriverConfig],
) -> Vec<bool> {
    let taken = running_drivers(io_health, drivers);
    let is_free = |running: &&IoDriverStatus| {
        let mut taken = taken.iter().flatten();
        !taken.any(|taken| std::ptr::eq(*taken, *running))
    };
    let mut free: Vec<&IoDriverStatus> = io_health.iter().filter(is_free).collect();
    drivers
        .iter()
        .map(|driver| {
            let saved = Some(driver.settings_number());
            let at = free.iter().position(|running| {
                !driver.enabled
                    && running.settings == saved
                    && same_driver_name(running.name.as_str(), driver.name.as_str())
            });
            at.map(|at| free.remove(at)).is_some()
        })
        .collect()
}

/// Whether the program runs a driver that the file does not hold any more: it was removed, turned
/// off or changed since the program started.
pub(super) fn runs_an_unsaved_driver(
    io_health: &[IoDriverStatus],
    drivers: &[IoDriverConfig],
) -> bool {
    let running = io_health
        .iter()
        .filter(|driver| driver.settings.is_some())
        .count();
    let saved = running_drivers(io_health, drivers)
        .into_iter()
        .flatten()
        .filter(|driver| driver.settings.is_some())
        .count();
    running > saved
}

pub(super) fn same_driver_name(left: &str, right: &str) -> bool {
    protocol_from_driver_name(left) == protocol_from_driver_name(right)
}

/// The program's inputs and outputs that a driver exchanges at its `places`, taken at `seen_ms`.
pub(super) fn io_snapshot_live(
    snapshot: Option<&IoSnapshot>,
    seen_ms: u64,
    places: &DevicePlaces,
) -> Option<serde_json::Value> {
    let snapshot = snapshot?;
    if seen_ms == 0 {
        return None;
    }
    let own = |entries: &[IoSnapshotEntry]| -> Vec<IoSnapshotEntry> {
        let held = entries.iter().filter(|entry| places.hold(&entry.address));
        held.cloned().collect()
    };
    let (inputs, outputs) = (own(&snapshot.inputs), own(&snapshot.outputs));
    Some(json!({
        "value": {
            "inputs": inputs.len(),
            "outputs": outputs.len(),
            "sample": io_snapshot_sample(&inputs, &outputs),
        },
        "last_seen_ms": seen_ms,
    }))
}

pub(super) fn io_snapshot_sample(
    inputs: &[IoSnapshotEntry],
    outputs: &[IoSnapshotEntry],
) -> Vec<serde_json::Value> {
    inputs
        .iter()
        .map(|entry| ("input", entry))
        .chain(outputs.iter().map(|entry| ("output", entry)))
        .take(MOST_VALUES)
        .map(|(direction, entry)| {
            json!({
                "direction": direction,
                "name": entry.name.as_ref().map(|name| name.as_str()),
                "address": entry.address.to_string(),
                "value": format_io_value(entry),
            })
        })
        .collect()
}

pub(super) fn format_io_value(entry: &IoSnapshotEntry) -> serde_json::Value {
    match &entry.value {
        crate::io::IoSnapshotValue::Value(value) => json!(format_user_value(value)),
        crate::io::IoSnapshotValue::Error(error) => json!({ "error": error }),
        crate::io::IoSnapshotValue::Unresolved => json!("unresolved"),
    }
}

pub(super) fn driver_endpoint_address(params: &toml::Value) -> Option<String> {
    ["address", "broker"]
        .into_iter()
        .filter_map(|key| params.get(key).and_then(toml::Value::as_str))
        .map(str::trim)
        .find(|value| !value.is_empty())
        .map(without_login)
}

/// `address` without the login that an address can carry (`mqtt://user:password@broker`). The driver
/// refuses such an address, and nobody else gets to see the password.
fn without_login(address: &str) -> String {
    let (scheme, rest) = address
        .find("://")
        .map_or(("", address), |end| address.split_at(end + "://".len()));
    match rest.rsplit_once('@') {
        Some((_, place)) => format!("{scheme}{place}"),
        None => address.to_owned(),
    }
}

/// How many of `drivers` before the one at `index` are of its protocol.
pub(super) fn earlier_of_its_kind(drivers: &[IoDriverConfig], index: usize) -> usize {
    let protocol = |driver: &IoDriverConfig| protocol_from_driver_name(driver.name.as_str());
    let own = drivers.get(index).map(protocol);
    drivers
        .iter()
        .take(index)
        .filter(|driver| Some(protocol(driver)) == own)
        .count()
}

/// The name of a driver, which has none in the file: what it is, with its address, or with a number
/// when `earlier` others of its protocol come before it.
pub(super) fn driver_display_name(protocol: &str, earlier: usize, params: &toml::Value) -> String {
    fn protocol_display_name(protocol: &str) -> &str {
        match protocol {
            "modbus_tcp" => "Modbus TCP",
            "mqtt" => "MQTT broker",
            "ethercat" => "EtherCAT",
            "can" => "CAN bus",
            "gpio" => "GPIO",
            "analog" => "Analog I/O",
            "pwm" => "PWM outputs",
            "counter" => "Counters",
            "simulated" => "Simulated I/O",
            "loopback" => "Loopback I/O",
            _ => protocol,
        }
    }

    let display = protocol_display_name(protocol);
    driver_endpoint_address(params)
        .map(|address| format!("{display} {address}"))
        .unwrap_or_else(|| {
            if earlier == 0 {
                display.to_string()
            } else {
                format!("{display} {}", earlier + 1)
            }
        })
}

pub(super) fn bool_param(params: &toml::Value, key: &str) -> bool {
    params
        .get(key)
        .and_then(toml::Value::as_bool)
        .unwrap_or(false)
}

/// A driver's parameters as the fleet topology reports them: each secret or access-control value
/// as `<redacted>` (specification 11, fleet endpoint parameters). `comm.apply` compares the
/// parameters that a caller showed with this projection of the stored instance.
pub(in crate::control) fn redacted_toml_params(params: &toml::Value) -> serde_json::Value {
    toml_to_json_redacted(params, "")
}

pub(super) fn ethercat_endpoint_children(
    protocol: &str,
    params: &toml::Value,
    configured_child_detail: &str,
) -> Vec<FleetEndpointChild> {
    if protocol != "ethercat" {
        return Vec::new();
    }
    crate::io::configured_ethercat_modules(params)
        .map(|modules| {
            modules
                .into_iter()
                .map(|module| FleetEndpointChild {
                    id: format!("ethercat:slot:{}", module.slot),
                    kind: "field_slave".to_string(),
                    name: format!("{} (slot {})", module.model, module.slot),
                    slot: Some(module.slot),
                    model: Some(module.model),
                    channels: Some(module.channels),
                    health: "configured_policy".to_string(),
                    detail: configured_child_detail.to_string(),
                    source: Some("config".to_string()),
                })
                .collect()
        })
        .unwrap_or_default()
}

pub(super) fn toml_to_json_redacted(value: &toml::Value, key: &str) -> serde_json::Value {
    if is_secret_param_key(key) {
        return serde_json::Value::String("<redacted>".to_string());
    }
    match value {
        toml::Value::String(value) if matches!(key, "address" | "broker") => {
            serde_json::Value::String(without_login(value))
        }
        toml::Value::String(value) => serde_json::Value::String(value.clone()),
        toml::Value::Integer(value) => json!(value),
        toml::Value::Float(value) => json!(value),
        toml::Value::Boolean(value) => json!(value),
        toml::Value::Datetime(value) => serde_json::Value::String(value.to_string()),
        toml::Value::Array(values) => serde_json::Value::Array(
            values
                .iter()
                .map(|value| toml_to_json_redacted(value, key))
                .collect(),
        ),
        toml::Value::Table(values) => serde_json::Value::Object(
            values
                .iter()
                .map(|(key, value)| (key.clone(), toml_to_json_redacted(value, key)))
                .collect(),
        ),
    }
}

pub(super) fn is_secret_param_key(key: &str) -> bool {
    matches!(
        key.trim().to_ascii_lowercase().as_str(),
        "password"
            | "auth_token"
            | "token"
            | "secret"
            | "client_secret"
            | "credential"
            | "credentials"
            | "private_key"
            | "source_ip"
            | "source_cidr"
            | "allowed_clients"
            | "clients"
    )
}
