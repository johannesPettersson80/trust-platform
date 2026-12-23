//! The hover of a key in `opcua_client.toml` (specification 14 §6.6.12, specification 25 §12.2), in
//! the layout that it gives: its full name, the kind of value it takes, whether the file must give
//! it, and its description without its default; the values of a setting of fixed choices, each with
//! what it means; the settings of a section, one line each; and the default on a line of its own.
//! Each expected text is the runtime's description of the setting, written out by hand from the
//! field that it reads the setting into, and each value's meaning from the list of the setting's
//! values beside its check; each kind and requirement follows from that field's type.

use std::sync::LazyLock;

use serde_json::Value;

use super::{as_read, describe};

static SCHEMA: LazyLock<Value> = LazyLock::new(trust_runtime::opcua::opcua_client_toml_schema);

/// The hover of `path` as its reader sees it ([`as_read`]).
fn hover(path: &[&str]) -> Option<Vec<String>> {
    let path: Vec<String> = path.iter().map(|part| (*part).to_owned()).collect();
    describe(&SCHEMA, &path).map(|hover| as_read(&hover))
}

fn shows(lines: &[&str]) -> Option<Vec<String>> {
    Some(lines.iter().map(|line| (*line).to_owned()).collect())
}

/// The file's list of connections and a connection's list of points are both required, as the
/// runtime refuses a file without connections and a connection without points; each lists the
/// settings of its entries. Wrong behaviour caught: either list called optional, a list without a
/// hover, or a list without the settings that its entries take.
#[test]
fn the_lists_of_connections_and_points_are_required() {
    assert_eq!(
        hover(&["connections"]),
        shows(&[
            "**`connections`** · list of sections · required",
            "The OPC UA servers that the runtime connects to, one entry for each, with the nodes \
             that it binds there. The file has at least one.",
            "**Settings of each entry**",
            "- **`auth`** · text: `\"anonymous\"` or `\"username\"`. Default: `\"anonymous\"`.",
            "- **`endpoint_url`** · text · required: The server's endpoint: `opc.tcp://` followed \
             by its host and, usually, its port, such as `opc.tcp://192.168.10.20:4840`.",
            "- **`name`** · text · required: The connection's name, unique in the file, by which \
             the runtime's status and messages name it.",
            "- **`password`** · text: The password for `username`, for `auth = \"username\"`, \
             which needs it.",
            "- **`points`** · list of sections · required: The nodes that the connection reads, \
             and where allowed writes, each bound to a global variable of the program.",
            "- **`poll_interval_ms`** · whole number: How often, in milliseconds, the server sends \
             the connection's changed values and samples them: the publishing interval of the \
             connection's subscription. Default: `250`.",
            "- **`security_mode`** · text: `\"none\"`, `\"sign\"` or `\"sign_and_encrypt\"`. \
             Default: `\"none\"`.",
            "- **`security_policy`** · text: `\"none\"`, `\"basic256sha256\"` or \
             `\"aes128sha256rsaoaep\"`. Default: `\"none\"`.",
            "- **`timeout_ms`** · whole number: How long, in milliseconds, the connection may hear \
             nothing from the server, neither a changed value nor its clock, before its values \
             count as stale; never less than three publishing intervals. Default: `2000`.",
            "- **`trust_server_certificate`** · `true` or `false`: `true` trusts the server's \
             certificate without checking it, and moves a server certificate that the client \
             rejected before into its trusted certificates. Default: `false`: the server's \
             certificate must already be trusted.",
            "- **`username`** · text: The user name that the runtime logs in with, for `auth = \
             \"username\"`, which needs it.",
        ])
    );
    assert_eq!(
        hover(&["connections", "points"]),
        shows(&[
            "**`connections[].points`** · list of sections · required",
            "The nodes that the connection reads, and where allowed writes, each bound to a global \
             variable of the program. A connection has at least one.",
            "**Settings of each entry**",
            "- **`access`** · text: `\"read\"` or `\"read_write\"`. Default: `\"read\"`.",
            "- **`node_id`** · text · required: The node's ID on the server, such as \
             `ns=2;s=Line1.Temperature` or `ns=3;i=1001`.",
            "- **`type`** · text · required: `\"bool\"`, `\"sint\"`, `\"int\"`, `\"dint\"`, \
             `\"lint\"`, `\"usint\"`, `\"uint\"`, `\"udint\"`, `\"ulint\"`, `\"real\"`, `\"lreal\"` \
             or `\"string\"`.",
            "- **`var`** · text · required: The global variable of the program that the node \
             binds, which the program declares with a type that fits `type`.",
            "- **`writable`** · `true` or `false`: The older form of `access`: `true` is \
             `read_write` and `false` is `read`.",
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
            "The security policy of the connection's messages. The case, `-` and `_` do not \
             matter.",
            "**Values**",
            "- **`\"none\"`**: No security. Only with `security_mode = \"none\"`.",
            "- **`\"basic256sha256\"`**: Basic256Sha256. With `security_mode` `sign` or \
             `sign_and_encrypt`. Also written `Basic256Sha256`.",
            "- **`\"aes128sha256rsaoaep\"`**: Aes128_Sha256_RsaOaep. With `security_mode` `sign` \
             or `sign_and_encrypt`. Also written `Aes128_Sha256_RsaOaep`.",
            "**Default:** `\"none\"`",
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
            "The node's data type, which matches the IEC type of the variable that `var` names. \
             The case does not matter.",
            "**Values**",
            "- **`\"bool\"`**: Boolean, for a `BOOL` variable. Also written `boolean`.",
            "- **`\"sint\"`**: 8-bit integer, for a `SINT` variable. Also written `sbyte` or \
             `int8`.",
            "- **`\"int\"`**: 16-bit integer, for an `INT` or a `SINT` variable. Also written \
             `int16`.",
            "- **`\"dint\"`**: 32-bit integer, for a `DINT` variable. Also written `int32`.",
            "- **`\"lint\"`**: 64-bit integer, for a `LINT` variable. Also written `int64`.",
            "- **`\"usint\"`**: Unsigned 8-bit integer, for a `USINT` or a `BYTE` variable. Also \
             written `byte` or `uint8`.",
            "- **`\"uint\"`**: Unsigned 16-bit integer, for a `UINT`, `USINT`, `WORD` or `BYTE` \
             variable. Also written `uint16`.",
            "- **`\"udint\"`**: Unsigned 32-bit integer, for a `UDINT` or a `DWORD` variable. Also \
             written `uint32`.",
            "- **`\"ulint\"`**: Unsigned 64-bit integer, for a `ULINT` or an `LWORD` variable. Also \
             written `uint64`.",
            "- **`\"real\"`**: 32-bit floating point, for a `REAL` variable. Also written `float` \
             or `float32`.",
            "- **`\"lreal\"`**: 64-bit floating point, for an `LREAL` variable. Also written \
             `double` or `float64`.",
            "- **`\"string\"`**: Text, for a `STRING`, `WSTRING`, `CHAR` or `WCHAR` variable, or the \
             name of an enumeration's value.",
        ])
    );
    assert_eq!(
        hover(&["connections", "points", "access"]),
        shows(&[
            "**`connections[].points[].access`** · text · optional",
            "Which way the value goes. A point that only writes is refused, as the runtime reads a \
             node before it reports it good. Not together with `writable`. The case does not \
             matter.",
            "**Values**",
            "- **`\"read\"`**: From the node into the variable.",
            "- **`\"read_write\"`**: From the node into the variable, and the variable's value to \
             the node. Also written `readwrite` or `read-write`.",
            "**Default:** `\"read\"`",
        ])
    );
}
