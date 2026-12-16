//! A `comm.test` of a connection's form keeps the values that the project stores for the
//! connection, as `comm.apply` keeps them (specification 11, communication apply mutation and
//! security; checklist G700). Each expected value is worked out from that section.

use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;

use serde_json::{json, Map, Value as JsonValue};

use super::*;

static NEXT_PROJECT_ID: AtomicU64 = AtomicU64::new(0);

/// The refusal of a secret on an untrusted channel.
const SECRET_ON_UNTRUSTED: &str =
    "Secret fields cannot be sent over an untrusted runtime control channel.";

/// A project folder that holds `files`, each a path in the folder and its text.
fn project(label: &str, files: &[(&str, String)]) -> PathBuf {
    let id = NEXT_PROJECT_ID.fetch_add(1, Ordering::Relaxed);
    let root = trust_test_support::unique_temp_path(&format!(
        "trust-comm-test-kept-{}-{label}-{id}",
        std::process::id()
    ));
    fs::create_dir_all(&root).expect("create the project");
    for (path, text) in files {
        let path = root.join(path);
        fs::create_dir_all(path.parent().expect("a folder")).expect("create the folder");
        fs::write(path, text).expect("write the project's file");
    }
    root
}

/// A broker's address where one TCP connection is accepted.
fn one_shot_broker() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind listener");
    let address = listener.local_addr().expect("listener address").to_string();
    thread::spawn(move || {
        let _ = listener.accept();
    });
    address
}

/// A `comm.test` of `protocol` over an untrusted channel, as from a runtime's client on another
/// computer over plain TCP, at the runtime whose project is `root`.
fn untrusted_test(
    root: &Path,
    protocol: &str,
    params: JsonValue,
    instance_id: Option<&str>,
) -> CommTestResponse {
    test_request(
        CommTestRequest {
            protocol: protocol.to_owned(),
            params,
            credential_channel: Some("untrusted_remote_plain_tcp".to_owned()),
            instance_id: instance_id.map(str::to_owned),
        },
        Some(root),
    )
}

fn refusals(response: &CommTestResponse) -> Vec<(&str, &str)> {
    response
        .field_errors
        .iter()
        .map(|error| (error.field.as_str(), error.message.as_str()))
        .collect()
}

fn object(value: JsonValue) -> Map<String, JsonValue> {
    value.as_object().cloned().expect("an object")
}

/// The project stores, as `mqtt:0`, an MQTT connection to `broker` for the user `plant` with the
/// password `s3cret`. A test of its form that names `mqtt:0` and keeps the password as the marker
/// passes an untrusted channel and tests the broker, with `s3cret` in the marker's place and its
/// own `timeout_ms` kept. The marker without the instance, a password typed over it, the marker
/// beside another user name, an instance that is not stored and one of another protocol are each
/// refused before the probe. Wrong behaviour caught: the test of a form that keeps its stored
/// password refused at a runtime on another computer (checklist G700), the marker tested as the
/// password, a typed secret let through, and the stored value kept for another destination or from
/// an instance that the test does not name.
#[test]
fn a_test_that_names_its_instance_keeps_the_stored_password_over_an_untrusted_channel() {
    let broker = one_shot_broker();
    let root = project(
        "mqtt",
        &[(
            "io.toml",
            format!(
                "[[io.drivers]]\nname = \"mqtt\"\n\
                 params = {{ broker = \"{broker}\", username = \"plant\", \
                 password = \"s3cret\" }}\n"
            ),
        )],
    );
    let form = |username: &str, password: &str| {
        json!({
            "broker": broker,
            "username": username,
            "password": password,
            "timeout_ms": 250,
        })
    };

    let mut kept = object(form("plant", "<redacted>"));
    kept_for_test(Some(&root), "mqtt", Some("mqtt:0"), &mut kept).expect("the password is kept");
    assert_eq!(kept, object(form("plant", "s3cret")));

    let tested = untrusted_test(&root, "mqtt", form("plant", "<redacted>"), Some("mqtt:0"));
    assert!(tested.ok, "{tested:?}");
    assert!(tested.field_errors.is_empty(), "{tested:?}");

    for (params, instance_id, refusal) in [
        (
            form("plant", "<redacted>"),
            None,
            ("password", SECRET_ON_UNTRUSTED),
        ),
        (
            form("plant", "typed-pass"),
            Some("mqtt:0"),
            ("password", SECRET_ON_UNTRUSTED),
        ),
        (
            form("other", "<redacted>"),
            Some("mqtt:0"),
            (
                "password",
                "The connection's destination or login changed, so its stored value is not kept. \
                 Enter it again.",
            ),
        ),
        (
            form("plant", "<redacted>"),
            Some("mqtt:1"),
            ("instance_id", "Configured instance was not found."),
        ),
        (
            form("plant", "<redacted>"),
            Some("modbus_tcp:0"),
            (
                "instance_id",
                "Configured instance belongs to a different protocol.",
            ),
        ),
    ] {
        let refused = untrusted_test(&root, "mqtt", params.clone(), instance_id);
        assert!(!refused.ok, "{params} {instance_id:?}: {refused:?}");
        assert_eq!(refusals(&refused), [refusal], "{params} {instance_id:?}");
    }
}

