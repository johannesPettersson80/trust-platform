//! Specification 25 §12.6: the settings that name a variable of the program, and only those.

use super::super::key_path::read;
use super::{
    ads_toml, io_toml, opcua_client_toml, runtime_toml, simulation_toml, trust_toml, NameRule,
    ProgramName,
};
use crate::config_documents::key_path::Entries;

/// The names that `names_of` reads in `text`, each as its text and rule; each one's bytes must
/// hold its text.
fn names(names_of: fn(&Entries) -> Vec<ProgramName>, text: &str) -> Vec<(String, NameRule)> {
    names_of(&read(text, 0).1)
        .into_iter()
        .map(|name| {
            assert_eq!(&text[name.bytes.clone()], name.text, "{name:?}");
            (name.text, name.rule)
        })
        .collect()
}

fn named(text: &str, rule: NameRule) -> (String, NameRule) {
    (text.to_owned(), rule)
}

/// The mesh's `publish` names a path with each text of its list, and its `subscribe` names a
/// variable with each value, whose key, before it, is the other runtime's. Catches a `subscribe`
/// key read as a name of this program, a text of another setting read as one, and a text with an
/// escape, whose bytes are not its text.
#[test]
fn runtime_toml_names_the_meshs_published_and_subscribing_variables() {
    let text = "[runtime.mesh]\nlisten = \"0.0.0.0:5200\"\n\
                publish = [\"Status.RunState\", 'Main.Levels[2]', \"Te\\u006DpA\"]\n\n\
                [runtime.mesh.subscribe]\n\"Plant-1:TempA\" = \"RemoteTemp\"\n";
    assert_eq!(
        names(runtime_toml, text),
        vec![
            named("Status.RunState", NameRule::Path),
            named("Main.Levels[2]", NameRule::Path),
            named("RemoteTemp", NameRule::Variable),
        ]
    );
    let inline = "[runtime.mesh]\nsubscribe = { \"Plant-1:TempA\" = \"Main.Tank.Level\" }\n";
    assert_eq!(
        names(runtime_toml, inline),
        vec![named("Main.Tank.Level", NameRule::Variable)]
    );
}

/// An HMI write rule's `path` names a point, without the spaces around it, which the runtime
/// ignores, and the part before a closing `.*` names what the rule covers below it; a `path` with a
/// `:` names another runtime's value and nothing here. An alert's `variable` names a recorded
/// value, without its spaces, and `producer_instance` and each text of `producer_instances` name an
/// OpenOT producer as written. Catches a name read with its spaces or its `.*`, whose bytes then
/// hold more than the variable's name, a peer's path read as this program's, and an alert's `name`
/// or `hook`, or a write rule's `role`, read as a name.
#[test]
fn runtime_toml_names_the_write_rules_alerts_and_producers() {
    let text = "[[runtime.web.hmi.write]]\npath = \" Loop.Setpoint \"\nrole = \"operator\"\n\n\
                [[runtime.web.hmi.write]]\npath = \"Loop.Tuning.*\"\nrole = \"engineer\"\n\n\
                [[runtime.web.hmi.write]]\npath = \"Plant-1:Main.Speed\"\nrole = \"operator\"\n\n\
                [[runtime.observability.alerts]]\nname = \"Main.Temp\"\nvariable = \" Main.Temp\"\n\
                above = 80.0\nhook = \"Main.Hook\"\n\n\
                [runtime.openot]\nproducer_instance = \"Main.Producer\"\n\
                producer_instances = [\"Main.First\", \"Line.Second\"]\n";
    assert_eq!(
        names(runtime_toml, text),
        vec![
            named("Loop.Setpoint", NameRule::HmiPoint),
            named("Loop.Tuning", NameRule::HmiBelow),
            named("Main.Temp", NameRule::Alert),
            named("Main.Producer", NameRule::Producer),
            named("Main.First", NameRule::Producer),
            named("Line.Second", NameRule::Producer),
        ]
    );
}

/// A `tag` names an instance's variable in the mappings of the MQTT driver, under either of its
/// names, in the single-driver form and in a `[[io.drivers]]` entry, written as sections or
/// inline; a `tag` in another driver's settings names nothing. Catches a `tag` read without asking
/// which driver its entry names, and an entry's driver read from the entry before it.
#[test]
fn io_toml_names_the_mqtt_drivers_tags() {
    let single = "[io]\ndriver = \"mqtt\"\n\n[io.params]\nbroker = \"127.0.0.1:1883\"\n\n\
                  [[io.params.mappings]]\ntag = \"MainInstance.Green\"\n\
                  topic = \"traffic/green\"\n";
    assert_eq!(
        names(io_toml, single),
        vec![named("MainInstance.Green", NameRule::InstanceVariable)]
    );
    let drivers = "[[io.drivers]]\nname = \"modbus-tcp\"\n\
                   params = { mappings = [{ tag = \"Main.NotAName\" }] }\n\n\
                   [[io.drivers]]\nname = \"mqtt-tcp\"\n\
                   params = { mappings = [{ tag = \"Main.Speed\", topic = \"t\" }] }\n";
    assert_eq!(
        names(io_toml, drivers),
        vec![named("Main.Speed", NameRule::InstanceVariable)]
    );
    let other = "[io]\ndriver = \"modbus-tcp\"\n\n[[io.params.mappings]]\ntag = \"Main.Speed\"\n";
    assert_eq!(names(io_toml, other), vec![]);
}

