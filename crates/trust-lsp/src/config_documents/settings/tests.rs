//! Specification 25 §5.9, through the same requests that the panel sends. Every expected text and
//! value is worked out from the file that the test writes.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use trust_devices::engine::DevicesEngine;
use trust_devices::in_use::InUse;
use trust_devices::panes::forms::Catalog;
use trust_devices::settings::{SettingsOwner, SettingsScope};

use super::{perform, SettingsRequest};

/// The words of the forms.
fn catalog() -> Catalog {
    let schema = trust_runtime::control::offline_comm_schema_json(None).expect("the schema");
    Catalog::parse(&schema).expect("the catalog")
}

/// A project folder of its own.
pub(super) struct Project(pub(super) PathBuf);

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Project {
    pub(super) fn new() -> Self {
        let path = trust_test_support::unique_temp_path("devices-settings");
        fs::create_dir_all(&path).expect("project folder");
        Self(path)
    }

    pub(super) fn with(file: &str, text: &str) -> Self {
        let project = Self::new();
        project.write(file, text);
        project
    }

    pub(super) fn write(&self, file: &str, text: &str) {
        let path = self.0.join(file);
        fs::create_dir_all(path.parent().expect("a file has a folder")).expect("folder");
        fs::write(path, text).expect("file");
    }

    pub(super) fn read(&self, file: &str) -> String {
        fs::read_to_string(self.0.join(file)).expect("the file is there")
    }

    pub(super) fn scope(&self, owner: SettingsOwner) -> SettingsScope {
        SettingsScope {
            owner,
            title: "Mixer".to_owned(),
            folder: self.0.clone(),
            catalog: Some(catalog()),
            simulator: true,
            in_use: InUse::Always(String::new(), None),
        }
    }

    pub(super) fn ask(&self, owner: &SettingsOwner, mut body: Value) -> Value {
        body["session"] = json!("test");
        let request: SettingsRequest = serde_json::from_value(body).expect("a request");
        match perform(&DevicesEngine::new(), &request, &self.scope(owner.clone())) {
            Ok(answer) => serde_json::to_value(answer).expect("an answer"),
            Err(message) => json!({ "error": message }),
        }
    }

    pub(super) fn open(&self, owner: &SettingsOwner) -> Value {
        self.ask(owner, json!({ "mode": "open" }))
    }

    /// `mode` with the changes `(document, setting's key, op, value)` on what `shown` showed.
    pub(super) fn change(
        &self,
        owner: &SettingsOwner,
        mode: &str,
        shown: &Value,
        changes: &[(&str, &str, &str, &str)],
    ) -> Value {
        self.change_since(owner, mode, shown, shown, changes)
    }

    /// The same, where a preview showed settings that the file does not have yet.
    pub(super) fn change_since(
        &self,
        owner: &SettingsOwner,
        mode: &str,
        opened: &Value,
        shown: &Value,
        changes: &[(&str, &str, &str, &str)],
    ) -> Value {
        let changes: Vec<Value> = changes
            .iter()
            .map(|(document, key, op, value)| {
                json!({
                    "document": document,
                    "id": find(shown, key).or_else(|| find(opened, key))
                        .unwrap_or_else(|| panic!("no setting {key}"))["id"],
                    "op": op,
                    "value": value,
                })
            })
            .collect();
        self.ask(
            owner,
            json!({ "mode": mode, "revision": opened["revision"], "changes": changes }),
        )
    }
}

/// The connection at `index` of a list of `file`.
pub(super) fn connection(file: &'static str, index: usize) -> SettingsOwner {
    let table = if file == "io.toml" {
        vec!["io".to_owned(), "drivers".to_owned(), index.to_string()]
    } else {
        vec!["connections".to_owned(), index.to_string()]
    };
    SettingsOwner::Connection {
        protocol: "device".to_owned(),
        file,
        table,
    }
}

/// The setting `key` of an answer, wherever it is in the tree.
pub(super) fn find<'a>(answer: &'a Value, key: &str) -> Option<&'a Value> {
    fn within<'a>(nodes: &'a Value, key: &str) -> Option<&'a Value> {
        nodes.as_array()?.iter().find_map(|node| {
            if node["key"] == key {
                Some(node)
            } else {
                within(&node["nodes"], key)
            }
        })
    }
    answer["sections"]
        .as_array()?
        .iter()
        .find_map(|section| within(&section["nodes"], key))
}

pub(super) fn setting<'a>(answer: &'a Value, key: &str) -> &'a Value {
    find(answer, key).unwrap_or_else(|| panic!("no setting {key} in {answer}"))
}

/// The text of the only problem of an answer that wrote nothing.
fn refusal(answer: &Value) -> &str {
    assert_eq!(answer["saved"], false, "{answer}");
    let problems = answer["problems"].as_array().expect("problems");
    assert_eq!(problems.len(), 1, "{answer}");
    problems[0]["text"].as_str().expect("a reason")
}

