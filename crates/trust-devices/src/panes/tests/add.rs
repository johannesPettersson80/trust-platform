//! The add dialog (specification 25 §5.9 and §5.14). The words of the picker come
//! from the communication catalog.

use serde_json::{json, Value};
use trust_runtime::control::offline_comm_schema_json;

use crate::gather::{ManagedState, ProjectInputs, TargetReport};
use crate::panes::forms::{self, setup_form, FormRequest, RuntimeSetup, Site};
use crate::request::{RunMode, ViewRequest};
use crate::targets::TargetOrigin;
use crate::view::project as project_view;
use crate::view::tests::fixtures::{
    answered, endpoint, gathered, host, managed, open_project, report, request, runtime, status,
    with_simulator, NOW_MS, SIMULATOR,
};
use crate::view::types::{AddDialog, AddEntry, FieldKind, Form, HostEffect, Op, QuickStart};

/// The picker's entries of the tool's own catalog in their order: protocol, title, badge and
/// purpose (the preservation table of 16 October 2026, §3 P4).
const ENTRIES: [(&str, &str, &str, &str); 22] = [
    (
        "modbus_tcp",
        "Modbus",
        "MB",
        "Drives, meters, remote I/O and other PLCs.",
    ),
    (
        "ethercat",
        "EtherCAT",
        "EC",
        "Drives, terminals and remote I/O on EtherCAT.",
    ),
    (
        "gpio",
        "GPIO",
        "IO",
        "The pins of a Raspberry Pi or another Linux board.",
    ),
    (
        "analog",
        "Analog I/O",
        "AN",
        "Voltages at the analog lines of a board.",
    ),
    (
        "pwm",
        "PWM outputs",
        "PWM",
        "Dim, heat or drive a motor by switching fast.",
    ),
    (
        "counter",
        "Counters",
        "CNT",
        "Count pulses, or follow an encoder.",
    ),
    (
        "can",
        "CAN",
        "CAN",
        "Messages of drives, sensors and vehicles on a CAN bus.",
    ),
    (
        "simulated",
        "Simulated I/O",
        "SIM",
        "Practise and test without hardware.",
    ),
    (
        "loopback",
        "Loopback I/O",
        "LOOP",
        "Copies outputs back to inputs, for a quick check.",
    ),
    (
        "opcua_client",
        "OPC UA client",
        "UA IN",
        "Read and write tags of another OPC UA server.",
    ),
    (
        "ads",
        "ADS client",
        "ADS IN",
        "Read and write tags of a TwinCAT PLC.",
    ),
    (
        "s7",
        "Siemens S7",
        "S7",
        "Read and write values of an S7-300, 400, 1200 or 1500.",
    ),
    (
        "enip",
        "EtherNet/IP",
        "EIP",
        "Read and write tags of a Rockwell Logix controller.",
    ),
    (
        "own_protocol",
        "Your own protocol",
        "TCP",
        "Scales, scanners and all else that talks TCP or UDP. Opens the examples.",
    ),
    (
        "opcua",
        "OPC UA server",
        "UA OUT",
        "Let SCADA, HMI and historians read this runtime.",
    ),
    (
        "ads_server",
        "ADS server",
        "ADS OUT",
        "Let a TwinCAT PLC read this runtime.",
    ),
    (
        "mqtt",
        "MQTT broker",
        "MQTT",
        "Send and receive values through an MQTT broker.",
    ),
    (
        "plant",
        "Simulated plant",
        "PLANT",
        "A tank, a heater or a drive that your program controls without any hardware.",
    ),
    (
        "mesh",
        "Mesh",
        "MESH",
        "Share variables with other truST runtimes.",
    ),
    (
        "openot",
        "OpenOT",
        "OT",
        "Publish what happens in this runtime for OpenOT.",
    ),
    (
        "realtime_t0",
        "Realtime T0",
        "RT",
        "Give the cycle real-time priority on its computer.",
    ),
    (
        "runtime_cloud",
        "Runtime cloud",
        "CLOUD",
        "Decide what other sites may write here.",
    ),
];

