//! The description of the `modbus-tcp` driver's settings (specification 14 §6.6.12; specification
//! 25 §12.2) against the keys and the rules of specification 11 §6.5, which the driver reads.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use serde_json::Value;

use super::super::params::KEYS;
use super::super::point_map::POINT_KEYS;
use super::{settings_schema, BYTE_ORDER, DATA_TYPE, INPUT_FUNCTION, OUTPUT_FUNCTION, WORD_ORDER};
use crate::io_drivers::modbus::{
    Endian, InputFunction, InputPoint, ModbusTcpParams, OutputFunction, PointType,
};
use crate::io_drivers::settings_support::{assert_offered, forms, setting};
use crate::io_drivers::{OnError, ParamsError, ON_ERROR};

/// The keys of the table that `schema` describes and those that it requires, each sorted.
fn keys_and_required(schema: &Value) -> (Vec<&str>, Vec<&str>) {
    let mut keys: Vec<&str> = schema["properties"]
        .as_object()
        .map(|properties| {
            properties
                .keys()
                .map(alloc::string::String::as_str)
                .collect()
        })
        .unwrap_or_default();
    keys.sort_unstable();
    let mut required: Vec<&str> = schema["required"]
        .as_array()
        .map(|names| names.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    required.sort_unstable();
    (keys, required)
}

/// The schema describes the keys that specification 11 §6.5 gives the table and its points, which
/// are the keys that the driver reads: `address`, `unit_id`, `input_start`, `output_start`,
/// `timeout_ms`, `on_error`, the two functions and the two lists of points, and the identity that
/// the project expects of the device ("Compare with the project"); a point's `name`, `address`,
/// `image_offset`, `image_bit`, `function`, `data_type`, `scale`, `offset`, `byte_order` and
/// `word_order`. Wrong behaviour caught: a key that the driver reads without a hover, or a
/// described key that the driver refuses as unknown.
#[test]
fn the_schema_describes_the_keys_that_the_driver_reads() {
    let schema = settings_schema();
    let table = [
        "address",
        "input_function",
        "input_points",
        "input_start",
        "on_error",
        "output_function",
        "output_points",
        "output_start",
        "product_code",
        "revision",
        "timeout_ms",
        "unit_id",
        "vendor_name",
    ];
    let point = [
        "address",
        "byte_order",
        "data_type",
        "function",
        "image_bit",
        "image_offset",
        "name",
        "offset",
        "scale",
        "word_order",
    ];
    assert_eq!(keys_and_required(&schema).0, table);
    let mut read = KEYS.to_vec();
    read.sort_unstable();
    assert_eq!(read, table);
    let mut read_point = POINT_KEYS.to_vec();
    read_point.sort_unstable();
    assert_eq!(read_point, point);
    for list in ["input_points", "output_points"] {
        assert_eq!(
            keys_and_required(&schema["properties"][list]["items"]).0,
            point,
            "{list}"
        );
    }
}

/// The schema requires `address` of the table and `address` and `image_offset` of a point, the
/// keys without which the driver refuses them: a table with only those keys is taken, and one
/// without one of them is refused for that key. Wrong behaviour caught: a hover that calls
/// `address` optional, so that the user leaves it out and the driver is refused, or one that calls
/// `unit_id` required although it defaults to 1.
#[test]
fn the_schema_requires_the_keys_that_the_driver_needs() {
    let schema = settings_schema();
    assert_eq!(keys_and_required(&schema).1, ["address"]);
    for list in ["input_points", "output_points"] {
        assert_eq!(
            keys_and_required(&schema["properties"][list]["items"]).1,
            ["address", "image_offset"],
            "{list}"
        );
    }
    let refused = |text: &str| {
        ModbusTcpParams::from_json(text)
            .err()
            .map(|error| error.key)
    };
    assert_eq!(refused(r#"{"address": "10.0.0.5:502"}"#), None);
    assert_eq!(refused("{}"), Some("address".into()));
    let with_point =
        |point: &str| format!(r#"{{"address": "10.0.0.5:502", "input_points": [{point}]}}"#);
    assert_eq!(
        refused(&with_point(r#"{"address": 4, "image_offset": 0}"#)),
        None
    );
    assert_eq!(
        refused(&with_point(r#"{"address": 4}"#)),
        Some("input_points[0].image_offset".into())
    );
    assert_eq!(
        refused(&with_point(r#"{"image_offset": 0}"#)),
        Some("input_points[0].address".into())
    );
}

/// Every setting has a description written for the user: none is empty, and none points into
/// truST's own documents. Wrong behaviour caught: a setting whose hover has no text, or one that
/// names a specification that the user does not have.
#[test]
fn every_setting_has_a_description_for_the_user() {
    let schema = settings_schema();
    let point = &schema["properties"]["input_points"]["items"];
    let output = &schema["properties"]["output_points"]["items"];
    for table in [&schema, point, output] {
        for (key, property) in table["properties"].as_object().into_iter().flatten() {
            let text = property["description"].as_str().unwrap_or_default();
            assert!(!text.trim().is_empty(), "{key} has no description");
            let lower = text.to_lowercase();
            for internal in ["specification", "checklist", "§"] {
                assert!(!lower.contains(internal), "{key} names {internal}: {text}");
            }
        }
    }
}

/// The default that a setting's description states, the text after its "Absent: ".
fn absent<'s>(table: &'s Value, key: &str) -> &'s str {
    table["properties"][key]["description"]
        .as_str()
        .and_then(|text| text.rsplit_once("Absent: "))
        .map_or("", |(_, default)| default)
}

/// Each default that a description states is the one that specification 11 §6.5 gives and the one
/// that the driver applies, read from a table with only `address` and points with only `address`
/// and `image_offset`: `unit_id` 1, `input_start` and `output_start` 0, `timeout_ms` 500,
/// `on_error` `fault`, FC04 in and FC16 out; a point's `image_bit` 0, its direction's function,
/// `u16` for a register and `bool` for a coil, `scale` 1, `offset` 0, and `big` orders. Wrong
/// behaviour caught: a hover that promises a default that the driver does not apply, such as a
/// timeout of 500 ms while the driver waits 1,000 ms.
#[test]
fn each_default_that_a_description_states_is_the_drivers() {
    let schema = settings_schema();
    let params = ModbusTcpParams::from_json(
        r#"{"address": "10.0.0.5:502",
            "input_points": [
                {"address": 4, "image_offset": 0},
                {"address": 4, "image_offset": 2, "function": "read_coils"}
            ],
            "output_points": [{"address": 7, "image_offset": 0}]}"#,
    )
    .expect("a table with only the keys that it needs");
    assert_eq!((params.unit_id, absent(&schema, "unit_id")), (1, "`1`."));
    assert_eq!(
        (params.input_start, absent(&schema, "input_start")),
        (0, "`0`.")
    );
    assert_eq!(
        (params.output_start, absent(&schema, "output_start")),
        (0, "`0`.")
    );
    assert_eq!(
        (params.timeout_ms, absent(&schema, "timeout_ms")),
        (500, "`500`.")
    );
    assert_eq!(
        (params.on_error, absent(&schema, "on_error")),
        (OnError::Fault, "`fault`.")
    );
    assert_eq!(
        (params.input_function, absent(&schema, "input_function")),
        (InputFunction::InputRegisters, "`read_input_registers`.")
    );
    assert_eq!(
        (params.output_function, absent(&schema, "output_function")),
        (
            OutputFunction::MultipleRegisters,
            "`write_multiple_registers`."
        )
    );
    let point = &schema["properties"]["input_points"]["items"];
    let output = &schema["properties"]["output_points"]["items"];
    let register = &params.input_points[0];
    let coil = &params.input_points[1];
    assert_eq!(
        (register.image_bit, absent(point, "image_bit")),
        (0, "`0`.")
    );
    assert_eq!(
        (register.function, absent(point, "function")),
        (InputFunction::InputRegisters, "`input_function`.")
    );
    assert_eq!(
        (params.output_points[0].function, absent(output, "function")),
        (OutputFunction::MultipleRegisters, "`output_function`.")
    );
    assert_eq!(
        (
            register.data_type,
            coil.data_type,
            absent(point, "data_type")
        ),
        (
            PointType::U16,
            PointType::Bool,
            "`bool` for a coil or a discrete input, `u16` for a register."
        )
    );
    assert_eq!((register.scale, absent(point, "scale")), (1.0, "`1`."));
    assert_eq!((register.offset, absent(point, "offset")), (0.0, "`0`."));
    assert_eq!(
        (register.byte_order, absent(point, "byte_order")),
        (Endian::Big, "`big`.")
    );
    assert_eq!(
        (register.word_order, absent(point, "word_order")),
        (Endian::Big, "`big`.")
    );
}

/// The input functions, in the order of their codes.
const INPUTS: [InputFunction; 4] = [
    InputFunction::Coils,
    InputFunction::DiscreteInputs,
    InputFunction::HoldingRegisters,
    InputFunction::InputRegisters,
];

/// The output functions, in the order of their codes.
const OUTPUTS: [OutputFunction; 4] = [
    OutputFunction::SingleCoil,
    OutputFunction::SingleRegister,
    OutputFunction::MultipleCoils,
    OutputFunction::MultipleRegisters,
];

/// The driver's reading of a table with an `address` and `fields`, keys of a JSON object.
fn table(fields: &str) -> Result<ModbusTcpParams, ParamsError> {
    ModbusTcpParams::from_json(&format!(r#"{{"address": "10.0.0.5:502", {fields}}}"#))
}

/// The driver's reading of the one input point with an `address`, an `image_offset` and `fields`.
fn input(fields: &str) -> Result<InputPoint, ParamsError> {
    table(&format!(
        r#""input_points": [{{"address": 4, "image_offset": 0, {fields}}}]"#
    ))
    .map(|mut params| params.input_points.remove(0))
}

/// Each value that the hover of the table's `on_error`, `input_function` and `output_function`
/// lists is one that the driver takes, by the name that specification 11 §6.5 gives it and by each
/// other name that the driver's tables give it, in each of the [`forms`] that the descriptions
/// name, and the driver refuses a word of none of them. A match on each function fails to compile
/// when a function is added, so that the hover lists it too. Wrong behaviour caught: a hover that
/// offers a name that the driver refuses or reads as another function, or that leaves one out.
#[test]
fn each_value_that_the_hover_of_a_table_setting_lists_is_one_that_the_driver_takes() {
    let _ = |function: InputFunction| match function {
        InputFunction::Coils
        | InputFunction::DiscreteInputs
        | InputFunction::HoldingRegisters
        | InputFunction::InputRegisters => (),
    };
    let _ = |function: OutputFunction| match function {
        OutputFunction::SingleCoil
        | OutputFunction::SingleRegister
        | OutputFunction::MultipleCoils
        | OutputFunction::MultipleRegisters => (),
    };
    let schema = settings_schema();
    for form in forms() {
        assert_offered(
            &schema,
            &["on_error"],
            &ON_ERROR,
            |text| table(&format!(r#""on_error": "{}""#, form(text))).map(|params| params.on_error),
            &[OnError::Fault, OnError::Warn, OnError::Ignore],
        );
        assert_offered(
            &schema,
            &["input_function"],
            &INPUT_FUNCTION,
            |text| {
                table(&format!(r#""input_function": "{}""#, form(text)))
                    .map(|params| params.input_function)
            },
            &INPUTS,
        );
        assert_offered(
            &schema,
            &["output_function"],
            &OUTPUT_FUNCTION,
            |text| {
                table(&format!(r#""output_function": "{}""#, form(text)))
                    .map(|params| params.output_function)
            },
            &OUTPUTS,
        );
    }
}

/// Each function that the hover of a point's `function` lists is one that the driver takes for a
/// point of its direction, in each of the [`forms`]: `coils` of an input reads coils and of an
/// output writes several. Wrong behaviour caught: a hover that offers an output's function for an
/// input, or `coils` of an output as writing one coil.
#[test]
fn each_function_that_the_hover_of_a_point_lists_is_one_that_the_driver_takes() {
    let schema = settings_schema();
    let output = |fields: String| {
        table(&format!(
            r#""output_points": [{{"address": 7, "image_offset": 0, {fields}}}]"#
        ))
        .map(|mut params| params.output_points.remove(0))
    };
    for form in forms() {
        assert_offered(
            &schema,
            &["input_points", "[]", "function"],
            &INPUT_FUNCTION,
            |text| input(&format!(r#""function": "{}""#, form(text))).map(|point| point.function),
            &INPUTS,
        );
        assert_offered(
            &schema,
            &["output_points", "[]", "function"],
            &OUTPUT_FUNCTION,
            |text| output(format!(r#""function": "{}""#, form(text))).map(|point| point.function),
            &OUTPUTS,
        );
    }
}

/// Each type and order that the hover of a point's `data_type`, `byte_order` and `word_order`
/// lists is one that the driver takes, in each of the [`forms`], a type with a coil's function for
/// `bool` and with a register's for a number; an output point offers the same as an input point.
/// A match on the types fails to compile when a type is added. Wrong behaviour caught: a hover
/// that offers a type or an order that the driver refuses, or that leaves one out.
#[test]
fn each_type_and_order_that_the_hover_of_a_point_lists_is_one_that_the_driver_takes() {
    let _ = |data_type: PointType| match data_type {
        PointType::Bool
        | PointType::U16
        | PointType::I16
        | PointType::U32
        | PointType::I32
        | PointType::F32 => (),
    };
    let types = [
        PointType::Bool,
        PointType::U16,
        PointType::I16,
        PointType::U32,
        PointType::I32,
        PointType::F32,
    ];
    let schema = settings_schema();
    for form in forms() {
        assert_offered(
            &schema,
            &["input_points", "[]", "data_type"],
            &DATA_TYPE,
            |text| {
                let with_function = |function: &str| {
                    input(&format!(
                        r#""function": "{function}", "data_type": "{}""#,
                        form(text)
                    ))
                };
                with_function("read_coils")
                    .or_else(|_| with_function("read_holding_registers"))
                    .map(|point| point.data_type)
            },
            &types,
        );
        for (key, list) in [("byte_order", &BYTE_ORDER), ("word_order", &WORD_ORDER)] {
            assert_offered(
                &schema,
                &["input_points", "[]", key],
                list,
                |text| {
                    input(&format!(
                        r#""function": "read_holding_registers", "data_type": "u32", "{key}": "{}""#,
                        form(text)
                    ))
                    .map(|point| {
                        if key == "byte_order" {
                            point.byte_order
                        } else {
                            point.word_order
                        }
                    })
                },
                &[Endian::Big, Endian::Little],
            );
        }
    }
    for key in ["data_type", "byte_order", "word_order"] {
        assert_eq!(
            setting(&schema, &["output_points", "[]", key])["oneOf"],
            setting(&schema, &["input_points", "[]", key])["oneOf"],
            "{key}"
        );
    }
}
