//! A deployment record's configuration written into a computer's project folder (specification 34
//! §11.2, "A computer takes the project's configuration"): the reverse of `configuration.rs`.
//!
//! A chip runs from the record's configuration section (§5.1.1, section 7, with the drivers'
//! parameters of section 8 and the flight recorder of section 10); a computer reads `runtime.toml`
//! and `io.toml` at each start. `files_for` gives the files that make the project folder hold the
//! record's settings, so that a program downloaded to a computer runs with the project's resource,
//! tasks and I/O. Every other setting stays as the computer has it, as a chip keeps its
//! `device.toml`: the control endpoint and its token, TLS, web, discovery, mesh, the retain file's
//! path and the services that section 7 does not carry.

use std::fs;
use std::path::Path;

use serde_json::{json, Value as Json};
use toml_edit::{Array, ArrayOfTables, DocumentMut, Item, Table};
use trust_runtime_core::deployment::{Configuration, IoDriver, SafeStateEntry, TaskOverride};
use trust_runtime_core::io_address::IoSize;
use trust_runtime_core::value::{format_user_value, Value};

use super::configuration::from_project;
use super::program_store::{scratch_path, stage_configuration, Payload, PayloadFile, StoreError};
use crate::bundle_template::render_io_drivers;
use crate::config::{edit_runtime_toml_keys, IoDriverConfig, RuntimeTomlKey, RuntimeTomlValue};
use crate::error::RuntimeError;

#[cfg(test)]
#[path = "configuration_apply_tests.rs"]
mod tests;

const RUNTIME_TOML: &str = "runtime.toml";
const IO_TOML: &str = "io.toml";
const NANOS_PER_MILLISECOND: i128 = 1_000_000;

/// The files that give the project folder `project` the configuration `record`: its `runtime.toml`,
/// its `io.toml`, both, or none, in that order.
///
/// - `runtime.toml` takes the record's value at each key that section 7 carries and whose value in
///   the folder differs. A value that the record holds as none, no task overrides, an event
///   capacity of 0 or a flight recorder of 0, removes its key, so that the default applies as it
///   does on a chip. Every other key, table and comment stays as the file has it.
/// - `io.toml` holds the record's drivers, each with its parameters, in their order, and its safe
///   state, when a driver or the safe state differs. A record without a driver leaves the file as
///   it is, since `io.toml` cannot hold none.
/// - A record whose resource name is empty, a section 7 that was not filled, changes neither file.
/// - A file whose settings already equal the record's is not returned. The settings of the folder
///   are what `from_project` reads from it; a folder that does not read into section 7 counts as
///   different.
///
/// Before it returns, the files are written into a scratch folder and read back with the runtime's
/// own loaders, so that the computer runs exactly the record's settings or the install is refused.
///
/// # Errors
///
/// A value that the files cannot hold, such as a duration that is not a whole millisecond, a driver
/// without parameters or a parameter that is null, each with the key and the reason; a file of the
/// folder that cannot be read; or files that do not read back as the record's configuration, which
/// names the first setting that differs.
pub(crate) fn files_for(
    project: &Path,
    record: &Configuration,
) -> Result<Vec<PayloadFile>, StoreError> {
    if record.resource_name.is_empty() {
        return Ok(Vec::new());
    }
    let held = from_project(project).ok();
    let held = held.as_ref();
    let mut files = Vec::new();
    if let Some(text) = runtime_toml(project, held, record)? {
        files.push(PayloadFile {
            path: RUNTIME_TOML.to_string(),
            bytes: text.into_bytes(),
        });
    }
    if let Some(text) = io_toml(held, record)? {
        files.push(PayloadFile {
            path: IO_TOML.to_string(),
            bytes: text.into_bytes(),
        });
    }
    if !files.is_empty() {
        read_back(project, &files, record)?;
    }
    Ok(files)
}

/// A refusal with the reason alone.
fn refused(reason: impl Into<String>) -> StoreError {
    StoreError::Refused(reason.into())
}

