use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::json;
use smol_str::SmolStr;

use crate::bundle_builder::device_variables::change_variables;
use crate::config::IoDriverConfig;
use crate::control::fleet_handlers::redacted_toml_params;
use crate::error::RuntimeError;
use crate::fleet_topology::same_params;
use crate::io::{strip_empty_optional_values, IoDriverRegistry};

use super::contract::COMM_SCHEMA_VERSION;
use super::schema::{
    driver_to_protocol, normalize_protocol, protocol_to_driver, supports_runtime_file_protocol,
};
use super::{ControlResponse, ControlState};

mod io_file;
mod io_values;
mod runtime_file;
pub(crate) use runtime_file::replace_files;
pub(super) use runtime_file::with_stored_login;
pub use runtime_file::{
    allow_address, restore_project_client_logins, with_declarations, write_project_files,
};
mod stored_secrets;
mod validation;

pub(super) mod ads_runtime;

use trust_runtime_services::access::channel_permits_secrets;
use validation::{does_nothing, field_from_error, validate_schema_fields};

#[cfg(test)]
pub(super) fn validate_schema_fields_for_contract(
    protocol: &str,
    params: &toml::Value,
) -> Vec<CommFieldError> {
    let driver = IoDriverConfig {
        name: SmolStr::new(protocol.replace('_', "-")),
        params: params.clone(),
        enabled: true,
    };
    validation::validate_schema_fields(protocol, &io_values::to_check(&driver).params)
}

#[cfg(test)]
pub(super) fn validate_runtime_file_fields_for_contract(
    protocol: &str,
    params: &toml::map::Map<String, toml::Value>,
) -> Vec<CommFieldError> {
    validation::validate_runtime_file_fields(protocol, params)
}

#[derive(Debug, Deserialize)]
pub(super) struct CommApplyRequest {
    protocol: String,
    #[serde(default)]
    pub(super) action: CommApplyAction,
    pub(super) instance_id: Option<String>,
    /// The parameters that the caller showed of the instance that `instance_id` selects, as the
    /// fleet topology reported them; the request acts only while that instance still has them
    /// ([`shown_instance`]).
    #[serde(default)]
    pub(super) expected_params: Option<serde_json::Value>,
    pub(super) instance_name: Option<String>,
    #[serde(default)]
    pub(super) params: serde_json::Value,
    #[serde(default)]
    pub(super) dry_run: bool,
    pub(super) credential_channel: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(super) enum CommApplyAction {
    Add,
    Edit,
    #[default]
    Upsert,
    Remove,
    Disable,
    Validate,
    /// Adds globals to a server's lists and keeps the rest of its stored section
    /// (`runtime_file::expose`).
    Expose,
}

#[derive(Debug, Serialize)]
pub(super) struct CommApplyResponse {
    pub(super) schema_version: u32,
    pub(super) protocol: String,
    pub(super) driver: String,
    pub(super) action: CommApplyAction,
    pub(super) applied: bool,
    pub(super) lifecycle_effect: &'static str,
    pub(super) message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) config_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) instance_id: Option<String>,
    /// The parameters of the `io.toml` instance that an add, edit, upsert or disable wrote, as it
    /// stores them, in the projection that the fleet topology reports ([`redacted_toml_params`]),
    /// so that a form that stays open names them in its next request as `expected_params`
    /// (specification 11, communication apply mutation).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) params: Option<serde_json::Value>,
    /// Whether the request changed the declarations of the program's variables, so that a runtime can use
    /// the change only with a program that is built again.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub(super) program_changed: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) field_errors: Vec<CommFieldError>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) snippet: Option<String>,
}

