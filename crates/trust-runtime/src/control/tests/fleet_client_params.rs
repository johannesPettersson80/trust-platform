/// An ADS client file with one connection, which reads a speed by its symbol.
const ADS_CLIENT_FILE: &str = "[[connections]]\nname = \"line-b\"\n\
    target_net_id = \"5.23.91.13.1.1\"\nhost = \"192.0.2.11\"\nams_port = 852\n\
    auto_add_route = true\n\n\
    [[connections.points]]\nsymbol = \"MAIN.Speed\"\nvar = \"line_b_speed\"\ntype = \"REAL\"\n\
    access = \"read_write\"\n";

/// An OPC UA client file with one connection, which reads a flag.
const OPCUA_CLIENT_FILE: &str = "[[connections]]\nname = \"line-a\"\n\
    endpoint_url = \"opc.tcp://192.0.2.10:4840/a\"\nsecurity_policy = \"none\"\n\
    security_mode = \"none\"\nauth = \"anonymous\"\npoll_interval_ms = 250\ntimeout_ms = 2000\n\n\
    [[connections.points]]\nvar = \"line_a_ready\"\nnode_id = \"ns=2;s=Ready\"\ntype = \"bool\"\n\
    access = \"read\"\n";

/// The runtime's own endpoint of `protocol` in the topology answer `topology`.
fn owned_endpoint(topology: &serde_json::Value, protocol: &str) -> serde_json::Value {
    fn find<'a>(value: &'a serde_json::Value, protocol: &str) -> Option<&'a serde_json::Value> {
        match value {
            serde_json::Value::Object(map) => {
                if map.get("protocol") == Some(&json!(protocol))
                    && map.get("owned") == Some(&json!(true))
                {
                    return Some(value);
                }
                map.values().find_map(|item| find(item, protocol))
            }
            serde_json::Value::Array(items) => items.iter().find_map(|item| find(item, protocol)),
            _ => None,
        }
    }
    find(topology, protocol)
        .cloned()
        .unwrap_or_else(|| panic!("no {protocol} endpoint of the runtime in {topology}"))
}

/// The section settings that an endpoint's parameters give: `enabled`, `config_path` and the
/// interval named `interval`.
fn section_of(endpoint: &serde_json::Value, interval: &str) -> serde_json::Value {
    let params = &endpoint["params"];
    json!([params["enabled"], params["config_path"], params[interval]])
}

/// Specification 11, fleet endpoint parameters: the running runtime's ADS and OPC UA client
/// endpoints give their sections of `runtime.toml` beside their connections, as the runtime started
/// with them: enabled, the file that holds the connections and the interval. Wrong behaviour
/// caught: the connections alone, so that each client's form shows its section's defaults
/// (`ads.toml` and 20 ms, `opcua_client.toml` and 250 ms) and a Save writes them (checklist G586).
#[test]
fn the_running_runtimes_clients_give_their_runtime_sections() {
    let mut state = control_test_state("PROGRAM Main\nEND_PROGRAM\n");
    set_project_root(&mut state, &temp_dir("fleet-client-params"));
    {
        let mut settings = state.settings.lock().expect("settings lock");
        settings.ads_client = crate::config::AdsRuntimeConfig {
            enabled: true,
            config_path: PathBuf::from("configs/plc.toml"),
            worker_tick_interval: crate::value::Duration::from_millis(50),
        };
        settings.opcua_client = crate::config::OpcUaClientRuntimeConfig {
            enabled: true,
            config_path: PathBuf::from("configs/client.toml"),
            poll_interval: crate::value::Duration::from_millis(500),
        };
    }
    *state.ads_client_config.lock().expect("ADS client lock") =
        Some(crate::ads::parse_ads_toml(ADS_CLIENT_FILE).expect("the ADS client file"));
    *state.opcua_client_config.lock().expect("OPC UA client lock") = Some(
        crate::opcua::parse_opcua_client_toml(OPCUA_CLIENT_FILE).expect("the OPC UA client file"),
    );

    let response = handle_request_value(json!({"id": 1, "type": "fleet.topology"}), &state, None);
    assert!(response.ok, "fleet.topology failed: {:?}", response.error);
    let topology = response.result.expect("topology result");

    let ads = owned_endpoint(&topology, "ads");
    assert_eq!(
        section_of(&ads, "worker_tick_interval_ms"),
        json!([true, "configs/plc.toml", 50])
    );
    assert_eq!(ads["params"]["connections"][0]["name"], json!("line-b"));
    let client = owned_endpoint(&topology, "opcua_client");
    assert_eq!(
        section_of(&client, "poll_interval_ms"),
        json!([true, "configs/client.toml", 500])
    );
    assert_eq!(client["params"]["connections"][0]["name"], json!("line-a"));
}

/// Specification 11, fleet endpoint parameters: the project's topology, which Devices &
/// Connections fills each client's form from while no runtime runs, gives the sections that its
/// `runtime.toml` stores beside the connections that the files they name hold. Wrong behaviour
/// caught: the connections alone, as in the running runtime's topology (checklist G586).
#[test]
fn the_projects_clients_give_their_runtime_sections() {
    let root = temp_dir("fleet-client-params-offline");
    let mut doc: toml_edit::DocumentMut =
        crate::bundle_template::render_runtime_toml(&SmolStr::new("client-runtime"), 10)
            .parse()
            .expect("the template is TOML");
    let runtime = doc["runtime"]
        .as_table_mut()
        .expect("the template's runtime table");
    let mut ads = toml_edit::Table::new();
    ads["enabled"] = toml_edit::value(true);
    ads["config_path"] = toml_edit::value("configs/plc.toml");
    ads["worker_tick_interval_ms"] = toml_edit::value(50);
    runtime.insert("ads", toml_edit::Item::Table(ads));
    let mut client = toml_edit::Table::new();
    client["enabled"] = toml_edit::value(true);
    client["config_path"] = toml_edit::value("configs/client.toml");
    client["poll_interval_ms"] = toml_edit::value(500);
    runtime.insert("opcua_client", toml_edit::Item::Table(client));
    fs::write(root.join("runtime.toml"), doc.to_string()).expect("write runtime.toml");
    fs::create_dir_all(root.join("configs")).expect("create configs");
    fs::write(root.join("configs/plc.toml"), ADS_CLIENT_FILE).expect("write the ADS file");
    fs::write(root.join("configs/client.toml"), OPCUA_CLIENT_FILE).expect("write the OPC UA file");

    let topology =
        crate::control::offline_fleet_topology_json(&root).expect("the project's topology");
    let ads = owned_endpoint(&topology, "ads");
    let client = owned_endpoint(&topology, "opcua_client");
    let _ = fs::remove_dir_all(&root);

    assert_eq!(
        section_of(&ads, "worker_tick_interval_ms"),
        json!([true, "configs/plc.toml", 50])
    );
    assert_eq!(ads["params"]["connections"][0]["name"], json!("line-b"));
    assert_eq!(
        section_of(&client, "poll_interval_ms"),
        json!([true, "configs/client.toml", 500])
    );
    assert_eq!(client["params"]["connections"][0]["name"], json!("line-a"));
}