/// The reason of a configuration error, without the words that its `Display` adds.
fn reason(error: RuntimeError) -> String {
    match error {
        RuntimeError::InvalidConfig(message) => message.to_string(),
        other => other.to_string(),
    }
}

/// A key of `runtime.toml` that section 7 carries, other than the task overrides.
struct Key {
    /// The dotted name of the key's table, such as `runtime.control`.
    section: &'static str,
    /// The key's name in its table.
    name: &'static str,
    /// The key's value in a configuration: `None` where the configuration holds it as none, so
    /// that the key is absent, or why `runtime.toml` cannot hold the value.
    value: fn(&Configuration) -> Result<Option<Json>, String>,
}

impl Key {
    /// The key as the settings name it, such as `runtime.control.mode`.
    fn path(&self) -> String {
        format!("{}.{}", self.section, self.name)
    }

    fn is(&self, section: &str, name: &str) -> bool {
        self.section == section && self.name == name
    }
}

/// The keys of `runtime.toml` that section 7 carries (specification 34 §11.2), in the order of the
/// specification's list. The task overrides, `[[resource.tasks]]`, are written by `insert_tasks`.
static KEYS: [Key; 15] = [
    Key {
        section: "resource",
        name: "name",
        value: |configuration| Ok(Some(json!(configuration.resource_name.as_str()))),
    },
    Key {
        section: "resource",
        name: "cycle_interval_ms",
        value: |configuration| milliseconds(i128::from(configuration.cycle_interval_nanos)),
    },
    Key {
        section: "runtime.control",
        name: "debug_enabled",
        value: |configuration| Ok(Some(json!(configuration.control_debug_enabled))),
    },
    Key {
        section: "runtime.control",
        name: "start_paused",
        value: |configuration| Ok(Some(json!(configuration.control_start_paused))),
    },
    Key {
        section: "runtime.control",
        name: "mode",
        value: |configuration| Ok(Some(json!(configuration.control_mode.as_str()))),
    },
    Key {
        section: "runtime.log",
        name: "level",
        value: |configuration| Ok(Some(json!(configuration.log_level.as_str()))),
    },
    Key {
        section: "runtime.events",
        name: "capacity",
        value: |configuration| {
            Ok((configuration.event_capacity != 0).then(|| json!(configuration.event_capacity)))
        },
    },
    Key {
        section: "runtime.retain",
        name: "mode",
        value: |configuration| Ok(Some(json!(configuration.retain_mode.as_str()))),
    },
    Key {
        section: "runtime.retain",
        name: "save_interval_ms",
        value: |configuration| {
            milliseconds(i128::from(configuration.retain_save_interval.as_nanos()))
        },
    },
    Key {
        section: "runtime.watchdog",
        name: "enabled",
        value: |configuration| Ok(Some(json!(configuration.watchdog.enabled))),
    },
    Key {
        section: "runtime.watchdog",
        name: "timeout_ms",
        value: |configuration| milliseconds(i128::from(configuration.watchdog.timeout.as_nanos())),
    },
    Key {
        section: "runtime.watchdog",
        name: "action",
        value: |configuration| Ok(Some(json!(configuration.watchdog.action.as_str()))),
    },
    Key {
        section: "runtime.watchdog",
        name: "hang_action",
        value: |configuration| Ok(Some(json!(configuration.watchdog_hang_action.as_str()))),
    },
    Key {
        section: "runtime.fault",
        name: "policy",
        value: |configuration| Ok(Some(json!(configuration.fault_policy.as_str()))),
    },
    Key {
        section: "runtime.trace",
        name: "flight_recorder",
        value: |configuration| {
            Ok((configuration.flight_recorder != 0).then(|| json!(configuration.flight_recorder)))
        },
    },
];

/// The tables of `runtime.toml` whose settings a tool sends beside the record (specification 34 §11.2,
/// `clients` and `sockets`).
const BESIDE_THE_RECORD: [&str; 5] = ["ads", "enip", "opcua_client", "s7", "sockets"];

