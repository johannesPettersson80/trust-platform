//! Specification 25 §5.9: how the user reads a value, and what the file keeps of the one that they type.
//! Every expected text is worked out from the file that the test writes and from the specification that
//! owns the setting.

use serde_json::{json, Value};
use trust_devices::settings::SettingsOwner;
use trust_runtime::hmi::access::password::PasswordHash;

use super::tests::{find, setting, Project, RUNTIME};

/// The first driver of `io.toml`, a device of `protocol`.
fn device(protocol: &str) -> SettingsOwner {
    SettingsOwner::Connection {
        protocol: protocol.to_owned(),
        file: "io.toml",
        table: ["io", "drivers", "0"].map(str::to_owned).to_vec(),
    }
}

/// What the row of the setting `key` says: its name and what it holds.
fn row<'a>(answer: &'a Value, key: &str) -> (&'a str, &'a str) {
    let row = setting(answer, key);
    let text = |part: &'a str| row[part].as_str().unwrap_or_default();
    (text("label"), text("summary"))
}

/// Everybody writes the ID of a CAN message in hexadecimal. Catches `385` for `0x181`, a list of messages
/// that nobody recognises, and an ID that is saved as text, which the driver refuses.
#[test]
fn a_can_message_is_called_by_its_id() {
    let project = Project::with(
        "io.toml",
        "[[io.drivers]]\nname = 'can'\n[io.drivers.params]\nline = 'can0'\nbitrate = 500000\n\
         receive = [{ id = 0x181, address = '%IB16', length = 8 }]\n",
    );
    let shown = project.open(&device("can"));
    assert_eq!(
        row(&shown, "io.drivers.0.params.receive.0"),
        ("0x181", "%IB16")
    );
    let id = "io.drivers.0.params.receive.0.id";
    assert_eq!(setting(&shown, id)["value"], "0x181");
    // 0x201 is 513.
    let change = [("io.toml", id, "set", "0x201")];
    let saved = project.change(&device("can"), "save", &shown, &change);
    assert_eq!(saved["saved"], true, "{saved}");
    assert_eq!(setting(&saved, id)["value"], "0x201");
    let kept: toml::Table = project.read("io.toml").parse().expect("a file");
    let message = &kept["io"]["drivers"][0]["params"]["receive"][0];
    assert_eq!(message["id"], toml::Value::from(513));
}

/// Specification 11 §6.5, "A point's keys": a point without a function has the driver's, whose default
/// reads input registers; its type is `bool` for a coil or a discrete input, else `u16`. Catches a list of
/// numbers that does not say which table of the device each one is of, and one that leaves out where the
/// program finds the value.
#[test]
fn a_modbus_register_is_called_by_its_kind_and_says_where_the_program_finds_it() {
    let project = Project::with(
        "io.toml",
        "[[io.drivers]]\nname = 'modbus-tcp'\n[io.drivers.params]\naddress = '192.168.0.10:502'\n\
         input_points = [\n\
         { address = 0, function = 'read_discrete_inputs', image_offset = 0, image_bit = 3 },\n\
         { address = 5, function = 'read_holding_registers', image_offset = 2 },\n\
         { address = 9, image_offset = 4 },\n]\n\
         output_points = [\n\
         { address = 3, function = 'write_single_coil', image_offset = 0 },\n\
         { address = 7, function = 'write_multiple_registers', data_type = 'f32', image_offset = 4 },\n]\n",
    );
    let shown = project.open(&device("modbus_tcp"));
    for (key, name, place) in [
        ("input_points.0", "Discrete input 0", "%IX0.3"),
        ("input_points.1", "Holding register 5", "%IW2"),
        ("input_points.2", "Input register 9", "%IW4"),
        ("output_points.0", "Coil 3", "%QX0.0"),
        ("output_points.1", "Holding register 7", "%QD4"),
    ] {
        let key = format!("io.drivers.0.params.{key}");
        assert_eq!(row(&shown, &key), (name, place), "{key}");
    }
}

