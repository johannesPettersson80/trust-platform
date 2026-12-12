//! The hover of a key in `ads.toml` (specification 14 §6.6.12, specification 25 §12.2), in the
//! layout that it gives: its full name, the kind of value it takes, whether the file must give it,
//! and its description without its default; the values of a setting of fixed choices, each with
//! what it means; the settings of a section, one line each; and the default on a line of its own.
//! Each expected text is the runtime's description of the setting, written out by hand from the
//! field that it reads the setting into, and each value's meaning from the list of the setting's
//! values beside its check; each kind and requirement follows from that field's type.

use std::sync::LazyLock;

use serde_json::Value;

use super::{as_read, describe};

static SCHEMA: LazyLock<Value> = LazyLock::new(trust_runtime::ads::ads_toml_schema);

/// The hover of `path` as its reader sees it ([`as_read`]).
fn hover(path: &[&str]) -> Option<Vec<String>> {
    let path: Vec<String> = path.iter().map(|part| (*part).to_owned()).collect();
    describe(&SCHEMA, &path).map(|hover| as_read(&hover))
}

fn shows(lines: &[&str]) -> Option<Vec<String>> {
    Some(lines.iter().map(|line| (*line).to_owned()).collect())
}

/// The file's list of connections may be left out, as the runtime reads a file without any, but a
/// connection's list of points may not, as the runtime refuses a connection without points; each
/// lists the settings of its entries. Wrong behaviour caught: a list without a hover, `points`
/// called optional, or a list without the settings that its entries take.
#[test]
fn the_lists_of_connections_and_points_say_what_they_hold() {
    assert_eq!(
        hover(&["connections"]),
        shows(&[
            "**`connections`** · list of sections · optional",
            "The TwinCAT systems that the runtime connects to, one entry for each. Each gives the \
             variables that the runtime reads or writes there. A file without connections binds \
             nothing.",
            "**Settings of each entry**",
            "- **`ams_port`** · whole number: The AMS port of the ADS server on the TwinCAT \
             system: `851` is its first PLC runtime, `852` and up the next ones, `301` its I/O and \
             `501` its NC. Default: `851`.",
            "- **`auto_add_route`** · `true` or `false`: Reserved: the runtime never writes AMS \
             routes, so a connection with `true` does not connect. Default: `false`.",
            "- **`host`** · text · required: The host name or IP address of the TwinCAT system.",
            "- **`insecure_transport`** · `true` or `false`: `true` acknowledges that `transport = \
             \"plain\"` sends ADS unencrypted, as `plain` needs; only `plain` takes it. Default: \
             `false`.",
            "- **`local_net_id`** · text: The AMS Net ID of the runtime on this connection, \
             written as `target_net_id` is; the route on the TwinCAT system names it. Default: one \
             that the runtime derives, such as the connection's local IP address followed by \
             `.1.1`.",
            "- **`name`** · text · required: The connection's name, unique in the file, by which \
             the runtime's status and messages name it.",
            "- **`points`** · list of sections · required: The TwinCAT variables that the \
             connection reads or writes: each is bound to a global variable of the program.",
            "- **`target_net_id`** · text · required: The AMS Net ID of the TwinCAT system: six \
             numbers from 0 to 255 joined by dots, without leading zeros, such as \
             `5.23.91.12.1.1`.",
            "- **`transport`** · text: `\"plain\"` or `\"secure\"`. Default: `\"secure\"`.",
        ])
    );
    assert_eq!(
        hover(&["connections", "points"]),
        shows(&[
            "**`connections[].points`** · list of sections · required",
            "The TwinCAT variables that the connection reads or writes: each is bound to a global \
             variable of the program. A connection has at least one.",
            "**Settings of each entry**",
            "- **`access`** · text: `\"read\"`, `\"write\"` or `\"read_write\"`. Default: \
             `\"read\"`.",
            "- **`allow_retain_read`** · `true` or `false`: `true` lets a read point bind a \
             `RETAIN` or `PERSISTENT` variable, here or on TwinCAT, and acknowledges that its \
             quality is `Stale` after a cold start until the first read. Default: `false`, and \
             such a point is refused.",
            "- **`dimensions`** · list of sections: The dimensions of an array, each `{ lower = 1, \
             upper = 8 }` with both bounds included, as IEC writes `ARRAY[1..8]`. Default: a \
             single value.",
            "- **`index_group`** · whole number: The ADS index group of the point's address, given \
             with `index_offset` and `size` in place of `symbol`.",
            "- **`index_offset`** · whole number: The ADS index offset of the point's address, \
             given with `index_group` and `size` in place of `symbol`.",
            "- **`mode`** · text: `\"poll\"` or `\"notify\"`. Default: `\"poll\"`.",
            "- **`notification_mode`** · text: `\"on_change\"` or `\"cyclic\"`. Default: \
             `\"on_change\"`.",
            "- **`size`** · whole number: The size in bytes of the point's address, given with \
             `index_group` and `index_offset` in place of `symbol`: the size of `type`, with its \
             `dimensions`, so at least 1.",
            "- **`string_len`** · whole number: The capacity in bytes of a `type` of `STRING`, at \
             least 1; `STRING(n)` gives its own, which comes first.",
            "- **`symbol`** · text: The TwinCAT symbol, such as `MAIN.Temperature` or \
             `GVL.Setpoint`; a structure is bound by its members, such as \
             `Axis1.Status.ActualPosition`.",
            "- **`type`** · text · required: The IEC type of the TwinCAT variable, in any case: \
             `BOOL`, `SINT`, `INT`, `DINT`, `LINT`, `USINT`, `UINT`, `UDINT`, `ULINT`, `REAL`, \
             `LREAL`, `BYTE`, `WORD`, `DWORD`, `LWORD`, or `STRING(n)` with a capacity n of at \
             least 1, or `STRING` with `string_len`.",
            "- **`var`** · text · required: The global variable of the program that the point \
             binds, with `<var>_quality` of type `ADS_QUALITY` beside it, both declared by the \
             generated ST.",
        ])
    );
}

