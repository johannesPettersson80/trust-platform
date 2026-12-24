//! The forms (specification 25 §5.3, §5.4, §5.9 and §5.13): their fields, sections and buttons,
//! and what a submitted form saves.

use serde_json::{json, Map, Value};

use super::add::{library, without_words};
use crate::panes::forms::{
    coerce_submission, connection_form, form_id, visible, At, Catalog, EditedConnection,
    FormInputs, FormRequest,
};
use crate::view::types::{
    Action, FieldError, FieldKind, Form, FormField, ItemId, ListEditor, Op, RuntimeRef,
};

fn catalog() -> Catalog {
    Catalog::parse(&library()).expect("the tool's own catalog")
}

fn simulator() -> RuntimeRef {
    RuntimeRef {
        id: ItemId("runtime:local".to_owned()),
        name: "Simulator".to_owned(),
    }
}

/// When the simulator uses what a form adds, as the panel's session says it.
const USED: &str = "The Simulator uses a saved change the next time it starts.";

/// The form of a new connection of `protocol` on the simulator, where somebody can ask the device
/// when `asks`.
fn new_form(catalog: &Catalog, protocol: &str, asks: bool) -> Form {
    let runtime = simulator();
    let inputs = FormInputs {
        catalog,
        runtime: &runtime,
        runtime_choices: std::slice::from_ref(&runtime),
        only_there: false,
        at: At {
            simulator: true,
            system: "linux",
            ..At::default()
        },
        update: None,
        asks,
        used: USED,
        prefill: None,
        connection: None,
    };
    connection_form(protocol, &inputs).expect("the catalog holds the protocol")
}

fn field<'a>(form: &'a Form, id: &str) -> &'a FormField {
    form.sections
        .iter()
        .flat_map(|section| &section.fields)
        .find(|field| field.id == id)
        .unwrap_or_else(|| panic!("a field {id}"))
}

fn list<'a>(form: &'a Form, id: &str) -> &'a ListEditor {
    field(form, id)
        .list
        .as_ref()
        .unwrap_or_else(|| panic!("{id} has a list editor"))
}

/// Specification 25 §5.14: a form offers the ports that the computer has, and the user can type another one.
/// Catches a field that offers nothing, so that the user has to know what `enp3s0` is called, and one that
/// takes only what this computer happens to have now.
#[test]
fn a_port_can_be_chosen_or_typed() {
    let mut library = library();
    let forms = library["protocols"].as_array_mut().expect("the forms");
    let bus = forms.iter_mut().find(|form| form["id"] == "ethercat");
    let fields = bus.expect("EtherCAT")["fields"].as_array_mut();
    let port = fields
        .into_iter()
        .flatten()
        .find(|field| field["id"] == "adapter");
    port.expect("the network port")["suggestions"] =
        json!([{ "value": "enp3s0", "label": "enp3s0 · 192.168.10.5" }]);
    let catalog = Catalog::parse(&library).expect("a catalog");
    let form = new_form(&catalog, "ethercat", true);
    let port = field(&form, "adapter");
    assert_eq!(port.kind, FieldKind::Text, "another one can be typed");
    let offered: Vec<_> = port
        .options
        .iter()
        .map(|option| (option.value.as_str(), option.label.as_str()))
        .collect();
    assert_eq!(offered, [("enp3s0", "enp3s0 · 192.168.10.5")]);
}

fn ids(form: &Form, section: usize) -> Vec<&str> {
    form.sections[section]
        .fields
        .iter()
        .map(|field| field.id.as_str())
        .collect()
}

fn values(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(values) => values,
        other => panic!("values are an object: {other}"),
    }
}

fn errors(fields: &[(&str, &str)]) -> Vec<FieldError> {
    fields
        .iter()
        .map(|(field, message)| FieldError {
            field: (*field).to_owned(),
            message: (*message).to_owned(),
        })
        .collect()
}

fn button_ids(buttons: &[Action]) -> Vec<&str> {
    buttons.iter().map(|button| button.id.as_str()).collect()
}

