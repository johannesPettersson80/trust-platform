use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::json;

use super::*;

mod certificates;

static NEXT_PROJECT_ID: AtomicU64 = AtomicU64::new(0);

fn project(label: &str) -> PathBuf {
    let id = NEXT_PROJECT_ID.fetch_add(1, Ordering::Relaxed);
    let root = trust_test_support::unique_temp_path(&format!(
        "trust-comm-apply-instance-id-{}-{label}-{id}",
        std::process::id()
    ));
    fs::create_dir_all(&root).expect("create comm.apply project");
    root
}

fn request(value: serde_json::Value) -> CommApplyRequest {
    serde_json::from_value(value).expect("decode comm.apply request")
}

fn modbus_params(address: &str, unit_id: u64) -> serde_json::Value {
    json!({
        "address": address,
        "unit_id": unit_id,
        "input_start": 0,
        "output_start": 0,
        "timeout_ms": 500,
        "on_error": "warn",
    })
}

#[test]
fn save_returns_the_written_instance_id() {
    let root = project("written-id");
    fs::write(
        root.join("io.toml"),
        concat!(
            "[io]\n",
            "safe_state = [{ address = \"%QW2\", value = \"4242\" }]\n",
            "\n",
            "[[io.drivers]]\n",
            "name = \"modbus-tcp\"\n",
            "\n",
            "[io.drivers.params]\n",
            "address = \"127.0.0.1:1502\"\n",
            "unit_id = 2\n",
            "input_start = 5\n",
            "output_start = 7\n",
            "timeout_ms = 750\n",
            "on_error = \"warn\"\n",
        ),
    )
    .expect("write io.toml");

    // spec 11 §6.8.1a: adding a second Modbus TCP driver writes it at index 1.
    let added = apply_request_with_project_root(
        Some(root.as_path()),
        request(json!({
            "protocol": "modbus_tcp",
            "action": "add",
            "params": modbus_params("127.0.0.1:1503", 3),
        })),
    );
    // A wrong implementation that echoed request.instance_id would answer None here.
    assert!(added.applied, "add must apply: {added:?}");
    assert_eq!(
        added.instance_id.as_deref(),
        Some("modbus_tcp:1"),
        "an add must answer the project-local id it wrote"
    );
    let text = fs::read_to_string(root.join("io.toml")).expect("read io.toml");
    let first = text.find("127.0.0.1:1502").expect("first driver address");
    let second = text.find("127.0.0.1:1503").expect("second driver address");
    assert!(
        first < second,
        "the added driver must be written at index 1: {text}"
    );

    // Editing the first driver keeps its index 0.
    let edited = apply_request_with_project_root(
        Some(root.as_path()),
        request(json!({
            "protocol": "modbus_tcp",
            "action": "edit",
            "instance_id": "modbus_tcp:0",
            "params": modbus_params("127.0.0.1:1504", 2),
        })),
    );
    // A wrong implementation that reused index 1 or echoed the request id fails here.
    assert!(edited.applied, "edit must apply: {edited:?}");
    assert_eq!(
        edited.instance_id.as_deref(),
        Some("modbus_tcp:0"),
        "an edit must answer the project-local id it wrote"
    );
    let text = fs::read_to_string(root.join("io.toml")).expect("read io.toml");
    assert!(text.contains("127.0.0.1:1504"), "{text}");
    assert!(
        !text.contains("127.0.0.1:1502"),
        "the edited driver must be replaced: {text}"
    );

    fs::remove_dir_all(&root).ok();
}

