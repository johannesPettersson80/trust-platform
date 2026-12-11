//! The hover of a key in `opcua_client.toml` (specification 14 §6.6.12, specification 25 §12.2):
//! its full name, the kind of value it takes, whether the file must give it, and its description.
//! Each expected text is the runtime's description of the setting, written out by hand from the
//! field that it reads the setting into; each kind and requirement follows from that field's type.

use std::sync::LazyLock;

use serde_json::Value;

use super::describe;

static SCHEMA: LazyLock<Value> = LazyLock::new(trust_runtime::opcua::opcua_client_toml_schema);

/// The hover of `path` as its reader sees it: its paragraphs, each with its line breaks read as
/// spaces, as Markdown shows them.
fn hover(path: &[&str]) -> Option<Vec<String>> {
    let path: Vec<String> = path.iter().map(|part| (*part).to_owned()).collect();
    describe(&SCHEMA, &path).map(|hover| {
        hover
            .split("\n\n")
            .map(|paragraph| paragraph.split('\n').collect::<Vec<_>>().join(" "))
            .collect()
    })
}

fn shows(lines: &[&str]) -> Option<Vec<String>> {
    Some(lines.iter().map(|line| (*line).to_owned()).collect())
}

/// The file's list of connections and a connection's list of points are both required, as the
/// runtime refuses a file without connections and a connection without points. Wrong behaviour
/// caught: either list called optional, or a list without a hover.
#[test]
fn the_lists_of_connections_and_points_are_required() {
    assert_eq!(
        hover(&["connections"]),
        shows(&[
            "**`connections`** · list of sections · required",
            "The OPC UA servers that the runtime connects to, one entry for each, with the nodes \
             that it binds there. The file has at least one.",
        ])
    );
    assert_eq!(
        hover(&["connections", "points"]),
        shows(&[
            "**`connections[].points`** · list of sections · required",
            "The nodes that the connection reads, and where allowed writes, each bound to a \
             global variable of the program. A connection has at least one.",
        ])
    );
}

/// A connection's `security_policy` names its three values and the modes that each goes with,
/// and the hover of its `password` says that the file holds it as plain text; a key that the file
/// does not accept has no hover. Wrong behaviour caught: a hover that leaves out which policy goes
/// with which mode, a pair that the runtime refuses, one that hides how the password is kept, or
/// one for a misspelt key.
#[test]
fn a_connections_security_and_password_say_what_the_runtime_requires() {
    assert_eq!(
        hover(&["connections", "security_policy"]),
        shows(&[
            "**`connections[].security_policy`** · text · optional",
            "The security policy of the connection's messages: `none`, `basic256sha256` or \
             `aes128sha256rsaoaep`. `none` goes with `security_mode = \"none\"`, the other two \
             with `sign` or `sign_and_encrypt`. The case, `-` and `_` do not matter. Absent: \
             `none`.",
        ])
    );
    assert_eq!(
        hover(&["connections", "password"]),
        shows(&[
            "**`connections[].password`** · text · optional",
            "The password for `username`, for `auth = \"username\"`, which needs it. The file \
             holds it as plain text. `anonymous` takes none.",
        ])
    );
    assert_eq!(hover(&["connections", "certificate"]), None);
}

/// A point's `type` names every spelling that the runtime reads and how it matches the variable,
/// and its `access` says that a point that only writes is refused. Wrong behaviour caught: a
/// spelling that the runtime reads missing from the hover, or `write` offered as an access that
/// loads.
#[test]
fn a_points_type_and_access_say_what_they_take() {
    assert_eq!(
        hover(&["connections", "points", "type"]),
        shows(&[
            "**`connections[].points[].type`** · text · required",
            "The node's data type, in any case:",
            "- `bool` or `boolean`; - `int` or `int16`, `dint` or `int32`, `lint` or `int64`; \
             - `uint` or `uint16`, `udint` or `uint32`, `ulint` or `uint64`; - `real`, `float` \
             or `float32`, `lreal`, `double` or `float64`; - `string`.",
            "The variable that `var` names has the matching IEC type, such as `REAL` for `real`.",
        ])
    );
    assert_eq!(
        hover(&["connections", "points", "access"]),
        shows(&[
            "**`connections[].points[].access`** · text · optional",
            "Which way the value goes: `read`, from the node into the variable, or `read_write`, \
             which also writes the variable's value to the node. A point that only writes is \
             refused, as the runtime reads a node before it reports it good. Not together with \
             `writable`. Absent: `read`.",
        ])
    );
}
