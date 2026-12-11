//! The description of each setting of the `counter` driver's `params` table in `io.toml`, as a
//! JSON Schema, for the language server's hover (specification 14 §6.6.12; specification 25
//! §12.2). The keys are those that [`CounterParams`](super::CounterParams) reads, which a test
//! ties to the schema, and the descriptions follow specification 11 §6.5.

use serde_json::{json, Value};

use crate::choices::{one_of, Choice};

/// The ways of counting of an entry's `mode`, written exactly so.
pub(super) const MODE: [Choice; 2] = [
    Choice::new(
        "pulse",
        "Counts the edges of `line` that `edge` names, upward.",
    ),
    Choice::new(
        "quadrature",
        "An encoder's A at `line` and B at `line_b`: one count at each edge of either line, up \
         while A leads B and down while B leads A, so four counts for each cycle of A.",
    ),
];

/// The edges of an entry's `edge`, written exactly so.
pub(super) const EDGE: [Choice; 3] = [
    Choice::new("rising", "Counts each rising edge."),
    Choice::new("falling", "Counts each falling edge."),
    Choice::new("both", "Counts every edge."),
];

/// The JSON Schema of the `counter` driver's settings: each key that the driver reads, the kind of
/// value it takes, whether a table must give it, and what it does.
#[must_use]
pub fn settings_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "inputs": {
                "type": "array",
                "items": input(),
                "description": "The counter inputs, each read at the start of each cycle into a \
                    double word of the input image: the count since the driver started. A \
                    microcontroller counts with a 16-bit hardware counter, so at most 32767 \
                    counts may arrive between two cycles. No two inputs share a byte. Absent: \
                    none."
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
                "description": "The double word of the input image that the count goes to, a \
                    concrete `%ID` address such as `%ID0`: with `pulse` a `UDINT` that wraps from \
                    4294967295 to 0, with `quadrature` a `DINT` that wraps. A double word takes \
                    four bytes, so `%ID2` overlaps `%ID0` and is refused beside it, while `%ID4` \
                    is not."
            },
            "line": {
                "type": "string",
                "description": "The line that the input counts, as text: on a microcontroller \
                    one of its pins, such as `\"GPIO5\"`, the encoder's A with `quadrature`; on \
                    Linux a counter device's count, such as `\"counter0/count0\"`. No other \
                    entry of the driver uses the same line."
            },
            "mode": {
                "type": "string",
                "oneOf": one_of(&MODE),
                "description": "What the input counts. Absent: `pulse`."
            },
            "edge": {
                "type": "string",
                "oneOf": one_of(&EDGE),
                "description": "The edges of `line` that a `pulse` counter counts. A `quadrature` \
                    counter counts every edge of both lines and refuses this setting. Absent: \
                    `rising`."
            },
            "line_b": {
                "type": "string",
                "description": "The encoder's B with `quadrature`, as text: a microcontroller \
                    counts it on a pin of its own, such as `\"GPIO7\"`, and requires it, while \
                    Linux refuses it, as the counter device's own signals are the encoder's \
                    lines. A `pulse` counter counts one line and refuses this setting. No other \
                    entry of the driver uses the same line."
            }
        }
    })
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
