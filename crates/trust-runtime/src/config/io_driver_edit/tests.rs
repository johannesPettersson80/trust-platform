use serde_json::json;

use super::*;

fn params(value: serde_json::Value) -> serde_json::Map<String, serde_json::Value> {
    value.as_object().expect("an object of parameters").clone()
}

/// Two Modbus/TCP couplers of one line, as Devices & Connections writes them, with comments.
const TWO_COUPLERS: &str = r#"# Line A field devices

# The filling station's coupler
[[io.drivers]]
name = "modbus-tcp"
[io.drivers.params]
address = "10.0.0.2:502" # filling
unit_id = 1

# The capping station's coupler
[[io.drivers]]
name = "modbus-tcp"
enabled = false
[io.drivers.params]
address = "10.0.0.3:502" # capping
unit_id = 2 # set on the coupler's front panel
timeout_ms = 800
"#;

/// Catches an edit that rewrites the file from its values, which drops the comments, one that
/// changes the first driver of the name instead of the one at the place, and one that drops the
/// comment after a replaced value or the second driver's `enabled`.
#[test]
fn a_parameter_of_the_second_of_two_drivers_of_one_name_is_set_in_place() {
    let text = set_io_driver_params(
        TWO_COUPLERS,
        1,
        &params(json!({ "unit_id": 7, "timeout_ms": null, "on_error": "warn" })),
    )
    .expect("edit");

    assert_eq!(
        text,
        r#"# Line A field devices

# The filling station's coupler
[[io.drivers]]
name = "modbus-tcp"
[io.drivers.params]
address = "10.0.0.2:502" # filling
unit_id = 1

# The capping station's coupler
[[io.drivers]]
name = "modbus-tcp"
enabled = false
[io.drivers.params]
address = "10.0.0.3:502" # capping
unit_id = 7 # set on the coupler's front panel
on_error = "warn"
"#
    );
}

/// Catches an edit of the one-driver form that writes the driver as an `[[io.drivers]]` entry, or
/// an inline table that keeps a left-out key.
#[test]
fn the_one_driver_form_is_edited_in_its_inline_parameter_table() {
    let text = set_io_driver_params(
        r#"[io]
driver = "mqtt" # the plant broker
params = { broker = "10.0.0.9:1883", client_id = "line-a", keep_alive_s = 5 }
"#,
        0,
        &params(json!({ "keep_alive_s": 10, "client_id": null })),
    )
    .expect("edit");

    assert_eq!(
        text,
        r#"[io]
driver = "mqtt" # the plant broker
params = { broker = "10.0.0.9:1883", keep_alive_s = 10 }
"#
    );
}

/// Catches a driver without parameters whose new table is written with a header of its own, which
/// TOML would read as a table of the last driver.
#[test]
fn a_driver_without_parameters_gets_an_inline_table_of_its_own() {
    let text = set_io_driver_params(
        r#"[[io.drivers]]
name = "loopback"

[[io.drivers]]
name = "modbus-tcp"
[io.drivers.params]
address = "10.0.0.2:502"
"#,
        0,
        &params(json!({ "scan_ms": 10 })),
    )
    .expect("edit");

    assert_eq!(
        text,
        r#"[[io.drivers]]
name = "loopback"
params = { scan_ms = 10 }

[[io.drivers]]
name = "modbus-tcp"
[io.drivers.params]
address = "10.0.0.2:502"
"#
    );
}

/// Catches an edit of a `drivers = [ … ]` list that changes another entry, or that leaves an entry
/// that gained its parameters laid out with a stray space.
#[test]
fn an_entry_of_an_inline_driver_list_is_edited_in_place() {
    let text = set_io_driver_params(
        r#"[io]
drivers = [
  { name = "gpio", params = { chip = "/dev/gpiochip0" } },
  { name = "loopback" },
]
"#,
        1,
        &params(json!({ "scan_ms": 10 })),
    )
    .expect("edit");

    assert_eq!(
        text,
        r#"[io]
drivers = [
  { name = "gpio", params = { chip = "/dev/gpiochip0" } },
  { name = "loopback", params = { scan_ms = 10 } },
]
"#
    );
}

