//! What the files of a running runtime hold and its program does not use yet (specification 11
//! §6.8.1a, specification 25 §5.6).

use serde_json::{json, Value};

use super::fixtures::{answered, runtime};
use super::merge::{configuration, one_runtime, simulator_round, RESTART_TO_APPLY};
use crate::topology::{self, identity, RuntimeReport, TopologyInputs};

/// The client endpoint `id` of the runtime `mixer`, as a report gives it.
fn client(
    id: &str,
    protocol: &str,
    name: &str,
    address: &str,
    health: &str,
    params: Value,
) -> Value {
    let mut client = json!({
        "id": format!("endpoint:mixer:{id}"), "kind": "client", "protocol": protocol, "name": name,
        "address": address, "role": "client", "health": health, "detail": "", "owned": false,
        "supports_test": false,
    });
    client["params"] = params;
    client
}

/// A runtime on another computer has its files there, so that only its own report can say what they got
/// since its start. Catches a PLC or a server that was added to a running runtime and is on no card
/// before the next start, and a PLC that got another name and lost its panel.
#[test]
fn a_running_runtime_shows_what_its_files_got_since_its_start() {
    let plc = |name: &str, health: &str| {
        let link = json!({"link": format!("s7:{name}")});
        client(
            &format!("s7:{name}"),
            "s7",
            name,
            "192.0.2.7:102",
            health,
            link,
        )
    };
    let server =
        |name: &str| json!({"name": name, "endpoint_url": format!("opc.tcp://{name}:4840")});
    let opcua = |health: &str, servers: Value| {
        client(
            "opcua_client",
            "opcua_client",
            "OPC UA client",
            "",
            health,
            json!({"connections": servers}),
        )
    };
    let filler = client(
        "enip:filler",
        "enip",
        "filler",
        "192.0.2.8:44818",
        "configured_policy",
        json!({"link": "enip:filler"}),
    );
    let report = one_runtime(
        4,
        json!({
            "runtime_id": "mixer", "name": "mixer", "mode": "online", "cycle_ms": 10,
            "health": "connected", "detail": "", "restart_to_apply": true,
            "endpoints": [plc("press", "connected"), opcua("connected", json!([server("boiler")]))],
            "saved": [
                plc("kiln", "configured_policy"), filler,
                opcua("configured_policy", json!([server("boiler"), server("tank")])),
            ],
        }),
    );
    let live = RuntimeReport {
        stable_id: Some("trust-mixer".to_owned()),
        ..answered("tls://192.0.2.5:9901", report)
    };
    for (primary, peers) in [(Some(live.clone()), Vec::new()), (None, vec![live])] {
        let merged = topology::merge(&TopologyInputs {
            primary,
            peers,
            ..TopologyInputs::default()
        });
        let mixer = runtime(&merged, "mixer");
        assert_eq!(mixer.health, "connected");
        let drawn: Vec<(&str, &str, &str)> = mixer
            .endpoints
            .iter()
            .map(|endpoint| {
                (
                    endpoint.name.as_str(),
                    endpoint.health.as_str(),
                    endpoint.detail.as_str(),
                )
            })
            .collect();
        assert_eq!(
            drawn,
            [
                ("kiln", "connected", ""),
                ("boiler", "connected", ""),
                ("filler", "configured_policy", RESTART_TO_APPLY),
                ("tank", "configured_policy", RESTART_TO_APPLY),
            ]
        );
    }
}