#[test]
fn a_modbus_driver_keeps_the_expected_identity_it_states_and_writes_no_blank_one() {
    // Specification 11, "Compare with the project" (the project's devices): a `modbus-tcp` driver states the
    // `vendor_name`, `product_code` and `revision` it expects, and a blank one states nothing. A wrong
    // implementation drops the stated keys (the search then compares against nothing), writes the blank
    // `revision = ""` into the file, or accepts a number where text is required.
    let root = project("expected-identity");
    let mut params = modbus_params("127.0.0.1:1502", 2);
    params["vendor_name"] = json!("Acme");
    params["product_code"] = json!("AC-100");
    params["revision"] = json!("  ");

    let applied = apply_request_with_project_root(
        Some(root.as_path()),
        request(json!({ "protocol": "modbus_tcp", "action": "add", "params": params })),
    );

    assert!(applied.applied, "the driver is written: {applied:?}");
    let written: toml::Table = fs::read_to_string(root.join("io.toml"))
        .expect("read io.toml")
        .parse()
        .expect("io.toml is a TOML document");
    let driver = &written["io"]["drivers"][0]["params"];
    assert_eq!(driver["vendor_name"].as_str(), Some("Acme"));
    assert_eq!(driver["product_code"].as_str(), Some("AC-100"));
    assert!(
        driver.get("revision").is_none(),
        "a blank expected revision states nothing and is not written: {driver}"
    );

    let mut wrong = modbus_params("127.0.0.1:1502", 2);
    wrong["product_code"] = json!(7);
    let refused = apply_request_with_project_root(
        Some(root.as_path()),
        request(json!({
            "protocol": "modbus_tcp", "action": "edit", "instance_id": "modbus_tcp:0", "params": wrong
        })),
    );
    assert!(!refused.applied, "a number is not a product code");
    assert_eq!(
        refused
            .field_errors
            .iter()
            .map(|error| (error.field.as_str(), error.message.as_str()))
            .collect::<Vec<_>>(),
        vec![(
            "product_code",
            "product_code: must be text, the identity the device is expected to report"
        )]
    );
    fs::remove_dir_all(&root).ok();
}

/// The MQTT parameters that `io.toml` at `root` holds for its first driver.
fn first_driver_params(root: &std::path::Path) -> toml::Value {
    let written: toml::Table = fs::read_to_string(root.join("io.toml"))
        .expect("read io.toml")
        .parse()
        .expect("io.toml is a TOML document");
    written["io"]["drivers"][0]["params"].clone()
}

#[test]
fn an_mqtt_user_name_alone_is_written_with_its_empty_password() {
    // Specification 32 §3: a connection form's empty password field gives no password where no username is
    // given, and beside a username the empty password stays, so a broker that takes a username alone is
    // configured. A wrong implementation leaves the empty password out, and the driver's rules then refuse the
    // username without its password; or it writes the empty username and password of a form without a login.
    let root = project("mqtt-user-name-alone");
    let params = json!({ "broker": "127.0.0.1:1883", "username": "device-7", "password": "" });
    let alone = apply_request_with_project_root(
        Some(root.as_path()),
        request(json!({ "protocol": "mqtt", "action": "add", "params": params })),
    );
    assert!(alone.applied, "the driver is written: {alone:?}");
    let driver = first_driver_params(&root);
    assert_eq!(driver["username"].as_str(), Some("device-7"));
    assert_eq!(driver["password"].as_str(), Some(""));

    let params = json!({ "broker": "127.0.0.1:1883", "username": "", "password": "" });
    let no_login = apply_request_with_project_root(
        Some(root.as_path()),
        request(json!({
            "protocol": "mqtt", "action": "edit", "instance_id": "mqtt:0", "params": params
        })),
    );
    assert!(no_login.applied, "the driver is written: {no_login:?}");
    let driver = first_driver_params(&root);
    assert!(
        driver.get("username").is_none() && driver.get("password").is_none(),
        "a form without a login writes neither key: {driver}"
    );
    fs::remove_dir_all(&root).ok();
}

/// The stored instances of the project at `root`, as `comm.apply` reads them.
fn stored_instances(root: &std::path::Path) -> Vec<IoDriverConfig> {
    load_io_config(root).expect("read io.toml").drivers
}