/// Specification 25 §5.14: a field "that has to be filled in is marked with `*`". Catches a star at every
/// setting that the device needs, also where its value stands there already, so that a form with one question
/// looks like one with four.
#[test]
fn only_what_has_to_be_filled_in_is_marked() {
    let catalog = catalog();
    let marked = |protocol: &str| {
        let form = new_form(&catalog, protocol, true);
        let fields = form.sections.iter().flat_map(|section| &section.fields);
        let marked = fields.filter(|field| field.required_mark.is_some());
        marked.map(|field| field.label.clone()).collect::<Vec<_>>()
    };
    assert_eq!(marked("modbus_tcp"), ["Address"]);
    assert_eq!(marked("simulated"), Vec::<String>::new());
    let form = new_form(&catalog, "modbus_tcp", true);
    let value = list(&form, "input_points").properties.iter();
    let marked: Vec<&str> = value
        .filter(|property| property.required)
        .map(|property| property.label.as_str())
        .collect();
    assert_eq!(
        marked,
        ["Name", "Register"],
        "its kind and its type are chosen already"
    );
}

/// Specification 25 §5.9: "The form of a new device says beside its buttons, before it is added, when the
/// device will be used". What the Simulator leaves out is said above the fields (§5.2) and promised nowhere
/// else. Catches the promise that an OPC UA server runs once the simulator starts.
#[test]
fn a_form_says_what_the_simulator_does_not_run() {
    let catalog = catalog();
    let note = |protocol: &str| new_form(&catalog, protocol, true).note;
    assert_eq!(note("modbus_tcp").as_deref(), Some(USED));
    for service in ["opcua", "ads_server", "mesh", "openot"] {
        assert_eq!(note(service), None, "{service}");
    }
}

#[test]
fn a_form_asks_the_few_and_folds_the_rest() {
    let catalog = catalog();
    let mqtt = new_form(&catalog, "mqtt", true);
    assert_eq!(mqtt.title, "MQTT broker", "as the entry that was chosen");
    assert_eq!(
        mqtt.runtime.as_ref().map(|runtime| runtime.name.as_str()),
        Some("Simulator")
    );
    assert_eq!(
        mqtt.purpose.as_deref(),
        Some("Exchange values with other systems through an MQTT broker.")
    );
    assert_eq!(mqtt.sections.len(), 2);
    assert_eq!(mqtt.sections[0].heading, None);
    assert!(!mqtt.sections[0].collapsed);
    assert_eq!(
        ids(&mqtt, 0),
        [
            "broker",
            "topic_in",
            "topic_out",
            "username",
            "password",
            "tls",
            "tls_ca_path",
            "allow_insecure_remote",
        ]
    );
    assert_eq!(mqtt.sections[1].heading.as_deref(), Some("More settings"));
    assert!(mqtt.sections[1].collapsed);
    assert_eq!(
        ids(&mqtt, 1),
        [
            "client_id",
            "reconnect_ms",
            "keep_alive_s",
            "on_error",
            "tls_client_cert_path",
            "tls_client_key_path",
            "tls_alpn",
            "stale_after_ms",
        ],
        "every other field is there, none is lost"
    );
    let ads_server = new_form(&catalog, "ads_server", true);
    assert_eq!(
        ids(&ads_server, 0),
        ["listen", "clients", "expose", "writes_enabled", "writable"]
    );
    assert_eq!(ads_server.sections[1].fields.len(), 12);
    let loopback = new_form(&catalog, "loopback", true);
    assert_eq!(ids(&loopback, 1), ["scan_period_ms"]);
    // Only the address can be asked of the user. An empty field with an example says so; a value
    // that somebody else chose would be saved unseen.
    let modbus = new_form(&catalog, "modbus_tcp", true);
    assert_eq!(
        ids(&modbus, 0),
        ["address", "unit_id", "input_points", "output_points"]
    );
    let address = field(&modbus, "address");
    assert_eq!(address.value, json!(""));
    assert_eq!(address.placeholder.as_deref(), Some("192.168.0.10"));
    assert_eq!(
        ids(&modbus, 1),
        [
            "timeout_ms",
            "on_error",
            "vendor_name",
            "product_code",
            "revision",
        ],
    );
    assert_eq!(field(&mqtt, "password").kind, FieldKind::Secret);
    assert_eq!(field(&mqtt, "password").value, Value::Null);
}

