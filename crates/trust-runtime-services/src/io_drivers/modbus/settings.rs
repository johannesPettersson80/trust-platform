//! The description of each setting of the `modbus-tcp` driver's `params` table in `io.toml`, as a
//! JSON Schema, for the language server's hover (specification 14 §6.6.12; specification 25
//! §12.2). The keys are those that [`ModbusTcpParams`](super::ModbusTcpParams) reads, which a test
//! ties to the schema, and the descriptions follow specification 11 §6.5.

use alloc::format;

use serde_json::{json, Value};

use crate::choices::{one_of, Choice};
use crate::io_drivers::ON_ERROR;

/// The input functions of `input_function` and of an input point's `function`, in the order of
/// their codes, each with the other names that the driver reads it by.
pub(super) const INPUT_FUNCTION: [Choice; 4] = [
    Choice::new("read_coils", "FC01: reads coils.").also(&["coil", "coils", "fc01", "01"]),
    Choice::new("read_discrete_inputs", "FC02: reads discrete inputs.").also(&[
        "discrete_inputs",
        "discrete",
        "fc02",
        "02",
    ]),
    Choice::new("read_holding_registers", "FC03: reads holding registers.").also(&[
        "holding_registers",
        "holding",
        "fc03",
        "03",
    ]),
    Choice::new("read_input_registers", "FC04: reads input registers.").also(&[
        "input_registers",
        "input",
        "fc04",
        "04",
    ]),
];

/// The output functions of `output_function` and of an output point's `function`, in the order of
/// their codes, each with the other names that the driver reads it by.
pub(super) const OUTPUT_FUNCTION: [Choice; 4] = [
    Choice::new("write_single_coil", "FC05: writes one coil.").also(&[
        "single_coil",
        "coil",
        "fc05",
        "05",
    ]),
    Choice::new("write_single_register", "FC06: writes one register.").also(&[
        "single_register",
        "register",
        "fc06",
        "06",
    ]),
    Choice::new("write_multiple_coils", "FC15: writes several coils.").also(&[
        "multiple_coils",
        "coils",
        "fc15",
        "15",
        "0f",
    ]),
    Choice::new(
        "write_multiple_registers",
        "FC16: writes several registers.",
    )
    .also(&["multiple_registers", "registers", "fc16", "16", "10"]),
];

/// The types of a point's `data_type`, each with the other names that the driver reads it by.
pub(super) const DATA_TYPE: [Choice; 6] = [
    Choice::new("bool", "A bit: a coil or a discrete input.").also(&["boolean", "coil"]),
    Choice::new("u16", "An unsigned 16-bit number, one register.").also(&["uint16", "word"]),
    Choice::new("i16", "A signed 16-bit number, one register.").also(&["int16", "int"]),
    Choice::new("u32", "An unsigned 32-bit number, two registers.").also(&["uint32", "dword"]),
    Choice::new("i32", "A signed 32-bit number, two registers.").also(&["int32", "dint"]),
    Choice::new("f32", "A 32-bit floating-point number, two registers.").also(&["real", "float"]),
];

/// The orders of a point's `byte_order`.
pub(super) const BYTE_ORDER: [Choice; 2] = [
    Choice::new("big", "The high byte of each register first.").also(&["be", "big_endian"]),
    Choice::new("little", "The low byte first.").also(&["le", "little_endian"]),
];

/// The orders of a point's `word_order`.
pub(super) const WORD_ORDER: [Choice; 2] = [
    Choice::new("big", "The high register of a 32-bit value first.").also(&["be", "big_endian"]),
    Choice::new("little", "The low register first.").also(&["le", "little_endian"]),
];

