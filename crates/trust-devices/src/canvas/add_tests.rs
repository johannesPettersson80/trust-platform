//! The canvas's add picker (specification 25 §5.9): the groups of the catalog that the canvas
//! holds, in the words of the catalog (specification 11, "Communication schema, capabilities, and
//! Test"). Every expected value is a row of specification 11's tables.

use serde_json::{json, Value};
use trust_runtime::control::offline_comm_schema_json;

use super::tests::merged;
use super::CanvasAddGroup;

/// Each group of specification 11's `picker_groups` table: its label, whether it is advanced, and
/// its protocols.
const OUTLINE: [(&str, bool, &[&str]); 5] = [
    (
        "Devices and I/O",
        false,
        &["modbus_tcp", "ethercat", "gpio", "simulated", "loopback"],
    ),
    (
        "Read tags from another PLC or server",
        false,
        &["opcua_client", "ads"],
    ),
    ("Share truST values", false, &["opcua", "ads_server"]),
    ("Send and receive messages", false, &["mqtt"]),
    (
        "Advanced integrations",
        true,
        &["mesh", "openot", "realtime_t0", "runtime_cloud"],
    ),
];

/// Each entry of specification 11's `picker` table: its protocol, title, badge and purpose.
const ENTRIES: [(&str, &str, &str, &str); 14] = [
    ("modbus_tcp", "Modbus", "MB", "Connect PLCs, drives, meters, and remote I/O."),
    ("ethercat", "EtherCAT", "EC", "Connect EtherCAT drives, terminals, or remote I/O."),
    ("gpio", "GPIO", "IO", "Use Raspberry Pi or Linux controller pins."),
    ("simulated", "Simulated I/O", "SIM", "Practice and test without hardware."),
    ("loopback", "Loopback I/O", "LOOP", "Echo outputs back into inputs for quick checks."),
    ("opcua_client", "OPC UA client", "UA IN", "Read selected tags from another OPC UA server."),
    ("ads", "ADS client", "ADS IN", "Read tags from a TwinCAT or ADS PLC."),
    ("opcua", "OPC UA server", "UA OUT", "Share truST values with SCADA, HMI, or historians."),
    ("ads_server", "ADS server", "ADS OUT", "Share truST values with TwinCAT or ADS clients."),
    ("mqtt", "MQTT broker", "MQTT", "Send and receive process values through MQTT topics."),
    (
        "mesh",
        "Mesh / Zenoh",
        "MESH",
        "Configure a peer network; no live link is active until a runtime reports one.",
    ),
    (
        "openot",
        "OpenOT",
        "OT",
        "Configure OpenOT evidence output; no evidence is published until a runtime reports one.",
    ),
    (
        "realtime_t0",
        "Realtime T0",
        "RT",
        "Configure deterministic same-host exchange; no live exchange runs until a runtime reports one.",
    ),
    (
        "runtime_cloud",
        "Runtime cloud",
        "CLOUD",
        "Configure federation policy; no live link is active until a runtime reports one.",
    ),
];

/// The tool's own catalog, as `trust-runtime comm schema` answers it.
fn library() -> Value {
    offline_comm_schema_json(None).expect("the tool's own catalog")
}

/// The add picker's groups of the canvas's answer for the catalog `schema`.
fn picker(schema: &Value) -> Vec<CanvasAddGroup> {
    merged(json!({ "schema": schema }))
        .add_groups
        .expect("the add picker's groups")
}

/// Each group's label, whether it is advanced, and its protocols.
fn outline(groups: &[CanvasAddGroup]) -> Vec<(&str, bool, Vec<&str>)> {
    groups
        .iter()
        .map(|group| {
            (
                group.label.as_str(),
                group.advanced,
                group
                    .entries
                    .iter()
                    .map(|entry| entry.protocol.as_str())
                    .collect(),
            )
        })
        .collect()
}

/// Every entry's protocol, title, badge and purpose, in the picker's order.
fn entries(groups: &[CanvasAddGroup]) -> Vec<(&str, &str, &str, &str)> {
    groups
        .iter()
        .flat_map(|group| &group.entries)
        .map(|entry| {
            (
                entry.protocol.as_str(),
                entry.title.as_str(),
                entry.badge.as_str(),
                entry.purpose.as_str(),
            )
        })
        .collect()
}

fn expected_outline() -> Vec<(&'static str, bool, Vec<&'static str>)> {
    OUTLINE
        .iter()
        .map(|(label, advanced, protocols)| (*label, *advanced, protocols.to_vec()))
        .collect()
}

/// A catalog as a runtime that predates the picker's words answers it.
fn without_picker_words(mut catalog: Value) -> Value {
    if let Some(object) = catalog.as_object_mut() {
        object.remove("picker_groups");
    }
    for protocol in catalog["protocols"].as_array_mut().expect("protocols") {
        if let Some(object) = protocol.as_object_mut() {
            object.remove("picker");
        }
    }
    catalog
}

/// Would catch the canvas grouping the catalog itself, or showing a protocol's form words (its
/// `Modbus TCP` title) instead of its picker words.
#[test]
fn the_picker_shows_the_catalogs_groups_in_the_catalogs_words() {
    let groups = picker(&library());
    assert_eq!(outline(&groups), expected_outline());
    assert_eq!(entries(&groups), ENTRIES);
}

/// Would catch an older runtime's protocols landing ungrouped in `Other choices`, or in the words
/// of their forms, while the tool's own catalog knows them (specification 25 §5.14).
#[test]
fn an_older_runtimes_catalog_takes_the_tools_own_picker_words() {
    let groups = picker(&without_picker_words(library()));
    assert_eq!(outline(&groups), expected_outline());
    assert_eq!(entries(&groups), ENTRIES);
}

/// Would catch runtime discovery shown as a protocol card, or a protocol that no group holds
/// dropped instead of put last into the advanced `Other choices`, in its form's title and purpose
/// with the badge made from its ID.
#[test]
fn discovery_is_no_entry_and_a_protocol_without_a_group_comes_last() {
    let mut catalog = library();
    let mut protocols: Vec<Value> = catalog["protocols"]
        .as_array()
        .expect("protocols")
        .iter()
        .filter(|protocol| protocol["id"] == "modbus_tcp" || protocol["id"] == "discovery")
        .cloned()
        .collect();
    assert_eq!(protocols.len(), 2, "the catalog serves discovery");
    protocols.push(json!({ "id": "mystery_link", "title": "Mystery link",
                           "purpose": "Links to a mystery.", "actions": ["add"], "fields": [] }));
    catalog["protocols"] = Value::Array(protocols);

    let groups = picker(&catalog);
    assert_eq!(
        outline(&groups),
        [
            ("Devices and I/O", false, vec!["modbus_tcp"]),
            ("Other choices", true, vec!["mystery_link"]),
        ]
    );
    assert_eq!(
        entries(&groups)[1],
        ("mystery_link", "Mystery link", "MYS", "Links to a mystery.")
    );
}

/// Would catch the canvas offering protocols while it holds no catalog, whose forms it could then
/// not draw.
#[test]
fn without_a_catalog_the_picker_has_no_groups() {
    assert_eq!(merged(json!({})).add_groups, None);
    assert_eq!(
        merged(json!({ "schema": { "schema_version": 4 } })).add_groups,
        None,
        "an answer without protocols is no catalog"
    );
    assert_eq!(
        picker(&json!({ "schema_version": 4, "protocols": [] })),
        Vec::<CanvasAddGroup>::new(),
        "a catalog without protocols offers nothing"
    );
}