/// A `runtime.toml` that its reader takes, with a cycle time of 25 ms.
pub(super) const RUNTIME: &str = concat!(
    "[bundle]\nversion = 1\n\n[resource]\nname = 'mixer'\ncycle_interval_ms = 25 # calm\n\n",
    "[runtime.control]\nmode = 'debug'\n\n[runtime.log]\nlevel = 'info'\n\n",
    "[runtime.retain]\nmode = 'none'\nsave_interval_ms = 1000\n\n",
    "[runtime.watchdog]\nenabled = false\ntimeout_ms = 5000\naction = 'halt'\n\n",
    "[runtime.fault]\npolicy = 'halt'\n"
);

const SECOND_DRIVER: &str = concat!(
    "# project\n[[io.drivers]]\nname = 'loopback'\n",
    "[[io.drivers]]\nname = 'modbus-tcp'\n[io.drivers.params]\n",
    "address = '127.0.0.1:502'\ninput_function = 'read_holding_registers'\n",
    "input_points = [{address = 10, data_type = 'u16', image_offset = 0, scale = 2.0}] # calibration\n"
);

#[test]
fn a_device_shows_its_own_settings_and_nothing_of_its_neighbour() {
    // Two drivers in one file. An answer that also held the first driver's settings would let the
    // user change the wrong device.
    let project = Project::with("io.toml", SECOND_DRIVER);
    let shown = project.open(&connection("io.toml", 1));
    assert_eq!(
        setting(&shown, "io.drivers.1.params.address")["value"],
        "127.0.0.1:502"
    );
    assert!(find(&shown, "io.drivers.0.name").is_none(), "{shown}");
    assert_eq!(shown["sections"].as_array().expect("sections").len(), 1);
}

#[test]
fn one_changed_register_changes_one_number_of_the_file() {
    // Writing the driver anew from its common fields would lose the input map, and any other
    // formatting of the file would show as a change that the user did not make.
    let project = Project::with("io.toml", SECOND_DRIVER);
    let device = connection("io.toml", 1);
    let shown = project.open(&device);
    let key = "io.drivers.1.params.input_points.0.address";
    let saved = project.change(&device, "save", &shown, &[("io.toml", key, "set", "30")]);
    assert_eq!(saved["saved"], true, "{saved}");
    let expected = SECOND_DRIVER.replace("address = 10", "address = 30");
    assert_eq!(project.read("io.toml"), expected);
    assert_eq!(setting(&saved, key)["value"], "30");

    // The first answer is of a driver that is another one by now: a save on it is taken back, shows the
    // text of now, and writes nothing.
    let stale = project.change(&device, "save", &shown, &[("io.toml", key, "set", "11")]);
    assert_eq!(
        stale["taken_back"]["documents"],
        json!(["io.toml"]),
        "{stale}"
    );
    assert_eq!(stale["saved"], false);
    assert_eq!(setting(&stale, key)["value"], "30");
    assert_eq!(project.read("io.toml"), expected);
}

#[test]
fn a_preview_shows_the_settings_of_the_new_entry_and_writes_nothing() {
    let project = Project::with("io.toml", SECOND_DRIVER);
    let device = connection("io.toml", 1);
    let shown = project.open(&device);
    let list = "io.drivers.1.params.input_points";
    let preview = project.change(&device, "preview", &shown, &[("io.toml", list, "add", "")]);
    assert_eq!(
        setting(&preview, list)["nodes"]
            .as_array()
            .expect("entries")
            .len(),
        2
    );
    assert_eq!(
        setting(&preview, "io.drivers.1.params.input_points.1.address")["kind"],
        "number"
    );
    assert_eq!(project.read("io.toml"), SECOND_DRIVER);
}

#[test]
fn another_driver_brings_its_own_settings_in_both_forms_of_the_file() {
    // `[io] driver = …` and `[[io.drivers]]` are two ways to write one driver. Either way the
    // table `params` is not a setting: only its keys are.
    for (text, selector, unit) in [
        (
            "[io]\ndriver = 'loopback'\n",
            "io.driver",
            "io.params.unit_id",
        ),
        (
            "[[io.drivers]]\nname = 'loopback'\n",
            "io.drivers.0.name",
            "io.drivers.0.params.unit_id",
        ),
    ] {
        let project = Project::with("io.toml", text);
        let device = connection("io.toml", 0);
        let shown = project.open(&device);
        assert_eq!(setting(&shown, selector)["kind"], "choice");
        assert!(find(&shown, unit).is_none());
        let preview = project.change(
            &device,
            "preview",
            &shown,
            &[("io.toml", selector, "set", "modbus-tcp")],
        );
        assert_eq!(setting(&preview, unit)["kind"], "number");
        assert!(!preview.to_string().contains(".params\""), "{preview}");
        assert_eq!(project.read("io.toml"), text);
    }
}