/// Specification 25 §5.14: "The field of the CA certificate stands under `Encrypt` as soon as that is on", and
/// its help says on which computer the file is. Catches a certificate that is asked for under `More settings`
/// or without encryption, which the driver refuses.
#[test]
fn the_certificate_of_a_broker_is_asked_for_where_the_encryption_is_turned_on() {
    let catalog = catalog();
    let mqtt = catalog.protocol("mqtt").expect("mqtt");
    let form = new_form(&catalog, "mqtt", true);
    let basic = ids(&form, 0);
    let encrypt = basic.iter().position(|id| *id == "tls").expect("Encrypt");
    assert_eq!(basic[encrypt + 1], "tls_ca_path");
    let asked = field(&form, "tls_ca_path");
    assert!(
        asked.help.contains("on the runtime's computer"),
        "{asked:?}"
    );
    let shown = |on: bool| {
        let ca = mqtt.field("tls_ca_path").expect("the CA certificate");
        visible(mqtt, ca, &values(json!({ "tls": on })))
    };
    assert!(shown(true) && !shown(false));
}

#[test]
fn hidden_conditional_fields_are_not_submitted() {
    let catalog = catalog();
    let gpio = catalog.protocol("gpio").expect("gpio");
    let form = new_form(&catalog, "gpio", true);
    let rule = field(&form, "chip")
        .visible_when
        .as_ref()
        .expect("the chip path depends on the backend");
    assert_eq!(
        (rule.field.as_str(), rule.equals.as_str()),
        ("backend", "libgpiod")
    );

    let submitted = |backend: Option<&str>| {
        let mut submitted = values(json!({
            "chip": "/dev/gpiochip9", "sysfs_base": "/sys/class/gpio",
            "inputs": [], "outputs": [],
        }));
        if let Some(backend) = backend {
            submitted.insert("backend".to_owned(), json!(backend));
        }
        submitted
    };
    let sysfs = submitted(Some("sysfs"));
    let chip = gpio.field("chip").expect("chip");
    assert!(!visible(gpio, chip, &sysfs));
    let params = coerce_submission(gpio, &sysfs).expect("valid values");
    assert_eq!(params.get("chip"), None, "a hidden field is not saved");
    assert_eq!(params["sysfs_base"], json!("/sys/class/gpio"));

    let libgpiod = coerce_submission(gpio, &submitted(Some("libgpiod"))).expect("valid values");
    assert_eq!(libgpiod["chip"], json!("/dev/gpiochip9"));
    assert_eq!(libgpiod.get("sysfs_base"), None);

    // Without the backend, its default `libgpiod` decides.
    let default = coerce_submission(gpio, &submitted(None)).expect("valid values");
    assert_eq!(default["chip"], json!("/dev/gpiochip9"));
    assert_eq!(default.get("sysfs_base"), None);
}

