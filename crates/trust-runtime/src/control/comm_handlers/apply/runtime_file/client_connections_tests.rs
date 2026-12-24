//! The OPC UA client's form and its Add through `comm.apply`, by the in-process entry that
//! Devices & Connections writes a project's files with (specification 11, communication apply
//! mutation and security; checklist G584, G570 and G585). The form gives the connections as the
//! fleet topology gives them, written out below from specification 11's projection, and the Add as
//! the browse pane builds them; every expected file is written out too.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Value};
use smol_str::SmolStr;

use crate::bundle_template::render_runtime_toml;
use crate::control::comm_handlers::apply::apply_project_value;

static NEXT_PROJECT_ID: AtomicU64 = AtomicU64::new(0);

/// The login that the client file below stores for `plant-a`: an operator's.
const STORED: (&str, &str) = ("operator", "s3cret");

/// The server of `plant-a`.
const PLANT_A: &str = "opc.tcp://10.0.0.5:4840";

/// The client file that the projects below store: `plant-a`, with the login [`STORED`], reads a
/// level and reads and writes a pump.
const CLIENT_FILE: &str = "[[connections]]\nname = \"plant-a\"\n\
    endpoint_url = \"opc.tcp://10.0.0.5:4840\"\nsecurity_policy = \"basic256sha256\"\n\
    security_mode = \"sign_and_encrypt\"\nauth = \"username\"\nusername = \"operator\"\n\
    password = \"s3cret\"\ntrust_server_certificate = false\npoll_interval_ms = 250\n\
    timeout_ms = 1000\n\n\
    [[connections.points]]\nvar = \"Level\"\nnode_id = \"ns=2;s=Level\"\ntype = \"REAL\"\n\
    access = \"read\"\n\n\
    [[connections.points]]\nvar = \"Pump\"\nnode_id = \"ns=2;s=Pump\"\ntype = \"BOOL\"\n\
    access = \"read_write\"\n";

/// A project folder whose `runtime.toml` is the product's template with its OPC UA client enabled,
/// and whose `opcua_client.toml` is [`CLIENT_FILE`]; removed when dropped.
struct Project {
    root: PathBuf,
}

impl Project {
    fn new(label: &str) -> Self {
        Self::at(label, "opcua_client.toml")
    }

    /// The project whose `runtime.toml` names the client file `path`, which is [`CLIENT_FILE`].
    fn at(label: &str, path: &str) -> Self {
        Self::storing(label, path, CLIENT_FILE)
    }

    /// The project whose `runtime.toml` names the client file `path`, which is `file`.
    fn storing(label: &str, path: &str, file: &str) -> Self {
        let mut doc: toml_edit::DocumentMut =
            render_runtime_toml(&SmolStr::new("client-runtime"), 10)
                .parse()
                .expect("the template is TOML");
        doc["runtime"]["opcua_client"]["enabled"] = toml_edit::value(true);
        doc["runtime"]["opcua_client"]["config_path"] = toml_edit::value(path);
        let id = NEXT_PROJECT_ID.fetch_add(1, Ordering::Relaxed);
        let root = trust_test_support::unique_temp_path(&format!(
            "trust-comm-client-{}-{label}-{id}",
            std::process::id()
        ));
        fs::create_dir_all(&root).expect("create the project");
        fs::write(root.join("runtime.toml"), doc.to_string()).expect("write runtime.toml");
        let client = root.join(path);
        fs::create_dir_all(client.parent().expect("the client file's folder"))
            .expect("create the client file's folder");
        fs::write(client, file).expect("write the client file");
        Self { root }
    }

    fn client_file(&self) -> String {
        self.file("opcua_client.toml")
    }

    /// The text of the project's file `path`.
    fn file(&self, path: &str) -> String {
        fs::read_to_string(self.root.join(path)).expect("read the client file")
    }

    /// The client file's connections as it stores them.
    fn connections(&self) -> Vec<toml::Table> {
        let parsed: toml::Table = toml::from_str(&self.client_file()).expect("the client file");
        parsed["connections"]
            .as_array()
            .expect("its connections")
            .iter()
            .map(|connection| connection.as_table().expect("a connection").clone())
            .collect()
    }

