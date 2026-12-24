//! What a Download does with the devices of a project (specification 25 §6.1; specification 34 §11.2,
//! "A computer takes the project's clients"), against a runtime's control endpoint.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde_json::{json, Value};
use trust_runtime::control::offline_fleet_topology_json;
use trust_runtime::search::project_choices::{self, device_checksum, Elsewhere};

use super::super::super::super::run_targets::fake_runtime::FakeRuntime;
use super::super::super::{answer, connect};
use super::super::{deliver, DeployArgs};
use super::{Change, EARLIER_SHA256, NAMED, PROGRAM, PROGRAM_SHA256, TRANSFER};
use crate::state::ServerState;

const S7: &str = "[[connections]]\nname = \"Oven\"\nhost = \"10.0.1.7\"\nslot = 1\n\n\
    [[connections.points]]\nvar = \"oven_speed\"\naddress = \"DB10.DBD4\"\ntype = \"REAL\"\n";

const SECTIONS: &str = "\n[runtime.s7]\nenabled = true\n\n\
    [runtime.sockets]\nconnect = [\"10.0.1.9:2000\"]\nlisten = [2001]\n";

/// A project folder with the settings of an example, `sections` after them, and `files`; it goes with
/// the test.
struct Project(std::path::PathBuf);

impl Project {
    fn new(sections: &str, files: &[(&str, &str)]) -> Self {
        let folder = trust_test_support::unique_temp_path("trust-lsp-download");
        std::fs::create_dir_all(&folder).expect("the project's folder");
        let example = Path::new(super::FOLDER).join("runtime.toml");
        let runtime = std::fs::read_to_string(example).expect("the example's runtime.toml");
        std::fs::write(folder.join("runtime.toml"), format!("{runtime}{sections}"))
            .expect("runtime.toml");
        for (path, text) in files {
            std::fs::write(folder.join(path), text).expect("a file of the project");
        }
        Self(folder)
    }

