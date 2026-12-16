//! The check that keeps a form's secret from travelling over plain TCP to another computer
//! (specification 25 §5.9).

use serde_json::json;

use crate::actions::write::secret_refusal;

/// Specification 25 §5.9 and specification 11, communication apply mutation and security: over
/// plain TCP to another computer, a `comm.apply` of an `io.toml` connection whose password is the
/// marker `<redacted>` of a stored password is sent, since the runtime keeps the stored value in
/// its place; a typed secret is refused by its field, at any depth, beside a marker too; a
/// `comm.test` with the marker that names no instance is refused, as its probe reads the value it
/// is given, and so is a `comm.apply` with the marker of a protocol that `runtime.toml` configures,
/// which takes the text as it is given; to a runtime on this computer this check refuses nothing,
/// as the runtime decides. Wrong behaviour caught: the marker refused in an Apply of an `io.toml` connection
/// (until checklist G580), a typed secret sent, and the marker sent in a Test or in an Apply of
/// OPC UA's or the mesh's settings.
#[test]
fn the_marker_of_a_stored_secret_is_no_secret_in_an_apply_to_another_computer() {
    let remote = "tcp://192.0.2.10:9901";
    let mqtt = |params: serde_json::Value| json!({ "protocol": "mqtt", "params": params });
    let kept = mqtt(json!({ "broker": "10.0.0.7:1883", "password": "<redacted>" }));
    let typed = mqtt(json!({ "broker": "10.0.0.7:1883", "password": "s3cret" }));
    let beside = mqtt(json!({
        "connections": [
            { "name": "a", "password": "<redacted>" },
            { "name": "b", "token": "t0k3n" },
        ],
    }));

    assert_eq!(secret_refusal(remote, "comm.apply", &kept), None);
    assert_eq!(
        secret_refusal(remote, "comm.apply", &typed).as_deref(),
        Some("password")
    );
    assert_eq!(
        secret_refusal(remote, "comm.apply", &beside).as_deref(),
        Some("token")
    );
    assert_eq!(
        secret_refusal(remote, "comm.test", &kept).as_deref(),
        Some("password")
    );
    for (protocol, key) in [("opcua", "password"), ("mesh", "auth_token")] {
        let marked = json!({ "protocol": protocol, "params": { key: "<redacted>" } });
        assert_eq!(
            secret_refusal(remote, "comm.apply", &marked).as_deref(),
            Some(key),
            "{protocol}"
        );
    }
    for local in ["tcp://127.0.0.1:9901", "unix:///run/trust/control.sock"] {
        assert_eq!(secret_refusal(local, "comm.apply", &typed), None, "{local}");
    }
}

/// Specification 11, communication apply mutation and security, and specification 25 §5.9: over
/// plain TCP to another computer, the `comm.test` of an MQTT connection that names its `io.toml`
/// instance, `mqtt:0`, is sent with its password as the marker `<redacted>`, since the runtime
/// tests with the value stored in the marker's place; a password typed over the marker is refused,
/// and so is the marker in the test of an OPC UA client connection, whose `runtime.toml` section
/// keeps no value by the marker. Wrong behaviour caught: the test of a saved connection that keeps
/// its stored password refused at a runtime on another computer (until checklist G700), and a
/// typed secret sent.
#[test]
fn the_marker_is_no_secret_in_a_test_that_names_its_instance() {
    let remote = "tcp://192.0.2.10:9901";
    let test = |protocol: &str, password: &str| {
        json!({
            "protocol": protocol,
            "instance_id": format!("{protocol}:0"),
            "params": { "broker": "10.0.0.7:1883", "password": password },
        })
    };

    assert_eq!(
        secret_refusal(remote, "comm.test", &test("mqtt", "<redacted>")),
        None
    );
    for (protocol, password) in [("mqtt", "s3cret"), ("opcua_client", "<redacted>")] {
        assert_eq!(
            secret_refusal(remote, "comm.test", &test(protocol, password)).as_deref(),
            Some("password"),
            "{protocol} {password}"
        );
    }
}
