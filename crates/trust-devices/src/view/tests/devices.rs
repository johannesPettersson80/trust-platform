//! The devices and systems at the other end of the connections (specification 25 §5.7 and §5.13).

use serde_json::{json, Value};

use super::fixtures::runtime_named;
use super::peers::{
    connections, device, endpoint_of, external_of, link_of, pairs, peer_view, plain, topology_of,
};
use crate::topology::tests::fixtures::fleet_topology;
use crate::view::health;
use crate::view::types::{Card, Connection, DeviceKind, DevicesView, RuntimeIcon, Symbol, Tone};

/// An endpoint of `Line runtime` with the role `role`.
fn endpoint_with_role(id: &str, protocol: &str, role: &str) -> Value {
    let mut endpoint = endpoint_of(id, protocol, protocol, "pending", "");
    endpoint["role"] = json!(role);
    endpoint
}

/// The card of the device at `address`.
fn card_at<'a>(view: &'a DevicesView, address: &str) -> &'a Card {
    view.computers
        .iter()
        .flat_map(|computer| &computer.runtimes)
        .flat_map(|runtime| &runtime.branches)
        .flat_map(|branch| &branch.cards)
        .find(|card| card.address.as_deref() == Some(address))
        .unwrap_or_else(|| panic!("a card of {address}"))
}

/// A device says what its own link proves, and is otherwise in the state of the connection that
/// reaches it. Catches a device that reads `Connected` because the status of its link is not known, and
/// a fault that hides behind a connection that works.
#[test]
fn a_device_is_in_the_state_that_its_link_proves() {
    for (link, reaching, word, tone) in [
        ("connected", "error", "Connected", Tone::Ok),
        ("degraded", "connected", "Warning", Tone::Warning),
        ("error", "connected", "Fault", Tone::Error),
        ("pending", "error", "No connection", Tone::Error),
        ("configured_policy", "error", "No connection", Tone::Error),
        ("future_status", "error", "No connection", Tone::Error),
        ("", "error", "No connection", Tone::Error),
    ] {
        let server = "external:ads";
        let client = "endpoint:runtime-a:ads";
        let view = peer_view(
            topology_of(
                vec![endpoint_of(client, "ads", "ADS", reaching, "")],
                vec![link_of("link:ads", client, server, "ads", "client", link)],
                vec![external_of(server, "Press", "ads")],
            ),
            None,
            plain(),
        );
        let state = device(&view, "Press").status.clone().expect("a state");
        assert_eq!((state.word.as_str(), state.tone), (word, tone), "{link:?}");
    }
    for unknown in ["pending", "not_configured", "disabled", "future_status", ""] {
        assert!(!health::link_proven(unknown), "{unknown:?}");
    }
}

/// Another runtime of the mesh hangs on the connection that reports it, and says when it does not
/// answer. Catches a peer that no line reaches, and one that reads as well while it is silent.
#[test]
fn a_mesh_peer_hangs_on_its_runtime_and_says_that_it_is_silent() {
    let view = peer_view(fleet_topology(), None, plain());
    let peer = card_at(&view, "192.168.77.11:7447");
    assert_eq!(
        (peer.protocol.as_str(), peer.name.as_str()),
        ("mesh", "truST runtime")
    );
    assert_eq!(
        peer.symbol,
        Symbol::Runtime {
            icon: RuntimeIcon::Computer
        },
        "it has the symbol of every truST runtime"
    );
    let known = view
        .devices
        .iter()
        .find(|device| device.id == peer.item)
        .expect("the other runtime");
    assert_eq!(
        known
            .status
            .as_ref()
            .map(|state| (state.word.as_str(), state.tone)),
        Some(("No connection", Tone::Warning))
    );
    assert_eq!(
        known.detail.as_deref(),
        Some("The other runtime does not answer")
    );
}

#[test]
fn external_counterparts_use_product_names() {
    let topology = topology_of(
        vec![
            endpoint_with_role("endpoint:modbus", "modbus_tcp", "client"),
            endpoint_with_role("endpoint:opcua-client", "opcua_client", "client"),
            endpoint_with_role("endpoint:opcua-server", "opcua", "server"),
            endpoint_with_role("endpoint:ads-client", "ads", "client"),
        ],
        vec![
            link_of(
                "link:modbus",
                "endpoint:modbus",
                "external:modbus",
                "modbus_tcp",
                "client",
                "configured_policy",
            ),
            link_of(
                "link:opcua-client",
                "endpoint:opcua-client",
                "external:opcua:server",
                "opcua_client",
                "client",
                "configured_policy",
            ),
            link_of(
                "link:opcua-server",
                "endpoint:opcua-server",
                "external:opcua:client",
                "opcua",
                "server",
                "connected",
            ),
            link_of(
                "link:ads-client",
                "endpoint:ads-client",
                "external:ads:server",
                "ads",
                "client",
                "configured_policy",
            ),
        ],
        vec![
            external_of("external:modbus", "modbus_tcp 127.0.0.1:502", "modbus_tcp"),
            external_of(
                "external:opcua:server",
                "OPC UA server line-a",
                "opcua_client",
            ),
            external_of("external:opcua:client", "External client", "opcua"),
            external_of("external:ads:server", "ads server", "ads"),
        ],
    );
    let view = peer_view(topology, None, plain());
    for (name, presents) in [
        ("Modbus TCP 127.0.0.1:502", "Modbus TCP server"),
        ("OPC UA server line-a", "OPC UA server"),
        ("External client", "OPC UA client"),
        ("ADS server", "ADS server"),
    ] {
        assert_eq!(device(&view, name).presents, presents, "{name}");
    }
    assert!(
        !view
            .devices
            .iter()
            .any(|device| ["OPC UA client server", "ADS client server"]
                .contains(&device.presents.as_str())),
        "a client link names the remote server, not the client"
    );
}

