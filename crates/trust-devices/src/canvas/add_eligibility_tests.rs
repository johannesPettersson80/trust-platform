//! Edit must offer only actions that can be performed at the named destination (§5.14).

use serde_json::{json, Value};

use super::plans_tests::{configured_params, drawn, project_of, reported, source_of};
use super::tests::{answered, catalog, merged, report, result, runtime};
use super::{act, CanvasReply};
use crate::fake_runtime::{FakeRuntime, Script};

const LINE: &str = "tcp://192.0.2.1:5680";
const OTHER: &str = "tcp://192.0.2.2:5680";

#[test]
fn independent_additions_never_lend_a_catalog_to_unverified_controllers() {
    // The global schema can be the offline tool's fallback. A status-only chip, a
    // peer with no schema and a managed project that failed to load cannot use it.
    let drawing = merged(json!({
        "run_mode":"online","session":{"run_target":LINE},
        "schema":catalog(),"offline_schema":catalog(),"plant_available":true,
        "primary":{"endpoint":LINE,"status":"online_reachable",
            "topology":{"error":"unsupported request"},
            "control_status":{"ok":{"state":"running","platform":"esp32c6","plc_name":"Chip"}}},
        "peers":[answered(OTHER,"Peer",report("host:b","192.0.2.2","Peer","connected",&[]))],
        "managed":[{"name":"Local","control_endpoint":"tcp://127.0.0.1:9922",
                    "state":"stopped","project_dir":"/missing"}]
    }));
    let fleet = drawing.fleet.as_ref().unwrap();
    assert!(drawing.edit_unavailable[&runtime(fleet, "Chip").id].contains("status only"));
    for name in ["Chip", "Peer", "Local"] {
        let id = &runtime(fleet, name).id;
        assert!(drawing.edit_unavailable.contains_key(id));
        assert!(!drawing.add_options.contains_key(id));
        assert!(!drawing.form_scopes.contains_key(id));
    }
}

#[test]
fn independent_additions_isolate_the_selected_managed_project_from_the_workspace() {
    // A selected managed program and the open project both declare RESOURCE.
    // Local writes follow the registry. Neither program borrows the other's devices.
    let gpio = reported(
        "endpoint:RESOURCE:gpio",
        "gpio",
        json!({"backend":"libgpiod"}),
    );
    let meter = reported(
        "endpoint:RESOURCE:modbus_tcp",
        "modbus_tcp",
        json!({"unit_id":9}),
    );
    let mut primary = answered(
        LINE,
        "Controller",
        report("host:a", "192.0.2.1", "Controller", "connected", &[]),
    );
    primary["schema"] = catalog();
    let mut request = json!({
        "primary":primary,"session":{"run_target":"Machine"},"run_mode":"online",
        "project_dir":"/workspace","project":report("host:a","192.0.2.1","Workspace","stopped",&[gpio]),
        "offline_schema":catalog(),"plant_available":true,
        "managed":[{"name":"Machine","control_endpoint":LINE,"project_dir":"/machine","state":"running",
            "project":report("host:a","192.0.2.1","Resource","stopped",&[meter])}]
    });
    let drawing = merged(request.clone());
    let fleet = drawing.fleet.as_ref().unwrap();
    let live = runtime(fleet, "Machine");
    let disk = runtime(fleet, "Workspace");
    assert_eq!(live.endpoints.len(), 1);
    assert_eq!(live.endpoints[0].protocol, "modbus_tcp");
    assert_eq!(disk.endpoints.len(), 1);
    assert_eq!(disk.endpoints[0].protocol, "gpio");
    assert!(drawing.add_options[&disk.id].plant && !drawing.add_options[&live.id].plant);
    assert_eq!(drawing.plant_runtime_id.as_ref(), Some(&disk.id));
    assert_ne!(drawing.plant_runtime_id, drawing.default_runtime_id);
    // The selected managed controller at LINE is not the stopped workspace owner: only a
    // status loaded for the stopped project (no endpoint) is current for its plants.
    assert!(drawing.plant_status_current);
    let mut selected = request.clone();
    selected["plant_status_endpoint"] = json!(LINE);
    assert!(!merged(selected).plant_status_current);
    let mut other = request.clone();
    other["plant_status_endpoint"] = json!(OTHER);
    assert!(!merged(other).plant_status_current);
    let mut unloaded = request.clone();
    unloaded["plant_available"] = json!(false);
    assert!(!merged(unloaded).plant_status_current);
    // The first pass resolves the owner before loading this project's plant status.
    request["plant_available"] = json!(false);
    assert_eq!(
        merged(request.clone()).plant_runtime_id.as_ref(),
        Some(&disk.id)
    );
    request["project_dir"] = Value::Null;
    assert_eq!(merged(request).plant_runtime_id, None);
    assert_eq!(
        json!(drawing.form_scopes[&live.id])["project_dir"],
        "/machine"
    );
    assert_eq!(
        json!(drawing.form_scopes[&disk.id])["project_dir"],
        "/workspace"
    );
}

