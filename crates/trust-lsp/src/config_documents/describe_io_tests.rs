//! The hover of a key in `io.toml` (specification 25 §12.2), in the layout that it gives: its full
//! name, the kind of value it takes, whether the file must give it, and its description without its
//! default; the values of a setting of fixed choices, each with what it means; the settings of a
//! section, one line each; and the default on a line of its own. Each expected text is the
//! runtime's description of the setting, written out by hand from the field that it reads the
//! setting into, and each value's meaning from the list of the setting's values beside its check;
//! each kind and requirement follows from that field's type.

use std::sync::LazyLock;

use serde_json::Value;

use super::{as_read, describe, describe_below, full_name};

static SCHEMA: LazyLock<Value> = LazyLock::new(trust_runtime::config::io_toml_schema);

fn names(path: &[&str]) -> Vec<String> {
    path.iter().map(|part| (*part).to_owned()).collect()
}

/// A hover as its reader sees it ([`as_read`]).
fn paragraphs(hover: String) -> Vec<String> {
    as_read(&hover)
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
/// its keys to the driver, so its hover lists no settings; `[io]` lists its own, and `driver` and
/// `name` list the drivers. Wrong behaviour caught: `params` without a hover, or called a table of
/// names, because `io.toml`'s description does not list the keys inside it.
#[test]
fn the_io_section_and_both_of_its_forms_are_described() {
    assert_eq!(
        hover(&["io"]),
        shows(&[
            "**`io`** · section · required",
            "The project's I/O: the drivers that connect the program's inputs and outputs to \
             devices, and the safe values of outputs.",
            "**Settings**",
            "- **`driver`** · text: `\"analog\"`, `\"can\"`, `\"counter\"`, `\"ethercat\"`, \
             `\"gpio\"`, `\"loopback\"`, `\"modbus-tcp\"`, `\"mqtt\"`, `\"pwm\"`, `\"simulated\"` \
             or `\"none\"`. Default: the drivers come from `drivers`.",
            "- **`drivers`** · list of sections: The project's drivers, in the multi-driver form: \
             one entry for each, with its `name`, its `params` and, optionally, `enabled`. \
             Default: the driver comes from `driver`.",
            "- **`params`** · section: The settings of `driver`, as a table. Default: an empty \
             table.",
            "- **`safe_state`** · list of sections: The outputs that the runtime drives to a safe \
             value when the watchdog halts the resource, and when a fault halts it under the fault \
             policy `safe_halt`: each entry gives an output's `address` and its `value`. Default: \
             none.",
        ])
    );
    assert_eq!(
        hover(&["io", "driver"]),
        shows(&[
            "**`io.driver`** · text · optional",
            "The project's one driver, in the single-driver form, by its name or another name of \
             it. The case does not matter. Not together with `drivers`.",
            "**Values**",
            "- **`\"analog\"`**: Analog inputs and outputs in millivolts: a chip's ADC, or Linux \
             IIO.",
            "- **`\"can\"`**: CAN frames to and from the process image: a chip's CAN controller, \
             or Linux SocketCAN.",
            "- **`\"counter\"`**: Pulse and encoder counters: a chip's counters, or the Linux \
             counter subsystem.",
            "- **`\"ethercat\"`**: An EtherCAT master, or its mock adapter. Also written \
             `ether-cat` or `ecat`.",
            "- **`\"gpio\"`**: The GPIO lines of the computer or the chip.",
            "- **`\"loopback\"`**: Feeds the outputs back into the inputs, without a device.",
            "- **`\"modbus-tcp\"`**: A Modbus TCP client. Also written `modbus_tcp`.",
            "- **`\"mqtt\"`**: Values to and from the topics of an MQTT broker. Also written \
             `mqtt-tcp`.",
            "- **`\"pwm\"`**: PWM outputs, with a duty in hundredths of a percent: a chip's PWM, \
             or Linux sysfs PWM.",
            "- **`\"simulated\"`**: No hardware: the runtime runs without physical I/O. Also \
             written `sim` or `noop`.",
            "- **`\"none\"`**: No driver: the project runs without one.",
            "**Default:** the drivers come from `drivers`.",
        ])
    );
    assert_eq!(
        hover(&["io", "params"]),
        shows(&[
            "**`io.params`** · section · optional",
            "The settings of `driver`, as a table. Which settings it takes depends on the driver. \
             Only with `driver`.",
            "**Default:** an empty table.",
        ])
    );
    assert_eq!(
        hover(&["io", "drivers"]),
        shows(&[
            "**`io.drivers`** · list of sections · optional",
            "The project's drivers, in the multi-driver form: one entry for each, with its `name`, \
             its `params` and, optionally, `enabled`. Not together with `driver` or `params`.",
            "**Settings of each entry**",
            "- **`driver`** · text: `\"analog\"`, `\"can\"`, `\"counter\"`, `\"ethercat\"`, \
             `\"gpio\"`, `\"loopback\"`, `\"modbus-tcp\"`, `\"mqtt\"`, `\"pwm\"` or \
             `\"simulated\"`.",
            "- **`enabled`** · `true` or `false`: Whether the runtime starts the driver. Default: \
             `true`.",
            "- **`name`** · text · required: `\"analog\"`, `\"can\"`, `\"counter\"`, \
             `\"ethercat\"`, `\"gpio\"`, `\"loopback\"`, `\"modbus-tcp\"`, `\"mqtt\"`, `\"pwm\"` \
             or `\"simulated\"`.",
            "- **`params`** · section: The driver's settings, as a table. Default: an empty table.",
            "**Default:** the driver comes from `driver`.",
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
            "The driver's name, or another name of it. The case does not matter. Must not be \
             empty. Also written `driver`.",
            "**Values**",
            "- **`\"analog\"`**: Analog inputs and outputs in millivolts: a chip's ADC, or Linux \
             IIO.",
            "- **`\"can\"`**: CAN frames to and from the process image: a chip's CAN controller, \
             or Linux SocketCAN.",
            "- **`\"counter\"`**: Pulse and encoder counters: a chip's counters, or the Linux \
             counter subsystem.",
            "- **`\"ethercat\"`**: An EtherCAT master, or its mock adapter. Also written \
             `ether-cat` or `ecat`.",
            "- **`\"gpio\"`**: The GPIO lines of the computer or the chip.",
            "- **`\"loopback\"`**: Feeds the outputs back into the inputs, without a device.",
            "- **`\"modbus-tcp\"`**: A Modbus TCP client. Also written `modbus_tcp`.",
            "- **`\"mqtt\"`**: Values to and from the topics of an MQTT broker. Also written \
             `mqtt-tcp`.",
            "- **`\"pwm\"`**: PWM outputs, with a duty in hundredths of a percent: a chip's PWM, \
             or Linux sysfs PWM.",
            "- **`\"simulated\"`**: No hardware: the runtime runs without physical I/O. Also \
             written `sim` or `noop`.",
        ])
    );
    assert_eq!(
        hover(&["io", "drivers", "driver"]),
        shows(&[
            "**`io.drivers[].driver`** · text · optional",
            "The driver's name, written as `driver`, which the runtime reads as `name`. An entry \
             gives one of the two.",
            "**Values**",
            "- **`\"analog\"`**: Analog inputs and outputs in millivolts: a chip's ADC, or Linux \
             IIO.",
            "- **`\"can\"`**: CAN frames to and from the process image: a chip's CAN controller, \
             or Linux SocketCAN.",
            "- **`\"counter\"`**: Pulse and encoder counters: a chip's counters, or the Linux \
             counter subsystem.",
            "- **`\"ethercat\"`**: An EtherCAT master, or its mock adapter. Also written \
             `ether-cat` or `ecat`.",
            "- **`\"gpio\"`**: The GPIO lines of the computer or the chip.",
            "- **`\"loopback\"`**: Feeds the outputs back into the inputs, without a device.",
            "- **`\"modbus-tcp\"`**: A Modbus TCP client. Also written `modbus_tcp`.",
            "- **`\"mqtt\"`**: Values to and from the topics of an MQTT broker. Also written \
             `mqtt-tcp`.",
            "- **`\"pwm\"`**: PWM outputs, with a duty in hundredths of a percent: a chip's PWM, \
             or Linux sysfs PWM.",
            "- **`\"simulated\"`**: No hardware: the runtime runs without physical I/O. Also \
             written `sim` or `noop`.",
        ])
    );
    assert_eq!(
        hover(&["io", "drivers", "enabled"]),
        shows(&[
            "**`io.drivers[].enabled`** · `true` or `false` · optional",
            "Whether the runtime starts the driver. With `false` the entry stays in the file, but \
             the runtime does not start the driver, and neither its start nor `trust-runtime \
             validate` checks the driver's settings.",
            "**Default:** `true`",
        ])
    );
    assert_eq!(
        hover(&["io", "drivers", "params"]),
        shows(&[
            "**`io.drivers[].params`** · section · optional",
            "The driver's settings, as a table. Which settings it takes depends on the driver.",
            "**Default:** an empty table.",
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
             gives an output's `address` and its `value`.",
            "**Settings of each entry**",
            "- **`address`** · text · required: The address of the output, such as `%QX0.0` for a \
             bit or `%QW2` for a word.",
            "- **`value`** · text · required: The output's safe value, as text: `TRUE` or `FALSE` \
             (or `1` or `0`) for a bit; for a byte, word, double word or long word, a whole number \
             that fits it, such as `0` to `255` for a byte, in decimal or in hexadecimal after \
             `0x`.",
            "**Default:** none.",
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
            "The unit identifier that every request carries, 0 to 255.",
            "**Default:** `1`",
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
             `offset`. Finite and not 0, and not for a `bool` point.",
            "**Default:** `1`",
        ])
    );
    assert_eq!(
        below(&["output_points", "offset"], "io.drivers[].params"),
        shows(&[
            "**`io.drivers[].params.output_points[].offset`** · number · optional",
            "The offset of the point's value: the device gets (the image's value − `offset`) / \
             `scale`. Finite, and not for a `bool` point.",
            "**Default:** `0`",
        ])
    );
    assert_eq!(below(&["unit"], "io.params"), None);
}

/// The MQTT driver's settings are named and described as Modbus/TCP's are, also those of a table
/// inside `params` and of a list's entries: `sparkplug`, a section, and its `group_id`, which a
/// file that has the table must give; a mapping's `direction`, which a mapping must give; and
/// `tls_alpn`, a list of texts. Wrong behaviour caught: a setting of the `sparkplug` table
/// without a hover or named without its table, a mapping's setting without the `[]` of its list,
/// or `group_id` called optional although the driver refuses a profile without it.
#[test]
fn an_mqtt_drivers_tables_and_lists_are_named_below_their_params() {
    let mqtt = trust_runtime::config::io_driver_settings_schema("mqtt")
        .expect("the MQTT driver's settings");
    let below =
        |path: &[&str], parent: &str| describe_below(&mqtt, &names(path), parent).map(paragraphs);
    assert_eq!(
        below(&["sparkplug"], "io.params"),
        shows(&[
            "**`io.params.sparkplug`** · section · optional",
            "The Sparkplug B edge node profile: the driver is an edge node whose metrics are its \
             output points. It needs at least one output point and no input points.",
            "**Settings**",
            "- **`birth_death_seq`** · whole number: The `bdSeq` of the first connection, 0 to \
             255; each later connection takes the next, and 0 after 255. Default: `0`.",
            "- **`edge_node_id`** · text · required: The edge node's identifier in its group: not \
             empty, without `/`, `+`, `#` and control characters.",
            "- **`enabled`** · `true` or `false`: Whether the profile is on; with `false` the \
             table stays in the file, but the driver is no edge node, and the table needs neither \
             `group_id` nor `edge_node_id`. Default: `true`.",
            "- **`group_id`** · text · required: The Sparkplug group of the edge node: not empty, \
             without `/`, `+`, `#` and control characters.",
            "- **`namespace`** · text: `\"spBv1.0\"`. Default: `\"spBv1.0\"`.",
            "- **`spec_version`** · text: `\"3.0.0\"`. Default: `\"3.0.0\"`.",
            "**Default:** no Sparkplug B.",
        ])
    );
    assert_eq!(
        below(&["sparkplug", "group_id"], "io.params"),
        shows(&[
            "**`io.params.sparkplug.group_id`** · text · required",
            "The Sparkplug group of the edge node: not empty, without `/`, `+`, `#` and control \
             characters. Not needed where `enabled = false` turns the profile off.",
        ])
    );
    assert_eq!(
        below(&["mappings", "direction"], "io.drivers[].params"),
        shows(&[
            "**`io.drivers[].params.mappings[].direction`** · text · required",
            "Which way the variable's value goes.",
            "**Values**",
            "- **`\"read\"`**: Sets the variable from the broker's messages, as an input point \
             does. Not taken with Sparkplug B.",
            "- **`\"write\"`**: Publishes the variable's value to the broker, as an output point \
             does.",
        ])
    );
    assert_eq!(
        below(&["tls_alpn"], "io.params").map(|hover| hover[0].clone()),
        Some("**`io.params.tls_alpn`** · list of texts · optional".to_owned())
    );
}

/// The `gpio` and `ethercat` drivers' settings are named below their `params` too, with their
/// lists' entries: a GPIO input's `debounce_ms`, which the file may leave out, and an output's
/// `line`, which an entry must give; an EtherCAT module's `model`, which a module must give, and
/// `mock_inputs`, a list of texts. Wrong behaviour caught: either driver's settings without a
/// hover, or a list's setting named without the `[]` of its list.
#[test]
fn a_gpio_and_an_ethercat_drivers_entries_are_named_below_their_params() {
    let settings = |driver: &str| {
        trust_runtime::config::io_driver_settings_schema(driver)
            .unwrap_or_else(|| panic!("the {driver} driver's settings"))
    };
    let (gpio, ethercat) = (settings("gpio"), settings("ethercat"));
    let header = |hover: Option<Vec<String>>| hover.map(|paragraphs| paragraphs[0].clone());
    assert_eq!(
        describe_below(&gpio, &names(&["inputs", "debounce_ms"]), "io.params").map(paragraphs),
        shows(&[
            "**`io.params.inputs[].debounce_ms`** · whole number · optional",
            "How long, in milliseconds, the input keeps a level that it took before it takes \
             another: a different level read sooner is not taken, so a bouncing contact gives one \
             change. 0 takes each change at once.",
            "**Default:** `0`",
        ])
    );
    assert_eq!(
        header(
            describe_below(&gpio, &names(&["outputs", "line"]), "io.drivers[].params")
                .map(paragraphs)
        ),
        Some("**`io.drivers[].params.outputs[].line`** · whole number · required".to_owned())
    );
    assert_eq!(
        describe_below(&ethercat, &names(&["modules", "model"]), "io.params").map(paragraphs),
        shows(&[
            "**`io.params.modules[].model`** · text · required",
            "The terminal's model, in any case: `EK1100`, the bus coupler, or one that begins \
             with `EL1`, a digital input terminal such as `EL1008`, or `EL2`, a digital output \
             terminal such as `EL2008`.",
        ])
    );
    assert_eq!(
        header(describe_below(&ethercat, &names(&["mock_inputs"]), "io.params").map(paragraphs)),
        Some("**`io.params.mock_inputs`** · list of texts · optional".to_owned())
    );
}

/// The `analog`, `pwm`, `counter` and `can` drivers' settings are named below their `params`
/// too: a CAN receive's `id`, which a receive must give, with its whole description; the list of
/// receives, a list of sections; a counter input's `line_b`, which the file may leave out; and a
/// PWM output's `initial`. Wrong behaviour caught: these drivers' settings without a hover, or a
/// list's setting named without the `[]` of its list.
#[test]
fn analog_pwm_counter_and_can_settings_are_named_below_their_params() {
    let settings = |driver: &str| {
        trust_runtime::config::io_driver_settings_schema(driver)
            .unwrap_or_else(|| panic!("the {driver} driver's settings"))
    };
    let header = |hover: Option<Vec<String>>| hover.map(|paragraphs| paragraphs[0].clone());
    let can = settings("can");
    assert_eq!(
        describe_below(&can, &names(&["receive", "id"]), "io.params").map(paragraphs),
        shows(&[
            "**`io.params.receive[].id`** · whole number · required",
            "The frame's identifier: 0 to 0x7FF (2047), or to 0x1FFFFFFF (536870911) with \
             `extended = true`, such as `0x181`, written in hexadecimal or in decimal.",
        ])
    );
    assert_eq!(
        header(describe_below(&can, &names(&["receive"]), "io.drivers[].params").map(paragraphs)),
        Some("**`io.drivers[].params.receive`** · list of sections · optional".to_owned())
    );
    let counter = settings("counter");
    assert_eq!(
        header(
            describe_below(&counter, &names(&["inputs", "line_b"]), "io.params").map(paragraphs)
        ),
        Some("**`io.params.inputs[].line_b`** · text · optional".to_owned())
    );
    let pwm = settings("pwm");
    assert_eq!(
        describe_below(&pwm, &names(&["outputs", "initial"]), "io.params").map(paragraphs),
        shows(&[
            "**`io.params.outputs[].initial`** · whole number · optional",
            "The duty cycle, in hundredths of a percent, from the driver's start until the runtime \
             first writes the outputs, at the end of the first cycle: a whole number from 0 to \
             10000.",
            "**Default:** `0`",
        ])
    );
    let analog = settings("analog");
    assert_eq!(
        header(
            describe_below(&analog, &names(&["inputs", "line"]), "io.drivers[].params")
                .map(paragraphs)
        ),
        Some("**`io.drivers[].params.inputs[].line`** · text · required".to_owned())
    );
}
