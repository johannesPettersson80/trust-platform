//! The description of each setting of the `ethercat` driver's `params` table in `io.toml`, as a
//! JSON Schema, for the language server's hover (specification 14 §6.6.12; specification 25
//! §12.2). The keys are those that the driver takes, which a test ties to the schema, and the
//! descriptions follow specification 11 §6.5.

use serde_json::{json, Value};
use trust_runtime_services::io_drivers::ON_ERROR;

use super::EthercatIoDriver;
use crate::config::choices::one_of;

/// What a setting of the simulated bus applies to.
const MOCK: &str = "With `adapter = \"mock\"`";

impl EthercatIoDriver {
    /// The JSON Schema of the `ethercat` driver's settings: each key that the driver takes, the
    /// kind of value it takes, whether a table must give it, and what it does.
    #[must_use]
    pub(crate) fn settings_schema() -> Value {
        json!({
            "type": "object",
            "properties": {
                "adapter": {
                    "type": "string",
                    "description": "The network adapter that the EtherCAT bus is on, such as \
                        `eth0`, or `mock` in any case, a simulated bus for trying a project \
                        without hardware; not empty. A Windows computer takes only `mock`. \
                        Absent: `mock`."
                },
                "timeout_ms": {
                    "type": "integer",
                    "description": "How long, in milliseconds, a read or a write of the bus may \
                        take: one that takes longer is a failure, which `on_error` handles. 0 is \
                        read as 1. Absent: `250`."
                },
                "cycle_warn_ms": {
                    "type": "integer",
                    "description": "How long, in milliseconds, a read or a write may take \
                        before the driver's health shows a warning, which the next read or \
                        write of the same kind within this time ends; 0 is read as 1. Absent: `5`."
                },
                "on_error": {
                    "type": "string",
                    "oneOf": one_of(&ON_ERROR),
                    "description": "What a failed read or write does, also one past `timeout_ms`. \
                        The case does not matter. A bus that cannot be opened or found, or whose \
                        process image differs in size from that of `modules`, always faults. \
                        Absent: `fault`."
                },
                "modules": {
                    "type": "array",
                    "items": module(),
                    "description": "The modules on the bus, at least one: the coupler and its \
                        terminals, in slot order. Each `EL1` terminal gives inputs of the input \
                        image and each `EL2` terminal outputs of the output image. Absent: an \
                        `EK1100`, an `EL1008` and an `EL2008` in slots 0, 1 and 2."
                },
                "mock_inputs": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": format!(
                        "{MOCK}, the frames of input bytes that the simulated bus gives, each \
                         as hex text such as `\"01\"`, spaces allowed: each read takes the next \
                         frame and starts again after the last, cut or filled with zeros to the \
                         input image's size. Absent: none, and every input reads 0."
                    )
                },
                "mock_latency_ms": {
                    "type": "integer",
                    "description": format!(
                        "{MOCK}, how long, in milliseconds, each read and each write of the \
                         simulated bus takes, to try `cycle_warn_ms` and `timeout_ms`. Absent: `0`."
                    )
                },
                "mock_fail_read": {
                    "type": "boolean",
                    "description": format!(
                        "{MOCK}, whether every read of the simulated bus fails, to try \
                         `on_error`. Absent: `false`."
                    )
                },
                "mock_fail_write": {
                    "type": "boolean",
                    "description": format!(
                        "{MOCK}, whether every write of the simulated bus fails, to try \
                         `on_error`. Absent: `false`."
                    )
                },
                "selected_channels": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "The channels chosen with Add channels in Devices & \
                        Connections, by their paths, such as `ethercat.slot1.channel0`, which \
                        the panel shows as chosen; the driver does not read them. Absent: none."
                }
            }
        })
    }
}

/// The schema of an entry of `modules`.
fn module() -> Value {
    json!({
        "type": "object",
        "required": ["model"],
        "properties": {
            "model": {
                "type": "string",
                "description": "The terminal's model, in any case: `EK1100`, the bus coupler, or \
                    one that begins with `EL1`, a digital input terminal such as `EL1008`, or \
                    `EL2`, a digital output terminal such as `EL2008`."
            },
            "slot": {
                "type": "integer",
                "description": "The terminal's position on the bus, 0 to 65535; the driver \
                    takes the modules in slot order. Absent: the module's place in `modules`, \
                    counted from 0."
            },
            "channels": {
                "type": "integer",
                "description": "How many inputs or outputs the module has, 0 to 65535, with 0 \
                    read as 1, and exactly 1 for the coupler. Absent: 1 for the coupler and 8 \
                    for a terminal."
            }
        }
    })
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