/// An edit changes the parameters of the instance that it selects and keeps its `enabled`, and an
/// upsert, which Devices & Connections' Enable sends, writes the instance enabled; an upsert that
/// selects no instance, the command line's default action, replaces the driver's first instance
/// and writes it enabled, and an add writes a new instance enabled (specification 11,
/// communication apply mutation). Wrong behaviour caught: an edit that enables a disabled
/// instance, which the runtime then starts at its next start (until checklist G533); an edit that
/// disables an enabled instance or takes another instance's flag; and an upsert, with or without
/// a selected instance, that leaves a disabled instance disabled, so that Enable would do nothing.
#[test]
fn an_edit_keeps_a_disabled_instance_disabled_and_an_upsert_enables_it() {
    let root = project("edit-keeps-enabled");
    fs::write(
        root.join("io.toml"),
        concat!(
            "[[io.drivers]]\n",
            "name = \"modbus-tcp\"\n",
            "params = { address = \"127.0.0.1:1502\", unit_id = 2 }\n",
            "\n",
            "[[io.drivers]]\n",
            "name = \"modbus-tcp\"\n",
            "enabled = false\n",
            "params = { address = \"127.0.0.1:1503\", unit_id = 3 }\n",
        ),
    )
    .expect("write io.toml");
    let apply = |action: &str, instance: Option<&str>, address: &str, unit_id: u64| {
        let response = apply_request_with_project_root(
            Some(root.as_path()),
            request(json!({
                "protocol": "modbus_tcp",
                "action": action,
                "instance_id": instance,
                "params": modbus_params(address, unit_id),
            })),
        );
        assert!(
            response.applied,
            "the {action} of {instance:?} is written: {response:?}"
        );
        response.instance_id
    };
    let written = || {
        stored_instances(&root)
            .iter()
            .map(|driver| {
                let address = driver.params.get("address").and_then(toml::Value::as_str);
                (address.unwrap_or_default().to_owned(), driver.enabled)
            })
            .collect::<Vec<_>>()
    };

    apply("edit", Some("modbus_tcp:1"), "127.0.0.1:1504", 3);
    apply("edit", Some("modbus_tcp:0"), "127.0.0.1:1505", 2);
    assert_eq!(
        written(),
        [
            ("127.0.0.1:1505".to_owned(), true),
            ("127.0.0.1:1504".to_owned(), false)
        ]
    );

    apply("upsert", Some("modbus_tcp:1"), "127.0.0.1:1504", 3);
    assert_eq!(
        written(),
        [
            ("127.0.0.1:1505".to_owned(), true),
            ("127.0.0.1:1504".to_owned(), true)
        ]
    );

    apply("disable", Some("modbus_tcp:0"), "127.0.0.1:1505", 2);
    assert_eq!(written()[0], ("127.0.0.1:1505".to_owned(), false));
    let upserted = apply("upsert", None, "127.0.0.1:1506", 2);
    let added = apply("add", None, "127.0.0.1:1507", 7);
    assert_eq!(upserted.as_deref(), Some("modbus_tcp:0"));
    assert_eq!(added.as_deref(), Some("modbus_tcp:2"));
    assert_eq!(
        written(),
        [
            ("127.0.0.1:1506".to_owned(), true),
            ("127.0.0.1:1504".to_owned(), true),
            ("127.0.0.1:1507".to_owned(), true)
        ]
    );
    fs::remove_dir_all(&root).ok();
}