/// Specification 25 §5.14: a value is called by its name, and a direction without values says what the device
/// exchanges there. Worked out by hand from the file. Catches a list of register numbers beside a program that
/// knows names, an empty list that looks like one that nobody filled in, and one that hides that the device gets
/// every output.
#[test]
fn a_named_value_is_called_by_its_name_and_a_direction_without_values_says_so() {
    let file = |outputs: &str| {
        format!(
            "[[io.drivers]]\nname = 'modbus-tcp'\n[io.drivers.params]\naddress = '192.168.1.50:502'\n\
             input_points = [\n\
             {{ name = 'Level', address = 4, function = 'read_holding_registers', data_type = 'i16', \
             image_offset = 0 }},\n\
             {{ name = 'Empty', address = 1, function = 'read_discrete_inputs', image_offset = 2 }},\n]\n\
             {outputs}"
        )
    };
    let project = Project::with("io.toml", &file(""));
    let shown = project.open(&device("modbus_tcp"));
    for (key, name, says) in [
        ("input_points", "The program reads", ""),
        ("input_points.0", "Level", "Holding register 4 · INT"),
        ("input_points.1", "Empty", "Discrete input 1"),
        (
            "output_points",
            "The program writes",
            "All outputs of the program",
        ),
    ] {
        let key = format!("io.drivers.0.params.{key}");
        assert_eq!(row(&shown, &key), (name, says), "{key}");
    }
    // What applies to a value that says nothing about it.
    let kind = "io.drivers.0.params.input_points.1.data_type";
    assert_eq!(setting(&shown, kind)["default"], "bool");

    let project = Project::with("io.toml", &file("output_points = []\n"));
    let shown = project.open(&device("modbus_tcp"));
    let outputs = "io.drivers.0.params.output_points";
    assert_eq!(row(&shown, outputs), ("The program writes", "Nothing"));
}

/// Specification 11, "Values by name": a value without a name in the file is called what the program calls the
/// variable at its place, `%QW2` here, and the empty field `Name` shows it as what applies. The other one has none.
/// Catches a list of register numbers beside a program that calls the first one `Valve`.
#[test]
fn a_value_without_a_name_has_the_one_of_the_programs_variable() {
    let project = Project::with(
        "io.toml",
        "[[io.drivers]]\nname = 'modbus-tcp'\n[io.drivers.params]\naddress = '192.168.1.50:502'\n\
         input_points = []\noutput_points = [\n\
         { address = 3, data_type = 'i16', image_offset = 2 },\n\
         { address = 7, data_type = 'i16', image_offset = 4 },\n]\n",
    );
    project.write(
        "src/Main.st",
        "PROGRAM Main\nVAR\n    Valve AT %QW2 : INT;\nEND_VAR\nEND_PROGRAM\n",
    );
    let shown = project.open(&device("modbus_tcp"));
    let points = "io.drivers.0.params.output_points";
    let first = format!("{points}.0");
    assert_eq!(row(&shown, &first), ("Valve", "Holding register 3 · INT"));
    assert_eq!(
        setting(&shown, &format!("{first}.name"))["default"],
        "Valve"
    );
    let second = format!("{points}.1");
    assert_eq!(row(&shown, &second), ("Holding register 7", "%QW4"));
}