#[test]
fn a_folder_of_settings_opens_and_an_unchanged_save_creates_nothing() {
    // Opening the settings of an empty project must not write the readers' defaults into it.
    let project = Project::new();
    for owner in [SettingsOwner::Runtime, SettingsOwner::Project] {
        let shown = project.open(&owner);
        assert_eq!(shown["problems"], json!([]), "{owner:?}");
        assert!(!shown["sections"].as_array().expect("sections").is_empty());
        let unchanged = project.change(&owner, "save", &shown, &[]);
        assert_eq!(unchanged["problems"], json!([]));
    }
    assert_eq!(fs::read_dir(&project.0).expect("folder").count(), 0);
}

#[test]
fn a_stored_token_is_never_shown_and_an_invalid_value_never_written() {
    let text = RUNTIME.replace(
        "mode = 'debug'",
        "mode = 'debug'\nauth_token = 'example-private-value'",
    );
    let project = Project::with("runtime.toml", &text);
    let shown = project.open(&SettingsOwner::Runtime);
    assert!(!shown.to_string().contains("example-private-value"));
    let token = setting(&shown, "runtime.control.auth_token");
    assert_eq!(
        (&token["kind"], &token["present"]),
        (&json!("secret"), &json!(true))
    );

    let key = "resource.cycle_interval_ms";
    let refused = project.change(
        &SettingsOwner::Runtime,
        "save",
        &shown,
        &[("runtime.toml", key, "set", "abc")],
    );
    refusal(&refused);
    assert_eq!(refused["problems"][0]["id"], setting(&shown, key)["id"]);
    assert!(!refused.to_string().contains("example-private-value"));
    assert_eq!(project.read("runtime.toml"), text);
}

#[test]
fn a_new_token_travels_under_its_own_name_and_is_stored() {
    // Specification 25 §6.4. The credential is in `secret`, which the extension keeps out of the
    // trace; a save that read only `value` would store an empty token.
    let project = Project::with("runtime.toml", RUNTIME);
    let shown = project.open(&SettingsOwner::Runtime);
    let saved = project.ask(
        &SettingsOwner::Runtime,
        json!({
            "mode": "save",
            "revision": shown["revision"],
            "changes": [{
                "document": "runtime.toml",
                "id": setting(&shown, "runtime.control.auth_token")["id"],
                "op": "set",
                "secret": "a-long-example-token",
            }],
        }),
    );
    assert_eq!(saved["saved"], true, "{saved}");
    assert!(!saved.to_string().contains("a-long-example-token"));
    assert!(project
        .read("runtime.toml")
        .contains("auth_token = \"a-long-example-token\""));
}

#[test]
fn a_client_file_with_a_name_of_its_own_is_the_one_that_is_edited() {
    // `runtime.toml` keeps the ADS client's file elsewhere. A save to a new `ads.toml` would be a
    // change that no runtime reads.
    let project = Project::with(
        "runtime.toml",
        "[runtime.ads]\nconfig_path='configs/drive.toml'\n",
    );
    let text = "[[connections]]\nname = 'press'\ntarget_net_id = '192.168.10.20.1.1'\n\
                host = '192.168.10.20'\n\
                [[connections.points]]\nvar = 'Speed'\nsymbol = 'MAIN.speed'\ntype = 'REAL'\n";
    project.write("configs/drive.toml", text);
    let device = connection("ads.toml", 0);
    let shown = project.open(&device);
    let saved = project.change(
        &device,
        "save",
        &shown,
        &[("ads.toml", "connections.0.host", "set", "192.168.10.21")],
    );
    assert_eq!(saved["saved"], true, "{saved}");
    assert_eq!(
        project.read("configs/drive.toml"),
        text.replace("host = '192.168.10.20'", "host = '192.168.10.21'")
    );
    assert!(!project.0.join("ads.toml").exists());
}

#[test]
fn a_file_outside_the_project_is_never_opened() {
    let project = Project::with("runtime.toml", "[runtime.ads]\nconfig_path='../ads.toml'\n");
    let shown = project.open(&connection("ads.toml", 0));
    assert_eq!(shown["sections"], json!([]));
    assert_eq!(
        shown["problems"][0]["text"],
        "runtime.toml names a file outside this project."
    );
    // Specification 34 TARGET-02. A chip's own settings, with its Wi-Fi password, are never a
    // file of the project.
    let shown = project.open(&SettingsOwner::Project);
    assert!(!shown.to_string().contains("device.toml"));
}

