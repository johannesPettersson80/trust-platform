//! The OPC UA server's stored login through `comm.apply` of the server's form, by the in-process
//! entry that Devices & Connections writes a project's files with (specification 11,
//! communication apply mutation; checklist G570). Every expected section is the form's values
//! with the login written out below.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Value};
use smol_str::SmolStr;

use crate::bundle_template::render_runtime_toml;
use crate::control::comm_handlers::apply::apply_project_value;

static NEXT_PROJECT_ID: AtomicU64 = AtomicU64::new(0);

/// The login that the projects below store: an HMI panel's.
const STORED: (&str, &str) = ("operator", "s3cret");

/// The refusal of a server without anonymous access and without a login.
const NO_LOGIN: (&str, &str) = (
    "allow_anonymous",
    "Set a user name and a password, or allow clients without a login.",
);

/// A project folder whose `runtime.toml` is the product's template with its OPC UA server
/// enabled, `allow_anonymous` set to `anonymous` and the login `login`; removed when dropped.
struct Project {
    root: PathBuf,
}

impl Project {
    fn new(label: &str, anonymous: bool, login: Option<(&str, &str)>) -> Self {
        let mut doc: toml_edit::DocumentMut =
            render_runtime_toml(&SmolStr::new("login-runtime"), 10)
                .parse()
                .expect("the template is TOML");
        let server = doc["runtime"]["opcua"]
            .as_table_mut()
            .expect("the template's OPC UA server");
        server["enabled"] = toml_edit::value(true);
        server["allow_anonymous"] = toml_edit::value(anonymous);
        if let Some((username, password)) = login {
            server["username"] = toml_edit::value(username);
            server["password"] = toml_edit::value(password);
        }
        let id = NEXT_PROJECT_ID.fetch_add(1, Ordering::Relaxed);
        let root = trust_test_support::unique_temp_path(&format!(
            "trust-comm-login-{}-{label}-{id}",
            std::process::id()
        ));
        fs::create_dir_all(&root).expect("create the project");
        fs::write(root.join("runtime.toml"), doc.to_string()).expect("write runtime.toml");
        Self { root }
    }

    fn runtime_toml(&self) -> String {
        fs::read_to_string(self.root.join("runtime.toml")).expect("read runtime.toml")
    }

    /// The OPC UA server's section as `runtime.toml` stores it.
    fn server(&self) -> toml::Table {
        let parsed: toml::Table =
            toml::from_str(&self.runtime_toml()).expect("runtime.toml parses");
        parsed["runtime"]["opcua"]
            .as_table()
            .expect("the server's section")
            .clone()
    }