/// The entries of `Runtimes`: title, badge and purpose. Every one of them can be chosen.
// One entry per chip that truST's firmware can be installed on from here (specification 25, the Runtimes
// group): of the chip files, only the ESP32-C6 says how the installer starts its firmware.
const RUNTIME_ENTRIES: [(&str, &str, &str); 4] = [
    (
        "Raspberry Pi or Linux computer",
        "Computer",
        "truST is installed there from here, over SSH.",
    ),
    ("ESP32-C6", "Chip", "truST firmware · Wi-Fi, Bluetooth, USB"),
    (
        "Runtime on this computer",
        "Computer",
        "Runs your program here, without extra hardware.",
    ),
    (
        "Runtime you already have",
        "Computer",
        "Shows it here by its address.",
    ),
];

/// The quick starts: title and description.
const QUICK_STARTS: [(&str, &str); 4] = [
    (
        "Local simulated counter",
        "No hardware. Adds simulated inputs/outputs with a counter pattern.",
    ),
    (
        "Loopback sanity check",
        "Echoes outputs back into inputs for a fast local wiring check.",
    ),
    (
        "Modbus drive or meter",
        "TCP device at 192.168.1.50:502 with Unit ID 1.",
    ),
    (
        "MQTT broker",
        "Broker at 127.0.0.1:1883 with default process topics.",
    ),
];

/// The tool's own catalog, as `trust-runtime comm schema` answers it.
pub(super) fn library() -> Value {
    offline_comm_schema_json(None).expect("the tool's own catalog")
}

/// The tool's own catalog with only the protocols `ids`, then the protocols `more`.
fn catalog_of(ids: &[&str], more: Vec<Value>) -> Value {
    let mut catalog = library();
    let mut protocols: Vec<Value> = catalog["protocols"]
        .as_array()
        .expect("protocols")
        .iter()
        .filter(|protocol| ids.iter().any(|id| protocol["id"] == *id))
        .cloned()
        .collect();
    protocols.extend(more);
    catalog["protocols"] = Value::Array(protocols);
    catalog
}

/// A catalog as a runtime that predates the words of the picker and the forms answers it.
pub(super) fn without_words(mut catalog: Value) -> Value {
    if let Some(object) = catalog.as_object_mut() {
        object.remove("picker_groups");
    }
    for protocol in catalog["protocols"].as_array_mut().expect("protocols") {
        if let Some(object) = protocol.as_object_mut() {
            object.remove("picker");
        }
        for field in protocol["fields"].as_array_mut().expect("fields") {
            if let Some(object) = field.as_object_mut() {
                object.remove("option_labels");
                object.remove("list");
            }
        }
    }
    catalog
}

/// The dialog of a workspace without a project whose own catalog is `catalog`.
fn dialog_with(catalog: Result<Value, String>, targets: Vec<TargetReport>) -> AddDialog {
    dialog_for(catalog, targets, &request(host(RunMode::Simulate, "")))
}

fn dialog_for(
    catalog: Result<Value, String>,
    targets: Vec<TargetReport>,
    view_request: &ViewRequest,
) -> AddDialog {
    let project = ProjectInputs {
        catalog,
        ..open_project()
    };
    project_view(&gathered(project, targets), view_request, None, NOW_MS).add
}

/// The dialog while the simulator runs and serves the catalog `schema`.
fn running_simulator_dialog(schema: Value) -> AddDialog {
    let mut simulator = runtime("RESOURCE", "RESOURCE", "connected", Vec::new());
    simulator["mode"] = json!("simulate");
    simulator["control_endpoint"] = json!(SIMULATOR);
    let mut target = answered(
        TargetOrigin::Simulator,
        SIMULATOR,
        None,
        status("running", "admin"),
        report("host:line-pc", "line-pc", &["127.0.0.1"], vec![simulator]),
    );
    target.live.schema = Some(Ok(schema));
    dialog_for(
        Ok(library()),
        vec![target],
        &request(with_simulator(host(RunMode::Simulate, ""), false)),
    )
}

