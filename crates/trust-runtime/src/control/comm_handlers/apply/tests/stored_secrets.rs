//! Specification 11, communication apply mutation and security: a stored password that a form sends back as
//! `<redacted>`.

use super::*;

/// The refusal of a marker that keeps a stored password beside a changed destination
/// (specification 11, communication apply mutation).
const DESTINATION_CHANGED: [(&str, &str); 1] = [(
    "password",
    "The connection's destination or login changed, so its stored value is not kept. Enter it again.",
)];

/// The refusal of a marker for which nothing is stored (specification 11, communication apply
/// mutation).
const NOTHING_STORED: [(&str, &str); 1] =
    [("password", "No value is stored here to keep. Enter it.")];

/// The refusal of an instance that is not configured.
const NOT_FOUND: [(&str, &str); 1] = [("instance_id", "Configured instance was not found.")];

/// `comm.apply` of an MQTT connection with the request's `fields` (its action and selection) and
/// the parameters `params`, over a channel on the same computer.
fn mqtt_request(
    root: &std::path::Path,
    fields: serde_json::Value,
    params: serde_json::Value,
) -> CommApplyResponse {
    let mut payload = json!({
        "protocol": "mqtt",
        "params": params,
        "credential_channel": "trusted_same_host",
    });
    for (key, value) in fields.as_object().expect("the request's fields") {
        payload[key] = value.clone();
    }
    apply_request_with_project_root(Some(root), request(payload))
}

/// Asserts that `answer` gives no stored password.
fn gives_no_password(answer: &CommApplyResponse) {
    let text = serde_json::to_string(answer).expect("the answer's JSON");
    assert!(
        !text.contains("s3cret"),
        "the answer gives the password: {text}"
    );
}

/// A connection form that is saved with the parameters that the fleet topology gave it sends the
/// stored password back as `<redacted>`. Its edit, its Enable (an upsert of the instance), the
/// command line's upsert (the first instance), a dry run and a validation keep the password that
/// `io.toml` stores, and a password typed over the marker is written; each answer gives the
/// password as `<redacted>` (specification 11, communication apply mutation). Wrong behaviour
/// caught: the marker written as the password, which the broker then refuses at the runtime's next
/// start (until checklist G578), and an answer that gives the stored password.
#[test]
fn a_form_saved_with_the_redacted_password_keeps_the_stored_password() {
    let root = project("kept-password");
    fs::write(
        root.join("io.toml"),
        "[[io.drivers]]\nname = \"mqtt\"\n\
         params = { broker = \"127.0.0.1:1883\", username = \"plant\", password = \"s3cret\", reconnect_ms = 500 }\n",
    )
    .expect("write io.toml");
    let params = |password: &str, reconnect_ms: i64| {
        json!({
            "broker": "127.0.0.1:1883",
            "username": "plant",
            "password": password,
            "reconnect_ms": reconnect_ms,
        })
    };
    let edit = json!({ "action": "edit", "instance_id": "mqtt:0" });

    let edited = mqtt_request(&root, edit.clone(), params("<redacted>", 750));
    assert!(edited.applied, "{edited:?}");
    let driver = first_driver_params(&root);
    assert_eq!(driver["password"].as_str(), Some("s3cret"));
    assert_eq!(driver["reconnect_ms"].as_integer(), Some(750));
    assert_eq!(
        edited.params.as_ref().map(|params| &params["password"]),
        Some(&json!("<redacted>"))
    );
    gives_no_password(&edited);

    for (fields, reconnect_ms) in [
        (json!({ "action": "upsert", "instance_id": "mqtt:0" }), 800),
        (json!({ "action": "upsert" }), 850),
    ] {
        let enabled = mqtt_request(&root, fields, params("<redacted>", reconnect_ms));
        assert!(enabled.applied, "{enabled:?}");
        let driver = first_driver_params(&root);
        assert_eq!(driver["password"].as_str(), Some("s3cret"));
        assert_eq!(driver["reconnect_ms"].as_integer(), Some(reconnect_ms));
        gives_no_password(&enabled);
    }

    let written = fs::read_to_string(root.join("io.toml")).expect("read io.toml");
    for fields in [
        json!({ "action": "edit", "instance_id": "mqtt:0", "dry_run": true }),
        json!({ "action": "validate", "instance_id": "mqtt:0" }),
    ] {
        let checked = mqtt_request(&root, fields, params("<redacted>", 900));
        assert!(
            !checked.applied && checked.field_errors.is_empty(),
            "{checked:?}"
        );
        gives_no_password(&checked);
    }
    assert_eq!(
        fs::read_to_string(root.join("io.toml")).expect("read io.toml"),
        written
    );

    let typed = mqtt_request(&root, edit, params("n3w-s3cret", 750));
    assert!(typed.applied, "{typed:?}");
    assert_eq!(
        first_driver_params(&root)["password"].as_str(),
        Some("n3w-s3cret")
    );
    fs::remove_dir_all(&root).ok();
}