#[test]
fn plant_status_current_matches_only_the_live_workspace_owner_endpoint() {
    // Specification 25 §5.9: a live workspace's cached plant status is current only when it
    // was loaded from that workspace owner's own endpoint. Another endpoint, a stopped answer,
    // no loaded status, or no workspace project is not current.
    let mut request = json!({
        "run_mode":"online","session":{"run_target":LINE},
        "project_dir":"/workspace","schema":catalog(),
        "primary":answered(LINE, "Line", report("host:a","192.0.2.1","Line","connected",&[])),
        "plant_available":true,"plant_status_endpoint":LINE
    });
    let drawing = merged(request.clone());
    let owner = runtime(drawing.fleet.as_ref().unwrap(), "Line");
    assert_eq!(drawing.plant_runtime_id.as_ref(), Some(&owner.id));
    assert!(drawing.plant_status_current);
    request["plant_status_endpoint"] = json!(OTHER);
    assert!(!merged(request.clone()).plant_status_current);
    request["plant_status_endpoint"] = Value::Null;
    assert!(!merged(request.clone()).plant_status_current);
    request["plant_status_endpoint"] = json!(LINE);
    request["plant_available"] = json!(false);
    assert!(!merged(request.clone()).plant_status_current);
    request["plant_available"] = json!(true);
    request["project_dir"] = Value::Null;
    assert_eq!(merged(request.clone()).plant_runtime_id, None);
    assert!(!merged(request).plant_status_current);
}

fn submit(request: Value) -> CanvasReply {
    act(&serde_json::from_value(request).expect("a canvas action")).expect("a reply")
}

#[test]
fn eligible_protocols_on_the_offline_simulator_preserve_all_groups_and_gate_plants() {
    // The catalog works before starting the simulator. The plant service can be unavailable
    // independently. An empty workspace and an unselected target cannot receive a Save.
    let mut request = json!({
        "run_mode":"simulate", "session":{"run_target":"simulator"},
        "project_dir":"/project", "schema":catalog()
    });
    let offline = merged(request.clone());
    let menu = &offline.add_options["runtime:local"];
    assert_eq!(menu.destination, "This computer › Simulator");
    assert!(menu.menu);
    assert!(!menu.plant);
    let names: Vec<_> = menu
        .groups
        .iter()
        .map(|group| group.label.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "Devices and I/O",
            "Read tags from another PLC or server",
            "Share truST values",
            "Send and receive messages",
            "Advanced integrations"
        ]
    );
    assert_eq!(menu.groups[0].entries[2].protocol, "gpio");
    assert_eq!(menu.groups[0].entries[3].protocol, "simulated");
    assert_eq!(menu.groups[4].entries[3].protocol, "runtime_cloud");
    request["schema"] = Value::Null;
    assert!(merged(request.clone()).add_options.is_empty());
    request["plant_available"] = json!(true);
    let plants = merged(request.clone());
    assert!(plants.add_options["runtime:local"].menu);
    assert!(plants.add_options["runtime:local"].plant);
    assert_eq!(
        plants.add_options["runtime:local"].groups,
        Vec::<super::CanvasAddGroup>::new()
    );
    request["schema"] = catalog();
    request["session"] = json!({});
    assert!(merged(request.clone()).add_options.is_empty());
    request["session"] = json!({"run_target":"simulator"});
    request["project_dir"] = Value::Null;
    assert!(merged(request).add_options.is_empty());
}