fn labels(dialog: &AddDialog) -> Vec<&str> {
    dialog
        .groups
        .iter()
        .map(|group| group.label.as_str())
        .collect()
}

fn entries(dialog: &AddDialog) -> Vec<&AddEntry> {
    dialog
        .groups
        .iter()
        .flat_map(|group| &group.entries)
        .collect()
}

fn entry<'a>(dialog: &'a AddDialog, protocol: &str) -> &'a AddEntry {
    entries(dialog)
        .into_iter()
        .find(|entry| entry.protocol == protocol)
        .unwrap_or_else(|| panic!("an entry {protocol}"))
}

fn words(entry: &AddEntry) -> (&str, &str, &str, &str) {
    (
        entry.protocol.as_str(),
        entry.title.as_str(),
        entry.badge.as_str(),
        entry.purpose.as_str(),
    )
}

fn payload(entry: &AddEntry) -> (&str, &Value) {
    match &entry.action.op {
        Op::Rust { action, payload } => (action.as_str(), payload),
        other => panic!("{} opens no Rust action: {other:?}", entry.protocol),
    }
}

#[test]
fn picker_groups_in_canonical_order_runtimes_first() {
    let dialog = dialog_with(Ok(library()), Vec::new());
    assert_eq!(dialog.runtimes.label, "Runtimes");
    assert!(!dialog.runtimes.advanced);
    assert_eq!(
        labels(&dialog),
        [
            "Devices and I/O",
            "Read tags from another PLC or server",
            "Share truST values",
            "Send and receive messages",
            "Simulation",
            "Advanced integrations",
        ]
    );

    let ids = [
        "opcua",
        "modbus_tcp",
        "mqtt",
        "mesh",
        "gpio",
        "opcua_client",
        "ads_server",
        "ads",
    ];
    let dialog = dialog_with(Ok(catalog_of(&ids, Vec::new())), Vec::new());
    let protocols: Vec<Vec<&str>> = dialog
        .groups
        .iter()
        .map(|group| {
            group
                .entries
                .iter()
                .map(|entry| entry.protocol.as_str())
                .collect()
        })
        .collect();
    assert_eq!(
        protocols,
        [
            vec!["modbus_tcp", "gpio"],
            vec!["opcua_client", "ads", "own_protocol"],
            vec!["opcua", "ads_server"],
            vec!["mqtt"],
            vec!["plant"],
            vec!["mesh"],
        ],
        "Modbus TCP comes before GPIO"
    );

    let dialog = dialog_with(
        Ok(catalog_of(&["modbus_tcp", "mesh"], Vec::new())),
        Vec::new(),
    );
    assert_eq!(
        labels(&dialog),
        ["Devices and I/O", "Simulation", "Advanced integrations"]
    );
    let advanced: Vec<bool> = dialog.groups.iter().map(|group| group.advanced).collect();
    assert_eq!(advanced, [false, false, true]);
}

#[test]
fn picker_entries_word_for_word() {
    let dialog = dialog_with(Ok(library()), Vec::new());
    let shown: Vec<(&str, &str, &str, &str)> = entries(&dialog).into_iter().map(words).collect();
    assert_eq!(shown, ENTRIES);
    // Each entry opens its protocol's form for the runtime that the dialog adds to.
    let target = dialog.target.as_ref().expect("the simulator is the target");
    assert_eq!(target.name, "Simulator");
    assert_eq!(
        entry(&dialog, "own_protocol").action.op,
        Op::Host {
            effect: HostEffect::OpenExample
        },
        "a protocol that truST has no form for leads to the examples of the program's own blocks"
    );
    let modbus = entry(&dialog, "modbus_tcp");
    assert!(modbus.action.enabled);
    assert_eq!(
        payload(modbus),
        (
            "form.open",
            &json!({ "protocol": "modbus_tcp", "runtime": target.id.as_str() })
        )
    );
}