/// Whether a program that a tool installs brings the setting at `path` of `runtime.toml` to a computer. Every
/// other setting stays as the computer has it (specification 34 §11.2).
#[must_use]
pub fn brought_by_a_download(path: &[&str]) -> bool {
    let of_the_record = |key: &Key| {
        let of_the_key = key.section.split('.').chain([key.name]);
        path.iter().copied().eq(of_the_key)
    };
    match path {
        ["resource", "tasks", ..] => true,
        ["runtime", table, ..] if BESIDE_THE_RECORD.contains(table) => true,
        _ => KEYS.iter().any(of_the_record),
    }
}

/// `nanos` as the whole milliseconds that `runtime.toml` holds in a key such as
/// `cycle_interval_ms`, or why it cannot.
fn whole_milliseconds(nanos: i128) -> Result<i64, String> {
    if nanos < 0 || nanos % NANOS_PER_MILLISECOND != 0 {
        return Err(format!(
            "{nanos} ns is not a whole number of milliseconds, which runtime.toml holds"
        ));
    }
    i64::try_from(nanos / NANOS_PER_MILLISECOND)
        .map_err(|_| format!("{nanos} ns is more than runtime.toml holds"))
}

/// [`whole_milliseconds`] as the value of a key.
fn milliseconds(nanos: i128) -> Result<Option<Json>, String> {
    whole_milliseconds(nanos).map(|milliseconds| Some(json!(milliseconds)))
}

/// `runtime.toml`'s text with the record's value at each key that differs, or `None` when the
/// folder already holds the record's settings there.
fn runtime_toml(
    project: &Path,
    held: Option<&Configuration>,
    record: &Configuration,
) -> Result<Option<String>, StoreError> {
    let mut edit = key_edit(held, record)?;
    let tasks_differ = held.is_none_or(|held| held.task_overrides != record.task_overrides);
    if tasks_differ {
        edit.remove.push(RuntimeTomlKey {
            section: "resource".to_string(),
            key: "tasks".to_string(),
        });
    }
    if edit.set.is_empty() && edit.remove.is_empty() {
        return Ok(None);
    }
    let path = project.join(RUNTIME_TOML);
    let text = fs::read_to_string(&path)
        .map_err(|error| refused(format!("read {}: {error}", path.display())))?;
    let mut text = edit_runtime_toml_keys(&text, &edit.set, &edit.remove)
        .map_err(|error| refused(reason(error)))?;
    if tasks_differ && let Some(tasks) = &record.task_overrides {
        text = insert_tasks(&text, tasks)?;
    }
    Ok(Some(text))
}

/// The keys of `runtime.toml` to set and to remove.
#[derive(Default)]
struct Edit {
    set: Vec<RuntimeTomlValue>,
    remove: Vec<RuntimeTomlKey>,
}

/// What a key is to take from `record`, and whether it differs from the value that the folder
/// holds.
struct Change {
    key: &'static Key,
    value: Option<Json>,
    differs: bool,
}

/// The keys of [`KEYS`] whose value in `held`, the settings of the folder, differs from the
/// record's, as an edit of `runtime.toml`. Without settings of the folder every key differs.
fn key_edit(held: Option<&Configuration>, record: &Configuration) -> Result<Edit, StoreError> {
    let mut changes = Vec::with_capacity(KEYS.len());
    for key in &KEYS {
        let value = (key.value)(record).map_err(|why| refused(format!("{}: {why}", key.path())))?;
        let held_value = held.and_then(|held| (key.value)(held).ok());
        let differs = held_value != Some(value.clone());
        changes.push(Change {
            key,
            value,
            differs,
        });
    }
    // `runtime.control.debug_enabled` is absent when the mode decides it, so a mode that is written
    // takes it along: the record's value is not the default of the new mode.
    let mode_differs = changes
        .iter()
        .any(|change| change.differs && change.key.is("runtime.control", "mode"));
    let mut edit = Edit::default();
    for change in changes {
        let follows_mode = mode_differs && change.key.is("runtime.control", "debug_enabled");
        if !change.differs && !follows_mode {
            continue;
        }
        let (section, key) = (change.key.section.to_string(), change.key.name.to_string());
        match change.value {
            Some(value) => edit.set.push(RuntimeTomlValue {
                section,
                key,
                value,
            }),
            None => edit.remove.push(RuntimeTomlKey { section, key }),
        }
    }
    Ok(edit)
}

