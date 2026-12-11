//! The layout of a configuration hover (specification 25 §12.2), on a small schema written for the
//! purpose: the name line; the description without its default; the values of a setting of fixed
//! choices; the settings of a section, of each entry of a list of sections or of a table of names,
//! and of an entry that the user names; and the default on a line of its own. Each expected text is
//! written out by hand from the schema below; the settings of a table come in the order of their
//! names, as the schema's table of properties keeps them.

use std::sync::LazyLock;

use serde_json::{json, Value};

use super::describe;

static SCHEMA: LazyLock<Value> = LazyLock::new(|| {
    json!({
        "type": "object",
        "properties": {
            "web": {
                "type": "object",
                "description":
                    "The web server, which serves the pages.\nAbsent: the server is off.",
                "required": ["listen"],
                "properties": {
                    "auth": {
                        "type": ["string", "null"],
                        "description": "Who may use the pages. Absent: `local`.",
                        "oneOf": [
                            { "const": "local", "description": "A browser on this computer." },
                            { "const": "token", "description": "A client that sends the token." }
                        ]
                    },
                    "listen": {
                        "type": "string",
                        "description":
                            "The address, written\n`host:port`. Such as `0.0.0.0:8080`."
                    },
                    "open": {
                        "type": "boolean",
                        "description":
                            "Whether the server runs. It serves the pages. Absent: `true`."
                    },
                    "retries": {
                        "type": ["integer", "null"],
                        "description": "How often a request is tried again. Absent: none."
                    },
                    "tls": {
                        "type": "object",
                        "description": "The certificate set of the server. Absent: TLS\nis off.",
                        "properties": {
                            "cert_path": { "type": "string", "description": "The certificate." }
                        }
                    }
                }
            },
            "mode": {
                "anyOf": [{ "$ref": "#/$defs/Mode" }, { "type": "null" }],
                "description": "How the runtime runs. Absent: `production`."
            },
            "level": {
                "enum": ["info", "debug"],
                "description": "How much the log says. Absent: `info`."
            },
            "stop_bits": {
                "type": "integer",
                "enum": [1, 2],
                "description": "The stop bits of a character. Absent: `1`."
            },
            "tasks": {
                "type": "object",
                "description": "The tasks, one `[tasks.<name>]` each.",
                "additionalProperties": { "$ref": "#/$defs/Task" }
            },
            "drivers": {
                "type": "array",
                "description": "The drivers, one `[[drivers]]` each.",
                "items": { "$ref": "#/$defs/Driver" }
            },
            "bindings": {
                "type": "object",
                "description": "The bindings, each `\"<variable>\" = \"<address>\"`.",
                "additionalProperties": { "type": "string" }
            },
            "levels": {
                "type": "object",
                "description": "The level of each logger, such as `net = \"debug\"`.",
                "additionalProperties": {
                    "type": "string",
                    "description": "The logger's level.",
                    "oneOf": [
                        { "const": "info", "description": "Some messages." },
                        { "const": "debug", "description": "All messages." }
                    ]
                }
            }
        },
        "$defs": {
            "Mode": {
                "oneOf": [
                    {
                        "type": "string",
                        "const": "production",
                        "description": "The program runs as built."
                    },
                    {
                        "type": "string",
                        "const": "debug",
                        "description": "The debugger may stop the program."
                    }
                ]
            },
            "Task": {
                "type": "object",
                "required": ["priority"],
                "properties": {
                    "interval": {
                        "type": "string",
                        "description": "How often the task runs, such as `10ms`. Absent: the task \
                            runs on its event."
                    },
                    "priority": {
                        "type": "integer",
                        "description": "The task's priority, 0 or more; 0 is the highest."
                    }
                }
            },
            "Driver": {
                "type": "object",
                "required": ["name"],
                "properties": {
                    "name": { "type": "string", "description": "The driver's name." }
                }
            }
        }
    })
});

fn hover(path: &[&str]) -> Option<String> {
    let path: Vec<String> = path.iter().map(|part| (*part).to_owned()).collect();
    describe(&SCHEMA, &path)
}

/// The Markdown of a hover, one line each; an empty line parts two paragraphs.
fn shows(lines: &[&str]) -> Option<String> {
    Some(lines.join("\n"))
}

/// A heading lists its settings, one bullet each: the name, the kind, `required` where the table
/// must give it, the values of a setting of fixed choices or else the first sentence of its
/// description, and its default, each on one line although the description breaks lines; a
/// sub-section is listed as a section. The heading's own default stands on the last line. Wrong
/// behaviour caught: the settings hidden in a paragraph, a whole description in the list, a
/// required setting not marked, the default left in the text, or an entry broken over lines.
#[test]
fn a_heading_lists_its_settings_with_their_kinds_and_defaults() {
    assert_eq!(
        hover(&["web"]),
        shows(&[
            "**`web`** · section · optional",
            "",
            "The web server, which serves the pages.",
            "",
            "**Settings**",
            "- **`auth`** · text: `\"local\"` or `\"token\"`. Default: `\"local\"`.",
            "- **`listen`** · text · required: The address, written `host:port`.",
            "- **`open`** · `true` or `false`: Whether the server runs. Default: `true`.",
            "- **`retries`** · whole number: How often a request is tried again. Default: none.",
            "- **`tls`** · section: The certificate set of the server. Default: TLS is off.",
            "",
            "**Default:** the server is off.",
        ])
    );
}

