//! The check that keeps a form's secret from travelling over plain TCP to another computer
//! (specification 25 §5.9).

use serde_json::json;

use crate::actions::write::secret_refusal;

/// Specification 25 §5.9 and specification 11, communication apply mutation and security: over
/// plain TCP to another computer, a `comm.apply` whose password is the marker `<redacted>` of a
/// stored password is sent, since the runtime keeps the stored value in its place; a typed
/// secret is refused by its field, at any depth, beside a marker too; a `comm.test` with the
/// marker is refused, as its probe reads the value it is given; to a runtime on this computer this
/// check refuses nothing, as the runtime decides. Wrong behaviour caught: the marker refused in an
/// Apply (until checklist G580), a typed secret sent, and the marker sent in a Test.
#[test]
fn the_marker_of_a_stored_secret_is_no_secret_in_an_apply_to_another_computer() {
    let remote = "tcp://192.0.2.10:9901";
    let kept = json!({ "broker": "10.0.0.7:1883", "password": "<redacted>" });
    let typed = json!({ "broker": "10.0.0.7:1883", "password": "s3cret" });
    let beside = json!({
        "connections": [
            { "name": "a", "password": "<redacted>" },
            { "name": "b", "token": "t0k3n" },
        ],
    });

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
    for local in ["tcp://127.0.0.1:9901", "unix:///run/trust/control.sock"] {
        assert_eq!(secret_refusal(local, "comm.apply", &typed), None, "{local}");
    }
}