/// A connection's `transport` lists both values and says that `secure`, its default, does not
/// connect yet; a key that the file does not accept has no hover. Wrong behaviour caught: a
/// hover that hides that a connection without `transport` never connects, or one for a misspelt
/// key.
#[test]
fn a_connections_transport_says_that_secure_ads_does_not_connect_yet() {
    assert_eq!(
        hover(&["connections", "transport"]),
        shows(&[
            "**`connections[].transport`** · text · optional",
            "How ADS is carried. The case does not matter.",
            "**Values**",
            "- **`\"plain\"`**: Classic ADS over TCP, unencrypted. Needs `insecure_transport = \
             true`.",
            "- **`\"secure\"`**: Secure ADS, which is reserved: a connection over it does not \
             connect yet.",
            "**Default:** `\"secure\"`",
        ])
    );
    assert_eq!(hover(&["connections", "port"]), None);
}

/// A point's `type` names every IEC type that the runtime reads and how a string's capacity is
/// given, and a bound of an array's dimension is a required whole number. Wrong behaviour caught:
/// a type that the runtime reads missing from the hover, or a dimension's bound called optional.
#[test]
fn a_points_type_and_an_arrays_bounds_say_what_they_take() {
    assert_eq!(
        hover(&["connections", "points", "type"]),
        shows(&[
            "**`connections[].points[].type`** · text · required",
            "The IEC type of the TwinCAT variable, in any case: `BOOL`, `SINT`, `INT`, `DINT`, \
             `LINT`, `USINT`, `UINT`, `UDINT`, `ULINT`, `REAL`, `LREAL`, `BYTE`, `WORD`, `DWORD`, \
             `LWORD`, or `STRING(n)` with a capacity n of at least 1, or `STRING` with \
             `string_len`.",
        ])
    );
    assert_eq!(
        hover(&["connections", "points", "dimensions", "upper"]),
        shows(&[
            "**`connections[].points[].dimensions[].upper`** · whole number · required",
            "The dimension's last index, at least `lower`.",
        ])
    );
}