#[test]
fn eligible_protocols_follow_the_serving_runtime_and_refuse_a_withdrawn_protocol() {
    // A runtime serves fewer protocols than the tool. A discovery-only and a read-only
    // protocol must not make empty groups. A new protocol still belongs in Other choices.
    let server = FakeRuntime::start(Script::running());
    let schema = json!({"protocols":[
        {"id":"gpio","actions":["add","upsert"],"supports_multi_instance":true},
        {"id":"mqtt","actions":["test"]},
        {"id":"discovery","actions":["upsert","discover"]},
        {"id":"future_device","title":"Future device","actions":["upsert"]}
    ]});
    let draw = |target: &str| {
        merged(json!({
            "primary":answered(&server.endpoint, "Line", report(
                "host:a", "192.0.2.1", "Line", "connected", &[])),
            "peers":[answered(OTHER, "Peer", report(
                "host:b", "192.0.2.2", "Peer", "connected", &[]))],
            "run_mode":"online","session":{"run_target":target},
            "schema":schema,"plant_available":true
        }))
    };
    let drawing = draw(&server.endpoint);
    let fleet = drawing.fleet.as_ref().unwrap();
    let owner = runtime(fleet, "Line");
    let other = runtime(fleet, "Peer");
    assert_eq!(drawing.add_options.len(), 1);
    assert!(!drawing.add_options.contains_key(&other.id));
    let menu = &drawing.add_options[&owner.id];
    assert!(menu.destination.ends_with(" › Line"));
    assert!(!menu.plant);
    assert_eq!(menu.groups.len(), 2);
    assert_eq!(menu.groups[0].entries.len(), 1);
    assert_eq!(menu.groups[0].entries[0].title, "GPIO");
    assert_eq!(menu.groups[1].label, "Other choices");
    assert!(menu.groups[1].advanced);
    assert_eq!(menu.groups[1].entries[0].protocol, "future_device");
    assert!(draw("tcp://192.0.2.99:5680").add_options.is_empty());
    let stale = submit(json!({
        "op":"comm_apply","runtime":{"endpoint":server.endpoint},
        "args":{"runtime_id":owner.id,"run_target":server.endpoint,
            "form_scope":drawing.form_scope,"protocol":"mqtt","schema":catalog()}
    }));
    assert_eq!(result(&stale)["lifecycle_effect"], "blocked");
    assert_eq!(server.count("comm.apply"), 0);
}

#[test]
fn contextual_add_owner_offers_only_supported_additions_on_identified_connections() {
    // The two runtimes repeat the same raw endpoint IDs. A connection menu must be on
    // the owner alone. A blank client, an unidentifiable bus and MQTT have no additions.
    let endpoints = [
        reported(
            "endpoint:RESOURCE:ads",
            "ads",
            json!({
                "connections":[{"name":"PLC","host":"192.0.2.12","ams_port":851}]
            }),
        ),
        reported(
            "endpoint:RESOURCE:opcua_client",
            "opcua_client",
            json!({
                "connections":[{"name":"Server","endpoint_url":"opc.tcp://192.0.2.3:4840"}]
            }),
        ),
        reported("endpoint:RESOURCE:opcua", "opcua", json!({"enabled":true})),
        reported(
            "endpoint:RESOURCE:ads_server",
            "ads_server",
            json!({"enabled":true}),
        ),
        reported(
            "endpoint:RESOURCE:ethercat",
            "ethercat",
            json!({"adapter":"eth0"}),
        ),
        reported("endpoint:RESOURCE:mqtt", "mqtt", json!({})),
        reported("endpoint:RESOURCE:ads:1", "ads", json!({"connections":[]})),
        reported("unknown", "ethercat", json!({"adapter":"eth1"})),
    ];
    let mut request = json!({
        "project_dir":"/project","run_mode":"online","session":{"run_target":LINE},
        "schema":catalog(), "plant_available":true,
        "primary":answered(LINE, "Line", report("host:a","192.0.2.1","Line","connected",&endpoints)),
        "peers":[answered(OTHER, "Peer", report("host:b","192.0.2.2","Peer","connected",&endpoints))]
    });
    let drawing = merged(request.clone());
    let fleet = drawing.fleet.as_ref().unwrap();
    let owner = runtime(fleet, "Line");
    let peer = runtime(fleet, "Peer");
    let menu = &drawing.add_options[&owner.id];
    assert!(menu.plant);
    assert!(!drawing.add_options.contains_key(&peer.id));
    assert_eq!(menu.connections.len(), 5);
    for (index, label) in [
        "Add tags",
        "Add nodes",
        "Choose globals",
        "Choose globals",
        "Add channels",
    ]
    .iter()
    .enumerate()
    {
        assert_eq!(menu.connections[&owner.endpoints[index].id], *label);
        assert!(!menu.connections.contains_key(&peer.endpoints[index].id));
    }

    // An ADS tag browser on the same connection must also notice a withdrawn capability.
    request["schema"] = json!({"protocols":[{"id":"ads","actions":["upsert"]}]});
    let changed = merged(request);
    assert!(changed.add_options[&owner.id].connections.is_empty());
    let args = json!({"form_scope":drawing.form_scope, "connection":owner.endpoints[0].id,
        "run_target":LINE, "target":{"host":"192.0.2.12"}});
    let write = |args: Value, live: &str| {
        let reply = submit(json!({
            "op":"ads_tags_add","project":"/project","runtime":{"endpoint":live},"args":args
        }));
        assert!(!reply.applied);
        assert!(reply.notice.unwrap().text.contains("reopen"));
        assert_eq!(reply.result.unwrap()["addedCount"], 0);
    };
    write(args.clone(), OTHER);
    let mut stale = args;
    stale["form_scope"] = json!(changed.form_scope);
    write(stale, LINE);
}

