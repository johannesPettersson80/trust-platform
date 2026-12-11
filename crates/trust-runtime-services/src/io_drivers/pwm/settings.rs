//! The description of each setting of the `pwm` driver's `params` table in `io.toml`, as a JSON
//! Schema, for the language server's hover (specification 14 §6.6.12; specification 25 §12.2).
//! The keys are those that [`PwmParams`](super::PwmParams) reads, which a test ties to the schema,
//! and the descriptions follow specification 11 §6.5.

use serde_json::{json, Value};

/// The JSON Schema of the `pwm` driver's settings: each key that the driver reads, the kind of
/// value it takes, whether a table must give it, and what it does.
#[must_use]
pub fn settings_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "outputs": {
                "type": "array",
                "items": output(),
                "description": "The PWM outputs, each driven after the tasks ran at its \
                    frequency with the duty cycle of a word of the output image; an output is \
                    written only when its value changes. No two outputs share a byte. Absent: \
                    none."
            }
        }
    })
}

/// The schema of an entry of `outputs`.
fn output() -> Value {
    json!({
        "type": "object",
        "required": ["address", "frequency_hz", "line"],
        "properties": {
            "address": {
                "type": "string",
                "description": "The word of the output image that holds the duty cycle in \
                    hundredths of a percent, a concrete `%QW` address such as `%QW0`: 0 is off, \
                    5000 is half and 10000 is fully on, as a `UINT`, and a larger value drives \
                    100 %. A word takes two bytes, so `%QW1` overlaps `%QW0` and is refused \
                    beside it, while `%QW2` is not."
            },
            "line": {
                "type": "string",
                "description": "The output's line, as text: on a microcontroller one of its \
                    pins, such as `\"GPIO4\"`; on Linux a sysfs PWM channel, such as \
                    `\"pwmchip0/pwm1\"`, which the driver exports and sets through its `period`, \
                    `duty_cycle` and `enable`. No other entry of the driver uses the same line."
            },
            "frequency_hz": {
                "type": "integer",
                "description": "The output's frequency in hertz, a whole number from 1 to \
                    1000000. The driver makes it with the finest duty resolution that the \
                    hardware has there and refuses a frequency that the hardware cannot make; on \
                    a microcontroller, outputs of one frequency share a timer. On Linux the \
                    period is 1000000000 / `frequency_hz` nanoseconds, rounded down."
            },
            "initial": {
                "type": "integer",
                "description": "The duty cycle, in hundredths of a percent, from the driver's \
                    start until the runtime first writes the outputs, at the end of the first \
                    cycle: a whole number from 0 to 10000. Absent: `0`."
            }
        }
    })
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