    /// The OPC UA client's section of `runtime.toml`.
    fn section(&self) -> toml::Table {
        let text = fs::read_to_string(self.root.join("runtime.toml")).expect("read runtime.toml");
        let parsed: toml::Table = toml::from_str(&text).expect("runtime.toml parses");
        parsed["runtime"]["opcua_client"]
            .as_table()
            .expect("the client's section")
            .clone()
    }

    /// `comm.apply` of the OPC UA client with `action`, the form's values `form` and `dry_run`.
    fn apply(&self, action: &str, form: Value, dry_run: bool) -> Value {
        apply_project_value(
            &self.root,
            json!({
                "protocol": "opcua_client", "action": action, "params": form, "dry_run": dry_run,
            }),
        )
        .expect("comm.apply answers")
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// `plant-a` as the fleet topology gives it (specification 11, fleet endpoint parameters): its
/// authentication class, whether a user name is set, and each point's `writable` that follows its
/// access, but no login.
fn shown() -> Value {
    json!({
        "name": "plant-a",
        "endpoint_url": PLANT_A,
        "security_policy": "basic256sha256",
        "security_mode": "sign_and_encrypt",
        "auth": "username",
        "username_set": true,
        "trust_server_certificate": false,
        "poll_interval_ms": 250,
        "timeout_ms": 1000,
        "points": [
            {
                "var": "Level", "node_id": "ns=2;s=Level", "type": "REAL", "access": "read",
                "writable": false,
            },
            {
                "var": "Pump", "node_id": "ns=2;s=Pump", "type": "BOOL", "access": "read_write",
                "writable": true,
            },
        ],
    })
}

/// The client's form as Devices & Connections sends it, with the poll interval `interval` and the
/// connections `connections`.
fn form(interval: i64, connections: &[Value]) -> Value {
    json!({
        "enabled": true,
        "config_path": "opcua_client.toml",
        "poll_interval_ms": interval,
        "connections": connections,
    })
}

/// `plant-a` as the client file stores it after a Save of [`shown`] with `changes` and the login
/// `login`: no `username_set` and no point's `writable`.
fn written(changes: &str, login: Option<(&str, &str)>) -> toml::Table {
    let mut connection: toml::Table = toml::from_str(&format!(
        "name = \"plant-a\"\nendpoint_url = \"{PLANT_A}\"\nsecurity_policy = \"basic256sha256\"\n\
         security_mode = \"sign_and_encrypt\"\nauth = \"username\"\n\
         trust_server_certificate = false\npoll_interval_ms = 250\ntimeout_ms = 1000\n\
         points = [\n\
         {{ var = \"Level\", node_id = \"ns=2;s=Level\", type = \"REAL\", access = \"read\" }},\n\
         {{ var = \"Pump\", node_id = \"ns=2;s=Pump\", type = \"BOOL\", access = \"read_write\" }},\n\
         ]\n"
    ))
    .expect("the expected connection");
    let changes: toml::Table = toml::from_str(changes).expect("the changes");
    connection.extend(changes);
    if let Some((username, password)) = login {
        connection.insert("username".to_owned(), username.into());
        connection.insert("password".to_owned(), password.into());
    }
    connection
}

/// [`shown`] with each of `changes` set; a `null` takes the key out.
fn changed(changes: Value) -> Value {
    let mut connection = shown();
    for (key, value) in changes.as_object().expect("the changes") {
        if value.is_null() {
            connection
                .as_object_mut()
                .expect("a connection")
                .remove(key);
        } else {
            connection[key] = value.clone();
        }
    }
    connection
}

/// The answer's field errors as `(field, message)`; none where it gives none.
fn refusals(answer: &Value) -> Vec<(String, String)> {
    answer["field_errors"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|error| {
            (
                error["field"].as_str().expect("a field").to_owned(),
                error["message"].as_str().expect("a message").to_owned(),
            )
        })
        .collect()
}

/// The refusal of the client file that `plant-a` lacks `what`, its username or its password.
fn missing(what: &str) -> Vec<(String, String)> {
    vec![(
        "_".to_owned(),
        format!("invalid config 'OPC UA connection 'plant-a' {what} is required'"),
    )]
}

/// Whether `answer` gives no value of the stored login [`STORED`].
fn gives_no_stored_login(answer: &Value) -> bool {
    let text = answer.to_string();
    !text.contains(STORED.0) && !text.contains(STORED.1)
}

/// A Save or Enable (an upsert) and an edit of the client's form, which gives `plant-a` as the
/// topology gives it, write it without `username_set` and without the points' `writable`, and keep
/// its stored login; a dry run and a validation of that form pass and write nothing; no answer
/// gives a value of the login (specification 11, communication apply mutation). Wrong behaviour
/// caught: the Save refused with ``unknown field `username_set` `` (until checklist G584), or with
/// `OPC UA connection 'plant-a' username is required` (until checklist G570).
#[test]
fn a_save_of_the_clients_form_keeps_each_connections_stored_login() {
    for (action, interval) in [("upsert", 500), ("edit", 750)] {
        let project = Project::new(action);
        for dry_run in [true, false] {
            let checked = project.apply(
                if dry_run { action } else { "validate" },
                form(interval, &[shown()]),
                dry_run,
            );
            assert_eq!(checked["applied"], json!(false), "{checked}");
            assert_eq!(
                checked["lifecycle_effect"],
                json!("validate_only"),
                "{checked}"
            );
            assert_eq!(refusals(&checked), Vec::new(), "{checked}");
            assert!(gives_no_stored_login(&checked), "{checked}");
            assert_eq!(
                project.client_file(),
                CLIENT_FILE,
                "{action} dry run {dry_run}"
            );
        }
        let saved = project.apply(action, form(interval, &[shown()]), false);
        assert_eq!(saved["applied"], json!(true), "{saved}");
        assert!(gives_no_stored_login(&saved), "{saved}");
        assert_eq!(
            project.connections(),
            [written("", Some(STORED))],
            "{action}"
        );
        assert_eq!(
            project.section()["poll_interval_ms"].as_integer(),
            Some(interval)
        );
    }
}

/// A login value that the form gives replaces the stored one: a new password alone keeps the
/// stored user name, and a new user name and password replace both; a new user name alone keeps
/// no stored password, which belongs to the stored user name, so the Save is refused and writes
/// nothing (specification 11, communication apply mutation). Wrong behaviour caught: the stored
/// password written over a typed one, or sent with another user name.
#[test]
fn a_login_value_that_the_form_gives_replaces_only_itself() {
    let project = Project::new("password");
    let saved = project.apply(
        "upsert",
        form(
            250,
            &[changed(json!({ "username": "", "password": "n3w" }))],
        ),
        false,
    );
    assert_eq!(saved["applied"], json!(true), "{saved}");
    assert_eq!(
        project.connections(),
        [written("", Some(("operator", "n3w")))]
    );

    let project = Project::new("user");
    let refused = project.apply(
        "upsert",
        form(250, &[changed(json!({ "username": "engineer" }))]),
        false,
    );
    assert_eq!(refusals(&refused), missing("password"), "{refused}");
    assert!(gives_no_stored_login(&refused), "{refused}");
    assert_eq!(project.client_file(), CLIENT_FILE);
    let saved = project.apply(
        "upsert",
        form(
            250,
            &[changed(
                json!({ "username": "engineer", "password": "n3w" }),
            )],
        ),
        false,
    );
    assert_eq!(saved["applied"], json!(true), "{saved}");
    assert_eq!(
        project.connections(),
        [written("", Some(("engineer", "n3w")))]
    );
}

/// A form that gives the stored user name, or a blank password, keeps the stored password beside
/// it, with the user name and `auth` written as the form gives them, which the client file reads
/// without their surrounding blanks and the case of `auth`; `user_name` and `user` sign in with a
/// user name as `username` does (specification 11, communication apply mutation). Wrong behaviour
/// caught: the stored password kept only where the form leaves the user name out, so a form that
/// shows the user name is refused with `OPC UA connection 'plant-a' password is required`.
#[test]
fn a_form_that_gives_the_stored_user_name_keeps_the_stored_password() {
    for (changes, expected) in [
        (json!({ "username": "operator" }), "username = \"operator\""),
        (
            json!({ "username": " operator ", "password": "" }),
            "username = \" operator \"",
        ),
        (json!({ "auth": "User_Name" }), "auth = \"User_Name\""),
        (json!({ "auth": " user " }), "auth = \" user \""),
    ] {
        let project = Project::new("same-user");
        let saved = project.apply("upsert", form(250, &[changed(changes.clone())]), false);
        assert_eq!(saved["applied"], json!(true), "{changes}: {saved}");
        assert!(gives_no_stored_login(&saved), "{saved}");
        let mut connection = written("", Some(STORED));
        connection.extend(toml::from_str::<toml::Table>(expected).expect("the changes"));
        assert_eq!(project.connections(), [connection], "{changes}");
    }
}

/// A connection whose security changes keeps its stored user name but not its stored password,
/// which was saved for the connection's security: without a typed password the Save is refused
/// and writes nothing, and with one it writes the typed password. The same security written
/// otherwise, as the client file reads it, keeps the password, also where both leave it out
/// (specification 11, communication apply mutation). Wrong behaviour caught: a stored password sent
/// without encryption, or to a server whose certificate is not checked, by a request that never
/// gives it; and a connection without security that loses its password at every Save.
#[test]
fn a_connection_whose_security_changes_keeps_no_stored_password() {
    for change in [
        json!({ "security_policy": "none", "security_mode": "none" }),
        json!({ "security_mode": "sign" }),
        json!({ "trust_server_certificate": true }),
    ] {
        let project = Project::new("security");
        let refused = project.apply("upsert", form(250, &[changed(change.clone())]), false);
        assert_eq!(
            refusals(&refused),
            missing("password"),
            "{change}: {refused}"
        );
        assert!(gives_no_stored_login(&refused), "{refused}");
        assert_eq!(project.client_file(), CLIENT_FILE, "{change}");

        let mut typed = change.clone();
        typed["password"] = json!("n3w");
        let saved = project.apply("upsert", form(250, &[changed(typed)]), false);
        assert_eq!(saved["applied"], json!(true), "{change}: {saved}");
        let mut connection = written("", Some(("operator", "n3w")));
        connection.extend(
            toml::Value::try_from(&change)
                .expect("the change")
                .as_table()
                .cloned()
                .expect("a table"),
        );
        assert_eq!(project.connections(), [connection], "{change}");
    }

    let project = Project::new("same-security");
    let same = json!({
        "security_policy": "Basic256Sha256",
        "security_mode": "sign-and-encrypt",
        "trust_server_certificate": null,
    });
    let saved = project.apply("upsert", form(250, &[changed(same)]), false);
    assert_eq!(saved["applied"], json!(true), "{saved}");
    let mut connection = written(
        "security_policy = \"Basic256Sha256\"\nsecurity_mode = \"sign-and-encrypt\"",
        Some(STORED),
    );
    connection.remove("trust_server_certificate");
    assert_eq!(project.connections(), [connection]);

    // A connection without security, whose stored file and form both leave it out (`none`).
    let without_security = CLIENT_FILE.replace(
        "security_policy = \"basic256sha256\"\nsecurity_mode = \"sign_and_encrypt\"\n",
        "",
    );
    assert_ne!(without_security, CLIENT_FILE);
    let project = Project::storing("no-security", "opcua_client.toml", &without_security);
    let left_out = json!({ "security_policy": null, "security_mode": null });
    let saved = project.apply("upsert", form(250, &[changed(left_out)]), false);
    assert_eq!(saved["applied"], json!(true), "{saved}");
    let mut connection = written("", Some(STORED));
    connection.remove("security_policy");
    connection.remove("security_mode");
    assert_eq!(project.connections(), [connection]);
}

/// A connection moved to another server, or renamed, keeps no stored login, which was saved for
/// `plant-a` at its server: without a typed login the Save is refused and writes nothing, and with
/// one it writes the typed login (specification 11, communication apply mutation). Wrong behaviour
/// caught: a stored login sent to a server that it was not saved for.
#[test]
fn a_connection_moved_to_another_server_or_renamed_keeps_no_login() {
    let moved = json!({ "endpoint_url": "opc.tcp://10.0.0.9:4840" });
    let renamed = json!({ "name": "plant-b" });
    for change in [moved.clone(), renamed.clone()] {
        let project = Project::new("moved");
        let refused = project.apply("upsert", form(250, &[changed(change.clone())]), false);
        assert_eq!(refused["applied"], json!(false), "{refused}");
        let expected = if change == renamed {
            vec![(
                "_".to_owned(),
                "invalid config 'OPC UA connection 'plant-b' username is required'".to_owned(),
            )]
        } else {
            missing("username")
        };
        assert_eq!(refusals(&refused), expected, "{refused}");
        assert!(gives_no_stored_login(&refused), "{refused}");
        assert_eq!(project.client_file(), CLIENT_FILE);
    }
    let project = Project::new("moved-login");
    let mut typed = moved;
    typed["username"] = json!("engineer");
    typed["password"] = json!("n3w");
    let saved = project.apply("upsert", form(250, &[changed(typed)]), false);
    assert_eq!(saved["applied"], json!(true), "{saved}");
    assert_eq!(
        project.connections(),
        [written(
            "endpoint_url = \"opc.tcp://10.0.0.9:4840\"",
            Some(("engineer", "n3w"))
        )]
    );
}

/// A connection switched to anonymous access keeps no stored login (specification 11,
/// communication apply mutation). Wrong behaviour caught: the stored login kept beside `auth =
/// "anonymous"`, which the client file refuses.
#[test]
fn a_connection_switched_to_anonymous_keeps_no_login() {
    let project = Project::new("anonymous");
    let saved = project.apply(
        "upsert",
        form(
            250,
            &[changed(
                json!({ "auth": "anonymous", "username_set": false }),
            )],
        ),
        false,
    );
    assert_eq!(saved["applied"], json!(true), "{saved}");
    assert_eq!(
        project.connections(),
        [written("auth = \"anonymous\"", None)]
    );
}

/// A point's `writable` that contradicts its `access` stays, and the client file refuses the point
/// as it refuses one that gives both; a point that gives the legacy `writable` alone is written as
/// it is given (specification 11, communication apply mutation). Wrong behaviour caught: a
/// contradiction that one of the two silently wins, and a legacy `writable` taken out.
#[test]
fn a_writable_that_contradicts_its_access_stays_refused() {
    let project = Project::new("writable");
    let mut contradicting = shown();
    contradicting["points"][0]["writable"] = json!(true);
    let refused = project.apply("upsert", form(250, &[contradicting]), false);
    assert_eq!(
        refusals(&refused),
        [(
            "_".to_owned(),
            "invalid config 'OPC UA client point must not set both access and legacy writable'"
                .to_owned(),
        )],
        "{refused}"
    );
    assert_eq!(project.client_file(), CLIENT_FILE);

    let mut legacy = shown();
    legacy["points"][1]
        .as_object_mut()
        .expect("a point")
        .remove("access");
    let saved = project.apply("upsert", form(250, &[legacy]), false);
    assert_eq!(saved["applied"], json!(true), "{saved}");
    let points = project.connections()[0]["points"].clone();
    assert_eq!(
        points,
        toml::Value::try_from(vec![
            json!({ "var": "Level", "node_id": "ns=2;s=Level", "type": "REAL", "access": "read" }),
            json!({ "var": "Pump", "node_id": "ns=2;s=Pump", "type": "BOOL", "writable": true }),
        ])
        .expect("the expected points")
    );
}

/// A request that moves the client file to `opcua_client.toml`, as the form's default path does,
/// keeps the logins of the file that `runtime.toml` names, which stores them (specification 11,
/// communication apply mutation; checklist G586). Wrong behaviour caught: the logins looked up in
/// the file that the request names, which does not exist yet, so the Save is refused with
/// `OPC UA connection 'plant-a' username is required`.
#[test]
fn a_request_that_moves_the_client_file_keeps_its_logins() {
    let project = Project::at("moved-file", "conf/plant.toml");
    let saved = project.apply("upsert", form(250, &[shown()]), false);
    assert_eq!(saved["applied"], json!(true), "{saved}");
    assert_eq!(project.connections(), [written("", Some(STORED))]);
    assert_eq!(project.file("conf/plant.toml"), CLIENT_FILE);
    assert_eq!(
        project.section()["config_path"].as_str(),
        Some("opcua_client.toml")
    );
}

/// An Add of `connections` as the browse pane of Devices & Connections sends it: the client
/// enabled and the connections, nothing else.
fn added(connections: &[Value]) -> Value {
    json!({ "enabled": true, "connections": connections })
}

/// A connection as the browse pane builds it for the server at `endpoint`, named `name`, from the
/// ticked nodes `points`, `(var, node_id)` each, every one a `REAL` that it reads; without a login.
fn browsed(name: &str, endpoint: &str, points: &[(&str, &str)]) -> Value {
    let points: Vec<Value> = points
        .iter()
        .map(|(var, node_id)| {
            json!({ "var": var, "node_id": node_id, "type": "REAL", "access": "read" })
        })
        .collect();
    json!({
        "name": name,
        "endpoint_url": endpoint,
        "security_policy": "none",
        "security_mode": "none",
        "auth": "anonymous",
        "trust_server_certificate": false,
        "points": points,
    })
}

/// An Add of another server's connection writes it after `plant-a`, which stays as it is stored,
/// its login among it (specification 11, communication apply mutation and security). Wrong
/// behaviour caught: the client file written with the added connection alone, which removed
/// `plant-a`, its points and its login (until checklist G585), and the added connection put in
/// `plant-a`'s place.
#[test]
fn an_add_of_another_servers_connection_keeps_every_stored_connection_and_its_login() {
    let project = Project::new("add-another-server");
    let answer = project.apply(
        "add",
        added(&[browsed(
            "plant-b",
            "opc.tcp://10.0.0.6:4840",
            &[("Flow", "ns=2;s=Flow")],
        )]),
        false,
    );
    assert_eq!(answer["applied"], json!(true), "{answer}");
    assert!(gives_no_stored_login(&answer), "{answer}");
    assert_eq!(
        project.client_file(),
        format!(
            "{CLIENT_FILE}\n[[connections]]\nauth = \"anonymous\"\n\
             endpoint_url = \"opc.tcp://10.0.0.6:4840\"\nname = \"plant-b\"\n\
             security_mode = \"none\"\nsecurity_policy = \"none\"\n\
             trust_server_certificate = false\n\n[[connections.points]]\naccess = \"read\"\n\
             node_id = \"ns=2;s=Flow\"\ntype = \"REAL\"\nvar = \"Flow\"\n"
        )
    );
}

/// An Add for `plant-a`'s server under its name gives `plant-a` the ticked node that it does not
/// bind yet, after its last point; the node that it binds already is no change, and its security,
/// login and timing stay, though the browse pane gives none of them (specification 11,
/// communication apply mutation and security). Wrong behaviour caught: `plant-a` replaced by the
/// added connection, which loses its points, its security and its login (until checklist G585),
/// and `Level` written twice.
#[test]
fn an_add_for_a_stored_connection_gives_it_only_the_points_that_it_does_not_bind() {
    let project = Project::new("add-to-stored");
    let answer = project.apply(
        "add",
        added(&[browsed(
            "plant-a",
            PLANT_A,
            &[("Level", "ns=2;s=Level"), ("Speed", "ns=2;s=Speed")],
        )]),
        false,
    );
    assert_eq!(answer["applied"], json!(true), "{answer}");
    assert!(gives_no_stored_login(&answer), "{answer}");
    assert_eq!(
        project.client_file(),
        format!(
            "{CLIENT_FILE}\n[[connections.points]]\naccess = \"read\"\n\
             node_id = \"ns=2;s=Speed\"\ntype = \"REAL\"\nvar = \"Speed\"\n"
        )
    );
}

/// An Add that binds `Level`, which `plant-a` reads from `ns=2;s=Level`, to another node is refused
/// as a variable bound twice, and the client file stays as it is (specification 11, communication
/// apply mutation and security). Wrong behaviour caught: the stored binding moved to the other
/// node, or the added point left out while the Add answers that it applied.
#[test]
fn an_add_that_binds_a_bound_variable_to_another_node_is_refused_and_changes_nothing() {
    let project = Project::new("add-bound-twice");
    let answer = project.apply(
        "add",
        added(&[browsed(
            "plant-a",
            PLANT_A,
            &[("Level", "ns=2;s=Tank.Level")],
        )]),
        false,
    );
    assert_eq!(answer["applied"], json!(false), "{answer}");
    assert!(gives_no_stored_login(&answer), "{answer}");
    assert_eq!(
        refusals(&answer),
        [(
            "_".to_owned(),
            "invalid config 'OPC UA point 'Level' is bound more than once; one binding per \
             declared variable is required'"
                .to_owned()
        )]
    );
    assert_eq!(project.client_file(), CLIENT_FILE);
}

/// An Add of a connection named `plant-a` for another server is refused as a name declared twice,
/// and the client file stays as it is (specification 11, communication apply mutation and
/// security). Wrong behaviour caught: the other server's node added to `plant-a`, which would read
/// it from `plant-a`'s server with `plant-a`'s login.
#[test]
fn an_add_of_a_stored_name_for_another_server_is_refused_and_changes_nothing() {
    let project = Project::new("add-name-twice");
    let answer = project.apply(
        "add",
        added(&[browsed(
            "plant-a",
            "opc.tcp://10.0.0.9:4840",
            &[("Flow", "ns=2;s=Flow")],
        )]),
        false,
    );
    assert_eq!(answer["applied"], json!(false), "{answer}");
    assert!(gives_no_stored_login(&answer), "{answer}");
    assert_eq!(
        refusals(&answer),
        [(
            "_".to_owned(),
            "invalid config 'OPC UA connection name 'plant-a' is declared more than once'"
                .to_owned()
        )]
    );
    assert_eq!(project.client_file(), CLIENT_FILE);
}

/// Specification 11, communication security: a test or a browse of a stored connection signs in
/// with its stored login, which the panel never holds. Catches "auth needs username" at every saved
/// server with a login, and a stored password that goes to another server or without encryption.
#[test]
fn a_test_of_a_stored_connection_signs_in_and_another_server_never_gets_its_login() {
    let project = Project::new("stored-login");
    let target = json!({
        "name": "plant-a", "endpoint_url": PLANT_A, "auth": "username",
        "security_policy": "basic256sha256", "security_mode": "sign_and_encrypt",
        "trust_server_certificate": false,
    });
    let login = |target: &Value| {
        let target = super::with_stored_login(Some(&project.root), target);
        let text = |key: &str| target[key].as_str().map(str::to_owned);
        (text("username"), text("password"))
    };
    let stored = (Some(STORED.0.to_owned()), Some(STORED.1.to_owned()));
    assert_eq!(login(&target), stored);
    let mut masked = target.clone();
    masked["username"] = json!("<redacted>");
    masked["password"] = json!("<redacted>");
    assert_eq!(
        login(&masked),
        stored,
        "a masked login stands for the stored one"
    );

    let changed = |key: &str, value: Value| {
        let mut target = target.clone();
        target[key] = value;
        target
    };
    let elsewhere = changed("endpoint_url", json!("opc.tcp://10.0.0.66:4840"));
    assert_eq!(login(&elsewhere), (None, None));
    assert_eq!(login(&changed("name", json!("plant-b"))), (None, None));
    let (_, password) = login(&changed("security_policy", json!("none")));
    assert_eq!(
        password, None,
        "never without the encryption it was saved with"
    );
    let typed = changed("password", json!("typed"));
    assert_eq!(login(&typed).1.as_deref(), Some("typed"));
    assert_eq!(super::with_stored_login(None, &target), target);
}
