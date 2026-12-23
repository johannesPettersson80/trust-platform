//! Specification 25 §5.9: unsaved changes reach what they were made for, or nothing.

use std::collections::BTreeMap;

use serde_json::{json, Value};

use super::{Change, Moved, Revision};

fn seen(of: &str, values: &Value) -> Revision {
    let mut revision = Revision::default();
    revision.add(
        "s7.toml",
        of.as_bytes(),
        values.to_string().as_bytes(),
        values,
    );
    revision
}

fn change(op: &str, path: &[&str]) -> Change {
    Change {
        document: "s7.toml".to_owned(),
        id: json!(path).to_string(),
        op: op.to_owned(),
        value: None,
        secret: None,
    }
}

fn plcs(names: &[&str]) -> Value {
    let entry =
        |name: &&str| json!({"name": name, "host": "192.0.2.7", "points": [{"var": "Level"}]});
    json!({"timeout_ms": 500, "connections": names.iter().map(entry).collect::<Vec<_>>()})
}

/// Catches an address that was typed for one PLC and is saved for the one that has its place now, a draft
/// that goes although nothing of it moved, and a removal that takes another connection.
#[test]
fn a_change_follows_nothing_that_moved() {
    let before = plcs(&["press", "oven"]);
    let host = || change("set", &["connections", "1", "host"]);
    let point = || change("add", &["connections", "1", "points"]);
    let remove = || change("remove", &["connections", "1"]);
    let add = || change("add", &["connections"]);
    let timeout = || change("set", &["timeout_ms"]);
    for (now, own, moves) in [
        // Another PLC has the place of the edited one.
        (plcs(&["oven", "press"]), vec![host()], true),
        (plcs(&["kiln", "press", "oven"]), vec![host()], true),
        (plcs(&["kiln", "press", "oven"]), vec![point()], true),
        (plcs(&["press"]), vec![host()], true),
        // The edited one is where it was.
        (plcs(&["kiln", "oven"]), vec![host()], false),
        (
            plcs(&["press", "oven", "kiln"]),
            vec![host(), point()],
            false,
        ),
        (plcs(&["oven", "press"]), vec![timeout()], false),
        // Adding and removing count the entries.
        (plcs(&["press", "oven", "kiln"]), vec![remove()], true),
        (
            plcs(&["press", "oven", "kiln"]),
            vec![add(), change("set", &["connections", "2", "host"])],
            true,
        ),
        (plcs(&["kiln", "oven"]), vec![remove(), host()], true),
    ] {
        let moved = seen("a", &before).moved(&seen("a", &now), &own);
        let expected = moves.then(|| ("s7.toml".to_owned(), Moved::Entry));
        assert_eq!(moved, BTreeMap::from_iter(expected), "{now} {own:?}");
    }
}

/// Catches changes for one registry or one chip that reach another, and an answer that takes changes of an
/// unknown origin.
#[test]
fn a_change_reaches_no_other_file() {
    let values = plcs(&["press"]);
    let timeout = [change("set", &["timeout_ms"])];
    let other = BTreeMap::from([("s7.toml".to_owned(), Moved::Document)]);
    let now = seen("b", &values);
    assert_eq!(seen("a", &values).moved(&now, &timeout), other);
    assert_eq!(Revision::named(None).moved(&now, &timeout), other);
    assert_eq!(Revision::named(Some("1")).moved(&now, &timeout), other);
    let kept = Revision::named(Some(&now.text()));
    assert_eq!(kept.moved(&now, &timeout), BTreeMap::new());
    // Somebody is typing in the file, so that it cannot be read for a moment: the draft waits.
    assert_eq!(kept.moved(&Revision::default(), &timeout), BTreeMap::new());
}