#[test]
fn client_and_server_badges_and_direction_copy() {
    let dialog = dialog_with(Ok(library()), Vec::new());
    let group_of = |protocol: &str| {
        dialog
            .groups
            .iter()
            .find(|group| group.entries.iter().any(|entry| entry.protocol == protocol))
            .map(|group| group.label.as_str())
    };
    for (protocol, badge, group) in [
        ("opcua", "UA OUT", "Share truST values"),
        (
            "opcua_client",
            "UA IN",
            "Read tags from another PLC or server",
        ),
        ("ads_server", "ADS OUT", "Share truST values"),
        ("ads", "ADS IN", "Read tags from another PLC or server"),
    ] {
        assert_eq!(entry(&dialog, protocol).badge, badge, "{protocol}");
        assert_eq!(group_of(protocol), Some(group), "{protocol}");
    }
    // A client reads the other side, and a server is read by it: the sentence says who reads whom.
    for (protocol, words) in [
        ("opcua_client", "tags of another OPC UA server"),
        ("ads", "tags of a TwinCAT PLC"),
        ("opcua", "read this runtime"),
        ("ads_server", "read this runtime"),
    ] {
        let purpose = &entry(&dialog, protocol).purpose;
        assert!(purpose.contains(words), "{protocol}: {purpose}");
    }
}

#[test]
fn advanced_titles_and_badges() {
    let dialog = dialog_with(Ok(library()), Vec::new());
    let advanced = dialog
        .groups
        .iter()
        .find(|group| group.label == "Advanced integrations")
        .expect("the advanced group");
    assert!(advanced.advanced);
    let shown: Vec<(&str, &str)> = advanced
        .entries
        .iter()
        .map(|entry| (entry.title.as_str(), entry.badge.as_str()))
        .collect();
    assert_eq!(
        shown,
        [
            ("Mesh", "MESH"),
            ("OpenOT", "OT"),
            ("Realtime T0", "RT"),
            ("Runtime cloud", "CLOUD"),
        ]
    );
    for (protocol, words) in [
        ("mesh", "other truST runtimes"),
        ("openot", "OpenOT"),
        ("realtime_t0", "real-time"),
        ("runtime_cloud", "other sites"),
    ] {
        let purpose = &entry(&dialog, protocol).purpose;
        assert!(purpose.contains(words), "{protocol}: {purpose}");
        assert!(!purpose.contains("pretending"), "{protocol}: {purpose}");
    }
}

#[test]
fn discovery_is_never_a_picker_entry() {
    let current = dialog_with(Ok(library()), Vec::new());
    // A runtime that predates the picker's words serves `discovery` with every other protocol.
    let older = running_simulator_dialog(without_words(library()));
    for dialog in [&current, &older] {
        assert!(
            entries(dialog)
                .iter()
                .all(|entry| entry.protocol != "discovery"),
            "discovery is no protocol card: {:?}",
            labels(dialog)
        );
        assert!(!labels(dialog).contains(&"Other choices"));
    }
    assert_eq!(
        entries(&older).into_iter().map(words).collect::<Vec<_>>(),
        ENTRIES,
        "the older runtime's entries take the tool's own words"
    );
    let dialog = dialog_with(
        Ok(catalog_of(&["discovery", "modbus_tcp"], Vec::new())),
        Vec::new(),
    );
    assert_eq!(labels(&dialog), ["Devices and I/O", "Simulation"]);
    assert_eq!(entries(&dialog).len(), 2);
}

