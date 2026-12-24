//! The clients that a download brings (specification 34 §11.2, "A computer takes the project's
//! clients"). Every expected file is worked out by hand from that section: which clients run
//! afterwards, where their files lie, and what stays the computer's own. The program is a program
//! image, so the tests need the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`.

use std::path::PathBuf;

use super::*;
use crate::deployment::program_store::tests::compile;

/// The start of every `runtime.toml` of these tests.
pub(in crate::deployment) const RUNTIME: &str = r#"[bundle]
version = 1

[resource]
name = "main"
cycle_interval_ms = 100

[runtime.control]
endpoint = "unix:///tmp/trust-runtime.sock"
mode = "production"
debug_enabled = false

[runtime.log]
level = "info"

[runtime.retain]
mode = "none"
save_interval_ms = 1000

[runtime.watchdog]
enabled = false
timeout_ms = 5000
action = "halt"

[runtime.fault]
policy = "halt"
"#;

/// A program with one variable for each client of these tests.
pub(in crate::deployment) const PROGRAM: &str = "
VAR_GLOBAL
    press_speed : REAL;
    line_speed : REAL;
    oven_ready : BOOL;
    tank_level : REAL;
END_VAR

PROGRAM Main
END_PROGRAM
";

pub(in crate::deployment) const S7: &str = r#"[[connections]]
name = "press"
host = "10.0.1.7"
slot = 1

[[connections.points]]
var = "press_speed"
address = "DB10.DBD4"
type = "REAL"
"#;

pub(in crate::deployment) const ENIP: &str = r#"[[connections]]
name = "line"
host = "192.168.1.10"

[[connections.points]]
var = "line_speed"
tag = "Line_Speed"
access = "read"
"#;

const ADS: &str = r#"[[connections]]
name = "oven"
target_net_id = "5.23.91.12.1.1"
host = "192.0.2.10"

[[connections.points]]
symbol = "MAIN.Ready"
var = "oven_ready"
type = "BOOL"
access = "read"
"#;

const OPCUA: &str = r#"[[connections]]
name = "tank"
endpoint_url = "opc.tcp://127.0.0.1:4840/tank"
security_policy = "none"
security_mode = "none"
auth = "anonymous"
trust_server_certificate = false

[[connections.points]]
var = "tank_level"
node_id = "ns=2;s=Tank.Level"
type = "REAL"
access = "read"
"#;

/// A new project folder with the test runtime, `sections` after it, and `files`.
fn folder(name: &str, sections: &str, files: &[(&str, &str)]) -> PathBuf {
    let folder = trust_test_support::unique_temp_path(&format!("trust-download-clients-{name}"));
    fs::create_dir_all(&folder).expect("create the project folder");
    fs::write(folder.join(RUNTIME_TOML), format!("{RUNTIME}{sections}")).expect("runtime.toml");
    for (path, text) in files {
        let path = folder.join(path);
        fs::create_dir_all(path.parent().expect("a folder")).expect("create the file's folder");
        fs::write(path, text).expect("write a file");
    }
    folder
}

/// A request that brings `files` and leaves the allowed addresses alone.
fn bringing(files: &[(ProjectClient, &str)]) -> ProjectClients {
    let files = files
        .iter()
        .map(|(client, text)| (*client, (*text).to_owned()));
    ProjectClients {
        files: Some(files.collect()),
        sockets: None,
    }
}

/// What the deployment of the request `brought` writes into and takes from `project`.
fn added(
    project: &Path,
    brought: &ProjectClients,
) -> Result<(Payload, Vec<ProjectClient>), String> {
    let mut payload = Payload::default();
    add_to(&mut payload, project, &compile(PROGRAM), brought)
        .map(|taken| (payload, taken))
        .map_err(|error| error.to_string())
}

/// The text that `payload` writes at `path`.
fn written<'a>(payload: &'a Payload, path: &str) -> &'a str {
    let file = payload.files.iter().find(|file| file.path == path);
    let file = file.unwrap_or_else(|| panic!("nothing is written at {path}: {payload:?}"));
    std::str::from_utf8(&file.bytes).expect("a text file")
}