/// A setting of fixed choices lists its values, each in quotes as the file writes a text, with
/// what it means, and its default is the value as the file writes it. Wrong behaviour caught: the
/// values left in the description, a value shown without its quotes, so that the user writes it
/// bare, or the default shown as a word of the text.
#[test]
fn a_setting_of_fixed_choices_lists_its_values() {
    assert_eq!(
        hover(&["web", "auth"]),
        shows(&[
            "**`web.auth`** · text · optional",
            "",
            "Who may use the pages.",
            "",
            "**Values**",
            "- **`\"local\"`**: A browser on this computer.",
            "- **`\"token\"`**: A client that sends the token.",
            "",
            "**Default:** `\"local\"`",
        ])
    );
}

/// The values come also from an enumeration that the setting refers to, as a Rust enumeration's
/// schema reads, and from a plain list of values, a text's in quotes and a number's as it is; a
/// value without a meaning is listed alone. Wrong behaviour caught: no values for an optional
/// enumeration, a setting without a type of its own shown without a kind, or a number in quotes.
#[test]
fn the_values_of_an_enumeration_and_of_a_list_of_values_are_listed() {
    assert_eq!(
        hover(&["mode"]),
        shows(&[
            "**`mode`** · text · optional",
            "",
            "How the runtime runs.",
            "",
            "**Values**",
            "- **`\"production\"`**: The program runs as built.",
            "- **`\"debug\"`**: The debugger may stop the program.",
            "",
            "**Default:** `\"production\"`",
        ])
    );
    assert_eq!(
        hover(&["level"]),
        shows(&[
            "**`level`** · text · optional",
            "",
            "How much the log says.",
            "",
            "**Values**",
            "- **`\"info\"`**",
            "- **`\"debug\"`**",
            "",
            "**Default:** `\"info\"`",
        ])
    );
    assert_eq!(
        hover(&["stop_bits"]),
        shows(&[
            "**`stop_bits`** · whole number · optional",
            "",
            "The stop bits of a character.",
            "",
            "**Values**",
            "- **`1`**",
            "- **`2`**",
            "",
            "**Default:** `1`",
        ])
    );
}

/// A table of names and a list of sections list the settings of each entry, and an entry that the
/// user names in a heading, such as `[tasks.Fast]`, lists its settings; a setting below it is
/// named with the user's name. Wrong behaviour caught: a table of tasks without the settings that
/// a task takes, or a task's heading without a hover.
#[test]
fn entries_list_the_settings_that_each_entry_takes() {
    let task_settings = [
        "- **`interval`** · text: How often the task runs, such as `10ms`. Default: the task runs \
         on its event.",
        "- **`priority`** · whole number · required: The task's priority, 0 or more; 0 is the \
         highest.",
    ];
    let mut tasks = vec![
        "**`tasks`** · table of names and sections · optional",
        "",
        "The tasks, one `[tasks.<name>]` each.",
        "",
        "**Settings of each entry**",
    ];
    tasks.extend(task_settings);
    assert_eq!(hover(&["tasks"]), shows(&tasks));
    let mut task = vec!["**`tasks.Fast`** · section · optional", "", "**Settings**"];
    task.extend(task_settings);
    assert_eq!(hover(&["tasks", "Fast"]), shows(&task));
    assert_eq!(
        hover(&["tasks", "Fast", "priority"]),
        shows(&[
            "**`tasks.Fast.priority`** · whole number · required",
            "",
            "The task's priority, 0 or more; 0 is the highest.",
        ])
    );
    assert_eq!(
        hover(&["drivers"]),
        shows(&[
            "**`drivers`** · list of sections · optional",
            "",
            "The drivers, one `[[drivers]]` each.",
            "",
            "**Settings of each entry**",
            "- **`name`** · text · required: The driver's name.",
        ])
    );
}

/// A table of names whose values are texts lists no settings, and a name in it, which the user
/// chooses and which is no section, has no hover. Wrong behaviour caught: an empty list of
/// settings, or a binding's variable described as a setting of the file.
#[test]
fn a_name_whose_value_is_no_table_has_no_hover() {
    assert_eq!(
        hover(&["bindings"]),
        shows(&[
            "**`bindings`** · table of names and texts · optional",
            "",
            "The bindings, each `\"<variable>\" = \"<address>\"`.",
        ])
    );
    assert_eq!(hover(&["bindings", "Pal1.part_present"]), None);
    assert_eq!(hover(&["tasks", "Fast", "speed"]), None);
}

/// A table of names whose values are of fixed choices lists the values of each entry, and a name
/// in it, which the user chooses, is described by its values. Wrong behaviour caught: the
/// severities of `[diagnostics.severity_overrides]` of `trust-lsp.toml` not listed, or a
/// diagnostic's code in it without a hover.
#[test]
fn a_name_whose_value_is_of_fixed_choices_is_described_by_the_values() {
    assert_eq!(
        hover(&["levels"]),
        shows(&[
            "**`levels`** · table of names and texts · optional",
            "",
            "The level of each logger, such as `net = \"debug\"`.",
            "",
            "**Values of each entry**",
            "- **`\"info\"`**: Some messages.",
            "- **`\"debug\"`**: All messages.",
        ])
    );
    assert_eq!(
        hover(&["levels", "net"]),
        shows(&[
            "**`levels.net`** · text · optional",
            "",
            "The logger's level.",
            "",
            "**Values**",
            "- **`\"info\"`**: Some messages.",
            "- **`\"debug\"`**: All messages.",
        ])
    );
}
