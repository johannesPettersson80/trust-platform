//! Exercise the public canvas action boundary (§5.9) with Rust's own topology output.

use serde_json::{json, Value};

use crate::canvas::save_tests::{form_values, project};
use crate::canvas::tests::{answered, catalog, endpoint, merged, report, result, runtime};
use crate::canvas::{act, CanvasReply, CanvasTopology};
use crate::fake_runtime::{FakeRuntime, Reply, Script};

fn submit(value: Value) -> CanvasReply {
    act(&serde_json::from_value(value).expect("a canvas request")).expect("a form reply")
}

fn refuses(request: Value) {
    let reply = submit(request);
    assert!(!reply.applied);
    assert_eq!(result(&reply)["lifecycle_effect"], "blocked");
    assert!(result(&reply)["message"]
        .as_str()
        .is_some_and(|text| text.contains("reopen")));
}

// Both machines use the same resource and driver IDs. Only the owning node will do.
fn line(host: &str, name: &str) -> Value {
    let meter = endpoint(
        "endpoint:RESOURCE:modbus_tcp",
        "modbus_tcp",
        "Meter",
        "connected",
        "Polling.",
    );
    report(host, "192.0.2.1", name, "connected", &[meter])
}

fn two_targets(a: &str, b: &str) -> CanvasTopology {
    merged(json!({
        "run_mode":"online", "session":{"run_target":a}, "schema":catalog(),
        "primary":answered(a, "Line A", line("host:a", "Line A")),
        "peers":[answered(b, "Line B", line("host:b", "Line B"))],
        "discovered":[{"id":"local","protocol":"modbus_tcp"}]
    }))
}

#[test]
fn a_peer_add_edit_or_summary_test_never_sends_to_the_selected_controller() {
    // The form used to display B but use the active session A. A valid node on A must
    // also stop working if selection changes to B during the request or the next poll.
    let a = FakeRuntime::start(Script::running());
    let b = FakeRuntime::start(Script::running());
    let drawing = two_targets(&a.endpoint, &b.endpoint);
    let fleet = drawing.fleet.as_ref().unwrap();
    let own = runtime(fleet, "Line A");
    let other = runtime(fleet, "Line B");
    let meter = &own.endpoints[0].id;
    let foreign = &other.endpoints[0].id;
    assert_ne!(meter, foreign);
    assert_eq!(drawing.default_runtime_id.as_ref(), Some(&own.id));

    let request = |op: &str, mut args: Value| {
        args["protocol"] = json!("modbus_tcp");
        args["form_scope"] = json!(drawing.form_scope);
        args["run_target"] = json!(a.endpoint);
        json!({"op":op,"runtime":{"endpoint":a.endpoint},"args":args})
    };
    for op in ["comm_apply", "comm_test"] {
        refuses(request(
            op,
            json!({"runtime_id":other.id,"target":other.id}),
        ));
        refuses(request(op, json!({"runtime_id":own.id,"target":other.id})));
        refuses(request(op, json!({"connection":foreign,"project":true})));
        refuses(request(op, json!({})));

        let add = request(op, json!({"runtime_id":own.id}));
        let mut no_scope = add.clone();
        no_scope["args"]
            .as_object_mut()
            .unwrap()
            .remove("form_scope");
        refuses(no_scope);
        let mut stale_selection = add.clone();
        stale_selection["args"]["run_target"] = json!(b.endpoint);
        refuses(stale_selection);
        let mut stale_endpoint = add;
        stale_endpoint["runtime"]["endpoint"] = json!(b.endpoint);
        refuses(stale_endpoint);
        let mut stale_form = request(op, json!({"connection":meter,"project":true}));
        stale_form["args"]["form_scope"] = json!(two_targets(&b.endpoint, &a.endpoint).form_scope);
        stale_form["args"]["run_target"] = json!(b.endpoint);
        stale_form["runtime"]["endpoint"] = json!(b.endpoint);
        refuses(stale_form);
    }
    refuses(request("comm_test", json!({"target":foreign})));
    let mut wrong_protocol = request("comm_test", json!({"target":meter}));
    wrong_protocol["args"]["protocol"] = json!("mqtt");
    refuses(wrong_protocol);
    for server in [&a, &b] {
        assert_eq!(server.count("comm.test"), 0);
        assert_eq!(server.count("comm.apply"), 0);
    }
}

