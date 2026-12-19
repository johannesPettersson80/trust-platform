//! Host search, persistence and owner projection (specification 25 §§5.2, 5.5 and 5.6).

use serde_json::{json, Value};

use super::tests::{act_json, answered, endpoint, fleet_of, report, result};
use super::CanvasReply;
use crate::view::types::Tone;

fn add(computers: &Value, ssh: &str, name: &str) -> CanvasReply {
    act_json(json!({
        "op": "add_computer",
        "args": { "computers": computers, "ssh": ssh, "name": name },
    }))
}

fn bind(computers: &Value, id: &Value, endpoint: &str) -> CanvasReply {
    act_json(json!({
        "op": "bind_computer",
        "args": { "computers": computers, "id": id, "endpoint": endpoint },
    }))
}

#[test]
fn computer_choices_replace_and_retire_finds() {
    // A card can change or merge before a user chooses. No duplicate, retired address,
    // unrelated device, malformed row or credential from the discovery payload can be offered.
    let board = |name: &str| {
        json!({
            "event": "device", "id": "usb", "finds": [{
                "protocol": "computer", "identity": {
                    "name": name, "address": "192.168.7.2", "ssh": "SSH-2.0-OpenSSH"
                },
                "params": { "ssh": "192.168.7.2:22", "unexpected": "omit" }
            }]
        })
        .to_string()
    };
    let other = |id: &str, protocol: &str, ssh: &str| {
        json!({
            "event": "device", "id": id,
            "finds": [{ "protocol": protocol, "params": { "ssh": ssh } }]
        })
        .to_string()
    };
    let answer = act_json(json!({
        "op": "computer_choices",
        "args": { "lines": [
            "not JSON", board("old"), other("server","computer","host:2222"),
            other("modbus", "modbus_tcp", "modbus:22"), board("BeagleBone"),
            other("gone", "computer","gone:22"), other("wrong", "computer","user@plc"),
            json!({"event": "merged", "id": "gone"}).to_string()
        ]}
    }));
    assert_eq!(
        result(&answer),
        &json!({"items": [
            {"label":"BeagleBone", "description":"192.168.7.2",
             "detail":"SSH-2.0-OpenSSH", "ssh":"192.168.7.2:22"},
            {"label":"host:2222", "ssh":"host:2222"}
        ]})
    );
}

#[test]
fn add_computer_is_independent_and_repeatable() {
    // Adding the board before installing anything must survive a fresh topology request.
    // No target, reachable state, fabricated runtime or link can appear on the board.
    let first = add(&json!([]), "192.168.7.2", "BeagleBone");
    assert!(first.applied && first.refresh);
    let list = &result(&first)["computers"];
    assert_eq!(
        list,
        &json!([{"ssh":"192.168.7.2:22","name":"BeagleBone","endpoints":[]}])
    );
    let second = add(list, " 192.168.7.2:22 ", "Other name");
    assert!(!second.applied);
    assert_eq!(result(&second), result(&first));
    let fleet = fleet_of(json!({"computers": list}));
    assert_eq!(fleet.hosts.len(), 2);
    assert_eq!(fleet.hosts[0].hostname, "This computer");
    assert!(fleet.hosts[0].local_setup);
    let board = &fleet.hosts[1];
    assert_eq!(board.id, result(&first)["id"].as_str().unwrap());
    assert_eq!(board.computer_id.as_deref(), Some(board.id.as_str()));
    assert_eq!(board.computer_address.as_deref(), Some("192.168.7.2"));
    assert_eq!(board.hostname, "BeagleBone");
    assert_eq!(board.health, "unknown");
    assert_eq!(board.reachability_tone, Tone::Neutral);
    assert_eq!(board.reachability_word, "No runtime");
    assert!(!board.local_setup);
    assert!(board.control_route.is_none());
    assert!(board.runtimes.is_empty() && board.containers.is_empty());
    assert_eq!((board.runtime_count, board.endpoint_count), (0, 0));
    assert_eq!(fleet.links.len(), 0);
    assert!(fleet.summary.starts_with("2 hosts · 1 runtime · "));
}

