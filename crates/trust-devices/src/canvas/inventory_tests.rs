//! Automatic inventory is a read-only observation (§§5.2, 5.6).

use serde_json::{json, Value};

use super::tests::{answered, fleet_of, merged, report, runtime, runtimes};

fn announcement(id: &str, name: &str, endpoint: &str) -> Value {
    json!({
        "protocol":"trust_runtime","source":"mdns","confidence":"confirmed",
        "identity":{"id":id,"name":name,"control":endpoint},
        "params":{"name":name,"control_endpoint":endpoint}
    })
}

fn device(finds: &Value) -> String {
    json!({"event":"device","id":"record","finds":finds}).to_string()
}

#[test]
fn automatic_inventory_shows_all_programs_without_connecting_or_saving() {
    // Two programs and a third with no control address share one USB network computer.
    // A stopped managed program with the same name stays local.
    let mut request = json!({
        "computers":[{"name":"Cabinet","ssh":"192.0.2.3"}],
        "managed":[{"name":"Feed","control_endpoint":"tcp://127.0.0.1:9901","state":"stopped"}],
        "session":{"run_target":"Feed"},
        "runtime_inventory":[device(&json!([
            announcement("a","Feed","tcp://192.0.2.3:9901"),
            announcement("b","Sort","tls://192.0.2.3:9902"),
            announcement("c","Read only",""),
            {"protocol":"computer","params":{"ssh":"192.0.2.3:22"}}
        ]))]
    });
    let result = merged(request.clone());
    assert!(result.local.is_none());
    let fleet = result.fleet.unwrap();
    assert_eq!(fleet.hosts.len(), 2);
    let remote = &fleet.hosts[1];
    assert_eq!(remote.hostname, "Cabinet");
    assert_eq!(remote.reachability_word, "Discovered");
    assert_eq!(remote.runtime_count, 3);
    assert!(remote.control_route.is_none() && fleet.links.is_empty());
    for program in &remote.runtimes {
        assert_eq!(program.state_word, "Discovered");
        assert_eq!(program.health, "unknown");
        assert!(program.control_endpoint.is_none() && program.controls.is_empty());
        assert!(!program.managed && !program.attached && !program.run_target);
        assert!(!program.identify.enabled && !program.discovery.ready);
        assert!(!result.add_options.contains_key(&program.id));
    }
    assert_eq!(
        runtime(&fleet, "Sort").control_address.as_deref(),
        Some("192.0.2.3:9902")
    );
    let missing = runtime(&fleet, "Read only");
    assert!(missing.control_address.is_none());
    assert!(missing.detail.contains("No control address"));
    assert!(fleet.hosts[0]
        .runtimes
        .iter()
        .any(|program| program.managed && program.run_target));
    request["runtime_inventory"] = json!([]);
    let refreshed = fleet_of(request);
    assert_eq!(refreshed.hosts.len(), 2);
    assert_eq!(refreshed.hosts[1].runtime_count, 0);
}

#[test]
fn automatic_inventory_keeps_direct_answers_and_distinct_siblings() {
    // Connecting a runtime must not leave the announcement behind as a second run target.
    // Its unconnected sibling still belongs to the same machine and cannot affect the wire.
    let address = "tcp://192.0.2.3:9901";
    let second = "tcp://192.0.2.3:9902";
    let line = device(&json!([
        announcement("a", "Old", address),
        announcement("b", "Sort", second),
        announcement("b", "Sort", second)
    ]));
    let mut target = answered(
        address,
        "Press",
        report("host:cell", "192.0.2.3", "Press", "connected", &[]),
    );
    target["control_status"] = json!({"ok":{"state":"running"}});
    let fleet = fleet_of(json!({
        "primary":target, "run_mode":"online","runtime_inventory":[line],
        "computers":[{"ssh":"192.0.2.3"}]
    }));
    assert_eq!(fleet.hosts.len(), 2);
    assert_eq!(runtimes(&fleet).len(), 2);
    assert_eq!(runtime(&fleet, "Press").state_word, "Running");
    assert_eq!(runtime(&fleet, "Sort").state_word, "Discovered");
    assert_eq!(
        fleet.hosts[1].control_route.as_ref().unwrap().state,
        "Connected"
    );
}

#[test]
fn automatic_inventory_matches_a_status_only_chip_across_transports() {
    // The chip's stable identity, not its name or port, proves it also announced on mDNS.
    let chip = json!({
        "endpoint":"serial:///dev/ttyACM1","status":"online_reachable",
        "topology":{"error":"unsupported request"},
        "control_status":{"ok":{"runtime_id":"esp32c6-one","state":"running",
            "platform":"esp32c6","plc_name":"Controller"}}
    });
    let fleet = fleet_of(json!({
        "primary":chip,"run_mode":"online","runtime_inventory":[device(&json!([
            announcement("esp32c6-one","bench-c6","tcp://192.0.2.4:9901")
        ]))]
    }));
    assert_eq!(fleet.hosts.len(), 2);
    assert_eq!(runtimes(&fleet).len(), 1);
    assert_eq!(runtime(&fleet, "Controller").state_word, "Running");
    assert_eq!(
        fleet.hosts[1].control_route.as_ref().unwrap().label,
        "USB serial"
    );
}
