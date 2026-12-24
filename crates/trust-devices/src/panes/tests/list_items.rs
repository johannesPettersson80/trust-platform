//! The list items that the catalog describes (specification 11; specification 25 §5.9): adding
//! an item gives one that the runtime's configuration parser accepts once it is filled in. Each
//! test fills in the added item, converts the form with `coerce_submission`, and has the runtime
//! check the result with `comm.apply` `validate`, which runs the parser on the patched
//! `runtime.toml` and writes nothing.

use serde_json::{json, Map, Value};
use trust_runtime::control::offline_comm_apply_json;

use super::add::library;
use crate::panes::forms::{
    coerce_change, coerce_submission, connection_form, At, Catalog, CatalogProtocol, FormInputs,
};
use crate::test_project::{runtime_toml, TempFolder};
use crate::view::types::{FieldError, FieldKind, ItemId, ListEditor, RuntimeRef};

fn catalog() -> Catalog {
    Catalog::parse(&library()).expect("the tool's own catalog")
}

fn protocol<'a>(catalog: &'a Catalog, id: &str) -> &'a CatalogProtocol {
    catalog
        .protocol(id)
        .unwrap_or_else(|| panic!("the protocol {id}"))
}

/// The editor of the list `list` in the form that adds a connection of `protocol`.
fn editor(catalog: &Catalog, protocol: &str, list: &str) -> ListEditor {
    let runtime = RuntimeRef {
        id: ItemId("runtime:local".to_owned()),
        name: "Simulator".to_owned(),
    };
    let inputs = FormInputs {
        catalog,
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
        used: "",
        prefill: None,
        connection: None,
    };
    connection_form(protocol, &inputs)
        .expect("the catalog holds the protocol")
        .sections
        .iter()
        .flat_map(|section| &section.fields)
        .find(|field| field.id == list)
        .and_then(|field| field.list.clone())
        .unwrap_or_else(|| panic!("{protocol}.{list} has a list editor"))
}

fn object(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(values) => values,
        other => panic!("values are an object: {other}"),
    }
}

fn refused(field: &str, message: &str) -> Result<Map<String, Value>, Vec<FieldError>> {
    refused_all(&[(field, message)])
}

/// The refusal of several fields at once, so that nobody corrects them one by one.
fn refused_all(fields: &[(&str, &str)]) -> Result<Map<String, Value>, Vec<FieldError>> {
    let error = |(field, message): &(&str, &str)| FieldError {
        field: (*field).to_owned(),
        message: (*message).to_owned(),
    };
    Err(fields.iter().map(error).collect())
}

/// What the runtime says of the parameters `params` of `protocol`: `Ok` when its configuration
/// parser accepts them, else its answer.
fn runtime_validates(protocol: &str, params: &Map<String, Value>) -> Result<(), Value> {
    let project = TempFolder::new("list-items");
    project.write(
        "runtime.toml",
        &runtime_toml("line", "tcp://127.0.0.1:5680", Some("list-token")),
    );
    let answer = offline_comm_apply_json(
        &project.path,
        json!({ "protocol": protocol, "action": "validate", "params": params }),
    )
    .expect("the runtime answers");
    if answer["lifecycle_effect"] == "validate_only" && answer.get("field_errors").is_none() {
        Ok(())
    } else {
        Err(answer)
    }
}