#[test]
fn install_target_preserves_port_and_refuses_stale() {
    // A saved name cannot override the install destination. Reopening must keep a non-default
    // SSH port on IPv6, and a stale click must never fall back to another computer.
    let first = add(&json!([]), "[2001:0db8::1]:2200", "PLC");
    let list = &result(&first)["computers"];
    let select = |computers: &Value| {
        act_json(json!({
            "op":"install_target", "args":{"computers":computers,"id":result(&first)["id"]}
        }))
    };
    assert_eq!(result(&select(list)), &json!({"ssh":"[2001:db8::1]:2200"}));
    assert!(!add(list, "[2001:db8::1]:2200", "PLC").applied);
    let stale = select(&json!([{"ssh":"other:2200","name":"PLC"}]));
    assert!(stale.notice.is_some() && stale.result.is_none());
    for bad in ["", "user@plc", "a:0", "[::1]:70000", "--port", "ssh://plc"] {
        let reply = add(list, bad, "invalid");
        assert!(!reply.applied && !reply.refresh && reply.result.is_none());
    }
}

fn peer(address: &str, host: &str, ip: &str, name: &str) -> Value {
    answered(address, name, report(host, ip, name, "connected", &[]))
}

#[test]
fn hosts_survive_empty_then_installed_and_multiple_reports() {
    // Switching the project to the board used to lose This computer. A live answer must
    // enrich the saved host instead of creating a second frame. Two services stay distinct.
    let saved = add(&json!([]), "board.local", "BeagleBone");
    let id = &result(&saved)["id"];
    let a = "tls://board.local:9901";
    let b = "tls://board.local:9902";
    let bound = bind(&result(&saved)["computers"], id, a);
    let again = bind(&result(&bound)["computers"], id, b);
    let computers = &result(&again)["computers"];
    let first = peer(a, "host:bbb", "192.168.7.2", "plc");
    let fleet = fleet_of(json!({
        "computers": computers, "run_mode":"online", "primary": first,
        "peers": [peer(b, "host:bbb", "192.168.7.2", "aux")],
    }));
    assert_eq!(fleet.summary, "2 hosts · 2 runtimes · 0 endpoints");
    assert_eq!(fleet.hosts[0].hostname, "This computer");
    let board = &fleet.hosts[1];
    assert_eq!(board.id, id.as_str().unwrap());
    assert_eq!(board.reachability_word, "Reachable");
    assert_eq!(board.runtimes[0].control_endpoint.as_deref(), Some(a));
    assert_eq!(board.runtimes[1].control_endpoint.as_deref(), Some(b));
    let offline = fleet_of(json!({
        "computers": computers, "run_mode":"online", "primary": first,
        "peers":[{"endpoint": b, "status": "online_unreachable"}]
    }));
    assert_eq!(offline.hosts.len(), 2);
    assert_eq!(offline.hosts[1].runtime_count, 2);
    assert_eq!(offline.hosts[1].runtimes[1].health, "unknown");
}