/// Specification 25 §5.4 and §5.13: a terminal is called as in its panel and in the choice of its channels, and an
/// output says which pin it is. Catches `Module 2` with `EL1008 · 8` beside it, and `17` for a pin.
#[test]
fn a_terminal_and_a_pin_are_called_as_in_the_panel() {
    let project = Project::with(
        "io.toml",
        "[[io.drivers]]\nname = 'ethercat'\n[io.drivers.params]\nadapter = 'mock'\n\
         modules = [{ model = 'EK1100', slot = 0, channels = 1 }, { model = 'EL1008', channels = 8 }]\n",
    );
    let shown = project.open(&device("ethercat"));
    let modules = "io.drivers.0.params.modules";
    assert_eq!(
        row(&shown, &format!("{modules}.0")),
        ("EK1100 · place 0", "")
    );
    assert_eq!(
        row(&shown, &format!("{modules}.1")),
        ("EL1008 · place 1", "8 channels")
    );

    let project = Project::with(
        "io.toml",
        "[[io.drivers]]\nname = 'gpio'\n[io.drivers.params]\nbackend = 'sysfs'\n\
         inputs = [{ address = '%IX0.0', line = 17, debounce_ms = 20 }]\n\
         outputs = [{ address = '%QX0.0', line = 27 }]\n",
    );
    let shown = project.open(&device("gpio"));
    for (key, name, pin) in [
        ("inputs.0", "%IX0.0", "pin 17 · 20 ms"),
        ("outputs.0", "%QX0.0", "pin 27"),
    ] {
        let key = format!("io.drivers.0.params.{key}");
        assert_eq!(row(&shown, &key), (name, pin), "{key}");
    }
}

/// Specification 11 §6.5: a computer numbers its lines, a chip names its pins, and a check of the project's file
/// takes both. Catches a chip whose pins nobody can change on the canvas, any save in its project that is refused
/// because of them, and a number that is written as text, which a computer refuses.
#[test]
fn a_pin_is_a_number_on_a_computer_and_a_name_on_a_chip() {
    let project = Project::with(
        "io.toml",
        "[[io.drivers]]\nname = 'gpio'\n[io.drivers.params]\n\
         inputs = [{ address = '%IX0.0', line = 'GPIO9', invert = true }]\n\
         outputs = [{ address = '%QX0.0', line = 'GPIO18' }]\n",
    );
    let device = device("gpio");
    let shown = project.open(&device);
    let (input, output) = (
        "io.drivers.0.params.inputs.0.line",
        "io.drivers.0.params.outputs.0.line",
    );
    assert_eq!(setting(&shown, input)["value"], "GPIO9");
    assert_eq!(
        row(&shown, "io.drivers.0.params.outputs.0"),
        ("%QX0.0", "pin GPIO18")
    );
    for (typed, kept) in [
        ("GPIO19", toml::Value::from("GPIO19")),
        ("27", toml::Value::from(27)),
        (" PD12 ", toml::Value::from("PD12")),
    ] {
        let shown = project.open(&device);
        let saved = project.change(
            &device,
            "save",
            &shown,
            &[("io.toml", output, "set", typed)],
        );
        assert_eq!(saved["saved"], true, "{typed}: {saved}");
        let file: toml::Table = project.read("io.toml").parse().expect("a file");
        let params = &file["io"]["drivers"][0]["params"];
        assert_eq!(params["outputs"][0]["line"], kept, "{typed}");
        assert_eq!(params["inputs"][0]["line"].as_str(), Some("GPIO9"));
    }
}

/// A password is never shown, and a user name is no password. Catches a `User name` drawn as dots, which nobody can
/// check. The type of a variable reads as the program writes it.
#[test]
fn a_user_name_is_shown_and_a_password_is_not() {
    let server =
        "[[connections]]\nname = 'Boiler house'\nendpoint_url = 'opc.tcp://192.168.1.60:4840'\n\
                  security_mode = 'sign_and_encrypt'\nsecurity_policy = 'basic256sha256'\n\
                  auth = 'username'\nusername = 'operator'\npassword = 'synthetic-example'\n\
                  [[connections.points]]\nnode_id = 'ns=2;s=Level'\nvar = 'Level'\ntype = 'REAL'\n";
    let plc = "[[connections]]\nname = 'Oven'\naddress = '192.168.1.70:102'\nslot = 1\n\
               [[connections.points]]\nvar = 'Heat'\naddress = 'DB1.DBD0'\ntype = 'real'\n";
    let project = Project::with("opcua_client.toml", server);
    let client = |protocol: &str, file: &'static str| SettingsOwner::Connection {
        protocol: protocol.to_owned(),
        file,
        table: vec!["connections".to_owned(), "0".to_owned()],
    };
    let shown = project.open(&client("opcua_client", "opcua_client.toml"));
    assert_eq!(
        setting(&shown, "connections.0.username")["value"],
        "operator"
    );
    assert_eq!(setting(&shown, "connections.0.username")["kind"], "text");
    assert_eq!(setting(&shown, "connections.0.password")["kind"], "secret");
    assert!(!shown.to_string().contains("synthetic-example"));

    let project = Project::with("s7.toml", plc);
    let shown = project.open(&client("s7", "s7.toml"));
    let (name, says) = row(&shown, "connections.0.points.0");
    assert_eq!(name, "Heat");
    assert!(says.contains("DB1.DBD0") && says.contains("REAL"), "{says}");
}