#[test]
fn coerce_submission_by_schema_type() {
    let catalog = catalog();
    let modbus = catalog.protocol("modbus_tcp").expect("modbus_tcp");
    let params = coerce_submission(
        modbus,
        &values(json!({
            "address": "10.0.0.9:502", "unit_id": "7", "input_start": 3,
            "timeout_ms": " 250 ", "on_error": "warn", "unknown": "dropped",
        })),
    )
    .expect("valid values");
    assert_eq!(
        Value::Object(params),
        json!({ "address": "10.0.0.9:502", "unit_id": 7, "input_start": 3,
                "timeout_ms": 250, "on_error": "warn" })
    );
    let refused = coerce_submission(
        modbus,
        &values(json!({ "unit_id": "seven", "timeout_ms": 2.5, "on_error": "explode" })),
    );
    assert_eq!(
        refused,
        Err(errors(&[
            ("unit_id", "Enter a whole number."),
            ("timeout_ms", "Enter a whole number."),
            ("on_error", "Choose one of the listed values."),
        ])),
        "invalid input is a field error, never text"
    );

    let mqtt = catalog.protocol("mqtt").expect("mqtt");
    let params = coerce_submission(
        mqtt,
        &values(
            json!({ "tls": "true", "tls_alpn": "[\"h2\"]", "password": null, "client_id": "" }),
        ),
    )
    .expect("valid values");
    assert_eq!(
        Value::Object(params),
        json!({ "tls": true, "tls_alpn": ["h2"], "client_id": "" }),
        "a secret left as null is not sent"
    );
    let refused = coerce_submission(
        mqtt,
        &values(json!({
            "tls": true, "allow_insecure_remote": "yes", "tls_alpn": "h2", "client_id": 5,
        })),
    );
    assert_eq!(
        refused,
        Err(errors(&[
            ("allow_insecure_remote", "Choose one of the listed values."),
            ("client_id", "Enter a text."),
            ("tls_alpn", "This is not a list. Add its entries again."),
        ]))
    );

    let mesh = catalog.protocol("mesh").expect("mesh");
    let params = coerce_submission(mesh, &values(json!({ "connect": "" }))).expect("valid values");
    assert_eq!(
        params["connect"],
        json!([]),
        "an empty list box is an empty list"
    );

    // A list's items are converted to the types that the catalog gives their properties.
    let gpio = catalog.protocol("gpio").expect("gpio");
    assert_eq!(
        coerce_submission(
            gpio,
            &values(json!({
                "inputs": [{ "address": "%IX0.1", "line": "17", "debounce_ms": "x" }],
            }))
        ),
        Err(errors(&[(
            "inputs[0].debounce_ms",
            "Enter a whole number for Ignores bouncing for (ms)."
        )]))
    );
}

/// Specification 11, "Communication form schema": the pin of a line is kept as a number while it holds only
/// digits, as a computer has it, and else as the name that a chip gives it. Catches a chip whose pins nobody can
/// add, because the form wants a number, and a computer that gets the text `"18"`, which it refuses.
#[test]
fn a_pin_is_a_number_on_a_computer_and_a_name_on_a_chip() {
    let catalog = catalog();
    let gpio = catalog.protocol("gpio").expect("gpio");
    let line = |line: Value| {
        let given = json!({ "outputs": [{ "address": "%QX0.0", "line": line }] });
        coerce_submission(gpio, &values(given)).map(|params| params["outputs"].clone())
    };
    let kept = |line: Value| Ok(json!([{ "address": "%QX0.0", "line": line }]));
    assert_eq!(line(json!("18")), kept(json!(18)));
    assert_eq!(line(json!(18)), kept(json!(18)), "one that nobody touched");
    assert_eq!(line(json!(" GPIO18 ")), kept(json!("GPIO18")));
    assert_eq!(line(json!("PD12")), kept(json!("PD12")));
    assert_eq!(
        line(json!("")),
        Err(errors(&[("outputs[0].line", "Enter a value for Pin.")]))
    );
}