/// The client file that `runtime.toml` names, `clients/plant.toml`, stores the connection `Plant`
/// at an endpoint where nothing answers, with security `none`, signing in as `operator` with the
/// password `stored-pass`. A test of the connection whose form leaves the login blank, as the
/// topology never gives it, signs in with that login: the probe tries the endpoint and finds it
/// unreachable, and asks for no login, over an untrusted channel too. The same name at another
/// endpoint keeps nothing, and another security mode keeps the user name alone. Wrong behaviour
/// caught: the test that asked for the password of a stored login (checklist G700), the login of
/// the default client file in place of the one that `runtime.toml` names, and a stored password
/// sent to another endpoint or over another security.
#[test]
fn a_test_of_an_opcua_client_connection_signs_in_with_its_stored_login() {
    let held = trust_test_support::refused_loopback_port();
    let endpoint = format!("opc.tcp://127.0.0.1:{}/plant", held.port());
    let root = project(
        "opcua",
        &[
            (
                "runtime.toml",
                "[runtime.opcua_client]\nenabled = true\nconfig_path = \"clients/plant.toml\"\n"
                    .to_owned(),
            ),
            (
                "clients/plant.toml",
                format!(
                    "[[connections]]\nname = \"Plant\"\nendpoint_url = \"{endpoint}\"\n\
                     security_policy = \"none\"\nsecurity_mode = \"none\"\nauth = \"username\"\n\
                     username = \"operator\"\npassword = \"stored-pass\"\n"
                ),
            ),
        ],
    );
    let connection = |endpoint: &str, mode: &str| {
        json!({
            "name": "Plant", "endpoint_url": endpoint, "security_policy": "none",
            "security_mode": mode, "auth": "username", "username": "", "password": "",
        })
    };

    for (tested, login) in [
        (connection(&endpoint, "none"), ["operator", "stored-pass"]),
        (
            connection("opc.tcp://127.0.0.1:4841/other", "none"),
            ["", ""],
        ),
        (connection(&endpoint, "sign"), ["operator", ""]),
    ] {
        let mut params = object(tested.clone());
        kept_for_test(Some(&root), "opcua_client", None, &mut params).expect("nothing refused");
        assert_eq!(
            [params["username"].clone(), params["password"].clone()],
            login.map(|value| json!(value)),
            "{tested}"
        );
    }

    let signed_in = untrusted_test(&root, "opcua_client", connection(&endpoint, "none"), None);
    assert!(signed_in.field_errors.is_empty(), "{signed_in:?}");
    assert!(!signed_in.ok);
    assert_eq!(
        signed_in.error.as_ref().map(|error| error.code.as_str()),
        Some("endpoint_unreachable"),
        "{signed_in:?}"
    );

    let elsewhere = project("opcua-none", &[]);
    let asked = untrusted_test(
        &elsewhere,
        "opcua_client",
        connection(&endpoint, "none"),
        None,
    );
    assert_eq!(
        refusals(&asked),
        [("username", "Enter the OPC UA username.")]
    );
}
