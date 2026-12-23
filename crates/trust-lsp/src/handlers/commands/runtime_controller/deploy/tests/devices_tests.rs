//! What a Download does with the devices of a project (specification 25 §6.1; specification 34 §11.2,
//! "A computer takes the project's clients"), against a runtime's control endpoint.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::{json, Value};
use trust_runtime::control::offline_fleet_topology_json;

use super::super::super::super::run_targets::fake_runtime::FakeRuntime;
use super::super::super::{answer, connect};
use super::super::{transfer, DeployArgs};
use super::{PROGRAM, PROGRAM_SHA256, TRANSFER};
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
    let state = ServerState::new();
    let mut request = target(&state, runtime, &project.0);
    let shown = answer(&state, request.clone()).expect("the bar");
    request["control"] = json!("download");
    request["expected"] = shown["expected"].clone();
    request["confirmed"] = json!(true);
    let args: DeployArgs = serde_json::from_value(request).expect("the arguments");
    let reply = transfer(&state, &args, |_, _, _| Ok(PROGRAM.to_vec())).expect("downloaded");
    let sent = runtime.requests();
    let install = sent
        .iter()
        .find(|request| request["type"] == "program.install");
    let message = reply["message"].as_str().expect("a message").to_owned();
    (message, install.expect("the install")["params"].clone())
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