/// The refusal of a secret sent over an untrusted channel (specification 11, communication apply
/// mutation and security).
const SECRET_ON_UNTRUSTED: [(&str, &str); 1] = [(
    "password",
    "Secret fields cannot be sent over an untrusted runtime control channel.",
)];

/// Over an untrusted channel, as from a runtime's client on another computer over plain TCP, a
/// form that keeps its stored password as `<redacted>` is applied: the marker bears no secret, and
/// the runtime keeps the password stored in its place. A password typed over the marker is refused
/// as a secret on that channel, and the marker beside a changed broker, or in an add, is refused as
/// on any channel; nothing is written by a refused request, and no answer gives the stored
/// password (specification 11, communication apply mutation and security). Wrong behaviour caught:
/// the marker refused as a secret (until checklist G580), a typed secret let through, and the
/// destination rule or the add's refusal lost on that channel.
#[test]
fn a_form_that_keeps_its_stored_password_applies_over_an_untrusted_channel() {
    let root = project("remote-kept-password");
    let stored = "[[io.drivers]]\nname = \"mqtt\"\n\
         params = { broker = \"127.0.0.1:1883\", username = \"plant\", password = \"s3cret\", reconnect_ms = 500 }\n";
    fs::write(root.join("io.toml"), stored).expect("write io.toml");
    let remote = |fields: serde_json::Value, broker: &str, password: &str| {
        let mut payload = json!({
            "protocol": "mqtt",
            "params": {
                "broker": broker,
                "username": "plant",
                "password": password,
                "reconnect_ms": 750,
            },
            "credential_channel": "untrusted_remote_plain_tcp",
        });
        for (key, value) in fields.as_object().expect("the request's fields") {
            payload[key] = value.clone();
        }
        apply_request_with_project_root(Some(root.as_path()), request(payload))
    };
    let edit = json!({ "action": "edit", "instance_id": "mqtt:0" });

    for (fields, broker, password, expected) in [
        (
            edit.clone(),
            "127.0.0.1:1883",
            "n3w-pass",
            &SECRET_ON_UNTRUSTED[..],
        ),
        (
            edit.clone(),
            "127.0.0.1:1884",
            "<redacted>",
            &DESTINATION_CHANGED[..],
        ),
        (
            json!({ "action": "add" }),
            "127.0.0.1:1883",
            "<redacted>",
            &NOTHING_STORED[..],
        ),
    ] {
        let refused = remote(fields.clone(), broker, password);
        assert!(!refused.applied, "{fields} {password}: {refused:?}");
        assert_eq!(refusals(&refused), expected, "{fields} {password}");
        gives_no_password(&refused);
    }
    assert_eq!(
        fs::read_to_string(root.join("io.toml")).expect("read io.toml"),
        stored
    );

    let kept = remote(edit, "127.0.0.1:1883", "<redacted>");
    assert!(kept.applied, "{kept:?}");
    let driver = first_driver_params(&root);
    assert_eq!(driver["password"].as_str(), Some("s3cret"));
    assert_eq!(driver["reconnect_ms"].as_integer(), Some(750));
    gives_no_password(&kept);
    fs::remove_dir_all(&root).ok();
}