/// `[[runtime.ads_server.clients]]`: `AdsServerClientSection` (`config/parser.rs`) requires
/// `ams_net_id`, and `parse_ads_server_client_source`
/// (`config/parser/validation/runtime/ads_server.rs`) requires one of `source_ip` and
/// `source_cidr`, refuses both, and accepts neither only with `allow_unpinned_clients`.
#[test]
fn allowed_client_item_round_trips_and_the_parser_accepts_it() {
    let catalog = catalog();
    let clients = editor(&catalog, "ads_server", "clients");
    assert!(clients.can_add);
    assert_eq!(clients.item_kind, FieldKind::Object);
    assert_eq!(
        clients.item_template,
        json!({ "ams_net_id": "", "source_ip": "" }),
        "a new client starts with its source IP"
    );
    let shown: Vec<(&str, &str, Vec<&str>)> = clients
        .properties
        .iter()
        .map(|property| {
            let alternatives = property.alternatives.iter().map(String::as_str).collect();
            (property.key.as_str(), property.label.as_str(), alternatives)
        })
        .collect();
    assert_eq!(
        shown,
        [
            ("ams_net_id", "AMS Net ID", vec![]),
            ("source_ip", "IP address", vec!["source_cidr"]),
            ("source_cidr", "Network", vec!["source_ip"]),
        ]
    );
    let ads_server = protocol(&catalog, "ads_server");
    let form = |clients: Value, unpinned: bool| {
        object(
            json!({ "enabled": true, "listen": "127.0.0.1", "insecure_transport": true,
                       "allow_unpinned_clients": unpinned, "clients": clients }),
        )
    };
    let submit =
        |clients: Value, unpinned: bool| coerce_submission(ads_server, &form(clients, unpinned));

    let mut client = clients.item_template.clone();
    assert_eq!(
        submit(json!([client]), false),
        refused_all(&[
            ("clients[0].ams_net_id", "Enter a value for AMS Net ID."),
            ("clients[0].source_ip", "Enter IP address or Network."),
        ])
    );
    client["ams_net_id"] = json!("5.23.91.12.1.1");
    assert_eq!(
        submit(json!([client]), false),
        refused("clients[0].source_ip", "Enter IP address or Network.")
    );
    client["source_ip"] = json!("192.168.10.50");
    let params = submit(json!([client]), false).expect("a filled-in client");
    assert_eq!(params["clients"], json!([client]), "the item round-trips");
    assert_eq!(runtime_validates("ads_server", &params), Ok(()));

    // The alternative: a subnet instead of the address; the empty address is left out.
    let subnet = json!({ "ams_net_id": "5.23.91.12.1.1", "source_ip": "",
                         "source_cidr": "192.168.10.0/24" });
    let params = submit(json!([subnet]), false).expect("a client pinned to a subnet");
    assert_eq!(
        params["clients"],
        json!([{ "ams_net_id": "5.23.91.12.1.1", "source_cidr": "192.168.10.0/24" }])
    );
    assert_eq!(runtime_validates("ads_server", &params), Ok(()));

    // Both, or neither, are refused as the parser refuses them.
    let both = json!({ "ams_net_id": "5.23.91.12.1.1", "source_ip": "192.168.10.50",
                       "source_cidr": "192.168.10.0/24" });
    assert_eq!(
        submit(json!([both]), false),
        refused(
            "clients[0].source_ip",
            "Enter only one of IP address and Network."
        )
    );
    assert!(runtime_validates("ads_server", &form(json!([both]), false)).is_err());
    let neither = json!({ "ams_net_id": "5.23.91.12.1.1" });
    assert!(runtime_validates("ads_server", &form(json!([neither]), false)).is_err());

    // While unpinned clients are allowed, neither is accepted, as the parser accepts it.
    let params = submit(json!([neither]), true).expect("an unpinned client");
    assert_eq!(runtime_validates("ads_server", &params), Ok(()));
}

/// `runtime.cloud.wan.allow_write`: `RuntimeCloudWanAllowRuleSection` (`config/parser.rs`)
/// requires `action` and `target`, and `parse_runtime_cloud_section`
/// (`config/parser/validation/runtime/transport.rs`) refuses an empty one.
#[test]
fn wan_write_rule_item_round_trips_and_the_parser_accepts_it() {
    let catalog = catalog();
    let rules = editor(&catalog, "runtime_cloud", "wan_allow_write");
    assert_eq!(rules.item_kind, FieldKind::Object);
    assert_eq!(rules.item_template, json!({ "action": "", "target": "" }));
    let required: Vec<(&str, bool)> = rules
        .properties
        .iter()
        .map(|property| (property.key.as_str(), property.required))
        .collect();
    assert_eq!(required, [("action", true), ("target", true)]);
    let runtime_cloud = protocol(&catalog, "runtime_cloud");
    let form = |rules: Value| object(json!({ "profile": "dev", "wan_allow_write": rules }));
    let submit = |rules: Value| coerce_submission(runtime_cloud, &form(rules));

    let mut rule = rules.item_template.clone();
    assert_eq!(
        submit(json!([rule])),
        refused_all(&[
            ("wan_allow_write[0].action", "Enter a value for Action."),
            ("wan_allow_write[0].target", "Enter a value for Target."),
        ])
    );
    rule["action"] = json!("cfg_apply");
    assert_eq!(
        submit(json!([rule])),
        refused("wan_allow_write[0].target", "Enter a value for Target.")
    );
    assert!(
        runtime_validates("runtime_cloud", &form(json!([rule]))).is_err(),
        "the parser refuses the empty target too"
    );
    rule["target"] = json!("site-b/line-1");
    let params = submit(json!([rule])).expect("a filled-in rule");
    assert_eq!(
        params["wan_allow_write"],
        json!([rule]),
        "the item round-trips"
    );
    assert_eq!(runtime_validates("runtime_cloud", &params), Ok(()));
}

