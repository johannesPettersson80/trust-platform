//! Found devices for the tests, written as the sources of a search report them (specification 11, "Sources"
//! and "Devices").

use serde_json::{json, Value};
use trust_runtime::search::FoundDevice;

/// When everything of the tests was seen, in milliseconds since the Unix epoch.
const SEEN_MS: u64 = 1_760_692_129_000;

/// The device `id` at `addresses`, with everything that was found on it.
pub(crate) fn device(id: &str, addresses: &[&str], finds: &[Value]) -> FoundDevice {
    serde_json::from_value(json!({
        "id": id, "addresses": addresses, "last_seen_ms": SEEN_MS, "finds": finds,
    }))
    .expect("a found device")
}

fn find(protocol: &str, source: &str, identity: &Value, params: &Value) -> Value {
    json!({
        "protocol": protocol, "source": source, "confidence": "confirmed", "simulated": false,
        "identity": identity, "params": params, "last_seen_ms": SEEN_MS,
    })
}

/// A truST runtime that announces itself, with its control endpoint when it announces one.
pub(crate) fn runtime(name: &str, id: &str, control: Option<&str>) -> Value {
    find(
        "trust_runtime",
        "mdns",
        &json!({ "kind": "trust_runtime", "name": name, "id": id, "control": control }),
        &json!({ "control_endpoint": control.unwrap_or_default(), "name": name }),
    )
}

/// The same on a chip.
pub(crate) fn runtime_on_chip(name: &str, id: &str, control: &str) -> Value {
    let mut find = runtime(name, id, Some(control));
    find["identity"]["platform"] = json!("esp32c6");
    find
}

/// A computer that takes SSH logins; `says` is the identification line of its SSH server.
pub(crate) fn computer(name: &str, address: &str, via: &str, says: Option<&str>) -> Value {
    find(
        "computer",
        "ssh_identification",
        &json!({ "kind": "computer", "name": name, "address": address, "ssh": says, "via": via }),
        &json!({ "ssh": format!("{address}:22") }),
    )
}

/// One way into the OPC UA server at `url`.
pub(crate) fn opcua(url: &str, name: &str, policy: &str, mode: &str) -> Value {
    find(
        "opcua",
        "opcua_get_endpoints",
        &json!({
            "kind": "opcua", "endpoint_url": url, "application_name": name, "security_policy": policy,
            "security_mode": mode, "unsupported": false,
        }),
        &json!({
            "endpoint_url": url, "security_policy": policy, "security_mode": mode, "unsupported": false,
            "auth": "anonymous", "anonymous_supported": true, "username_supported": false,
        }),
    )
}

/// An MQTT broker.
pub(crate) fn mqtt(broker: &str) -> Value {
    find(
        "mqtt",
        "mqtt_connack",
        &json!({ "kind": "mqtt", "tls": false, "login_required": false }),
        &json!({ "broker": broker, "tls": false, "allow_insecure_remote": true }),
    )
}

/// The unit `unit` of a Modbus device.
pub(crate) fn modbus(address: &str, unit: u8) -> Value {
    find(
        "modbus_tcp",
        "modbus_device_id",
        &json!({
            "kind": "modbus", "unit_id": unit, "vendor_name": "Wago", "product_code": "750-362",
        }),
        &json!({ "address": address, "unit_id": unit }),
    )
}

/// A `TwinCAT` controller of which `ports` answered.
pub(crate) fn controller(name: &str, net_id: &str, host: &str, ports: &[u16]) -> Value {
    find(
        "ads",
        "ads_identify",
        &json!({ "kind": "ads", "ams_net_id": net_id, "computer_name": name }),
        &json!({
            "ams_net_id": net_id, "host": host, "name": name, "ams_port": 851,
            "responding_ads_ports": ports,
        }),
    )
}

/// Something on a USB cable, with its USB numbers and its serial ports.
pub(crate) fn usb(role: &str, numbers: (u16, u16), model: &str, ports: &[&str]) -> Value {
    find(
        "usb",
        "usb_descriptor",
        &json!({
            "kind": "usb", "vid": numbers.0, "pid": numbers.1, "role": role, "model": model,
            "ports": ports,
        }),
        &json!({}),
    )
}

/// A serial port of the computer itself.
pub(crate) fn serial(port: &str) -> Value {
    find(
        "serial",
        "port_listing",
        &json!({ "kind": "serial", "port": port, "bus": "other" }),
        &json!({ "port": port }),
    )
}

/// The terminal at place `slot` of the `EtherCAT` bus at `adapter`.
pub(crate) fn terminal(adapter: &str, slot: u16, model: &str) -> Value {
    find(
        "ethercat",
        "ethercat_bus",
        &json!({
            "kind": "ethercat", "adapter": adapter, "slot": slot, "configured_address": 4096 + slot,
            "alias": 0, "model": model, "channels": 8, "vendor_id": 2, "product_id": 1, "revision": 1,
            "serial": 0, "input_bytes": 0, "output_bytes": 1,
        }),
        &json!({ "adapter": adapter, "slot": slot, "model": model }),
    )
}

/// A pin of the GPIO chip `chip`.
pub(crate) fn pin(chip: &str, line: u32) -> Value {
    find(
        "gpio",
        "gpio_sysfs",
        &json!({ "kind": "gpio", "chip": chip, "line": line }),
        &json!({ "chip": chip, "line": line }),
    )
}

/// The USB numbers of an ESP32-C6, with and without truST.
pub(crate) const ESP32_C6: (u16, u16) = (0x303A, 0x1001);
/// Those of the boot loader of an STM32.
pub(crate) const STM32_BOOT_LOADER: (u16, u16) = (0x0483, 0xDF11);
/// Those of a common USB serial adapter.
pub(crate) const FTDI: (u16, u16) = (0x0403, 0x6001);