/// Catches an edit that wraps around to another driver, or that takes the one driver of `[io]
/// driver` for any place.
#[test]
fn a_place_without_a_driver_is_refused() {
    let edit = params(json!({ "unit_id": 3 }));
    let error = set_io_driver_params(TWO_COUPLERS, 2, &edit).expect_err("no third driver");
    assert_eq!(
        error.to_string(),
        "invalid config 'io.toml has no driver 2'"
    );

    let error = set_io_driver_params("[io]\ndriver = \"loopback\"\n", 1, &edit)
        .expect_err("the one-driver form has one driver");
    assert_eq!(
        error.to_string(),
        "invalid config 'io.toml has no driver 1'"
    );
}

/// The EtherCAT bus of `examples/communication/ethercat`, with comments.
const ETHERCAT_BUS: &str = r#"[io]
driver = "ethercat"

[io.params]
adapter = "mock"

# The coupler
[[io.params.modules]]
model = "EK1100"
slot = 0

# Digital inputs, wired to the filling station
[[io.params.modules]]
model = "EL1008"
slot = 1
channels = 8 # one per sensor
"#;

/// Catches an edit refused for a parameter stored as a table with a header of its own, which the
/// canvas's JSON fields set (checklist G524), and one that writes the table as an inline value,
/// which drops its header and its comments.
#[test]
fn a_table_with_a_header_of_its_own_is_set_key_by_key() {
    let text = set_io_driver_params(
        r#"[io]
driver = "ethercat"

[io.params]
adapter = "eth0"

# The simulated bus
[io.params.mock]
latency_ms = 2 # one cycle
jitter_ms = 1
"#,
        0,
        &params(json!({ "mock": { "latency_ms": 3, "drop_every": 10 } })),
    )
    .expect("edit");

    assert_eq!(
        text,
        r#"[io]
driver = "ethercat"

[io.params]
adapter = "eth0"

# The simulated bus
[io.params.mock]
latency_ms = 3 # one cycle
drop_every = 10
"#
    );
}

/// Catches an edit of the bus's modules refused, or written as one inline array, which drops the
/// `[[io.params.modules]]` tables and their comments; and a new module written before the last
/// one, which TOML would read as part of it.
#[test]
fn an_array_of_tables_is_set_table_by_table() {
    let text = set_io_driver_params(
        ETHERCAT_BUS,
        0,
        &params(json!({ "modules": [
            { "model": "EK1100", "slot": 0 },
            { "model": "EL1008", "slot": 1, "channels": 16 },
            { "model": "EL2008", "slot": 2, "channels": 8 },
        ] })),
    )
    .expect("edit");

    assert_eq!(
        text,
        r#"[io]
driver = "ethercat"

[io.params]
adapter = "mock"

# The coupler
[[io.params.modules]]
model = "EK1100"
slot = 0

# Digital inputs, wired to the filling station
[[io.params.modules]]
model = "EL1008"
slot = 1
channels = 16 # one per sensor

[[io.params.modules]]
channels = 8
model = "EL2008"
slot = 2
"#
    );

    let text = set_io_driver_params(
        ETHERCAT_BUS,
        0,
        &params(json!({ "modules": [{ "model": "EK1100", "slot": 0 }] })),
    )
    .expect("edit");
    assert_eq!(
        text,
        r#"[io]
driver = "ethercat"

[io.params]
adapter = "mock"

# The coupler
[[io.params.modules]]
model = "EK1100"
slot = 0
"#
    );
}

/// Catches a table replaced by a value that it cannot hold left in place, and the value written
/// with the header's key layout, `modules= []`.
#[test]
fn a_value_that_is_not_a_table_takes_the_place_of_a_table() {
    let text =
        set_io_driver_params(ETHERCAT_BUS, 0, &params(json!({ "modules": [] }))).expect("edit");

    assert_eq!(
        text,
        r#"[io]
driver = "ethercat"

[io.params]
adapter = "mock"
modules = []
"#
    );
}