    fn topology(&self) -> Value {
        offline_fleet_topology_json(&self.0).expect("what a runtime with these files reports")
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A stopped runtime on `platform` without a program, which reports `topology`. After an install it
/// names the clients that it took when it `knows_clients`.
fn runtime(platform: &'static str, topology: Value, knows_clients: bool) -> FakeRuntime {
    let installed = AtomicBool::new(false);
    FakeRuntime::start(move |request| {
        let identity = json!({ "sequence": 1, "program_sha256": PROGRAM_SHA256, "bytes": 15 });
        let result = match request["type"].as_str().unwrap_or_default() {
            "status" => json!({
                "state": "stopped",
                "runtime_id": "runtime-1",
                "access": { "role": "admin" },
                "program_control": "keeps_control",
                "debug_enabled": true,
                "debug_hold": null,
                "fault": null,
                "platform": platform,
                "simulation_enabled": false,
            }),
            "fleet.topology" => topology.clone(),
            "program.active" if installed.load(Ordering::SeqCst) => json!({ "active": identity }),
            "program.active" => json!({ "active": null }),
            "transfer.begin" => {
                json!({ "transfer": TRANSFER, "part_bytes": 4096, "next_offset": 0 })
            }
            "transfer.part" => json!({ "next_offset": PROGRAM.len() }),
            "program.install" => {
                installed.store(true, Ordering::SeqCst);
                let mut reply = identity;
                reply["status"] = json!("installed");
                if let Some(clients) = request["params"]["clients"].as_object()
                    && knows_clients
                {
                    reply["clients"] = clients.keys().map(|name| json!(name)).collect();
                }
                reply
            }
            _ => json!({}),
        };
        Some(json!({ "id": request["id"], "ok": true, "result": result }).to_string())
    })
}

/// The target `Packing`, connected, with the project in `folder`.
fn target(state: &ServerState, runtime: &FakeRuntime, folder: &Path) -> Value {
    let reply = connect(state, json!({ "endpoint": runtime.endpoint })).expect("an answer");
    assert_eq!(reply["outcome"], "connected", "{reply}");
    json!({
        "owner": "session",
        "name": "Packing",
        "endpoint": runtime.endpoint,
        "project": "Bottling",
        "folder": folder,
    })
}

/// Downloads `project` to `runtime`, and gives the message and what `program.install` was sent.
fn downloaded(runtime: &FakeRuntime, project: &Project) -> (String, Value) {
    let message = sent_to(runtime, project, "session", "download");
    let sent = runtime.requests();
    let install = sent
        .iter()
        .find(|request| request["type"] == "program.install");
    (message, install.expect("the install")["params"].clone())
}

/// Sends `project` with the button `control` to `runtime` of `owner`, and gives the message.
fn sent_to(runtime: &FakeRuntime, project: &Project, owner: &str, control: &str) -> String {
    let state = ServerState::new();
    let mut request = target(&state, runtime, &project.0);
    request["owner"] = json!(owner);
    request["process"] = json!("running");
    let shown = answer(&state, request.clone()).expect("the bar");
    request["control"] = json!(control);
    request["expected"] = shown["expected"].clone();
    request["confirmed"] = json!(true);
    let args: DeployArgs = serde_json::from_value(request).expect("the arguments");
    let reply = deliver(&state, &args, |_, _, _| Ok(PROGRAM.to_vec())).expect("delivered");
    reply["message"].as_str().expect("a message").to_owned()
}

/// What `project` remembers of the runtimes elsewhere.
fn remembered(project: &Project) -> Vec<Elsewhere> {
    project_choices::runtimes(&project.0).expect("the project's memory")
}

/// Wrong behaviour caught: a Download that leaves the project's PLC and its allowed addresses behind, so
/// that the program runs without them and nobody says so.
#[test]
fn a_download_brings_the_projects_clients_and_allowed_addresses() {
    let project = Project::new(SECTIONS, &[("s7.toml", S7)]);
    let runtime = runtime("linux-aarch64", json!({}), true);
    let (message, install) = downloaded(&runtime, &project);
    assert_eq!(
        install,
        json!({
            "transfer": TRANSFER,
            "clients": { "s7": S7 },
            "sockets": { "connect": ["10.0.1.9:2000"], "listen": [2001] },
        })
    );
    assert_eq!(message, "Downloaded. Start runs it.");
}

/// Wrong behaviour caught: a runtime of an older truST that takes the program alone, while the message
/// says that all is well.
#[test]
fn a_download_to_an_older_runtime_names_what_it_did_not_take() {
    let project = Project::new(SECTIONS, &[("s7.toml", S7)]);
    let runtime = runtime("linux-aarch64", json!({}), false);
    let (message, _) = downloaded(&runtime, &project);
    assert_eq!(
        message,
        "Downloaded. Start runs it. The runtime Packing runs an older truST, which did not take Oven. Update \
         truST there, then download again."
    );
}

/// Wrong behaviour caught: the files of clients sent to a chip, which has none, and a program that runs
/// there without its PLC while the message says nothing of it.
#[test]
fn a_download_to_a_chip_brings_no_client_and_names_the_plc() {
    let project = Project::new(SECTIONS, &[("s7.toml", S7)]);
    let runtime = runtime("esp32c6", json!({}), false);
    let (message, install) = downloaded(&runtime, &project);
    assert_eq!(install, json!({ "transfer": TRANSFER }));
    assert_eq!(
        message,
        "Downloaded. Start runs it. This chip reaches no Siemens S7 PLC, so the program runs \
         without Oven."
    );
}

/// The question of the Download to a runtime on `platform` that has no program and the devices of
/// `there`, and the kinds of the requests that it was asked.
fn first_download(platform: &'static str, there: &Project) -> (Value, Vec<Value>) {
    let project = Project::new("", &[]);
    let runtime = runtime(platform, there.topology(), true);
    let state = ServerState::new();
    let shown = answer(&state, target(&state, &runtime, &project.0)).expect("the bar");
    let asked = runtime.requests();
    let asked = asked.iter().map(|request| request["type"].clone());
    (shown["bar"]["download"]["confirm"].clone(), asked.collect())
}

/// Wrong behaviour caught: devices that somebody set up on a runtime, replaced by a first Download
/// without a question; a question about a new installation; and a chip that is asked for a report which
/// tells nothing here, because it gets its devices with its program.
#[test]
fn a_first_download_asks_before_it_replaces_devices() {
    let modbus = "[io]\ndriver = \"modbus-tcp\"\n\n[io.params]\naddress = \"10.0.1.6:502\"\n";
    let device = Project::new("", &[("io.toml", modbus)]);
    let (question, _) = first_download("linux-aarch64", &device);
    assert_eq!(
        question,
        "Download project Bottling to Packing? It replaces the devices that are set up there."
    );
    let new = Project::new(
        "",
        &[("io.toml", "[io]\ndriver = \"loopback\"\n\n[io.params]\n")],
    );
    let (question, _) = first_download("linux-aarch64", &new);
    assert_eq!(question, Value::Null);
    let (question, asked) = first_download("esp32c6", &device);
    assert_eq!(question, Value::Null);
    assert!(!asked.contains(&json!("fleet.topology")), "{asked:?}");
}

/// Specification 25 §5.6: the project remembers the runtime by its address, with the resource and the program
/// that it got last. The example's resource is `RetainRes`. Wrong behaviour caught: a device that is added at
/// a runtime with this very project and is refused, because nobody knows whose project it has.
#[test]
fn a_project_remembers_which_program_a_runtime_got() {
    let project = Project::new("", &[]);
    let runtime = runtime("linux-aarch64", json!({}), true);
    downloaded(&runtime, &project);
    downloaded(&runtime, &project);
    let got = |program: &str| Elsewhere {
        address: runtime.endpoint.clone(),
        resource: "RetainRes".to_owned(),
        program: program.to_owned(),
        devices: Vec::new(),
    };
    assert_eq!(remembered(&project), [got(PROGRAM_SHA256)]);
}

/// Specification 25 §5.6: the project remembers the devices that a Download brought, by their settings without
/// the passwords; a chip gets no client (specification 34 §11.2). Wrong behaviour caught: a chip whose devices
/// all read `Not active yet` after their Download; a PLC that the canvas shows as brought to a chip; and
/// something in the project's memory that a password can be guessed from.
#[test]
fn a_project_remembers_the_devices_that_a_runtime_got() {
    let io = |password: &str| {
        format!(
            "[[io.drivers]]\nname = \"modbus-tcp\"\n[io.drivers.params]\naddress = \"10.0.1.6:502\"\n\n\
             [[io.drivers]]\nname = \"mqtt\"\nenabled = false\n[io.drivers.params]\nbroker = \
             \"10.0.1.5:1883\"\npassword = \"{password}\"\n"
        )
    };
    let modbus = json!({ "address": "10.0.1.6:502" });
    let mqtt = json!({ "broker": "10.0.1.5:1883", "password": "<redacted>" });
    let of_io = [
        device_checksum("modbus_tcp", false, Some(&modbus)),
        device_checksum("mqtt", true, Some(&mqtt)),
    ];
    for (platform, password, clients) in [
        ("esp32c6", "synthetic-1", 0),
        ("esp32c6", "synthetic-2", 0),
        ("linux-aarch64", "synthetic-1", 1),
    ] {
        let project = Project::new(SECTIONS, &[("s7.toml", S7), ("io.toml", &io(password))]);
        let runtime = runtime(platform, json!({}), true);
        downloaded(&runtime, &project);
        let known = remembered(&project).remove(0);
        let (drivers, others) = known.devices.split_at(2);
        assert_eq!(drivers, of_io, "{platform}");
        assert_eq!(others.len(), clients, "{platform}");
    }
}

/// Specification 34 §11.3: a runtime that installs a changed program runs it after a stop too; one that has it
/// in its memory only runs the program from before then. Wrong behaviour caught: a stopped runtime that is
/// taken for one with another project, because the project remembers a program that is not installed.
#[test]
fn an_online_change_is_remembered_when_the_runtime_keeps_it() {
    for (change, program) in [
        (Change::Installed, PROGRAM_SHA256),
        (Change::InMemory, EARLIER_SHA256),
        (Change::NotInstalled("disk full"), EARLIER_SHA256),
    ] {
        let project = Project::new("", &[]);
        let runtime = super::runtime("running", "linux-x86_64", &Arc::default(), false, change);
        let devices = ["a device".to_owned()];
        let before = project_choices::Delivered {
            resource: NAMED,
            program: Some(EARLIER_SHA256),
            devices: Some(&devices),
        };
        project_choices::remember_runtime(&project.0, &runtime.endpoint, Some(before))
            .expect("the first download");
        sent_to(&runtime, &project, "session", "onlineChange");
        let known = remembered(&project).remove(0);
        assert_eq!(known.program, program);
        assert_eq!(known.devices, devices, "it brings the program alone");
        // The project was renamed since: its example is `RetainRes`, and the runtime goes by its old name
        // until its next start.
        assert_eq!(known.resource, NAMED);
    }

    // A runtime that this computer manages has a project of its own, which needs no note.
    let own = Project::new("", &[]);
    let filling = super::runtime(
        "running",
        "linux-x86_64",
        &Arc::default(),
        false,
        Change::Installed,
    );
    sent_to(&filling, &own, "managed", "onlineChange");
    assert_eq!(remembered(&own), []);
}

/// Wrong behaviour caught: a program that is installed, whose project could not note it, and nobody says so.
#[test]
fn a_download_that_the_project_cannot_note_says_so() {
    let project = Project::new("", &[]);
    std::fs::create_dir_all(project.0.join(".trust-runtime")).expect("its folder");
    std::fs::write(project_choices::path(&project.0), "[discover\n").expect("a broken file");
    let runtime = runtime("linux-aarch64", json!({}), true);
    let (message, _) = downloaded(&runtime, &project);
    assert!(
        message.starts_with(
            "Downloaded. Start runs it. The project cannot remember this runtime, so its devices may not show there: "
        ),
        "{message}"
    );
}