#[test]
fn only_the_owner_receives_the_add_edit_and_summary_test() {
    // Ensure the protection still allows a healthy controller and distinguishes a
    // new device from a saved connection with the same protocol.
    let a = FakeRuntime::start(
        Script::running()
            .answer("comm.test", Reply::Result(json!({"ok":true})))
            .answer("comm.apply", Reply::Result(json!({"applied":true}))),
    );
    let b = FakeRuntime::start(Script::running());
    let drawing = two_targets(&a.endpoint, &b.endpoint);
    let owner = runtime(drawing.fleet.as_ref().unwrap(), "Line A");
    let meter = &owner.endpoints[0].id;
    let send = |op: &str, mut args: Value| {
        args["protocol"] = json!("modbus_tcp");
        args["form_scope"] = json!(drawing.form_scope);
        args["run_target"] = json!(a.endpoint);
        args["params"] = json!({"address":"192.0.2.3:502","unit_id":9});
        submit(json!({"op":op,"runtime":{"endpoint":a.endpoint},"args":args}))
    };
    assert!(
        send(
            "comm_apply",
            json!({"runtime_id":owner.id,"target":owner.id})
        )
        .applied
    );
    assert!(send("comm_apply", json!({"connection":meter,"project":true})).applied);
    let tested = send("comm_test", json!({"target":meter}));
    assert_eq!(result(&tested)["lifecycle_effect"], "test_ok");
    assert_eq!(a.count("comm.test"), 1);
    assert_eq!(a.count("comm.apply"), 2);
    assert_eq!(b.count("comm.test"), 0);
    assert_eq!(b.count("comm.apply"), 0);
}

#[test]
fn a_disappeared_owner_or_switched_folder_cannot_receive_an_offline_save() {
    // A configured project is editable offline, even if the primary probe failed.
    // The peer, a stale ID and the same resource name in another folder are not substitutes.
    let io = "[[io.drivers]]\nname = \"modbus-tcp\"\nparams = { address = \"10.0.0.1:502\", unit_id = 1 }\n";
    let folder = project("scope-own", io);
    let other = project("scope-foreign", io);
    let target = "tcp://192.0.2.1:5680";
    let drawing = merged(json!({
        "run_mode":"online", "project_dir":folder.path, "session":{"run_target":target},
        "project":line("host:a", "Line A"),
        "primary":{"endpoint":target,"status":"online_unreachable"},
        "peers":[answered("tcp://192.0.2.2:5680", "Line B", line("host:b", "Line B"))],
    }));
    let fleet = drawing.fleet.as_ref().unwrap();
    let owner = runtime(fleet, "Line A");
    let peer = runtime(fleet, "Line B");
    let save = |mut args: Value| {
        args["protocol"] = json!("modbus_tcp");
        args["schema"] = catalog();
        args["values"] = json!(form_values(
            "modbus_tcp",
            &[("address", "10.0.0.9:502"), ("unit_id", "9")]
        ));
        args["run_target"] = json!(target);
        args["form_scope"] = json!(drawing.form_scope);
        json!({"op":"comm_save","project":folder.path,"args":args})
    };
    refuses(save(json!({"runtime_id":peer.id})));
    refuses(save(json!({"runtime_id":"vanished"})));
    for action in ["upsert", "remove", "disable"] {
        refuses(save(
            json!({"connection":peer.endpoints[0].id,"project":true,"action":action}),
        ));
    }
    let edit = save(json!({"connection":owner.endpoints[0].id,"project":true,"action":"upsert"}));
    let mut wrong_folder = edit.clone();
    wrong_folder["project"] = json!(other.path);
    refuses(wrong_folder);
    let mut wrong_target = edit.clone();
    wrong_target["args"]["run_target"] = json!("simulator");
    refuses(wrong_target);
    for project in [&folder, &other] {
        assert_eq!(
            std::fs::read_to_string(project.join("io.toml")).unwrap(),
            io
        );
    }
    let saved = submit(edit);
    assert!(saved.applied, "{saved:?}");
    assert!(std::fs::read_to_string(folder.join("io.toml"))
        .unwrap()
        .contains("10.0.0.9:502"));
}

#[test]
fn the_drawn_simulator_accepts_a_project_save_but_has_no_live_endpoint() {
    // The stopped simulator is the project's destination with its special, unencoded ID.
    let folder = crate::test_project::TempFolder::new("scope-simulator");
    let drawing = merged(json!({
        "project_dir":folder.path,"run_mode":"simulate","session":{"run_target":"simulator"},
        "schema":catalog()
    }));
    assert_eq!(drawing.default_runtime_id.as_deref(), Some("runtime:local"));
    let args = json!({
        "protocol":"gpio","schema":catalog(),"values":form_values("gpio",&[("backend","libgpiod")]),
        "run_target":"simulator","runtime_id":"runtime:local","form_scope":drawing.form_scope
    });
    let b = FakeRuntime::start(Script::running());
    refuses(json!({"op":"comm_apply","runtime":{"endpoint":b.endpoint},"args":args}));
    assert_eq!(b.count("comm.apply"), 0);
    let saved = submit(json!({"op":"comm_save","project":folder.path,"args":args}));
    assert!(saved.applied, "{saved:?}");
    assert_eq!(result(&saved)["node_id"], "gpio:0");
}