/// `runtime.cloud.links.transports`: `RuntimeCloudLinkPreferenceRuleSection`
/// (`config/parser.rs`) requires all three, `parse_runtime_cloud_section` refuses an empty source
/// or target, and `RuntimeCloudPreferredTransport::parse` (`config/contracts.rs`) refuses any
/// other transport.
#[test]
fn link_transport_item_round_trips_and_the_parser_accepts_it() {
    let catalog = catalog();
    let transports = editor(&catalog, "runtime_cloud", "link_transports");
    assert_eq!(
        transports.item_template,
        json!({ "source": "", "target": "", "transport": "" })
    );
    let transport = transports
        .properties
        .iter()
        .find(|property| property.key == "transport")
        .expect("the transport property");
    assert_eq!(transport.kind, FieldKind::Choice);
    assert!(transport.required);
    let options: Vec<&str> = transport
        .options
        .iter()
        .map(|option| option.value.as_str())
        .collect();
    assert_eq!(
        options,
        [
            "realtime",
            "zenoh",
            "mesh",
            "mqtt",
            "modbus-tcp",
            "opcua",
            "discovery",
            "web"
        ]
    );
    let runtime_cloud = protocol(&catalog, "runtime_cloud");
    let form = |links: Value| object(json!({ "profile": "dev", "link_transports": links }));
    let submit = |links: Value| coerce_submission(runtime_cloud, &form(links));

    let mut link = transports.item_template.clone();
    assert_eq!(
        submit(json!([link])),
        refused_all(&[
            ("link_transports[0].source", "Enter a value for Source."),
            ("link_transports[0].target", "Enter a value for Target."),
            (
                "link_transports[0].transport",
                "Enter a value for Transport."
            ),
        ])
    );
    link["source"] = json!("line-1");
    link["target"] = json!("line-2");
    assert_eq!(
        submit(json!([link])),
        refused(
            "link_transports[0].transport",
            "Enter a value for Transport."
        )
    );
    link["transport"] = json!("carrier-pigeon");
    assert_eq!(
        submit(json!([link])),
        refused(
            "link_transports[0].transport",
            "Choose one of the listed values for Transport."
        )
    );
    assert!(
        runtime_validates("runtime_cloud", &form(json!([link]))).is_err(),
        "the parser refuses that transport too"
    );
    link["transport"] = json!("zenoh");
    let params = submit(json!([link])).expect("a filled-in link transport");
    assert_eq!(
        params["link_transports"],
        json!([link]),
        "the item round-trips"
    );
    assert_eq!(runtime_validates("runtime_cloud", &params), Ok(()));
}

/// `runtime.realtime.cpu_affinity`: `RealtimeSection::cpu_affinity` (`config/parser.rs`) is a
/// list of unsigned integers, which `LinuxRtConfig::validate` (`host/linux_rt.rs`) requires to
/// be unique.
#[test]
fn cpu_index_item_round_trips_and_the_parser_accepts_it() {
    let catalog = catalog();
    let cpus = editor(&catalog, "realtime_t0", "cpu_affinity");
    assert!(cpus.can_add);
    assert_eq!(cpus.item_kind, FieldKind::Number, "not a text item");
    assert_eq!(cpus.item_template, json!(""), "a new CPU index is empty");
    let realtime = protocol(&catalog, "realtime_t0");
    let form = |cpus: Value| {
        object(
            json!({ "enabled": true, "scheduler": "fifo", "priority": 70,
                       "cpu_affinity": cpus }),
        )
    };
    let submit = |cpus: Value| coerce_submission(realtime, &form(cpus));

    for entry in [
        cpus.item_template.clone(),
        json!("two"),
        json!("-1"),
        json!(2.5),
    ] {
        assert_eq!(
            submit(json!([entry])),
            refused("cpu_affinity", "Enter a whole number of 0 or more."),
            "{entry}"
        );
    }
    assert!(
        runtime_validates("realtime_t0", &form(json!(["2"]))).is_err(),
        "the parser refuses a CPU index as text"
    );
    let params = submit(json!(["2", 3])).expect("filled-in CPU indexes");
    assert_eq!(
        params["cpu_affinity"],
        json!([2, 3]),
        "the items round-trip as numbers"
    );
    assert_eq!(runtime_validates("realtime_t0", &params), Ok(()));
}