#[test]
fn unknown_protocols_land_in_other_choices() {
    let unknown = |id: &str| {
        json!({ "id": id, "title": id, "purpose": format!("{id} purpose"),
                "supports_test": false, "actions": ["add"], "fields": [] })
    };
    let catalog = catalog_of(
        &["modbus_tcp", "discovery"],
        vec![unknown("mystery"), unknown("blank")],
    );
    let dialog = dialog_with(Ok(catalog), Vec::new());
    assert_eq!(
        labels(&dialog),
        ["Devices and I/O", "Simulation", "Other choices"]
    );
    let other = &dialog.groups[2];
    assert!(other.advanced);
    let shown: Vec<(&str, &str, &str, &str)> = other.entries.iter().map(words).collect();
    assert_eq!(
        shown,
        [
            ("mystery", "mystery", "MYS", "mystery purpose"),
            ("blank", "blank", "BLA", "blank purpose"),
        ]
    );
    assert_eq!(entries(&dialog).len(), 4, "nothing is dropped");
}

#[test]
fn advanced_toggle_counts_hidden_entries() {
    let dialog = dialog_with(Ok(library()), Vec::new());
    let toggle = dialog.advanced_toggle.expect("the advanced toggle");
    assert_eq!(toggle.show_label, "Show advanced integrations");
    assert_eq!(toggle.hide_label, "Hide advanced integrations");
    assert_eq!(toggle.count, 4);

    let unknown = json!({ "id": "mystery", "title": "Mystery", "purpose": "", "fields": [] });
    let catalog = catalog_of(&["mesh", "mqtt"], vec![unknown]);
    let dialog = dialog_with(Ok(catalog), Vec::new());
    assert_eq!(
        dialog.advanced_toggle.map(|toggle| toggle.count),
        Some(2),
        "Mesh / Zenoh and the other choice are hidden"
    );

    let dialog = dialog_with(Ok(catalog_of(&["modbus_tcp"], Vec::new())), Vec::new());
    assert_eq!(dialog.advanced_toggle, None);
}

/// Specification 25 §5.2: every way to get a runtime starts from this list, a computer that gets
/// truST over SSH and a chip that gets it over USB included. Catches an entry that only says
/// "Available in a later release", and an entry that VS Code cannot carry out.
#[test]
fn every_way_to_get_a_runtime_can_be_chosen() {
    let dialog = dialog_with(Ok(library()), Vec::new());
    let entries = &dialog.runtimes.entries;
    let shown: Vec<(&str, &str, &str)> = entries
        .iter()
        .map(|entry| {
            (
                entry.title.as_str(),
                entry.badge.as_str(),
                entry.purpose.as_str(),
            )
        })
        .collect();
    assert_eq!(shown, RUNTIME_ENTRIES);
    assert!(entries.iter().all(|entry| entry.action.enabled));
    let by_title = |title: &str| {
        entries
            .iter()
            .find(|entry| entry.title == title)
            .unwrap_or_else(|| panic!("an entry {title}"))
    };
    assert_eq!(
        payload(by_title("Raspberry Pi or Linux computer")),
        ("form.open", &json!({ "setup": "computer" }))
    );
    assert_eq!(
        payload(by_title("ESP32-C6")),
        (
            "form.open",
            &json!({ "setup": "chip", "prefill": { "chip": "esp32c6" } })
        )
    );
    assert_eq!(
        payload(by_title("Runtime you already have")),
        ("form.open", &json!({ "setup": "connect" }))
    );
    assert_eq!(
        payload(by_title("Runtime on this computer")),
        ("form.open", &json!({ "setup": "local" }))
    );
}

