//! Static-fixture tests of the OIP Live Link client (specification 25 §6.11). No test contacts a
//! simulator, and no fixture holds a token.

use std::io::Cursor;

use serde_json::{json, Value};

use super::*;

const SOURCE: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
const OTHER: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

fn identity() -> ProgramIdentity {
    ProgramIdentity {
        id: String::from("plant"),
        kind: ProgramKind::Module,
        source: Some(SOURCE.to_owned()),
    }
}

fn hello_json(id: &str, source: &str, control: bool, load: bool) -> Value {
    json!({
        "oip": 1,
        "app": "Open Industry Project",
        "version": "0.1.2",
        "allowed": { "write": false, "force": false, "load": load, "control": control },
        "program": { "id": id, "kind": "module", "source": source, "variables": 3 },
        "state": { "running": true, "paused": false, "speed": 1, "time": 2.5, "fault": null },
        "forced": []
    })
}

fn hello_line(id: &str, source: &str) -> String {
    format!(
        "event: hello\ndata: {}\n\n",
        hello_json(id, source, true, true)
    )
}

fn values_line() -> String {
    format!(
        "event: values\ndata: {}\n\n",
        json!({ "time": 1.5, "scan": 7, "values": { "level": 42.5 } })
    )
}

#[test]
fn malformed_hello_and_version_fail() {
    assert!(
        Hello::from_json(&hello_json("plant", SOURCE, true, true)).is_ok(),
        "the fixture is a valid Live Link v1 hello"
    );
    let mut other_version = hello_json("plant", SOURCE, true, true);
    other_version["oip"] = json!(2);
    assert!(
        matches!(
            Hello::from_json(&other_version),
            Err(LiveLinkError::Protocol(_))
        ),
        "a version 2 hello must not be read as version 1"
    );
    let mut no_permissions = hello_json("plant", SOURCE, true, true);
    no_permissions
        .as_object_mut()
        .expect("a hello is an object")
        .remove("allowed");
    assert!(
        Hello::from_json(&no_permissions).is_err(),
        "a hello without its permissions must fail closed"
    );
    let mut bad_source = hello_json("plant", SOURCE, true, true);
    bad_source["program"]["source"] = json!("not-a-sha256");
    assert!(
        Hello::from_json(&bad_source).is_err(),
        "a module whose source is no SHA-256 must fail closed"
    );
}

#[test]
fn pairing_names_only_requested_permissions() {
    let body = pair_body(&[Permission::Write, Permission::Load]);
    assert_eq!(body["name"], json!("truST"));
    assert_eq!(
        body["wants"],
        json!(["load", "write"]),
        "pairing must name exactly the requested permissions, in a fixed order"
    );
    let body = pair_body(&[Permission::Force]);
    assert_eq!(
        body["wants"],
        json!(["force"]),
        "pairing must not add permissions that the engineer did not request"
    );
}

#[test]
fn large_string_snapshot_survives_fragmented_reads() {
    // OIP sends every initial value in one event, even when the JSON alone exceeds 1 MiB.
    let mut hello = hello_json("plant", SOURCE, true, true);
    hello["program"]["variables"] = json!(1100);
    let text = "a".repeat(1024);
    let values: std::collections::BTreeMap<_, _> = (0..1100)
        .map(|n| (format!("Line.S{n}"), text.as_str()))
        .collect();
    let snapshot = json!({"time": 0.01, "scan": 1, "values": values});
    let fixture = format!("event: hello\ndata: {hello}\n\nevent: values\ndata: {snapshot}\n\n");
    let input = std::io::BufReader::with_capacity(257, Cursor::new(fixture));
    let mut reader = StreamReader::new(input, identity());
    assert!(matches!(
        reader.next_event(),
        Ok(Some(StreamEvent::Hello(_)))
    ));
    let Some(StreamEvent::Values { values, scan, .. }) =
        reader.next_event().expect("full first snapshot")
    else {
        panic!("no snapshot");
    };
    assert_eq!(scan, 1);
    assert_eq!(values.len(), 1100);
    assert_eq!(values["Line.S0"], text);
    assert_eq!(reader.observations().values["Line.S1099"], text);
    assert_eq!(reader.next_event(), Ok(None));
    assert!(reader.observations().values.is_empty());
}

