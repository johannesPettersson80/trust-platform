//! The browse entry of the connection inspector (specification 25 §5.8): the
//! browse that each protocol offers, the request it opens, and what a remote browse needs first.

use serde_json::{json, Value};

use super::fixtures::{
    action, gathered, host, request, stopped_browsable_project, unanswered, CONFIGURED_CONTROL,
    NOW_MS,
};
use super::peers::{connection, endpoint_of, peer_view, plain, topology_of};
use crate::request::RunMode;
use crate::targets::TargetOrigin;
use crate::view::project as project_view;
use crate::view::types::{Action, Emphasis, Op, Pane, UiOp};

/// An endpoint of `Line runtime` of `protocol`, named `name`, that answers as a field driver.
fn driver(protocol: &str, name: &str) -> Value {
    endpoint_of(
        &format!("endpoint:runtime-a:{protocol}"),
        protocol,
        name,
        "connected",
        "Serving.",
    )
}

/// An endpoint of `Line runtime` of `protocol` that serves, as a server does.
fn served(protocol: &str, name: &str) -> Value {
    let mut server = driver(protocol, name);
    server["kind"] = json!("service");
    server["role"] = json!("server");
    server
}

/// The request that a browse action opens, which must open a browse pane.
fn browse_request(browse: &Action) -> &Value {
    let Op::Ui {
        ui: UiOp::Open {
            pane: Pane::Browse { request: body },
        },
    } = &browse.op
    else {
        panic!("the browse opens a browse pane: {:?}", browse.op);
    };
    body
}

/// Specification 25 §5.4: a device that offers a choice has its button after the other ones, in the
/// words of what is chosen. The program that uses a server's variables belongs to the project, so
/// a runtime whose project is elsewhere does not offer them here.
#[test]
fn a_device_offers_the_choice_of_its_protocol() {
    let mut bus = driver("ethercat", "EtherCAT bus");
    bus["supports_test"] = json!(true);
    let mut client = driver("opcua_client", "OPC UA client");
    client["params"] = json!({ "connections": [
        { "name": "Boiler house", "endpoint_url": "opc.tcp://10.0.0.5:4840" },
    ] });
    let topology = topology_of(
        vec![
            bus,
            client,
            served("opcua", "OPC UA server"),
            served("ads_server", "ADS server"),
            driver("modbus_tcp", "Modbus meter"),
            driver("mqtt", "MQTT broker"),
        ],
        Vec::new(),
        Vec::new(),
    );
    let view = peer_view(topology, None, plain());
    // What is chosen of these is declared for the program, whose project is not on this computer (§5.9).
    for (name, label) in [
        ("EtherCAT bus", "Choose channels"),
        ("Boiler house", "Choose variables"),
    ] {
        let choice = action(&connection(&view, name).inspector.primary, "browse");
        assert_eq!(
            (choice.label.as_str(), choice.enabled),
            (label, false),
            "{name}"
        );
        assert_eq!(
            choice.reason.as_deref(),
            Some(
                "The project of the runtime Line runtime is not on this computer. Open its project to \
                 change its settings."
            ),
            "{name}"
        );
    }
    for (name, label, kind) in [
        ("OPC UA server", "Choose variables", "symbols"),
        ("ADS server", "Choose variables", "symbols"),
    ] {
        let conn = connection(&view, name);
        let actions = &conn.inspector.primary;
        let browse = action(actions, "browse");
        assert_eq!(browse.label, label, "{name}");
        assert_eq!(
            (browse.emphasis, browse.enabled),
            (Emphasis::Secondary, true),
            "{name}"
        );
        assert_eq!(
            actions.last().map(|last| last.id.as_str()),
            Some("browse"),
            "{name} lists the choice after its other actions"
        );
        assert_eq!(
            browse_request(browse),
            &json!({
                "source": { "connection": conn.id.as_str(), "connection_name": name },
                "kind": kind,
            }),
            "the panel adds its session and the number of the request"
        );
    }
    for name in ["Modbus meter", "MQTT broker"] {
        let actions = &connection(&view, name).inspector.primary;
        assert!(
            actions.iter().all(|action| action.id != "browse"),
            "{name} offers no choice"
        );
    }
}

/// Specification 25 §5.4. Catches a device of the open project that cannot be read before the program
/// runs, although this computer reaches it as the program will.
#[test]
fn a_device_of_a_project_here_is_browsed_before_anything_runs() {
    let view = project_view(
        &gathered(
            stopped_browsable_project(),
            vec![unanswered(TargetOrigin::Configured, CONFIGURED_CONTROL)],
        ),
        &request(host(RunMode::Simulate, "")),
        None,
        NOW_MS,
    );
    for (name, label) in [
        ("Press", "Choose variables"),
        ("Boiler house", "Choose variables"),
        ("EtherCAT bus", "Choose channels"),
        ("OPC UA server", "Choose variables"),
    ] {
        let panel = &connection(&view, name).inspector;
        // One whose variables nobody has chosen yet offers it where it says so.
        let mut offered = panel
            .problem
            .iter()
            .flat_map(|problem| &problem.fix)
            .chain(&panel.primary);
        let browse = offered
            .find(|action| action.id == "browse")
            .unwrap_or_else(|| panic!("{name} offers its choice"));
        assert_eq!(
            (
                browse.label.as_str(),
                browse.enabled,
                browse.reason.as_deref()
            ),
            (label, true, None),
            "{name}"
        );
    }
}