#[test]
fn distinct_hosts_with_same_name_do_not_trade_links() {
    // Host names and raw connection IDs can coincide. The board added first must retain its
    // own endpoint and link despite the reverse order of the runtime reports.
    let one = add(&json!([]), "10.0.0.1", "same");
    let two = add(&result(&one)["computers"], "10.0.0.2", "same");
    let link = |ip: &str| {
        let address = format!("tcp://{ip}:9901");
        let remote = format!("external:{ip}");
        let mut view = report(
            &format!("host:{ip}"),
            ip,
            "plc",
            "connected",
            &[endpoint(
                "endpoint:RESOURCE:mqtt:0",
                "mqtt",
                "Broker",
                "connected",
                "Up.",
            )],
        );
        view["external"] = json!([{
            "id":remote, "name":ip, "kind":"broker", "via_protocol":["mqtt"], "direction":"outbound"
        }]);
        view["links"] = json!([{
            "id":"link:broker","from":"endpoint:RESOURCE:mqtt:0","to":remote,
            "protocol":"mqtt","role":"client","direction":"outbound","same_host":false,
            "status":"connected","detail":"Up.","secure":false
        }]);
        answered(&address, "plc", view)
    };
    let fleet = fleet_of(json!({
        "computers": result(&two)["computers"], "peers":[link("10.0.0.2"),link("10.0.0.1")]
    }));
    assert_eq!(fleet.hosts.len(), 3);
    assert_eq!(fleet.links.len(), 2);
    for (host, ip) in fleet.hosts[1..].iter().zip(["10.0.0.1", "10.0.0.2"]) {
        assert_eq!(host.computer_address.as_deref(), Some(ip));
        let endpoint = &host.runtimes[0].endpoints[0];
        assert!(fleet
            .links
            .iter()
            .any(|link| { link.from == endpoint.id && link.to == format!("external:{ip}") }));
    }
}

#[test]
fn only_explicit_bindings_place_forwarded_ports_on_the_builder() {
    // Two SSH forwards reach a single builder, alongside two Pi runtimes and an ESP32.
    // Loopback alone cannot place a target. A second host cannot steal a port, and a
    // local managed or simulator endpoint cannot be bound as a remote service.
    let builder = add(&json!([]), "builder.local", "Builder");
    let board = add(&result(&builder)["computers"], "192.168.7.2", "BeagleBone");
    let id = &result(&builder)["id"];
    let a = "tcp://127.0.0.1:12001";
    let b = "tcp://127.0.0.1:12002";
    let first = bind(&result(&board)["computers"], id, a);
    let second = bind(&result(&first)["computers"], id, b);
    let saved = &result(&second)["computers"];
    assert!(bind(saved, &result(&board)["id"], a).result.is_none());
    let local = json!([
        {"name":"PI1","state":"running","control_endpoint":"tcp://127.0.0.1:8101"},
        {"name":"PI2","state":"stopped","control_endpoint":"tcp://127.0.0.1:8102"}
    ]);
    for ep in ["tcp://127.0.0.1:8101", "tcp://127.0.0.1:8103"] {
        let conflict = act_json(json!({
            "op":"bind_computer", "args":{
                "computers":saved,"id":id,"endpoint":ep,"managed":local,
                "simulator_endpoint":"tcp://127.0.0.1:8103"
            }
        }));
        assert!(conflict.result.is_none());
    }
    let mut chip = peer("serial:///dev/ttyACM1", "host:esp", "192.168.7.2", "chip");
    chip["control_status"] = json!({"ok":{"platform":"esp32c6","state":"running"}});
    let fleet = fleet_of(json!({
        "computers":saved, "managed":local,
        "peers":[peer(a, "host:builder", "10.1.1.1", "r1"),
                 peer(b, "host:builder", "10.1.1.1", "r2"),chip]
    }));
    assert_eq!(fleet.hosts.len(), 4);
    assert_eq!(fleet.hosts[0].runtime_count, 3); // Simulator and the two Pi runtimes.
    assert_eq!(fleet.hosts[1].hostname, "Builder");
    assert_eq!(fleet.hosts[1].runtime_count, 2);
    let forwards = &fleet.hosts[1].runtimes;
    assert_eq!(
        forwards[0].control_address.as_deref(),
        Some("127.0.0.1:12001")
    );
    assert_eq!(
        forwards[1].control_address.as_deref(),
        Some("127.0.0.1:12002")
    );
    assert_eq!(fleet.hosts[2].runtime_count, 0);
    assert_eq!(fleet.hosts[3].kind_label, "Chip");
    assert!(fleet.hosts[3].computer_id.is_none());
}

