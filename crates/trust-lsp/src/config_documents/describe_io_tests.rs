//! The hover of a key in `io.toml` (specification 25 §12.2): its full name, the kind of value it
//! takes, whether the file must give it, and its description. Each expected text is the runtime's
//! description of the setting, written out by hand from the field that it reads the setting into;
//! each kind and requirement follows from that field's type.

use std::sync::LazyLock;

use serde_json::Value;

use super::{describe, describe_below, full_name};

static SCHEMA: LazyLock<Value> = LazyLock::new(trust_runtime::config::io_toml_schema);

fn names(path: &[&str]) -> Vec<String> {
    path.iter().map(|part| (*part).to_owned()).collect()
}

/// A hover as its reader sees it: its paragraphs, each with its line breaks read as spaces, as
/// Markdown shows them.
fn paragraphs(hover: String) -> Vec<String> {
    hover
        .split("\n\n")
        .map(|paragraph| paragraph.split('\n').collect::<Vec<_>>().join(" "))
        .collect()
}

/// The hover of `path` in `io.toml`.
fn hover(path: &[&str]) -> Option<Vec<String>> {
    describe(&SCHEMA, &names(path)).map(paragraphs)
}

fn shows(lines: &[&str]) -> Option<Vec<String>> {
    Some(lines.iter().map(|line| (*line).to_owned()).collect())
}

/// `[io]` must be in the file, and each of its two forms is described: the single driver with its
/// `params`, and the list of drivers. A driver's `params` is a section, although the file leaves
/// its keys to the driver. Wrong behaviour caught: `params` without a hover, or called a table of
/// names, because `io.toml`'s description does not list the keys inside it.
#[test]
fn the_io_section_and_both_of_its_forms_are_described() {
    assert_eq!(
        hover(&["io"]),
        shows(&[
            "**`io`** · section · required",
            "The project's I/O: the drivers that connect the program's inputs and outputs to \
             devices, and the safe values of outputs.",
        ])
    );
    assert_eq!(
        hover(&["io", "driver"]),
        shows(&[
            "**`io.driver`** · text · optional",
            "The project's one driver, in the single-driver form: its name, or another name of it, \
             such as `simulated`, `loopback`, `gpio`, `modbus-tcp` or `mqtt`; `none` runs the \
             project without a driver. Not together with `drivers`. Absent: the drivers come from \
             `drivers`.",
        ])
    );
    assert_eq!(
        hover(&["io", "params"]),
        shows(&[
            "**`io.params`** · section · optional",
            "The settings of `driver`, as a table. Which settings it takes depends on the driver. \
             Only with `driver`. Absent: an empty table.",
        ])
    );
    assert_eq!(
        hover(&["io", "drivers"]),
        shows(&[
            "**`io.drivers`** · list of sections · optional",
            "The project's drivers, in the multi-driver form: one entry for each, with its \
             `name`, its `params` and, optionally, `enabled`. Not together with `driver` or \
             `params`. Absent: the driver comes from `driver`.",
        ])
    );
}

/// The settings of an entry of `[[io.drivers]]` are named below the list, and the entry's name
/// has a hover under both of the keys that the runtime reads it by, `name` and `driver`. Wrong
/// behaviour caught: `driver = "mqtt"` in an entry, which the runtime accepts, left without a
/// hover as if the file did not accept it, or `enabled` called required.
#[test]
fn an_entry_of_the_drivers_is_described_also_under_its_names_other_key() {
    assert_eq!(
        hover(&["io", "drivers", "name"]),
        shows(&[
            "**`io.drivers[].name`** · text · required",
            "The driver's name, or another name of it, such as `modbus-tcp`, `mqtt` or `gpio`. \
             Must not be empty. Also written `driver`.",
        ])
    );
    assert_eq!(
        hover(&["io", "drivers", "driver"]),
        shows(&[
            "**`io.drivers[].driver`** · text · optional",
            "The driver's name, written as `driver`, which the runtime reads as `name`. An entry \
             gives one of the two.",
        ])
    );
    assert_eq!(
        hover(&["io", "drivers", "enabled"]),
        shows(&[
            "**`io.drivers[].enabled`** · `true` or `false` · optional",
            "Whether the runtime starts the driver. With `false` the entry stays in the file, but \
             the runtime does not start the driver, and neither its start nor `trust-runtime \
             validate` checks the driver's settings. Absent: `true`.",
        ])
    );
    assert_eq!(
        hover(&["io", "drivers", "params"]),
        shows(&[
            "**`io.drivers[].params`** · section · optional",
            "The driver's settings, as a table. Which settings it takes depends on the driver. \
             Absent: an empty table.",
        ])
    );
}