/// `text` with `[[resource.tasks]]`, one table for each of `tasks`, after the keys of `[resource]`.
/// No task overrides at all is `tasks = []`, which the record holds as `Some` of none.
fn insert_tasks(text: &str, tasks: &[TaskOverride]) -> Result<String, StoreError> {
    let mut document = text
        .parse::<DocumentMut>()
        .map_err(|error| refused(format!("runtime.toml does not parse: {error}")))?;
    let Some(Item::Table(resource)) = document.get_mut("resource") else {
        return Err(refused(
            "resource.tasks: `resource` is not a table with a [resource] header in runtime.toml",
        ));
    };
    let item = if tasks.is_empty() {
        toml_edit::value(Array::new())
    } else {
        let mut array = ArrayOfTables::new();
        for (index, task) in tasks.iter().enumerate() {
            array.push(task_table(index, task)?);
        }
        Item::ArrayOfTables(array)
    };
    resource.insert("tasks", item);
    Ok(document.to_string())
}

/// One `[[resource.tasks]]` table: `name`, `interval_ms`, `priority`, `single` when the task has
/// one, and `programs`.
fn task_table(index: usize, task: &TaskOverride) -> Result<Table, StoreError> {
    let interval = whole_milliseconds(i128::from(task.interval.as_nanos()))
        .map_err(|why| refused(format!("resource.tasks[{index}].interval_ms: {why}")))?;
    let mut table = Table::new();
    table.insert("name", toml_edit::value(task.name.as_str()));
    table.insert("interval_ms", toml_edit::value(interval));
    table.insert("priority", toml_edit::value(i64::from(task.priority)));
    if let Some(single) = &task.single {
        table.insert("single", toml_edit::value(single.as_str()));
    }
    let mut programs: Array = task
        .programs
        .iter()
        .map(|program| program.as_str())
        .collect();
    programs.fmt();
    table.insert("programs", toml_edit::value(programs));
    Ok(table)
}

/// `io.toml`'s text for the record's drivers and safe state, or `None` when the folder already
/// holds them, or the record has no driver.
fn io_toml(
    held: Option<&Configuration>,
    record: &Configuration,
) -> Result<Option<String>, StoreError> {
    // `io.toml` must name a driver (`io.driver or io.drivers must be set`), so a record without one
    // leaves the computer's own file, which the runtime can start from.
    if record.io_drivers.is_empty() || held.is_some_and(|held| same_io(held, record)) {
        return Ok(None);
    }
    let drivers = record
        .io_drivers
        .iter()
        .map(driver_config)
        .collect::<Result<Vec<_>, _>>()?;
    let safe_state = record
        .safe_state
        .iter()
        .enumerate()
        .map(|(index, entry)| safe_state_text(index, entry))
        .collect::<Result<Vec<_>, _>>()?;
    let text = render_io_drivers(&drivers, &safe_state);
    if text.trim().is_empty() {
        return Err(refused(
            "io.toml: the drivers' parameters have no form in TOML",
        ));
    }
    Ok(Some(text))
}

/// A driver of the record as `io.toml` holds it: its `params` converted from the JSON text of
/// section 8 to a TOML table.
fn driver_config(driver: &IoDriver) -> Result<IoDriverConfig, StoreError> {
    let name = driver.name.as_str();
    let Some(text) = driver.params.as_deref() else {
        return Err(refused(format!(
            "io.toml: the {name} driver has no parameters in the deployment record, which a record \
             of version 1 does not carry"
        )));
    };
    let json: Json = serde_json::from_str(text).map_err(|error| {
        refused(format!(
            "io.toml: the {name} driver's parameters are not JSON: {error}"
        ))
    })?;
    let params = toml_value(&json, name, "")?;
    if !params.is_table() {
        return Err(refused(format!(
            "io.toml: the {name} driver's parameters are not a table"
        )));
    }
    Ok(IoDriverConfig {
        name: driver.name.clone(),
        params,
        enabled: driver.enabled,
    })
}