/// Specification 25 §5.14: a new value starts as it does in the form, gets a place of its own when it is saved,
/// and is declared for the program. Catches an entry without a kind, a save that asks the user for a byte
/// number, and a value that the program does not know.
#[test]
fn a_new_value_starts_as_in_the_form_and_gets_a_place_when_it_is_saved() {
    let project = Project::with(
        "io.toml",
        "[[io.drivers]]\nname = 'modbus-tcp'\n[io.drivers.params]\naddress = '192.168.1.50:502'\n\
         input_points = []\noutput_points = []\n",
    );
    project.write("src/Main.st", "PROGRAM Main\nEND_PROGRAM\n");
    let device = device("modbus_tcp");
    let opened = project.open(&device);
    let list = "io.drivers.0.params.input_points";
    let add = ("io.toml", list, "add", "");
    let draft = project.change(&device, "preview", &opened, &[add]);
    let of_it = |key: &str| format!("{list}.0.{key}");
    let value = |key: &str| setting(&draft, &of_it(key))["value"].clone();
    assert_eq!(value("function"), "read_holding_registers");
    assert_eq!(value("data_type"), "i16");
    assert_eq!(setting(&draft, &of_it("image_offset"))["required"], false);
    assert_eq!(row(&draft, &format!("{list}.0")).0, "Value 1");

    let (name, register) = (of_it("name"), of_it("address"));
    let changes = [
        add,
        ("io.toml", name.as_str(), "set", "Level"),
        ("io.toml", register.as_str(), "set", "4"),
    ];
    let saved = project.change_since(&device, "save", &opened, &draft, &changes);
    assert_eq!(saved["saved"], true, "{saved}");
    let kept: toml::Table = project.read("io.toml").parse().expect("a file");
    let value = &kept["io"]["drivers"][0]["params"]["input_points"][0];
    assert_eq!(value["image_offset"].as_integer(), Some(0));
    let declared = project.read("src/generated/io_devices.st");
    assert!(declared.contains("Level AT %IW0 : INT;"), "{declared}");
}

/// Specification 25 §5.14: an empty list means none, so a device whose last value goes is not written to. Catches
/// a list that is left out with its last entry, after which the device gets every output of the program.
#[test]
fn a_device_whose_last_value_goes_exchanges_nothing_there() {
    let project = Project::with(
        "io.toml",
        "[[io.drivers]]\nname = 'modbus-tcp'\n[io.drivers.params]\naddress = '192.168.1.50:502'\n\
         input_points = [{ address = 4, image_offset = 0 }]\n\
         output_points = [{ address = 5, image_offset = 0 }]\n",
    );
    let device = device("modbus_tcp");
    let shown = project.open(&device);
    let list = "io.drivers.0.params.output_points";
    let entry = format!("{list}.0");
    let saved = project.change(
        &device,
        "save",
        &shown,
        &[("io.toml", &entry, "remove", "")],
    );
    assert_eq!(saved["saved"], true, "{saved}");
    let kept: toml::Table = project.read("io.toml").parse().expect("a file");
    let params = &kept["io"]["drivers"][0]["params"];
    assert_eq!(params["output_points"].as_array().map(Vec::len), Some(0));
    assert_eq!(row(&saved, list), ("The program writes", "Nothing"));
}

