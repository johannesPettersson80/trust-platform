//! What a saved device does beyond itself, on the files of a real project (specification 25 §5.3, §5.4,
//! §5.9 and §5.14): the devices of a client that is turned on with it, the Modbus devices that get its new
//! values too, and the variables that truST declares for the program.

use serde_json::{json, Value};

use crate::browse::tests::bench::{answering, channels_of, node, Bench};
use crate::fake_runtime::Script;
use crate::texts::connections::goes_to_others_too;
use crate::view::types::{ActReply, Action, Confirm, Tone};

/// Two PLCs behind the S7 client, which is turned off.
const S7: &str = r#"[[connections]]
name = "Oven"
host = "192.168.1.30"
slot = 1

[[connections.points]]
var = "oven_speed"
address = "DB10.DBD4"
type = "REAL"

[[connections]]
name = "Press"
host = "192.168.1.31"
slot = 1

[[connections.points]]
var = "press_speed"
address = "DB10.DBD4"
type = "REAL"
"#;
const S7_OFF: &str = "\n[runtime.s7]\nenabled = false\n";

/// A Modbus device of an older project: its file names no values, so it exchanges all of them.
const WHOLE: &str =
    "[[io.drivers]]\nname = \"modbus-tcp\"\n[io.drivers.params]\naddress = \"192.168.1.50:502\"\nunit_id = 1\n";

/// A coupler and a terminal with eight inputs, of which the program uses the first.
const BUS: &str = "[[io.drivers]]\nname = \"ethercat\"\n[io.drivers.params]\nadapter = \"mock\"\n\
     modules = [{ model = \"EK1100\", slot = 0 }, { model = \"EL1008\", slot = 1, channels = 8 }]\n\
     selected_channels = [\"ethercat.slot1.channel0\"]\n";

/// The question of `reply`, which has saved nothing.
fn question(reply: &ActReply) -> (&str, &str) {
    assert!(!reply.ok && !reply.close_pane, "{reply:?}");
    let notice = reply.notice.as_ref().expect("a question");
    assert_eq!(notice.tone, Tone::Warning);
    (notice.text.as_str(), notice.actions[0].label.as_str())
}

/// What a new Siemens PLC is filled in with.
fn mixer() -> Value {
    json!({
        "name": "Mixer", "host": "192.168.1.32", "slot": 1,
        "points": [{ "var": "mixer_speed", "address": "DB1.DBD0", "type": "REAL", "access": "read" }],
    })
}

/// §5.3: "Adding a device to a client that is turned off … turns the others on too, and so it asks first".
/// Catches a new device that connects two others nobody spoke of, one that stays off with them without a
/// word, and a question that saves before it is answered.
#[test]
fn a_device_of_a_client_that_is_off_asks_before_it_turns_the_others_on() {
    let mut bench = Bench::new("client-off", S7_OFF, &[("s7.toml", S7)], Script::running());
    let form = bench.form("s7", None);

    let asked = bench.submit(&form, "save", &mixer());

    assert_eq!(
        question(&asked),
        (
            "This turns on all Siemens S7 devices of the runtime line: Oven and Press.",
            "Turn on all"
        )
    );
    assert_eq!(bench.file("s7.toml"), S7);
    assert!(bench.file("runtime.toml").ends_with(S7_OFF));

    let saved = bench.agree(&asked, &mixer());

    assert!(saved.ok, "{saved:?}");
    assert!(bench.file("s7.toml").contains("name = \"Mixer\""));
    let settings = bench.file("runtime.toml");
    assert!(
        settings.contains("[runtime.s7]\nenabled = true"),
        "{settings}"
    );
    let declared = bench.file("src/generated/s7.st");
    assert!(declared.contains("mixer_speed : REAL;"), "{declared}");
}

/// The same question is not asked where nothing else changes: the client is on.
#[test]
fn a_device_of_a_client_that_is_on_is_added_without_a_question() {
    let on = "\n[runtime.s7]\nenabled = true\n";
    let mut bench = Bench::new("client-on", on, &[("s7.toml", S7)], Script::running());
    let form = bench.form("s7", None);
    let saved = bench.submit(&form, "save", &mixer());
    assert!(saved.ok, "{saved:?}");
    assert!(bench.file("s7.toml").contains("name = \"Mixer\""));
}

