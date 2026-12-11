//! The description of the `ethercat` driver's settings (specification 14 §6.6.12; specification
//! 25 §12.2) against the keys and the rules of specification 11 §6.5, which the driver takes.

use std::time::Duration;

use serde_json::Value;

use super::super::{EthercatConfig, EthercatIoDriver, KEYS, MODULE_KEYS};
use crate::error::RuntimeError;
use trust_runtime_services::io_drivers::ON_ERROR;

use crate::config::choices::{one_of, tie_mismatch};
use crate::io::{IoDriver, IoDriverErrorPolicy};

/// The keys of the table that `schema` describes and those that it requires, each sorted.
fn keys_and_required(schema: &Value) -> (Vec<&str>, Vec<&str>) {
    let mut keys: Vec<&str> = schema["properties"]
        .as_object()
        .map(|properties| properties.keys().map(String::as_str).collect())
        .unwrap_or_default();
    keys.sort_unstable();
    let mut required: Vec<&str> = schema["required"]
        .as_array()
        .map(|names| names.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    required.sort_unstable();
    (keys, required)
}

/// `keys`, sorted.
fn sorted<'k>(keys: &[&'k str]) -> Vec<&'k str> {
    let mut keys = keys.to_vec();
    keys.sort_unstable();
    keys
}

/// The driver's reading of the `params` table `text`, written as TOML.
fn parsed(text: &str) -> Result<EthercatConfig, RuntimeError> {
    EthercatConfig::from_params(&toml::from_str(text).expect("a TOML table"))
}

/// The schema of the setting `key` of the table, or of a module where `module` is set.
fn setting<'s>(schema: &'s Value, module: bool, key: &str) -> &'s Value {
    let table = if module {
        &schema["properties"]["modules"]["items"]
    } else {
        schema
    };
    &table["properties"][key]
}

/// The description of the setting `key`, as [`setting`] finds it.
fn described(schema: &Value, module: bool, key: &str) -> String {
    setting(schema, module, key)["description"]
        .as_str()
        .unwrap_or_else(|| panic!("{key} has no description"))
        .to_owned()
}

/// The model, slot and channels of each module that the driver takes, in order.
fn chain(config: &EthercatConfig) -> Vec<(&str, u16, u16)> {
    config
        .modules
        .iter()
        .map(|module| (module.model.as_str(), module.slot, module.channels))
        .collect()
}

/// The schema describes the keys that specification 11 §6.5 gives the table and a module, which
/// are the keys that the driver takes: `adapter`, `timeout_ms`, `cycle_warn_ms`, `on_error`,
/// `modules`, the simulated bus's `mock_inputs`, `mock_latency_ms`, `mock_fail_read` and
/// `mock_fail_write`, and the `selected_channels` of Devices & Connections; a module's `model`,
/// `slot` and `channels`. Wrong behaviour caught: a key that the driver takes without a hover, or
/// a described key that the driver refuses as unknown.
#[test]
fn the_schema_describes_the_keys_that_the_driver_takes() {
    let schema = EthercatIoDriver::settings_schema();
    let table = [
        "adapter",
        "cycle_warn_ms",
        "mock_fail_read",
        "mock_fail_write",
        "mock_inputs",
        "mock_latency_ms",
        "modules",
        "on_error",
        "selected_channels",
        "timeout_ms",
    ];
    let module = ["channels", "model", "slot"];
    let modules = &schema["properties"]["modules"]["items"];
    let tables: [(&str, &Value, &[&str], &[&str]); 2] = [
        ("the table", &schema, &KEYS, &table),
        ("a module", modules, &MODULE_KEYS, &module),
    ];
    for (what, described, taken, expected) in tables {
        assert_eq!(
            keys_and_required(described).0,
            expected,
            "{what} as described"
        );
        assert_eq!(sorted(taken), expected, "{what} as the driver takes it");
    }
}

/// The schema requires what the driver refuses a table without (specification 11 §6.5): nothing
/// at the root, and a module's `model`. Wrong behaviour caught: a key called optional that the
/// driver needs, or one called required that the driver does without.
#[test]
fn the_schema_requires_the_keys_that_the_driver_needs() {
    let schema = EthercatIoDriver::settings_schema();
    assert!(keys_and_required(&schema).1.is_empty());
    let modules = &schema["properties"]["modules"]["items"];
    assert_eq!(keys_and_required(modules).1, ["model"]);
    assert!(parsed("").is_ok(), "a table without keys");
    assert!(
        parsed("[[modules]]\nmodel = \"EL2008\"\n").is_ok(),
        "a module with its model"
    );
    let refused = parsed("[[modules]]\nslot = 0\n")
        .map(|_| ())
        .expect_err("no model");
    assert!(refused.to_string().contains("model"), "{refused}");
}