/// Specification 25 §5.2: the two runtime forms ask for as little as they can and say where a value
/// comes from. Catches a token that is demanded from a runtime that asks for none.
#[test]
fn the_runtime_forms_ask_for_an_address_or_a_name() {
    let form = |setup: RuntimeSetup| {
        let request = FormRequest {
            setup: Some(setup),
            ..FormRequest::default()
        };
        setup_form(setup, &request, &Site::default())
    };
    let connect = form(RuntimeSetup::Connect);
    assert_eq!(connect.title, "Runtime you already have");
    assert_eq!(
        connect.runtime, None,
        "it adds a runtime and writes to none"
    );
    let shown = |form: &Form| -> Vec<(String, bool, FieldKind)> {
        form.sections[0]
            .fields
            .iter()
            .map(|field| (field.label.clone(), field.required, field.kind))
            .collect()
    };
    assert_eq!(
        shown(&connect),
        [
            ("Address".to_owned(), true, FieldKind::Text),
            ("Token".to_owned(), false, FieldKind::Secret),
        ]
    );
    let fields = &connect.sections[0].fields;
    assert_eq!(fields[0].placeholder.as_deref(), Some("192.168.0.20"));
    assert!(
        fields[1].help.contains("[runtime.control]"),
        "{}",
        fields[1].help
    );
    assert_eq!(
        connect.note.as_deref(),
        Some("You do not know the address? Search for devices finds the runtimes in your network.")
    );
    assert_eq!(
        connect.buttons[0].label, "Add",
        "it opens no session, which Connect does"
    );

    let local = form(RuntimeSetup::Local);
    assert_eq!(local.title, "Runtime on this computer");
    assert_eq!(
        shown(&local),
        [
            ("Name".to_owned(), true, FieldKind::Text),
            ("Inputs and outputs".to_owned(), true, FieldKind::Choice),
        ]
    );
    let template = &local.sections[0].fields[1];
    assert_eq!(template.value, json!("simulate"));
    let choices: Vec<(&str, &str)> = template
        .options
        .iter()
        .map(|option| (option.value.as_str(), option.label.as_str()))
        .collect();
    assert_eq!(choices, [("simulate", "Simulated"), ("empty", "None yet")]);
    assert_eq!(local.buttons[0].label, "Create");
}

/// Specification 25 §5.12: a chip on the cable needs nothing typed, and the rest waits under "More
/// settings". Two chips on USB ask which one. Catches a form that writes the first of two chips, and
/// one that a beginner has to fill in before anything works.
#[test]
fn the_chip_form_asks_for_nothing_that_must_be_typed() {
    let form = |port: Option<&str>, connected: &[&str]| {
        let mut prefill = json!({ "chip": "esp32c6", "name": "line-3" });
        if let Some(port) = port {
            prefill["port"] = json!(port);
        }
        let request = FormRequest {
            setup: Some(RuntimeSetup::Chip),
            prefill: prefill.as_object().cloned(),
            ..FormRequest::default()
        };
        let site = Site {
            ports: connected.iter().map(|&port| port.to_owned()).collect(),
            ..Site::default()
        };
        setup_form(RuntimeSetup::Chip, &request, &site)
    };
    let shown = |form: &Form, section: usize| -> Vec<(String, bool, FieldKind)> {
        let fields = &form.sections[section].fields;
        let field = |field: &crate::view::types::FormField| {
            (field.label.clone(), field.required, field.kind)
        };
        fields.iter().map(field).collect()
    };
    let one = form(None, &["/dev/ttyACM0"]);
    assert_eq!(one.title, "Install truST on the ESP32-C6");
    assert_eq!(
        shown(&one, 0),
        [
            ("Name".to_owned(), false, FieldKind::Text),
            ("Wi-Fi network".to_owned(), false, FieldKind::Text),
            ("Wi-Fi password".to_owned(), false, FieldKind::Secret),
        ]
    );
    assert_eq!(one.sections[0].fields[0].value, "line-3");
    assert!(one.sections[1].collapsed);
    assert_eq!(
        shown(&one, 1),
        [
            (
                "Forget what the chip has stored".to_owned(),
                false,
                FieldKind::Boolean
            ),
            ("Firmware folder".to_owned(), false, FieldKind::Text),
        ]
    );

    let two = form(None, &["/dev/ttyACM0", "/dev/ttyACM1"]);
    let which = &two.sections[0].fields[0];
    assert_eq!(
        (which.label.as_str(), which.kind),
        ("Which chip", FieldKind::Choice)
    );
    let options: Vec<&str> = which
        .options
        .iter()
        .map(|option| option.label.as_str())
        .collect();
    assert_eq!(options, ["Choose the chip", "/dev/ttyACM0", "/dev/ttyACM1"]);
    assert_eq!(which.value, "", "the form chooses none itself");
    let chosen = form(Some("/dev/ttyACM1"), &["/dev/ttyACM0", "/dev/ttyACM1"]);
    assert_eq!(shown(&chosen, 0).len(), 3, "the user chose it in the shelf");
}

