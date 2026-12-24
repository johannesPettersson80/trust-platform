//! What the settings say of a change, before and after it is saved: when it is used, and the button for it
//! (specification 25 §5.9, "When a change is used"). Every sentence is taken from that table by hand.

use serde_json::{json, Value};
use trust_devices::engine::DevicesEngine;
use trust_devices::in_use::InUse;
use trust_devices::session::KnownRuntime;
use trust_devices::settings::{SettingsOwner, SettingsScope};
use trust_devices::view::types::{Action, Emphasis, ItemId, Op, UiOp};

use super::tests::{find, Project, RUNTIME};
use super::{perform, SettingsRequest};

const METER: &str = "[[io.drivers]]\nname = 'modbus-tcp'\n[io.drivers.params]\naddress = \
                     '192.168.1.50:502'\ninput_points = [{ name = 'Value', address = 0, image_offset = 0 \
                     }]\noutput_points = []\n";

const DOWNLOAD: &str = "The runtime Packing gets a saved change with the next download.";
const RESTART: &str =
    "The runtime Packing keeps running with its current settings until you restart it.";

fn button(id: &str, label: &str) -> Action {
    Action {
        id: id.to_owned(),
        label: label.to_owned(),
        enabled: true,
        reason: None,
        emphasis: Emphasis::Secondary,
        confirm: None,
        op: Op::Ui { ui: UiOp::Refresh },
    }
}

/// `project` as the run target `Packing` has it: a copy, on a computer that answers.
fn scope(project: &Project, owner: SettingsOwner) -> SettingsScope {
    let packing = KnownRuntime {
        id: ItemId("runtime:packing".to_owned()),
        name: "Packing".to_owned(),
        base_name: "Packing".to_owned(),
        control_endpoint: Some("tls://192.168.10.31:9901".to_owned()),
        answers: true,
        folder: Some(project.0.clone()),
        runs_copy: true,
        simulator: false,
        chip: false,
        system: "linux".to_owned(),
        actions: vec![button("restart", "Restart"), button("transfer", "Download")],
        catalog: None,
        connections: Vec::new(),
    };
    SettingsScope {
        in_use: InUse::of(&packing),
        simulator: false,
        ..project.scope(owner)
    }
}

/// `mode` with the changes `(document, key, value)`.
fn change(
    project: &Project,
    owner: &SettingsOwner,
    mode: &str,
    changes: &[(&str, &str, &str)],
) -> Value {
    let scope = scope(project, owner.clone());
    let ask = |mut body: Value| {
        body["session"] = json!("test");
        let request: SettingsRequest = serde_json::from_value(body).expect("a request");
        let answer = perform(&DevicesEngine::new(), &request, &scope).expect("an answer");
        serde_json::to_value(answer).expect("JSON")
    };
    let shown = ask(json!({ "mode": "open" }));
    let changes: Vec<Value> = changes
        .iter()
        .map(|(document, key, value)| {
            let row = find(&shown, key).unwrap_or_else(|| panic!("no setting {key}"));
            json!({ "document": document, "id": row["id"], "op": "set", "value": value })
        })
        .collect();
    ask(json!({ "mode": mode, "revision": shown["revision"], "changes": changes }))
}

/// The cycle comes to a run target with the next download, its web pages never do, and a save of both says
/// both. Catches one sentence for everything, which promises the user a web page that stays as it was.
#[test]
fn each_change_of_a_runtime_says_what_becomes_of_it() {
    let web_pages = "\n[runtime.web]\nenabled = true\nlisten = '127.0.0.1:8080'\n";
    let project = Project::with("runtime.toml", &format!("{RUNTIME}{web_pages}"));
    let cycle = ("runtime.toml", "resource.cycle_interval_ms", "50");
    let web = ("runtime.toml", "runtime.web.listen", "0.0.0.0:80");
    let there =
        "This belongs to the computer of the runtime Packing, so a download does not bring it. \
                 Change it there too, in its file runtime.toml.";
    let both = format!(
        "{DOWNLOAD} What you changed under Web and HMI belongs to its computer, so a download does not \
         bring it. Change it there too, in its file runtime.toml."
    );
    for (changes, says) in [
        (vec![], DOWNLOAD),
        (vec![cycle], DOWNLOAD),
        (vec![web], there),
        (vec![cycle, web], both.as_str()),
    ] {
        let preview = change(&project, &SettingsOwner::Runtime, "preview", &changes);
        assert_eq!(preview["effect"], says, "{changes:?}");
        assert_eq!(
            preview.get("next"),
            None,
            "nothing is saved yet: {changes:?}"
        );
    }
    let saved = change(&project, &SettingsOwner::Runtime, "save", &[web]);
    assert_eq!(
        (&saved["saved"], &saved["effect"]),
        (&json!(true), &json!(there))
    );
    assert_eq!(saved.get("next"), None, "no button brings it there");
    let saved = change(&project, &SettingsOwner::Runtime, "save", &[cycle]);
    assert_eq!(saved["next"][0]["label"], "Download");
}

/// The address of a device is stored in the run target at once, and a restart is enough. The name of a value
/// is a variable of the program, which has to be built and downloaded for it. Catches a restart that leaves
/// the program without the variable, and a download for a change that needs none.
#[test]
fn a_change_of_the_programs_variables_needs_a_download() {
    let project = Project::with("runtime.toml", RUNTIME);
    project.write("src/Main.st", "PROGRAM Main\nEND_PROGRAM\n");
    project.write("io.toml", METER);
    let meter = SettingsOwner::Connection {
        protocol: "modbus_tcp".to_owned(),
        file: "io.toml",
        table: ["io", "drivers", "0"].map(str::to_owned).to_vec(),
    };
    let point = "io.drivers.0.params.input_points.0.name";
    // The name of the value is declared in the program with the first save.
    let first = change(&project, &meter, "save", &[("io.toml", point, "Level")]);
    assert_eq!(first["effect"], DOWNLOAD);
    let address = ("io.toml", "io.drivers.0.params.address", "192.168.1.51:502");
    let name = ("io.toml", point, "Temperature");
    for (changed, says) in [(address, RESTART), (name, DOWNLOAD)] {
        let preview = change(&project, &meter, "preview", &[changed]);
        assert_eq!(preview["effect"], says, "{changed:?}");
    }
    // This run target does not take it, so that the project alone has the new address.
    let saved = change(&project, &meter, "save", &[address]);
    assert_eq!(
        (&saved["saved"], &saved["effect"]),
        (&json!(true), &json!(DOWNLOAD))
    );
    assert_eq!(saved["next"][0]["label"], "Download");
}