impl CommApplyResponse {
    /// The answer of a request that gave the program other variables, or none of them where `changed` is
    /// false (`change_variables`, asked before the files are written).
    pub(super) fn declaring(self, changed: bool) -> Self {
        Self {
            program_changed: changed,
            ..self
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub(super) struct CommFieldError {
    pub(super) field: String,
    pub(super) message: String,
}

/// The drivers of the project's `io.toml` that a request edits. The rest of the file, its safe
/// state among it, stays as stored ([`io_file::render_io_toml`]).
struct LoadedIoConfig {
    path: PathBuf,
    source: Option<String>,
    drivers: Vec<IoDriverConfig>,
}

pub(super) fn handle_comm_apply(
    id: u64,
    params: Option<serde_json::Value>,
    state: &ControlState,
) -> ControlResponse {
    let params = match params {
        Some(params) => params,
        None => return ControlResponse::error(id, "missing params".into()),
    };
    let request: CommApplyRequest = match serde_json::from_value(params) {
        Ok(value) => value,
        Err(error) => {
            return ControlResponse::error(id, format!("invalid comm.apply payload: {error}"))
        }
    };
    let response = apply_request(state, request);
    match serde_json::to_value(response) {
        Ok(value) => ControlResponse::ok(id, value),
        Err(error) => ControlResponse::error(
            id,
            format!("Communication apply serialization failed: {error}"),
        ),
    }
}

pub(super) fn apply_project_value(
    project_root: &Path,
    params: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let mut request: CommApplyRequest = serde_json::from_value(params)
        .map_err(|error| format!("invalid comm.apply payload: {error}"))?;
    if request.credential_channel.is_none() {
        request.credential_channel = Some("trusted_same_host".to_string());
    }
    if matches!(
        request.action,
        CommApplyAction::Remove | CommApplyAction::Disable
    ) && request.instance_id.is_none()
    {
        request.instance_id = resolve_project_instance_id(project_root, &request);
    }
    let response = apply_request_with_project_root(Some(project_root), request);
    serde_json::to_value(response)
        .map_err(|error| format!("Communication apply serialization failed: {error}"))
}

fn apply_request(state: &ControlState, request: CommApplyRequest) -> CommApplyResponse {
    apply_request_with_project_root(state.project_root.as_deref(), request)
}

fn apply_request_with_project_root(
    project_root: Option<&Path>,
    request: CommApplyRequest,
) -> CommApplyResponse {
    let protocol = normalize_protocol(request.protocol.as_str());
    if request.action == CommApplyAction::Expose && !runtime_file::exposes_globals(&protocol) {
        return blocked_response(
            protocol,
            String::new(),
            request.action,
            vec![runtime_file::not_a_server()],
            None,
            None,
        );
    }
    let Some(driver) = protocol_to_driver(protocol.as_str()) else {
        if supports_runtime_file_protocol(protocol.as_str()) {
            return runtime_file::apply_runtime_protocol(project_root, protocol, request);
        }
        if matches!(protocol.as_str(), "ads" | "ads_server") {
            return runtime_file::apply_runtime_protocol(project_root, protocol, request);
        }
        return blocked_response(
            protocol,
            String::new(),
            request.action,
            vec![field_error(
                "protocol",
                "Unsupported Communication protocol.",
            )],
            None,
            None,
        );
    };
    let Some(project_root) = project_root else {
        return blocked_response(
            protocol,
            driver.to_string(),
            request.action,
            vec![field_error(
                "project_root",
                "No runtime project root is available for io.toml setup.",
            )],
            None,
            None,
        );
    };

    let mut loaded = match load_io_config(project_root) {
        Ok(value) => value,
        Err(error) => {
            return blocked_response(
                protocol,
                driver.to_string(),
                request.action,
                vec![field_error("_", error.to_string())],
                Some(project_root.join("io.toml").display().to_string()),
                None,
            )
        }
    };

    let mut field_errors = Vec::new();
    if request
        .instance_name
        .as_deref()
        .is_some_and(|value| value.trim().is_empty())
    {
        field_errors.push(field_error(
            "instance_name",
            "Instance name must not be empty when provided.",
        ));
    }
    if stored_secrets::sends_secret(&request.params)
        && !channel_permits_secrets(request.credential_channel.as_deref())
    {
        field_errors.push(field_error(
            "password",
            "Secret fields cannot be sent over an untrusted runtime control channel.",
        ));
    }

    let original = loaded.drivers.clone();
    let mut written_index = None;
    match request.action {
        CommApplyAction::Remove => {
            if let Err(error) = remove_instance(&mut loaded.drivers, &request) {
                field_errors.push(error);
            }
        }
        CommApplyAction::Disable => {
            if let Err(error) = disable_instance(&mut loaded.drivers, &request) {
                field_errors.push(error);
            }
        }
        // Refused at the entry: an I/O driver is no server of globals.
        CommApplyAction::Expose => field_errors.push(runtime_file::not_a_server()),
        CommApplyAction::Validate
        | CommApplyAction::Add
        | CommApplyAction::Edit
        | CommApplyAction::Upsert => {
            written_index = write_driver(
                &mut loaded.drivers,
                driver,
                protocol.as_str(),
                &request,
                &mut field_errors,
            );
        }
    }

    if !field_errors.is_empty() {
        return blocked_response(
            protocol,
            driver.to_string(),
            request.action,
            field_errors,
            Some(loaded.path.display().to_string()),
            request.instance_id,
        );
    }

    let removed = parse_instance_id(request.instance_id.as_deref()).map(|(_, index)| index);
    let new = io_file::edited_io(&loaded, &original, removed)
        .map_err(|error| vec![error])
        .and_then(|text| io_values::placed(project_root, &loaded, &text, written_index))
        .and_then(
            |new| match crate::config::validate_io_toml_text(&new.text) {
                Ok(()) => Ok(new),
                Err(error) => Err(vec![field_error("_", error.to_string())]),
            },
        );
    let new = match new {
        Ok(new) => new,
        Err(errors) => {
            return blocked_response(
                protocol,
                driver.to_string(),
                request.action,
                errors,
                Some(loaded.path.display().to_string()),
                request.instance_id,
            )
        }
    };

    if request.dry_run || request.action == CommApplyAction::Validate {
        return CommApplyResponse {
            schema_version: COMM_SCHEMA_VERSION,
            protocol,
            driver: driver.to_string(),
            action: request.action,
            applied: false,
            lifecycle_effect: "validate_only",
            message: "Configuration validated. No files were changed.".to_string(),
            config_path: Some(loaded.path.display().to_string()),
            instance_id: request.instance_id,
            params: None,
            program_changed: false,
            field_errors: Vec::new(),
            snippet: None,
        };
    }

    let declares = change_variables(&new.declared);
    if let Err(error) = io_file::save_io(&loaded, &new) {
        return blocked_response(
            protocol,
            driver.to_string(),
            request.action,
            vec![field_error("_", error)],
            Some(loaded.path.display().to_string()),
            request.instance_id,
        );
    }

    // The answer gives the places that the values got.
    if let Ok(stored) = load_io_config(project_root) {
        loaded = stored;
    }
    applied_response(request, protocol, driver, &loaded, written_index).declaring(declares)
}

/// The answer of `request`, an add, edit, upsert, remove or disable that `loaded` holds as written,
/// `written_index` being the instance that an add, edit or upsert wrote. An add, edit or upsert
/// answers with the project-local ID of that instance (spec 11 §6.8.1a); a
/// remove or disable keeps answering the caller's `instance_id`. Each but a remove gives the written
/// instance's parameters as `params`, so that a form that stays open names them in its next request
/// (specification 11, communication apply mutation).
fn applied_response(
    request: CommApplyRequest,
    protocol: String,
    driver: &str,
    loaded: &LoadedIoConfig,
    written_index: Option<usize>,
) -> CommApplyResponse {
    let written = match request.action {
        CommApplyAction::Add | CommApplyAction::Edit | CommApplyAction::Upsert => written_index,
        CommApplyAction::Disable => {
            parse_instance_id(request.instance_id.as_deref()).map(|(_, index)| index)
        }
        CommApplyAction::Remove | CommApplyAction::Validate | CommApplyAction::Expose => None,
    };
    let params = written
        .and_then(|index| loaded.drivers.get(index))
        .map(|driver| redacted_toml_params(&driver.params));
    let instance_id = if matches!(
        request.action,
        CommApplyAction::Add | CommApplyAction::Edit | CommApplyAction::Upsert
    ) {
        written_index.map(|index| format!("{protocol}:{index}"))
    } else {
        request.instance_id
    };
    CommApplyResponse {
        schema_version: COMM_SCHEMA_VERSION,
        protocol,
        driver: driver.to_string(),
        action: request.action,
        applied: true,
        lifecycle_effect: "restart_required",
        message: io_apply_message(request.action).to_string(),
        config_path: Some(loaded.path.display().to_string()),
        instance_id,
        params,
        program_changed: false,
        field_errors: Vec::new(),
        snippet: None,
    }
}

fn io_apply_message(action: CommApplyAction) -> &'static str {
    match action {
        CommApplyAction::Disable => {
            "Endpoint disabled. Restart the runtime to apply it; the endpoint stays visible in Devices & Connections."
        }
        _ => "I/O configuration saved. Restart the runtime to apply it.",
    }
}

fn resolve_project_instance_id(project_root: &Path, request: &CommApplyRequest) -> Option<String> {
    let loaded = load_io_config(project_root).ok()?;
    let requested_protocol = normalize_protocol(request.protocol.as_str());
    let requested_params = normalized_request_params(&request.params);
    let mut matches = loaded
        .drivers
        .iter()
        .enumerate()
        .filter(|(_, driver)| {
            driver_to_protocol(driver.name.as_str()) == Some(requested_protocol.as_str())
        })
        .filter(|(_, driver)| params_match(requested_params.as_ref(), &driver.params))
        .map(|(index, _)| format!("{requested_protocol}:{index}"));
    let first = matches.next()?;
    if matches.next().is_none() {
        Some(first)
    } else {
        None
    }
}

fn normalized_request_params(params: &serde_json::Value) -> Option<toml::Value> {
    match params {
        serde_json::Value::Null => Some(toml::Value::Table(Default::default())),
        serde_json::Value::Object(_) => {
            let mut value = json_to_toml(params);
            strip_empty_optional_values(&mut value, None);
            Some(value)
        }
        _ => None,
    }
}

fn params_match(requested: Option<&toml::Value>, existing: &toml::Value) -> bool {
    let Some(requested) = requested else {
        return true;
    };
    let Some(requested) = requested.as_table() else {
        return false;
    };
    if requested.is_empty() {
        return true;
    }
    requested
        .iter()
        .all(|(key, value)| existing.get(key).is_some_and(|existing| existing == value))
}

fn load_io_config(project_root: &Path) -> Result<LoadedIoConfig, RuntimeError> {
    let path = project_root.join("io.toml");
    if path.is_file() {
        return load_editable_io_config(&path);
    }
    Ok(LoadedIoConfig {
        path,
        source: None,
        drivers: Vec::new(),
    })
}

fn load_editable_io_config(path: &Path) -> Result<LoadedIoConfig, RuntimeError> {
    let text = std::fs::read_to_string(path).map_err(|error| {
        RuntimeError::IoDriver(SmolStr::new(format!(
            "failed to read {}: {error}",
            path.display()
        )))
    })?;
    let value = text.parse::<toml::Table>().map_err(|error| {
        RuntimeError::IoDriver(SmolStr::new(format!("invalid io.toml: {error}")))
    })?;
    let Some(io) = value.get("io").and_then(toml::Value::as_table) else {
        return Ok(LoadedIoConfig {
            path: path.to_path_buf(),
            source: Some(text),
            drivers: Vec::new(),
        });
    };
    Ok(LoadedIoConfig {
        path: path.to_path_buf(),
        source: Some(text),
        drivers: io_drivers_from_toml(io)?,
    })
}

fn io_drivers_from_toml(
    io: &toml::map::Map<String, toml::Value>,
) -> Result<Vec<IoDriverConfig>, RuntimeError> {
    if io.contains_key("driver") && io.contains_key("drivers") {
        return Err(RuntimeError::IoDriver(SmolStr::new(format!(
            "invalid io.toml: {}",
            crate::config::BOTH_DRIVER_FORMS
        ))));
    }
    let mut drivers = Vec::new();
    if let Some(driver) = io
        .get("driver")
        .and_then(toml::Value::as_str)
        .map(str::trim)
        .filter(|driver| !driver.is_empty())
    {
        let params = io
            .get("params")
            .cloned()
            .unwrap_or_else(|| toml::Value::Table(toml::map::Map::new()));
        if !params.is_table() {
            return Err(RuntimeError::IoDriver(SmolStr::new(
                "invalid io.toml: io.params must be a table",
            )));
        }
        if !driver.eq_ignore_ascii_case("none") {
            drivers.push(IoDriverConfig {
                name: SmolStr::new(driver),
                params,
                enabled: true,
            });
        }
    }
    let Some(explicit_drivers) = io.get("drivers") else {
        return Ok(drivers);
    };
    let explicit_drivers = explicit_drivers.as_array().ok_or_else(|| {
        RuntimeError::IoDriver(SmolStr::new(
            "invalid io.toml: io.drivers must be an array of tables",
        ))
    })?;
    for (index, driver) in explicit_drivers.iter().enumerate() {
        let table = driver.as_table().ok_or_else(|| {
            RuntimeError::IoDriver(SmolStr::new(format!(
                "invalid io.toml: io.drivers[{index}] must be a table"
            )))
        })?;
        let name = table
            .get("name")
            .or_else(|| table.get("driver"))
            .and_then(toml::Value::as_str)
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .ok_or_else(|| {
                RuntimeError::IoDriver(SmolStr::new(format!(
                    "invalid io.toml: io.drivers[{index}].name must not be empty"
                )))
            })?;
        let params = table
            .get("params")
            .cloned()
            .unwrap_or_else(|| toml::Value::Table(toml::map::Map::new()));
        if !params.is_table() {
            return Err(RuntimeError::IoDriver(SmolStr::new(format!(
                "invalid io.toml: io.drivers[{index}].params must be a table"
            ))));
        }
        drivers.push(IoDriverConfig {
            name: SmolStr::new(name),
            params,
            enabled: table
                .get("enabled")
                .and_then(toml::Value::as_bool)
                .unwrap_or(true),
        });
    }
    Ok(drivers)
}

/// Validates the driver `driver` that an add, edit, upsert or validation of `request` writes, and
/// writes it into `drivers` in place of the instance that it replaces ([`instance_slot`]), unless
/// the request only validates or `field_errors` holds an error. Gives the index that the driver is
/// written at; every refusal goes into `field_errors`.
fn write_driver(
    drivers: &mut Vec<IoDriverConfig>,
    driver: &str,
    protocol: &str,
    request: &CommApplyRequest,
    field_errors: &mut Vec<CommFieldError>,
) -> Option<usize> {
    // A refused selection answers the request alone: a stale or missing instance has no parameters
    // to keep or to check (specification 11, communication apply mutation).
    let slot = match instance_slot(drivers, driver, protocol, request) {
        Ok(slot) => slot,
        Err(error) => {
            field_errors.push(error);
            return None;
        }
    };
    let replaced = slot.and_then(|index| drivers.get(index));
    let (mut driver_config, requested) =
        match build_driver_config(driver, &request.params, replaced, request.action) {
            Ok(built) => built,
            Err(errors) => {
                field_errors.extend(errors);
                return None;
            }
        };
    if request.action == CommApplyAction::Add {
        io_values::choose_every_channel(&mut driver_config);
    }
    let to_check = io_values::to_check(&driver_config);
    let mut refused = validate_driver_config(protocol, &to_check);
    // A board's own driver can lose its last line and stay; a Modbus device without a value cannot run.
    if (replaced.is_none() || protocol == "modbus_tcp")
        && let Some(nothing) = does_nothing(protocol, &driver_config.params)
    {
        // What to add stands in place of what the driver says about an empty list.
        refused.retain(|error| error.field != nothing.field);
        refused.push(nothing);
    }
    field_errors.extend(refused);
    // The destination of a kept secret is checked once the parameters pass their rules, so that a
    // refused parameter is answered for itself.
    if field_errors.is_empty()
        && let Err(error) = stored_secrets::check_destination(
            driver,
            &requested,
            replaced.map(|stored| &stored.params),
        )
    {
        field_errors.push(error);
    }
    if !field_errors.is_empty() {
        return None;
    }
    Some(upsert_instance(drivers, driver_config, slot))
}

/// The driver `driver` with the request's `params`, as an apply of `action` writes it in place of
/// `replaced`, the instance that it replaces, if any, and those parameters as the request sent them,
/// with their markers (specification 11, communication apply mutation). Each secret that comes as
/// `<redacted>` takes the value that `replaced` stores at its place; the form's empty optional
/// values are then left out, as the I/O configuration routes leave them out, which keeps an empty
/// `client_id` that `replaced` holds (specification 32 §3); and the driver is enabled, except that
/// an edit keeps the `enabled` of the instance that it edits.
fn build_driver_config(
    driver: &str,
    params: &serde_json::Value,
    replaced: Option<&IoDriverConfig>,
    action: CommApplyAction,
) -> Result<(IoDriverConfig, toml::Value), Vec<CommFieldError>> {
    let params = match params {
        serde_json::Value::Null => serde_json::Value::Object(Default::default()),
        serde_json::Value::Object(_) => params.clone(),
        _ => return Err(vec![field_error("params", "Parameters must be an object.")]),
    };
    let stored = replaced.map(|stored| &stored.params);
    let requested = json_to_toml(&params);
    let mut params_toml = requested.clone();
    stored_secrets::restore_stored_secrets(&mut params_toml, stored)
        .map_err(|error| vec![error])?;
    strip_empty_optional_values(&mut params_toml, stored);
    if !params_toml.is_table() {
        return Err(vec![field_error(
            "params",
            "Parameters must be a table/object.",
        )]);
    }
    let driver_config = IoDriverConfig {
        name: SmolStr::new(driver),
        params: params_toml,
        enabled: action != CommApplyAction::Edit || replaced.is_none_or(|stored| stored.enabled),
    };
    Ok((driver_config, requested))
}

fn validate_driver_config(protocol: &str, driver: &IoDriverConfig) -> Vec<CommFieldError> {
    let mut errors = validate_schema_fields(protocol, &driver.params);
    if !errors.is_empty() {
        return errors;
    }
    // The files that the settings name lie where the runtime runs, which may be another computer:
    // a save checks what the settings say, not the files (specification 32 §3).
    if let Err(error) =
        IoDriverRegistry::default_registry().check_text(driver.name.as_str(), &driver.params)
    {
        errors.push(field_error(
            field_from_error(&error.to_string()),
            error.to_string(),
        ));
    }
    errors
}

/// The index of the stored instance that `request` writes its driver `driver` in place of: the
/// selected instance, or, for an upsert or a validation that selects none, the first instance of
/// the driver's protocol. `None` is a new instance, as every add is. An edit without a selected
/// instance, an instance ID that is not `protocol:index`, and a selected instance that is missing,
/// of another protocol, or not the one that the caller showed ([`shown_instance`]) fail closed
/// (specification 11, communication apply mutation).
fn instance_slot(
    drivers: &[IoDriverConfig],
    driver: &str,
    protocol: &str,
    request: &CommApplyRequest,
) -> Result<Option<usize>, CommFieldError> {
    if matches!(request.action, CommApplyAction::Add) {
        return Ok(None);
    }
    if request.instance_id.is_none() && !matches!(request.action, CommApplyAction::Edit) {
        return Ok(drivers
            .iter()
            .position(|stored| same_driver(stored.name.as_str(), driver)));
    }
    let Some((instance_protocol, index)) = parse_instance_id(request.instance_id.as_deref()) else {
        return Err(field_error(
            "instance_id",
            "Choose the configured instance to update.",
        ));
    };
    if instance_protocol != protocol {
        return Err(field_error(
            "instance_id",
            "Configured instance belongs to a different protocol.",
        ));
    }
    let Some(stored) = drivers.get(index) else {
        return Err(field_error(
            "instance_id",
            "Configured instance was not found.",
        ));
    };
    if driver_to_protocol(stored.name.as_str()) != Some(protocol) {
        return Err(field_error(
            "instance_id",
            "Configured instance belongs to a different protocol.",
        ));
    }
    shown_instance(stored, request)?;
    Ok(Some(index))
}

/// Writes `driver_config` in place of the instance at `slot` ([`instance_slot`]), or after the
/// stored instances where `slot` is `None`, and gives the index that it is written at.
fn upsert_instance(
    drivers: &mut Vec<IoDriverConfig>,
    driver_config: IoDriverConfig,
    slot: Option<usize>,
) -> usize {
    match slot.and_then(|index| Some((index, drivers.get_mut(index)?))) {
        Some((index, stored)) => {
            *stored = driver_config;
            index
        }
        None => {
            drivers.push(driver_config);
            drivers.len() - 1
        }
    }
}

fn remove_instance(
    drivers: &mut Vec<IoDriverConfig>,
    request: &CommApplyRequest,
) -> Result<(), CommFieldError> {
    let requested_protocol = normalize_protocol(request.protocol.as_str());
    let Some((instance_protocol, index)) = parse_instance_id(request.instance_id.as_deref()) else {
        return Err(field_error(
            "instance_id",
            "Choose the configured instance to remove.",
        ));
    };
    if instance_protocol != requested_protocol {
        return Err(field_error(
            "instance_id",
            "Configured instance belongs to a different protocol.",
        ));
    }
    if index >= drivers.len() {
        return Err(field_error(
            "instance_id",
            "Configured instance was not found.",
        ));
    }
    if driver_to_protocol(drivers[index].name.as_str()) != Some(requested_protocol.as_str()) {
        return Err(field_error(
            "instance_id",
            "Configured instance belongs to a different protocol.",
        ));
    }
    shown_instance(&drivers[index], request)?;
    drivers.remove(index);
    Ok(())
}

fn disable_instance(
    drivers: &mut [IoDriverConfig],
    request: &CommApplyRequest,
) -> Result<(), CommFieldError> {
    let requested_protocol = normalize_protocol(request.protocol.as_str());
    let Some((instance_protocol, index)) = parse_instance_id(request.instance_id.as_deref()) else {
        return Err(field_error(
            "instance_id",
            "Choose the configured instance to disable.",
        ));
    };
    if instance_protocol != requested_protocol {
        return Err(field_error(
            "instance_id",
            "Configured instance belongs to a different protocol.",
        ));
    }
    let Some(driver) = drivers.get_mut(index) else {
        return Err(field_error(
            "instance_id",
            "Configured instance was not found.",
        ));
    };
    if driver_to_protocol(driver.name.as_str()) != Some(requested_protocol.as_str()) {
        return Err(field_error(
            "instance_id",
            "Configured instance belongs to a different protocol.",
        ));
    }
    shown_instance(driver, request)?;
    driver.enabled = false;
    Ok(())
}

fn parse_instance_id(instance_id: Option<&str>) -> Option<(String, usize)> {
    let value = instance_id?;
    let (protocol, index) = value.rsplit_once(':')?;
    Some((normalize_protocol(protocol), index.parse::<usize>().ok()?))
}

/// The refusal of a request about an instance that its caller showed with other parameters than
/// the instance now has (specification 11, communication apply mutation): `expected_params`, the
/// parameters that the caller's form showed, against the stored instance's in the projection that
/// the fleet topology reports, its secret values redacted. A request that names none acts on the
/// instance at its ID.
fn shown_instance(
    stored: &IoDriverConfig,
    request: &CommApplyRequest,
) -> Result<(), CommFieldError> {
    match &request.expected_params {
        Some(shown) if !same_params(shown, &redacted_toml_params(&stored.params)) => {
            Err(field_error("instance_id", CONNECTION_CHANGED))
        }
        _ => Ok(()),
    }
}

/// A request about an instance that changed since its caller showed it.
const CONNECTION_CHANGED: &str = "It changed since you opened it. Open it again.";

fn same_driver(left: &str, right: &str) -> bool {
    driver_to_protocol(left) == driver_to_protocol(right)
}

pub(super) fn blocked_response(
    protocol: String,
    driver: String,
    action: CommApplyAction,
    field_errors: Vec<CommFieldError>,
    config_path: Option<String>,
    instance_id: Option<String>,
) -> CommApplyResponse {
    CommApplyResponse {
        schema_version: COMM_SCHEMA_VERSION,
        protocol,
        driver,
        action,
        applied: false,
        lifecycle_effect: "blocked",
        message: "Configuration was not applied. Fix the highlighted fields and try again."
            .to_string(),
        config_path,
        instance_id,
        params: None,
        program_changed: false,
        field_errors,
        snippet: None,
    }
}

pub(super) fn field_error(field: impl Into<String>, message: impl Into<String>) -> CommFieldError {
    CommFieldError {
        field: field.into(),
        message: message.into(),
    }
}

pub(super) fn json_to_toml(value: &serde_json::Value) -> toml::Value {
    match value {
        serde_json::Value::Null => toml::Value::String(String::new()),
        serde_json::Value::Bool(value) => toml::Value::Boolean(*value),
        serde_json::Value::Number(value) => {
            if let Some(i) = value.as_i64() {
                toml::Value::Integer(i)
            } else if let Some(u) = value.as_u64() {
                toml::Value::Integer(u.min(i64::MAX as u64) as i64)
            } else if let Some(f) = value.as_f64() {
                toml::Value::Float(f)
            } else {
                toml::Value::String(value.to_string())
            }
        }
        serde_json::Value::String(value) => toml::Value::String(value.clone()),
        serde_json::Value::Array(values) => {
            toml::Value::Array(values.iter().map(json_to_toml).collect())
        }
        serde_json::Value::Object(values) => {
            let mut table = toml::map::Map::new();
            for (key, value) in values {
                table.insert(key.clone(), json_to_toml(value));
            }
            toml::Value::Table(table)
        }
    }
}

pub(super) fn secret_values_present(params: &serde_json::Value) -> bool {
    match params {
        serde_json::Value::Object(values) => values.iter().any(|(key, value)| {
            is_secret_key(key) && value.as_str().is_some_and(|value| !value.trim().is_empty())
                || secret_values_present(value)
        }),
        serde_json::Value::Array(values) => values.iter().any(secret_values_present),
        _ => false,
    }
}

fn is_secret_key(key: &str) -> bool {
    matches!(
        key.trim().to_ascii_lowercase().as_str(),
        "password" | "auth_token" | "token" | "secret" | "client_secret"
    )
}

pub(super) fn sanitized_apply_audit_details(params: &serde_json::Value) -> serde_json::Value {
    let protocol = params
        .get("protocol")
        .and_then(serde_json::Value::as_str)
        .map(normalize_protocol)
        .unwrap_or_default();
    json!({
        "protocol": protocol,
        "action": params.get("action").and_then(serde_json::Value::as_str).unwrap_or("upsert"),
        "instance_id": params.get("instance_id").and_then(serde_json::Value::as_str),
        "instance_name": params.get("instance_name").and_then(serde_json::Value::as_str),
        "dry_run": params.get("dry_run").and_then(serde_json::Value::as_bool).unwrap_or(false),
        "secret_fields_present": secret_values_present(params.get("params").unwrap_or(&serde_json::Value::Null)),
    })
}

#[cfg(test)]
mod safe_state_tests;
#[cfg(test)]
mod tests;
