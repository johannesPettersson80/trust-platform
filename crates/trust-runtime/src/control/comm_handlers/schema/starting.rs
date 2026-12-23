//! The values that the communication schema gives a new connection of an I/O protocol, as Devices &
//! Connections' add form shows one. Hardware's canvas in the Web IDE adds a driver with them
//! (specification 11, I/O configuration routes).

use serde_json::{Map, Value};

use super::{io_protocol_schemas, CommFieldSchema};

/// The lists of values by name, which the add leaves out: Hardware's canvas binds by addresses, and a
/// Modbus device without its lists exchanges the whole image.
const BY_NAME: [&str; 3] = ["input_points", "output_points", "selected_channels"];

/// The parameters of a new driver `driver`, a canonical name of the driver registry, in the order of
/// the form's fields: the default of each field of its protocol that the schema shows while the
/// fields hold their defaults, such as a GPIO driver's `chip` and not its `sysfs_base`, without the
/// lists of values by name. `None` where no I/O protocol of the schema has that driver.
pub(crate) fn starting_params(driver: &str) -> Option<Vec<(String, Value)>> {
    let protocols = io_protocol_schemas(&[]);
    let protocol = protocols
        .iter()
        .find(|protocol| protocol.driver == driver)?;
    let defaults: Map<String, Value> = protocol
        .fields
        .iter()
        .map(|field| (field.id.to_owned(), field.default.clone()))
        .collect();
    Some(
        protocol
            .fields
            .iter()
            .filter(|field| !BY_NAME.contains(&field.id))
            .filter(|field| !field.default.is_null() && shown(field, &defaults))
            .map(|field| (field.id.to_owned(), field.default.clone()))
            .collect(),
    )
}

/// Whether the schema shows `field` while the fields hold `values`: a field without a condition
/// always, one with `{"field": <id>, "equals": <value>}` while that field holds that value.
fn shown(field: &CommFieldSchema, values: &Map<String, Value>) -> bool {
    let Some(condition) = &field.visible_when else {
        return true;
    };
    let other = condition.get("field").and_then(Value::as_str);
    match (other, condition.get("equals")) {
        (Some(other), Some(expected)) => values.get(other) == Some(expected),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{json, Value};

    use super::starting_params;

    fn pairs(entries: &[(&str, Value)]) -> Vec<(String, Value)> {
        entries
            .iter()
            .map(|(key, value)| ((*key).to_owned(), value.clone()))
            .collect()
    }

    /// Specification 11, I/O configuration routes: a GPIO driver starts with the schema's
    /// libgpiod backend, so its `chip`, and not the `sysfs_base` that the schema shows only for the
    /// sysfs backend, with its input on line 17 and its output on line 27, as the bundle template
    /// writes one, in the order of the form's fields. Catches defaults taken without the schema's
    /// condition, which writes the sysfs base for a libgpiod driver, and a starting value that
    /// drops a field.
    #[test]
    fn a_new_gpio_driver_takes_the_fields_that_its_backend_shows() {
        let params = starting_params("gpio").expect("the schema's GPIO protocol");
        assert_eq!(
            params,
            pairs(&[
                ("backend", json!("libgpiod")),
                ("chip", json!("/dev/gpiochip0")),
                ("inputs", json!([{ "address": "%IX0.0", "line": 17 }])),
                ("outputs", json!([{ "address": "%QX0.0", "line": 27 }])),
            ])
        );
    }

    /// Specification 11, I/O configuration routes: a Modbus/TCP driver starts with the schema's
    /// address on this computer, unit 1, the first registers, a timeout of 500 ms, the fault policy
    /// and the empty expected identity, which a save leaves out, and without the lists of values by
    /// name, so that it exchanges the whole image; a driver that the schema has no I/O protocol for,
    /// such as the OPC UA server, which `runtime.toml` sets, has none. Catches a lookup by protocol
    /// ID instead of driver name, which misses `modbus-tcp`, one that drops the advanced fields, two
    /// empty lists, with which the driver exchanges nothing and is refused, and one that answers for
    /// a runtime protocol.
    #[test]
    fn a_new_modbus_driver_takes_the_schema_defaults_and_an_opcua_server_none() {
        let params = starting_params("modbus-tcp").expect("the schema's Modbus/TCP protocol");
        assert_eq!(
            params,
            pairs(&[
                ("address", json!("127.0.0.1:502")),
                ("unit_id", json!(1)),
                ("input_start", json!(0)),
                ("output_start", json!(0)),
                ("timeout_ms", json!(500)),
                ("on_error", json!("fault")),
                ("vendor_name", json!("")),
                ("product_code", json!("")),
                ("revision", json!("")),
            ])
        );
        assert_eq!(starting_params("opcua"), None);
    }
}