/// Each of the thirteen settings has a description for the user, which names no specification,
/// checklist or section. Wrong behaviour caught: a hover without words, or one that sends the user
/// to an internal document.
#[test]
fn every_setting_has_a_description_for_the_user() {
    let schema = EthercatIoDriver::settings_schema();
    let settings: Vec<(bool, &str)> = KEYS
        .iter()
        .map(|key| (false, *key))
        .chain(MODULE_KEYS.iter().map(|key| (true, *key)))
        .collect();
    assert_eq!(settings.len(), 10 + 3);
    for (module, key) in settings {
        let text = described(&schema, module, key);
        assert!(!text.trim().is_empty(), "{key} has no description");
        for word in ["specification", "checklist", "§"] {
            assert!(!text.contains(word), "{key} names {word}: {text}");
        }
    }
}

/// Each "Absent: …" of a description is the driver's default for a table that gives only what it
/// must (specification 11 §6.5): the simulated bus, 250 ms and 5 ms, `fault`, the chain of an
/// `EK1100`, an `EL1008` and an `EL2008` in slots 0 to 2, no frames, no latency and no failures;
/// and a module in its place in the list, with 1 channel for the coupler and 8 for a terminal.
/// Wrong behaviour caught: a description that states another default than the driver applies.
#[test]
fn each_default_that_a_description_states_is_the_drivers() {
    let schema = EthercatIoDriver::settings_schema();
    let config = parsed("").expect("a table without keys");
    assert_eq!(config.adapter.as_str(), "mock");
    assert_eq!(config.timeout, Duration::from_millis(250));
    assert_eq!(config.cycle_warn, Duration::from_millis(5));
    assert_eq!(config.on_error, IoDriverErrorPolicy::Fault);
    assert_eq!(
        chain(&config),
        [("EK1100", 0, 1), ("EL1008", 1, 8), ("EL2008", 2, 8)]
    );
    assert!(config.mock_inputs.is_empty());
    assert_eq!(config.mock_latency, Duration::ZERO);
    assert_eq!(
        (config.mock_fail_read, config.mock_fail_write),
        (false, false)
    );
    let config = parsed("[[modules]]\nmodel = \"EK1100\"\n[[modules]]\nmodel = \"EL1004\"\n")
        .expect("modules with only their models");
    assert_eq!(chain(&config), [("EK1100", 0, 1), ("EL1004", 1, 8)]);
    for (module, key, absent) in [
        (false, "adapter", "Absent: `mock`."),
        (false, "timeout_ms", "Absent: `250`."),
        (false, "cycle_warn_ms", "Absent: `5`."),
        (false, "on_error", "Absent: `fault`."),
        (
            false,
            "modules",
            "Absent: an `EK1100`, an `EL1008` and an `EL2008` in slots 0, 1 and 2.",
        ),
        (
            false,
            "mock_inputs",
            "Absent: none, and every input reads 0.",
        ),
        (false, "mock_latency_ms", "Absent: `0`."),
        (false, "mock_fail_read", "Absent: `false`."),
        (false, "mock_fail_write", "Absent: `false`."),
        (false, "selected_channels", "Absent: none."),
        (
            true,
            "slot",
            "Absent: the module's place in `modules`, counted from 0.",
        ),
        (
            true,
            "channels",
            "Absent: 1 for the coupler and 8 for a terminal.",
        ),
    ] {
        assert!(described(&schema, module, key).ends_with(absent), "{key}");
    }
}