#[test]
fn local_discovery_and_the_toolbar_never_fall_back_to_the_first_peer() {
    // The saved peer is drawn first. The selected owner is on the other host.
    let a = "tcp://192.0.2.1:5680";
    let b = "tcp://192.0.2.2:5680";
    let draw = |selected: &str| {
        merged(json!({
            "run_mode":"online", "session":{"run_target":selected},
            "computers":[{"ssh":"192.0.2.2:22","endpoints":[b]}],
            "primary":answered(a, "Line A", line("host:a","Line A")),
            "peers":[answered(b, "Line B", line("host:b","Line B"))],
            "discovered":[{"id":"local","protocol":"modbus_tcp"}]
        }))
    };
    let drawing = draw(a);
    let fleet = drawing.fleet.as_ref().unwrap();
    let owner = runtime(fleet, "Line A");
    assert_eq!(fleet.hosts[1].runtimes[0].name, "Line B");
    assert_eq!(drawing.default_runtime_id.as_ref(), Some(&owner.id));
    assert_eq!(
        drawing.discovered[0].draft_runtime_id.as_ref(),
        Some(&owner.id)
    );
    let gone = draw("tcp://192.0.2.99:5680");
    assert!(gone.default_runtime_id.is_none());
    assert!(gone.discovered[0].draft_runtime_id.is_none());
}

#[test]
fn the_selected_live_controller_is_unambiguous_when_its_resource_differs_from_disk() {
    // The local configured card survives this merge. Choosing it by position would
    // present the wrong destination for the selected controller's communication form.
    let target = "tcp://192.0.2.1:5680";
    let mut configured = report("host:pc", "192.0.2.2", "Development", "stopped", &[]);
    configured["hosts"][0]["runtimes"][0]["runtime_id"] = json!("DEVELOPMENT");
    let drawing = merged(json!({
        "run_mode":"online","project":configured,"session":{"run_target":target},
        "primary":answered(target, "Production", line("host:controller","Production")),
    }));
    let fleet = drawing.fleet.as_ref().unwrap();
    let live = runtime(fleet, "Production");
    let offline = runtime(fleet, "Development");
    assert_ne!(live.id, offline.id);
    assert_eq!(offline.state_word, "Project configuration");
    assert!(offline.control_address.is_none() && offline.cycle.is_none());
    assert!(offline.controls.is_empty() && !offline.run_target);
    assert_eq!(drawing.default_runtime_id.as_ref(), Some(&live.id));
}

#[test]
fn a_live_simulators_hidden_endpoint_is_used_only_for_its_own_form() {
    // The simulator card exposes no socket. Preserve the actual endpoint in the host's scope
    // and refuse a submission after the simulator has restarted on another endpoint.
    let sim = FakeRuntime::start(
        Script::running().answer("comm.test", Reply::Result(json!({"ok":true}))),
    );
    let other = FakeRuntime::start(Script::running());
    let drawing = merged(json!({
        "run_mode":"simulate","session":{"run_target":"simulator"},
        "primary":answered(&sim.endpoint, "Simulator", line("host:pc","Line")),
        "simulator_endpoint":sim.endpoint,
        "simulator":{"running":true,"runtime_state":"running"},
    }));
    let card = runtime(drawing.fleet.as_ref().unwrap(), "Simulator");
    assert!(card.control_endpoint.is_none());
    assert_eq!(drawing.default_runtime_id.as_ref(), Some(&card.id));
    let test = |endpoint: &str| {
        json!({
            "op":"comm_test","runtime":{"endpoint":endpoint},
            "args":{"run_target":"simulator","protocol":"modbus_tcp",
                "target":card.endpoints[0].id,"form_scope":drawing.form_scope}
        })
    };
    refuses(test(&other.endpoint));
    let tested = submit(test(&sim.endpoint));
    assert_eq!(result(&tested)["lifecycle_effect"], "test_ok");
    assert_eq!(sim.count("comm.test"), 1);
    assert_eq!(other.count("comm.test"), 0);
}