/// What the mesh takes from other runtimes is a table of names in `runtime.toml` and a list of its
/// entries in the form, which is saved as the table again (specification 11). Catches the raw text `{}`
/// that the user had to edit, an entry with one side, and a name that is there twice and would take the
/// place of the first one unseen.
#[test]
fn a_table_of_names_is_a_list_of_entries() {
    let runtime = simulator();
    let edited = EditedConnection {
        id: ItemId("endpoint:mesh".to_owned()),
        protocol_name: "truST mesh".to_owned(),
        params: values(json!({ "subscribe": { "PlcB:P1.LampOut": "P1.RemoteLamp" } })),
        params_known: true,
        disabled: false,
    };
    let edit = |catalog: &Catalog| {
        let inputs = FormInputs {
            catalog,
            runtime: &runtime,
            runtime_choices: &[],
            only_there: false,
            at: At::default(),
            update: None,
            asks: true,
            used: USED,
            prefill: None,
            connection: Some(&edited),
        };
        connection_form("mesh", &inputs).expect("a form")
    };
    let current = catalog();
    let mesh = current.protocol("mesh").expect("mesh");
    let form = edit(&current);
    let takes = field(&form, "subscribe");
    assert_eq!(takes.kind, FieldKind::List);
    assert_eq!(
        takes.value,
        json!([{ "from": "PlcB:P1.LampOut", "to": "P1.RemoteLamp" }])
    );
    let editor = list(&form, "subscribe");
    assert_eq!(
        (editor.item_title.as_str(), editor.empty_text.as_str()),
        ("Variable", "No variable yet.")
    );
    let sides: Vec<&str> = editor
        .properties
        .iter()
        .map(|side| side.label.as_str())
        .collect();
    assert_eq!(sides, ["Their variable", "Variable here"]);
    let saved = |entries: Value| coerce_submission(mesh, &values(json!({ "subscribe": entries })));
    let entry = |from: &str, to: &str| json!({ "from": from, "to": to });
    assert_eq!(
        saved(json!([
            entry("PlcB:P1.LampOut", "P1.RemoteLamp"),
            entry("PlcC:Level", "Level")
        ]))
        .map(Value::Object),
        Ok(json!({ "subscribe": { "PlcB:P1.LampOut": "P1.RemoteLamp", "PlcC:Level": "Level" } }))
    );
    assert_eq!(
        saved(json!([])).map(Value::Object),
        Ok(json!({ "subscribe": {} }))
    );
    assert_eq!(
        saved(json!([entry("PlcB:P1.LampOut", "")])),
        Err(errors(&[(
            "subscribe[0].to",
            "Enter a value for Variable here."
        )]))
    );
    assert_eq!(
        saved(json!([entry("PlcB:Level", "A"), entry("PlcB:Level", "B")])),
        Err(errors(&[(
            "subscribe[1].from",
            "This one is in the list already."
        )]))
    );
    // A runtime of an older truST names no sides.
    let mut older = library();
    for protocol in older["protocols"].as_array_mut().expect("protocols") {
        for field in protocol["fields"].as_array_mut().expect("fields") {
            field.as_object_mut().expect("a field").remove("list");
        }
    }
    let form = edit(&Catalog::parse(&older).expect("the catalog of an older runtime"));
    assert_eq!(
        field(&form, "subscribe").value,
        json!([{ "name": "PlcB:P1.LampOut", "value": "P1.RemoteLamp" }])
    );
    let sides = &list(&form, "subscribe").properties;
    assert_eq!(
        (sides[0].label.as_str(), sides[1].label.as_str()),
        ("Name", "Value")
    );
}

/// The options of a field, each with its label.
type Labels = &'static [(&'static str, &'static str)];

/// The option labels: protocol, field, and each option with its label.
const OPTION_LABELS: [(&str, &str, Labels); 6] = [
    (
        "modbus_tcp",
        "on_error",
        &[("fault", "Stop the program"), ("warn", "Warn and go on")],
    ),
    (
        "realtime_t0",
        "scheduler",
        &[
            ("fifo", "FIFO"),
            ("rr", "Round robin"),
            ("other", "Default"),
        ],
    ),
    (
        "openot",
        "source",
        &[("heartbeat", "Heartbeat"), ("st-fb", "ST producer")],
    ),
    (
        "openot",
        "fence_mode",
        &[("fenced", "Fenced"), ("unfenced", "Unfenced")],
    ),
    (
        "runtime_cloud",
        "profile",
        &[("dev", "Development"), ("plant", "Plant"), ("wan", "WAN")],
    ),
    (
        "gpio",
        "backend",
        &[
            ("libgpiod", "The usual one"),
            ("sysfs", "The one of an old Linux"),
        ],
    ),
];