#[test]
fn the_reader_names_the_wrong_register_and_not_a_valid_neighbour() {
    // TOML takes 999999 as a number; a Modbus address ends at 65535.
    let text = concat!(
        "[io]\ndriver = 'modbus-tcp'\n[io.params]\n",
        "address = '127.0.0.1:502'\n",
        "input_points = [{address = 10, data_type = 'u16', image_offset = 0}]\n"
    );
    let project = Project::with("io.toml", text);
    let device = connection("io.toml", 0);
    let shown = project.open(&device);
    let register = "io.params.input_points.0.address";
    for changes in [
        vec![("io.toml", register, "set", "999999")],
        vec![
            ("io.toml", register, "set", "999999"),
            ("io.toml", "io.params.timeout_ms", "set", "725"),
        ],
    ] {
        for mode in ["preview", "save"] {
            let refused = project.change(&device, mode, &shown, &changes);
            refusal(&refused);
            assert_eq!(
                refused["problems"][0]["id"],
                setting(&shown, register)["id"]
            );
        }
    }
    assert_eq!(project.read("io.toml"), text);
}

#[test]
fn a_stored_password_never_goes_to_another_server() {
    // Specification 11. A saved login is valid for the server that it was typed for.
    let broker = "[io]\ndriver='mqtt'\n[io.params]\nbroker='127.0.0.1:1883'\n\
                  username='owner'\npassword='synthetic-example'\n";
    let server = concat!(
        "[[connections]]\nname='line'\nendpoint_url='opc.tcp://127.0.0.1:4840'\n",
        "security_mode='sign_and_encrypt'\nsecurity_policy='basic256sha256'\n",
        "auth='username'\nusername='sample-user'\npassword='synthetic-example'\n",
        "[[connections.points]]\nnode_id='ns=2;s=Level'\nvar='Level'\ntype='REAL'\n"
    );
    for (file, text, key, elsewhere) in [
        ("io.toml", broker, "io.params.broker", "127.0.0.2:1883"),
        (
            "opcua_client.toml",
            server,
            "connections.0.endpoint_url",
            "opc.tcp://127.0.0.2:4840",
        ),
    ] {
        let project = Project::with(file, text);
        let device = connection(file, 0);
        let shown = project.open(&device);
        assert!(!shown.to_string().contains("synthetic-example"));
        let refused = project.change(&device, "save", &shown, &[(file, key, "set", elsewhere)]);
        refusal(&refused);
        assert_eq!(project.read(file), text);
    }
}

#[test]
fn a_removed_entry_takes_its_comment_and_leaves_the_others() {
    let first = "{address = 10, data_type = 'u16', image_offset = 0}";
    let second = "{address = 20, data_type = 'u16', image_offset = 2}";
    let text = |points: &str| {
        format!(
            "# cell\n[[io.drivers]]\nname='modbus-tcp' # field bus\n[io.drivers.params]\n\
             address='127.0.0.1:502'\ninput_points = [{points}]\n\
             timeout_ms = 500 # keep this calibration\n"
        )
    };
    let project = Project::with("io.toml", &text(&format!("{first}, {second}")));
    let device = connection("io.toml", 0);
    let shown = project.open(&device);
    let entry = "io.drivers.0.params.input_points.0";
    let remove = ("io.toml", entry, "remove", "");
    let draft = project.change(&device, "preview", &shown, &[remove]);
    // The second register is the first one now, and a change after the removal means that one.
    assert_eq!(
        setting(&draft, "io.drivers.0.params.input_points.0.address")["value"],
        "20"
    );
    let saved = project.change(&device, "save", &shown, &[remove]);
    assert_eq!(saved["saved"], true, "{saved}");
    let read = project.read("io.toml");
    assert!(
        read.contains("timeout_ms = 500 # keep this calibration"),
        "{read}"
    );
    assert!(
        read.contains("address = 20") && !read.contains("address = 10"),
        "{read}"
    );
}

#[test]
fn a_name_with_a_dot_is_one_name() {
    // Specification 39 §10.4. Splitting the instance at its dot would change another table.
    let text =
        "# shared design\nformat = 2\n[equipment.\"Main.P101\"]\nblock = \"Plant.FB_Pump\"\n\
                signals = { RunCommand = \"Main.Start\", Feedback = \"Main.On\" } # wiring\n\
                settings = { StartTimeout = \"T#10s\" }\n";
    let project = Project::with("plant.toml", text);
    let shown = project.open(&SettingsOwner::Project);
    let key = "equipment.Main.P101.signals.RunCommand";
    // The user's own names are shown as they are written.
    assert_eq!(setting(&shown, key)["label"], "RunCommand");
    let saved = project.change(
        &SettingsOwner::Project,
        "save",
        &shown,
        &[("plant.toml", key, "set", "Main.MotorRun")],
    );
    assert_eq!(saved["saved"], true, "{saved}");
    assert_eq!(
        project.read("plant.toml"),
        text.replace("Main.Start", "Main.MotorRun")
    );
}