#[test]
fn scan_from_another_runtime_uses_its_own_catalog_and_never_redirects_to_run() {
    // Specification 25 §2. Run targets A. Only B advertises GPIO. Its result cannot
    // be borrowed by A when B withdraws GPIO or disappears.
    let a = "tcp://192.0.2.1:5680";
    let b = "tcp://192.0.2.2:5680";
    let mut primary = answered(a, "Line A", line("host:a", "Line A"));
    primary["schema"] = json!({"protocols":[
        {"id":"ads","actions":["discover"]},
        {"id":"mqtt","actions":["apply"]},
        {"id":"ethercat","actions":["discover","apply"]}]});
    let mut peer = answered(b, "Line B", line("host:b", "Line B"));
    peer["schema"] = json!({"protocols":[{"id":"gpio","actions":["add","discover"]}]});
    let mut request = json!({
        "run_mode":"online","session":{"run_target":a},
        "primary":primary,"peers":[peer]
    });
    let drawing = merged(request.clone());
    let fleet = drawing.fleet.as_ref().unwrap();
    let owner = runtime(fleet, "Line B");
    let selected = runtime(fleet, "Line A");
    assert_eq!(
        drawing.discovery_protocols[&selected.id],
        ["ads", "ethercat"]
    );
    assert_eq!(drawing.discovery_protocols[&owner.id], ["gpio"]);
    request["discovered"] = json!([{"id":"pin","protocol":"gpio","originRuntimeId":owner.id}]);
    let found = merged(request.clone());
    assert_eq!(found.default_runtime_id.as_ref(), Some(&selected.id));
    assert_eq!(
        found.discovered[0].draft_runtime_id.as_ref(),
        Some(&owner.id)
    );
    assert_eq!(found.discovered[0].disabled_reason, None);
    request["primary"]["schema"] = request["peers"][0]["schema"].clone();
    request["peers"][0]["schema"]["protocols"][0]["actions"] = json!(["add"]);
    assert!(merged(request.clone()).discovered[0]
        .disabled_reason
        .is_some());
    request["peers"] = json!([]);
    let gone = merged(request);
    assert_eq!(gone.discovered[0].draft_runtime_id, None);
    assert!(gone.discovered[0].disabled_reason.is_some());
}

#[test]
fn advanced_imports_need_the_scan_origins_own_project() {
    // Specification 25 §2. Both catalogs advertise discovery but only A has files.
    let a = "tcp://192.0.2.1:5680";
    let b = "tcp://192.0.2.2:5680";
    let mut primary = answered(a, "Line A", line("host:a", "Line A"));
    let mut peer = answered(b, "Line B", line("host:b", "Line B"));
    let schema = json!({"protocols":[
        {"id":"ads","actions":["add","discover"]},
        {"id":"modbus_tcp","actions":["add","discover","test"]}
    ]});
    primary["schema"] = schema.clone();
    peer["schema"] = schema;
    let mut request = json!({
        "run_mode":"online","session":{"run_target":a},"project_dir":"/a",
        "primary":primary,"peers":[peer]
    });
    let drawing = merged(request.clone());
    let fleet = drawing.fleet.as_ref().unwrap();
    let owner = runtime(fleet, "Line A");
    let remote = runtime(fleet, "Line B");
    request["discovered"] = json!([
        {"protocol":"ads","id":"here","originRuntimeId":owner.id},
        {"protocol":"ads","id":"there","originRuntimeId":remote.id},
        {"protocol":"modbus_tcp","id":"meter","originRuntimeId":remote.id}
    ]);
    let found = merged(request).discovered;
    assert_eq!(found[0].disabled_reason, None);
    assert_eq!(
        found[1].disabled_reason,
        Some("Open this runtime’s project to import ADS tags.")
    );
    assert_eq!(found[2].disabled_reason, None);
    assert_eq!(found[2].draft_runtime_id.as_ref(), Some(&remote.id));
}

#[test]
fn discovered_ads_tags_use_only_the_runtime_that_found_the_device() {
    // Specification 25 §2. Both controllers offer ADS. A is the Run target.
    // The tags found from B must never be imported at A.
    let a = FakeRuntime::start(Script::running());
    let b = FakeRuntime::start(Script::running().answer(
        "ads.import_symbols.apply",
        Reply::Result(json!({"applied":true, "selected_count":1})),
    ));
    let mut primary = answered(&a.endpoint, "Line A", line("host:a", "Line A"));
    primary["schema"] = catalog();
    let mut peer = answered(&b.endpoint, "Line B", line("host:b", "Line B"));
    peer["schema"] = catalog();
    let drawing = merged(json!({
        "run_mode":"online","session":{"run_target":a.endpoint,"attached_endpoint":a.endpoint},
        "project_dir":"/a","offline_schema":catalog(),"primary":primary,"peers":[peer],
        "managed":[{"name":"Sort","state":"running","control_endpoint":b.endpoint,
             "project_dir":"/b","project":line("host:b","Line B")}]
    }));
    let owner = runtime(drawing.fleet.as_ref().unwrap(), "Sort");
    let request = json!({"op":"ads_tags_add","project":"/b","runtime":{"endpoint":b.endpoint},"args":{
        "runtime_id":owner.id,"run_target":a.endpoint,"form_scope":drawing.form_scopes[&owner.id],
        "target":{"host":"192.0.2.3","ams_net_id":"5.1.2.3.1.1","responding_ads_ports":[851]},
        "selections":[{"port":851,"paths":["GVL.Speed"]}]
    }});
    let mut misplaced = request.clone();
    misplaced["runtime"]["endpoint"] = json!(a.endpoint);
    assert!(!submit(misplaced).applied);
    let mut wrong_project = request.clone();
    wrong_project["project"] = json!("/a");
    assert!(!submit(wrong_project).applied);
    let imported = submit(request);
    assert!(imported.applied, "{imported:?}");
    assert_eq!(a.count("ads.import_symbols.apply"), 0);
    assert_eq!(b.count("ads.import_symbols.apply"), 1);
}