/// §5.3: "With more than one the buttons read `Turn off all` and `Turn on all`, and the question names them".
/// Catches a `Turn off` at one PLC that takes the others away without a word, and settings that are gone
/// afterwards.
#[test]
fn the_devices_of_a_client_are_switched_together() {
    fn switch<'a>(bench: &'a Bench, id: &str) -> &'a Action {
        let panel = &bench.connections("s7")[0].inspector;
        let mut actions = panel.primary.iter().chain(&panel.secondary);
        actions.find(|action| action.id == id).expect("the switch")
    }
    let asks = |action: &Action| {
        let Confirm { text, confirm, .. } = action.confirm.clone().expect("a question");
        assert_eq!(confirm, action.label);
        (action.label.clone(), text)
    };
    let on = "\n[runtime.s7]\nenabled = true\n";
    let mut bench = Bench::new("switch", on, &[("s7.toml", S7)], Script::running());

    let off = switch(&bench, "disable").clone();
    assert_eq!(
        asks(&off),
        (
            "Turn off all".to_owned(),
            "This turns off all Siemens S7 devices of the runtime line: Oven and Press. Their settings \
             stay."
            .to_owned()
        )
    );
    let reply = bench.press(&off, Value::Null);
    assert!(reply.ok, "{reply:?}");
    assert!(bench
        .file("runtime.toml")
        .contains("[runtime.s7]\nenabled = false"));
    assert_eq!(bench.file("s7.toml"), S7);

    bench.look();
    let again = switch(&bench, "enable").clone();
    assert_eq!(
        asks(&again),
        (
            "Turn on all".to_owned(),
            "This turns on all Siemens S7 devices of the runtime line: Oven and Press.".to_owned()
        )
    );
    let reply = bench.press(&again, Value::Null);
    assert!(reply.ok, "{reply:?}");
    assert!(bench
        .file("runtime.toml")
        .contains("[runtime.s7]\nenabled = true"));
}

/// §5.3: "or choosing variables of one, turns the others on too, and so it asks first".
#[test]
fn choosing_variables_of_a_client_that_is_off_asks_too() {
    let servers = r#"[[connections]]
name = "Boiler"
endpoint_url = "opc.tcp://192.168.1.60:4840"

[[connections.points]]
var = "temperature"
node_id = "ns=2;s=Temperature"
type = "real"

[[connections]]
name = "Press"
endpoint_url = "opc.tcp://192.168.1.61:4840"

[[connections.points]]
var = "force"
node_id = "ns=2;s=Force"
type = "real"
"#;
    let variable = |name: &str| {
        json!({ "id": name, "name": name, "path": name, "node_id": format!("ns=2;s={name}"),
                "data_type": "float", "writable": false, "children": [] })
    };
    let answer = json!({
        "schema_version": 1, "protocol": "opcua_client", "kind": "nodes",
        "tree": [variable("Temperature"), variable("Level")],
    });
    let off = "\n[runtime.opcua_client]\nenabled = false\n";
    let files = [("opcua_client.toml", servers)];
    let mut bench = Bench::new("browse-off", off, &files, answering(answer));
    let view = bench.choose(&bench.of_connection("opcua_client"));
    let level = json!({ "add": [node(&view.parts[0].nodes, "Level").key] });

    let asked = bench.save(&view, level.clone());

    assert_eq!(
        question(&asked),
        (
            "This turns on all OPC UA devices of the runtime line: Boiler and Press.",
            "Turn on all"
        )
    );
    assert_eq!(bench.file("opcua_client.toml"), servers);
    let saved = bench.agree(&asked, &level);
    assert!(saved.ok, "{saved:?}");
    assert!(bench.file("opcua_client.toml").contains("ns=2;s=Level"));
    assert!(bench
        .file("runtime.toml")
        .contains("[runtime.opcua_client]\nenabled = true"));
}

/// §5.14: a device whose file names no values gets each new input and output of the program too, "so the
/// question … names it". Asked once, before anything is written, and never for a change that brings the
/// program nothing new. Catches a second device that makes the first one read registers that it does not
/// have, without a word.
#[test]
fn a_new_value_asks_when_another_device_gets_it_too() {
    let mut bench = Bench::new("whole", "", &[("io.toml", WHOLE)], Script::running());
    let meter = |points: Value| json!({ "address": "192.168.1.51:502", "unit_id": 1, "input_points": points });
    let level = json!([
        { "name": "Level", "function": "read_input_registers", "address": 0, "data_type": "i16" }
    ]);
    let form = bench.form("modbus_tcp", None);

    let asked = bench.submit(&form, "save", &meter(level.clone()));

    assert_eq!(
        question(&asked),
        (
            "Modbus device at 192.168.1.50:502 reads all inputs of the program, so it is read for the new \
             values too. That can ask for registers that it does not have.",
            "Continue"
        )
    );
    assert_eq!(bench.file("io.toml"), WHOLE);

    let saved = bench.agree(&asked, &meter(level.clone()));

    assert!(saved.ok, "{saved:?}");
    let declared = bench.file("src/generated/io_devices.st");
    assert!(declared.contains("Level AT %IW"), "{declared}");
    assert!(
        bench.asked("comm.apply").is_empty(),
        "a change of the program's variables reaches a copy with the next Download"
    );

    // The same value again brings the program nothing new, so nobody is asked.
    bench.look();
    let edited = bench.connections("modbus_tcp")[1].id.as_str().to_owned();
    let form = bench.form("modbus_tcp", Some(&edited));
    let mut values = meter(level);
    values["address"] = json!("192.168.1.52:502");
    let moved = bench.submit(&form, "save", &values);
    assert!(moved.ok, "{moved:?}");
    assert!(bench.file("io.toml").contains("192.168.1.52:502"));
    let stored = bench.asked("comm.apply");
    assert_eq!(
        stored.len(),
        1,
        "the copy takes the new address at once: {stored:?}"
    );
}

