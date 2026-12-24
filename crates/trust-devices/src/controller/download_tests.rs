//! What a Download says of the devices (specification 25 §6.1). Every expected name and sentence is
//! worked out from that section; the reports are those that a runtime makes of its own files.

use serde_json::json;
use trust_runtime::control::offline_fleet_topology_json;
use trust_runtime::deployment::clients::{of_project, SocketLists};
use trust_runtime_client::project_files::endpoint_file_path;

use super::*;
use crate::test_project::{runtime_toml, TempFolder};

const COMPUTER: &str = "linux-aarch64";
const CHIP: &str = "esp32c6";
const ELSEWHERE: &str = "tcp://192.168.1.20:9901";

const S7: &str = "[[connections]]\nname = \"Oven\"\nhost = \"10.0.1.7\"\nslot = 1\n\n\
    [[connections.points]]\nvar = \"oven_speed\"\naddress = \"DB10.DBD4\"\ntype = \"REAL\"\n";
const ENIP: &str = "[[connections]]\nname = \"Press line\"\nhost = \"10.0.1.8\"\n\n\
    [[connections.points]]\nvar = \"press_speed\"\ntag = \"Speed\"\naccess = \"read\"\n";
const OPCUA: &str = "[[connections]]\nname = \"Tank server\"\n\
    endpoint_url = \"opc.tcp://10.0.1.9:4840\"\nsecurity_policy = \"none\"\nsecurity_mode = \"none\"\n\
    auth = \"username\"\nusername = \"operator\"\npassword = \"tank\"\n\
    trust_server_certificate = false\n\n\
    [[connections.points]]\nvar = \"tank_level\"\nnode_id = \"ns=2;s=Level\"\ntype = \"REAL\"\n\
    access = \"read\"\n";

/// A project with the runtime `Line`, `sections` after its settings, and `files`.
fn project(sections: &str, files: &[(&str, &str)]) -> TempFolder {
    let folder = TempFolder::new("download");
    let runtime = runtime_toml("Line", "unix:///tmp/trust-runtime-line.sock", None);
    folder.write("runtime.toml", &format!("{runtime}{sections}"));
    for (path, text) in files {
        folder.write(path, text);
    }
    folder
}

/// The section of a client that is turned on, or off.
fn section(client: &str, on: bool) -> String {
    format!("\n[runtime.{client}]\nenabled = {on}\n")
}

/// An `io.toml` with one `driver` and its `params`.
fn io_toml(driver: &str, params: &str) -> String {
    format!("[io]\ndriver = \"{driver}\"\n\n[io.params]\n{params}")
}

fn broker(login: &str) -> String {
    let settings = "broker = \"10.0.1.5:1883\"\nclient_id = \"line\"\ntopic_in = \"in\"\n\
        topic_out = \"out\"\nallow_insecure_remote = true\n";
    io_toml("mqtt", &format!("{settings}{login}"))
}

/// Specification 25 §6.1: a runtime without a program that has devices is asked about; one without a
/// device of its own is not. Catches a first Download that asks because a new installation has the
/// signals without hardware, one that throws away a turned-off device without a word, and a report that
/// cannot be read taken for devices.
#[test]
fn a_runtime_has_devices_when_somebody_set_one_up() {
    let has_devices = |sections: &str, files: &[(&str, &str)]| {
        let project = project(sections, files);
        let report = offline_fleet_topology_json(&project.path).expect("the runtime's report");
        set_up_there(&report)
    };
    let modbus = io_toml("modbus-tcp", "address = \"10.0.1.6:502\"\nunit_id = 1\n");
    let without_hardware = io_toml("loopback", "");
    assert!(!has_devices("", &[]));
    assert!(!has_devices("", &[("io.toml", &without_hardware)]));
    assert!(has_devices("", &[("io.toml", &modbus)]));
    assert!(has_devices(&section("s7", true), &[("s7.toml", S7)]));
    assert!(!set_up_there(&json!({ "error": "unsupported" })));
    let off = "[io]\n\n[[io.drivers]]\nname = \"modbus-tcp\"\nenabled = false\n\n\
        [io.drivers.params]\naddress = \"10.0.1.6:502\"\n";
    assert!(has_devices("", &[("io.toml", off)]));
}

/// The names of the devices whose password a Download to the runtime at `endpoint` sends openly.
fn open(project: &TempFolder, endpoint: &str, platform: &str) -> Vec<String> {
    open_passwords(&project.path, endpoint, platform)
}

/// Specification 25 §6.1: the question names a password that leaves this computer without encryption.
/// Catches one that is asked about on an encrypted connection, on a cable or on this computer, and one
/// that is sent openly without a word.
#[test]
fn a_password_is_asked_about_where_it_would_travel_openly() {
    let project = project(
        "",
        &[(
            "io.toml",
            &broker("username = \"line\"\npassword = \"secret\"\n"),
        )],
    );
    assert_eq!(
        open(&project, ELSEWHERE, COMPUTER),
        ["MQTT broker at 10.0.1.5:1883"]
    );
    for safe in [
        "tls://192.168.1.20:9901",
        "tcp://127.0.0.1:9901",
        "unix:///tmp/line.sock",
        "serial:///dev/ttyACM1",
    ] {
        assert_eq!(
            open(&project, safe, COMPUTER),
            Vec::<String>::new(),
            "{safe}"
        );
    }
}