/// Specification 25 §5.14: "A device with neither is refused: `Add at least one value.`", in its settings as in
/// its form, and at the list. Catches a save after which the runtime refuses the whole file.
#[test]
fn a_device_keeps_at_least_one_value() {
    let text =
        "[[io.drivers]]\nname = 'modbus-tcp'\n[io.drivers.params]\naddress = '192.168.1.50:502'\n\
                input_points = [{ address = 4, image_offset = 0 }]\noutput_points = []\n";
    let project = Project::with("io.toml", text);
    let device = device("modbus_tcp");
    let shown = project.open(&device);
    let list = "io.drivers.0.params.input_points";
    let entry = format!("{list}.0");
    let refused = project.change(
        &device,
        "save",
        &shown,
        &[("io.toml", &entry, "remove", "")],
    );
    assert_eq!(refused["saved"], false, "{refused}");
    let problem = &refused["problems"][0];
    assert_eq!(problem["text"], "Add at least one value.");
    assert_eq!(problem["id"], setting(&shown, list)["id"]);
    assert_eq!(project.read("io.toml"), text);
}

/// Specification 25 §5.14: a name that the program cannot have is refused at its field, in the settings as in
/// the form of the device. Catches a project that does not build after somebody renamed a value.
#[test]
fn a_name_that_the_program_cannot_have_is_refused_at_its_setting() {
    let text = "[[io.drivers]]\nname = 'modbus-tcp'\n[io.drivers.params]\naddress = '192.168.1.50:502'\n\
                input_points = [{ name = 'Level', address = 4, image_offset = 0 }]\noutput_points = []\n";
    let project = Project::with("io.toml", text);
    let device = device("modbus_tcp");
    let shown = project.open(&device);
    let name = "io.drivers.0.params.input_points.0.name";
    for (typed, why) in [
        (
            "Tank level",
            "Use letters, digits and _. The first one is a letter.",
        ),
        (
            "while",
            "while is a word of the language. Enter another name.",
        ),
    ] {
        let refused = project.change(&device, "save", &shown, &[("io.toml", name, "set", typed)]);
        assert_eq!(refused["saved"], false, "{refused}");
        let problem = &refused["problems"][0];
        assert_eq!(problem["text"], why);
        assert_eq!(problem["id"], setting(&shown, name)["id"]);
        assert_eq!(project.read("io.toml"), text);
    }
}

/// Specification 25 §5.3: the devices of a client are on or off together, and the switch says so. Catches a
/// user who turns off one PLC there and finds that all of them are off.
#[test]
fn the_switch_of_a_client_says_that_it_is_for_all_its_devices() {
    let shown = Project::with("runtime.toml", RUNTIME).open(&SettingsOwner::Runtime);
    for (client, devices) in [
        ("s7", "Siemens S7 PLCs"),
        ("enip", "Rockwell Logix controllers"),
        ("ads", "TwinCAT controllers"),
        ("opcua_client", "OPC UA servers"),
    ] {
        assert_eq!(
            setting(&shown, &format!("runtime.{client}.enabled"))["help"],
            format!("Connects to all {devices} that are set up here, or to none.")
        );
    }
}