/// An instance ID that is not `protocol:index` selects no instance, so an edit or an upsert that
/// names one fails closed and writes nothing (specification 11, communication apply mutation:
/// missing, stale, cross-protocol and wrong-slot IDs fail closed). Wrong behaviour caught: an edit
/// with `--instance-id 1` that wrote over the protocol's first instance, and an upsert with such an
/// ID that replaced the first instance or added one (until checklist G533's review).
#[test]
fn an_instance_id_that_is_not_protocol_and_index_is_refused_and_nothing_is_written() {
    let root = project("malformed-instance-id");
    let stored = concat!(
        "[[io.drivers]]\n",
        "name = \"modbus-tcp\"\n",
        "params = { address = \"127.0.0.1:1502\", unit_id = 2 }\n",
    );
    fs::write(root.join("io.toml"), stored).expect("write io.toml");

    for (action, instance_id) in [
        ("edit", "1"),
        ("edit", "modbus_tcp"),
        ("edit", "modbus_tcp:x"),
        ("upsert", "1"),
        ("upsert", ""),
    ] {
        let refused = apply_request_with_project_root(
            Some(root.as_path()),
            request(json!({
                "protocol": "modbus_tcp",
                "action": action,
                "instance_id": instance_id,
                "params": modbus_params("127.0.0.1:1509", 9),
            })),
        );
        assert!(!refused.applied, "{action} {instance_id:?}: {refused:?}");
        assert_eq!(
            refused
                .field_errors
                .iter()
                .map(|error| (error.field.as_str(), error.message.as_str()))
                .collect::<Vec<_>>(),
            vec![("instance_id", "Choose the configured instance to update.")],
            "{action} {instance_id:?}"
        );
        assert_eq!(
            fs::read_to_string(root.join("io.toml")).expect("read io.toml"),
            stored,
            "{action} {instance_id:?} wrote io.toml"
        );
    }
    fs::remove_dir_all(&root).ok();
}

/// A form's empty client ID keeps the `client_id = ""` of the instance that the apply replaces,
/// which asks the broker for an identifier, and gives no `client_id` where that instance holds none
/// (specification 32 §3; specification 11, communication apply mutation). An edit replaces the
/// instance that it selects, an upsert that selects none the first MQTT instance, and an add none.
/// Wrong behaviour caught: every empty `client_id` left out, which turned the broker's identifier
/// into the runtime's own (until checklist G533); a form paired with the first instance of the
/// driver in place of the selected one; and an add that takes a stored instance's empty
/// `client_id`.
#[test]
fn a_forms_empty_client_id_keeps_the_replaced_instances_empty_client_id() {
    let root = project("client-id-pairs");
    fs::write(
        root.join("io.toml"),
        concat!(
            "[[io.drivers]]\n",
            "name = \"mqtt\"\n",
            "params = { broker = \"127.0.0.1:1883\", client_id = \"\" }\n",
            "\n",
            "[[io.drivers]]\n",
            "name = \"mqtt\"\n",
            "params = { broker = \"127.0.0.1:1884\" }\n",
        ),
    )
    .expect("write io.toml");
    let apply = |action: &str, instance: Option<&str>, broker: &str| {
        let response = apply_request_with_project_root(
            Some(root.as_path()),
            request(json!({
                "protocol": "mqtt",
                "action": action,
                "instance_id": instance,
                "params": { "broker": broker, "client_id": "" },
            })),
        );
        assert!(response.applied, "the {action} is written: {response:?}");
    };
    let client_ids = || {
        stored_instances(&root)
            .iter()
            .map(|driver| {
                let client_id = driver.params.get("client_id").and_then(toml::Value::as_str);
                client_id.map(str::to_owned)
            })
            .collect::<Vec<_>>()
    };

    apply("edit", Some("mqtt:1"), "127.0.0.1:1884");
    apply("edit", Some("mqtt:0"), "127.0.0.1:1883");
    assert_eq!(client_ids(), [Some(String::new()), None]);

    apply("upsert", None, "127.0.0.1:1885");
    apply("add", None, "127.0.0.1:1886");
    assert_eq!(client_ids(), [Some(String::new()), None, None]);
    fs::remove_dir_all(&root).ok();
}

