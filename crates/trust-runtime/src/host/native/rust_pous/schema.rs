//! The description of `trust.toml`'s settings, which the hover of the file shows (specification 14
//! §6.6.12; specification 48 Appendix B). The file's readers take each key by its name, not into a
//! struct: the build here (`layout.rs`, `mod.rs`, `measured.rs`, `services.rs`,
//! `configuration.rs`), a service through `trust-service`, and `trust-dev service install`. So the
//! description is kept beside the build's readers, and its tests tie its keys to Appendix B and to
//! the settings of a service that the build accepts.

use serde_json::{json, Value};

use crate::config::choices::{one_of, Choice};

/// `[timing] profile`, which the build reads as written.
pub(super) const PROFILE: [Choice; 2] = [
    Choice::new(
        "development",
        "A task whose Rust work, counted from the POUs' budgets, may take longer than its \
         interval, or that calls a Rust POU in a loop without a bound, is a warning of \
         `trust-runtime build`.",
    ),
    Choice::new(
        "production",
        "A task whose Rust work may take longer than its interval, or that calls a Rust POU in a \
         loop without a bound, stops the build of an image without test programs, and so does a \
         Rust POU that the image's tasks run without a current measurement in \
         `[timing.measured]`. The count takes the larger of each POU's budget and its measured \
         time.",
    ),
];

/// The JSON Schema of `trust.toml`: each section and setting that its readers take, with what each
/// does with it.
#[must_use]
pub fn trust_toml_schema() -> Value {
    json!({
        "type": "object",
        "properties": sections(),
        "$defs": definitions(),
    })
}

/// Appendix B's sections of `trust.toml`, each with the settings that its readers take.
fn sections() -> Value {
    json!({
        "rust": {
            "type": "object",
            "description": "Where the project's Rust crate lies.",
            "properties": {
                "crate": {
                    "type": "string",
                    "description": "The folder of the project's Rust crate, inside the \
                        project: `rust`, or `.` for a Rust-first project, whose crate is the \
                        project's own folder and whose configuration this file declares in \
                        `[resource]`, `[tasks]`, `[programs]`, `[globals]` and `[bindings]`. \
                        Absent: `rust`."
                }
            }
        },
        "timing": {
            "type": "object",
            "description": "How the build checks the time that the project's Rust POUs \
                take against the intervals of the tasks that run them.",
            "properties": {
                "profile": {
                    "type": "string",
                    "oneOf": one_of(&PROFILE),
                    "description": "How strictly the build counts the time of the Rust POUs \
                        against the intervals of the tasks that run them. Absent: \
                        `development`."
                },
                "budgets": {
                    "type": "object",
                    "description": "Budgets lowered for a target: for a Rust POU, by its \
                        name, the longest that one call may take on a target, by the target's \
                        triple, such as `\"FILTER_EMA\" = { \"riscv32imac-unknown-none-elf\" = \
                        \"40us\" }`, a duration such as `40us` or `1.5ms`. A budget may be \
                        lowered below the POU's own `#[budget]`, never raised, and a name that \
                        is no Rust POU of the crate is refused.",
                    "additionalProperties": {
                        "type": "object",
                        "additionalProperties": { "type": "string" }
                    }
                },
                "measured": {
                    "type": "object",
                    "description": "The measured times of the Rust POUs, which `trust-dev \
                        rust bench` writes: for a POU, by its name, and a target, by its \
                        triple, the longest call and what it was measured on.",
                    "additionalProperties": {
                        "type": "object",
                        "additionalProperties": { "$ref": "#/$defs/Measurement" }
                    }
                }
            }
        },
        "services": {
            "type": "object",
            "description": "The project's services, one `[services.<name>]` each, whose \
                name is an identifier: programs of their own that work with the runtime \
                through its control endpoint. The build declares a global \
                `<name>_heartbeat : UDINT` for each, which the runtime advances at each \
                heartbeat of the service, and by which a program judges it alive.",
            "additionalProperties": { "$ref": "#/$defs/Service" }
        },
        "resource": {
            "type": "object",
            "description": "The resource of a Rust-first project (`[rust] crate = \".\"`). \
                The build generates the project's configuration in Structured Text from this \
                file; another project declares its configuration in Structured Text.",
            "required": ["name"],
            "properties": {
                "name": {
                    "type": "string",
                    "description": "The resource's name, an identifier."
                }
            }
        },
        "tasks": {
            "type": "object",
            "description": "The tasks of a Rust-first project's resource: one \
                `[tasks.<name>]` each, whose name is an identifier.",
            "additionalProperties": { "$ref": "#/$defs/Task" }
        },
        "programs": {
            "type": "object",
            "description": "The program instances of a Rust-first project's resource: one \
                `[programs.<name>]` each, whose name is an identifier.",
            "additionalProperties": { "$ref": "#/$defs/Program" }
        },
        "globals": {
            "type": "object",
            "description": "The global variables of a Rust-first project's configuration, \
                each `<name> = { type = \"REAL\", init = \"1.5\" }`, whose name is an \
                identifier.",
            "additionalProperties": { "$ref": "#/$defs/Global" }
        },
        "bindings": {
            "type": "object",
            "description": "The I/O of a Rust-first project: a variable of a program \
                instance, `\"<instance>.<variable>\"`, bound to a directly represented \
                variable, such as `\"Pal1.part_present\" = \"%IX0.0\"`.",
            "additionalProperties": { "type": "string" }
        }
    })
}