#[test]
fn usb_product_words_are_readable_without_rewriting_host_names() {
    // Specification 25 §5.2. The USB descriptor obscured the board model with underscores.
    let row = |via: &str, host: &str| {
        json!({
            "event":"device","id":host,
            "finds":[{"protocol":"computer","identity":{"via":via,"name":"Line_Board"},
                "params":{"ssh":host}}]
        })
        .to_string()
    };
    let reply = act_json(json!({"op":"computer_choices","args":{"lines":[
        row("usb_network","192.168.7.2"), row("mdns","line.local")
    ]}}));
    assert_eq!(
        result(&reply)["items"],
        json!([
            {"label":"Line Board","ssh":"192.168.7.2:22"},
            {"label":"Line_Board","ssh":"line.local:22"}
        ])
    );
}

#[test]
fn control_paths_follow_control_answers() {
    // Program state and driver health cannot prove the editor's routes (§5.2). One failed
    // forward must not disappear behind a sibling's success or duplicate a program link.
    let a = "tcp://127.0.0.1:12101";
    let b = "tcp://127.0.0.1:12102";
    let draw = |one: bool, two: bool| {
        let target = |endpoint: &str, name: &str, online: bool| {
            if online {
                peer(endpoint, "host:builder", "10.0.0.8", name)
            } else {
                json!({"status":"online_unreachable", "endpoint":endpoint,"label":name})
            }
        };
        fleet_of(json!({
            "computers":[{"name":"Builder","ssh":"builder:22","endpoints":[a,b]}],
            "peers":[target(a,"first",one),target(b,"second",two)]
        }))
    };
    for (one, two, state, tone) in [
        (false, false, "Offline", Tone::Warning),
        (true, false, "1 of 2 online", Tone::Warning),
        (false, true, "1 of 2 online", Tone::Warning),
        (true, true, "Connected", Tone::Ok),
    ] {
        let fleet = draw(one, two);
        assert_eq!(fleet.hosts.len(), 2);
        let here = &fleet.hosts[0];
        let there = &fleet.hosts[1];
        assert!(here.local_setup && here.control_route.is_none());
        assert!(!there.local_setup && there.runtime_count == 2);
        let route = there
            .control_route
            .as_ref()
            .expect("the builder's control route");
        assert_eq!(route.from, here.id);
        assert_eq!(route.label, "Forwarded TCP");
        assert_eq!(route.state, state);
        assert_eq!(route.tone, tone);
        assert_eq!(route.established, one && two);
        assert!(there
            .summary
            .iter()
            .any(|row| row.label == "Control" && row.value.contains(state)));
        assert_eq!(fleet.links.len(), 0);
    }
}

#[test]
fn no_local_setup_on_chips() {
    // The local frame must remain when a board is the only selected target. A USB cable is
    // not inferred from IP, a generic serial port, or the absence of a topology report.
    for (endpoint, label) in [
        ("serial:///dev/ttyACM1", "USB serial"),
        ("serial:///dev/ttyUSB0", "USB serial"),
        ("serial:///dev/ttyAMA0", "Serial"),
        ("tls://panel:9901", "TLS"),
        ("tcp://192.168.7.2:9901", "TCP"),
    ] {
        let fleet = fleet_of(json!({
            "run_mode":"online","primary":{
                "endpoint":endpoint,"status":"online_reachable","label":"Board",
                "topology":{"error":"unsupported request"},
                "control_status":{"ok":{"state":"running","platform":"esp32c6","resource":"demo"}}
            }
        }));
        assert_eq!(fleet.hosts.len(), 2);
        assert_eq!(fleet.hosts[0].hostname, "This computer");
        assert_eq!(fleet.hosts[0].runtime_count, 0);
        let board = &fleet.hosts[1];
        assert_eq!(board.kind_label, "Chip");
        assert!(!board.local_setup);
        let route = board.control_route.as_ref().expect("control path");
        assert_eq!(route.from, fleet.hosts[0].id);
        assert_eq!(route.label, label);
        assert_eq!(route.state, "Connected");
        assert!(route.established);
        let wire = json!(fleet.hosts);
        assert_eq!(wire[0]["localSetup"], json!(true));
        assert!(wire[1].get("localSetup").is_none());
        assert_eq!(wire[1]["controlRoute"]["from"], wire[0]["id"]);
    }
}