/// Specification 25 §5.12: the update of a chip on the canvas says which chip has to be on the cable, and
/// asks for nothing that the chip has already. Catches a form that sounds as if the chip forgot its
/// network, and an update of the runtime `Mixer` that writes the chip on the desk.
#[test]
fn an_update_names_its_chip() {
    let network = "tcp://192.168.1.30:9901";
    let form = |endpoint: &str, connected: &[&str]| {
        let Op::Rust { payload, .. } = forms::update_chip("esp32c6", "Mixer", endpoint, "0a1b2c")
        else {
            panic!("the update opens a form");
        };
        let request: FormRequest = serde_json::from_value(payload).expect("the form's request");
        let site = Site {
            ports: connected.iter().map(|&port| port.to_owned()).collect(),
            ..Site::default()
        };
        setup_form(RuntimeSetup::Chip, &request, &site)
    };
    let one = form(network, &["/dev/ttyACM0"]);
    let Op::Rust { payload, .. } = &one.buttons[0].op else {
        panic!("the update goes to the engine");
    };
    assert_eq!(
        (&payload["port"], &payload["updates"]),
        (
            &json!("/dev/ttyACM0"),
            &json!({ "endpoint": network, "id": "0a1b2c", "name": "Mixer" })
        ),
        "the chip on the cable is asked which one it is"
    );
    assert_eq!(
        (one.title.as_str(), one.buttons[0].label.as_str()),
        ("Update truST on Mixer", "Update truST")
    );
    assert_eq!(
        one.purpose.as_deref(),
        Some(
            "Connect Mixer to this computer with a USB cable. truST replaces its firmware, and its \
             program stops. Its settings stay. Download your program again afterwards."
        )
    );
    let asked = |form: &Form| -> Vec<String> {
        let open = form.sections.iter().filter(|section| !section.collapsed);
        open.flat_map(|section| &section.fields)
            .map(|field| field.label.clone())
            .collect()
    };
    assert_eq!(asked(&one), Vec::<String>::new());
    let two = ["/dev/ttyACM0", "/dev/ttyACM1"];
    assert_eq!(asked(&form(network, &two)), ["Which chip"]);
    let cable = form("serial:///dev/ttyACM1", &two);
    assert_eq!(
        asked(&cable),
        Vec::<String>::new(),
        "the canvas reaches it there"
    );
}

#[test]
fn quick_starts_only_without_connections() {
    let cell = runtime(
        "cell1",
        "cell1",
        "connected",
        vec![endpoint("cell1", "modbus_tcp", "Drive A", "connected")],
    );
    let managed_cell = managed(
        "cell1",
        "tcp://127.0.0.1:9901",
        ManagedState::Running,
        Some((
            status("running", "admin"),
            report("host:line-pc", "line-pc", &["127.0.0.1"], vec![cell]),
        )),
    );
    let mut view_request = request(host(RunMode::Simulate, ""));
    let dialog = dialog_for(Ok(library()), vec![managed_cell.clone()], &view_request);
    assert_eq!(
        dialog.target.as_ref().map(|target| target.name.as_str()),
        Some("Simulator")
    );
    assert_eq!(dialog.runtime_choices.len(), 2, "the simulator and cell1");
    let starts: Vec<(&str, &str)> = dialog
        .quick_starts
        .iter()
        .map(|start| (start.title.as_str(), start.description.as_str()))
        .collect();
    assert_eq!(starts, QUICK_STARTS);
    let Op::Rust { action, payload } = &dialog.quick_starts[2].action.op else {
        panic!("a quick start opens a form");
    };
    assert_eq!(action, "form.open");
    assert_eq!(
        payload["prefill"],
        json!({ "address": "192.168.1.50:502", "unit_id": 1 })
    );

    // Selecting the runtime that has a connection makes it the target: no quick starts.
    let cell1 = dialog
        .runtime_choices
        .iter()
        .find(|choice| choice.name == "cell1")
        .expect("cell1")
        .id
        .clone();
    view_request.view.selected = Some(cell1.0.clone());
    let dialog = dialog_for(Ok(library()), vec![managed_cell], &view_request);
    assert_eq!(dialog.target.map(|target| target.id), Some(cell1));
    assert_eq!(dialog.quick_starts, Vec::<QuickStart>::new());
}