/// Specification 25 §5.6: a server of a running client is the one with its name and address, wherever its
/// file has it now, and it has the identity of that place, by which its settings are changed. Catches a
/// server that hides behind the one whose place it took, one that is on the canvas twice, and an edit of the
/// one that stayed which the project refuses.
#[test]
fn a_server_stays_itself_when_its_file_moves_it() {
    let server =
        |name: &str| json!({"name": name, "endpoint_url": format!("opc.tcp://{name}:4840")});
    let opcua = |health: &str, servers: Value| {
        client(
            "opcua_client",
            "opcua_client",
            "OPC UA client",
            "",
            health,
            json!({"connections": servers}),
        )
    };
    let moved = json!({"name": "boiler", "endpoint_url": "opc.tcp://192.0.2.9:4840"});
    for (files, expected) in [
        (
            json!([server("tank"), server("boiler"), server("press")]),
            vec![
                ("boiler", "connected", 1),
                ("press", "connected", 2),
                ("tank", "configured_policy", 0),
            ],
        ),
        // One that the files do not hold any more runs on until the restart, in nobody's place.
        (
            json!([server("press")]),
            vec![("boiler", "connected", 1), ("press", "connected", 0)],
        ),
        (
            json!([server("press"), moved]),
            vec![("boiler", "connected", 1), ("press", "connected", 0)],
        ),
    ] {
        let report = one_runtime(
            4,
            json!({
                "runtime_id": "mixer", "name": "mixer", "mode": "online", "cycle_ms": 10,
                "health": "connected", "detail": "",
                "endpoints": [opcua("connected", json!([server("boiler"), server("press")]))],
                "saved": [opcua("configured_policy", files.clone())],
            }),
        );
        let merged = topology::merge(&TopologyInputs {
            primary: Some(answered("tls://192.0.2.5:9901", report)),
            ..TopologyInputs::default()
        });
        let drawn: Vec<(&str, &str, usize)> = runtime(&merged, "mixer")
            .endpoints
            .iter()
            .map(|endpoint| {
                let place = identity::place(&endpoint.id).expect("a place in the file");
                (endpoint.name.as_str(), endpoint.health.as_str(), place)
            })
            .collect();
        assert_eq!(drawn, expected, "{files}");
    }
}

/// Specification 25 §5.6: a connection carries what the files say and what the program runs with. The project
/// on this computer counts before the files of the runtime, which hold a copy of it. Catches a panel that
/// shows, and a choice of variables that starts from, what the program ran with before the last save; and a
/// device that somebody turned off and that is still on.
#[test]
fn a_connection_carries_what_its_files_say_beside_what_runs() {
    let server = |health: &str, name: &str| {
        let endpoint_url = "opc.tcp://192.0.2.9:4840";
        let connection = json!({"name": name, "endpoint_url": endpoint_url});
        let mut server = client(
            "opcua_client",
            "opcua_client",
            "OPC UA client",
            endpoint_url,
            health,
            json!({"connections": [connection]}),
        );
        server["id"] = json!("endpoint:RESOURCE:opcua_client");
        server
    };
    let named =
        |settings: Option<&Value>| settings.and_then(|s| s["name"].as_str().map(str::to_owned));
    let running = |saved: Value| {
        one_runtime(
            4,
            json!({
                "runtime_id": "RESOURCE", "name": "RESOURCE", "mode": "simulate", "cycle_ms": 10,
                "health": "simulate", "detail": "", "source": "self",
                "endpoints": [server("connected", "Boiler")], "saved": saved,
            }),
        )
    };
    let merged = |live: Value, project: Value| {
        let inputs = simulator_round(live, configuration("RESOURCE", project));
        runtime(&topology::merge(&inputs), "RESOURCE")
            .endpoints
            .clone()
    };

    // Its own files were changed and turn it off; the project here has another name for it and has it on.
    let live = running(json!([server("disabled", "Boiler 2")]));
    let both = merged(
        live.clone(),
        json!([server("configured_policy", "Boiler 3")]),
    );
    let [boiler] = &both[..] else {
        panic!("one server: {both:?}");
    };
    assert_eq!(boiler.health, "connected", "what the program says of it");
    assert_eq!(named(boiler.params.as_ref()).as_deref(), Some("Boiler"));
    assert_eq!(
        named(boiler.stored_params.as_ref()).as_deref(),
        Some("Boiler 2")
    );
    assert_eq!(
        named(boiler.settings()).as_deref(),
        Some("Boiler 3"),
        "the project here counts"
    );
    assert_eq!(
        (boiler.stored_off, boiler.project_off),
        (Some(true), Some(false))
    );
    assert!(boiler.differs_there() && boiler.runs_with_others());
    assert!(
        !boiler.as_switched(true).is_off(),
        "the project here has it on"
    );
    assert!(
        boiler.as_switched(false).is_off(),
        "the files there have it off"
    );

    // The same without a project here.
    let alone = merged(live, json!([]));
    assert_eq!(named(alone[0].settings()).as_deref(), Some("Boiler 2"));
    assert_eq!(
        (alone[0].stored_off, alone[0].project_off),
        (Some(true), None)
    );
    assert!(!alone[0].differs_there() && alone[0].runs_with_others());
    assert!(alone[0].as_switched(true).is_off());

    // Nothing waits.
    let same = merged(
        running(json!([])),
        json!([server("configured_policy", "Boiler")]),
    );
    assert_eq!(named(same[0].settings()).as_deref(), Some("Boiler"));
    assert!(!same[0].differs_there() && !same[0].runs_with_others());
}