#[test]
fn a_failed_selected_serial_target_retains_the_controller_and_control_route() {
    // A selected target absent from the peer list once disappeared altogether when it failed.
    let target = json!({
        "endpoint":"serial:///dev/ttyACM1","status":"online_unreachable","label":"Board"
    });
    let fleet = fleet_of(json!({"run_mode":"online","primary":target}));
    assert_eq!(fleet.hosts.len(), 2);
    let board = &fleet.hosts[1];
    assert_eq!(board.hostname, "Board");
    assert_eq!(board.kind_label, "Controller");
    assert!(!board.local_setup);
    let route = board.control_route.as_ref().expect("the failed route");
    assert_eq!(route.label, "USB serial");
    assert_eq!(route.state, "Offline");
    assert!(!route.established);
    let fleet = fleet_of(json!({"run_mode":"online","primary":target,"peers":[target]}));
    assert_eq!(fleet.hosts[1].runtime_count, 1);
}

#[test]
fn local_and_unobserved_addresses_are_not_remote_control_paths() {
    // A managed process and a loopback connection share one local frame. Reading a project
    // file or seeing another runtime's discovery result supplies no direct control answer.
    let local = "tcp://127.0.0.1:9901";
    let fleet = fleet_of(json!({
        "primary":peer(local, "host:pi","127.0.0.1","cell"),
        "managed":[{"name":"cell","control_endpoint":local,"state":"running"},
            {"name":"lab","control_endpoint":"tcp://127.0.0.1:9902","state":"stopped"}]
    }));
    assert_eq!(fleet.hosts.len(), 1);
    assert_eq!(fleet.hosts[0].runtime_count, 2);
    assert!(fleet.hosts[0].local_setup && fleet.hosts[0].control_route.is_none());

    let mut document = report("host:pi", "192.0.2.1", "cell", "configured_policy", &[]);
    document["hosts"][0]["runtimes"][0]["control_endpoint"] = json!("tcp://board:9901");
    let offline = fleet_of(json!({"project":document,"run_mode":"online"}));
    assert!(offline.hosts[0].local_setup && offline.hosts[0].control_route.is_none());

    let mut seen = report("host:remote", "192.0.2.8", "controller", "connected", &[]);
    seen["hosts"]
        .as_array_mut()
        .unwrap()
        .push(document["hosts"][0].clone());
    let fleet = fleet_of(json!({"primary": answered("tls://remote:9901","Remote",seen)}));
    assert_eq!(fleet.hosts.len(), 3);
    assert_eq!(fleet.hosts[1].control_route.as_ref().unwrap().label, "TLS");
    assert!(!fleet.hosts[2].local_setup && fleet.hosts[2].control_route.is_none());
}

#[test]
fn serial_choices_offer_current_usb_ports_without_hardware_claims_or_serial_numbers() {
    // Keep distinct ports, discard retired and simulated results, and never leak a device ID.
    let device =
        |id: &str, finds: Value| json!({"id":id,"event":"device","finds":finds}).to_string();
    let port = |path: &str| {
        json!({
            "protocol":"serial","params":{"port":path},
            "identity":{"bus":"usb","port":path,"usb":{
                "manufacturer":"Espressif", "product":"USB JTAG", "serial_number":"never-return-this"
            }}
        })
    };
    let mut other = port("/dev/ttyS1");
    other["identity"]["bus"] = json!("other");
    let mut mock = port("/dev/ttyACM3");
    mock["simulated"] = json!(true);
    let mut missing = port("/dev/ttyUSB1");
    missing["params"] = json!({});
    let unknown =
        json!({"protocol":"serial","params":{"port":"/dev/ttyUSB2"},"identity":{"bus":"usb"}});
    let answer = act_json(json!({"op":"serial_choices","args":{"lines":[
        "broken",device("stale",json!([port("/dev/ttyUSB9")])),device("stale",json!([other])),
        device("retired",json!([port("/dev/ttyUSB8")])),
        json!({"event":"merged","id":"retired"}).to_string(),
        device("private-id",json!([mock,missing,port("/dev/ttyACM1"),unknown])),
        device("duplicate",json!([port("/dev/ttyACM1")]))
    ]}}));
    assert_eq!(
        result(&answer),
        &json!({"items":[
            {"label":"/dev/ttyACM1","description":"Espressif USB JTAG","endpoint":"serial:///dev/ttyACM1"},
            {"label":"/dev/ttyUSB2","description":"USB serial port","endpoint":"serial:///dev/ttyUSB2"}
        ]})
    );
    assert!(!answer.applied && !answer.refresh);
}