#[test]
fn a_new_library_is_added_and_filled_in_one_save() {
    let project = Project::with(
        "trust-lsp.toml",
        "[dependencies]\nPump = 'local' # keep this path form\n",
    );
    let owner = SettingsOwner::Project;
    let shown = project.open(&owner);
    let add = ("trust-lsp.toml", "dependencies", "add", "Fan");
    let preview = project.change(&owner, "preview", &shown, &[add]);
    let saved = project.change_since(
        &owner,
        "save",
        &shown,
        &preview,
        &[
            add,
            ("trust-lsp.toml", "dependencies.Fan.path", "set", "libs/fan"),
            ("trust-lsp.toml", "dependencies.Pump", "set", "libs/pump"),
        ],
    );
    assert_eq!(saved["saved"], true, "{saved}");
    let read = project.read("trust-lsp.toml");
    assert!(
        read.contains("libs/fan") && read.contains("libs/pump"),
        "{read}"
    );
    assert!(read.contains("# keep this path form"), "{read}");
}

#[test]
fn a_page_named_like_a_settings_file_is_left_alone() {
    let project = Project::with(
        "hmi/screen.toml",
        "format = 1\nsize = [1280, 720] # operator panel\ntheme = 'light'\nsymbols = 'flat'\n",
    );
    project.write("hmi/pages/screen.toml", "# page");
    let owner = SettingsOwner::Project;
    let shown = project.open(&owner);
    let saved = project.change(
        &owner,
        "save",
        &shown,
        &[("hmi/screen.toml", "size.0", "set", "1366")],
    );
    assert_eq!(saved["saved"], true, "{saved}");
    assert!(project
        .read("hmi/screen.toml")
        .contains("size = [1366, 720] # operator panel"));
    assert_eq!(project.read("hmi/pages/screen.toml"), "# page");
}

#[test]
fn files_change_together_or_not_at_all() {
    // Two files in one save, one of them with a value that its reader refuses. Writing the other
    // one would leave the project half changed.
    let io = "[[io.drivers]]\nname = 'loopback'\nparams = {}\n\n\
              [[io.safe_state]]\naddress = '%QX0.0'\nvalue = 'FALSE'\n";
    let project = Project::with("runtime.toml", RUNTIME);
    project.write("io.toml", io);
    let owner = SettingsOwner::Runtime;
    let shown = project.open(&owner);
    let good = ("runtime.toml", "resource.cycle_interval_ms", "set", "10");
    let bad = ("io.toml", "io.safe_state.0.address", "set", "nowhere");
    let refused = project.change(&owner, "save", &shown, &[good, bad]);
    refusal(&refused);
    assert_eq!(refused["problems"][0]["document"], "io.toml");
    assert_eq!(project.read("runtime.toml"), RUNTIME);
    assert_eq!(project.read("io.toml"), io);
    // A refusal says what is wrong: "inspect the local file" helps nobody.
    let reason = refused["problems"][0]["text"].as_str().expect("a reason");
    assert!(reason.contains("nowhere"), "{reason}");

    let fixed = ("io.toml", "io.safe_state.0.address", "set", "%QX0.1");
    let saved = project.change(&owner, "save", &shown, &[good, fixed]);
    assert_eq!(saved["saved"], true, "{saved}");
    assert_eq!(project.read("runtime.toml"), RUNTIME.replace("25", "10"));
    assert_eq!(project.read("io.toml"), io.replace("%QX0.0", "%QX0.1"));
}

#[cfg(unix)]
#[test]
fn a_save_keeps_who_may_read_the_file() {
    // A project shared by a group has files of mode 0644 or 0664. A save that made one 0600 locked
    // every colleague out of it.
    use std::os::unix::fs::PermissionsExt;
    let project = Project::with("runtime.toml", RUNTIME);
    let path = project.0.join("runtime.toml");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o664)).expect("mode");
    let owner = SettingsOwner::Runtime;
    let shown = project.open(&owner);
    let change = ("runtime.toml", "resource.cycle_interval_ms", "set", "10");
    assert_eq!(
        project.change(&owner, "save", &shown, &[change])["saved"],
        true
    );
    let mode = fs::metadata(&path).expect("file").permissions().mode();
    assert_eq!(mode & 0o777, 0o664);
}

#[test]
fn one_file_with_an_error_hides_no_other() {
    // The user must still reach the cycle time while `io.toml` has a typing mistake in it, and the
    // reason must not repeat the line, which can hold a password.
    let project = Project::with("runtime.toml", "[resource]\ncycle_interval_ms = 25\n");
    project.write("io.toml", "[io]\npassword = 'synthetic-example\n");
    let shown = project.open(&SettingsOwner::Runtime);
    assert_eq!(setting(&shown, "resource.cycle_interval_ms")["value"], "25");
    assert_eq!(shown["problems"][0]["document"], "io.toml");
    assert!(!shown.to_string().contains("synthetic-example"));
}

#[test]
fn an_older_error_is_not_blamed_on_the_change() {
    // The file lacks its log settings, which its reader needs. Marking the cycle time red would
    // send the user after a value that is right.
    let text = RUNTIME.replace("[runtime.log]\nlevel = 'info'\n\n", "");
    let project = Project::with("runtime.toml", &text);
    let owner = SettingsOwner::Runtime;
    let shown = project.open(&owner);
    let change = ("runtime.toml", "resource.cycle_interval_ms", "set", "10");
    let refused = project.change(&owner, "save", &shown, &[change]);
    assert_eq!(
        refusal(&refused),
        "runtime.toml already had an error before this change: The setting \"log\" is missing."
    );
    assert!(refused["problems"][0]["id"].is_null());
    assert_eq!(project.read("runtime.toml"), text);
}

