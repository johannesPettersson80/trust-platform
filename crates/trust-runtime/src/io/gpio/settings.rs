//! The description of each setting of the `gpio` driver's `params` table in `io.toml`, as a JSON
//! Schema, for the language server's hover (specification 14 §6.6.12; specification 25 §12.2).
//! The keys are those that the driver takes, which a test ties to the schema, and the
//! descriptions follow specification 11 §6.5.

use serde_json::{json, Value};

use super::GpioDriver;
use crate::config::choices::{one_of, Choice};

/// The backends of `backend`, which the driver reads in any case.
pub(super) const BACKEND: [Choice; 2] = [
    Choice::new(
        "chardev",
        "The Linux GPIO character device that `chip` names.",
    )
    .also(&["libgpiod"]),
    Choice::new("sysfs", "The older interface below `sysfs_base`."),
];

/// What a line of an entry is (specification 11 §6.5; specification 34 TARGET-01).
const LINE: &str = "The line's number, 0 to 4294967295, such as `17` for GPIO17 on a Raspberry \
                    Pi; a project for a microcontroller may give the name of one of its pins \
                    instead, as text such as `\"GPIO18\"` or `\"PD12\"`, which a computer refuses. An \
                    entry gives it or its older name `pin`, and no other entry of the driver uses \
                    the same line.";
/// What an entry's `pin` is.
const PIN: &str = "An older name for `line`, read only where the entry has no `line`.";

impl GpioDriver {
    /// The JSON Schema of the `gpio` driver's settings: each key that the driver takes, the kind
    /// of value it takes, whether a table must give it, and what it does.
    #[must_use]
    pub(crate) fn settings_schema() -> Value {
        json!({
            "type": "object",
            "properties": {
                "backend": {
                    "type": "string",
                    "oneOf": one_of(&BACKEND),
                    "description": "How the driver reaches the lines. The case does not matter. \
                        Absent: `chardev`."
                },
                "chip": {
                    "type": "string",
                    "description": "The GPIO character device whose lines the entries name, \
                        such as `/dev/gpiochip0`; only the `chardev` backend reads it. Absent: \
                        `/dev/gpiochip0`."
                },
                "sysfs_base": {
                    "type": "string",
                    "description": "The folder of the lines of the `sysfs` backend, which alone \
                        reads it. Absent: `/sys/class/gpio`."
                },
                "inputs": {
                    "type": "array",
                    "items": entry("input"),
                    "description": "The lines that the runtime reads into the input image at \
                        the start of each cycle, one bit each. No two inputs share a bit. \
                        Absent: none."
                },
                "outputs": {
                    "type": "array",
                    "items": entry("output"),
                    "description": "The lines that the runtime sets from the output image \
                        after the tasks ran, one bit each; a line is written only when its level \
                        changes. No two outputs share a bit. Absent: none."
                }
            }
        })
    }
}

/// The schema of an entry of `inputs` or of `outputs`.
fn entry(direction: &str) -> Value {
    let input = direction == "input";
    let (address, invert, last) = if input {
        (
            "The bit of the input image that the line sets, a concrete `%IX` address such as \
             `%IX0.0`, whose bit is 0 to 7.",
            "Whether the line's level is inverted before it reaches the image, as for a normally \
             closed contact: `true` or `false`, also a whole number, which is `true` unless 0, or \
             the text `true`, `false`, `1` or `0` in any case. Absent: `false`.",
            (
                "debounce_ms",
                json!({
                    "type": "integer",
                    "description": "How long, in milliseconds, the input keeps a level that it \
                        took before it takes another: a different level read sooner is not \
                        taken, so a bouncing contact gives one change. 0 takes each change at \
                        once. Absent: `0`."
                }),
            ),
        )
    } else {
        (
            "The bit of the output image that sets the line, a concrete `%QX` address such as \
             `%QX0.0`, whose bit is 0 to 7.",
            "Whether the image's bit, and `initial`, are inverted before they set the line, as \
             for a relay that switches on at a low level: `true` or `false`, also a whole number, \
             which is `true` unless 0, or the text `true`, `false`, `1` or `0` in any case. \
             Absent: `false`.",
            (
                "initial",
                json!({
                    "type": "boolean",
                    "description": "The output's value from the driver's start until the \
                        runtime first writes it, which `invert` inverts like the image's bit, so \
                        `false` keeps the output off: `true` or `false`, also a whole number or a \
                        text, as `invert`. Absent: `false`."
                }),
            ),
        )
    };
    let mut schema = json!({
        "type": "object",
        "required": ["address", "line"],
        "properties": {
            "address": { "type": "string", "description": address },
            "line": { "anyOf": [{ "type": "integer" }, { "type": "string" }], "description": LINE },
            "pin": { "anyOf": [{ "type": "integer" }, { "type": "string" }], "description": PIN },
            "invert": { "type": "boolean", "description": invert }
        }
    });
    if let Some(properties) = schema["properties"].as_object_mut() {
        properties.insert(last.0.into(), last.1);
    }
    schema
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