/// §5.14 names both directions of the device that gets the new values.
#[test]
fn a_new_output_says_that_registers_can_be_written() {
    let mut bench = Bench::new("whole-out", "", &[("io.toml", WHOLE)], Script::running());
    let form = bench.form("modbus_tcp", None);
    let speed = json!({
        "address": "192.168.1.51:502", "unit_id": 1,
        "input_points": [
            { "name": "Level", "function": "read_input_registers", "address": 0, "data_type": "i16" }
        ],
        "output_points": [
            { "name": "Speed", "function": "write_multiple_registers", "address": 0, "data_type": "i16" }
        ],
    });
    let asked = bench.submit(&form, "save", &speed);
    assert_eq!(
        question(&asked).0,
        "Modbus device at 192.168.1.50:502 exchanges all inputs and outputs of the program, so the new values \
         go to it too. That can write to registers that it did not write to before."
    );
}

/// "Several such devices stand in one question", and it "names only the directions in which values are added
/// and which the device exchanges whole". Each device as whether it exchanges every input and every output.
#[test]
fn several_devices_stand_in_one_question() {
    let device = |at: &str, whole: [bool; 2]| (format!("Modbus device at {at}:502"), whole);
    let two = [
        device("192.168.1.50", [true, true]),
        device("192.168.1.51", [false, true]),
    ];
    assert_eq!(
        goes_to_others_too(&two, [false, true]).as_deref(),
        Some(
            "Modbus device at 192.168.1.50:502 and Modbus device at 192.168.1.51:502 exchange all outputs of \
             the program, so the new values go to them too. That can write to registers that they did not \
             write to before."
        )
    );
    // The second one reads what its file names, so nothing new reaches it.
    assert_eq!(
        goes_to_others_too(&two, [true, false]).as_deref(),
        Some(
            "Modbus device at 192.168.1.50:502 reads all inputs of the program, so it is read for the new \
             values too. That can ask for registers that it does not have."
        )
    );
    assert_eq!(goes_to_others_too(&two[1..], [true, false]), None);
    assert_eq!(goes_to_others_too(&two, [false, false]), None);
}

/// The choice of the channels asks the same (§5.14). The bus has eight inputs of which the program uses the
/// first; the third is new to the program, and it is the third one on the terminal too.
#[test]
fn a_new_channel_asks_when_a_modbus_device_gets_it_too() {
    let io = format!("{BUS}\n{WHOLE}");
    let answer = channels_of(&[("EL1008", 8)]);
    let mut bench = Bench::new("whole-bus", "", &[("io.toml", &io)], answering(answer));
    let view = bench.choose(&bench.of_connection("ethercat"));
    let nodes = &view.parts[0].nodes;
    assert!(node(nodes, "EL1008 · place 1/Channel 1").used);
    let third = json!({ "add": [node(nodes, "EL1008 · place 1/Channel 3").key] });

    let asked = bench.save(&view, third.clone());

    assert_eq!(
        question(&asked),
        (
            "Modbus device at 192.168.1.50:502 reads all inputs of the program, so it is read for the new \
             values too. That can ask for registers that it does not have.",
            "Continue"
        )
    );
    assert_eq!(bench.file("io.toml"), io);
    let saved = bench.agree(&asked, &third);
    assert!(saved.ok, "{saved:?}");
    let declared = bench.file("src/generated/io_devices.st");
    assert!(declared.contains("EL1008_1_Channel_3 AT %IX"), "{declared}");
}

/// §5.6: "every choice" shows what the files say, also while the program still runs with less. Catches a
/// second choice that is refused until the program restarts, and one that loses the first.
#[test]
fn channels_are_chosen_twice_without_a_restart() {
    let answer = channels_of(&[("EL1008", 8)]);
    let mut bench = Bench::new("twice", "", &[("io.toml", BUS)], answering(answer));
    for channel in [1, 2] {
        let view = bench.choose(&bench.of_connection("ethercat"));
        let channel = format!("ethercat.slot1.channel{channel}");
        let saved = bench.save(&view, json!({ "add": [channel] }));
        assert!(saved.ok, "{saved:?}");
        bench.look();
    }
    let view = bench.choose(&bench.of_connection("ethercat"));
    assert_eq!(
        view.save.as_ref().and_then(|save| save.note.as_deref()),
        Some(
            "The bus still reads every input and switches every output. An output that the program does not \
             use stays off."
        )
    );
    for number in 1..=3 {
        let channel = format!("EL1008 · place 1/Channel {number}");
        assert!(node(&view.parts[0].nodes, &channel).used, "{channel}");
    }
    let io = bench.file("io.toml");
    assert_eq!(io.matches("ethercat.slot1.channel").count(), 3, "{io}");
}