/// `[[io.drivers]]` of `can` (specification 11 §6.5): a message is entered as the manual of a device
/// writes it, `0x181`, and its number stands in the file. Catches a form that saves the text, which
/// the driver refuses, one that sends an empty optional number, and an error that does not say which
/// of five values it is about.
#[test]
fn a_can_message_is_entered_as_the_manual_of_a_device_writes_it() {
    let catalog = catalog();
    let messages = editor(&catalog, "can", "receive");
    let property = |key: &str| {
        messages
            .properties
            .iter()
            .find(|property| property.key == key)
            .unwrap_or_else(|| panic!("the property {key}"))
    };
    assert_eq!(property("id").kind, FieldKind::Number);
    assert_eq!(property("id").placeholder.as_deref(), Some("0x181"));
    assert_eq!(property("extended").kind, FieldKind::Boolean);
    assert_eq!(
        messages.item_template["length"], "8",
        "nearly every message"
    );

    let can = protocol(&catalog, "can");
    let submit = |message: &Value| {
        coerce_submission(
            can,
            &object(json!({ "line": "can0", "bitrate": "500000", "receive": [message] })),
        )
    };
    let mut message = messages.item_template.clone();
    assert_eq!(
        submit(&message),
        refused_all(&[
            ("receive[0].id", "Enter a value for Message ID."),
            ("receive[0].address", "Enter a value for First input."),
        ])
    );
    message["id"] = json!("0x181");
    message["address"] = json!("%IB16");
    let params = submit(&message).expect("a filled-in message");
    assert_eq!(
        params["receive"],
        json!([{ "id": 385, "address": "%IB16", "length": 8 }])
    );
    assert_eq!(params["bitrate"], json!(500_000));
    assert_eq!(runtime_validates("can", &params), Ok(()));

    message["extended"] = json!(true);
    message["timeout_ms"] = json!(" 100 ");
    let params = submit(&message).expect("a message with everything");
    assert_eq!(params["receive"][0]["extended"], json!(true));
    assert_eq!(params["receive"][0]["timeout_ms"], json!(100));
    assert_eq!(runtime_validates("can", &params), Ok(()));

    message["length"] = json!("eight");
    assert_eq!(
        submit(&message),
        refused("receive[0].length", "Enter a whole number for Bytes.")
    );
}

/// The bit rates of a CAN bus are a choice whose value is a number in the file. Catches a rate that
/// is saved as text, and one that no bus runs at.
#[test]
fn a_number_with_choices_is_one_of_them() {
    let catalog = catalog();
    let can = protocol(&catalog, "can");
    let submit = |rate: Value| {
        coerce_submission(can, &object(json!({ "line": "can0", "bitrate": rate })))
            .map(|params| params["bitrate"].clone())
    };
    assert_eq!(submit(json!("250000")), Ok(json!(250_000)));
    assert_eq!(submit(json!(1_000_000)), Ok(json!(1_000_000)));
    for rate in [json!("123456"), json!(""), json!("fast")] {
        assert_eq!(
            submit(rate).expect_err("no rate of a bus")[0].message,
            "Choose one of the listed values."
        );
    }
}

/// Specification 25 §5.14: "A value that has no name, as a project from before 23 December 2026 has it, may stay
/// without one when the form changes something else", but a new or changed one needs its name. The page sends an
/// empty text for the name that is not there. Catches a new address that is refused because of old values, and a
/// nameless value that slips in with them.
#[test]
fn a_value_that_has_no_name_may_stay_without_one() {
    let catalog = catalog();
    let modbus = protocol(&catalog, "modbus_tcp");
    let old = json!({ "function": "read_holding_registers", "address": 4, "data_type": "i16", "image_offset": 8 });
    let stored = object(json!({ "address": "192.168.1.50:502", "input_points": [old] }));
    let shown = |register: i32| {
        let mut item = old.clone();
        item["name"] = json!("");
        item["address"] = json!(register);
        item
    };
    let submit = |points: Value| {
        let form = object(json!({ "address": "192.168.1.51:502", "input_points": points }));
        coerce_change(modbus, &form, &stored)
    };
    let params = submit(json!([shown(4)])).expect("only the address is another one");
    assert_eq!(
        Value::Object(params),
        json!({ "address": "192.168.1.51:502", "input_points": [old] })
    );
    for changed in [json!([shown(5)]), json!([shown(4), shown(9)])] {
        let at = changed.as_array().map_or(0, Vec::len) - 1;
        let refused = submit(changed).expect_err("a value without a name");
        let fields: Vec<String> = refused.into_iter().map(|error| error.field).collect();
        assert_eq!(fields, [format!("input_points[{at}].name")]);
    }
}
