//! Specification 11, "Values by name": what one save of an I/O device writes for its values and channels, and
//! what it answers.

use std::path::Path;

use super::*;

const DECLARATIONS: &str = "src/generated/io_devices.st";

/// A project whose program declares nothing.
fn with_a_program(label: &str) -> PathBuf {
    let root = project(label);
    fs::create_dir_all(root.join("src")).expect("the sources' folder");
    fs::write(root.join("src/Main.st"), "PROGRAM Main\nEND_PROGRAM\n").expect("a program");
    root
}

fn apply(root: &Path, value: serde_json::Value) -> CommApplyResponse {
    apply_request_with_project_root(Some(root), request(value))
}

/// The variables that truST declares, without the comments behind them.
fn declared(root: &Path) -> Vec<String> {
    let text = fs::read_to_string(root.join(DECLARATIONS)).unwrap_or_default();
    text.lines()
        .filter(|line| line.contains(" AT "))
        .map(|line| {
            line.split(" (*")
                .next()
                .unwrap_or_default()
                .trim()
                .to_owned()
        })
        .collect()
}

/// The answer says `program_changed` only when the program has other variables, since only then a restart is
/// not enough (specification 25 §5.9). Catches a value whose variable comes with a later save, so that the
/// program does not build in between, and a changed address that asks for a new program.
#[test]
fn one_save_gives_a_value_its_place_and_its_variable() {
    let root = with_a_program("value-by-name");
    let params = |address: &str| {
        json!({
            "address": address, "unit_id": 1, "output_points": [],
            "input_points": [{
                "name": "Level", "address": 4, "function": "read_holding_registers", "data_type": "i16",
            }],
        })
    };
    let added = apply(
        &root,
        json!({ "protocol": "modbus_tcp", "action": "add", "params": params("192.168.1.50:502") }),
    );
    assert!(added.applied && added.program_changed, "{added:?}");
    // Nothing else has a place, so an INT is at the first word.
    assert_eq!(declared(&root), ["Level AT %IW0 : INT;"]);
    let stored = first_driver_params(&root);
    assert_eq!(
        stored["input_points"][0]["image_offset"].as_integer(),
        Some(0)
    );

    let moved = apply(
        &root,
        json!({
            "protocol": "modbus_tcp", "action": "edit", "instance_id": "modbus_tcp:0",
            "expected_params": added.params, "params": params("192.168.1.51:502"),
        }),
    );
    assert!(moved.applied && !moved.program_changed, "{moved:?}");
    assert_eq!(declared(&root), ["Level AT %IW0 : INT;"]);
    fs::remove_dir_all(&root).ok();
}

/// Each wrong value is refused at its own field, and no file is written, neither `io.toml` nor a declaration.
/// Catches a program that does not build after a device was added.
#[test]
fn a_value_that_cannot_be_is_refused_at_its_field() {
    let root = with_a_program("value-refused");
    let add = |name: &str| {
        apply(
            &root,
            json!({
                "protocol": "modbus_tcp", "action": "add",
                "params": {
                    "address": "192.168.1.50:502", "unit_id": 1, "input_points": [],
                    "output_points": [{ "name": name, "address": 1, "data_type": "i16" }],
                },
            }),
        )
    };
    for (name, message) in [
        (
            "Tank level",
            "Use letters, digits and _. The first one is a letter.",
        ),
        (
            "while",
            "while is a word of the language. Enter another name.",
        ),
        (
            "Main",
            "The program has a variable Main already. Enter another name.",
        ),
    ] {
        let refused = add(name);
        assert!(!refused.applied, "{name}");
        assert_eq!(refusals(&refused), [("output_points[0].name", message)]);
    }
    assert!(!root.join("io.toml").exists() && !root.join(DECLARATIONS).exists());
    fs::remove_dir_all(&root).ok();
}

/// A new bus that names no channel has a variable for each one: the coupler has none, the EL1008 has eight
/// inputs, and the EL2004 four outputs behind it. Catches a bus that is added and shows nothing, and an
/// output that switches the terminal beside it.
#[test]
fn a_new_bus_has_a_variable_for_every_channel() {
    let root = with_a_program("bus-by-name");
    let added = apply(
        &root,
        json!({
            "protocol": "ethercat", "action": "add",
            "params": {
                "adapter": "mock",
                "modules": [
                    { "model": "EK1100" },
                    { "model": "EL1008", "channels": 8 },
                    { "model": "EL2004", "channels": 4 },
                ],
            },
        }),
    );
    assert!(added.applied && added.program_changed, "{added:?}");
    let inputs = (1..=8)
        .map(|channel| format!("EL1008_1_Channel_{channel} AT %IX0.{} : BOOL;", channel - 1));
    let outputs = (1..=4)
        .map(|channel| format!("EL2004_2_Channel_{channel} AT %QX0.{} : BOOL;", channel - 1));
    assert_eq!(declared(&root), inputs.chain(outputs).collect::<Vec<_>>());
    fs::remove_dir_all(&root).ok();
}