/// The tables below a name that the user gives: a measurement, a service, a task, a program
/// instance and a global.
fn definitions() -> Value {
    json!({
        "Measurement": {
            "type": "object",
            "required": ["longest", "code"],
            "properties": {
                "longest": {
                    "type": "integer",
                    "minimum": 0,
                    "description": "The longest call that the bench measured, in \
                        nanoseconds."
                },
                "code": {
                    "type": "string",
                    "description": "The SHA-256 of what the program image is built from: \
                        the project's Structured Text sources, its crate's files, truST's \
                        version and the target. A measurement counts for an image built from \
                        the same only."
                },
                "device": {
                    "type": "string",
                    "description": "The identity of the device that the bench measured on."
                }
            }
        },
        "Service": {
            "type": "object",
            "required": ["heartbeat", "credentials"],
            "properties": {
                "package": {
                    "type": "string",
                    "description": "The Cargo package of the service, whose release binary \
                        `trust-dev service install` puts under the computer's service \
                        manager, which requires it."
                },
                "heartbeat": {
                    "type": "string",
                    "description": "How often the service sends its heartbeat, a duration \
                        such as `500ms` or `2s`; the service does not start without it."
                },
                "writes": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "The variables that the service may write, by their \
                        paths, such as `[\"Recipe.target\", \"Line.speed\"]`; every other \
                        variable is the program's own. The build refuses a path that names \
                        nothing, a constant or an instance, and a variable that two services \
                        give. Absent: none."
                },
                "endpoint": {
                    "type": "string",
                    "description": "The runtime's control endpoint that the service \
                        connects to, such as `tcp://127.0.0.1:47800`. Absent: the endpoint \
                        that the project's runtime publishes."
                },
                "credentials": {
                    "type": "string",
                    "description": "The file of the service's token, relative to the \
                        project, with which the service connects: create it with \
                        `trust-runtime ctl service-token <name> --out <file>`. Keep it out \
                        of version control, readable by its owner only (mode 600)."
                }
            }
        },
        "Task": {
            "type": "object",
            "required": ["priority"],
            "properties": {
                "interval": {
                    "type": "string",
                    "description": "How often the task runs, a duration such as `10ms`, \
                        `500us` or `1s`. A task gives `interval` or `event`."
                },
                "event": {
                    "type": "string",
                    "description": "The `BOOL` global whose rising edge runs the task once, \
                        instead of an interval. A task gives `interval` or `event`."
                },
                "priority": {
                    "type": "integer",
                    "minimum": 0,
                    "description": "The task's priority, 0 or more; 0 is the highest, as \
                        in IEC 61131-3."
                }
            }
        },
        "Program": {
            "type": "object",
            "required": ["type", "task"],
            "properties": {
                "type": {
                    "type": "string",
                    "description": "The Rust program that the instance runs: the name of a \
                        `#[trust_program]` of the crate."
                },
                "task": {
                    "type": "string",
                    "description": "The task of `[tasks]` that runs the instance."
                }
            }
        },
        "Global": {
            "type": "object",
            "required": ["type"],
            "properties": {
                "type": {
                    "type": "string",
                    "description": "The variable's type as Structured Text writes it, \
                        such as `REAL` or `ARRAY[0..9] OF INT`."
                },
                "init": {
                    "type": "string",
                    "description": "The variable's initial value as Structured Text \
                        writes it, such as `\"1.5\"`. Absent: its type's initial value."
                }
            }
        }
    })
}

#[cfg(test)]
#[path = "schema_tests.rs"]
mod tests;