#[test]
fn catalog_from_the_runtime_or_the_library() {
    // No runtime serves a catalog: the tool's own one, before anything runs.
    let dialog = dialog_with(Ok(library()), Vec::new());
    assert_eq!(dialog.groups.len(), 6);
    assert_eq!(dialog.catalog_state, None);

    // The running simulator serves its own catalog, which the dialog shows.
    let dialog = running_simulator_dialog(catalog_of(&["mqtt"], Vec::new()));
    assert_eq!(labels(&dialog), ["Send and receive messages", "Simulation"]);
    assert_eq!(entry(&dialog, "mqtt").title, "MQTT broker");

    // A runtime that predates the picker's words gets them from the tool's own catalog.
    let older = without_words(catalog_of(&["modbus_tcp", "ethercat"], Vec::new()));
    let dialog = running_simulator_dialog(older);
    assert_eq!(labels(&dialog), ["Devices and I/O", "Simulation"]);
    assert_eq!(words(entry(&dialog, "modbus_tcp")), ENTRIES[0]);

    // A served catalog without protocols offers nothing, and says so.
    let dialog = running_simulator_dialog(json!({ "schema_version": 4, "protocols": [] }));
    assert_eq!(labels(&dialog), ["Simulation"]);
    assert_eq!(
        dialog.catalog_state.as_deref(),
        Some("No device or connection types are available.")
    );

    // Without any catalog, the dialog says that it is unavailable.
    let dialog = dialog_with(Err("no catalog".to_owned()), Vec::new());
    assert_eq!(
        dialog.catalog_state.as_deref(),
        Some("Catalog unavailable (needs a runtime that serves the schema).")
    );
    assert_eq!(
        dialog.runtimes.entries.len(),
        RUNTIME_ENTRIES.len(),
        "Runtimes stays"
    );
}

/// Specification 25 §5.12 and specification 13: the simulator runs no service, so a service is added
/// to a runtime that does, when there is one. Catches an OPC UA server that is saved to the
/// simulator, whose user starts it and finds nobody at its address.
#[test]
fn a_service_is_added_to_a_runtime_that_runs_it() {
    let cell = runtime("cell1", "cell1", "connected", Vec::new());
    let managed_cell = managed(
        "cell1",
        "tcp://127.0.0.1:9901",
        ManagedState::Running,
        Some((
            status("running", "admin"),
            report("host:line-pc", "line-pc", &["127.0.0.1"], vec![cell]),
        )),
    );
    let on = |dialog: &AddDialog, protocol: &str| {
        let id = payload(entry(dialog, protocol)).1["runtime"].clone();
        dialog
            .runtime_choices
            .iter()
            .find(|choice| choice.id.as_str() == id)
            .expect("the runtime of the form")
            .name
            .clone()
    };
    let simulating = request(host(RunMode::Simulate, ""));

    let dialog = dialog_for(Ok(library()), vec![managed_cell], &simulating);
    assert_eq!(on(&dialog, "modbus_tcp"), "Simulator");
    assert_eq!(on(&dialog, "opcua_client"), "Simulator");
    assert_eq!(on(&dialog, "opcua"), "cell1");
    assert_eq!(on(&dialog, "mesh"), "cell1");

    let alone = dialog_for(Ok(library()), Vec::new(), &simulating);
    assert_eq!(on(&alone, "opcua"), "Simulator", "the project keeps it");
}