/// A safe-state entry must give the output's address and its value, both as text. Wrong behaviour
/// caught: a safe-state entry whose value is shown as optional, so that the user leaves it out and
/// the file is refused.
#[test]
fn a_safe_state_entry_gives_the_output_and_its_value() {
    assert_eq!(
        hover(&["io", "safe_state"]),
        shows(&[
            "**`io.safe_state`** · list of sections · optional",
            "The outputs that the runtime drives to a safe value when the watchdog halts the \
             resource, and when a fault halts it under the fault policy `safe_halt`: each entry \
             gives an output's `address` and its `value`. Absent: none.",
        ])
    );
    assert_eq!(
        hover(&["io", "safe_state", "address"]),
        shows(&[
            "**`io.safe_state[].address`** · text · required",
            "The address of the output, such as `%QX0.0` for a bit or `%QW2` for a word.",
        ])
    );
    assert_eq!(
        hover(&["io", "safe_state", "value"]),
        shows(&[
            "**`io.safe_state[].value`** · text · required",
            "The output's safe value, as text: `TRUE` or `FALSE` (or `1` or `0`) for a bit; for a \
             byte, word, double word or long word, a whole number that fits it, such as `0` to \
             `255` for a byte, in decimal or in hexadecimal after `0x`.",
        ])
    );
}

/// The keys inside a driver's `params` are the driver's own, which `io.toml`'s description does
/// not list, and a key that `io.toml` does not accept has no hover either. Wrong behaviour caught:
/// a driver's setting described as if it were the table around it, or a misspelt key described.
#[test]
fn a_key_that_io_toml_does_not_list_has_no_hover() {
    assert_eq!(hover(&["io", "params", "address"]), None);
    assert_eq!(hover(&["io", "drivers", "params", "unit_id"]), None);
    assert_eq!(hover(&["io", "safe_state", "line"]), None);
    assert_eq!(hover(&["io", "drivr"]), None);
    assert_eq!(hover(&["runtime"]), None);
}

/// A driver's setting is named below the `params` that holds it, as the hover names `params`, and
/// described by the driver: the Modbus/TCP driver's `unit_id` in an entry of the drivers, its
/// `address` in the single-driver form, and a point's `scale` and `offset` below their list, each
/// with the scaling of its direction. Wrong behaviour caught: a driver's setting named as if it
/// stood at the file's root, a point's setting without the `[]` of its list, or an output point
/// described with the input's scaling.
#[test]
fn a_drivers_setting_is_named_below_its_params_and_described_by_the_driver() {
    let modbus = trust_runtime::config::io_driver_settings_schema("modbus-tcp")
        .expect("the Modbus/TCP driver's settings");
    assert_eq!(
        full_name(&SCHEMA, &names(&["io", "drivers", "params"])).as_deref(),
        Some("io.drivers[].params")
    );
    assert_eq!(
        full_name(&SCHEMA, &names(&["io", "params"])).as_deref(),
        Some("io.params")
    );
    let below =
        |path: &[&str], parent: &str| describe_below(&modbus, &names(path), parent).map(paragraphs);
    assert_eq!(
        below(&["unit_id"], "io.drivers[].params"),
        shows(&[
            "**`io.drivers[].params.unit_id`** · whole number · optional",
            "The unit identifier that every request carries, 0 to 255. Absent: 1.",
        ])
    );
    assert_eq!(
        below(&["address"], "io.params"),
        shows(&[
            "**`io.params.address`** · text · required",
            "The Modbus TCP server's IP address and port: an IPv4 address such as \
             `192.168.1.10:502`, or an IPv6 address in brackets such as `[fd00::10]:502`. The \
             port is 1 to 65535; 502 is the port of Modbus.",
        ])
    );
    assert_eq!(
        below(&["input_points", "scale"], "io.params"),
        shows(&[
            "**`io.params.input_points[].scale`** · number · optional",
            "The factor of the point's value: the image holds the device's value × `scale` + \
             `offset`. Finite and not 0, and not for a `bool` point. Absent: 1.",
        ])
    );
    assert_eq!(
        below(&["output_points", "offset"], "io.drivers[].params"),
        shows(&[
            "**`io.drivers[].params.output_points[].offset`** · number · optional",
            "The offset of the point's value: the device gets (the image's value − `offset`) / \
             `scale`. Finite, and not for a `bool` point. Absent: 0.",
        ])
    );
    assert_eq!(below(&["unit"], "io.params"), None);
}