#[test]
fn oversized_data_clears_observations() {
    // Test the exact boundary without allocating a maximum-size production snapshot.
    let update = values_line();
    let bytes = update
        .lines()
        .nth(1)
        .unwrap()
        .strip_prefix("data:")
        .unwrap()
        .len();
    let fixture = hello_line("plant", SOURCE) + &update + &update;
    let mut reader = StreamReader::new(Cursor::new(fixture), identity());
    reader.next_event().unwrap();
    reader.next_event_bounded(bytes).expect("exact limit");
    assert_eq!(reader.observations().values["level"], 42.5);
    assert!(matches!(
        reader.next_event_bounded(bytes - 1),
        Err(LiveLinkError::Protocol(_))
    ));
    assert_eq!(reader.observations(), &Observations::default());
}

#[test]
fn malformed_or_truncated_event_clears_the_previous_scan() {
    let update = values_line();
    for ending in [
        update.trim_end(),
        update.strip_suffix('\n').unwrap(),
        "event: values\ndata: {\n\n",
        "event: values\ndata: {} {}\n\n",
        "event: values\ndata: {}\ndata: {}\n\n",
    ] {
        let fixture = hello_line("plant", SOURCE) + &update + ending;
        let input = std::io::BufReader::with_capacity(1, Cursor::new(fixture));
        let mut reader = StreamReader::new(input, identity());
        reader.next_event().unwrap();
        reader.next_event().unwrap();
        assert_eq!(reader.observations().values["level"], 42.5);
        assert!(matches!(
            reader.next_event(),
            Err(LiveLinkError::Protocol(_))
        ));
        assert_eq!(reader.observations(), &Observations::default());
    }
}

#[test]
fn crlf_snapshot() {
    let events = hello_line("plant", SOURCE) + &values_line();
    let mut reader = StreamReader::new(Cursor::new(events.replace('\n', "\r\n")), identity());
    assert!(matches!(
        reader.next_event(),
        Ok(Some(StreamEvent::Hello(_)))
    ));
    assert!(matches!(
        reader.next_event(),
        Ok(Some(StreamEvent::Values { scan: 7, .. }))
    ));
    assert_eq!(reader.observations().values["level"], 42.5);
}

#[test]
fn new_hello_discards_old_values() {
    let fixture = format!(
        "{}{}{}",
        hello_line("plant", SOURCE),
        values_line(),
        hello_line("plant", SOURCE)
    );
    let mut reader = StreamReader::new(Cursor::new(fixture.into_bytes()), identity());
    assert!(matches!(
        reader.next_event(),
        Ok(Some(StreamEvent::Hello(_)))
    ));
    assert!(matches!(
        reader.next_event(),
        Ok(Some(StreamEvent::Values { .. }))
    ));
    assert_eq!(
        reader.observations().values.get("level"),
        Some(&json!(42.5))
    );
    assert_eq!(reader.observations().scan, Some(7));
    assert!(matches!(
        reader.next_event(),
        Ok(Some(StreamEvent::Hello(_)))
    ));
    assert!(
        reader.observations().values.is_empty(),
        "a new hello must discard the old values"
    );
    assert_eq!(reader.observations().scan, None);
    assert_eq!(reader.observations().time, None);
}

#[test]
fn mismatched_source_never_displays_values() {
    let fixture = format!("{}{}", hello_line("plant", OTHER), values_line());
    let mut reader = StreamReader::new(Cursor::new(fixture.into_bytes()), identity());
    assert!(
        matches!(reader.next_event(), Err(LiveLinkError::Program)),
        "a hello for another source must fail closed before any value"
    );
    assert!(reader.observations().values.is_empty());
    assert!(reader.observations().hello.is_none());
}

