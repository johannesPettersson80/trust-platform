//! The connections of an `ads.toml` or an `opcua_client.toml` set in place (specification 11,
//! communication apply mutation). Every expected file is written out by hand from the stored one.

use serde_json::{json, Value};

use super::*;

/// An OPC UA client file as a user keeps it: a line for the file, a comment above each connection
/// and point, and comments after values.
const STORED: &str = r#"## opcua_client.toml: the OPC UA servers that this runtime reads and writes.

# The filling line's server
[[connections]]
name = "filling"
endpoint_url = "opc.tcp://10.0.0.5:4840" # the line's PLC
poll_interval_ms = 250 # a quarter second

# The tank's level
[[connections.points]]
var = "Level"
node_id = "ns=2;s=Level"

# The inlet valve
[[connections.points]]
var = "Valve"
node_id = "ns=2;s=Valve"

# The outlet pump
[[connections.points]]
var = "Pump"
node_id = "ns=2;s=Pump"

# The capping line's server
[[connections]]
name = "capping"
endpoint_url = "opc.tcp://10.0.0.6:4840"

[[connections.points]]
var = "Torque"
node_id = "ns=2;s=Torque"
"#;

/// The point that binds the program variable `var` to the node `ns=2;s=<var>`.
fn point(var: &str) -> Value {
    json!({ "var": var, "node_id": format!("ns=2;s={var}") })
}

/// The filling line's connection, polled every `poll_interval_ms`, with the points of `vars`.
fn filling(poll_interval_ms: i64, vars: &[&str]) -> Value {
    json!({
        "name": "filling",
        "endpoint_url": "opc.tcp://10.0.0.5:4840",
        "poll_interval_ms": poll_interval_ms,
        "points": vars.iter().map(|var| point(var)).collect::<Vec<_>>(),
    })
}

/// The capping line's connection as [`STORED`] holds it.
fn capping() -> Value {
    json!({
        "name": "capping",
        "endpoint_url": "opc.tcp://10.0.0.6:4840",
        "points": [point("Torque")],
    })
}

/// A sealing line's connection, which [`STORED`] does not hold.
fn sealing() -> Value {
    json!({
        "name": "sealing",
        "endpoint_url": "opc.tcp://10.0.0.7:4840",
        "points": [point("Heat")],
    })
}

/// The connections of [`STORED`] as it holds them.
fn stored() -> Vec<Value> {
    vec![filling(250, &["Level", "Valve", "Pump"]), capping()]
}

/// Catches an edit that writes the file again from its values, which drops every comment, as the
/// Apply did before G587 C2b, and one that drops the comment after a value that it replaces.
#[test]
fn a_changed_value_is_set_in_place_and_every_comment_stays() {
    let written = set_connections(
        STORED,
        &[filling(500, &["Level", "Valve", "Pump"]), capping()],
    )
    .expect("set");
    assert_eq!(
        written,
        STORED.replace(
            "poll_interval_ms = 250 # a quarter second",
            "poll_interval_ms = 500 # a quarter second"
        )
    );
}

/// Add, Edit and Upsert are byte-idempotent (specification 11). Catches an edit that lays out
/// again a connection that keeps its values.
#[test]
fn the_connections_that_the_file_holds_leave_it_as_it_is() {
    assert_eq!(set_connections(STORED, &stored()).expect("set"), STORED);
}

/// Catches matching the points with the tables by their place: the pump's values would go into
/// the valve's table, under the valve's comment, and the pump's comment would go.
#[test]
fn a_removed_point_is_left_out_with_its_comment_and_the_others_keep_theirs() {
    let written =
        set_connections(STORED, &[filling(250, &["Level", "Pump"]), capping()]).expect("set");
    assert_eq!(
        written,
        STORED.replace(
            "\n# The inlet valve\n[[connections.points]]\nvar = \"Valve\"\n\
             node_id = \"ns=2;s=Valve\"\n",
            ""
        )
    );
}

/// A new point goes after the connection's last point, before the next connection, and a new
/// connection after the last; each entry of a list gets a header of its own, the keys of a new
/// table in the order of their names. Catches a new list written inline, and a new table written
/// at the end of the file instead of after the one before it.
#[test]
fn a_new_point_and_a_new_connection_go_after_the_one_before_them() {
    let written = set_connections(
        STORED,
        &[
            filling(250, &["Level", "Valve", "Pump", "Speed"]),
            capping(),
            sealing(),
        ],
    )
    .expect("set");
    let expected = STORED.replace(
        "node_id = \"ns=2;s=Pump\"\n",
        "node_id = \"ns=2;s=Pump\"\n\n[[connections.points]]\nnode_id = \"ns=2;s=Speed\"\n\
         var = \"Speed\"\n",
    )
        + "\n[[connections]]\nendpoint_url = \"opc.tcp://10.0.0.7:4840\"\nname = \"sealing\"\n\n\
         [[connections.points]]\nnode_id = \"ns=2;s=Heat\"\nvar = \"Heat\"\n";
    assert_eq!(written, expected);
}

/// A connection that the Apply renames keeps its place and its comments. Catches a match by the
/// name alone, which would leave out the stored connection with its comment and write a new one.
#[test]
fn a_renamed_connection_keeps_its_place_and_its_comments() {
    let mut renamed = filling(250, &["Level", "Valve", "Pump"]);
    renamed["name"] = json!("filling-1");
    let written = set_connections(STORED, &[renamed, capping()]).expect("set");
    assert_eq!(
        written,
        STORED.replace("name = \"filling\"", "name = \"filling-1\"")
    );
}

/// The file's line above the first connection's comment stays with the file when that connection
/// goes. Catches the line left out with the first connection, whose comment holds it.
#[test]
fn the_files_line_stays_when_its_first_connection_goes() {
    let written = set_connections(STORED, &[capping()]).expect("set");
    assert_eq!(
        written,
        "## opcua_client.toml: the OPC UA servers that this runtime reads and writes.\n\n\
         # The capping line's server\n[[connections]]\nname = \"capping\"\n\
         endpoint_url = \"opc.tcp://10.0.0.6:4840\"\n\n[[connections.points]]\n\
         var = \"Torque\"\nnode_id = \"ns=2;s=Torque\"\n"
    );
}

/// A new file holds its connections and their points as tables with headers. Catches a list
/// written inline, `connections = [{ … }]`.
#[test]
fn a_new_file_holds_its_connections_as_tables() {
    assert_eq!(
        set_connections("", &[sealing()]).expect("set"),
        "[[connections]]\nendpoint_url = \"opc.tcp://10.0.0.7:4840\"\nname = \"sealing\"\n\n\
         [[connections.points]]\nnode_id = \"ns=2;s=Heat\"\nvar = \"Heat\"\n"
    );
}

/// A stored file that does not parse is not replaced (specification 11: malformed existing input
/// fails closed), and the error does not quote it. Catches an edit that starts from an empty file,
/// and an error that shows the stored password.
#[test]
fn a_stored_file_that_does_not_parse_is_refused_without_quoting_it() {
    let error =
        set_connections("[[connections]]\npassword = \"s3cret", &[sealing()]).expect_err("refused");
    let message = error.to_string();
    assert!(message.contains("does not parse"), "{message}");
    assert!(!message.contains("s3cret"), "{message}");
}