#[test]
fn a_discovered_ads_device_can_write_only_the_project_of_its_scan_origin() {
    // §2 and §5.9. Even with the selected project's valid path or live endpoint,
    // a find from B must never create a connection on A.
    use crate::canvas::plans_tests::project_of;
    let io = "[[io.drivers]]\nname = \"modbus-tcp\"\nparams = { address = \"10.0.0.1:502\", unit_id = 1 }\n";
    let a = project_of("ads-scan-a", io);
    let b = project_of("ads-scan-b", io);
    let snapshot = merged(json!({
        "run_mode":"online","session":{"run_target":"Press"},"offline_schema":catalog(),
        "managed":[
            {"name":"Press","state":"stopped","control_endpoint":"tcp://127.0.0.1:9111",
             "project_dir":a.path,"project":trust_runtime::control::offline_fleet_topology_json(&a.path).unwrap()},
            {"name":"Sort","state":"stopped","control_endpoint":"tcp://127.0.0.1:9112",
             "project_dir":b.path,"project":trust_runtime::control::offline_fleet_topology_json(&b.path).unwrap()}
        ]
    }));
    let owner = runtime(snapshot.fleet.as_ref().unwrap(), "Sort");
    let add = json!({"op":"ads_tags_add","project":b.path,"args":{
        "runtime_id":owner.id,"run_target":"Press","form_scope":snapshot.form_scopes[&owner.id],
        "target":{"name":"Mixer","host":"192.0.2.3","ams_net_id":"5.1.2.3.1.1",
            "responding_ads_ports":[851,852],
            "ads_port_browse_results":[{"port":851,"routePlan":{"local":{
                "host_name":"line-b","chosen_ip":"192.0.2.4","ams_net_id":"192.0.2.4.1.1",
                "nic":"eth0","candidates":[],"classification":"lan"}},
                "snapshot":{"schema_version":1,"route_name":"Mixer_port_851","symbols":[
                    {"name":"MAIN.Speed","data_type":{"source_name":"REAL","iec_type":"REAL"},
                     "index_group":16416,"index_offset":4,"byte_size":4,"flags":["read"]},
                    {"name":"MAIN.Level","data_type":{"source_name":"REAL","iec_type":"REAL"},
                     "index_group":16416,"index_offset":8,"byte_size":4,"flags":["read"]}
                ]}}]},
        "selections":[{"port":851,"paths":["MAIN.Speed"]}]
    }});
    let mut eager = add.clone();
    eager["op"] = json!("ads_add_device");
    assert!(!submit(eager).applied);
    let mut empty = add.clone();
    empty["args"]["selections"] = json!([]);
    assert!(!submit(empty).applied);
    assert!(!b.join("ads.toml").exists());
    let mut wrong = add.clone();
    wrong["project"] = json!(a.path);
    assert!(!submit(wrong).applied);
    for (field, invalid) in [
        ("runtime_id", json!("")),
        ("run_target", json!("Sort")),
        ("form_scope", Value::Null),
    ] {
        let mut stale = add.clone();
        stale["args"][field] = invalid;
        assert!(!submit(stale).applied);
    }
    let mut mismatch = add.clone();
    mismatch["runtime"] = json!({"endpoint":"tcp://127.0.0.1:9111"});
    assert!(!submit(mismatch).applied);
    assert!(!b.join("ads.toml").exists());
    let reply = submit(add.clone());
    assert!(reply.applied, "{reply:?}");
    let configured = || std::fs::read_to_string(b.join("ads.toml")).unwrap();
    let first = configured();
    assert!(first.contains("Mixer_port_851") && first.contains("MAIN.Speed"));
    assert!(!first.contains("MAIN.Level") && !first.contains("Mixer_port_852"));
    let mut next = add;
    // The checkbox sends the complete selected set on this port (§5.4).
    // The import replaces that port's exact selection (specification 11).
    next["args"]["selections"][0]["paths"] = json!(["MAIN.Speed", "MAIN.Level"]);
    let reply = submit(next);
    assert!(reply.applied, "{reply:?}");
    let both = configured();
    assert!(both.contains("MAIN.Speed") && both.contains("MAIN.Level"));
    assert!(!a.join("ads.toml").exists());
}