#[test]
fn disconnect_clears_observations() {
    let fixture = format!("{}{}", hello_line("plant", SOURCE), values_line());
    let mut reader = StreamReader::new(Cursor::new(fixture.into_bytes()), identity());
    assert!(reader.next_event().is_ok());
    assert!(reader.next_event().is_ok());
    assert_eq!(
        reader.observations().values.get("level"),
        Some(&json!(42.5))
    );
    assert_eq!(reader.next_event(), Ok(None));
    assert!(
        reader.observations().values.is_empty(),
        "a disconnect must not leave the last value on display"
    );
    assert!(reader.observations().hello.is_none());
    assert_eq!(reader.observations().state, None);
}

#[test]
fn wrong_digest_prevents_upload() {
    let good = ProgramUpload::new(
        "plant",
        b"abc".to_vec(),
        json!({ "oip": 1, "module": SOURCE }),
        SOURCE,
    );
    assert!(good.validate().is_ok());

    let wrong = ProgramUpload::new(
        "plant",
        b"abc".to_vec(),
        json!({ "oip": 1, "module": SOURCE }),
        OTHER,
    );
    let client = Client::new("fixture-token").expect("a non-empty token");
    assert!(
        matches!(
            client.upload(&wrong, Some(&identity()), true),
            Err(LiveLinkError::Digest { .. })
        ),
        "a module whose SHA-256 differs from the project must never be uploaded"
    );

    let huge = ProgramUpload::new(
        "plant",
        vec![0; MAX_PROGRAM_BYTES + 1],
        json!({ "oip": 1, "module": SOURCE }),
        SOURCE,
    );
    assert!(
        matches!(huge.validate(), Err(LiveLinkError::TooLarge { .. })),
        "a module larger than 16 MiB must never be uploaded"
    );
}

#[test]
fn mutation_requires_permission_and_identity() {
    let no_control = Hello::from_json(&hello_json("plant", SOURCE, false, true))
        .expect("a hello without control is valid");
    assert!(
        matches!(
            no_control.authorize(Permission::Control, Some(&identity())),
            Err(LiveLinkError::Permission("control"))
        ),
        "a mutation must be refused without its permission"
    );

    let other_program = Hello::from_json(&hello_json("other", SOURCE, true, true))
        .expect("a hello for another program is valid");
    assert!(
        matches!(
            other_program.authorize(Permission::Control, Some(&identity())),
            Err(LiveLinkError::Program)
        ),
        "a mutation must be refused for another program id"
    );

    let other_source = Hello::from_json(&hello_json("plant", OTHER, true, true))
        .expect("a hello for another source is valid");
    assert!(
        matches!(
            other_source.authorize(Permission::Control, Some(&identity())),
            Err(LiveLinkError::Program)
        ),
        "a mutation must be refused for another source digest"
    );

    let allowed = Hello::from_json(&hello_json("plant", SOURCE, true, true))
        .expect("the expected program with control is valid");
    assert!(allowed
        .authorize(Permission::Control, Some(&identity()))
        .is_ok());
}

#[test]
fn stopped_destination_is_not_a_wildcard() {
    let mut raw = hello_json("plant", SOURCE, true, true);
    let running = Hello::from_json(&raw).unwrap();
    assert!(running.authorize(Permission::Load, None).is_err());
    raw["program"] = Value::Null;
    let pending = Hello::from_json(&raw).unwrap();
    assert!(pending.authorize(Permission::Load, None).is_err());
    raw["state"]["running"] = json!(false);
    let stopped = Hello::from_json(&raw).unwrap();
    assert!(stopped.authorize(Permission::Load, None).is_ok());
    assert!(stopped.authorize(Permission::Control, None).is_ok());
    assert!(stopped
        .authorize(Permission::Load, Some(&identity()))
        .is_err());
    raw.as_object_mut().unwrap().remove("program");
    assert!(Hello::from_json(&raw).is_err());
}