/// A point's `var` names a global, which the OPC UA client also writes with `global.`; its
/// `node_id` and an ADS point's `symbol` name the other side's variable. Catches the other side's
/// name read as one of this program.
#[test]
fn a_clients_points_name_their_global_with_var() {
    let opcua = "[[connections]]\nname = \"line1\"\n\n[[connections.points]]\n\
                 var = \"conveyor_speed\"\nnode_id = \"ns=2;s=MAIN.conveyor_speed\"\n";
    assert_eq!(
        names(opcua_client_toml, opcua),
        vec![named("conveyor_speed", NameRule::PrefixedGlobal)]
    );
    let ads = "[[connections]]\nname = \"line1\"\n\n[[connections.points]]\n\
               symbol = \"MAIN.Temperature\"\nvar = \"line1_temp\"\n";
    assert_eq!(
        names(ads_toml, ads),
        vec![named("line1_temp", NameRule::Global)]
    );
}

/// A plant's `command_sources` and `feedback_targets` name a variable with each text that is no
/// address and no `pid:` target, and a feedback target's `pid:` names the controller after it,
/// without the prefix (specification 46 §13.1, §13.2). Catches an address, also after spaces,
/// read as a name; a `pid:` command source, which the runtime refuses, read; the prefix kept in
/// the controller's name; a text that the runtime's parser refuses, an array element or a name
/// with a space, read; another setting's text, the plant's `id`, read; and a text with an escape,
/// whose bytes are not its text.
#[test]
fn simulation_toml_names_the_plants_signals() {
    let text = "[[plants]]\nid = \"Main.Tank\"\nmodel = \"first_order\"\n\
                command_sources = [\"Main.Command\", \" %QL0\", \"pid:Main.TIC101\", \
                \"Main.Levels[1]\"]\n\
                feedback_targets = [\"GVL_IO.lrLevel\", \"pid:Line1.TIC101\", \"%IL0\", \
                \"Main. Level\", \"Main.\\u004Cevel\"]\n";
    assert_eq!(
        names(simulation_toml, text),
        vec![
            named("Main.Command", NameRule::PlantValue),
            named("GVL_IO.lrLevel", NameRule::PlantValue),
            named("Line1.TIC101", NameRule::PlantController),
        ]
    );
}

/// `trust.toml`: each text of a service's `writes`, with the service's name, in the order of the
/// file (specification 48 RU-63); no other setting of a service, and no `writes` outside a
/// `[services.<name>]`. Catches a text of another setting read as a name, a service's name lost,
/// which telling a variable that two services give needs, and a text with an escape, whose bytes
/// are not its text.
#[test]
fn trust_toml_names_each_text_of_a_services_writes() {
    let text = "writes = [\"Main.top\"]\n\n\
                [services.recipe]\npackage = \"recipe-service\"\nheartbeat = \"500ms\"\n\
                writes = [\"Recipe.target\", 'Line.speed', \"Te\\u006DpA\"]\n\
                credentials = \"secrets/recipe.token\"\n\n\
                [services.dosing]\nwrites = [\"Recipe.target\"]\n\
                endpoint = \"tcp://127.0.0.1:47800\"\n";
    let found: Vec<(String, NameRule, Option<String>)> = trust_toml(&read(text, 0).1)
        .into_iter()
        .map(|name| {
            assert_eq!(&text[name.bytes.clone()], name.text, "{name:?}");
            (name.text, name.rule, name.service)
        })
        .collect();
    let write = |text: &str, service: &str| {
        (
            text.to_owned(),
            NameRule::ServiceWrite,
            Some(service.to_owned()),
        )
    };
    assert_eq!(
        found,
        vec![
            write("Recipe.target", "recipe"),
            write("Line.speed", "recipe"),
            write("Recipe.target", "dosing"),
        ]
    );
}

/// `trust.toml`'s writes come in the order in which the build reads them: the services in the order
/// in which the file first names each, here `first` by its heartbeat, and each service's `writes` in
/// its order (specification 48 RU-63). Catches `second`'s write, which the file writes before
/// `first`'s, read first, so that `first`'s would be taken for the later one.
#[test]
fn trust_toml_reads_the_services_in_the_order_that_the_file_first_names_them() {
    let text = "services.first.heartbeat = \"500ms\"\n\
                services.second.writes = [\"Main.target\"]\n\
                services.first.writes = [\"Main.target\", \"Main.speed\"]\n";
    let found: Vec<(String, Option<String>)> = trust_toml(&read(text, 0).1)
        .into_iter()
        .map(|name| (name.text, name.service))
        .collect();
    let write = |text: &str, service: &str| (text.to_owned(), Some(service.to_owned()));
    assert_eq!(
        found,
        vec![
            write("Main.target", "first"),
            write("Main.speed", "first"),
            write("Main.target", "second"),
        ]
    );
}