/// Catches an edit that writes a parameter again in TOML's own form where it keeps its value: the
/// canvas sends every field that its user changed again with a later change.
#[test]
fn a_parameter_set_to_the_value_it_holds_is_left_as_written() {
    let text = r#"[io]
driver = "modbus-tcp"

[io.params]
address = '10.0.0.2:502'
unit_id = 0x02
timeout_ms = 1_000
retry = { count = 3,  delay_ms = 50 }
"#;
    let edited = set_io_driver_params(
        text,
        0,
        &params(json!({
            "address": "10.0.0.2:502",
            "unit_id": 2,
            "timeout_ms": 1000,
            "retry": { "count": 3, "delay_ms": 50 },
            "on_error": "warn",
        })),
    )
    .expect("edit");

    assert_eq!(edited, format!("{text}on_error = \"warn\"\n"));
}

/// The GPIO lines of `examples/communication/gpio`, as a person writes them.
const GPIO_LINES: &str = r#"[io]
driver = "gpio"

[io.params]
backend = "sysfs"
inputs = [
  { address = "%IX0.0", line = 17, debounce_ms = 5 }
]
outputs = [
  { address = "%QX0.0", line = 27 },
  { address = "%QX0.1", line = 28 },
]
"#;

/// Catches an array written again on one line, which drops its layout; a new entry that is not
/// laid out as the others are; and the closing bracket's line lost where an entry is added or
/// left out.
#[test]
fn an_array_is_set_entry_by_entry() {
    let text = set_io_driver_params(
        GPIO_LINES,
        0,
        &params(json!({
            "inputs": [
                { "address": "%IX0.0", "line": 18, "debounce_ms": 5 },
                { "address": "%IX0.1", "line": 22 },
            ],
            "outputs": [{ "address": "%QX0.0", "line": 27 }],
        })),
    )
    .expect("edit");

    assert_eq!(
        text,
        r#"[io]
driver = "gpio"

[io.params]
backend = "sysfs"
inputs = [
  { address = "%IX0.0", line = 18, debounce_ms = 5 },
  { address = "%IX0.1", line = 22 }
]
outputs = [
  { address = "%QX0.0", line = 27 },
]
"#
    );

    let text = set_io_driver_params(
        &text,
        0,
        &params(json!({ "inputs": [{ "address": "%IX0.0", "line": 18, "debounce_ms": 5 }] })),
    )
    .expect("edit");
    assert!(
        text.contains("inputs = [\n  { address = \"%IX0.0\", line = 18, debounce_ms = 5 }\n]\n"),
        "{text}"
    );
}

/// Catches an inline parameter table laid out again where only a value changes, which drops the
/// spacing that its writer chose.
#[test]
fn an_inline_table_is_laid_out_again_only_where_it_gains_or_loses_a_key() {
    let text = r#"[io]
driver = "mqtt"
params = { broker = "10.0.0.9:1883",  keep_alive_s = 5 }
"#;
    let edited =
        set_io_driver_params(text, 0, &params(json!({ "keep_alive_s": 10 }))).expect("edit");
    assert_eq!(
        edited,
        text.replace("keep_alive_s = 5", "keep_alive_s = 10")
    );

    let edited =
        set_io_driver_params(text, 0, &params(json!({ "client_id": "line-a" }))).expect("edit");
    assert_eq!(
        edited,
        r#"[io]
driver = "mqtt"
params = { broker = "10.0.0.9:1883", keep_alive_s = 5, client_id = "line-a" }
"#
    );
}

/// Catches a parse error that quotes the text, which may hold a credential.
#[test]
fn a_text_that_does_not_parse_is_refused_without_its_source() {
    let error = set_io_driver_params(
        "[io]\ndriver = \"mqtt\"\n[io.params]\npassword = \"s3cret\n",
        0,
        &params(json!({ "keep_alive_s": 10 })),
    )
    .expect_err("does not parse");
    assert_eq!(error.to_string(), "invalid config 'io.toml does not parse'");
}
