//! The hover of a key in `ads.toml` (specification 14 §6.6.12, specification 25 §12.2): its full
//! name, the kind of value it takes, whether the file must give it, and its description. Each
//! expected text is the runtime's description of the setting, written out by hand from the field
//! that it reads the setting into; each kind and requirement follows from that field's type.

use std::sync::LazyLock;

use serde_json::Value;

use super::describe;

static SCHEMA: LazyLock<Value> = LazyLock::new(trust_runtime::ads::ads_toml_schema);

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

/// The file's list of connections may be left out, as the runtime reads a file without any, but a
/// connection's list of points may not, as the runtime refuses a connection without points. Wrong
/// behaviour caught: a list without a hover, or `points` called optional.
#[test]
fn the_lists_of_connections_and_points_say_what_they_hold() {
    assert_eq!(
        hover(&["connections"]),
        shows(&[
            "**`connections`** · list of sections · optional",
            "The TwinCAT systems that the runtime connects to, one entry for each, with the \
             variables that it reads or writes there. A file without connections binds nothing.",
        ])
    );
    assert_eq!(
        hover(&["connections", "points"]),
        shows(&[
            "**`connections[].points`** · list of sections · required",
            "The TwinCAT variables that the connection reads or writes, each bound to a global \
             variable of the program. A connection has at least one.",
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
            "How ADS is carried:",
            "- `plain`: classic ADS over TCP, unencrypted, which needs \
             `insecure_transport = true`; \
             - `secure`: Secure ADS, which is reserved: a connection over it does not connect yet.",
            "Absent: `secure`.",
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