/// Specification 25 §5.14: the settings of a device ask before its new value goes to another device that
/// exchanges every output of the program. Catches a save that writes to registers of a second machine without a
/// word, and a question that comes again after the yes.
#[test]
fn a_new_value_that_another_device_gets_too_is_saved_after_a_yes() {
    let text = "[[io.drivers]]\nname = 'modbus-tcp'\n[io.drivers.params]\naddress = '192.168.1.51:502'\n\
                input_points = []\noutput_points = []\n\
                [[io.drivers]]\nname = 'modbus-tcp'\n[io.drivers.params]\naddress = '192.168.1.50:502'\n";
    let project = Project::with("io.toml", text);
    let device = device("modbus_tcp");
    let opened = project.open(&device);
    assert!(opened.get("asks").is_none());
    let list = "io.drivers.0.params.output_points";
    let add = ("io.toml", list, "add", "");
    let draft = project.change(&device, "preview", &opened, &[add]);
    let (name, register) = (format!("{list}.0.name"), format!("{list}.0.address"));
    let changes = [
        add,
        ("io.toml", name.as_str(), "set", "Valve"),
        ("io.toml", register.as_str(), "set", "1"),
    ];
    let asked = |answer: &Value| {
        assert_eq!(answer["saved"], false, "{answer}");
        assert_eq!(answer["asks"]["confirm"], "Continue");
        assert_eq!(answer["asks"]["cancel"], "Cancel");
        assert_eq!(
            answer["asks"]["text"],
            "Modbus device at 192.168.1.50:502 exchanges all outputs of the program, so the new values go to it \
             too. That can write to registers that it did not write to before."
        );
    };
    // The page has the question before the user saves.
    asked(&project.change_since(&device, "preview", &opened, &draft, &changes));
    asked(&project.change_since(&device, "save", &opened, &draft, &changes));
    assert_eq!(project.read("io.toml"), text);

    let changes: Vec<Value> = changes
        .iter()
        .map(|(document, key, op, value)| {
            let id = &setting(&draft, key)["id"];
            json!({ "document": document, "id": id, "op": op, "value": value })
        })
        .collect();
    let saved = project.ask(
        &device,
        json!({
            "mode": "save", "revision": opened["revision"], "changes": changes, "confirmed": true,
        }),
    );
    assert_eq!(saved["saved"], true, "{saved}");
    assert!(saved.get("asks").is_none(), "asked once");
    assert!(project.read("io.toml").contains("Valve"));
}

/// Specification 11 §6.5: `word` is another spelling of `u16`. Catches a choice that stands empty although
/// the file says something, and a save of the register beside it that rewrites the type.
#[test]
fn another_spelling_of_a_value_is_the_same_choice() {
    let text = "[[io.drivers]]\nname = 'modbus-tcp'\n[io.drivers.params]\n\
                address = '192.168.0.10:502'\n\
                input_points = [{ address = 5, data_type = 'word', image_offset = 0 }]\n";
    let project = Project::with("io.toml", text);
    let shown = project.open(&device("modbus_tcp"));
    let entry = "io.drivers.0.params.input_points.0";
    assert_eq!(
        setting(&shown, &format!("{entry}.data_type"))["value"],
        "u16"
    );
    let register = format!("{entry}.address");
    let change = [("io.toml", register.as_str(), "set", "6")];
    let saved = project.change(&device("modbus_tcp"), "save", &shown, &change);
    assert_eq!(saved["saved"], true, "{saved}");
    assert_eq!(
        project.read("io.toml"),
        text.replace("address = 5", "address = 6")
    );
}

/// Specification 11 §6 and the reference of `runtime.toml`: these are the values of a file that says
/// nothing. Catches an empty field that leaves the user guessing, and a sentence such as "a socket in the
/// project's folder" shown as if it were a value.
#[test]
fn a_setting_that_the_file_leaves_out_shows_what_applies() {
    let project = Project::with("runtime.toml", RUNTIME);
    let shown = project.open(&SettingsOwner::Runtime);
    for (key, value) in [
        ("resource.max_statements_per_scan", json!("1000000")),
        ("runtime.web.enabled", json!("true")),
        ("runtime.web.listen", json!("0.0.0.0:8080")),
        ("runtime.discovery.service_name", json!("truST")),
        ("runtime.control.endpoint", Value::Null),
    ] {
        let row = setting(&shown, key);
        assert_eq!(
            (&row["present"], &row["default"]),
            (&json!(false), &value),
            "{key}"
        );
    }
}

/// A misspelled key does nothing, and nothing else says so. Catches one that looks like a setting of
/// truST's.
#[test]
fn a_key_that_trust_does_not_know_says_so() {
    let project = Project::with(
        "runtime.toml",
        &format!("{RUNTIME}\n[runtime.web]\nlistens = '0.0.0.0:8080'\n"),
    );
    let shown = project.open(&SettingsOwner::Runtime);
    let unknown = setting(&shown, "runtime.web.listens");
    assert_eq!(
        unknown["help"],
        "The file has it, and truST does not know it."
    );
    assert_eq!(unknown["removable"], true);
}