/// A refusal by the gpio or the ethercat driver's validator is marked on the parameter that it
/// names first below `io.params` (specification 11 §6.5): an entry's unknown key on its list, and
/// an unknown key of the root on itself, with the driver's words. Catches a refusal marked on a
/// field that it only lists as taken, such as `address` for a gpio input's `debounce` or
/// `timeout_ms` for the ethercat driver's `timeout`, which marks a correct setting as wrong.
#[test]
fn a_drivers_refusal_is_marked_on_the_parameter_that_it_names() {
    let root = project("refusal-field");
    for (protocol, params, field, refusal) in [
        (
            "gpio",
            json!({ "inputs": [{ "address": "%IX0.0", "line": 17, "debounce": 5 }] }),
            "inputs",
            "io.params.inputs[0].debounce: unknown key; a gpio input takes address, debounce_ms, \
             invert, line and pin",
        ),
        (
            "gpio",
            json!({ "chips": "/dev/gpiochip1" }),
            "chips",
            "io.params.chips: unknown key; the gpio driver takes backend, chip, inputs, outputs \
             and sysfs_base",
        ),
        (
            "ethercat",
            json!({ "adapter": "mock", "timeout": 100 }),
            "timeout",
            "io.params.timeout: unknown key; the ethercat driver takes adapter, cycle_warn_ms, \
             mock_fail_read, mock_fail_write, mock_inputs, mock_latency_ms, modules, on_error, \
             selected_channels and timeout_ms",
        ),
        (
            "ethercat",
            json!({
                "adapter": "mock",
                "modules": [{ "model": "EK1100" }, { "model": "EL1008", "channel": 8 }],
            }),
            "modules",
            "io.params.modules[1].channel: unknown key; an ethercat module takes channels, model \
             and slot",
        ),
    ] {
        let refused = apply_request_with_project_root(
            Some(root.as_path()),
            request(json!({ "protocol": protocol, "action": "validate", "params": params })),
        );
        assert!(!refused.applied, "{protocol}: {refused:?}");
        let message = format!("invalid config '{refusal}'");
        assert_eq!(
            refusals(&refused),
            [(field, message.as_str())],
            "{protocol}"
        );
    }
    fs::remove_dir_all(&root).ok();
}

/// The field errors of `response`, as `(field, message)`.
fn refusals(response: &CommApplyResponse) -> Vec<(&str, &str)> {
    response
        .field_errors
        .iter()
        .map(|error| (error.field.as_str(), error.message.as_str()))
        .collect()
}

/// The refusal of a request about a connection that changed since its form showed it.
const CHANGED: [(&str, &str); 1] = [(
    "instance_id",
    "This connection changed since it was shown; open it again.",
)];