fn toml_of(text: &str) -> toml::Table {
    text.parse()
        .unwrap_or_else(|error| panic!("{error}\n{text}"))
}

/// The project turns S7 on with a file of its own name, and OPC UA; EtherNet/IP has a section and a
/// file but is off. Wrong behaviour caught: a tool that sends a client that the project does not
/// use, one that looks for a file at the default path only, and one that sends the entries of the
/// lists in another form than the file has them (a port as a text).
#[test]
fn a_project_brings_the_clients_that_it_turns_on_and_its_allowed_addresses() {
    let sections = r#"
[runtime.s7]
enabled = true
config_path = "plc/siemens.toml"

[runtime.enip]
enabled = false

[runtime.opcua_client]
enabled = true

[runtime.sockets]
connect = ["10.0.1.0/24:102"]
listen = [2000, "192.168.10.5:2222"]
"#;
    let files = [
        ("plc/siemens.toml", S7),
        ("enip.toml", ENIP),
        ("opcua_client.toml", OPCUA),
    ];
    let project = folder("of-project", sections, &files);
    let expected = ProjectClients {
        files: Some(vec![
            (ProjectClient::S7, S7.to_owned()),
            (ProjectClient::OpcUaClient, OPCUA.to_owned()),
        ]),
        sockets: Some(SocketLists {
            connect: vec![json!("10.0.1.0/24:102")],
            listen: vec![json!(2000), json!("192.168.10.5:2222")],
        }),
    };
    assert_eq!(of_project(&project).expect("the project is read"), expected);
    fs::remove_file(project.join("plc/siemens.toml")).expect("remove the file");
    let missing = of_project(&project).expect_err("a client without its file");
    assert!(missing.to_string().contains("siemens.toml"), "{missing}");
    let _ = fs::remove_dir_all(project);
}

/// A computer without a client takes all four. Each file lies at its default path, except that of
/// OPC UA, whose section on the computer names another path and another poll interval: both stay.
/// Wrong behaviour caught: a file at the project's path instead of the computer's, a section that
/// loses the computer's own settings, and a client that is named but left off.
#[test]
fn a_computer_takes_every_client_at_its_own_paths() {
    let own = r#"
[runtime.opcua_client]
enabled = false
config_path = "clients/opc.toml"
poll_interval_ms = 250
"#;
    let computer = folder("takes", own, &[]);
    let all = [
        (ProjectClient::S7, S7),
        (ProjectClient::Enip, ENIP),
        (ProjectClient::Ads, ADS),
        (ProjectClient::OpcUaClient, OPCUA),
    ];
    let (payload, taken) = added(&computer, &bringing(&all)).expect("the clients fit the program");
    assert_eq!(taken, ProjectClient::ALL);
    let paths: Vec<&str> = payload
        .files
        .iter()
        .map(|file| file.path.as_str())
        .collect();
    let expected = [
        "s7.toml",
        "enip.toml",
        "ads.toml",
        "clients/opc.toml",
        RUNTIME_TOML,
    ];
    assert_eq!(
        paths, expected,
        "a client's file before the file that names it"
    );
    assert_eq!(payload.removed, Vec::<String>::new());
    assert_eq!(written(&payload, "s7.toml"), S7);
    assert_eq!(written(&payload, "enip.toml"), ENIP);
    assert_eq!(written(&payload, "ads.toml"), ADS);
    assert_eq!(written(&payload, "clients/opc.toml"), OPCUA);
    let expected = format!(
        "{RUNTIME}{}\n[runtime.s7]\nenabled = true\n\n[runtime.enip]\nenabled = true\n\n\
         [runtime.ads]\nenabled = true\n",
        own.replace("enabled = false", "enabled = true")
    );
    assert_eq!(toml_of(written(&payload, RUNTIME_TOML)), toml_of(&expected));
    let _ = fs::remove_dir_all(computer);
}

