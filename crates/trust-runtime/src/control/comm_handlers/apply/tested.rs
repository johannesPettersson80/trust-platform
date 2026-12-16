//! The stored values that a `comm.test` of a connection's form keeps (specification 11,
//! communication apply mutation and security). A test of the form tests what the project stores
//! for the connection, as an apply writes it: a secret that the form holds as the marker
//! `<redacted>` takes the value stored in its place in the `io.toml` instance that the test names,
//! and an OPC UA client connection, whose login the form never holds, signs in with the stored
//! one. The stored values never travel (checklist G700: such a test was refused at a runtime on
//! another computer, or asked for the password).

use std::path::Path;

use serde_json::{Map, Value};

use super::super::schema::protocol_to_driver;
use super::{
    field_error, json_to_toml, load_io_config, runtime_file, secret_values_present,
    selected_instance, stored_secrets, CommFieldError,
};
use crate::io::kept_secrets;

/// The test's own parameter, its time limit, which no driver stores.
const TEST_TIMEOUT: &str = "timeout_ms";

/// Whether `params`, the parameters of a `comm.test` of `protocol`, send a secret. Where the test
/// names an `io.toml` instance, whose stored values it keeps, the marker bears none
/// ([`stored_secrets::sends_secret`]); elsewhere the probe would read the marker as the value, so
/// it counts as one.
pub(in crate::control::comm_handlers) fn test_sends_secret(
    protocol: &str,
    instance_id: Option<&str>,
    params: &Value,
) -> bool {
    if crate::control::comm_test_keeps_stored_secrets(protocol, instance_id) {
        stored_secrets::sends_secret(params)
    } else {
        secret_values_present(params)
    }
}

/// Puts in `params`, the parameters that a `comm.test` of `protocol` tests, the values that the
/// project at `project_root` stores for them, as `comm.apply` keeps them. For an `io.toml` driver
/// whose instance the test names, each secret that comes as the marker takes the value that the
/// instance stores in its place, while the test keeps the instance's authentication destination.
/// For an OPC UA client connection, the login of the stored connection with the same name and
/// endpoint fills the login that the test leaves blank. A test of a driver that names no instance
/// keeps nothing.
///
/// # Errors
///
/// The field error that an apply gives: an instance ID that is not `protocol:index`, or an
/// instance that is missing or of another protocol; a changed destination beside a kept secret; a
/// marker with nothing stored; an `io.toml` that cannot be read. None names a stored value.
pub(in crate::control::comm_handlers) fn kept_for_test(
    project_root: Option<&Path>,
    protocol: &str,
    instance_id: Option<&str>,
    params: &mut Map<String, Value>,
) -> Result<(), CommFieldError> {
    if protocol == "opcua_client" {
        if let Some(project_root) = project_root {
            runtime_file::keep_tested_login(project_root, params);
        }
        return Ok(());
    }
    let (Some(driver), Some(instance_id)) = (protocol_to_driver(protocol), instance_id) else {
        return Ok(());
    };
    let Some(project_root) = project_root else {
        return Err(field_error(
            "project_root",
            "No runtime project root is available for io.toml setup.",
        ));
    };
    let loaded =
        load_io_config(project_root).map_err(|error| field_error("_", error.to_string()))?;
    let (_, stored) = selected_instance(&loaded.drivers, protocol, Some(instance_id))?;
    let mut requested = json_to_toml(&Value::Object(params.clone()));
    if let toml::Value::Table(table) = &mut requested {
        table.remove(TEST_TIMEOUT);
    }
    stored_secrets::check_destination(driver, &requested, Some(&stored.params))?;
    let kept = kept_secrets::restore(&mut requested, Some(&stored.params))
        .map_err(|parameter| field_error(parameter, stored_secrets::NOTHING_STORED))?;
    for key in kept {
        if let Some(value) = requested
            .get(&key)
            .and_then(|value| serde_json::to_value(value).ok())
        {
            params.insert(key, value);
        }
    }
    Ok(())
}