#[test]
fn independent_additions_target_the_nonselected_live_owner() {
    // A and B have identical resource and instance IDs. B's add and edit must use B's
    // own catalog and endpoint, without selecting B, borrowing A's project or touching A.
    let a = FakeRuntime::start(Script::running());
    let b = FakeRuntime::start(
        Script::running()
            .answer("comm.test", Reply::Result(json!({"ok":true})))
            .answer("comm.apply", Reply::Result(json!({"applied":true}))),
    );
    let folder = project("peer-no-save", "# unchanged\n");
    let mut peer = answered(&b.endpoint, "Line B", line("host:b", "Line B"));
    peer["schema"] = json!({"protocols":[{"id":"modbus_tcp",
        "actions":["add","upsert","edit","test"],"supports_multi_instance":true,
        "instances":[{"params":{"secret":"private"}}]}]});
    let mut primary = answered(&a.endpoint, "Line A", line("host:a", "Line A"));
    primary["schema"] = json!({"protocols":[{"id":"gpio","actions":["add","upsert"]}]});
    let mut request = json!({
        "run_mode":"online","session":{"run_target":a.endpoint,"attached_endpoint":a.endpoint},
        "project_dir":folder.path,"plant_available":true,"offline_schema":catalog(),
        "primary":primary,"peers":[peer]
    });
    let drawing = merged(request.clone());
    let fleet = drawing.fleet.as_ref().unwrap();
    let first = runtime(fleet, "Line A");
    let second = runtime(fleet, "Line B");
    assert!(first.run_target && first.attached && !second.run_target && !second.attached);
    assert_eq!(drawing.default_runtime_id.as_ref(), Some(&first.id));
    assert_eq!(
        drawing.form_scope.as_ref(),
        drawing.form_scopes.get(&first.id)
    );
    let own = &drawing.add_options[&first.id];
    assert!(own.access.reachable && own.access.can_save && own.plant);
    assert_eq!(own.groups[0].entries[0].protocol, "gpio");
    let other = &drawing.add_options[&second.id];
    assert!(other.access.reachable && !other.access.can_save && !other.plant);
    assert_eq!(other.groups[0].entries[0].protocol, "modbus_tcp");
    assert!(!json!(other).to_string().contains("private"));
    let scope = &drawing.form_scopes[&second.id];
    let send = |op: &str| {
        json!({"op":op,"runtime":{"endpoint":b.endpoint},"args":{
            "form_scope":scope,"run_target":a.endpoint,"runtime_id":second.id,
            "protocol":"modbus_tcp","schema":other.schema,"params":{"address":"192.0.2.3:502","unit_id":9}
        }})
    };
    let tested = submit(send("comm_test"));
    assert_eq!(result(&tested)["lifecycle_effect"], "test_ok");
    assert!(submit(send("comm_apply")).applied);
    let mut edit = send("comm_apply");
    edit["args"]["connection"] = json!(second.endpoints[0].id);
    edit["args"]["project"] = json!(second.endpoints[0].project);
    assert!(submit(edit.clone()).applied);
    edit["args"]["connection"] = json!(first.endpoints[0].id);
    refuses(edit);
    let mut wrong_endpoint = send("comm_apply");
    wrong_endpoint["runtime"]["endpoint"] = json!(a.endpoint);
    refuses(wrong_endpoint);
    let mut save = send("comm_save");
    save["project"] = json!(folder.path);
    refuses(save);
    assert_eq!(
        std::fs::read_to_string(folder.join("io.toml")).unwrap(),
        "# unchanged\n"
    );
    request["peers"][0]["schema"]["protocols"][0]["actions"] = json!(["upsert"]);
    let refreshed = merged(request);
    let mut withdrawn = send("comm_test");
    withdrawn["args"]["form_scope"] = json!(refreshed.form_scopes[&second.id]);
    refuses(withdrawn);
    assert_eq!(b.count("comm.test"), 1);
    assert_eq!(b.count("comm.apply"), 2);
    assert_eq!(a.count("comm.test"), 0);
    assert_eq!(a.count("comm.apply"), 0);
}