/// The project has S7 alone. The computer runs EtherNet/IP, which goes with its file, and has OPC UA
/// turned off, which stays as it is, file included. Wrong behaviour caught: a device of an earlier
/// project that goes on being read and written, and a client that the computer's owner turned off
/// and that a download throws away.
#[test]
fn a_client_that_the_project_leaves_out_goes_and_one_that_is_off_stays() {
    let own = r#"
[runtime.enip]
enabled = true
config_path = "plc/line.toml"

[runtime.opcua_client]
enabled = false
"#;
    let files = [("plc/line.toml", ENIP), ("opcua_client.toml", OPCUA)];
    let computer = folder("leaves-out", own, &files);
    let (payload, taken) =
        added(&computer, &bringing(&[(ProjectClient::S7, S7)])).expect("S7 fits the program");
    assert_eq!(taken, [ProjectClient::S7]);
    assert_eq!(payload.removed, ["plc/line.toml"]);
    let paths: Vec<&str> = payload
        .files
        .iter()
        .map(|file| file.path.as_str())
        .collect();
    assert_eq!(paths, ["s7.toml", RUNTIME_TOML]);
    let expected = format!(
        "{RUNTIME}\n[runtime.opcua_client]\nenabled = false\n\n[runtime.s7]\nenabled = true\n"
    );
    assert_eq!(toml_of(written(&payload, RUNTIME_TOML)), toml_of(&expected));
    let _ = fs::remove_dir_all(computer);
}

/// A runtime that runs from the project's own folder already holds what the request brings: nothing
/// is written and nothing goes, the client that is off there included. Wrong behaviour caught: a
/// download that rewrites the files that the user has open in the editor, or that removes a client
/// which the user turned off for a moment.
#[test]
fn a_download_into_the_projects_own_folder_changes_none_of_its_files() {
    let sections = r#"
[runtime.s7]
enabled = true

[runtime.enip]
enabled = false

[runtime.sockets]
connect = ["10.0.1.7:102"]
listen = [2000]
"#;
    let project = folder("own", sections, &[("s7.toml", S7), ("enip.toml", ENIP)]);
    let brought = of_project(&project).expect("the project is read");
    let (payload, taken) = added(&project, &brought).expect("the project fits its program");
    assert_eq!(taken, [ProjectClient::S7]);
    assert_eq!(payload, Payload::default());
    let _ = fs::remove_dir_all(project);
}

/// A request without the members changes no client and no address, and one without `sockets` leaves
/// the addresses. Wrong behaviour caught: an install of an older tool that takes the computer's
/// clients away.
#[test]
fn a_request_without_the_members_changes_none_of_them() {
    let own = "\n[runtime.s7]\nenabled = true\n\n[runtime.sockets]\nconnect = [\"10.0.1.7:102\"]\n";
    let computer = folder("without", own, &[("s7.toml", S7)]);
    let nothing = added(&computer, &ProjectClients::default());
    assert_eq!(nothing, Ok((Payload::default(), Vec::new())));
    let same_client = added(&computer, &bringing(&[(ProjectClient::S7, S7)]));
    assert_eq!(
        same_client,
        Ok((Payload::default(), vec![ProjectClient::S7]))
    );
    let _ = fs::remove_dir_all(computer);
}

/// `runtime.toml` after the lists of a project with the addresses `connect` and the ports `listen`
/// were brought to a computer with the table `own`; `None` when the file is not written.
fn with_lists(own: &str, connect: &[Json], listen: &[Json]) -> Option<toml::Table> {
    let computer = folder("sockets", own, &[]);
    let brought = ProjectClients {
        files: None,
        sockets: Some(SocketLists {
            connect: connect.to_vec(),
            listen: listen.to_vec(),
        }),
    };
    let (payload, taken) = added(&computer, &brought).expect("the lists are taken");
    assert_eq!(taken, [], "the lists name no client");
    let _ = fs::remove_dir_all(computer);
    let file = payload
        .files
        .iter()
        .find(|file| file.path == RUNTIME_TOML)?;
    Some(toml_of(std::str::from_utf8(&file.bytes).expect("a text")))
}

