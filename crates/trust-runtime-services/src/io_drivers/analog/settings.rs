//! The description of each setting of the `analog` driver's `params` table in `io.toml`, as a JSON
//! Schema, for the language server's hover (specification 14 §6.6.12; specification 25 §12.2).
//! The keys are those that [`AnalogParams`](super::AnalogParams) reads, which a test ties to the
//! schema, and the descriptions follow specification 11 §6.5.

use serde_json::{json, Value};

/// The JSON Schema of the `analog` driver's settings: each key that the driver reads, the kind of
/// value it takes, whether a table must give it, and what it does.
#[must_use]
pub fn settings_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "inputs": {
                "type": "array",
                "items": input(),
                "description": "The analog inputs, each read at the start of each cycle into a \
                    word of the input image: the voltage at its line in millivolts. No two inputs \
                    share a byte. Absent: none."
            },
            "outputs": {
                "type": "array",
                "items": output(),
                "description": "The analog outputs, each driven after the tasks ran to the \
                    millivolts of a word of the output image; an output is written only when its \
                    value changes. No two outputs share a byte. Absent: none."
            }
        }
    })
}

/// The schema of an entry of `inputs`.
fn input() -> Value {
    json!({
        "type": "object",
        "required": ["address", "line"],
        "properties": {
            "address": {
                "type": "string",
                "description": "The word of the input image that the input's value goes to, a \
                    concrete `%IW` address such as `%IW0`: the voltage at the line in millivolts, \
                    as an `INT`, so a voltage beyond -32768 or 32767 millivolts reads as that \
                    limit. A word takes two bytes, so `%IW1` overlaps `%IW0` and is refused \
                    beside it, while `%IW2` is not."
            },
            "line": {
                "type": "string",
                "description": "The input's line, as text: on a microcontroller a pin of its \
                    analog-to-digital converter, such as `\"GPIO2\"`, read with the chip's \
                    calibration; on Linux an IIO input channel, such as \
                    `\"iio:device0/in_voltage1\"`, whose value is `(raw + offset) × scale` \
                    rounded to the nearest millivolt: `raw` from the channel's `_raw` file, \
                    `offset` and `scale` (millivolts per count) from its `_offset` and `_scale` \
                    files or, where it has none, the device's `in_voltage_offset` and \
                    `in_voltage_scale`, read when the driver starts. No offset is 0, and a \
                    channel without a scale is refused. A differential channel, such as \
                    `in_voltage0-voltage1`, is refused. No other entry of the driver uses the \
                    same line."
            }
        }
    })
}

/// The schema of an entry of `outputs`.
fn output() -> Value {
    json!({
        "type": "object",
        "required": ["address", "line"],
        "properties": {
            "address": {
                "type": "string",
                "description": "The word of the output image that drives the line, a concrete \
                    `%QW` address such as `%QW0`: the millivolts that the line is driven to, as \
                    an `INT`. A word takes two bytes, so `%QW1` overlaps `%QW0` and is refused \
                    beside it, while `%QW2` is not."
            },
            "line": {
                "type": "string",
                "description": "The output's line, as text: on a microcontroller the pin of its \
                    digital-to-analog converter, which a chip without one refuses; on Linux an \
                    IIO output channel, such as `\"iio:device0/out_voltage0\"`, written as \
                    `round(mV / scale) − offset`, with `scale` and `offset` from the channel's \
                    `_scale` and `_offset` files or, where it has none, the device's \
                    `out_voltage_scale` and `out_voltage_offset`, as for an input. No other \
                    entry of the driver uses the same line."
            },
            "initial": {
                "type": "integer",
                "description": "The millivolts that the line is driven to from the driver's \
                    start until the runtime first writes the outputs, at the end of the first \
                    cycle: a whole number from -32768 to 32767. Absent: `0`."
            }
        }
    })
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