#[test]
fn interrupted_or_missing_step_acknowledgement_is_not_success() {
    let reply = |body| Reply { status: 200, body };
    let done = reply(json!({"done": true, "time": 0.4, "steps": 1}));
    assert_eq!(done.step_result(), Some((0.4, 1)));
    let partial = reply(json!({"done":true, "time": 0.4, "steps":1, "interrupted":true}));
    assert_eq!(partial.step_result(), None);
    assert!(matches!(
        partial.acknowledged(),
        Err(LiveLinkError::Incomplete)
    ));
    assert!(reply(json!({})).acknowledged().is_err());
}

#[test]
fn manifest_digest_and_version_are_independent_of_the_build_digest() {
    for bad in [
        json!({"oip": 2, "module": SOURCE}),
        json!({"oip": 1, "module": OTHER}),
        json!({"oip": 1}),
    ] {
        let pair = ProgramUpload::new("plant", b"abc".to_vec(), bad, SOURCE);
        assert!(pair.validate().is_err());
    }
}

#[test]
fn inventory_is_scoped_to_the_program() {
    let row = json!({"name":"Line.Eye", "type":"BOOL"});
    let inventory = Inventory::parse(&json!({"program":"line", "variables":[row]})).unwrap();
    assert_eq!(inventory.program.as_deref(), Some("line"));
    assert_eq!(inventory.variables["Line.Eye"], "BOOL");
    assert!(Inventory::parse(&json!({"program":"line", "variables":[row, row]})).is_err());
    assert!(Inventory::parse(&json!({"program":null, "variables":[]})).is_ok());
    assert!(Inventory::parse(&json!({"program":null, "variables":[row]})).is_err());
}

/// Using the file digest as the Live Link id would reject every genuine desktop hello.
#[test]
fn module_identity_includes_the_sent_manifest() {
    let doc = json!({"module": SOURCE, "oip":1, "source":{"sha256":OTHER}});
    let pair = ProgramUpload::new("plant", b"abc".to_vec(), doc, SOURCE);
    let identity = pair.identity().unwrap();
    assert_eq!(
        identity.id,
        "d9c038f12fcf9c7c562bde33da6805f1c364b2ef7e7e3017fc12e5e9d9c55526"
    );
    assert_eq!(identity.source.as_deref(), Some(OTHER));
}

#[test]
fn stream_merges_deltas_and_removes_missing() {
    let mut raw = hello_json("plant", SOURCE, true, true);
    raw["forced"] = json!(["start"]);
    let fixture = format!(
        "event: hello\ndata: {raw}\n\n{}event: values\ndata: {}\n\nevent: missing\ndata: {}\n\n",
        values_line(),
        json!({"time":1.6,"scan":8,"values":{"run":true}}),
        json!({"names":["level"]})
    );
    let mut reader = StreamReader::new(Cursor::new(fixture), identity());
    reader.next_event().unwrap();
    assert_eq!(reader.observations().forced, ["start"]);
    assert!(reader.observations().state.as_ref().unwrap().running);
    reader.next_event().unwrap();
    reader.next_event().unwrap();
    assert_eq!(reader.observations().values["level"], json!(42.5));
    assert_eq!(reader.observations().values["run"], json!(true));
    reader.next_event().unwrap();
    assert!(!reader.observations().values.contains_key("level"));
    assert_eq!(reader.observations().values["run"], json!(true));
}

#[test]
fn invalid_hello_never_echoes_a_reply_body() {
    let mut raw = hello_json("plant", SOURCE, true, true);
    raw["app"] = json!("unknown");
    raw["extra"] = json!("private fixture");
    assert!(!Hello::from_json(&raw)
        .unwrap_err()
        .to_string()
        .contains("private fixture"));
    raw["oip"] = json!(3);
    assert!(!Hello::from_json(&raw)
        .unwrap_err()
        .to_string()
        .contains("private fixture"));
}