#[test]
fn stopped_managed_port_reuse_never_grants_live_form_access() {
    // §5.9. A fleet probe can reach another process at a stopped program's
    // reserved port. Neither the live routes nor that process's meter belong to Sort.
    use crate::canvas::plans_tests::project_of;
    let folder = project_of("reserved-port", "[[io.drivers]]\nname = 'loopback'\n");
    let loopback = endpoint(
        "endpoint:RESOURCE:loopback",
        "loopback",
        "Local I/O",
        "configured_policy",
        "Saved.",
    );
    let other = FakeRuntime::start(Script::running());
    let mut reply = answered(&other.endpoint, "Other", line("host:other", "Other"));
    reply["schema"] = json!({"protocols":[{"id":"modbus_tcp","actions":["add","upsert","test"]}]});
    let mut request = json!({
        "run_mode":"online","session":{"run_target":"Sort"},"offline_schema":catalog(),
        "peers":[reply],"managed":[{"name":"Sort","control_endpoint":other.endpoint,
            "state":"running","project_dir":folder.path,
            "project":report("host:pc", "127.0.0.1", "Sort", "stopped", &[loopback])}]
    });
    let live = merged(request.clone());
    let id = &runtime(live.fleet.as_ref().unwrap(), "Sort").id;
    assert_eq!(
        live.form_scopes[id].endpoint(),
        Some(other.endpoint.as_str())
    );
    assert!(live.add_options[id].access.reachable);

    for state in ["stopped", "starting", "stopping", "unavailable"] {
        request["managed"][0]["state"] = json!(state);
        for primary in [false, true] {
            let mut probe = request.clone();
            if primary {
                probe["primary"] = probe["peers"][0].take();
                probe["peers"] = json!([]);
                probe["schema"] = reply["schema"].clone();
            }
            let drawing = merged(probe);
            let owner = runtime(drawing.fleet.as_ref().unwrap(), "Sort");
            let options = &drawing.add_options[&owner.id];
            assert!(!options.access.reachable, "{state} primary={primary}");
            assert!(options.access.can_save);
            assert_eq!(owner.endpoints.len(), 1);
            assert_eq!(owner.endpoints[0].protocol, "loopback");
            let scope = &drawing.form_scopes[&owner.id];
            assert_eq!(scope.endpoint(), None);
            for op in ["comm_test", "comm_apply"] {
                refuses(
                    json!({"op":op,"runtime":{"endpoint":other.endpoint},"args":{
                        "form_scope":scope,"run_target":"Sort","runtime_id":owner.id,
                        "protocol":"modbus_tcp","schema":options.schema,
                        "params":{"address":"192.0.2.3:502","unit_id":9}
                    }}),
                );
            }
        }
    }
    request["managed"][0]["state"] = json!("stopped");
    let offline = merged(request);
    let id = &runtime(offline.fleet.as_ref().unwrap(), "Sort").id;
    let saved = submit(json!({"op":"comm_save","project":folder.path,"args":{
        "form_scope":offline.form_scopes[id],"run_target":"Sort","runtime_id":id,
        "protocol":"modbus_tcp","schema":offline.add_options[id].schema,
        "values":form_values("modbus_tcp",&[("address","10.0.0.9:502"),("unit_id","9")])
    }}));
    assert!(saved.applied, "{saved:?}");
    let meters = crate::canvas::plans_tests::configured_params(&folder, "modbus_tcp");
    assert_eq!(meters[0]["address"], "10.0.0.9:502");
    assert_eq!(other.count("comm.test"), 0);
    assert_eq!(other.count("comm.apply"), 0);
}

#[test]
fn independent_additions_save_and_reload_only_the_stopped_managed_project() {
    // Two locally managed programs declare the same resource. Their first drivers still
    // have different identities. Saving on B must leave A's file and run target alone.
    use crate::canvas::plans_tests::{configured_params, project_of};
    let io = "[[io.drivers]]\nname = \"modbus-tcp\"\nparams = { address = \"10.0.0.1:502\", unit_id = 1 }\n";
    let a = project_of("independent-stopped-a", io);
    let b = project_of("independent-stopped-b", io);
    let draw = || {
        merged(json!({
            "run_mode":"online","session":{"run_target":"Press"},"offline_schema":catalog(),
            "managed":[
                {"name":"Press","state":"stopped","control_endpoint":"tcp://127.0.0.1:9111",
                 "project_dir":a.path,"project":trust_runtime::control::offline_fleet_topology_json(&a.path).unwrap()},
                {"name":"Sort","state":"stopped","control_endpoint":"tcp://127.0.0.1:9112",
                 "project_dir":b.path,"project":trust_runtime::control::offline_fleet_topology_json(&b.path).unwrap()}
            ]
        }))
    };
    let drawing = draw();
    let fleet = drawing.fleet.as_ref().unwrap();
    let first = runtime(fleet, "Press");
    let second = runtime(fleet, "Sort");
    assert!(first.run_target && !second.run_target);
    assert_ne!(first.endpoints[0].id, second.endpoints[0].id);
    let options = &drawing.add_options[&second.id];
    assert!(options.access.can_save && !options.access.reachable && !options.plant);
    assert!(drawing.add_options[&first.id].access.can_save);
    let save = json!({"op":"comm_save","project":b.path,"args":{
        "form_scope":drawing.form_scopes[&second.id],"run_target":"Press","runtime_id":second.id,
        "protocol":"modbus_tcp","schema":options.schema,
        "values":form_values("modbus_tcp",&[("address","10.0.0.9:502"),("unit_id","9")])
    }});
    let mut wrong = save.clone();
    wrong["project"] = json!(a.path);
    refuses(wrong);
    let saved = submit(save);
    assert!(saved.applied, "{saved:?}");
    let refreshed = draw().fleet.unwrap();
    let second = runtime(&refreshed, "Sort");
    let added = second
        .endpoints
        .iter()
        .find(|item| result(&saved)["node_id"] == item.id)
        .unwrap();
    assert!(added.project);
    assert_eq!(
        added.form_params.as_ref().unwrap()["address"],
        "10.0.0.9:502"
    );
    assert_eq!(configured_params(&b, "modbus_tcp").len(), 2);
    let links = refreshed
        .links
        .iter()
        .filter(|link| link.from == added.id)
        .collect::<Vec<_>>();
    assert_eq!(links.len(), 1, "a saved meter must keep its device wire");
    assert!(
        !links[0].proven,
        "a stopped controller cannot prove traffic"
    );
    assert_eq!(std::fs::read_to_string(a.join("io.toml")).unwrap(), io);
    assert!(runtime(&refreshed, "Press").run_target && !second.run_target);
}