/// `value`, a part of the JSON text of `driver`'s parameters at `key`, as a TOML value. A date or a
/// time that `io.toml` held is a string in the record (specification 34 §5.1.1, section 8) and stays
/// one. A value that TOML cannot hold is refused with the driver's name and the key.
fn toml_value(value: &Json, driver: &str, key: &str) -> Result<toml::Value, StoreError> {
    let at = || {
        if key.is_empty() {
            String::from("parameters")
        } else {
            format!("parameter {key}")
        }
    };
    Ok(match value {
        Json::Null => {
            return Err(refused(format!(
                "io.toml: the {driver} driver's {} is null, which io.toml cannot hold",
                at()
            )));
        }
        Json::Bool(flag) => toml::Value::Boolean(*flag),
        Json::Number(number) => {
            if let Some(integer) = number.as_i64() {
                toml::Value::Integer(integer)
            } else if let (true, Some(float)) = (number.is_f64(), number.as_f64()) {
                toml::Value::Float(float)
            } else {
                return Err(refused(format!(
                    "io.toml: the {driver} driver's {} is {number}, which is beyond TOML's 64-bit \
                     integers",
                    at()
                )));
            }
        }
        Json::String(text) => toml::Value::String(text.clone()),
        Json::Array(items) => toml::Value::Array(
            items
                .iter()
                .enumerate()
                .map(|(index, item)| toml_value(item, driver, &format!("{key}[{index}]")))
                .collect::<Result<_, _>>()?,
        ),
        Json::Object(fields) => {
            let mut table = toml::Table::new();
            for (name, item) in fields {
                let path = if key.is_empty() {
                    name.clone()
                } else {
                    format!("{key}.{name}")
                };
                table.insert(name.clone(), toml_value(item, driver, &path)?);
            }
            toml::Value::Table(table)
        }
    })
}

/// One safe-state entry as `io.toml` writes it: the address, and the value in the text that
/// `io.toml` reads back at that address to the same value, `TRUE` or `FALSE` for a bit and decimal
/// digits for a byte, word, double word or long word.
fn safe_state_text(index: usize, entry: &SafeStateEntry) -> Result<(String, String), StoreError> {
    let value = match (&entry.value, &entry.address.size) {
        (Value::Bool(true), IoSize::Bit) => String::from("TRUE"),
        (Value::Bool(false), IoSize::Bit) => String::from("FALSE"),
        (Value::Byte(number), IoSize::Byte) => number.to_string(),
        (Value::Word(number), IoSize::Word) => number.to_string(),
        (Value::DWord(number), IoSize::DWord) => number.to_string(),
        (Value::LWord(number), IoSize::LWord) => number.to_string(),
        _ => {
            return Err(refused(format!(
                "io.toml: io.safe_state[{index}] holds {} at {}, which io.toml cannot hold: it \
                 reads a bit as TRUE or FALSE and a byte, word, double word or long word as a \
                 number of that size",
                format_user_value(&entry.value),
                entry.address
            )));
        }
    };
    Ok((entry.address.to_string(), value))
}

/// Whether two configurations have the same drivers and safe state.
fn same_io(first: &Configuration, second: &Configuration) -> bool {
    same_drivers(&first.io_drivers, &second.io_drivers) && first.safe_state == second.safe_state
}

fn same_drivers(first: &[IoDriver], second: &[IoDriver]) -> bool {
    first.len() == second.len()
        && first.iter().zip(second).all(|(first, second)| {
            first.name == second.name
                && first.enabled == second.enabled
                && first.inputs == second.inputs
                && first.outputs == second.outputs
                && same_parameters(first.params.as_deref(), second.params.as_deref())
        })
}

