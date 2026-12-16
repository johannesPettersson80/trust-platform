//! Specification 11, I/O configuration routes: `POST /api/ide/io/edit` changes parameters of one
//! driver of `io.toml` in place, at the revision that its caller read, as Hardware's canvas saves a
//! module's field. Until checklist G524 (9 December 2026) the canvas saved the whole configuration
//! rebuilt from its modules, which kept one driver of each name and dropped the comments.

use super::io_config_saves_name_the_revision::{editor, read_io_config};
use super::*;

/// Two Modbus/TCP couplers of one name, the second out of service, with comments.
const TWO_COUPLERS: &str = r#"# Line A field devices

# The filling station's coupler
[[io.drivers]]
name = "modbus-tcp"
[io.drivers.params]
address = "10.0.0.2:502" # filling
unit_id = 1

# The capping station's coupler, out of service
[[io.drivers]]
name = "modbus-tcp"
enabled = false
[io.drivers.params]
address = "10.0.0.3:502" # capping
unit_id = 2

[[io.safe_state]]
address = "%QX0.0"
value = "FALSE"
"#;

/// A revision that no text of a test has: a client's revision of a text that is no longer stored.
const STALE_REVISION: &str = "0000000000000000000000000000000000000000000000000000000000000000";

fn edit(base: &str, session: &str, body: Value) -> (u16, Value) {
    request_json(
        "POST",
        &format!("{base}/api/ide/io/edit"),
        Some(body),
        &[("X-Trust-Ide-Session", session)],
    )
}

/// An edit of the second coupler's unit at the revision that a read gave changes that one value
/// and gives the revision of the text that it wrote. Wrong behaviour caught: the route missing, an
/// edit of the first driver of the name, and a write that rebuilds the file, which drops the
/// comments, the second coupler or its `enabled = false`.
#[test]
fn an_edit_through_the_ides_route_changes_one_parameter_in_place() {
    let project = make_project("io-edit-in-place");
    std::fs::write(project.join("io.toml"), TWO_COUPLERS).expect("io.toml");
    let (base, session) = editor(&project);
    let (status, read) = read_io_config(&base, &session);
    assert_eq!(status, 200, "{read}");

    let (status, answer) = edit(
        &base,
        &session,
        json!({
            "expected_revision": read["result"]["revision"],
            "edit": { "set": { "driver": 1, "name": "modbus-tcp", "params": { "unit_id": 5 } } },
        }),
    );
    assert_eq!(status, 200, "{answer}");
    let written = std::fs::read_to_string(project.join("io.toml")).expect("io.toml");
    assert_eq!(written, TWO_COUPLERS.replace("unit_id = 2", "unit_id = 5"));
    assert_ne!(answer["result"]["revision"], read["result"]["revision"]);
    // The configuration that a read now gives, which the canvas holds in place of what it read,
    // with the revision of the text that the edit wrote.
    let (_, read) = read_io_config(&base, &session);
    assert_eq!(answer["result"]["revision"], read["result"]["revision"]);
    let mut config = read["result"].clone();
    config
        .as_object_mut()
        .expect("a configuration")
        .remove("revision");
    assert_eq!(answer["result"]["config"], config);
    assert_eq!(
        answer["result"]["config"]["drivers"][1]["params"]["unit_id"],
        json!(5)
    );
}

/// The token of a new Web IDE session of `role`.
fn session(base: &str, role: &str) -> String {
    let (status, session) = request_json(
        "POST",
        &format!("{base}/api/ide/session"),
        Some(json!({ "role": role })),
        &[],
    );
    assert_eq!(status, 200, "{session}");
    session["result"]["token"]
        .as_str()
        .expect("session token")
        .to_string()
}

/// An edit is admitted as the Web IDE's other writes are. Wrong behaviour caught: an edit taken
/// without a session, or from a viewer's session.
#[test]
fn an_edit_through_the_ides_route_is_admitted_as_its_other_writes_are() {
    let project = make_project("io-edit-admission");
    std::fs::write(project.join("io.toml"), TWO_COUPLERS).expect("io.toml");
    let (base, editor_session) = editor(&project);
    let (_, read) = read_io_config(&base, &editor_session);
    let body = json!({
        "expected_revision": read["result"]["revision"],
        "edit": { "set": { "driver": 0, "name": "modbus-tcp", "params": { "unit_id": 9 } } },
    });
    let (status, answer) = request_json(
        "POST",
        &format!("{base}/api/ide/io/edit"),
        Some(body.clone()),
        &[],
    );
    assert_eq!(status, 401, "{answer}");
    assert_eq!(answer["error"], json!("missing X-Trust-Ide-Session"));
    let (status, answer) = edit(&base, &session(&base, "viewer"), body);
    assert_eq!(status, 403, "{answer}");
    assert!(
        answer["error"]
            .as_str()
            .is_some_and(|message| message.contains("session role does not allow edits")),
        "{answer}"
    );
    assert_eq!(
        std::fs::read_to_string(project.join("io.toml")).expect("io.toml"),
        TWO_COUPLERS
    );
}

