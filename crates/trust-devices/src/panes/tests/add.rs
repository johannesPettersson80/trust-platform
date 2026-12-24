//! The add dialog (specification 25 §5.9 and §5.14). The words of the picker come
//! from the communication catalog.

use serde_json::{json, Value};
use trust_runtime::control::offline_comm_schema_json;

use crate::gather::{ManagedState, ProjectInputs, TargetReport};
use crate::panes::forms::{self, setup_form, FormRequest, RuntimeSetup, Site};
use crate::request::{ChipInstall, RunMode, ViewRequest};
use crate::targets::TargetOrigin;
use crate::view::project as project_view;
use crate::view::slots;
use crate::view::tests::fixtures::{
    answered, gathered, host, managed, open_project, report, request, runtime, status,
    with_simulator, NOW_MS, SIMULATOR,
};
use crate::view::types::{AddDialog, AddEntry, FieldKind, Form, HostEffect, Op};

/// The words of an entry: its protocol, its title, its badge and its purpose.
type Words<'a> = (&'a str, &'a str, &'a str, &'a str);

/// The groups of the window and their entries: protocol, title, badge and purpose (specification 25
/// §5.14). A group is named after what the user has or wants, and an entry after the thing.
const GROUPS: [(&str, &[Words<'static>]); 4] = [
    (
        "Devices",
        &[
            (
                "modbus_tcp",
                "Modbus TCP",
                "MB",
                "Drives, meters, remote I/O and other PLCs.",
            ),
            (
                "ethercat",
                "EtherCAT",
                "EC",
                "Drives, terminals and remote I/O on an EtherCAT cable.",
            ),
            (
                "can",
                "CAN",
                "CAN",
                "Drives, sensors and vehicles on a CAN bus.",
            ),
            ("s7", "Siemens S7", "S7", "An S7-300, 400, 1200 or 1500."),
            (
                "ads",
                "Beckhoff TwinCAT",
                "ADS",
                "The variables of a TwinCAT PLC.",
            ),
            (
                "enip",
                "Rockwell Logix",
                "EIP",
                "A CompactLogix or ControlLogix, over EtherNet/IP.",
            ),
            (
                "opcua_client",
                "OPC UA server",
                "UA",
                "Any machine that offers its values over OPC UA.",
            ),
            (
                "mqtt",
                "MQTT broker",
                "MQTT",
                "Values that are sent and received as messages.",
            ),
            (
                "own_protocol",
                "Your own protocol",
                "TCP",
                "Scales, scanners and anything else that speaks TCP or UDP. Opens the examples.",
            ),
        ],
    ),
    (
        "Built-in I/O",
        &[
            (
                "gpio",
                "Pins",
                "IO",
                "Switches and lamps on the board's own pins.",
            ),
            (
                "analog",
                "Analog",
                "AN",
                "Voltages at the board's own lines.",
            ),
            (
                "pwm",
                "PWM",
                "PWM",
                "Dim, heat or drive a motor by switching fast.",
            ),
            (
                "counter",
                "Counter",
                "CNT",
                "Counts pulses, or follows an encoder.",
            ),
        ],
    ),
    (
        "Without hardware",
        &[
            (
                "plant",
                "Simulated plant",
                "PLANT",
                "A tank, a heater or a drive that your program controls without any hardware.",
            ),
            (
                "simulated",
                "Simulated I/O",
                "SIM",
                "Inputs that change by themselves, to try a program.",
            ),
            (
                "loopback",
                "Loopback I/O",
                "LOOP",
                "Copies the outputs back to the inputs, for a quick check.",
            ),
        ],
    ),
    (
        "Let others read this runtime",
        &[
            (
                "opcua",
                "SCADA or HMI",
                "UA",
                "It reads this runtime's variables over OPC UA.",
            ),
            (
                "ads_server",
                "TwinCAT PLC",
                "ADS",
                "It reads this runtime's variables over ADS.",
            ),
            (
                "mesh",
                "Other truST runtimes",
                "MESH",
                "They share variables with this one.",
            ),
        ],
    ),
];

/// What the tool knows and shows in the settings of a runtime instead.
const SETTINGS_OF_A_RUNTIME: [&str; 4] = ["discovery", "openot", "realtime_t0", "runtime_cloud"];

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

fn words(entry: &AddEntry) -> Words<'_> {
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

/// The groups of `dialog` with the protocols of their entries.
fn protocols(dialog: &AddDialog) -> Vec<(&str, Vec<&str>)> {
    dialog
        .groups
        .iter()
        .map(|group| {
            let entries = group.entries.iter().map(|entry| entry.protocol.as_str());
            (group.label.as_str(), entries.collect())
        })
        .collect()
}

/// Specification 25 §5.14: the runtime first, then what the user has or wants, word for word. Catches a
/// group named after truST's side of the connection, a lost entry, and a purpose that changed unseen.
#[test]
fn the_window_offers_a_runtime_then_the_devices_by_name() {
    let dialog = dialog_with(Ok(library()), Vec::new());
    assert_eq!(dialog.title, "Add");
    assert_eq!(dialog.runtimes.label, "Controller");
    let shown: Vec<(&str, Vec<Words<'_>>)> = dialog
        .groups
        .iter()
        .map(|group| {
            (
                group.label.as_str(),
                group.entries.iter().map(words).collect(),
            )
        })
        .collect();
    let expected: Vec<(&str, Vec<Words<'_>>)> = GROUPS
        .iter()
        .map(|(label, entries)| (*label, entries.to_vec()))
        .collect();
    assert_eq!(shown, expected);

    // Each entry opens its protocol's form for the runtime that the window adds to.
    let modbus = entry(&dialog, "modbus_tcp");
    assert!(modbus.action.enabled);
    assert_eq!(
        payload(modbus),
        (
            "form.open",
            &json!({ "protocol": "modbus_tcp", "runtime": simulator(&dialog) })
        )
    );
    assert_eq!(
        entry(&dialog, "own_protocol").action.op,
        Op::Host {
            effect: HostEffect::OpenExample
        },
        "a protocol that truST has no form for leads to the examples of the program's own blocks"
    );
}

/// The identity of the runtime that the first device of `dialog` is added to.
fn simulator(dialog: &AddDialog) -> &str {
    payload(entry(dialog, "simulated")).1["runtime"]
        .as_str()
        .expect("a form names its runtime")
}

/// Specification 25 §5.14: a group that the runtime's catalog leaves empty is not shown, and the others
/// keep their order.
#[test]
fn an_empty_group_is_left_out() {
    let ids = ["opcua", "modbus_tcp", "mqtt", "gpio", "opcua_client"];
    let dialog = dialog_with(Ok(catalog_of(&ids, Vec::new())), Vec::new());
    assert_eq!(
        protocols(&dialog),
        [
            (
                "Devices",
                vec!["modbus_tcp", "opcua_client", "mqtt", "own_protocol"]
            ),
            ("Built-in I/O", vec!["gpio"]),
            ("Let others read this runtime", vec!["opcua"]),
        ]
    );
}

/// Specification 25 §5.14: what is a setting of a runtime is no thing that is added. Catches a tile
/// `Realtime T0` beside a Modbus drive, for this truST and for an older runtime whose catalog has no
/// words of the window.
#[test]
fn a_setting_of_a_runtime_is_no_entry() {
    let current = dialog_with(Ok(library()), Vec::new());
    let older = running_simulator_dialog(without_words(library()));
    for dialog in [&current, &older] {
        for setting in SETTINGS_OF_A_RUNTIME {
            assert!(
                entries(dialog)
                    .iter()
                    .all(|entry| entry.protocol != setting),
                "{setting} is in {:?}",
                labels(dialog)
            );
        }
        assert!(!labels(dialog).contains(&"Other"));
    }
    assert_eq!(
        protocols(&older),
        protocols(&current),
        "the older runtime's entries take the tool's own words"
    );
}

/// Catches a kind of device that a newer runtime knows and that this window drops without a word.
#[test]
fn a_protocol_that_the_tool_does_not_know_goes_into_other() {
    let unknown = |id: &str| {
        json!({ "id": id, "title": id, "purpose": format!("{id} purpose"),
                "supports_test": false, "actions": ["add"], "fields": [] })
    };
    let catalog = catalog_of(
        &["modbus_tcp", "discovery"],
        vec![unknown("mystery"), unknown("blank")],
    );
    let dialog = running_simulator_dialog(catalog);
    assert_eq!(labels(&dialog).last(), Some(&"Other"));
    let shown: Vec<Words<'_>> = dialog.groups[GROUPS.len()]
        .entries
        .iter()
        .map(words)
        .collect();
    assert_eq!(
        shown,
        [
            ("mystery", "mystery", "MYS", "mystery purpose"),
            ("blank", "blank", "BLA", "blank purpose"),
        ]
    );
}

/// Specification 25 §5.2 and §5.14: a runtime is a runtime wherever it runs. Catches one tile per kind
/// of computer, the name of a product in a choice, and a way that VS Code cannot carry out.
#[test]
fn there_is_one_runtime_to_add() {
    let dialog = dialog_with(Ok(library()), Vec::new());
    let shown: Vec<(&str, &str)> = dialog
        .runtimes
        .entries
        .iter()
        .map(|entry| (entry.title.as_str(), entry.purpose.as_str()))
        .collect();
    assert_eq!(shown, [("truST runtime", "It runs your program.")]);
    assert_eq!(
        payload(&dialog.runtimes.entries[0]),
        ("form.open", &json!({ "setup": "runtime" }))
    );
}

/// Specification 25 §5.2: its form asks where the runtime runs, then for one thing: a name on this
/// computer, the address of another device. Catches a token that is demanded from a runtime that asks for
/// none, and a list of products as the answer to `where`.
#[test]
fn the_form_of_a_runtime_asks_where_it_runs() {
    let form = |prefill: Value| {
        let request = FormRequest {
            setup: Some(RuntimeSetup::Runtime),
            prefill: prefill.as_object().cloned(),
            ..FormRequest::default()
        };
        setup_form(RuntimeSetup::Runtime, &request, &Site::default())
    };
    let empty = form(json!({}));
    assert_eq!(empty.title, "truST runtime");
    assert_eq!(empty.runtime, None, "it adds a runtime and writes to none");
    let fields = &empty.sections[0].fields;
    let place = &fields[0];
    assert_eq!(place.label, "Where does it run?");
    let answers: Vec<(&str, &str)> = place
        .options
        .iter()
        .map(|option| (option.value.as_str(), option.label.as_str()))
        .collect();
    assert_eq!(
        answers,
        [("here", "This computer"), ("elsewhere", "Another device")]
    );
    assert_eq!(place.value, json!("here"));
    let asked = |field: &crate::view::types::FormField| {
        let rule = field.visible_when.as_ref().expect("asked for one answer");
        assert_eq!(rule.field, place.id);
        (
            rule.equals.clone(),
            field.label.clone(),
            field.required,
            field.kind,
        )
    };
    assert_eq!(
        fields[1..].iter().map(asked).collect::<Vec<_>>(),
        [
            ("here".to_owned(), "Name".to_owned(), true, FieldKind::Text),
            (
                "elsewhere".to_owned(),
                "Address".to_owned(),
                true,
                FieldKind::Text
            ),
        ]
    );
    assert_eq!(fields[2].placeholder.as_deref(), Some("192.168.0.20"));
    assert!(empty.sections[1].collapsed);
    assert_eq!(
        empty.sections[1]
            .fields
            .iter()
            .map(asked)
            .collect::<Vec<_>>(),
        [
            (
                "elsewhere".to_owned(),
                "Name".to_owned(),
                false,
                FieldKind::Text
            ),
            (
                "elsewhere".to_owned(),
                "Access token".to_owned(),
                false,
                FieldKind::Secret
            ),
        ]
    );
    assert_eq!(empty.buttons[0].label, "Add");

    // A device that was found has answered the question.
    let found = form(json!({ "endpoint": "192.168.0.30:9901" }));
    let fields = &found.sections[0].fields;
    assert_eq!(fields[0].value, json!("elsewhere"));
    assert_eq!(fields[2].value, json!("192.168.0.30:9901"));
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

/// Specification 25 §5.2: `Install truST` at a chip whose token is lost opens the form with the tick set, in
/// sight. Catches a chip that forgets its settings by a tick in a closed section, which the user never saw.
#[test]
fn a_chip_that_forgets_everything_says_so_in_sight() {
    let more = |reset: bool| {
        let Op::Rust { payload, .. } = forms::install_again(&ChipInstall {
            chip: "esp32c6".to_owned(),
            port: Some("/dev/ttyACM0".to_owned()),
            reset,
            ..ChipInstall::default()
        }) else {
            panic!("the button opens a form");
        };
        let request: FormRequest = serde_json::from_value(payload).expect("the form's request");
        let mut form = setup_form(RuntimeSetup::Chip, &request, &Site::default());
        let more = form.sections.pop().expect("More settings");
        let tick = more.fields.iter().find(|field| field.id == "reset");
        (more.collapsed, tick.expect("the tick").value.clone())
    };
    assert_eq!(more(true), (false, json!(true)));
    assert_eq!(more(false), (true, json!(false)));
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

/// Specification 25 §5.2 and §5.14: the window offers every kind of thing, also one that the runtime does not
/// have, whose form then says why, and before anything runs. Catches a kind that is missing without a word, and
/// an empty window.
#[test]
fn catalog_from_the_runtime_or_the_library() {
    // No runtime serves a catalog: the tool's own one, before anything runs.
    let dialog = dialog_with(Ok(library()), Vec::new());
    assert_eq!(dialog.groups.len(), GROUPS.len());
    assert_eq!(dialog.catalog_state, None);

    // The running simulator knows less than the tool: the rest stays on offer.
    let own = protocols(&dialog);
    let served = running_simulator_dialog(catalog_of(&["mqtt"], Vec::new()));
    assert_eq!(protocols(&served), own);

    // A runtime that predates the window's words gets them from the tool's own catalog.
    let older = without_words(catalog_of(&["modbus_tcp", "ethercat"], Vec::new()));
    let dialog = running_simulator_dialog(older);
    assert_eq!(words(entry(&dialog, "modbus_tcp")), GROUPS[0].1[0]);

    // One that knows nothing leaves every kind on offer too: its form says why it cannot be used there.
    let empty = running_simulator_dialog(json!({ "schema_version": 4, "protocols": [] }));
    assert_eq!(protocols(&empty), own);

    // Without any device to offer, the window says what helps, and a runtime can still be added.
    let dialog = dialog_with(Err("no catalog".to_owned()), Vec::new());
    assert_eq!(labels(&dialog), Vec::<&str>::new());
    assert_eq!(
        dialog.catalog_state.as_deref(),
        Some("truST cannot tell which devices this runtime can use. Update truST, then try again.")
    );
    assert_eq!(dialog.runtimes.entries.len(), 1);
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
        let id = &payload(entry(dialog, protocol)).1["runtime"];
        id.as_str().expect("the runtime of the form").to_owned()
    };
    let simulating = request(host(RunMode::Simulate, ""));

    let dialog = dialog_for(Ok(library()), vec![managed_cell], &simulating);
    let simulator = simulator(&dialog).to_owned();
    assert_eq!(on(&dialog, "modbus_tcp"), simulator);
    assert_eq!(on(&dialog, "opcua_client"), simulator);
    let cell = on(&dialog, "opcua");
    assert_ne!(cell, simulator);
    assert_eq!(on(&dialog, "mesh"), cell);

    let alone = dialog_for(Ok(library()), Vec::new(), &simulating);
    assert_eq!(
        on(&alone, "opcua"),
        on(&alone, "modbus_tcp"),
        "the project keeps it"
    );
}

/// Specification 25 §5.2: `Add runtime` never asks what the canvas knows already, so that the form in the frame of
/// this computer asks for a name alone. Catches the question where the runtime runs, whose other answer would put it
/// on another computer than the one that the user chose.
#[test]
fn a_runtime_in_the_frame_of_this_computer_needs_only_a_name() {
    let Op::Rust { payload, .. } = slots::add_runtime(&slots::Site::Here, None).op else {
        panic!("it opens a form");
    };
    let request: FormRequest = serde_json::from_value(payload).expect("a request");
    let form = setup_form(RuntimeSetup::Runtime, &request, &Site::default());
    let fields = form.sections.iter().flat_map(|section| &section.fields);
    let fields: Vec<_> = fields
        .map(|field| (field.id.as_str(), field.visible_when.is_none()))
        .collect();
    assert_eq!(fields, [("name", true)]);
    let Op::Rust { action, payload } = &form.buttons[0].op else {
        panic!("it adds the runtime: {:?}", form.buttons[0].op);
    };
    assert_eq!(
        (action.as_str(), &payload["where"]),
        ("runtime.add", &json!("here"))
    );
}