#[test]
fn option_labels_and_item_nouns_come_from_rust() {
    let catalog = catalog();
    for (protocol, id, expected) in OPTION_LABELS {
        let form = new_form(&catalog, protocol, true);
        let shown: Vec<(&str, &str)> = field(&form, id)
            .options
            .iter()
            .map(|option| (option.value.as_str(), option.label.as_str()))
            .collect();
        assert_eq!(shown, expected, "{protocol}.{id}");
    }

    let mesh = new_form(&catalog, "mesh", true);
    let peers = list(&mesh, "connect");
    assert_eq!(
        (
            peers.item_title.as_str(),
            peers.add_label.as_str(),
            peers.empty_text.as_str(),
        ),
        ("Address", "Add", "No address yet.")
    );
    assert!(peers.can_add);
    assert_eq!(peers.item_kind, FieldKind::Text);
    let alpn = list(&new_form(&catalog, "mqtt", true), "tls_alpn").clone();
    assert_eq!(
        (alpn.item_title.as_str(), alpn.add_label.as_str()),
        ("Name", "Add"),
        "the entry of the list is a name"
    );
    let modules = list(&new_form(&catalog, "ethercat", true), "modules").clone();
    assert_eq!(modules.item_kind, FieldKind::Object);
    assert_eq!(
        modules.item_template,
        json!({ "model": "", "channels": "8" })
    );
    let labels: Vec<(&str, &str)> = modules
        .properties
        .iter()
        .map(|property| (property.key.as_str(), property.label.as_str()))
        .collect();
    assert_eq!(labels, [("model", "Terminal"), ("channels", "Channels")]);

    // The words come from the catalog: a runtime's own words win, and a runtime without them
    // gets the tool's own.
    let mut served = library();
    let fields = served["protocols"][0]["fields"].as_array_mut();
    let on_error = fields
        .into_iter()
        .flatten()
        .find(|field| field["id"] == "on_error");
    on_error.expect("the field")["option_labels"]["fault"] = json!("Halt");
    let served = Catalog::parse(&served).expect("the served catalog");
    assert_eq!(
        field(&new_form(&served, "modbus_tcp", true), "on_error").options[0].label,
        "Halt"
    );
    let older = Catalog::parse(&without_words(library())).expect("an older catalog");
    let mut fields = older.protocols[0].fields.iter();
    assert!(fields.all(|field| field.option_labels.is_empty()));
}

#[test]
fn connection_lists_and_invalid_values_keep_their_texts() {
    let catalog = catalog();
    // Without a pattern an OPC UA server publishes every variable (specification 11), which its
    // empty list says.
    assert_eq!(
        list(&new_form(&catalog, "opcua", true), "expose").empty_text,
        "Every variable can be read. Name some to offer only those."
    );

    // An existing connection is the template of another one, and an invalid list says so.
    let runtime = simulator();
    let edited = EditedConnection {
        id: ItemId("endpoint:client".to_owned()),
        protocol_name: "OPC UA client".to_owned(),
        params: values(json!({
            "connections": [{ "name": "line", "endpoint_url": "opc.tcp://a:4840" }],
        })),
        params_known: true,
        disabled: false,
    };
    let inputs = FormInputs {
        catalog: &catalog,
        runtime: &runtime,
        runtime_choices: &[],
        only_there: false,
        at: At {
            simulator: false,
            system: "linux",
            ..At::default()
        },
        update: None,
        asks: true,
        used: USED,
        prefill: None,
        connection: Some(&edited),
    };
    let form = connection_form("opcua_client", &inputs).expect("a form");
    let connections = list(&form, "connections");
    assert!(connections.can_add);
    let endpoint = connections
        .properties
        .iter()
        .find(|property| property.key == "endpoint_url")
        .expect("the endpoint's property");
    assert_eq!(endpoint.label, "Endpoint Url");
    let mut broken = edited.clone();
    broken.params = values(json!({ "connections": "not a list" }));
    let inputs = FormInputs {
        connection: Some(&broken),
        ..inputs
    };
    let form = connection_form("opcua_client", &inputs).expect("a form");
    assert_eq!(
        field(&form, "connections").error.as_deref(),
        Some("What is stored here is not a list. Add its entries again.")
    );
    let unknown = connection_form("mystery", &inputs);
    assert_eq!(
        unknown,
        Err(
            "This runtime does not know this kind of device. Update truST there, then try again."
                .to_owned()
        )
    );
}

