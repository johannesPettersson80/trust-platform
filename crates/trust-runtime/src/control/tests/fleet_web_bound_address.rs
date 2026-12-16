/// A control state whose web interface is configured on `listen`, has recorded `bound_address`
/// and whose listener is `bound` or not.
fn fleet_state_with_web(listen: &str, bound_address: Option<&str>, bound: bool) -> ControlState {
    let mut state = control_test_state("PROGRAM Main\nEND_PROGRAM\n");
    set_project_root(&mut state, &temp_dir("fleet-web-bound"));
    {
        let mut settings = state.settings.lock().expect("settings lock");
        settings.web.enabled = true;
        settings.web.listen = SmolStr::new(listen);
        settings.web_bound_address = bound_address.map(SmolStr::new);
    }
    state
        .web_listener_bound
        .store(bound, std::sync::atomic::Ordering::Relaxed);
    state
}

/// The runtime's own web service endpoint in the `fleet.topology` answer.
fn web_service_endpoint(state: &ControlState) -> serde_json::Value {
    listed_web_endpoint(state).unwrap_or_else(|| panic!("no web service endpoint"))
}

/// The runtime's own web service endpoint in the `fleet.topology` answer, if it lists one.
fn listed_web_endpoint(state: &ControlState) -> Option<serde_json::Value> {
    fn find(value: &serde_json::Value) -> Option<&serde_json::Value> {
        match value {
            serde_json::Value::Object(map) => {
                if map.get("protocol") == Some(&json!("web"))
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
    let response = handle_request_value(json!({"id": 1, "type": "fleet.topology"}), state, None);
    assert!(response.ok, "fleet.topology failed: {:?}", response.error);
    let result = response.result.expect("topology result");
    find(&result).cloned()
}

/// Specification 11, fleet topology: once its listener is bound, the web service endpoint reports
/// the address the listener bound, so a configured port 0 shows the port the system chose, and
/// `params.listen` keeps the configured value. Wrong behaviour caught: the endpoint names the
/// configured `127.0.0.1:0`, which no client can open, or the bound address replaces the
/// configured one in `params`.
#[test]
fn fleet_topology_web_endpoint_reports_the_bound_address_and_keeps_the_configured_listen() {
    let state = fleet_state_with_web("127.0.0.1:0", Some("127.0.0.1:43210"), true);

    let web = web_service_endpoint(&state);

    assert_eq!(web["address"], json!("127.0.0.1:43210"));
    assert_eq!(web["params"]["listen"], json!("127.0.0.1:0"));
    assert_eq!(web["health"], json!("connected"));
}

/// Specification 11, fleet topology: before the listener is bound, `address` is the configured
/// `listen`. Wrong behaviour caught: an address that this control state has no bound evidence for
/// shown next to the `configured_policy` health.
#[test]
fn fleet_topology_web_endpoint_names_the_configured_listen_until_the_listener_is_bound() {
    let state = fleet_state_with_web("127.0.0.1:0", Some("127.0.0.1:43210"), false);

    let web = web_service_endpoint(&state);

    assert_eq!(web["address"], json!("127.0.0.1:0"));
    assert_eq!(web["health"], json!("configured_policy"));
}

/// Specification 11, fleet topology: one answer never mixes the configured and the bound address;
/// an answer that reports the web endpoint `connected` names the bound address, even when the
/// listener binds while the answer is being built. The test holds the I/O health lock, which a
/// topology request takes right after it copies the settings, records the bind while the request
/// waits there, and then lets it finish. Wrong behaviour caught: a request that copied the settings
/// before the bind and read the bound flag after it reports `connected` at the configured
/// `127.0.0.1:0`, which no client can open.
#[test]
fn a_topology_answer_built_across_the_bind_reports_connected_only_with_the_bound_address() {
    let state = fleet_state_with_web("127.0.0.1:0", None, false);

    let web = std::thread::scope(|scope| {
        let io_health = state.io_health.lock().expect("I/O health lock");
        let request = scope.spawn(|| web_service_endpoint(&state));
        // Long enough for the request to copy the settings and wait for the I/O health lock.
        std::thread::sleep(Duration::from_millis(200));
        state.record_web_listener_bound("127.0.0.1:43210", "http://127.0.0.1:43210");
        drop(io_health);
        request.join().expect("the topology request")
    });

    let expected = if web["health"] == json!("connected") {
        "127.0.0.1:43210"
    } else {
        "127.0.0.1:0"
    };
    assert_eq!(web["address"], json!(expected), "{web}");
}

/// Specification 11, fleet topology: the web service endpoint is listed while its listener serves.
/// A `config.set` of `web.enabled = false` takes effect at the next start, so the endpoint of a
/// listener bound at 127.0.0.1:43210 stays listed, `connected` at that address, and its `params`
/// report the configured `enabled = false` and `listen = "0.0.0.0:8080"`; a runtime whose web
/// interface is disabled and serves nothing lists no web endpoint. Wrong behaviour caught: the
/// topology dropped the endpoint as soon as the setting changed, hiding a listener that still
/// serves until the restart (checklist G502).
#[test]
fn the_web_endpoint_stays_listed_while_its_listener_serves_after_it_is_disabled() {
    let state = fleet_state_with_web("0.0.0.0:8080", Some("127.0.0.1:43210"), true);
    let disabled = handle_request_value(
        json!({"id": 2, "type": "config.set", "params": {"web.enabled": false}}),
        &state,
        None,
    );
    assert!(disabled.ok, "config.set failed: {:?}", disabled.error);

    let web = web_service_endpoint(&state);

    assert_eq!(
        (
            &web["address"],
            &web["health"],
            &web["params"]["enabled"],
            &web["params"]["listen"],
        ),
        (
            &json!("127.0.0.1:43210"),
            &json!("connected"),
            &json!(false),
            &json!("0.0.0.0:8080"),
        )
    );

    let serving_nothing = fleet_state_with_web("0.0.0.0:8080", None, false);
    serving_nothing
        .settings
        .lock()
        .expect("settings lock")
        .web
        .enabled = false;
    assert_eq!(listed_web_endpoint(&serving_nothing), None);
}