#[test]
fn a_connection_action_alone_cannot_open_an_empty_runtime_menu() {
    // A server can still offer its globals when the runtime's catalog offers no new devices.
    let server = reported("endpoint:RESOURCE:opcua", "opcua", json!({"enabled":true}));
    let drawing = merged(json!({
        "project_dir":"/project","run_mode":"online","session":{"run_target":LINE},
        "schema":{"protocols":[{"id":"opcua","actions":["browse_symbols"]}]},
        "primary":answered(LINE, "Line", report("host:a","192.0.2.1","Line","connected",&[server]))
    }));
    let owner = runtime(drawing.fleet.as_ref().unwrap(), "Line");
    let options = &drawing.add_options[&owner.id];
    assert!(!options.menu);
    assert_eq!(
        options.connections[&owner.endpoints[0].id],
        "Choose globals"
    );
}

#[test]
fn contextual_add_owner_rechecks_the_bus_and_folder_before_an_offline_write() {
    // A stopped controller can still be configured. A stale selection, missing owner,
    // deleted bus or different project must leave the file untouched.
    let io =
        "[[io.drivers]]\nname = \"ethercat\"\nparams = { adapter = \"eth0\", timeout_ms = 250 }\n";
    let project = project_of("contextual-bus", io);
    let other = project_of("contextual-bus-other", io);
    let configured = trust_runtime::control::offline_fleet_topology_json(&project.path).unwrap();
    let drawing = merged(json!({
        "run_mode":"online","project":configured,"project_dir":project.path,
        "schema":catalog(),"session":{"run_target":LINE},
        "primary":{"endpoint":LINE,"status":"online_unreachable"}
    }));
    let fleet = drawing.fleet.as_ref().unwrap();
    let owner = runtime(fleet, "line");
    let menu = &drawing.add_options[&owner.id];
    assert_eq!(menu.connections[&owner.endpoints[0].id], "Add channels");
    let bus = &drawn(fleet, "line", "ethercat")[0];
    let mut args = source_of(bus);
    args["target"] = bus["params"].clone();
    args["paths"] = json!(["ethercat.slot1.channel1"]);
    args["form_scope"] = json!(drawing.form_scope);
    args["run_target"] = json!(LINE);
    let request = json!({"op":"ethercat_channels","project":project.path,"args":args});
    for (field, wrong) in [
        ("run_target", json!(OTHER)),
        ("connection", json!("removed")),
        ("form_scope", Value::Null),
    ] {
        let mut stale = request.clone();
        stale["args"][field] = wrong;
        assert!(submit(stale).notice.unwrap().text.contains("reopen"));
    }
    let mut wrong_folder = request.clone();
    wrong_folder["project"] = json!(other.path);
    assert!(!submit(wrong_folder).applied);
    for folder in [&project, &other] {
        assert_eq!(std::fs::read_to_string(folder.join("io.toml")).unwrap(), io);
    }
    let reply = submit(request);
    assert!(reply.applied, "{reply:?}");
    assert_eq!(
        configured_params(&project, "ethercat")[0]["selected_channels"],
        json!(["ethercat.slot1.channel1"])
    );
    // A discovered device has no canvas node and still uses its own adapter.
    let found = submit(json!({
        "op":"ethercat_channels","project":other.path,
        "args":{"target":{"adapter":"eth0"},"paths":["ethercat.slot1.channel2"]}
    }));
    assert!(found.applied, "{found:?}");
}

#[test]
fn an_empty_hint_needs_program_evidence_or_the_simulator() {
    // An answering control endpoint alone says nothing about a program's devices.
    let mut primary = answered(
        LINE,
        "Line",
        report("host:a", "192.0.2.1", "Line", "connected", &[]),
    );
    let empty = |request: Value, name: &str| {
        let fleet = merged(request).fleet.unwrap();
        let node = runtime(&fleet, name);
        json!(node)["emptyHint"].clone()
    };
    assert_eq!(
        empty(json!({"run_mode":"online","primary":primary}), "Line"),
        Value::Null
    );
    primary["control_status"] = json!({"ok":{"state":"running"}});
    assert_eq!(
        empty(json!({"run_mode":"online","primary":primary}), "Line"),
        "No devices yet"
    );
    assert_eq!(
        empty(json!({"run_mode":"simulate"}), "Simulator"),
        "No devices yet"
    );
}
