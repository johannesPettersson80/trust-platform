//! What a server publishes and which channels a bus uses (specification 25 §5.4 and §11.2).

use serde_json::json;

use super::bench::{answering, channels_of, node, Bench};
use crate::fake_runtime::Script;

const SERVER: &str = r#"
[runtime.opcua]
enabled = true
listen = "127.0.0.1:4840"
endpoint_path = "/"
namespace_uri = "urn:trust:line"
publish_interval_ms = 250
max_nodes = 128
expose = ["Tank*", "Mode"]
allow_anonymous = true
security_policy = "none"
security_mode = "none"
"#;
const GLOBALS: &str = "CONFIGURATION Conf\nVAR_GLOBAL\n    TankLevel : REAL;\n    Mode : INT;\n    Speed : REAL;\nEND_VAR\nTASK Fast (INTERVAL := T#100ms, PRIORITY := 1);\nPROGRAM P1 WITH Fast : Main;\nEND_CONFIGURATION\n";

/// Specification 25 §5.4: the program's own variables are read from the project, where the user
/// writes them, so the choice works before anything runs. A name that a pattern publishes is
/// ticked and says which pattern it is, since unticking it here would do nothing.
#[test]
fn the_programs_variables_come_from_the_project() {
    let mut bench = Bench::new(
        "publish",
        SERVER,
        &[("src/config.st", GLOBALS)],
        Script::running(),
    );
    let view = bench.choose(&bench.of_connection("opcua"));
    assert_eq!(view.title, "Choose variables");
    let save = view.save.as_ref().expect("a choice that can be saved");
    assert_eq!(save.note, None, "what is said of a bus belongs to a bus");
    assert!(
        bench.questions().is_empty(),
        "the project knows its own variables"
    );
    let level = node(&view.parts[0].nodes, "TankLevel");
    assert_eq!((level.used, level.selectable), (true, false));
    assert_eq!(
        level.reason.as_deref(),
        Some("Published by Tank*, which you change in the settings.")
    );
    let mode = node(&view.parts[0].nodes, "Mode");
    assert_eq!((mode.used, mode.selectable), (true, true));

    let reply = bench.save(&view, json!({ "add": ["Speed"], "remove": ["Mode"] }));

    assert!(reply.ok, "{reply:?}");
    let settings = bench.file("runtime.toml");
    assert!(
        settings.contains("expose = [\"Tank*\", \"Speed\"]"),
        "{settings}"
    );
}

/// §5.4: "Without a tick an ADS server publishes nothing, and an OPC UA server every variable", so only
/// saving an OPC UA server without a tick asks. Catches a server that opens up when its last variable is
/// taken away, and a question where nothing can be read.
#[test]
fn the_last_tick_of_an_opcua_server_asks_and_of_an_ads_server_not() {
    let last = json!({ "remove": ["Mode"] });
    let one = SERVER.replace("\"Tank*\", ", "");
    let globals = [("src/config.st", GLOBALS)];
    let mut bench = Bench::new("last-opcua", &one, &globals, Script::running());
    let view = bench.choose(&bench.of_connection("opcua"));
    let asked = bench.save(&view, last.clone());
    assert!(!asked.ok, "{asked:?}");
    let question = asked.notice.as_ref().expect("a question");
    assert_eq!(
        question.text,
        "Nothing is chosen, so whoever may connect reads every variable of the program."
    );
    assert_eq!(question.actions[0].label, "Allow all variables");
    assert!(bench.file("runtime.toml").contains("expose = [\"Mode\"]"));
    let saved = bench.agree(&asked, &last);
    assert!(saved.ok, "{saved:?}");
    assert!(bench.file("runtime.toml").contains("expose = []"));

    let ads = "\n[runtime.ads_server]\nenabled = true\nlisten = \"127.0.0.1\"\ninsecure_transport = true\n\
         allow_unpinned_clients = true\nallow_clients = [\"127.0.0.1.1.100\"]\nexpose = [\"Mode\"]\n";
    let mut bench = Bench::new("last-ads", ads, &globals, Script::running());
    let view = bench.choose(&bench.of_connection("ads_server"));
    let saved = bench.save(&view, last);
    assert!(saved.ok, "{saved:?}");
    assert!(bench.file("runtime.toml").contains("expose = []"));
}

/// Choosing a second channel of a bus keeps the first one, which the program uses, and the window calls the
/// terminal and its channels as they are printed on it (§5.4). Catches a path of the settings file before the
/// user, and two terminals of one kind that nobody can tell apart.
#[test]
fn choosing_a_channel_keeps_the_others() {
    let bus = "[io]\ndriver = \"ethercat\"\n\n[io.params]\nadapter = \"mock\"\n\
         modules = [{ model = \"EK1100\" }, { model = \"EL2008\" }, { model = \"EL2008\" }]\n\
         selected_channels = [\"ethercat.slot1.channel0\"]\n";
    let answer = channels_of(&[("EL2008", 8), ("EL2008", 8)]);
    let mut bench = Bench::new("channels", "", &[("io.toml", bus)], answering(answer));
    let view = bench.choose(&bench.of_connection("ethercat"));
    let nodes = &view.parts[0].nodes;
    let names: Vec<&str> = nodes.iter().map(|node| node.name.as_str()).collect();
    assert_eq!(names, ["EL2008 · place 1", "EL2008 · place 2"]);
    assert!(node(nodes, "EL2008 · place 1/Channel 1").used);
    let third = node(nodes, "EL2008 · place 2/Channel 3");
    assert!(!third.used);
    assert_eq!(
        third.select_label.as_deref(),
        Some("Use Channel 3 of EL2008 at place 2")
    );
    let reply = bench.save(&view, json!({ "add": [third.key] }));
    assert!(reply.ok, "{reply:?}");
    let said = reply.notice.expect("what was saved");
    assert_eq!(said.text, "Added Channel 3 of EL2008 at place 2.");
    let io = bench.file("io.toml");
    assert!(io.contains("ethercat.slot1.channel0"), "{io}");
    assert!(io.contains("ethercat.slot2.channel2"), "{io}");
}

