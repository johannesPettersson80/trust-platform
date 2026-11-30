//! The canvas inspector's summary (specification 25 §5.15): each connection carries the summary
//! that the panel's inspector shows, worded by the panel's rules: the summary of its settings when
//! the catalog describes its protocol (§5.2 and §5.4), else its protocol, role and state. Every
//! expected value is worked out by hand from the specification.

use serde_json::{json, Value};

use super::tests::{answered, catalog, connection, endpoint, fleet_of, report, runtime};
use super::{CanvasFleet, FleetEndpointView};
use crate::view::types::Row;

/// A connection of `protocol` named `name` with its configuration, live evidence and detail.
fn configured(
    protocol: &str,
    name: &str,
    params: Value,
    live: Option<Value>,
    detail: &str,
) -> Value {
    let mut configured = endpoint(
        &format!("endpoint:RESOURCE:{protocol}"),
        protocol,
        name,
        "connected",
        detail,
    );
    configured["params"] = params;
    if let Some(live) = live {
        configured["live"] = live;
    }
    configured
}

/// The fleet of one runtime `line` with the connections `endpoints`, drawn with the catalog
/// `schema` when there is one.
fn fleet_with(endpoints: &[Value], schema: Option<Value>) -> CanvasFleet {
    let mut request = json!({
        "primary": answered("tcp://10.0.0.5:9901", "Line 1", report(
            "host:plc-01", "10.0.0.5", "line", "connected", endpoints,
        )),
        "run_mode": "online",
    });
    if let Some(schema) = schema {
        request["schema"] = schema;
    }
    fleet_of(request)
}

/// The value of the summary's row `label`.
fn value<'a>(connection: &'a FleetEndpointView, label: &str) -> Option<&'a str> {
    connection
        .summary
        .iter()
        .find(|row| row.label == label)
        .map(|row| row.value.as_str())
}

/// A row's label and value.
fn pair(row: &Row) -> (&str, &str) {
    (row.label.as_str(), row.value.as_str())
}

fn servers() -> [Value; 2] {
    [
        configured(
            "opcua",
            "OPC UA server",
            json!({
                "listen": "127.0.0.1:4840", "endpoint_path": "/trust",
                "expose": ["global.TankLevel", "global.PumpRunning"],
            }),
            None,
            "Serving 2 globals",
        ),
        configured(
            "ads_server",
            "ADS server",
            json!({ "listen": "127.0.0.1:48898", "ams_net_id": "127.0.0.1.1.1", "ads_port": 851 }),
            Some(json!({ "value": { "connected_clients": 2 }, "last_seen_ms": 12 })),
            "",
        ),
    ]
}

/// Would catch the canvas wording its own summary of a connection: the OPC UA server says where
/// it listens and which variables it publishes, the ADS server where it listens, how many clients it
/// has and what verifies it, under the panel's labels, with the name first and, when there is a
/// detail, the state last.
#[test]
fn a_server_connection_carries_the_panels_settings_summary() {
    let fleet = fleet_with(&servers(), Some(catalog()));
    let line = runtime(&fleet, "line");
    let opcua = connection(line, "OPC UA server");
    assert_eq!(
        opcua.summary.first().map(pair),
        Some(("Name", "OPC UA server"))
    );
    assert_eq!(
        opcua.summary.last().map(pair),
        Some(("State", "Connected · Serving 2 globals"))
    );
    assert_eq!(
        value(opcua, "Server endpoint"),
        Some("opc.tcp://127.0.0.1:4840/trust")
    );
    assert_eq!(
        value(opcua, "Published variables"),
        Some("2 patterns: global.TankLevel, global.PumpRunning")
    );
    let ads = connection(line, "ADS server");
    assert_eq!(
        value(ads, "Server endpoint"),
        Some("127.0.0.1:48898 · AMS Net ID 127.0.0.1.1.1 · ADS port 851")
    );
    assert_eq!(value(ads, "Connected clients"), Some("2 clients connected"));
    assert_eq!(
        value(ads, "Verification"),
        Some("Self-test available; no external client verified")
    );
    assert_eq!(
        value(ads, "State"),
        None,
        "without a detail the summary has no state row"
    );
}

/// Would catch a summary made up without the catalog for an ADS client, which shows its own
/// summary (§5.13) while the catalog describes it.
#[test]
fn an_ads_client_that_the_catalog_describes_shows_its_own_summary() {
    let ads_client = configured(
        "ads",
        "ADS client",
        json!({ "connections": [{ "name": "plc", "host": "10.0.0.2" }] }),
        None,
        "",
    );
    let fleet = fleet_with(&[ads_client], Some(catalog()));
    let line = runtime(&fleet, "line");
    assert_eq!(connection(line, "ADS client").summary, Vec::<Row>::new());
    assert!(connection(line, "ADS client").ads_summary.is_some());
}

/// Would catch the canvas wording its own rows for a connection that the catalog does not
/// describe, as its inspector did in TypeScript: it carries the rows the panel's inspector shows
/// for one (§5.15), its protocol's product name, its role word and its state (§5.13), with a
/// catalog that lacks the protocol and while the canvas holds no catalog. Worked by hand: a
/// protocol that names no product reads as its id with spaces and its role in capitals; the OPC UA
/// server and the ADS server are servers; the state is the health's word and, when there is one,
/// the detail.
#[test]
fn a_connection_the_catalog_does_not_describe_carries_its_protocol_role_and_state() {
    let mut unknown = configured(
        "mystery_link",
        "Mystery link",
        json!({ "speed": 9 }),
        None,
        "",
    );
    unknown["role"] = json!("client");
    let fleet = fleet_with(&[unknown], Some(catalog()));
    let rows: Vec<(&str, &str)> = connection(runtime(&fleet, "line"), "Mystery link")
        .summary
        .iter()
        .map(pair)
        .collect();
    assert_eq!(
        rows,
        [
            ("Protocol", "mystery link"),
            ("Role", "CLIENT"),
            ("State", "Connected"),
        ]
    );

    let without_catalog = fleet_with(&servers(), None);
    let line = runtime(&without_catalog, "line");
    let rows = |name: &str| -> Vec<(String, String)> {
        connection(line, name)
            .summary
            .iter()
            .map(|row| (row.label.clone(), row.value.clone()))
            .collect()
    };
    let owned = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(label, value)| ((*label).to_owned(), (*value).to_owned()))
            .collect()
    };
    assert_eq!(
        rows("OPC UA server"),
        owned(&[
            ("Protocol", "OPC UA server"),
            ("Role", "SERVER"),
            ("State", "Connected · Serving 2 globals"),
        ])
    );
    assert_eq!(
        rows("ADS server"),
        owned(&[
            ("Protocol", "ADS server"),
            ("Role", "SERVER"),
            ("State", "Connected"),
        ])
    );
}
