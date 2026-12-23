//! What a server publishes and which channels a bus uses (specification 25 §5.4 and §11.2).

use serde_json::json;

use super::bench::{answering, node, Bench};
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
    assert_eq!(view.title, "Choose what to publish");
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

/// Choosing a second channel of a bus keeps the first one, which the program uses.
#[test]
fn choosing_a_channel_keeps_the_others() {
    let bus = "[io]\ndriver = \"ethercat\"\n\n[io.params]\nadapter = \"mock\"\nmodules = [{ model = \"EK1100\", slot = 0 }, { model = \"EL2008\", slot = 1, channels = 8 }]\nselected_channels = [\"ethercat.slot1.channel1\"]\n";
    let channel = |number: usize| {
        let path = format!("ethercat.slot1.channel{number}");
        json!({
            "id": path, "name": format!("Channel {number}"), "path": path, "type": "BOOL",
            "children": [],
        })
    };
    let answer = json!({
        "schema_version": 1, "protocol": "ethercat", "kind": "channels",
        "tree": [{
            "id": "slot1", "name": "EL2008", "path": "ethercat.slot1",
            "children": [channel(1), channel(2)],
        }],
    });
    let mut bench = Bench::new("channels", "", &[("io.toml", bus)], answering(answer));
    let view = bench.choose(&bench.of_connection("ethercat"));
    assert!(node(&view.parts[0].nodes, "EL2008/Channel 1").used);
    let reply = bench.save(&view, json!({ "add": ["ethercat.slot1.channel2"] }));
    assert!(reply.ok, "{reply:?}");
    let io = bench.file("io.toml");
    assert!(io.contains("ethercat.slot1.channel1"), "{io}");
    assert!(io.contains("ethercat.slot1.channel2"), "{io}");
}
