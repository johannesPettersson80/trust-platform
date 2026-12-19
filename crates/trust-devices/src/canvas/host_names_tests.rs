//! Target names follow the normalized address across reconfiguration (25 §5.1).
use super::tests::{act_json, result};
use crate::texts::forms as form_texts;
use crate::topology::configured_runtime_id;
use serde_json::json;

#[test]
fn a_device_name_stays_with_its_normalized_endpoint() {
    // Specification 25 §5.1: a name entered or adopted with a runtime stays with that control
    // endpoint in this workspace, so two same-host targets with the same name keep separate
    // entries and renaming an already-present endpoint replaces only its own entry. The typed
    // label is trimmed before it is handed back, and a call without a label leaves the result
    // unchanged without the key. A wrong implementation keys the name by the typed text, merges
    // equal names, drops other saved names while handing one back, stores untrimmed text, or adds
    // `endpoint_labels` when no name was entered.
    let first = act_json(json!({
        "op": "add_host",
        "args": {
            "endpoint": " 10.0.0.5:5680 ",
            "fleet_endpoints": ["tcp://10.0.0.5:5681"],
            "endpoint_labels": { "tcp://10.0.0.5:5681": "Line 1" },
            "label": "  Line 1  ",
        },
    }));
    assert!(first.applied && first.refresh);
    assert_eq!(
        first.result,
        Some(json!({
            "endpoint": "tcp://10.0.0.5:5680",
            "already": false,
            "fleet_endpoints": ["tcp://10.0.0.5:5681", "tcp://10.0.0.5:5680"],
            "focus": configured_runtime_id("tcp://10.0.0.5:5680"),
            "endpoint_labels": {
                "tcp://10.0.0.5:5680": "Line 1",
                "tcp://10.0.0.5:5681": "Line 1",
            },
        }))
    );
    let renamed = act_json(json!({
        "op": "add_host",
        "args": {
            "endpoint": "tcp://10.0.0.5:5680",
            "fleet_endpoints": ["tcp://10.0.0.5:5681", "tcp://10.0.0.5:5680"],
            "endpoint_labels": {
                "tcp://10.0.0.5:5680": "Line 1",
                "tcp://10.0.0.5:5681": "Line 1",
            },
            "label": "  Press 2  ",
        },
    }));
    assert!(!renamed.applied && renamed.refresh);
    assert_eq!(
        result(&renamed)["endpoint_labels"],
        json!({
            "tcp://10.0.0.5:5680": "Press 2",
            "tcp://10.0.0.5:5681": "Line 1",
        })
    );
    assert_eq!(
        renamed.notice.map(|notice| notice.text),
        Some("tcp://10.0.0.5:5680 is already in the fleet.".to_owned())
    );
    let unnamed = act_json(json!({
        "op": "add_host",
        "args": {
            "endpoint": "10.0.0.5:5682",
            "endpoint_labels": { "tcp://10.0.0.5:5681": "Line 1" },
        },
    }));
    assert_eq!(
        unnamed.result,
        Some(json!({
            "endpoint": "tcp://10.0.0.5:5682",
            "already": false,
            "fleet_endpoints": ["tcp://10.0.0.5:5682"],
            "focus": configured_runtime_id("tcp://10.0.0.5:5682"),
        }))
    );
}

#[test]
fn a_blank_device_name_cannot_erase_a_saved_label() {
    // Specification 25 §5.1: a blank name is not a device name, so it must not replace or drop the
    // label already saved for that endpoint, and the reply omits `endpoint_labels` as for an absent
    // label. An invalid address produces no result or label write at all even when a name was
    // typed. A wrong implementation returns an empty map, clears the saved entry, or hands back
    // labels for a refused endpoint.
    let saved = json!({
        "tcp://10.0.0.5:5680": "Line 1",
        "tcp://10.0.0.5:5681": "Line 2",
    });
    let blank = act_json(json!({
        "op": "add_host",
        "args": {
            "endpoint": "tcp://10.0.0.5:5680",
            "fleet_endpoints": ["tcp://10.0.0.5:5680"],
            "endpoint_labels": saved.clone(),
            "label": "   ",
        },
    }));
    assert!(!blank.applied && blank.refresh);
    assert_eq!(
        blank.result,
        Some(json!({
            "endpoint": "tcp://10.0.0.5:5680",
            "already": true,
            "fleet_endpoints": ["tcp://10.0.0.5:5680"],
            "focus": configured_runtime_id("tcp://10.0.0.5:5680"),
        }))
    );
    let empty = act_json(json!({
        "op": "add_host",
        "args": {
            "endpoint": "10.0.0.5:5682",
            "endpoint_labels": saved,
            "label": "",
        },
    }));
    assert_eq!(
        empty.result,
        Some(json!({
            "endpoint": "tcp://10.0.0.5:5682",
            "already": false,
            "fleet_endpoints": ["tcp://10.0.0.5:5682"],
            "focus": configured_runtime_id("tcp://10.0.0.5:5682"),
        }))
    );
    let invalid = act_json(json!({
        "op": "add_host",
        "args": {
            "endpoint": "plc.local",
            "fleet_endpoints": ["tcp://10.0.0.5:5680"],
            "endpoint_labels": { "tcp://10.0.0.5:5680": "Line 1" },
            "label": "Line 2",
        },
    }));
    assert!(!invalid.applied && !invalid.refresh);
    assert_eq!(invalid.result, None);
    assert_eq!(
        invalid.notice.map(|notice| (notice.tone, notice.text)),
        Some(("warning", form_texts::RUNTIME_ADDRESS_HELP.to_owned()))
    );
}

#[test]
fn existing_runtime_accepts_the_control_clients_serial_port() {
    // Specification 25 §5.2. The ESP32 answered status over USB but the canvas rejected it.
    let port = if cfg!(unix) {
        "serial:///dev/ttyACM1"
    } else {
        "serial://COM5"
    };
    let add = |endpoint: &str| {
        act_json(json!({
            "op":"add_host", "args":{"endpoint":endpoint,"token":true,"fleet_endpoints":[]}
        }))
    };
    let reply = add(port);
    assert!(reply.applied && reply.refresh);
    let joined = reply.result.expect("USB runtime");
    assert_eq!(joined["endpoint"], port);
    assert_eq!(joined["fleet_endpoints"], json!([port]));
    assert!(add("serial://").result.is_none());
}
