//! Setup, IO configuration, and source file helper functions.

#![allow(missing_docs)]

use hmac::{Hmac, Mac};

use super::*;

pub(super) fn default_bundle_root(bundle_root: &Option<PathBuf>) -> PathBuf {
    bundle_root
        .clone()
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."))
}

fn default_resource_name(bundle_root: &Path) -> SmolStr {
    let Some(project_name) = bundle_root.file_name().and_then(|name| name.to_str()) else {
        return SmolStr::new_static("trust-plc");
    };
    SmolStr::new(project_name.replace(|c: char| !c.is_ascii_alphanumeric(), "_"))
}

fn detect_default_driver() -> String {
    if crate::setup::is_raspberry_pi_hint() {
        "gpio".to_string()
    } else {
        "loopback".to_string()
    }
}

pub(super) fn setup_defaults(bundle_root: &Option<PathBuf>) -> SetupDefaultsResponse {
    let project_path = default_bundle_root(bundle_root);

    // The project's files are read by the web interface's rules (specification 11, 6.9.7): one
    // that they refuse gives the defaults, as one that does not parse.
    let runtime_loaded = project_files::read_project_text(&project_path, "runtime.toml")
        .ok()
        .flatten()
        .and_then(|text| RuntimeConfig::from_text(&text).ok());
    let (resource_name, cycle_ms) = if let Some(runtime) = runtime_loaded.as_ref() {
        (
            runtime.resource_name.to_string(),
            runtime.cycle_interval.as_millis() as u64,
        )
    } else {
        (default_resource_name(&project_path).to_string(), 100)
    };

    let system_io = load_system_io_config().ok().flatten();
    let system_io_exists = system_io.is_some();

    // `None` when the project has no `io.toml`.
    let project_io = project_files::read_project_text(&project_path, "io.toml").transpose();
    let project_io_exists = project_io.is_some();
    let (driver, use_system_io) = if let Some(project_io) = project_io {
        match project_io.and_then(|text| IoConfig::from_text(&text)) {
            Ok(io) => (
                io.drivers
                    .first()
                    .map(|driver| driver.name.to_string())
                    .unwrap_or_else(detect_default_driver),
                false,
            ),
            Err(_) => (detect_default_driver(), system_io_exists),
        }
    } else if let Some(system_io) = system_io {
        (
            system_io
                .drivers
                .first()
                .map(|driver| driver.name.to_string())
                .unwrap_or_else(detect_default_driver),
            true,
        )
    } else {
        (detect_default_driver(), false)
    };

    let write_system_io = !system_io_exists;
    let needs_setup = runtime_loaded.is_none() || (!project_io_exists && !system_io_exists);

    SetupDefaultsResponse {
        project_path: project_path.display().to_string(),
        resource_name,
        cycle_ms,
        driver,
        supported_drivers: IoDriverRegistry::default_registry().canonical_driver_names(),
        use_system_io,
        system_io_exists,
        write_system_io,
        needs_setup,
    }
}