#[test]
fn a_refusal_never_repeats_a_credential() {
    // A reader quotes the value that it refuses, and this one is a token of another kind.
    let project = Project::with(
        "runtime.toml",
        &RUNTIME.replace("'debug'", "'synthetic-token'"),
    );
    let shown = project.open(&SettingsOwner::Runtime);
    let refused = project.ask(
        &SettingsOwner::Runtime,
        json!({
            "mode": "save",
            "revision": shown["revision"],
            "changes": [{
                "document": "runtime.toml",
                "id": setting(&shown, "runtime.control.auth_token")["id"],
                "op": "set",
                "secret": "synthetic-token",
            }],
        }),
    );
    assert_eq!(
        refusal(&refused),
        "A credential has a value that this setting does not take."
    );
    assert!(!refused["problems"].to_string().contains("synthetic-token"));
}

fn registry(project: &Project, text: &str) {
    project.write("registry.toml", text);
    project.write(
        "index.json",
        r#"{"schema_version":1,"generated_at_unix":0,"packages":[]}"#,
    );
    fs::create_dir_all(project.0.join("packages")).expect("packages");
}

#[test]
fn the_registry_changes_its_access_and_never_its_packages() {
    let text = "# registry settings stay readable\n[registry]\nversion = 1 # schema version\n\
                visibility = 'private'\nauth_token = 'private-token-123'\n";
    let project = Project::new();
    registry(&project, text);
    let index = project.read("index.json");
    let owner = SettingsOwner::Project;
    let shown = project.open(&owner);
    assert!(!shown.to_string().contains("private-token-123"));
    let public = ("registry.toml", "registry.visibility", "set", "public");
    let saved = project.change(&owner, "save", &shown, &[public]);
    assert_eq!(saved["saved"], true, "{saved}");
    assert_eq!(
        project.read("registry.toml"),
        text.replace("'private'\n", "'public'\n")
    );
    assert_eq!(project.read("index.json"), index);

    // A private registry without a token would be open to everyone.
    let open = "[registry]\nversion = 1\nvisibility = 'public'\n";
    let project = Project::new();
    registry(&project, open);
    let shown = project.open(&owner);
    let private = ("registry.toml", "registry.visibility", "set", "private");
    refusal(&project.change(&owner, "save", &shown, &[private]));
    assert_eq!(project.read("registry.toml"), open);
}

#[test]
fn an_entry_is_named_by_what_it_is() {
    // "Input 1" says nothing about a register map of forty entries.
    let project = Project::with(
        "io.toml",
        "[[io.safe_state]]\naddress = '%QX0.0'\nvalue = 'FALSE'\n",
    );
    project.write(
        "runtime.toml",
        "[runtime.opcua]\nenabled = true\nlisten = '0.0.0.0:4840'\n",
    );
    let shown = project.open(&SettingsOwner::Runtime);
    let entry = setting(&shown, "io.safe_state.0");
    assert_eq!(
        (&entry["label"], &entry["summary"]),
        (&json!("%QX0.0"), &json!("FALSE"))
    );
    let section = |title: &str| {
        shown["sections"]
            .as_array()
            .expect("sections")
            .iter()
            .find(|section| section["title"] == title)
            .unwrap_or_else(|| panic!("no section {title}"))
    };
    assert_eq!(section("OPC UA server")["summary"], "On · 0.0.0.0:4840");
    assert_eq!(section("ADS server")["summary"], "Off");
    assert_eq!(section("Safe outputs")["summary"], "1 safe output");
}

/// Specification 25 §5.9: the line of a closed section says whether what it holds is on, also when
/// its only switch has another name. Catches a row that stands without a word between rows that say
/// `Off`, as the signed downloads did.
#[test]
fn a_section_of_one_switch_says_whether_it_is_on() {
    for (file, word) in [
        ("[bundle]\nversion = 1\n", "Off"),
        ("[runtime.deploy]\nrequire_signed = false\n", "Off"),
        ("[runtime.deploy]\nrequire_signed = true\n", "On"),
    ] {
        let project = Project::with("runtime.toml", file);
        let shown = project.open(&SettingsOwner::Runtime);
        let sections = shown["sections"].as_array().expect("sections");
        let signed = sections
            .iter()
            .find(|section| section["title"] == "Signed downloads")
            .expect("the signed downloads");
        assert_eq!(signed["summary"], word, "{file}");
    }
}