/// The JSON Schema of the `modbus-tcp` driver's settings: each key that the driver reads, the kind
/// of value it takes, whether a table must give it, and what it does.
#[must_use]
pub fn settings_schema() -> Value {
    json!({
        "type": "object",
        "required": ["address"],
        "properties": {
            "address": {
                "type": "string",
                "description": "The Modbus TCP server's IP address and port: an IPv4 address such \
                    as `192.168.1.10:502`, or an IPv6 address in brackets such as \
                    `[fd00::10]:502`. The port is 1 to 65535; 502 is the port of Modbus."
            },
            "unit_id": {
                "type": "integer",
                "description": "The unit identifier that every request carries, 0 to 255. \
                    Absent: `1`."
            },
            "input_start": {
                "type": "integer",
                "description": "The first coil, discrete input or register that the runtime \
                    reads the input image from without `input_points`, 0 to 65535. It reads \
                    as many as the image holds, and they must end by address 65535. Absent: `0`."
            },
            "output_start": {
                "type": "integer",
                "description": "The first coil or register that the runtime writes the output \
                    image to without `output_points`, 0 to 65535. It writes as many as the \
                    image holds, and they must end by address 65535; `write_single_coil` writes \
                    only the image's first bit, and `write_single_register` its first two bytes. \
                    Absent: `0`."
            },
            "timeout_ms": {
                "type": "integer",
                "description": "How long the connection and each response may take, in \
                    milliseconds, at least 1. Absent: `500`."
            },
            "on_error": {
                "type": "string",
                "oneOf": one_of(&ON_ERROR),
                "description": "What a failed read or write does. The case does not matter. \
                    Absent: `fault`."
            },
            "input_function": {
                "type": "string",
                "oneOf": one_of(&INPUT_FUNCTION),
                "description": "The function that reads the input image from `input_start`, and \
                    the function of each input point that names none. The case does not matter, \
                    and `-` reads as `_`. Absent: `read_input_registers`."
            },
            "output_function": {
                "type": "string",
                "oneOf": one_of(&OUTPUT_FUNCTION),
                "description": "The function that writes the output image to `output_start`, and \
                    the function of each output point that names none. The case does not matter, \
                    and `-` reads as `_`. Absent: `write_multiple_registers`."
            },
            "input_points": {
                "type": "array",
                "items": point("reads", "input"),
                "description": "Coils, discrete inputs or registers that the runtime reads one \
                    by one into the input image. Each has its own place in the image, type and \
                    scaling, and they take the place of reading the image whole from \
                    `input_start`. No two share an address of one Modbus table or a bit of the \
                    image. Empty: nothing is read. Absent: the whole input image is read."
            },
            "output_points": {
                "type": "array",
                "items": point("writes", "output"),
                "description": "Coils or registers that the runtime writes one by one from the \
                    output image. Each has its own place in the image, type and scaling, and they \
                    take the place of writing the image whole from `output_start`. No two share an \
                    address of one Modbus table or a bit of the image. Empty: nothing is written. \
                    Absent: the whole output image is written."
            },
            "vendor_name": expected("vendor name"),
            "product_code": expected("product code"),
            "revision": expected("revision")
        }
    })
}

/// A setting that states what the project expects the device to report, which the driver ignores
/// (specification 11, "Compare with the project").
fn expected(what: &str) -> Value {
    json!({
        "type": "string",
        "description": format!(
            "The {what} that the project expects the device to report. The driver ignores it; a \
             search for devices compares it with what the device reports. Absent: nothing is \
             compared."
        )
    })
}

/// The schema of a point of `input_points`, which the runtime `reads` into the `input` image, or of
/// `output_points`, which it `writes` from the `output` image.
fn point(verb: &str, image: &str) -> Value {
    let functions: &[Choice] = if image == "input" {
        &INPUT_FUNCTION
    } else {
        &OUTPUT_FUNCTION
    };
    let scaling = if image == "input" {
        "the image holds the device's value × `scale` + `offset`"
    } else {
        "the device gets (the image's value − `offset`) / `scale`"
    };
    json!({
        "type": "object",
        "required": ["address", "image_offset"],
        "properties": {
            "name": {
                "type": "string",
                "description": "The program's variable that holds the value. Devices & Connections \
                    declares it at the point's place in the image. Absent: the program reads the \
                    place by its address."
            },
            "address": {
                "type": "integer",
                "description": "The point's coil, discrete input or first register, 0 to \
                    65535; a 32-bit point takes this register and the next, so at most 65534."
            },
            "image_offset": {
                "type": "integer",
                "description": format!(
                    "The byte of the {image} image where the point's value starts."
                )
            },
            "image_bit": {
                "type": "integer",
                "description": "The bit of a `bool` point in its byte, 0 to 7. Absent: `0`."
            },
            "function": {
                "type": "string",
                "oneOf": one_of(functions),
                "description": format!(
                    "The function that {verb} this point, one of those that `{image}_function` \
                     takes. Absent: `{image}_function`."
                )
            },
            "data_type": {
                "type": "string",
                "oneOf": one_of(&DATA_TYPE),
                "description": "The point's type. The case does not matter, and `-` reads as \
                    `_`. A coil or a discrete input is `bool` and a register is a number; a \
                    32-bit type takes two registers, so not with `write_single_register`. \
                    Absent: `bool` for a coil or a discrete input, `u16` for a register."
            },
            "scale": {
                "type": "number",
                "description": format!(
                    "The factor of the point's value: {scaling}. Finite and not 0, and not for a \
                     `bool` point. Absent: `1`."
                )
            },
            "offset": {
                "type": "number",
                "description": format!(
                    "The offset of the point's value: {scaling}. Finite, and not for a `bool` \
                     point. Absent: `0`."
                )
            },
            "byte_order": {
                "type": "string",
                "oneOf": one_of(&BYTE_ORDER),
                "description": "The order of the two bytes of each register. Absent: `big`."
            },
            "word_order": {
                "type": "string",
                "oneOf": one_of(&WORD_ORDER),
                "description": "The order of the two registers of a 32-bit value. Absent: `big`."
            }
        }
    })
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