/// The word on a line shows a lock when the way is encrypted. Catches a lock on a plain connection, and
/// one on a line that several devices share while one of them is reached without encryption.
#[test]
fn only_an_encrypted_way_has_a_lock() {
    let links = |second: bool| {
        let endpoint = |name: &str| {
            let id = format!("endpoint:runtime-a:{name}");
            endpoint_of(&id, "opcua_client", name, "connected", "")
        };
        let link = |name: &str, secure: bool| {
            let from = format!("endpoint:runtime-a:{name}");
            let to = format!("external:{name}");
            let mut link = link_of(name, &from, &to, "opcua_client", "client", "connected");
            link["secure"] = json!(secure);
            link
        };
        let view = peer_view(
            topology_of(
                vec![endpoint("Press"), endpoint("Oven")],
                vec![link("Press", true), link("Oven", second)],
                vec![
                    external_of("external:Press", "Press", "opcua_client"),
                    external_of("external:Oven", "Oven", "opcua_client"),
                ],
            ),
            None,
            plain(),
        );
        let branch = &runtime_named(&view, "Line runtime").branches[0];
        let cards = branch.cards.iter().map(|card| card.secure);
        (branch.secure, cards.collect::<Vec<_>>())
    };
    assert_eq!(links(true), (true, vec![true, true]));
    assert_eq!(links(false), (false, vec![true, false]));
}

/// A bus of `Line runtime` in the state `health`, with a coupler and a terminal as a runtime reports them:
/// it knows how the bus is, and of a terminal only what the project says.
fn bus_in(health: &str, detail: &str) -> DevicesView {
    let mut bus = endpoint_of(
        "endpoint:runtime-a:ethercat",
        "ethercat",
        "EtherCAT",
        health,
        detail,
    );
    bus["role"] = json!("master");
    let module = |slot: u16, model: &str, channels: u16| {
        json!({
            "id": format!("ethercat:slot:{slot}"), "kind": "field_slave",
            "name": format!("{model} (slot {slot})"), "slot": slot, "model": model,
            "channels": channels, "health": "configured_policy",
            "detail": "Configured in io.toml; live EtherCAT discovery may enrich this row.",
        })
    };
    bus["children"] = json!([module(0, "EK1100", 1), module(1, "EL1008", 8)]);
    bus["params"] = json!({ "adapter": "eth1", "modules": [
        { "model": "EK1100", "slot": 0 }, { "model": "EL1008", "slot": 1 },
    ] });
    peer_view(
        topology_of(vec![bus], Vec::new(), Vec::new()),
        None,
        plain(),
    )
}

/// The bus of [`bus_in`].
fn bus_of(view: &DevicesView) -> &Connection {
    let buses = connections(view);
    let mut buses = buses.into_iter();
    buses
        .find(|connection| connection.protocol == "ethercat")
        .expect("the bus")
}

