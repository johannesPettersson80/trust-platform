//! The description of each setting of the `can` driver's `params` table in `io.toml`, as a JSON
//! Schema, for the language server's hover (specification 14 §6.6.12; specification 25 §12.2).
//! The keys are those that [`CanParams`](super::CanParams) reads, which a test ties to the schema,
//! and the descriptions follow specification 11 §6.5.

use serde_json::{json, Value};

/// What a frame's `id` is (CAN 2.0, ISO 11898-1).
const ID: &str = "The frame's identifier: 0 to 0x7FF (2047), or to 0x1FFFFFFF (536870911) with \
                  `extended = true`, such as `0x181`, written in hexadecimal or in decimal.";

/// What a frame's `extended` is.
const EXTENDED: &str = "Whether `id` is a 29-bit identifier, of CAN 2.0B, rather than an 11-bit \
                        one: `true` or `false`. Absent: `false`.";

/// The JSON Schema of the `can` driver's settings: each key that the driver reads, the kind of
/// value it takes, whether a table must give it, and what it does.
#[must_use]
pub fn settings_schema() -> Value {
    json!({
        "type": "object",
        "required": ["bitrate", "line"],
        "properties": {
            "line": {
                "type": "string",
                "description": "The CAN controller, as text: on a microcontroller one of its \
                    controllers, such as `\"TWAI0\"`, with `tx` and `rx` naming the pins wired \
                    to the transceiver; on Linux a SocketCAN interface, such as `\"can0\"`."
            },
            "tx": {
                "type": "string",
                "description": "On a microcontroller, required: the pin that goes to the \
                    transceiver's input, such as `\"GPIO10\"`. Linux refuses it, as the interface \
                    has its own pins. No other setting of the driver names the same pin."
            },
            "rx": {
                "type": "string",
                "description": "On a microcontroller, required: the pin that comes from the \
                    transceiver's output, such as `\"GPIO11\"`. Linux refuses it, as the \
                    interface has its own pins. No other setting of the driver names the same \
                    pin."
            },
            "bitrate": {
                "type": "integer",
                "description": "The bus's bit rate in bit/s: 10000, 20000, 50000, 100000, \
                    125000, 250000, 500000, 800000 or 1000000, the rates of CiA 301. A \
                    microcontroller refuses a rate that its clock cannot make. On Linux the \
                    interface's rate is the operating system's, set with `ip link`: the driver \
                    refuses another rate and an interface that is down, and takes an interface \
                    without a rate, such as `vcan0`."
            },
            "on_error": {
                "type": "string",
                "description": "What an error does: `fault`, `warn` (also written `warning`) \
                    or `ignore`, in any case. An error is a bus-off, a receive whose frame did \
                    not come within its `timeout_ms` and, on Linux, a send or a receive that the \
                    interface fails. `fault` faults the driver's health and the resource, while \
                    `warn` and `ignore` keep the resource running with the driver's health \
                    degraded. Absent: `fault`."
            },
            "receive": {
                "type": "array",
                "items": receive(),
                "description": "The frames that the runtime receives into the input image: at \
                    the start of each cycle, the newest frame with an entry's `id` writes its \
                    data to the entry's bytes. No two receives have the same `id` and \
                    `extended`, and no two share a byte. Absent: none."
            },
            "transmit": {
                "type": "array",
                "items": transmit(),
                "description": "The frames that the runtime sends from the output image, each \
                    every `period_ms` with its entry's bytes. The safe state of a stop or a fault \
                    sends every frame at once with the safe values, and then every `period_ms` \
                    while the resource stays stopped or faulted; without `[[io.safe_state]]` the \
                    frames stop. No two transmits have the same `id` and `extended`, and no two \
                    share a byte, while a receive may have the same `id`. Absent: none."
            }
        }
    })
}

/// The schema of an entry of `receive`.
fn receive() -> Value {
    json!({
        "type": "object",
        "required": ["address", "id", "length"],
        "properties": {
            "id": { "type": "integer", "description": ID },
            "extended": { "type": "boolean", "description": EXTENDED },
            "address": {
                "type": "string",
                "description": "The first byte of the input image that the frame's data goes \
                    to, a concrete `%IB` address such as `%IB16`: the frame writes `length` bytes \
                    from it, and zeros where its data is shorter."
            },
            "length": {
                "type": "integer",
                "description": "How many bytes of the input image the frame writes, a whole \
                    number from 0 to 8."
            },
            "timeout_ms": {
                "type": "integer",
                "description": "The milliseconds without the frame, from 1 to 60000, after \
                    which the driver reports the error `no frame <id> for <timeout_ms> ms` under \
                    `on_error`, until the next frame comes. Absent: no timeout."
            }
        }
    })
}

/// The schema of an entry of `transmit`.
fn transmit() -> Value {
    json!({
        "type": "object",
        "required": ["address", "id", "length", "period_ms"],
        "properties": {
            "id": { "type": "integer", "description": ID },
            "extended": { "type": "boolean", "description": EXTENDED },
            "address": {
                "type": "string",
                "description": "The first byte of the output image that the frame sends, a \
                    concrete `%QB` address such as `%QB16`, with the `length` bytes from it."
            },
            "length": {
                "type": "integer",
                "description": "How many bytes of the output image the frame sends, a whole \
                    number from 0 to 8."
            },
            "period_ms": {
                "type": "integer",
                "description": "How often the frame is sent, in milliseconds: a whole number \
                    from 1 to 60000."
            }
        }
    })
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