/// A marker keeps a stored password only where the request keeps the instance's destination. With
/// the marker, an edit or an upsert that changes the broker or the user name is refused as a
/// changed destination; an add, and an edit or a validation of an instance that stores no password,
/// as nothing stored. A refused parameter is refused for itself, a request about a connection that
/// changed since it was shown or about an instance that is not configured is refused for that, a
/// validation as well, and no refusal gives the stored password; nothing is written (specification
/// 11, communication apply mutation; I/O configuration routes). Wrong behaviour caught: the stored
/// password sent to another broker or under another user name, the marker written as a password
/// (until checklist G578), a destination refusal in place of a parameter's own refusal or of the
/// instance's, and a validation of an instance that is not configured answered as valid.
#[test]
fn a_redacted_password_that_keeps_no_stored_destination_is_refused_and_nothing_is_written() {
    let root = project("refused-marker");
    let stored = "[[io.drivers]]\nname = \"mqtt\"\n\
                  params = { broker = \"127.0.0.1:1883\", username = \"plant\", password = \"s3cret\" }\n\n\
                  [[io.drivers]]\nname = \"mqtt\"\nparams = { broker = \"127.0.0.1:1884\" }\n";
    fs::write(root.join("io.toml"), stored).expect("write io.toml");
    let params = |broker: &str, username: &str| json!({ "broker": broker, "username": username, "password": "<redacted>" });
    let at = |action: &str, instance: &str| json!({ "action": action, "instance_id": instance });

    for (fields, params, expected) in [
        (
            at("edit", "mqtt:0"),
            params("127.0.0.1:1884", "plant"),
            &DESTINATION_CHANGED[..],
        ),
        (
            at("edit", "mqtt:0"),
            params("127.0.0.1:1883", "intruder"),
            &DESTINATION_CHANGED[..],
        ),
        (
            at("upsert", "mqtt:0"),
            params("127.0.0.1:1884", "plant"),
            &DESTINATION_CHANGED[..],
        ),
        (
            json!({ "action": "add" }),
            params("127.0.0.1:1883", "plant"),
            &NOTHING_STORED[..],
        ),
        (
            at("edit", "mqtt:1"),
            params("127.0.0.1:1884", "plant"),
            &NOTHING_STORED[..],
        ),
        (
            at("validate", "mqtt:1"),
            params("127.0.0.1:1884", "plant"),
            &NOTHING_STORED[..],
        ),
        (
            json!({
                "action": "edit",
                "instance_id": "mqtt:0",
                "expected_params": { "broker": "127.0.0.1:1884" },
            }),
            params("127.0.0.1:1883", "plant"),
            &CHANGED[..],
        ),
        (
            at("edit", "mqtt:2"),
            params("127.0.0.1:1883", "plant"),
            &NOT_FOUND[..],
        ),
        (
            at("validate", "mqtt:2"),
            params("127.0.0.1:1883", "plant"),
            &NOT_FOUND[..],
        ),
    ] {
        let refused = mqtt_request(&root, fields.clone(), params);
        assert!(!refused.applied, "{fields}: {refused:?}");
        assert_eq!(refusals(&refused), expected, "{fields}");
        gives_no_password(&refused);
    }

    let mut too_long = params("127.0.0.1:1883", "plant");
    too_long["keep_alive_s"] = json!(70_000);
    let refused = mqtt_request(&root, at("edit", "mqtt:0"), too_long);
    let fields: Vec<&str> = refusals(&refused).iter().map(|(field, _)| *field).collect();
    assert_eq!(fields, ["keep_alive_s"], "{refused:?}");
    gives_no_password(&refused);

    assert_eq!(
        fs::read_to_string(root.join("io.toml")).expect("read io.toml"),
        stored
    );
    fs::remove_dir_all(&root).ok();
}

