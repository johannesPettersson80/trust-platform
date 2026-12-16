/// The runtime's own mesh endpoint in the topology answer `topology`.
fn owned_mesh_endpoint(topology: &serde_json::Value) -> serde_json::Value {
    fn find(value: &serde_json::Value) -> Option<&serde_json::Value> {
        match value {
            serde_json::Value::Object(map) => {
                if map.get("protocol") == Some(&json!("mesh"))
                    && map.get("owned") == Some(&json!(true))
                {
                    return Some(value);
                }
                map.values().find_map(find)
            }
            serde_json::Value::Array(items) => items.iter().find_map(find),
            _ => None,
        }
    }
    find(topology)
        .cloned()
        .unwrap_or_else(|| panic!("no mesh endpoint of the runtime in {topology}"))
}

/// Specification 11, "Service clients" (fleet endpoint parameters): the running runtime's mesh
/// endpoint gives `subscribe` and `plugin_versions` as the tables that `runtime.toml` stores, each
/// remote topic mapped to its local variable path and each plugin to its version. Wrong behaviour
/// caught: lists of `{topic, target}` and `{plugin, version}` objects, which the mesh's form, whose
/// fields are objects, refuses on Save with `Enter a JSON object.` (checklist G583).
#[test]
fn the_running_runtimes_mesh_gives_its_subscriptions_and_plugin_versions_as_tables() {
    let mut state = control_test_state("PROGRAM Main\nEND_PROGRAM\n");
    set_project_root(&mut state, &temp_dir("fleet-mesh-params"));
    {
        let mut settings = state.settings.lock().expect("settings lock");
        settings.mesh.enabled = true;
        settings.mesh.subscribe = IndexMap::from([
            (SmolStr::new("plant/level"), SmolStr::new("Level")),
            (SmolStr::new("plant/pump"), SmolStr::new("Pump.Run")),
        ]);
        settings.mesh.plugin_versions =
            IndexMap::from([(SmolStr::new("zenoh-plugin-mqtt"), SmolStr::new("1.7.2"))]);
    }

    let response = handle_request_value(json!({"id": 1, "type": "fleet.topology"}), &state, None);
    assert!(response.ok, "fleet.topology failed: {:?}", response.error);
    let mesh = owned_mesh_endpoint(&response.result.expect("topology result"));

    assert_eq!(
        mesh["params"]["subscribe"],
        json!({ "plant/level": "Level", "plant/pump": "Pump.Run" })
    );
    assert_eq!(
        mesh["params"]["plugin_versions"],
        json!({ "zenoh-plugin-mqtt": "1.7.2" })
    );
}

/// Specification 11, "Service clients" (fleet endpoint parameters): the project's topology, which
/// Devices & Connections fills the mesh's form from while no runtime runs, gives the mesh's
/// `subscribe` and `plugin_versions` as the tables that its `runtime.toml` stores. Wrong behaviour
/// caught: the lists of checklist G583 in the project's topology alone.
#[test]
fn the_projects_mesh_gives_its_subscriptions_and_plugin_versions_as_tables() {
    let root = temp_dir("fleet-mesh-offline");
    let mut doc: toml_edit::DocumentMut =
        crate::bundle_template::render_runtime_toml(&SmolStr::new("mesh-runtime"), 10)
            .parse()
            .expect("the template is TOML");
    let section = doc["runtime"]["mesh"]
        .as_table_mut()
        .expect("the template's mesh");
    section["enabled"] = toml_edit::value(true);
    let mut subscribe = toml_edit::InlineTable::new();
    subscribe.insert("plant/level", "Level".into());
    subscribe.insert("plant/pump", "Pump.Run".into());
    section["subscribe"] = toml_edit::value(subscribe);
    let mut plugins = toml_edit::InlineTable::new();
    plugins.insert("zenoh-plugin-mqtt", "1.7.2".into());
    section["plugin_versions"] = toml_edit::value(plugins);
    fs::write(root.join("runtime.toml"), doc.to_string()).expect("write runtime.toml");

    let topology =
        crate::control::offline_fleet_topology_json(&root).expect("the project's topology");
    let mesh = owned_mesh_endpoint(&topology);
    let _ = fs::remove_dir_all(&root);

    assert_eq!(
        mesh["params"]["subscribe"],
        json!({ "plant/level": "Level", "plant/pump": "Pump.Run" })
    );
    assert_eq!(
        mesh["params"]["plugin_versions"],
        json!({ "zenoh-plugin-mqtt": "1.7.2" })
    );
}

/// Specification 11, `config.get`: tables of `runtime.toml` keep their form, so `mesh.subscribe` is
/// the table of `[runtime.mesh.subscribe]`, each remote topic with the local variable that it
/// writes, which `config.set` takes whole. The runtime subscribes `plant/level` to `Level` and
/// `plant/pump` to `Pump.Run`. Wrong behaviour caught: a list of `{topic, alias}` objects, the form
/// that the terminal console read (checklist G712) and that `config.set` refuses as no object of
/// strings.
#[test]
fn config_get_gives_the_mesh_subscriptions_as_the_table_that_runtime_toml_stores() {
    let state = control_test_state("PROGRAM Main\nEND_PROGRAM\n");
    {
        let mut settings = state.settings.lock().expect("settings lock");
        settings.mesh.subscribe = IndexMap::from([
            (SmolStr::new("plant/level"), SmolStr::new("Level")),
            (SmolStr::new("plant/pump"), SmolStr::new("Pump.Run")),
        ]);
    }

    let response = handle_request_value(json!({"id": 1, "type": "config.get"}), &state, None);
    assert!(response.ok, "config.get failed: {:?}", response.error);

    assert_eq!(
        response.result.expect("config.get result")["mesh.subscribe"],
        json!({ "plant/level": "Level", "plant/pump": "Pump.Run" })
    );
}