#[test]
fn the_registry_folder_is_only_the_one_that_the_user_chose() {
    let project = Project::new();
    let elsewhere = Project::new();
    registry(
        &elsewhere,
        "[registry]\nversion = 1\nvisibility = 'public'\n",
    );
    let owner = SettingsOwner::Project;
    let shown = project.open(&owner);
    assert!(find(&shown, "registry.visibility").is_none());
    assert_eq!(shown["choose_registry"], true);
    let chosen = project.ask(
        &owner,
        json!({ "mode": "open", "registry_root": elsewhere.0 }),
    );
    assert_eq!(setting(&chosen, "registry.visibility")["value"], "public");
    assert!(Path::new(&elsewhere.0).join("registry.toml").exists());
}

/// Specification 25 §5.9: a setting has one name. Catches "Access token" in the settings of a mesh
/// whose form asked for a "Shared secret", and a setting that nobody finds again.
#[test]
fn a_setting_is_called_the_same_as_in_the_form_that_adds_it() {
    let project = Project::with("runtime.toml", "");
    project.write(
        "io.toml",
        "[io]\n[[io.drivers]]\nname = \"modbus-tcp\"\n[io.drivers.params]\naddress = \"192.168.0.10:502\"\n",
    );
    let runtime = project.open(&SettingsOwner::Runtime);
    let drive = SettingsOwner::Connection {
        protocol: "modbus_tcp".to_owned(),
        file: "io.toml",
        table: vec!["io".to_owned(), "drivers".to_owned(), "0".to_owned()],
    };
    let drive = project.open(&drive);
    let mut compared = Vec::new();
    let mut wrong = Vec::new();
    for protocol in &catalog().protocols {
        let (shown, table) = if protocol.id == "modbus_tcp" {
            (&drive, "io.drivers.0.params".to_owned())
        } else {
            let section = trust_devices::settings::section(&protocol.id);
            (&runtime, format!("runtime.{section}"))
        };
        for field in &protocol.fields {
            let key = format!("{table}.{}", field.id);
            let Some(setting) = find(shown, &key) else {
                continue;
            };
            let label = field.label.split(" (").next().unwrap_or(&field.label);
            if setting["label"] != label {
                wrong.push(format!(
                    "{key}: {} here, {label} in the form",
                    setting["label"]
                ));
            }
            compared.push(key);
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    for key in [
        "runtime.opcua.username",
        "runtime.mesh.auth_token",
        "runtime.ads_server.clients",
        "io.drivers.0.params.unit_id",
    ] {
        assert!(
            compared.iter().any(|known| known == key),
            "{key} was compared"
        );
    }
}

/// Specification 25 §5.9: a refusal speaks of the setting as the panel calls it. Catches
/// "resource.cycle_interval_ms must be >= 1" beside a field called "Cycle time".
#[test]
fn a_refusal_names_the_setting_and_its_limit_in_words() {
    let text = "[bundle]\nversion = 1\n\n[resource]\nname = \"Mixer\"\ncycle_interval_ms = 10\n\n\
                [runtime.control]\nmode = \"production\"\ndebug_enabled = false\n\n\
                [runtime.log]\nlevel = \"info\"\n\n\
                [runtime.retain]\nmode = \"none\"\nsave_interval_ms = 1000\n\n\
                [runtime.watchdog]\nenabled = false\ntimeout_ms = 5000\naction = \"halt\"\n\n\
                [runtime.fault]\npolicy = \"halt\"\n";
    let project = Project::with("runtime.toml", text);
    let shown = project.open(&SettingsOwner::Runtime);
    let refused = project.change(
        &SettingsOwner::Runtime,
        "preview",
        &shown,
        &[("runtime.toml", "resource.cycle_interval_ms", "set", "0")],
    );
    let setting = find(&shown, "resource.cycle_interval_ms").expect("the cycle time");
    assert_eq!(setting["label"], "Cycle time");
    assert_eq!(refused["problems"][0]["id"], setting["id"]);
    assert_eq!(
        refused["problems"][0]["text"],
        "Cycle time must be at least 1."
    );
    assert_eq!(
        project.read("runtime.toml"),
        text,
        "a preview writes nothing"
    );
}

/// A PLC of the S7 or the EtherNet/IP client is found by its name, so a save that renames it says
/// which item it is from then on, and shows its settings and not those of the PLC beside it. Catches
/// a panel that closes, or shows the wrong PLC, when the user renames one.
#[test]
fn a_renamed_plc_stays_open_under_its_new_name() {
    let project = Project::with(
        "s7.toml",
        "[[connections]]\nname = \"oven\"\nhost = \"192.0.2.21\"\nslot = 2\n\n\
         # Line 1.\n[[connections]]\nname = \"press\"\nhost = \"192.0.2.20\"\nslot = 1\n",
    );
    let press = SettingsOwner::Connection {
        protocol: "s7".to_owned(),
        file: "s7.toml",
        table: vec!["connections".to_owned(), "press".to_owned()],
    };
    // `["endpoint","panel",null,"simulator","endpoint:simulator:s7:press"]`, and the same of `kiln`.
    let item = "trust-fleet-v1:WyJlbmRwb2ludCIsInBhbmVsIixudWxsLCJzaW11bGF0b3IiLCJlbmRwb2ludDpzaW11bGF0b3I6czc6cHJlc3MiXQ";
    let shown = project.open(&press);
    assert_eq!(setting(&shown, "connections.1.host")["value"], "192.0.2.20");
    let save = |key: &str, value: &str, shown: &Value| {
        project.ask(
            &press,
            json!({
                "mode": "save", "item": item, "revision": shown["revision"],
                "changes": [{
                    "document": "s7.toml", "id": setting(shown, key)["id"], "op": "set",
                    "value": value,
                }],
            }),
        )
    };
    for needed in [
        "connections.1.name",
        "connections.1.host",
        "connections.1.slot",
    ] {
        let node = setting(&shown, needed);
        assert_eq!(
            (&node["required"], &node["removable"]),
            (&json!(true), &json!(false)),
            "the PLC cannot be reached without it: {node}"
        );
    }
    let moved = save("connections.1.host", "192.0.2.22", &shown);
    assert_eq!(moved["saved"], true, "{moved}");
    assert_eq!(moved.get("item"), None, "it is the PLC that it was");

    let renamed = save("connections.1.name", "kiln", &moved);
    assert_eq!(renamed["saved"], true, "{renamed}");
    assert_eq!(
        renamed["item"],
        "trust-fleet-v1:WyJlbmRwb2ludCIsInBhbmVsIixudWxsLCJzaW11bGF0b3IiLCJlbmRwb2ludDpzaW11bGF0b3I6czc6a2lsbiJd"
    );
    assert_eq!(renamed["title"], "kiln");
    assert_eq!(
        setting(&renamed, "connections.1.host")["value"],
        "192.0.2.22"
    );
    assert!(project
        .read("s7.toml")
        .contains("# Line 1.\n[[connections]]\nname = \"kiln\""));
}

/// Two PLCs of the S7 client.
const PLCS: &str =
    "[[connections]]\nname = \"press\"\nhost = \"192.0.2.20\"\nrack = 0\nslot = 1\n\n\
    [[connections]]\nname = \"oven\"\nhost = \"192.0.2.21\"\nrack = 0\nslot = 2\n";

#[test]
fn an_unsaved_change_never_reaches_another_connection() {
    // The user typed an address for the oven. Meanwhile somebody put a PLC before the two, so that the
    // press has the place of the oven. The address saved there would send the press's program to another
    // machine.
    let project = Project::with("s7.toml", PLCS);
    let oven = connection("s7.toml", 1);
    let shown = project.open(&oven);
    let host = [("s7.toml", "connections.1.host", "set", "192.0.2.99")];
    let moved = format!(
        "[[connections]]\nname = \"kiln\"\nhost = \"192.0.2.22\"\nrack = 0\nslot = 1\n\n{PLCS}"
    );
    project.write("s7.toml", &moved);
    for mode in ["preview", "save"] {
        let answer = project.change(&oven, mode, &shown, &host);
        assert_eq!(
            answer["taken_back"]["documents"],
            json!(["s7.toml"]),
            "{answer}"
        );
        assert_eq!(
            answer["taken_back"]["text"],
            "s7.toml changed while you were editing, and what you edited has another place in it now. Your \
             changes were taken back. This is what it says now."
        );
        assert_eq!(answer["saved"], false);
        assert_eq!(
            setting(&answer, "connections.1.host")["value"],
            "192.0.2.20"
        );
        assert_eq!(project.read("s7.toml"), moved);
    }

    // Somebody types in the file: the change waits, and only the file's mistake is said.
    project.write("s7.toml", &format!("{PLCS}host ="));
    let waiting = project.change(&oven, "preview", &shown, &host);
    assert_eq!(waiting["taken_back"], Value::Null, "{waiting}");
    let said = waiting["problems"].as_array().expect("problems");
    assert_eq!(said.len(), 1, "{waiting}");
    assert_eq!(said[0]["document"], "s7.toml");

    // A change elsewhere in the file takes nothing back: the user sees the new text once and saves.
    let after = PLCS.replace("192.0.2.20", "192.0.2.30");
    project.write("s7.toml", &after);
    let refused = project.change(&oven, "save", &shown, &host);
    assert!(
        refusal(&refused).contains("changed while you were editing"),
        "{refused}"
    );
    let preview = project.change_since(&oven, "preview", &waiting, &shown, &host);
    assert_eq!(preview["taken_back"], Value::Null, "{preview}");
    assert_eq!(
        setting(&preview, "connections.1.host")["value"],
        "192.0.2.99"
    );
    let saved = project.change(&oven, "save", &preview, &host);
    assert_eq!(saved["saved"], true, "{saved}");
    assert_eq!(
        project.read("s7.toml"),
        after.replace("192.0.2.21", "192.0.2.99")
    );
}