/// A marker that stands for an empty stored password keeps it empty, as the I/O configuration
/// routes keep it: it keeps no credential, so a changed broker keeps it too. Beside the user name
/// that the connection keeps, the empty password stays, so that a broker that takes a user name
/// alone keeps the login; beside an empty user name both are then left out, as a form without a
/// login writes them (specification 11, communication apply mutation and I/O configuration routes;
/// specification 32 §3). Wrong behaviour caught: the form's empty values left out before the marker
/// is put back, so that a password is written without its user name, and a marker for an empty
/// password refused as if it kept a credential.
#[test]
fn a_redacted_empty_password_stays_empty_as_the_routes_keep_it() {
    let root = project("kept-empty-password");
    let io_toml = |username: &str| {
        format!(
            "[[io.drivers]]\nname = \"mqtt\"\n\
             params = {{ broker = \"127.0.0.1:1883\", username = \"{username}\", password = \"\" }}\n"
        )
    };
    let edit = json!({ "action": "edit", "instance_id": "mqtt:0" });
    let params = |broker: &str, username: &str| {
        json!({
            "broker": broker,
            "username": username,
            "password": "<redacted>",
            "reconnect_ms": 750,
        })
    };

    fs::write(root.join("io.toml"), io_toml("device-7")).expect("write io.toml");
    let alone = mqtt_request(&root, edit.clone(), params("127.0.0.1:1884", "device-7"));
    assert!(alone.applied, "{alone:?}");
    let driver = first_driver_params(&root);
    assert_eq!(driver["broker"].as_str(), Some("127.0.0.1:1884"));
    assert_eq!(driver["username"].as_str(), Some("device-7"));
    assert_eq!(driver["password"].as_str(), Some(""));

    fs::write(root.join("io.toml"), io_toml("")).expect("write io.toml");
    let no_login = mqtt_request(&root, edit, params("127.0.0.1:1883", ""));
    assert!(no_login.applied, "{no_login:?}");
    let driver = first_driver_params(&root);
    assert!(
        driver.get("username").is_none() && driver.get("password").is_none(),
        "a connection without a login writes neither key: {driver}"
    );
    assert_eq!(driver["reconnect_ms"].as_integer(), Some(750));
    fs::remove_dir_all(&root).ok();
}

/// A protocol that `runtime.toml` configures keeps no stored value by the marker `<redacted>`, so
/// over an untrusted channel the marker under a secret key is refused as a secret there, and
/// nothing is written; only an `io.toml` driver's protocol keeps a stored value by it, the rule
/// that the editor asks (specification 11, communication apply mutation and security). Wrong
/// behaviour caught: the marker let through into `runtime.toml`, where it would be taken as the
/// password itself, and the editor's rule told otherwise than the runtime.
#[test]
fn the_marker_is_a_secret_in_a_runtime_protocol_on_an_untrusted_channel() {
    let root = project("remote-runtime-marker");
    let stored = "[resource]\nname = \"Plant\"\n";
    fs::write(root.join("runtime.toml"), stored).expect("write runtime.toml");
    for (protocol, key) in [("opcua", "password"), ("mesh", "auth_token")] {
        let refused = apply_request_with_project_root(
            Some(root.as_path()),
            request(json!({
                "protocol": protocol,
                "params": { key: "<redacted>" },
                "credential_channel": "untrusted_remote_plain_tcp",
            })),
        );
        assert!(!refused.applied, "{protocol}: {refused:?}");
        assert_eq!(refusals(&refused), SECRET_ON_UNTRUSTED, "{protocol}");
        assert!(
            !crate::control::comm_apply_keeps_stored_secrets(protocol),
            "{protocol}"
        );
    }
    assert_eq!(
        fs::read_to_string(root.join("runtime.toml")).expect("read runtime.toml"),
        stored
    );
    for protocol in ["mqtt", "modbus-tcp"] {
        assert!(
            crate::control::comm_apply_keeps_stored_secrets(protocol),
            "{protocol}"
        );
    }
    fs::remove_dir_all(&root).ok();
}