/// Specification 25 §5.13: a bus names the terminal that dropped out, and the terminals that it has when they
/// are not the ones of the project. Catches `The device does not answer` with a check of the first cable
/// while one terminal lost its power, a promise that it comes back by itself, and the byte counts of the
/// driver as an explanation.
#[test]
fn a_bus_says_which_terminal_is_wrong() {
    let told = |health: &str, detail: &str| {
        let view = bus_in(health, detail);
        let bus = bus_of(&view);
        let problem = bus.inspector.problem.clone().expect("what is wrong");
        assert_eq!(bus.detail.as_ref(), Some(&problem.title), "said once");
        let fix: Vec<_> = problem.fix.iter().map(|action| action.id.clone()).collect();
        (bus.state.word.clone(), problem.title, problem.text, fix)
    };
    let firmly =
        "It is at place 1 of the bus. Check that it has power and that it sits firmly beside the \
                  one before it. Then restart the runtime.";
    assert_eq!(
        told(
            "error",
            "Driver faulted: ethercat read: i/o driver error 'EL1008@1 does not answer'"
        ),
        (
            "Fault".to_owned(),
            "EL1008 does not answer".to_owned(),
            Some(firmly.to_owned()),
            vec![]
        )
    );
    assert_eq!(
        told(
            "degraded",
            "Driver is degraded: ethercat write: i/o driver error 'EL1008@1 is in the state SAFE-OP, not \
             Operational'"
        ),
        (
            "Warning".to_owned(),
            "EL1008 exchanges no values any more".to_owned(),
            Some(firmly.to_owned()),
            vec![]
        )
    );
    let (state, title, text, fix) = told(
        "error",
        "Driver faulted: ethercat discovered [EK1100@0, EL1018@1] on adapter 'eth1' (I=1B O=0B); config \
         expects I=2B O=0B",
    );
    assert_eq!(
        (state.as_str(), title.as_str(), fix),
        (
            "Fault",
            "The terminals are not the ones of the project",
            vec!["settings".to_owned()]
        )
    );
    assert_eq!(
        text.as_deref(),
        Some(
            "The bus has EK1100 and EL1018, and the project expects EK1100 and EL1008. Correct them in \
             Settings, or connect the ones of the project. Then restart the runtime."
        )
    );
}

/// Specification 25 §5.13: a terminal is called by what it is, with its place and its channels, and leads to
/// its bus, where its settings are. Catches its place said twice, as in `EL1008 (slot 1)` beside a 1, and
/// a sentence for programmers in its panel.
#[test]
fn a_terminal_says_what_it_is_and_where() {
    let view = bus_in("connected", "Driver is healthy.");
    let bus = bus_of(&view);
    let terminals: Vec<_> = view
        .devices
        .iter()
        .filter(|device| device.kind == DeviceKind::SubDevice)
        .collect();
    assert_eq!(
        terminals.iter().map(|card| &card.id).collect::<Vec<_>>(),
        bus.subdevices.iter().collect::<Vec<_>>(),
        "the bus names its devices, in their order"
    );
    let [coupler, inputs] = terminals.as_slice() else {
        panic!("two devices: {terminals:?}");
    };
    assert_eq!(
        (coupler.name.as_str(), coupler.presents.as_str()),
        ("EK1100", "Coupler")
    );
    assert_eq!(inputs.name, "EL1008");
    let panel = &inputs.inspector;
    assert_eq!(
        (panel.title.as_str(), panel.kind.as_str()),
        ("EL1008", "EtherCAT device")
    );
    assert_eq!(panel.health.as_ref(), Some(&bus.state));
    assert_eq!(panel.problem, None);
    assert_eq!(
        pairs(&panel.sections[0]),
        [
            ("Place", "1"),
            ("Channels", "8 digital inputs"),
            ("Bus", "EtherCAT bus")
        ]
    );
    assert_eq!(panel.sections[0].rows[2].link.as_ref(), Some(&bus.id));
    let of_the_coupler = pairs(&coupler.inspector.sections[0]);
    assert_eq!(of_the_coupler[..2], [("Place", "0"), ("Type", "Coupler")]);
    let frame = &runtime_named(&view, "Line runtime").branches[0];
    let cards: Vec<_> = frame
        .cards
        .iter()
        .map(|card| (card.position, card.name.as_str(), card.address.as_deref()))
        .collect();
    assert_eq!(
        cards,
        [
            (Some(0), "EK1100", Some("Coupler")),
            (Some(1), "EL1008", Some("8 digital inputs")),
        ]
    );
}

/// "A terminal has the state of its bus, which its runtime reports as one: the head of the frame says it, and
/// a lost bus is one problem, not one for each terminal." Catches three problems at the bottom for one
/// loose cable, a head that counts terminals as broken, and a terminal that says nothing of it.
#[test]
fn a_bus_in_trouble_is_one_problem() {
    let view = bus_in(
        "error",
        "Driver faulted: ethercat read: EL1008@1 does not answer",
    );
    let bus = bus_of(&view);
    let problem = bus.inspector.problem.as_ref().expect("what is wrong");
    assert_eq!(problem.tone, Tone::Error);
    let terminal = device(&view, "EL1008");
    assert_eq!(terminal.status.as_ref(), Some(&bus.state));
    assert_eq!(terminal.inspector.problem.as_ref(), Some(problem));
    let told: Vec<_> = view
        .issues
        .groups
        .iter()
        .flat_map(|group| {
            group
                .issues
                .iter()
                .map(move |issue| (&group.item, &issue.text))
        })
        .collect();
    assert_eq!(told, [(&Some(bus.id.clone()), &problem.title)]);
    let frame = &runtime_named(&view, "Line runtime").branches[0];
    assert_eq!(frame.summary.word, bus.state.word);
    assert_eq!(frame.summary.tone, Tone::Error);
}