/// Specification 25 §5.14: a device whose file names no values exchanges all inputs and outputs of the program,
/// and its form says so. A change of its address leaves it that way; the first value that the user adds makes a
/// list, and its last one taken out again leaves an empty one. Catches a new address that ends every exchange,
/// or is refused with "the device has no value to read or write".
#[test]
fn a_device_that_exchanges_everything_goes_on_with_it() {
    let catalog = catalog();
    let runtime = simulator();
    let edited = EditedConnection {
        id: ItemId("endpoint:modbus".to_owned()),
        protocol_name: "Modbus TCP".to_owned(),
        params: values(json!({ "address": "10.0.0.9:502", "output_points": [] })),
        params_known: true,
        disabled: false,
    };
    let inputs = FormInputs {
        catalog: &catalog,
        runtime: &runtime,
        runtime_choices: &[],
        only_there: false,
        at: At::default(),
        update: None,
        asks: true,
        used: USED,
        prefill: None,
        connection: Some(&edited),
    };
    let form = connection_form("modbus_tcp", &inputs).expect("a form");
    let (reads, writes) = (field(&form, "input_points"), field(&form, "output_points"));
    assert_eq!((&reads.value, &writes.value), (&Value::Null, &json!([])));
    let reads = list(&form, "input_points");
    assert_eq!(
        (reads.absent_text.as_deref(), reads.empty_text.as_str()),
        (Some("All inputs of the program"), "Nothing")
    );
    assert_eq!(list(&form, "output_points").absent_text, None);

    let modbus = catalog.protocol("modbus_tcp").expect("modbus_tcp");
    let saved = |inputs: Value| {
        let sent = json!({
            "address": "10.0.0.10:502", "input_points": inputs, "output_points": [],
        });
        Value::Object(coerce_submission(modbus, &values(sent)).expect("a form that can be saved"))
    };
    assert_eq!(
        saved(Value::Null),
        json!({ "address": "10.0.0.10:502", "output_points": [] })
    );
    assert_eq!(saved(json!([]))["input_points"], json!([]));

    let new = new_form(&catalog, "modbus_tcp", true);
    assert_eq!(field(&new, "input_points").value, json!([]));
    assert_eq!(list(&new, "input_points").absent_text, None);
}

#[test]
fn form_buttons_follow_the_catalog_and_the_runtime() {
    let catalog = catalog();
    let add = new_form(&catalog, "modbus_tcp", false);
    assert_eq!(button_ids(&add.buttons), ["save", "cancel", "test"]);
    let test = &add.buttons[2];
    assert!(!test.enabled);
    assert_eq!(
        test.reason.as_deref(),
        Some("The runtime tests it from where it runs, and it does not answer now.")
    );
    assert!(new_form(&catalog, "modbus_tcp", true)
        .buttons
        .iter()
        .all(|button| button.enabled));
    assert_eq!(
        button_ids(&new_form(&catalog, "ethercat", true).buttons),
        ["save", "cancel"],
        "no Test without one in the catalog"
    );

    let runtime = simulator();
    let mut edited = EditedConnection {
        id: ItemId("endpoint:modbus".to_owned()),
        protocol_name: "Modbus TCP".to_owned(),
        params: values(json!({ "address": "10.0.0.9:502" })),
        params_known: true,
        disabled: false,
    };
    let edit = |edited: &EditedConnection| {
        let inputs = FormInputs {
            catalog: &catalog,
            runtime: &runtime,
            runtime_choices: &[],
            only_there: false,
            at: At {
                simulator: false,
                system: "linux",
                ..At::default()
            },
            update: None,
            asks: true,
            used: USED,
            prefill: None,
            connection: Some(edited),
        };
        connection_form("modbus_tcp", &inputs).expect("a form")
    };
    let form = edit(&edited);
    assert_eq!(form.title, "Modbus TCP");
    assert_eq!(field(&form, "address").value, json!("10.0.0.9:502"));
    assert_eq!(
        button_ids(&form.buttons),
        ["save", "cancel", "test", "disable", "remove"]
    );
    let remove = &form.buttons[4];
    let confirm = remove.confirm.as_ref().expect("Remove asks first");
    assert_eq!(
        (
            confirm.text.as_str(),
            confirm.confirm.as_str(),
            confirm.cancel.as_str()
        ),
        (
            "Remove it from the project? Its settings are deleted from the project's files.",
            "Remove from the project",
            "Cancel"
        )
    );
    let Op::Rust { action, payload } = &remove.op else {
        panic!("Remove is a Rust action");
    };
    assert_eq!(action, "connection.remove");
    assert_eq!(payload["connection"], json!("endpoint:modbus"));

    edited.disabled = true;
    let form = edit(&edited);
    assert_eq!(
        button_ids(&form.buttons),
        ["enable", "cancel", "test", "remove"]
    );
    assert_eq!(form.buttons[0].label, "Turn on");
    assert_eq!(
        form.note.as_deref(),
        Some(
            "This connection is turned off. Its settings are kept, and the runtime leaves it out."
        )
    );
}