/// The computer takes both lists as the project has them. Wrong behaviour caught: lists that are
/// joined, so that a program reaches what only an earlier project allowed; a port that becomes a
/// text; and a list that stays because the project's is empty.
#[test]
fn a_computer_takes_both_lists_of_allowed_addresses_as_they_are() {
    let own = "\n[runtime.sockets]\nconnect = [\"10.0.9.9:80\"]\nlisten = [2000]\n";
    let expected = |table: &str| Some(toml_of(&format!("{RUNTIME}{table}")));
    let address = json!("10.0.1.7:102");
    assert_eq!(
        with_lists(
            "",
            std::slice::from_ref(&address),
            &[json!(2001), json!("192.168.10.5:2222")]
        ),
        expected("\n[runtime.sockets]\nconnect = [\"10.0.1.7:102\"]\nlisten = [2001, \"192.168.10.5:2222\"]\n")
    );
    assert_eq!(
        with_lists(own, &[address], &[]),
        expected("\n[runtime.sockets]\nconnect = [\"10.0.1.7:102\"]\n")
    );
    assert_eq!(with_lists(own, &[], &[]), expected(""));
    assert_eq!(
        with_lists(own, &[json!("10.0.9.9:80")], &[json!(2000)]),
        None
    );
    assert_eq!(with_lists("", &[], &[]), None);
}

/// What a computer refuses, with the client and the reason, before anything is written: a variable
/// that the program does not have, a file that its reader refuses, an address that no list can
/// hold, and a path out of the folder, for a client that comes and for one that goes. Wrong
/// behaviour caught: a program that is installed and then does not start, and an install that
/// writes or removes a file outside its project.
#[test]
fn a_client_that_does_not_fit_is_refused_with_its_name_and_the_reason() {
    let computer = folder("refuses", "", &[]);
    let refusal = |brought: &ProjectClients| added(&computer, brought).expect_err("a refusal");

    let unknown = S7.replace("press_speed", "press_pressure");
    let unknown = refusal(&bringing(&[(ProjectClient::S7, &unknown)]));
    assert!(
        unknown.starts_with("the S7 client of the project: ") && unknown.contains("press_pressure"),
        "{unknown}"
    );
    let unknown = ENIP.replace("line_speed", "line_pressure");
    let both = bringing(&[(ProjectClient::S7, S7), (ProjectClient::Enip, &unknown)]);
    let unknown = refusal(&both);
    assert!(
        unknown.starts_with("the EtherNet/IP client of the project: ")
            && unknown.contains("line_pressure"),
        "the client that is wrong, not the first one: {unknown}"
    );
    let broken = refusal(&bringing(&[(ProjectClient::Ads, "connections = 1\n")]));
    assert!(
        broken.starts_with("the ADS client of the project: "),
        "{broken}"
    );
    let lists = SocketLists {
        connect: vec![json!("no address at all")],
        listen: Vec::new(),
    };
    let address = refusal(&ProjectClients {
        files: None,
        sockets: Some(lists),
    });
    assert!(address.contains("no address at all"), "{address}");
    assert_eq!(
        fs::read_to_string(computer.join(RUNTIME_TOML)).expect("runtime.toml"),
        RUNTIME,
        "a refusal changes nothing"
    );
    let _ = fs::remove_dir_all(computer);

    for on in [true, false] {
        let own = format!("\n[runtime.s7]\nenabled = {on}\nconfig_path = \"../s7.toml\"\n");
        let computer = folder("path", &own, &[]);
        let coming = added(&computer, &bringing(&[(ProjectClient::S7, S7)]));
        let coming = coming.expect_err("a path out of the folder");
        assert!(coming.contains("runtime.s7.config_path"), "{coming}");
        let going = added(&computer, &bringing(&[]));
        assert_eq!(going.is_err(), on, "only a client that runs there goes");
        let _ = fs::remove_dir_all(computer);
    }
}

/// A computer whose folder holds no `runtime.toml` runs nothing that could take a client. Wrong
/// behaviour caught: files of a client written beside a runtime that never reads them, with a reply
/// that says that it took them.
#[test]
fn a_folder_without_a_runtime_toml_refuses_the_clients() {
    let computer = folder("no-runtime", "", &[]);
    fs::remove_file(computer.join(RUNTIME_TOML)).expect("remove runtime.toml");
    let refused = added(&computer, &bringing(&[(ProjectClient::S7, S7)])).expect_err("a refusal");
    assert!(refused.contains("holds no runtime.toml"), "{refused}");
    let _ = fs::remove_dir_all(computer);
}
