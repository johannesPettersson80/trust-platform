//! The add form applies the same action on the canvas and in the panel: `add` to a protocol that
//! holds several instances and can be added to, else `upsert` (specification 25 §5.9; checklist
//! G568).

use serde_json::{json, Value};

use super::comm::apply_action;
use super::tests::catalog as runtimes_catalog;
use crate::panes::forms::{Catalog, CatalogProtocol};

/// The add form's action for `protocol` of `catalog`: on the canvas, and in the panel.
fn on_both_surfaces(catalog: &Value, protocol: &str) -> (String, &'static str) {
    let canvas = apply_action("", protocol, Some(catalog));
    let panel = Catalog::parse(catalog)
        .and_then(|parsed| {
            parsed
                .protocol(protocol)
                .map(CatalogProtocol::add_form_action)
        })
        .unwrap_or_else(|| panic!("the panel's catalog describes {protocol}"));
    (canvas, panel)
}

#[test]
fn the_add_form_adds_only_to_a_protocol_of_several_instances_that_allows_it() {
    // Specification 25 §5.9: the add form's Save and `Apply to running runtime` apply `add` to a
    // protocol that holds several instances and can be added to, and `upsert` to any other, on
    // the canvas as in the panel. Of the four protocols below only `both` holds several instances
    // and lists `add`. A wrong implementation adds to `one_with_add`, a protocol of one instance
    // whose catalog lists `add`, as the panel did before (G568), so that the panel adds a second
    // connection where the canvas writes the one; or adds to `several_without_add`, an action
    // that its catalog does not offer.
    let catalog = json!({ "protocols": [
        { "id": "both", "supports_multi_instance": true, "actions": ["add", "upsert"] },
        { "id": "several_without_add", "supports_multi_instance": true, "actions": ["upsert"] },
        { "id": "one_with_add", "supports_multi_instance": false, "actions": ["add", "upsert"] },
        { "id": "neither", "supports_multi_instance": false, "actions": ["upsert"] },
    ] });
    for (protocol, expected) in [
        ("both", "add"),
        ("several_without_add", "upsert"),
        ("one_with_add", "upsert"),
        ("neither", "upsert"),
    ] {
        let (canvas, panel) = on_both_surfaces(&catalog, protocol);
        assert_eq!((canvas.as_str(), panel), (expected, expected), "{protocol}");
    }
}

#[test]
fn each_protocol_of_the_runtimes_catalog_gets_one_add_form_action() {
    // Specification 25 §5.9 with the runtime's catalog (specification 11): an I/O driver such as
    // Modbus TCP, and the ADS and OPC UA client connections, hold several instances and can be
    // added to, so their add form adds; the OPC UA server, one section of runtime.toml, is
    // upserted. Every protocol of the catalog gets the same action on both surfaces. A wrong
    // implementation lets the two surfaces choose by rules of their own, which part as soon as a
    // protocol's catalog entry changes.
    let catalog = runtimes_catalog();
    for (protocol, expected) in [
        ("modbus_tcp", "add"),
        ("ads", "add"),
        ("opcua_client", "add"),
        ("opcua", "upsert"),
    ] {
        let (canvas, panel) = on_both_surfaces(&catalog, protocol);
        assert_eq!((canvas.as_str(), panel), (expected, expected), "{protocol}");
    }
    let protocols = catalog["protocols"]
        .as_array()
        .expect("the catalog's protocols");
    assert!(protocols.len() > 4, "{protocols:?}");
    for entry in protocols {
        let protocol = entry["id"].as_str().expect("a protocol's ID");
        let (canvas, panel) = on_both_surfaces(&catalog, protocol);
        assert_eq!(canvas, panel, "{protocol}");
    }
}