/// An edit that names no revision, a stale one, or a field that the route does not take writes
/// nothing. Wrong behaviour caught: an edit made over a change that its caller never read, and a
/// request whose misspelt member is ignored.
#[test]
fn an_edit_through_the_ides_route_needs_the_revision_it_read() {
    let project = make_project("io-edit-revision");
    std::fs::write(project.join("io.toml"), TWO_COUPLERS).expect("io.toml");
    let (base, session) = editor(&project);
    let set = json!({ "set": { "driver": 0, "name": "modbus-tcp", "params": { "unit_id": 9 } } });
    let (_, read) = read_io_config(&base, &session);
    let current = read["result"]["revision"].clone();

    let (status, answer) = edit(&base, &session, json!({ "edit": set }));
    assert_eq!(status, 400, "{answer}");
    assert_eq!(
        answer["error"],
        json!("expected_revision is required: read the I/O configuration before saving it")
    );

    let (status, answer) = edit(
        &base,
        &session,
        json!({ "expected_revision": STALE_REVISION, "edit": set }),
    );
    assert_eq!(status, 409, "{answer}");
    assert_eq!(answer["current_revision"], current);

    let (status, answer) = edit(
        &base,
        &session,
        json!({ "expected_revision": current, "runtime_id": "runtime-a", "edit": set }),
    );
    assert_eq!(status, 400, "{answer}");

    assert_eq!(
        std::fs::read_to_string(project.join("io.toml")).expect("io.toml"),
        TWO_COUPLERS
    );
}

/// Specification 11, I/O configuration routes (checklist G524b): Hardware's canvas adds a module,
/// removes one and applies a preset as edits through the same route, each at the revision that the
/// one before gave. An add writes a second coupler of the name after the last driver and names its
/// place, 2; a remove of the first coupler keeps the second as written and the file's heading; a
/// preset replaces both with one simulated driver and keeps the safe state. Wrong behaviour caught:
/// the canvas's former whole save, which merged couplers of one name and dropped the comments, an
/// add or remove of another driver than the one named, and an edit kind the route refuses.
#[test]
fn an_add_a_remove_and_a_preset_through_the_ides_route_change_the_drivers_in_place() {
    let project = make_project("io-edit-add-remove");
    std::fs::write(project.join("io.toml"), TWO_COUPLERS).expect("io.toml");
    let (base, session) = editor(&project);
    let (status, read) = read_io_config(&base, &session);
    assert_eq!(status, 200, "{read}");
    let io_toml = || std::fs::read_to_string(project.join("io.toml")).expect("io.toml");

    let (status, added) = edit(
        &base,
        &session,
        json!({
            "expected_revision": read["result"]["revision"],
            "edit": { "add": { "name": "modbus-tcp" } },
        }),
    );
    assert_eq!(status, 200, "{added}");
    assert_eq!(added["result"]["driver"], json!(2));
    let written = io_toml();
    let safe_state = TWO_COUPLERS
        .find("\n[[io.safe_state]]")
        .expect("the safe state");
    assert!(
        written.starts_with(&TWO_COUPLERS[..safe_state]),
        "{written}"
    );
    assert_eq!(
        added["result"]["config"]["drivers"][2]["name"],
        json!("modbus-tcp")
    );
    assert_eq!(
        added["result"]["config"]["drivers"][2]["params"]["address"],
        json!("127.0.0.1:502")
    );

    let (status, removed) = edit(
        &base,
        &session,
        json!({
            "expected_revision": added["result"]["revision"],
            "edit": { "remove": { "driver": 0, "name": "modbus-tcp" } },
        }),
    );
    assert_eq!(status, 200, "{removed}");
    let written = io_toml();
    assert!(
        written.starts_with(
            "# Line A field devices\n\n# The capping station's coupler, out of service\n\
             [[io.drivers]]\nname = \"modbus-tcp\"\nenabled = false\n"
        ),
        "{written}"
    );
    assert!(!written.contains("filling"), "{written}");

    let (status, preset) = edit(
        &base,
        &session,
        json!({
            "expected_revision": removed["result"]["revision"],
            "edit": { "replace": { "name": "simulated" } },
        }),
    );
    assert_eq!(status, 200, "{preset}");
    assert_eq!(preset["result"]["driver"], json!(0));
    let drivers = preset["result"]["config"]["drivers"]
        .as_array()
        .expect("drivers");
    assert_eq!(drivers.len(), 1, "{preset}");
    assert_eq!(drivers[0]["name"], json!("simulated"));
    assert!(
        io_toml().ends_with("[[io.safe_state]]\naddress = \"%QX0.0\"\nvalue = \"FALSE\"\n"),
        "{}",
        io_toml()
    );
}