    /// `comm.apply` of the OPC UA server with `action`, the form's values `form` and `dry_run`.
    fn apply(&self, action: &str, form: Value, dry_run: bool) -> Value {
        apply_project_value(
            &self.root,
            json!({ "protocol": "opcua", "action": action, "params": form, "dry_run": dry_run }),
        )
        .expect("comm.apply answers")
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// The server's form as Devices & Connections sends it: the template's server, enabled, with
/// `allow_anonymous` set to `anonymous`, the publish interval `interval`, the user name and
/// password fields `login` (empty, as the form shows a saved login) and `remove_login`.
fn form(anonymous: bool, interval: i64, login: (&str, &str), remove_login: Value) -> Value {
    json!({
        "enabled": true,
        "listen": "0.0.0.0:4840",
        "endpoint_path": "/",
        "namespace_uri": "urn:trust:runtime",
        "publish_interval_ms": interval,
        "max_nodes": 128,
        "expose": [],
        "security_policy": "basic256sha256",
        "security_mode": "sign_and_encrypt",
        "allow_anonymous": anonymous,
        "username": login.0,
        "password": login.1,
        "remove_login": remove_login,
    })
}

/// The server's section that a Save of [`form`] writes, with the login `login`: never a
/// `remove_login`.
fn written(anonymous: bool, interval: i64, login: Option<(&str, &str)>) -> toml::Table {
    let mut section: toml::Table = toml::from_str(&format!(
        "enabled = true\nlisten = \"0.0.0.0:4840\"\nendpoint_path = \"/\"\n\
         namespace_uri = \"urn:trust:runtime\"\npublish_interval_ms = {interval}\nmax_nodes = 128\n\
         expose = []\nsecurity_policy = \"basic256sha256\"\nsecurity_mode = \"sign_and_encrypt\"\n\
         allow_anonymous = {anonymous}\n"
    ))
    .expect("the expected section");
    if let Some((username, password)) = login {
        section.insert("username".to_owned(), username.into());
        section.insert("password".to_owned(), password.into());
    }
    section
}

/// The field errors of `answer`, as pairs of field and message; an answer without any leaves the
/// list out.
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

/// The refusal `(field, message)` as [`refusals`] gives it.
fn refusal((field, message): (&str, &str)) -> Vec<(String, String)> {
    vec![(field.to_owned(), message.to_owned())]
}

/// Whether `answer` gives no value of the stored login [`STORED`].
fn gives_no_stored_login(answer: &Value) -> bool {
    let text = answer.to_string();
    !text.contains(STORED.0) && !text.contains(STORED.1)
}

/// A Save or Enable (an upsert), an edit and an add of the OPC UA server's form, whose user name
/// and password fields are empty since the form never shows a saved login, keep the stored login
/// with anonymous access off and on; a dry run and a validation of that form pass and write
/// nothing; no answer gives a value of the login (specification 11, communication apply
/// mutation). Wrong behaviour caught: the login deleted where anonymous access is on, and the Save
/// refused with `Set a user name and a password, or allow clients without a login.` where it is off
/// (until checklist G570).
#[test]
fn a_save_of_the_opcua_servers_form_keeps_its_stored_login() {
    for anonymous in [false, true] {
        let project = Project::new("keeps", anonymous, Some(STORED));
        for (action, interval) in [("upsert", 500), ("edit", 750), ("add", 800)] {
            let saved = project.apply(
                action,
                form(anonymous, interval, ("", ""), json!(false)),
                false,
            );
            assert_eq!(saved["applied"], json!(true), "{saved}");
            assert_eq!(project.server(), written(anonymous, interval, Some(STORED)));
            assert!(gives_no_stored_login(&saved), "{saved}");
        }
        let before = project.runtime_toml();
        for (action, dry_run) in [("upsert", true), ("validate", false)] {
            let checked = project.apply(
                action,
                form(anonymous, 900, ("", ""), json!(false)),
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
        }
        assert_eq!(project.runtime_toml(), before);
    }
}

/// A value of the login that the form gives replaces only itself: a new password alone keeps the
/// stored user name, a new user name alone keeps the stored password, and both replace the login
/// (specification 11, communication apply mutation). Wrong behaviour caught: a new password
/// refused with `OPC UA username and password must be set together.` because the user name that
/// the form never shows was not kept, or a stored value written over a typed one.
#[test]
fn a_login_value_that_the_form_gives_replaces_only_itself() {
    let project = Project::new("replaces", false, Some(STORED));
    for (given, login) in [
        (("", "n3w"), ("operator", "n3w")),
        (("panel", ""), ("panel", "n3w")),
        (("hmi", "t0p"), ("hmi", "t0p")),
    ] {
        let saved = project.apply("upsert", form(false, 250, given, json!(false)), false);
        assert_eq!(saved["applied"], json!(true), "{given:?}: {saved}");
        assert_eq!(
            project.server(),
            written(false, 250, Some(login)),
            "{given:?}"
        );
    }
}

/// `Remove saved login` saves the server without its stored login: with anonymous access on the
/// section keeps no login; with it off, a request without a new login is refused and writes
/// nothing, and one with a new login writes only that login. A `remove_login` that is no boolean
/// is refused and writes nothing, beside the request's other field errors, which are those of the
/// request with the stored login kept (specification 11, communication apply mutation). Wrong
/// behaviour caught: a login that cannot be removed from the form, a stored login written beside
/// the removal, `remove_login` written into `runtime.toml`, which the runtime then refuses to
/// load, and a refused `remove_login` that hides the request's other field errors.
#[test]
fn remove_saved_login_saves_the_server_without_it() {
    let anonymous = Project::new("remove-anonymous", true, Some(STORED));
    let removed = anonymous.apply("upsert", form(true, 250, ("", ""), json!(true)), false);
    assert_eq!(removed["applied"], json!(true), "{removed}");
    assert_eq!(anonymous.server(), written(true, 250, None));

    let secured = Project::new("remove-secured", false, Some(STORED));
    let before = secured.runtime_toml();
    for (remove_login, expected) in [
        (json!(true), refusal(NO_LOGIN)),
        (
            json!("yes"),
            refusal(("remove_login", "Choose whether to remove the saved login.")),
        ),
    ] {
        let refused = secured.apply("upsert", form(false, 250, ("", ""), remove_login), false);
        assert_eq!(refused["applied"], json!(false), "{refused}");
        assert_eq!(refusals(&refused), expected, "{refused}");
        assert!(gives_no_stored_login(&refused), "{refused}");
    }
    let mut misnamed = form(false, 250, ("", ""), json!("yes"));
    misnamed["endpoint_path"] = json!("opcua");
    let refused = secured.apply("upsert", misnamed, false);
    assert_eq!(
        refusals(&refused),
        [
            refusal(("remove_login", "Choose whether to remove the saved login.")),
            refusal(("endpoint_path", "Endpoint path must start with '/'.")),
        ]
        .concat(),
        "{refused}"
    );
    assert_eq!(secured.runtime_toml(), before);

    let replaced = secured.apply(
        "upsert",
        form(false, 250, ("hmi", "t0p"), json!(true)),
        false,
    );
    assert_eq!(replaced["applied"], json!(true), "{replaced}");
    assert_eq!(secured.server(), written(false, 250, Some(("hmi", "t0p"))));
}

/// A server that stores no login keeps none: its form without anonymous access and without a login
/// is refused as before, and with anonymous access on it is written without a login
/// (specification 11, communication apply mutation). Wrong behaviour caught: a login invented, or
/// a server without one accepted without anonymous access.
#[test]
fn a_server_without_a_stored_login_keeps_none() {
    let project = Project::new("none", false, None);
    let before = project.runtime_toml();
    let refused = project.apply("upsert", form(false, 250, ("", ""), json!(false)), false);
    assert_eq!(refusals(&refused), refusal(NO_LOGIN), "{refused}");
    assert_eq!(project.runtime_toml(), before);

    let saved = project.apply("upsert", form(true, 250, ("", ""), json!(false)), false);
    assert_eq!(saved["applied"], json!(true), "{saved}");
    assert_eq!(project.server(), written(true, 250, None));
}

/// A stored login whose values are blank is no login, which the runtime refuses to load, so a Save
/// with anonymous access on writes the server without it (specification 11, communication apply
/// mutation). Wrong behaviour caught: the blank values kept, so that the Save, which repaired such
/// a file before checklist G570, is refused with `runtime.opcua.username must not be empty`.
#[test]
fn a_stored_login_that_is_blank_is_not_kept() {
    let project = Project::new("blank", true, Some(("", "")));
    let saved = project.apply("upsert", form(true, 250, ("", ""), json!(false)), false);
    assert_eq!(saved["applied"], json!(true), "{saved}");
    assert_eq!(project.server(), written(true, 250, None));
}

/// A disable changes only `enabled` and a remove deletes the server's section; neither reads a
/// parameter, `remove_login` among them, so a disable keeps the stored login and a `remove_login`
/// that is no boolean refuses neither (specification 11, communication apply mutation). Wrong
/// behaviour caught: a disable that deletes the stored login, or that refuses the form's values.
#[test]
fn a_disable_and_a_remove_read_no_parameter() {
    let project = Project::new("disable", false, Some(STORED));
    let disabled = project.apply("disable", form(false, 250, ("", ""), json!("yes")), false);
    assert_eq!(disabled["applied"], json!(true), "{disabled}");
    let mut expected = written(false, 250, Some(STORED));
    expected.insert("enabled".to_owned(), false.into());
    assert_eq!(project.server(), expected);

    let removed = project.apply("remove", form(false, 250, ("", ""), json!("yes")), false);
    assert_eq!(removed["applied"], json!(true), "{removed}");
    let parsed: toml::Table = toml::from_str(&project.runtime_toml()).expect("runtime.toml parses");
    assert!(parsed["runtime"].get("opcua").is_none(), "{parsed}");
}