#[test]
fn form_identity_follows_protocol_runtime_and_prefill() {
    let request = |prefill: Value| FormRequest {
        protocol: Some("modbus_tcp".to_owned()),
        runtime: Some("runtime:local".to_owned()),
        prefill: Some(values(prefill)),
        ..FormRequest::default()
    };
    let plain = form_id(&request(json!({})));
    assert_eq!(plain, "modbus_tcp@runtime:local");
    let first = form_id(&request(json!({ "unit_id": 1, "address": "10.0.0.9:502" })));
    let same = form_id(&request(json!({ "address": "10.0.0.9:502", "unit_id": 1 })));
    let other = form_id(&request(
        json!({ "address": "10.0.0.10:502", "unit_id": 1 }),
    ));
    assert_eq!(
        first, same,
        "the identity does not depend on the order of the values"
    );
    assert_ne!(first, other);
    assert!(first.starts_with("modbus_tcp@runtime:local~"));
}

/// Specification 25 §5.4: a server or a controller is added by its address, which leads to its
/// variables. A form with the server's settings alone saves a client that the runtime refuses,
/// because a server without a variable has nothing to do.
#[test]
fn a_server_is_added_by_its_address() {
    let catalog = catalog();
    for (protocol, example) in [
        ("opcua_client", "192.168.0.10:4840"),
        ("ads", "192.168.0.10"),
    ] {
        let form = new_form(&catalog, protocol, true);
        assert_eq!(ids(&form, 0), ["address"], "{protocol}");
        // Only a TwinCAT controller has a second name in its network, which it tells itself.
        let more: Vec<_> = form.sections[1..]
            .iter()
            .map(|section| (section.heading.as_deref(), section.collapsed))
            .collect();
        if protocol == "ads" {
            assert_eq!(more, [(Some("More settings"), true)]);
            let net_id = field(&form, "ams_net_id");
            assert_eq!(net_id.label, "AMS Net ID");
            assert!(!net_id.required);
        } else {
            assert!(more.is_empty(), "{more:?}");
        }
        let address = field(&form, "address");
        assert!(address.required, "{protocol}");
        assert_eq!(address.placeholder.as_deref(), Some(example), "{protocol}");
        assert_eq!(
            button_ids(&form.buttons),
            ["choose_variables", "cancel"],
            "{protocol}"
        );
        let choose = &form.buttons[0];
        assert_eq!(choose.label, "Choose variables", "{protocol}");
        let Op::Rust { action, payload } = &choose.op else {
            panic!("the engine asks the server");
        };
        assert_eq!(action, "browse.server");
        assert_eq!(payload["protocol"], json!(protocol));

        let nobody = new_form(&catalog, protocol, false);
        assert!(!nobody.buttons[0].enabled && nobody.buttons[0].reason.is_some());
    }
}