#[test]
fn local_creation_does_not_substitute_a_template_or_accept_a_blank_name() {
    // The local form must preserve the chosen template, without silently creating a simulation.
    let request = |name: &str, template: &str| {
        act_json(json!({
            "op":"local_creation","args":{"name":name,"template":template}
        }))
    };
    for template in ["empty", "simulate"] {
        let reply = request("  line  ", template);
        assert_eq!(result(&reply), &json!({"name":"line","template":template}));
    }
    for (name, template) in [("", "empty"), ("  ", "simulate"), ("line", "unknown")] {
        let refused = request(name, template);
        assert!(refused.result.is_none() && refused.notice.is_some());
    }
}

#[test]
fn a_refused_forward_is_distinct_from_a_local_socket_or_an_offline_target() {
    // Loopback can be a forwarded address only when the user explicitly bound it.
    let target = "tls://127.0.0.1:12300";
    let fleet = fleet_of(json!({
        "computers":[{"name":"Server","ssh":"builder:22","endpoints":[target]}],
        "peers":[
            {"endpoint":target,"status":"auth_failed","auth_failure_kind":"rejected"},
            {"endpoint":"tcp://localhost:9903","status":"online_unreachable"},
            {"endpoint":"unix:///tmp/demo.sock","status":"online_unreachable"}
        ]
    }));
    assert_eq!(fleet.hosts.len(), 2);
    assert!(fleet.hosts[0].local_setup && fleet.hosts[0].control_route.is_none());
    let refused = fleet.hosts[1].control_route.as_ref().unwrap();
    assert_eq!(refused.label, "Forwarded TLS");
    assert_eq!(refused.state, "Authentication failed");
    assert!(!refused.established);
}

#[test]
fn the_name_typed_on_the_pi_survives_the_stopped_endpoints_failed_probe() {
    // §5.2. The stopped child used to repeat the address twice, then ask
    // the user to connect to the process they had not even started yet.
    let endpoint = "tcp://127.0.0.1:9900";
    let view = fleet_of(json!({
        "managed":[{"name":"Feed","control_endpoint":endpoint,"state":"stopped"}],
        "peers":[{"endpoint":endpoint,"label":endpoint,"status":"online_unreachable"}]
    }));
    let child = super::tests::runtime(&view, "Feed");
    assert_eq!(child.control_address.as_deref(), Some("127.0.0.1:9900"));
    assert_eq!(child.state_word, "Stopped");
    assert!(!child
        .summary
        .iter()
        .any(|row| row.value.contains("not reachable")));
    assert_eq!(child.managed_name.as_deref(), Some("Feed"));
    assert!(view.hosts.iter().all(|owner| owner.control_route.is_none()));
}

const FIRST: &str = "0123456789abcdef0123456789abcdef";
const SECOND: &str = "fedcba9876543210fedcba9876543210";