// Specification 25 §§5.9 and 5.14. A menu entry must make a real connection on
// its named program. Checking only the menu would miss broken defaults, a write
// to the selected program or a connection that disappears at the next refresh.
#[test]
fn independent_additions_persist_every_protocol_in_the_nonselected_project() {
    use crate::canvas::plans_tests::project_of;
    use trust_runtime::control::offline_fleet_topology_json;

    let offered = [
        "modbus_tcp",
        "mqtt",
        "ethercat",
        "gpio",
        "simulated",
        "loopback",
        "opcua",
        "opcua_client",
        "ads",
        "ads_server",
        "openot",
        "mesh",
        "realtime_t0",
        "runtime_cloud",
    ];
    let mut failures = Vec::new();
    for protocol in offered {
        let existing = if protocol == "loopback" {
            "simulated"
        } else {
            "loopback"
        };
        let project = project_of(
            &format!("add-{protocol}"),
            &format!("[[io.drivers]]\nname = '{existing}'\n"),
        );
        let draw = || {
            merged(json!({
                "run_mode":"simulate", "session":{"run_target":"simulator"},
                "offline_schema":catalog(), "managed":[{
                    "name":"Sort","state":"stopped","control_endpoint":"tcp://127.0.0.1:9112",
                    "project_dir":project.path,"project":offline_fleet_topology_json(&project.path).unwrap()
                }]
            }))
        };
        let view = draw();
        let owner = runtime(view.fleet.as_ref().unwrap(), "Sort");
        let menu = &view.add_options[&owner.id];
        assert!(!owner.run_target && menu.access.can_save && !menu.access.reachable);
        assert!(
            menu.groups
                .iter()
                .flat_map(|group| &group.entries)
                .any(|e| e.protocol == protocol),
            "{protocol}"
        );
        let mut values = form_values(protocol, &[]);
        // The default dev cloud profile with no links means unconfigured.
        // Set a site profile and use a local-only, pinned ADS server identity.
        match protocol {
            "runtime_cloud" => values.insert("profile".into(), json!("plant")),
            "ads_server" => {
                values.insert("ams_net_id".into(), json!("127.0.0.1.1.1"));
                values.insert(
                    "clients".into(),
                    json!(r#"[{"ams_net_id":"127.0.0.1.1.100","source_ip":"127.0.0.1"}]"#),
                )
            }
            "ads" => values.insert(
                "connections".into(),
                json!(json!([{
                "name":"line","target_net_id":"5.23.91.13.1.1","host":"192.0.2.11","ams_port":852,
                "points":[{"symbol":"MAIN.Speed","var":"Speed","type":"REAL","access":"read"}]
            }]).to_string()),
            ),
            "opcua_client" => values.insert(
                "connections".into(),
                json!(json!([{
                "name":"meter","endpoint_url":"opc.tcp://127.0.0.1:4840",
                "security_policy":"none","security_mode":"none","auth":"anonymous",
                "points":[{"node_id":"ns=2;s=Speed","var":"Speed","type":"REAL","access":"read"}]
            }]).to_string()),
            ),
            _ => None,
        };
        let reply = submit(json!({"op":"comm_save","project":project.path,"args":{
            "form_scope":view.form_scopes[&owner.id],"run_target":"simulator",
            "runtime_id":owner.id,"target":owner.id,"protocol":protocol,
            "schema":menu.schema,"values":values,
        }}));
        if !reply.applied {
            failures.push(format!("{protocol}: {:?}", reply.result));
            continue;
        }
        let reloaded = draw();
        let program = runtime(reloaded.fleet.as_ref().unwrap(), "Sort");
        assert_eq!(owner.id, program.id);
        if !program.endpoints.iter().any(|e| e.protocol == protocol) {
            failures.push(format!(
                "{protocol}: missing after reopen {:?}",
                program
                    .endpoints
                    .iter()
                    .map(|e| &e.protocol)
                    .collect::<Vec<_>>()
            ));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}