/// The same section, by what the files hold: only a real password is worth a question. The one of a
/// turned-off driver goes along in the program's record; the file of a turned-off client stays here, and
/// a chip gets no client at all. Catches a question about a user name without a password, and one about
/// a password that is not sent.
#[test]
fn only_a_password_that_goes_along_is_asked_about() {
    let nobody: [&str; 0] = [];
    let name_alone = project(
        "",
        &[("io.toml", &broker("username = \"line\"\npassword = \"\"\n"))],
    );
    assert_eq!(open(&name_alone, ELSEWHERE, COMPUTER), nobody);

    let settings = broker("username = \"line\"\npassword = \"secret\"\n");
    let (_, params) = settings.split_once("[io.params]\n").expect("the settings");
    let off = format!(
        "[io]\n\n[[io.drivers]]\nname = \"mqtt\"\nenabled = false\n\n[io.drivers.params]\n{params}"
    );
    let off = project("", &[("io.toml", &off)]);
    assert_eq!(
        open(&off, ELSEWHERE, COMPUTER),
        ["MQTT broker at 10.0.1.5:1883"]
    );

    let server = project(
        &section("opcua_client", true),
        &[("opcua_client.toml", OPCUA)],
    );
    assert_eq!(open(&server, ELSEWHERE, COMPUTER), ["Tank server"]);
    assert_eq!(open(&server, ELSEWHERE, CHIP), nobody);
    let server_off = project(
        &section("opcua_client", false),
        &[("opcua_client.toml", OPCUA)],
    );
    assert_eq!(open(&server_off, ELSEWHERE, COMPUTER), nobody);

    let plc = project(&section("s7", true), &[("s7.toml", S7)]);
    assert_eq!(open(&plc, ELSEWHERE, COMPUTER), nobody);
}

/// What the runtime `Packing` could not take of the project in `project`.
fn left(project: &TempFolder, endpoint: &str, platform: &str, answered: bool) -> Option<String> {
    let brought = of_project(&project.path).expect("the project's clients");
    left_behind(
        "Packing",
        &project.path,
        endpoint,
        platform,
        &brought,
        answered,
    )
}

/// The sentences of specification 25 §6.1. Catches a Download that says nothing although the program
/// runs without its PLCs, and one that names a device which the project has turned off.
#[test]
fn a_runtime_of_an_older_trust_is_named_with_what_it_did_not_take() {
    let sections = format!(
        "{}{}{}",
        section("enip", true),
        section("s7", true),
        section("opcua_client", false)
    );
    let files = [
        ("s7.toml", S7),
        ("enip.toml", ENIP),
        ("opcua_client.toml", OPCUA),
    ];
    let both = project(&sections, &files);
    assert_eq!(
        left(&both, ELSEWHERE, COMPUTER, false).as_deref(),
        Some(
            "The runtime Packing runs an older truST, which did not take Oven and Press line. Update truST \
             there, then download again."
        )
    );
    assert_eq!(left(&both, ELSEWHERE, COMPUTER, true), None, "it took them");

    let addresses = project("\n[runtime.sockets]\nconnect = [\"10.0.1.7:2000\"]\n", &[]);
    assert_eq!(
        left(&addresses, ELSEWHERE, COMPUTER, false).as_deref(),
        Some(
            "The runtime Packing runs an older truST, which did not take the addresses that its program may \
             reach. Update truST there, then download again."
        )
    );
    let nothing = project("", &[]);
    assert_eq!(left(&nothing, ELSEWHERE, COMPUTER, false), None);
}

/// A runtime of an older truST that runs from the project's own files has the devices already. Catches a
/// message that tells the user to update a runtime which misses nothing.
#[test]
fn a_runtime_that_runs_from_the_projects_files_misses_nothing() {
    let project = project(&section("s7", true), &[("s7.toml", S7)]);
    let here = "tcp://127.0.0.1:9901";
    assert!(left(&project, here, COMPUTER, false).is_some());
    let note = json!({ "schema_version": 1, "endpoint": here, "pid": 1 });
    let path = endpoint_file_path(&project.path);
    fs::create_dir_all(path.parent().expect("a folder")).expect("the note's folder");
    fs::write(path, note.to_string()).expect("the runtime's note");
    assert_eq!(left(&project, here, COMPUTER, false), None);
}

/// Specification 25 §6.1: a chip has no client for other controllers and servers. Catches a program
/// that runs without its PLC while the message says only that it was downloaded, and an update offered
/// that would not help.
#[test]
fn a_chip_names_every_kind_that_it_cannot_reach() {
    let one = project(&section("s7", true), &[("s7.toml", S7)]);
    assert_eq!(
        left(&one, ELSEWHERE, CHIP, false).as_deref(),
        Some("This chip reaches no Siemens S7 PLC, so the program runs without Oven.")
    );
    let sections = format!("{}{}", section("s7", true), section("enip", true));
    let two = project(&sections, &[("s7.toml", S7), ("enip.toml", ENIP)]);
    assert_eq!(
        left(&two, ELSEWHERE, CHIP, false).as_deref(),
        Some(
            "This chip reaches no Siemens S7 PLC, so the program runs without Oven. This chip \
             reaches no Rockwell Logix PLC, so the program runs without Press line."
        )
    );
    let addresses = ProjectClients {
        files: None,
        sockets: Some(SocketLists {
            connect: vec![json!("10.0.1.7:2000")],
            ..SocketLists::default()
        }),
    };
    let empty = project("", &[]);
    let said = left_behind("Packing", &empty.path, ELSEWHERE, CHIP, &addresses, false);
    assert_eq!(said, None);
}