/// A form shows connection 0, the coupler at 127.0.0.1:1502, and removes it; the same form's
/// second Remove, Disable, Save (an edit) and Enable (an upsert) still name
/// `modbus_tcp:0` with the parameters that the form showed, which the next coupler now at that
/// place does not have, so each is refused and writes nothing; a form that shows that coupler acts
/// on it, and the answer names the coupler as it is now stored, which a remove leaves none of
/// (specification 11, communication apply mutation, `expected_params`). Wrong behaviour caught: a
/// request from a stale form that acts on the connection that took the removed one's place, as the
/// second Remove removed the next coupler (until checklist G549), and an answer that leaves a form
/// that stays open to name what it showed before its own write.
#[test]
fn a_request_from_a_form_that_showed_another_connection_at_its_place_is_refused() {
    let root = project("stale-form");
    fs::write(
        root.join("io.toml"),
        concat!(
            "# Line A couplers\n",
            "[[io.drivers]]\n",
            "name = \"modbus-tcp\"\n",
            "params = { address = \"127.0.0.1:1502\", unit_id = 2 }\n",
            "\n",
            "[[io.drivers]]\n",
            "name = \"modbus-tcp\"\n",
            "params = { address = \"127.0.0.1:1503\", unit_id = 3 }\n",
        ),
    )
    .expect("write io.toml");
    let first = json!({ "address": "127.0.0.1:1502", "unit_id": 2 });
    let next = json!({ "address": "127.0.0.1:1503", "unit_id": 3 });
    let send = |action: &str, shown: &serde_json::Value| {
        apply_request_with_project_root(
            Some(root.as_path()),
            request(json!({
                "protocol": "modbus_tcp",
                "action": action,
                "instance_id": "modbus_tcp:0",
                "expected_params": shown,
                "params": modbus_params("127.0.0.1:1509", 9),
            })),
        )
    };
    let addresses = || {
        stored_instances(&root)
            .iter()
            .map(|driver| {
                driver.params["address"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned()
            })
            .collect::<Vec<_>>()
    };

    let removed = send("remove", &first);
    assert!(removed.applied, "{removed:?}");
    assert_eq!(
        removed.params, None,
        "a removed connection has no parameters to name"
    );
    assert_eq!(addresses(), ["127.0.0.1:1503"]);
    let stored = fs::read_to_string(root.join("io.toml")).expect("read io.toml");

    for action in ["remove", "disable", "edit", "upsert"] {
        let refused = send(action, &first);
        assert!(!refused.applied, "{action}: {refused:?}");
        assert_eq!(refusals(&refused), CHANGED, "{action}");
        assert_eq!(
            fs::read_to_string(root.join("io.toml")).expect("read io.toml"),
            stored,
            "the stale {action} wrote io.toml"
        );
    }

    let edited = send("edit", &next);
    assert!(
        edited.applied,
        "a form that shows the coupler edits it: {edited:?}"
    );
    assert_eq!(addresses(), ["127.0.0.1:1509"]);
    assert_eq!(edited.params, Some(modbus_params("127.0.0.1:1509", 9)));
    fs::remove_dir_all(&root).ok();
}

/// A form shows a disabled MQTT connection whose password the fleet topology gives as
/// `<redacted>`. Another window changes only that password; the form's Enable (an upsert) and then
/// its Disable still act on the connection, since a secret's value and `enabled` do not make it
/// another connection, while parameters that show the password itself are not what the form was
/// shown and are refused (specification 11, communication apply mutation; fleet endpoint
/// parameters). Each answer names the connection with its password as `<redacted>`, as the form
/// shows it next. Wrong behaviour caught: a comparison with the stored parameters themselves, which
/// refuses every connection that holds a secret, one that counts a changed password or a changed
/// enabled state as another connection, and an answer that names the password that it stored.
#[test]
fn a_secrets_value_and_the_enabled_state_do_not_make_it_another_connection() {
    let root = project("shown-secret");
    let io_toml = |password: &str| {
        format!(
            "[[io.drivers]]\nname = \"mqtt\"\nenabled = false\n\
             params = {{ broker = \"127.0.0.1:1883\", username = \"line-a\", password = \"{password}\" }}\n"
        )
    };
    fs::write(root.join("io.toml"), io_toml("s3cret")).expect("write io.toml");
    let shown =
        json!({ "broker": "127.0.0.1:1883", "username": "line-a", "password": "<redacted>" });
    fs::write(root.join("io.toml"), io_toml("n3w-s3cret")).expect("another window's password");
    let send = |action: &str, shown: &serde_json::Value| {
        apply_request_with_project_root(
            Some(root.as_path()),
            request(json!({
                "protocol": "mqtt",
                "action": action,
                "instance_id": "mqtt:0",
                "expected_params": shown,
                "params": { "broker": "127.0.0.1:1883", "username": "line-a", "password": "f0rm" },
                "credential_channel": "trusted_same_host",
            })),
        )
    };

    let revealed =
        json!({ "broker": "127.0.0.1:1883", "username": "line-a", "password": "n3w-s3cret" });
    let refused = send("upsert", &revealed);
    assert_eq!(refusals(&refused), CHANGED);

    let enabled = send("upsert", &shown);
    assert!(enabled.applied, "{enabled:?}");
    assert!(stored_instances(&root)[0].enabled);
    assert_eq!(enabled.params.as_ref(), Some(&shown));
    let disabled = send("disable", &shown);
    assert!(disabled.applied, "{disabled:?}");
    assert!(!stored_instances(&root)[0].enabled);
    assert_eq!(disabled.params.as_ref(), Some(&shown));
    fs::remove_dir_all(&root).ok();
}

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
