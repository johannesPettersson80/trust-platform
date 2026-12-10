//! The description of each setting of the `modbus-tcp` driver's `params` table in `io.toml`, as a
//! JSON Schema, for the language server's hover (specification 14 §6.6.12; specification 25
//! §12.2). The keys are those that [`ModbusTcpParams`](super::ModbusTcpParams) reads, which a test
//! ties to the schema, and the descriptions follow specification 11 §6.5.

use alloc::format;

use serde_json::{json, Value};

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
                    Absent: 1."
            },
            "input_start": {
                "type": "integer",
                "description": "The first coil, discrete input or register that the runtime \
                    reads the input image from when `input_points` is empty, 0 to 65535. It reads \
                    as many as the image holds, and they must end by address 65535. Absent: 0."
            },
            "output_start": {
                "type": "integer",
                "description": "The first coil or register that the runtime writes the output \
                    image to when `output_points` is empty, 0 to 65535. It writes as many as the \
                    image holds, and they must end by address 65535; `write_single_coil` writes \
                    only the image's first bit, and `write_single_register` its first two bytes. \
                    Absent: 0."
            },
            "timeout_ms": {
                "type": "integer",
                "description": "How long the connection and each response may take, in \
                    milliseconds, at least 1. Absent: 500."
            },
            "on_error": {
                "type": "string",
                "description": "What a failed read or write does: `fault` faults the resource, \
                    and `warn` (also written `warning`) and `ignore` keep it running with the \
                    driver's health degraded. Absent: `fault`."
            },
            "input_function": {
                "type": "string",
                "description": "The function that reads the input image from `input_start`, \
                    and the function of each input point that names none: `read_coils` (FC01), \
                    `read_discrete_inputs` (FC02), `read_holding_registers` (FC03) or \
                    `read_input_registers` (FC04). Each has other names too, such as `fc04`, \
                    `04` or `input_registers` for FC04. Absent: `read_input_registers`."
            },
            "output_function": {
                "type": "string",
                "description": "The function that writes the output image to `output_start`, \
                    and the function of each output point that names none: `write_single_coil` \
                    (FC05), `write_single_register` (FC06), `write_multiple_coils` (FC15) or \
                    `write_multiple_registers` (FC16). Each has other names too, such as `fc16`, \
                    `16` or `multiple_registers` for FC16. Absent: `write_multiple_registers`."
            },
            "input_points": {
                "type": "array",
                "items": point("reads", "input"),
                "description": "Coils, discrete inputs or registers that the runtime reads one \
                    by one into places of the input image, each with its own type and scaling, in \
                    place of reading the image whole from `input_start`. No two share an address \
                    of one Modbus table or a bit of the image. Absent: none."
            },
            "output_points": {
                "type": "array",
                "items": point("writes", "output"),
                "description": "Coils or registers that the runtime writes one by one from places \
                    of the output image, each with its own type and scaling, in place of writing \
                    the image whole from `output_start`. No two share an address of one Modbus \
                    table or a bit of the image. Absent: none."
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
    let scaling = if image == "input" {
        "the image holds the device's value × `scale` + `offset`"
    } else {
        "the device gets (the image's value − `offset`) / `scale`"
    };
    json!({
        "type": "object",
        "required": ["address", "image_offset"],
        "properties": {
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
                "description": "The bit of a `bool` point in its byte, 0 to 7. Absent: 0."
            },
            "function": {
                "type": "string",
                "description": format!(
                    "The function that {verb} this point, one of those that `{image}_function` \
                     takes. Absent: `{image}_function`."
                )
            },
            "data_type": {
                "type": "string",
                "description": "The point's type: `bool` (also written `boolean` or `coil`), \
                    `u16` (`uint16`, `word`), `i16` (`int16`, `int`), `u32` (`uint32`, `dword`), \
                    `i32` (`int32`, `dint`) or `f32` (`real`, `float`). A coil or a discrete input \
                    is `bool` and a register is a number; a 32-bit type takes two registers, so \
                    not with `write_single_register`. Absent: `bool` for a coil or a discrete \
                    input, `u16` for a register."
            },
            "scale": {
                "type": "number",
                "description": format!(
                    "The factor of the point's value: {scaling}. Finite and not 0, and not for a \
                     `bool` point. Absent: 1."
                )
            },
            "offset": {
                "type": "number",
                "description": format!(
                    "The offset of the point's value: {scaling}. Finite, and not for a `bool` \
                     point. Absent: 0."
                )
            },
            "byte_order": {
                "type": "string",
                "description": "The order of the two bytes of each register: `big`, the high byte \
                    first, or `little`. Absent: `big`."
            },
            "word_order": {
                "type": "string",
                "description": "The order of the two registers of a 32-bit value: `big`, the high \
                    register first, or `little`. Absent: `big`."
            }
        }
    })
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