fn json_to_toml(value: &serde_json::Value) -> toml::Value {
    match value {
        serde_json::Value::Null => toml::Value::String(String::new()),
        serde_json::Value::Bool(value) => toml::Value::Boolean(*value),
        serde_json::Value::Number(value) => {
            if let Some(i) = value.as_i64() {
                toml::Value::Integer(i)
            } else if let Some(u) = value.as_u64() {
                toml::Value::Integer(u as i64)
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

pub(super) fn io_config_to_response(
    config: IoConfig,
    source: &str,
    use_system_io: bool,
) -> IoConfigResponse {
    let drivers = config
        .drivers
        .iter()
        .map(|driver| IoDriverConfigResponse {
            name: driver.name.to_string(),
            params: serde_json::to_value(&driver.params).unwrap_or_else(|_| json!({})),
            enabled: Some(driver.enabled),
        })
        .collect::<Vec<_>>();
    let primary = drivers.first().cloned().unwrap_or(IoDriverConfigResponse {
        name: detect_default_driver(),
        params: json!({}),
        enabled: Some(true),
    });
    let safe_state = config
        .safe_state
        .outputs
        .iter()
        .map(|(address, value)| IoSafeStateEntry {
            address: address.to_string(),
            value: format_io_safe_state_value(value),
        })
        .collect::<Vec<_>>();
    IoConfigResponse {
        driver: primary.name,
        params: primary.params,
        drivers,
        safe_state,
        supported_drivers: IoDriverRegistry::default_registry().canonical_driver_names(),
        source: source.to_string(),
        use_system_io,
    }
}

pub(super) fn load_io_config(
    bundle_root: &Option<PathBuf>,
) -> Result<IoConfigResponse, RuntimeError> {
    let project_root = default_bundle_root(bundle_root);
    // A refused read names `io.toml` and the reason, and never the file's text (specification 11,
    // 6.9.7).
    if let Some(text) = project_files::read_project_text(&project_root, "io.toml")? {
        let config = IoConfig::from_text(&text).map_err(|_| io_secrets::invalid_io_config())?;
        return Ok(io_config_to_response(config, "project", false));
    }
    if let Some(system) = load_system_io_config().ok().flatten() {
        return Ok(io_config_to_response(system, "system", true));
    }
    Ok(IoConfigResponse {
        driver: detect_default_driver(),
        params: json!({}),
        drivers: vec![IoDriverConfigResponse {
            name: detect_default_driver(),
            params: json!({}),
            enabled: Some(true),
        }],
        safe_state: Vec::new(),
        supported_drivers: IoDriverRegistry::default_registry().canonical_driver_names(),
        source: "default".to_string(),
        use_system_io: false,
    })
}

/// The key of this run's configuration revisions, drawn once and kept only in memory.
static REVISION_KEY: std::sync::OnceLock<[u8; 32]> = std::sync::OnceLock::new();

/// Draws this run's revision key from the operating system's secure random source, once. A web
/// server draws it as it starts, so that a source that fails refuses the start and no revision is
/// ever keyed with a value that a client could know (specification 11, configuration revisions).
///
/// # Errors
///
/// Returns an error when the random source fails.
pub(super) fn draw_revision_key() -> Result<(), RuntimeError> {
    if REVISION_KEY.get().is_none() {
        let key = revision_key_from(&mut rand::rngs::SysRng)?;
        let _ = REVISION_KEY.set(key);
    }
    Ok(())
}

/// A revision key: 32 bytes from `rng`. A source that fails is an error, never a fallback key.
fn revision_key_from<R: rand::TryRng>(rng: &mut R) -> Result<[u8; 32], RuntimeError> {
    let mut key = [0_u8; 32];
    rng.try_fill_bytes(&mut key).map_err(|error| {
        RuntimeError::ControlError(
            format!("operating-system secure random source failed: {error}").into(),
        )
    })?;
    Ok(key)
}

/// The revision of a configuration text: the lowercase hexadecimal HMAC-SHA-256 of its bytes under
/// this run's revision key (specification 11, configuration revisions). It names one text while
/// the runtime runs, and tells nothing of a secret that an answer redacts beside it.
pub(super) fn text_revision(text: &str) -> String {
    let key = REVISION_KEY.get_or_init(|| {
        revision_key_from(&mut rand::rngs::SysRng)
            .expect("the operating system's secure random source gives the revision key")
    });
    keyed_revision(key, text)
}

/// The lowercase hexadecimal HMAC-SHA-256 (RFC 2104) of `text` under `key`.
fn keyed_revision(key: &[u8], text: &str) -> String {
    let mut mac = <Hmac<Sha256> as hmac::KeyInit>::new_from_slice(key)
        .expect("HMAC takes a key of any length");
    mac.update(text.as_bytes());
    hex::encode(mac.finalize().into_bytes())
}

/// The revision of the I/O configuration of the project at `bundle_root`: the revision of its
/// `io.toml` text, read by the web interface's rules, or of the empty text where it has none. A file
/// that is there but that those rules refuse or that cannot be read has no revision, so that no save
/// names one and writes over it (specification 11, 6.9.7 and I/O configuration routes).
pub(super) fn io_config_revision(bundle_root: &Option<PathBuf>) -> Result<String, RuntimeError> {
    let text = project_files::read_project_text(&default_bundle_root(bundle_root), "io.toml")?
        .unwrap_or_default();
    Ok(text_revision(&text))
}

/// Serializes the saves of an I/O configuration, so that a save that checks a revision is never
/// overtaken between its check and its write by another save of this runtime.
pub(super) fn io_config_saves() -> std::sync::MutexGuard<'static, ()> {
    static SAVES: std::sync::Mutex<()> = std::sync::Mutex::new(());
    SAVES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Saves `payload` while the project's `io.toml` still has `expected_revision`, and gives the save's
/// message and the revision of the text that it wrote. A stale revision is refused as `conflict:
/// <current revision>`, and nothing is written (specification 11, I/O configuration routes).
pub(super) fn save_io_config_at_revision(
    bundle_root: &Option<PathBuf>,
    payload: &IoConfigRequest,
    expected_revision: &str,
) -> Result<(String, String), RuntimeError> {
    let _serialized = io_config_saves();
    let current = io_config_revision(bundle_root)?;
    if expected_revision != current {
        return Err(RuntimeError::ControlError(
            format!("conflict: {current}").into(),
        ));
    }
    let (message, written) = write_io_config(bundle_root, payload)?;
    Ok((message, text_revision(&written)))
}

// The marker that stands for a stored secret in an I/O configuration answer (spec 11, §6.9.7).
pub(super) use crate::io::kept_secrets::SECRET_MARKER;

/// The I/O configuration as a read route answers it: every secret-valued parameter, at any depth,
/// replaced with the marker (spec 11, §6.9.7).
pub(super) fn redacted_io_config(config: &IoConfigResponse) -> serde_json::Value {
    let mut value = serde_json::to_value(config).unwrap_or_else(|_| json!({}));
    for part in ["params", "drivers"] {
        if let Some(params) = value.get_mut(part) {
            redact_secrets(params);
        }
    }
    value
}

fn redact_secrets(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Object(object) => {
            for (key, child) in object.iter_mut() {
                if crate::security::is_secret_param_key(key) {
                    *child = json!(SECRET_MARKER);
                } else {
                    redact_secrets(child);
                }
            }
        }
        serde_json::Value::Array(values) => values.iter_mut().for_each(redact_secrets),
        _ => {}
    }
}

/// Puts back the stored value of every secret parameter that comes back as the marker, from the
/// driver at the same position with the same name; a marker with nothing stored is refused
/// (spec 11, §6.9.7).
fn keep_stored_secrets(
    payload: &mut IoConfigRequest,
    stored: Option<&IoConfigResponse>,
) -> Result<(), RuntimeError> {
    if let Some(drivers) = payload.drivers.as_mut() {
        let kept = stored
            .map(|config| config.drivers.as_slice())
            .unwrap_or(&[]);
        for (index, driver) in drivers.iter_mut().enumerate() {
            let same = kept
                .get(index)
                .filter(|stored| stored.name == driver.name)
                .map(|stored| &stored.params);
            if let Some(params) = driver.params.as_mut() {
                crate::io::kept_secrets::check(
                    &driver.name,
                    &json_to_toml(params),
                    same.map(json_to_toml).as_ref(),
                )?;
                restore_secrets(params, same)?;
            }
        }
    }
    if let Some(params) = payload.params.as_mut() {
        let same = stored
            .filter(|config| payload.driver.as_deref() == Some(config.driver.as_str()))
            .map(|config| &config.params);
        crate::io::kept_secrets::check(
            payload.driver.as_deref().unwrap_or(""),
            &json_to_toml(params),
            same.map(json_to_toml).as_ref(),
        )?;
        restore_secrets(params, same)?;
    }
    Ok(())
}

fn restore_secrets(
    value: &mut serde_json::Value,
    stored: Option<&serde_json::Value>,
) -> Result<(), RuntimeError> {
    match value {
        serde_json::Value::Object(object) => {
            for (key, child) in object.iter_mut() {
                let kept = stored.and_then(|stored| stored.get(key));
                if child.as_str() == Some(SECRET_MARKER)
                    && crate::security::is_secret_param_key(key)
                {
                    *child = kept.cloned().ok_or_else(|| {
                        RuntimeError::InvalidConfig(
                            format!("'{key}' is {SECRET_MARKER} but no value is stored for it")
                                .into(),
                        )
                    })?;
                } else {
                    restore_secrets(child, kept)?;
                }
            }
        }
        serde_json::Value::Array(values) => {
            for (index, child) in values.iter_mut().enumerate() {
                restore_secrets(child, stored.and_then(|stored| stored.get(index)))?;
            }
        }
        _ => {}
    }
    Ok(())
}

pub(super) fn save_io_config(
    bundle_root: &Option<PathBuf>,
    payload: &IoConfigRequest,
) -> Result<String, RuntimeError> {
    let _serialized = io_config_saves();
    write_io_config(bundle_root, payload).map(|(message, _)| message)
}

/// Writes `payload` as the project's `io.toml`, or removes the file for the system configuration,
/// and gives the save's message and the text now stored (empty where the file was removed).
fn write_io_config(
    bundle_root: &Option<PathBuf>,
    payload: &IoConfigRequest,
) -> Result<(String, String), RuntimeError> {
    let project_root = default_bundle_root(bundle_root);
    let io_path = project_root.join("io.toml");
    let use_system = payload.use_system_io.unwrap_or(false);
    if use_system {
        remove_io_toml(&io_path).map_err(|err| {
            RuntimeError::ControlError(format!("failed to remove io.toml: {err}").into())
        })?;
        return Ok((
            "✓ Using system I/O config. Restart the runtime to apply.".to_string(),
            String::new(),
        ));
    }

    // A project `io.toml` that a read refuses is not written, and one that does not parse is
    // replaced (specification 11, 6.9.7).
    project_files::read_project_text(&project_root, "io.toml")?;
    let mut payload = payload.clone();
    let stored = load_io_config(bundle_root).ok();
    keep_stored_secrets(&mut payload, stored.as_ref())?;
    let mut drivers = driver_configs_from_payload(
        &payload,
        stored
            .as_ref()
            .map_or(&[][..], |config| &config.drivers[..]),
    )?;
    // A form's empty optional values are left out and each driver is checked by its own rules, so
    // that nothing the runtime refuses is written (specification 11, I/O configuration routes).
    io_form_save::apply_drivers(&mut drivers, &stored_drivers(stored.as_ref()))?;
    let safe_state = payload.safe_state.clone().unwrap_or_default();
    let io_text = render_io_toml(&drivers, safe_state);
    crate::config::validate_io_toml_text(&io_text).map_err(|_| io_secrets::invalid_io_config())?;
    project_files::check_written_size("io.toml", &io_text)?;
    // Replaced whole, through a synced temporary file renamed over it, so that a stop or a power cut
    // leaves the old file or the whole new one (specification 11, I/O configuration routes).
    crate::deployment::program_store::write_atomic(&io_path, io_text.as_bytes()).map_err(
        |err| RuntimeError::ControlError(format!("failed to write io.toml: {err}").into()),
    )?;
    Ok((
        "✓ I/O config saved. Restart the runtime to apply.".to_string(),
        io_text,
    ))
}

/// Removes the project's `io.toml` at `path` whatever it is, for the system I/O: a symbolic link
/// itself, never the file that it leads to, and a link that leads nowhere too. Nothing there is no
/// error.
fn remove_io_toml(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        removed => removed,
    }
}

/// The drivers of the stored configuration `stored`, which a save replaces.
pub(super) fn stored_drivers(stored: Option<&IoConfigResponse>) -> Vec<IoDriverConfig> {
    stored.map_or_else(Vec::new, |config| {
        config
            .drivers
            .iter()
            .map(|driver| IoDriverConfig {
                name: SmolStr::new(&driver.name),
                params: json_to_toml(&driver.params),
                enabled: driver.enabled.unwrap_or(true),
            })
            .collect()
    })
}

pub(super) fn render_io_toml(
    drivers: &[IoDriverConfig],
    safe_state: Vec<IoSafeStateEntry>,
) -> String {
    let safe_state = safe_state
        .into_iter()
        .map(|entry| (entry.address, entry.value))
        .collect::<Vec<_>>();
    crate::bundle_template::render_io_drivers(drivers, &safe_state)
}

/// The drivers of a save, each enabled as the request names it or, where it names none, as its
/// stored driver in `stored` is (specification 11, I/O configuration routes).
pub(super) fn driver_configs_from_payload(
    payload: &IoConfigRequest,
    stored: &[IoDriverConfigResponse],
) -> Result<Vec<IoDriverConfig>, RuntimeError> {
    let registry = IoDriverRegistry::default_registry();
    if let Some(drivers) = payload.drivers.as_ref() {
        if drivers.is_empty() {
            return Err(RuntimeError::InvalidConfig(
                "io.drivers must contain at least one driver".into(),
            ));
        }
        return drivers
            .iter()
            .enumerate()
            .map(|(idx, driver)| {
                let name = driver.name.trim();
                if name.is_empty() {
                    return Err(RuntimeError::InvalidConfig(
                        format!("io.drivers[{idx}].name must not be empty").into(),
                    ));
                }
                let params_json = driver.params.clone().unwrap_or_else(|| json!({}));
                let params_toml = json_to_toml(&params_json);
                if !params_toml.is_table() {
                    return Err(RuntimeError::InvalidConfig(
                        format!("io.drivers[{idx}].params must be a table/object").into(),
                    ));
                }
                let place = drivers[..idx]
                    .iter()
                    .filter(|earlier| same_driver(&registry, &earlier.name, name))
                    .count();
                Ok(IoDriverConfig {
                    name: SmolStr::new(name),
                    params: params_toml,
                    enabled: driver
                        .enabled
                        .unwrap_or_else(|| stored_driver_enabled(&registry, stored, name, place)),
                })
            })
            .collect::<Result<Vec<_>, _>>();
    }

    let driver = payload
        .driver
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .ok_or_else(|| RuntimeError::InvalidConfig("driver is required".into()))?;
    let params_json = payload.params.clone().unwrap_or_else(|| json!({}));
    let params_toml = json_to_toml(&params_json);
    if !params_toml.is_table() {
        return Err(RuntimeError::InvalidConfig(
            "params must be a table/object".into(),
        ));
    }
    Ok(vec![IoDriverConfig {
        name: SmolStr::new(driver),
        params: params_toml,
        enabled: stored_driver_enabled(&registry, stored, driver, 0),
    }])
}

/// Whether the stored driver that a save's driver named `name` stands for is enabled: the stored
/// driver of the same driver ([`same_driver`]) at the same `place` among the stored drivers of that
/// driver, the first with the first. A driver that has none is new, and enabled.
fn stored_driver_enabled(
    registry: &IoDriverRegistry,
    stored: &[IoDriverConfigResponse],
    name: &str,
    place: usize,
) -> bool {
    stored
        .iter()
        .filter(|driver| same_driver(registry, &driver.name, name))
        .nth(place)
        .is_none_or(|driver| driver.enabled.unwrap_or(true))
}

/// Whether two driver names name one driver, as the driver registry `registry` reads them: without
/// surrounding spaces, ASCII-case-insensitively and with an alias resolved, so a stored `mqtt-tcp`
/// is the `mqtt` that a form sends. A name of no registered driver names the driver of that name.
/// `loopback` and `simulated` are two drivers, so a driver saved under the other name is new.
pub(super) fn same_driver(registry: &IoDriverRegistry, left: &str, right: &str) -> bool {
    let read = |name: &str| {
        registry
            .canonical_name(name)
            .unwrap_or_else(|| SmolStr::new(name.trim().to_ascii_lowercase()))
    };
    read(left) == read(right)
}

fn format_io_safe_state_value(value: &crate::value::Value) -> String {
    match value {
        crate::value::Value::Bool(value) => {
            if *value {
                "TRUE".to_string()
            } else {
                "FALSE".to_string()
            }
        }
        crate::value::Value::SInt(value) => value.to_string(),
        crate::value::Value::USInt(value) => value.to_string(),
        crate::value::Value::Int(value) => value.to_string(),
        crate::value::Value::UInt(value) => value.to_string(),
        crate::value::Value::DInt(value) => value.to_string(),
        crate::value::Value::UDInt(value) => value.to_string(),
        crate::value::Value::LInt(value) => value.to_string(),
        crate::value::Value::ULInt(value) => value.to_string(),
        crate::value::Value::Byte(value) => value.to_string(),
        crate::value::Value::Word(value) => value.to_string(),
        crate::value::Value::DWord(value) => value.to_string(),
        crate::value::Value::LWord(value) => value.to_string(),
        _ => format_value(value),
    }
}

pub(super) fn list_sources(bundle_root: &Path) -> Vec<String> {
    let sources_dir = bundle_root.join("src");
    let mut list = Vec::new();
    let Ok(entries) = std::fs::read_dir(&sources_dir) else {
        return list;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !entry.file_type().is_ok_and(|file_type| file_type.is_file())
            || !path
                .extension()
                .and_then(|value| value.to_str())
                .is_some_and(|extension| extension.eq_ignore_ascii_case("st"))
        {
            continue;
        }
        if let Some(name) = path.file_name().and_then(|v| v.to_str()) {
            list.push(name.to_string());
        }
    }
    list.sort_by_key(|name| name.to_ascii_lowercase());
    list
}

/// The path of the source `name` in the project's `src` folder and its text, or `None` when
/// nothing is there yet, read by the web interface's rules (specification 11, 6.9.7). A refusal
/// names the source and the reason. The I/O configuration is no source, under its own name or any
/// other that the file system takes for it, as Windows takes `io.toml.`.
pub(super) fn locate_source(
    bundle_root: &Path,
    name: &str,
) -> Result<(PathBuf, Option<String>), RuntimeError> {
    let not_a_source = || RuntimeError::InvalidConfig("invalid source path".into());
    if io_secrets::is_io_config(Path::new(name)) {
        return Err(not_a_source());
    }
    let refused = |error: project_files::ProjectFileError| {
        RuntimeError::InvalidConfig(format!("{name} {error}").into())
    };
    let path = project_files::source_path_within(bundle_root, Path::new(name)).map_err(refused)?;
    if path
        .canonicalize()
        .is_ok_and(|canonical| io_secrets::is_io_config(&canonical))
    {
        return Err(not_a_source());
    }
    let text = project_files::read_text_if_present(&path, project_files::MAX_PROJECT_FILE_BYTES)
        .map_err(refused)?;
    Ok((path, text))
}

/// The text of the source `name` under the project's `src` folder (see [`locate_source`]).
pub(super) fn read_source_file(bundle_root: &Path, name: &str) -> Result<String, RuntimeError> {
    locate_source(bundle_root, name)?
        .1
        .ok_or_else(|| RuntimeError::InvalidConfig(format!("{name} does not exist").into()))
}

pub(super) fn apply_setup(
    bundle_root: &Option<PathBuf>,
    payload: SetupApplyRequest,
) -> Result<String, RuntimeError> {
    let defaults = setup_defaults(bundle_root);
    let bundle_path = payload
        .project_path
        .filter(|value| !value.trim().is_empty())
        .unwrap_or(defaults.project_path.clone());
    let bundle_root = PathBuf::from(bundle_path);
    std::fs::create_dir_all(&bundle_root).map_err(|err| {
        RuntimeError::InvalidConfig(format!("failed to create project folder: {err}").into())
    })?;

    let resource_name = payload
        .resource_name
        .filter(|value| !value.trim().is_empty())
        .unwrap_or(defaults.resource_name);
    let cycle_ms = payload.cycle_ms.unwrap_or(defaults.cycle_ms);
    let mut driver = payload
        .driver
        .filter(|value| !value.trim().is_empty())
        .unwrap_or(defaults.driver);
    if driver == "auto" {
        driver = detect_default_driver();
    }

    let use_system_io = payload.use_system_io.unwrap_or(defaults.use_system_io);
    let write_system_io = payload.write_system_io.unwrap_or(defaults.write_system_io);
    let overwrite_system_io = payload.overwrite_system_io.unwrap_or(false);

    let runtime_text =
        crate::bundle_template::render_runtime_toml(&SmolStr::new(resource_name), cycle_ms);
    crate::config::validate_runtime_toml_text(&runtime_text)?;
    let io_text = if use_system_io {
        None
    } else {
        let template =
            crate::bundle_template::build_io_config_auto(driver.as_str()).map_err(|err| {
                RuntimeError::InvalidConfig(format!("io template error: {err}").into())
            })?;
        let io_text = crate::bundle_template::render_io_toml(&template);
        crate::config::validate_io_toml_text(&io_text)?;
        Some(io_text)
    };

    // The folder that the request names is the project's boundary. Each file that the setup writes
    // is read first by the web interface's rules, so that a symbolic link, a named pipe or another
    // file that a read refuses at one of those names refuses the setup before it writes anything,
    // and each is replaced whole through a temporary file renamed over it (specification 11,
    // 6.9.7). Selecting system I/O removes `io.toml` whatever it holds.
    let serialized = io_config_saves();
    project_files::read_project_text(&bundle_root, "runtime.toml")?;
    let gitignore = project_files::read_project_text(&bundle_root, ".gitignore")?;
    if io_text.is_some() {
        project_files::read_project_text(&bundle_root, "io.toml")?;
    }
    write_setup_file(&bundle_root, "runtime.toml", &runtime_text)?;
    // The runtime's endpoint file can hold a token, so the project ignores its folder (spec 11,
    // section 6.8.0a). An existing .gitignore is kept and only gains that line.
    if let Some(text) = crate::control::endpoint::gitignore_with_endpoint_dir(
        gitignore.as_deref(),
        crate::control::endpoint::ENDPOINT_DIR_GITIGNORE,
    ) {
        write_setup_file(&bundle_root, ".gitignore", &text)?;
    }
    match io_text {
        Some(io_text) => write_setup_file(&bundle_root, "io.toml", &io_text)?,
        None => remove_io_toml(&bundle_root.join("io.toml")).map_err(|err| {
            RuntimeError::InvalidConfig(format!("failed to remove io.toml: {err}").into())
        })?,
    }
    drop(serialized);

    if write_system_io {
        let options = SetupOptions {
            driver: Some(SmolStr::new(driver)),
            backend: None,
            force: overwrite_system_io,
            path: None,
        };
        crate::setup::run_setup(options)?;
    }

    Ok("✓ Setup applied. Restart the runtime to load the new configuration.".to_string())
}

/// Replaces the file `name` of the project at `bundle_root` with `text`, whole, through a synced
/// temporary file renamed over it, so that a stop leaves the old file or the new one.
fn write_setup_file(bundle_root: &Path, name: &str, text: &str) -> Result<(), RuntimeError> {
    crate::deployment::program_store::write_atomic(&bundle_root.join(name), text.as_bytes())
        .map_err(|err| RuntimeError::InvalidConfig(format!("failed to write {name}: {err}").into()))
}

#[cfg(test)]
#[path = "setup_support/contract_tests.rs"]
mod contract_tests;

#[cfg(all(test, unix))]
#[path = "setup_support/apply_file_tests.rs"]
mod apply_file_tests;

#[cfg(test)]
#[path = "setup_support/revision_tests.rs"]
mod revision_tests;

#[cfg(test)]
#[path = "setup_support/driver_enabled_tests.rs"]
mod driver_enabled_tests;