/// Specification 39 §12.8: the file never holds a display user's password, only its hash, as strong as the
/// one that `trust-runtime hmi-password` makes. Catches a password saved as it was typed, with which nobody
/// can log in and which everybody can read.
#[test]
fn a_display_password_is_kept_as_its_hash() {
    let text = format!(
        "{RUNTIME}\n[[runtime.web.hmi.user]]\nname = 'anna'\nrole = 'operator'\n\
         password = 'pbkdf2-sha256:10000:MDEyMzQ1Njc4OWFiY2RlZg:MDEyMzQ1Njc4OWFiY2RlZjAxMjM0NTY3ODlhYmNkZWY'\n"
    );
    let project = Project::with("runtime.toml", &text);
    let shown = project.open(&SettingsOwner::Runtime);
    let saved = project.ask(
        &SettingsOwner::Runtime,
        json!({
            "mode": "save",
            "revision": shown["revision"],
            "changes": [{
                "document": "runtime.toml",
                "id": setting(&shown, "runtime.web.hmi.user.0.password")["id"],
                "op": "set",
                "secret": "synthetic password",
            }],
        }),
    );
    assert_eq!(saved["saved"], true, "{saved}");
    let file = project.read("runtime.toml");
    assert!(!file.contains("synthetic password"));
    let kept: toml::Table = file.parse().expect("a file");
    let user = &kept["runtime"]["web"]["hmi"]["user"][0];
    let hash = user["password"].as_str().expect("a hash");
    assert!(hash.starts_with("pbkdf2-sha256:600000:"), "{hash}");
    let hash = PasswordHash::parse(hash).expect("a hash that the runtime takes");
    assert!(hash.verify("synthetic password"));
}

/// Specification 32 §4: a list of `mappings` that is there and empty turns the driver's two topics off as
/// well. Catches a broker that exchanges nothing any more after the user removed the only variable.
#[test]
fn an_mqtt_driver_whose_last_variable_is_removed_uses_its_topics_again() {
    let project = Project::with(
        "io.toml",
        "[[io.drivers]]\nname = 'mqtt'\n[io.drivers.params]\nbroker = '127.0.0.1:1883'\n\
         [[io.drivers.params.mappings]]\ntag = 'Main.Green'\ntopic = 'line1/green'\ndirection = 'write'\n",
    );
    let shown = project.open(&device("mqtt"));
    let variable = "io.drivers.0.params.mappings.0";
    let remove = [("io.toml", variable, "remove", "")];
    let saved = project.change(&device("mqtt"), "save", &shown, &remove);
    assert_eq!(saved["saved"], true, "{saved}");
    let file = project.read("io.toml");
    assert!(!file.contains("mappings"), "{file}");
    assert!(file.contains("broker = '127.0.0.1:1883'"), "{file}");
    assert!(find(&saved, variable).is_none());
}

/// Specification 25 §5.9: what only few need stands under `More settings`. Catches one that stands among those
/// that everybody changes, because its table in the file holds nothing else.
#[test]
fn what_only_few_need_stands_under_more_settings() {
    let project = Project::with("runtime.toml", RUNTIME);
    let shown = project.open(&SettingsOwner::Runtime);
    for (key, more) in [
        ("resource.cycle_interval_ms", false),
        ("runtime.execution_backend", true),
        ("bundle.version", true),
    ] {
        assert_eq!(setting(&shown, key)["advanced"], more, "{key}");
    }
    for section in shown["sections"].as_array().expect("sections") {
        let nodes = section["nodes"].as_array().expect("settings");
        assert!(
            nodes.iter().any(|node| node["advanced"] == false),
            "{} shows something at once",
            section["title"]
        );
    }
}