/// Each word and bound that a description names is the driver's (specification 11 §6.5): the
/// policies that the hover lists, which the driver also reads in capitals with spaces around them;
/// `mock` in any case for the simulated bus; 0 read as 1 for both times and for a module's
/// channels; the coupler's single channel; a slot from 0 to 65535; the models `EK1100`, `EL1…` and
/// `EL2…` in any case. Wrong behaviour caught: a description that names a word the driver refuses
/// or a bound it does not keep.
#[test]
fn each_word_and_bound_that_a_description_names_is_the_drivers() {
    let schema = EthercatIoDriver::settings_schema();
    assert_eq!(
        setting(&schema, false, "on_error")["oneOf"],
        one_of(&ON_ERROR)
    );
    let _ = |policy: IoDriverErrorPolicy| match policy {
        IoDriverErrorPolicy::Fault | IoDriverErrorPolicy::Warn | IoDriverErrorPolicy::Ignore => (),
    };
    let policies = [
        IoDriverErrorPolicy::Fault,
        IoDriverErrorPolicy::Warn,
        IoDriverErrorPolicy::Ignore,
    ];
    let forms: [fn(&str) -> String; 2] = [str::to_owned, |text| {
        format!(" {} ", text.to_ascii_uppercase())
    }];
    for written in forms {
        let policy = |text: &str| {
            parsed(&format!("on_error = \"{}\"", written(text))).map(|config| config.on_error)
        };
        assert_eq!(tie_mismatch(&ON_ERROR, policy, &policies), None);
    }
    assert!(described(&schema, false, "adapter").contains("`mock` in any case"));
    let mut driver = EthercatIoDriver::from_params(
        &toml::from_str("adapter = \"MOCK\"\nmock_inputs = [\"05\"]\n").expect("a TOML table"),
    )
    .expect("the simulated bus");
    let mut inputs = [0_u8; 1];
    driver
        .read_inputs(&mut inputs)
        .expect("a read of the simulated bus");
    assert_eq!(inputs, [0x05]);
    for key in ["timeout_ms", "cycle_warn_ms"] {
        assert!(
            described(&schema, false, key).contains("0 is read as 1"),
            "{key}"
        );
    }
    let config = parsed("timeout_ms = 0\ncycle_warn_ms = 0\n").expect("times of 0");
    assert_eq!(
        (config.timeout, config.cycle_warn),
        (Duration::from_millis(1), Duration::from_millis(1))
    );
    let channels = described(&schema, true, "channels");
    assert!(channels.contains("0 to 65535, with 0 read as 1, and exactly 1 for the coupler"));
    let config = parsed("[[modules]]\nmodel = \"EL1008\"\nchannels = 0\n").expect("0 channels");
    assert_eq!(chain(&config), [("EL1008", 0, 1)]);
    assert!(parsed("[[modules]]\nmodel = \"EK1100\"\nchannels = 2\n").is_err());
    assert!(described(&schema, true, "slot").contains("0 to 65535"));
    assert!(parsed("[[modules]]\nmodel = \"EL2008\"\nslot = 65535\n").is_ok());
    assert!(parsed("[[modules]]\nmodel = \"EL2008\"\nslot = 65536\n").is_err());
    let model = described(&schema, true, "model");
    for word in ["`EK1100`", "`EL1`", "`EL2`", "in any case"] {
        assert!(model.contains(word), "{word}");
    }
    let config = parsed("[[modules]]\nmodel = \"el1008\"\n").expect("a model in lower case");
    assert_eq!(
        (chain(&config), config.expected_input_bytes),
        (vec![("EL1008", 0, 8)], 1)
    );
    assert!(parsed("[[modules]]\nmodel = \"EL3102\"\n").is_err());
}

/// Each setting is described with the kind of value that the driver reads (specification 11
/// §6.5): text for the adapter, `on_error` and a module's model; a whole number for the times, the
/// simulated latency and a module's slot and channels; `true` or `false` for the simulated
/// failures; a list of texts for `mock_inputs` and `selected_channels`, and a list for `modules`.
/// Wrong behaviour caught: a hover that offers a kind of value that the driver refuses, such as
/// text for `timeout_ms`, or one value for a list.
#[test]
fn each_setting_has_the_kind_of_value_that_the_driver_reads() {
    let schema = EthercatIoDriver::settings_schema();
    let kinds = [
        (false, "adapter", "string"),
        (false, "timeout_ms", "integer"),
        (false, "cycle_warn_ms", "integer"),
        (false, "on_error", "string"),
        (false, "modules", "array"),
        (false, "mock_inputs", "array"),
        (false, "mock_latency_ms", "integer"),
        (false, "mock_fail_read", "boolean"),
        (false, "mock_fail_write", "boolean"),
        (false, "selected_channels", "array"),
        (true, "model", "string"),
        (true, "slot", "integer"),
        (true, "channels", "integer"),
    ];
    for (module, key, kind) in kinds {
        assert_eq!(setting(&schema, module, key)["type"], kind, "{key}");
    }
    for key in ["mock_inputs", "selected_channels"] {
        assert_eq!(
            setting(&schema, false, key)["items"]["type"],
            "string",
            "{key}"
        );
    }
}