/// Whether two parameter texts are the same parameters: the same JSON value, whatever the order of
/// the keys and the spaces of the text.
fn same_parameters(first: Option<&str>, second: Option<&str>) -> bool {
    match (first, second) {
        (Some(first), Some(second)) => match (
            serde_json::from_str::<Json>(first),
            serde_json::from_str::<Json>(second),
        ) {
            (Ok(first), Ok(second)) => first == second,
            _ => first == second,
        },
        (None, None) => true,
        _ => false,
    }
}

/// Reads `files` back with the runtime's own loaders, in a scratch folder that holds the
/// configuration the project folder will have, and refuses them when they do not give the record's
/// configuration.
fn read_back(
    project: &Path,
    files: &[PayloadFile],
    record: &Configuration,
) -> Result<(), StoreError> {
    let scratch = scratch_path(
        &std::env::temp_dir().join("trust-program-store"),
        "configuration",
    );
    let result = read_back_in(&scratch, project, files, record);
    let _ = fs::remove_dir_all(&scratch);
    result
}

fn read_back_in(
    scratch: &Path,
    project: &Path,
    files: &[PayloadFile],
    record: &Configuration,
) -> Result<(), StoreError> {
    let payload = Payload {
        files: files.to_vec(),
        ..Payload::default()
    };
    stage_configuration(scratch, project, &payload)?;
    let read = from_project(scratch).map_err(|error| {
        refused(format!(
            "the project's configuration does not read back from the files that carry it: \
             {}",
            reason(error)
        ))
    })?;
    match first_difference(&read, record) {
        None => Ok(()),
        Some(setting) => Err(refused(format!(
            "{setting}: the files that carry the project's configuration read back with another \
             value than the record's"
        ))),
    }
}

/// The first setting, by its name in the files, in which `read` differs from `record`. The drivers
/// and the safe state are compared only for a record that has a driver, the only one that writes
/// them.
fn first_difference(read: &Configuration, record: &Configuration) -> Option<&'static str> {
    let io = record.io_drivers.is_empty() || same_io(read, record);
    let settings = [
        ("resource.name", read.resource_name == record.resource_name),
        (
            "resource.cycle_interval_ms",
            read.cycle_interval_nanos == record.cycle_interval_nanos,
        ),
        (
            "runtime.control.debug_enabled",
            read.control_debug_enabled == record.control_debug_enabled,
        ),
        (
            "runtime.control.start_paused",
            read.control_start_paused == record.control_start_paused,
        ),
        (
            "runtime.control.mode",
            read.control_mode == record.control_mode,
        ),
        ("runtime.log.level", read.log_level == record.log_level),
        (
            "runtime.events.capacity",
            read.event_capacity == record.event_capacity,
        ),
        (
            "runtime.retain.mode",
            read.retain_mode == record.retain_mode,
        ),
        (
            "runtime.retain.save_interval_ms",
            read.retain_save_interval == record.retain_save_interval,
        ),
        (
            "runtime.watchdog.enabled",
            read.watchdog.enabled == record.watchdog.enabled,
        ),
        (
            "runtime.watchdog.timeout_ms",
            read.watchdog.timeout == record.watchdog.timeout,
        ),
        (
            "runtime.watchdog.action",
            read.watchdog.action == record.watchdog.action,
        ),
        (
            "runtime.watchdog.hang_action",
            read.watchdog_hang_action == record.watchdog_hang_action,
        ),
        (
            "runtime.fault.policy",
            read.fault_policy == record.fault_policy,
        ),
        (
            "resource.tasks",
            read.task_overrides == record.task_overrides,
        ),
        (
            "runtime.trace.flight_recorder",
            read.flight_recorder == record.flight_recorder,
        ),
        ("io.drivers and io.safe_state", io),
    ];
    settings
        .into_iter()
        .find(|(_, same)| !same)
        .map(|(setting, _)| setting)
}