/// Specification 25 §5.10: a mistake that the file has stands beneath its setting too, until the setting is right,
/// and holds up no change to another file. Catches settings that look right while the program cannot start, a change
/// that is blamed for what was wrong before it, and a message that stays beside the corrected value.
#[test]
fn a_mistake_of_the_file_stands_at_its_setting_until_it_is_right() {
    let project = Project::with("runtime.toml", &RUNTIME.replace("= 25 ", "= 0 "));
    project.write(
        "io.toml",
        "[io]\ndriver = 'loopback'\n\n[[io.safe_state]]\naddress = '%QX0.0'\nvalue = 'FALSE'\n",
    );
    let owner = SettingsOwner::Runtime;
    let cycle = "resource.cycle_interval_ms";
    let told = |answer: &Value| -> Vec<(Value, Value)> {
        let problems = answer["problems"].as_array().expect("problems");
        let told = problems
            .iter()
            .map(|own| (own["id"].clone(), own["text"].clone()));
        told.collect()
    };
    let shown = project.open(&owner);
    let mistake = vec![(
        setting(&shown, cycle)["id"].clone(),
        json!("Cycle time must be at least 1."),
    )];
    assert_eq!(told(&shown), mistake);
    let beside = ("runtime.toml", "runtime.log.level", "set", "debug");
    let refused = project.change(&owner, "save", &shown, &[beside]);
    assert_eq!(
        (&refused["saved"], told(&refused)),
        (&json!(false), mistake.clone())
    );
    let elsewhere = ("io.toml", "io.safe_state.0.value", "set", "TRUE");
    let saved = project.change(&owner, "save", &shown, &[elsewhere]);
    assert_eq!((&saved["saved"], told(&saved)), (&json!(true), mistake));
    let right = ("runtime.toml", cycle, "set", "10");
    let preview = project.change(&owner, "preview", &saved, &[right]);
    assert_eq!(told(&preview), []);
    let saved = project.change(&owner, "save", &saved, &[right]);
    assert_eq!((&saved["saved"], told(&saved)), (&json!(true), Vec::new()));
}

/// Specification 25 §5.10: TOML's reading says where a value of the wrong kind stands, and not which setting it
/// is. Catches the word `fast` in a field that says nothing about it, and the mistake of the second PLC that no
/// setting shows.
#[test]
fn a_value_of_the_wrong_kind_is_told_at_its_setting() {
    let project = Project::with("runtime.toml", &RUNTIME.replace("= 25 ", "= 'fast' "));
    project.write(
        "s7.toml",
        "[[connections]]\nname = 'press'\nhost = '192.0.2.20'\nrack = 0\nslot = 1\n\n\
         [[connections]]\nname = 'oven'\nhost = '192.0.2.21'\nrack = 0\nslot = 'two'\n",
    );
    project.write(
        "io.toml",
        "[[io.drivers]]\nname = 'loopback'\n[[io.drivers]]\nname = 'modbus-tcp'\nenabled = 'yes'\n\
         [io.drivers.params]\naddress = '192.0.2.50:502'\n",
    );
    let connection = |protocol: &str, file: &'static str, table: [&str; 2]| {
        let list = if file == "io.toml" { &["io"][..] } else { &[] };
        SettingsOwner::Connection {
            protocol: protocol.to_owned(),
            file,
            table: list
                .iter()
                .chain(&table)
                .map(|&key| key.to_owned())
                .collect(),
        }
    };
    for (owner, key, text) in [
        (
            SettingsOwner::Runtime,
            "resource.cycle_interval_ms",
            "Cycle time must be a whole number, not \"fast\".",
        ),
        (
            connection("s7", "s7.toml", ["connections", "1"]),
            "connections.1.slot",
            "Slot must be a whole number, not \"two\".",
        ),
        (
            connection("modbus_tcp", "io.toml", ["drivers", "1"]),
            "io.drivers.1.enabled",
            "On must be true or false, not \"yes\".",
        ),
    ] {
        let shown = project.open(&owner);
        let problems = shown["problems"].as_array().expect("problems");
        let told: Vec<_> = problems
            .iter()
            .map(|problem| (&problem["id"], problem["text"].as_str()))
            .collect();
        assert_eq!(told, [(&setting(&shown, key)["id"], Some(text))]);
    }
}