/// §5.4: a channel that the program has a variable for "keeps that one and gets no second one, and the window names
/// it", ticked or not, and a coupler, which has no channel, is no part of the choice. Catches a second variable at the
/// lamp's output, a window that hides what the program calls the channel, and an empty group.
#[test]
fn a_channel_says_what_the_program_calls_it() {
    let bus = "[io]\ndriver = \"ethercat\"\n\n[io.params]\nadapter = \"mock\"\n\
         modules = [{ model = \"EK1100\" }, { model = \"EL2008\" }]\nselected_channels = []\n";
    let mut answer = channels_of(&[("EL2008", 8)]);
    let coupler = json!({
        "id": "ethercat:module:slot0", "name": "EK1100 (slot 0)", "path": "ethercat.slot0",
        "type": "field_slave", "children": [],
    });
    let tree = answer["tree"].as_array_mut().expect("the terminals");
    tree.insert(0, coupler);
    let mut bench = Bench::new("own-name", "", &[("io.toml", bus)], answering(answer));
    let program =
        "PROGRAM Main\nVAR\n    Lamp AT %QX0.0 : BOOL;\nEND_VAR\nLamp := TRUE;\nEND_PROGRAM\n";
    bench.project.write("src/main.st", program);
    let both = json!(["ethercat.slot1.channel0", "ethercat.slot1.channel1"]);
    let view = bench.choose(&bench.of_connection("ethercat"));
    assert_eq!(view.subtitle, "EtherCAT bus");
    let nodes = &view.parts[0].nodes;
    let names: Vec<&str> = nodes.iter().map(|node| node.name.as_str()).collect();
    assert_eq!(names, ["EL2008 · place 1"]);
    let lamp = node(nodes, "EL2008 · place 1/Channel 1");
    assert_eq!((lamp.used, lamp.variable.as_deref()), (false, Some("Lamp")));
    assert_eq!(node(nodes, "EL2008 · place 1/Channel 2").variable, None);

    let reply = bench.save(&view, json!({ "add": both }));

    assert!(reply.ok, "{reply:?}");
    let declared = bench.file("src/generated/io_devices.st");
    assert!(!declared.contains("%QX0.0"), "{declared}");
    bench.look();
    let view = bench.choose(&bench.of_connection("ethercat"));
    let nodes = &view.parts[0].nodes;
    let lamp = node(nodes, "EL2008 · place 1/Channel 1");
    assert_eq!((lamp.used, lamp.variable.as_deref()), (true, Some("Lamp")));
    let second = node(nodes, "EL2008 · place 1/Channel 2");
    assert_eq!(second.variable.as_deref(), Some("EL2008_1_Channel_2"));
}

/// §5.4: "A variable that the program still uses stays declared when it is unticked, and the window says so."
/// Catches a program that no longer builds after a tick, and an input that keeps its last value without a word.
#[test]
fn a_channel_that_the_program_uses_stays_declared_and_says_so() {
    let bus = "[io]\ndriver = \"ethercat\"\n\n[io.params]\nadapter = \"mock\"\n\
         modules = [{ model = \"EK1100\" }, { model = \"EL1008\" }]\nselected_channels = []\n";
    let answer = channels_of(&[("EL1008", 8)]);
    let mut bench = Bench::new("still-used", "", &[("io.toml", bus)], answering(answer));
    let both = json!(["ethercat.slot1.channel0", "ethercat.slot1.channel1"]);
    let view = bench.choose(&bench.of_connection("ethercat"));
    let added = bench.save(&view, json!({ "add": both }));
    assert!(added.ok, "{added:?}");
    bench.project.write(
        "src/main.st",
        "PROGRAM Main\nVAR_EXTERNAL\n    EL1008_1_Channel_1 : BOOL;\nEND_VAR\nVAR\n    ready : BOOL;\nEND_VAR\n\
         ready := EL1008_1_Channel_1;\nEND_PROGRAM\n",
    );
    bench.look();
    let view = bench.choose(&bench.of_connection("ethercat"));

    let removed = bench.save(&view, json!({ "remove": both }));

    assert!(removed.ok, "{removed:?}");
    let said = removed.notice.expect("what was saved");
    assert_eq!(
        said.text,
        "Removed Channel 1 of EL1008 at place 1 and Channel 2 of EL1008 at place 1."
    );
    let detail = said.detail.expect("what stays");
    assert!(
        detail.starts_with(&crate::texts::browse::still_used(&[
            "EL1008_1_Channel_1".to_owned()
        ])),
        "{detail}"
    );
}