fn sibling(name: &str, address: &str, stable: &str, seen: &str, other: &str) -> Value {
    let mut snapshot = report(
        "host:pi",
        "192.0.2.1",
        name,
        "connected",
        &[endpoint(
            "discovery",
            "discovery",
            "Discovery",
            "connected",
            "Listening.",
        )],
    );
    snapshot["hosts"].as_array_mut().unwrap().push(json!({
        "host_id":format!("host:discovery:{seen}"),"source":"discovery",
        "hostname":other,"os":"unknown","arch":"unknown",
        "runtimes":[{
            "runtime_id":"runtime:seen","name":other,"mode":"unknown","source":"discovery",
            "health":"configured_policy","cycle_ms":0,"detail":"Seen."
        }]
    }));
    snapshot["links"] = json!([{
        "id":"observed","from":"discovery","to":"runtime:seen","protocol":"discovery",
        "direction":"observed","same_host":true,"status":"configured_policy","secure":false
    }]);
    let mut answer = answered(address, name, snapshot);
    answer["control_status"] = json!({"ok":{"state":"running","runtime_id":stable}});
    answer
}

#[test]
fn sibling_discovery_is_not_another_program() {
    // Two actual Pi programs announce each other. Each must keep exactly one card, and only
    // the selected one can own the badge. Both observations must end on existing runtimes.
    let a = "tcp://127.0.0.1:9011";
    let b = "tcp://127.0.0.1:9012";
    let fleet = fleet_of(json!({
        "primary":sibling("A",a,FIRST,SECOND,"B"),
        "peers":[sibling("B",b,SECOND,FIRST,"A")],"run_mode":"online",
        "managed":[{"name":"A","control_endpoint":a,"state":"running"},
                   {"name":"B","control_endpoint":b,"state":"running"}],
        "session":{"run_target":"B"}
    }));
    assert_eq!(fleet.hosts.len(), 1);
    let cards = &fleet.hosts[0].runtimes;
    assert_eq!(cards.len(), 2);
    assert!(cards[0].managed && cards[1].managed);
    assert!(!cards[0].run_target && cards[1].run_target);
    assert_eq!(fleet.links.len(), 2);
    for (from, to) in [(0, 1), (1, 0)] {
        assert!(fleet
            .links
            .iter()
            .any(|link| link.from == cards[from].endpoints[0].id && link.to == cards[to].id));
    }
}

#[test]
fn a_similarly_named_foreign_discovery_never_inherits_local_controls() {
    // A name match alone on a different stable ID must neither remove the observation nor
    // turn the foreign runtime into a local process or run target.
    let address = "tcp://127.0.0.1:9011";
    let fleet = fleet_of(json!({
        "primary":sibling("A",address,FIRST,SECOND,"A"),"run_mode":"online",
        "managed":[{"name":"A","control_endpoint":address,"state":"running"}],
        "session":{"run_target":"A"}
    }));
    assert_eq!(fleet.hosts.len(), 2);
    let here = &fleet.hosts[0].runtimes[0];
    assert!(here.managed && here.run_target);
    let foreign = &fleet.hosts[1].runtimes[0];
    assert!(!foreign.managed && !foreign.run_target && !foreign.attached);
    assert_eq!(foreign.health, "unknown");
    assert_eq!(fleet.hosts[1].reachability_word, "Discovered");
    assert!(fleet.hosts[1].control_route.is_none());
    assert_eq!(fleet.links[0].to, foreign.id);
}

#[test]
fn a_managed_program_does_not_replace_the_stopped_simulator() {
    // §5.6. A managed program can be answering while the user is still
    // working with the simulator. The project keeps its own Start button.
    let address = "tcp://127.0.0.1:9902";
    let mut project = report("host:pc", "127.0.0.1", "project", "configured_policy", &[]);
    project["hosts"][0]["runtimes"][0]["runtime_id"] = json!("project");
    let view = fleet_of(json!({
        "run_mode":"simulate", "project":project,
        "primary":peer(address,"host:pc","127.0.0.1","Feed"),
        "managed":[{"name":"Feed","control_endpoint":address,"state":"running"}],
        "session":{"run_target":"simulator"}
    }));
    let sim = super::tests::runtime(&view, "Simulator");
    assert_eq!(sim.health, "stopped");
    assert_eq!(sim.state_word, "Stopped");
    assert!(sim
        .controls
        .iter()
        .any(|button| button.action == "startLocalSimulator"));
    assert_eq!(super::tests::runtime(&view, "Feed").state_word, "Running");
}
