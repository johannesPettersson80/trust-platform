//! What a position of a configuration document is at, for completion (specification 14
//! §6.6.12): in a heading, at a key, in a value, or elsewhere. Each text marks the position with
//! `|`, and each expected byte is counted by hand in the text without it.

use super::{place, Place};

/// What the position that `marked` marks with `|` is at.
fn at(marked: &str) -> Place {
    let offset = marked.find('|').expect("a position");
    let text = marked.replacen('|', "", 1);
    place(&text, offset).0
}

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

/// A heading is a heading from its `[` or `[[` up to its closing brackets, also while it is being
/// typed and where the document never closes it, and also below an array that the document never
/// closes, as the hover reads it. After its closing brackets, nothing is. Wrong behaviour caught:
/// a heading being typed read as a key, so that keys are offered there, or keys offered after a
/// heading on its own line.
#[test]
fn a_heading_from_its_bracket_up_to_its_closing_brackets() {
    assert_eq!(at("[|]"), Place::Heading { start: 0 });
    assert_eq!(
        at("[resource]\n[[resource.ta|]]"),
        Place::Heading { start: 11 }
    );
    assert_eq!(at("[runtime.|"), Place::Heading { start: 0 });
    assert_eq!(
        at("[runtime.mesh]\nconnect = [\"a\",\n[runtime.w|"),
        Place::Heading { start: 31 }
    );
    assert_eq!(at("[runtime.mesh]|\n"), Place::Elsewhere);
}

/// A key is where an entry's key may begin, at the start of a line, after an inline table's `{` or
/// `,`, or after a `.` of the key, and in the key's name up to its end, also on a line between
/// entries, where TOML reads a name without its `=` as an error; its table is the last
/// heading's, or the inline table's, with the key's names before the position's, also for an inline
/// table that is an element of a list, whose table is the list's. Wrong behaviour caught: the keys
/// of the wrong table, a dotted name's first part ignored, an inline table in a list read as the
/// list, or the name at the position lost, so that the item does not replace what was typed.
#[test]
fn a_key_where_an_entry_begins_or_in_its_names() {
    let mesh = names(&["runtime", "mesh"]);
    assert_eq!(
        at("[runtime.mesh]\n|"),
        Place::Key {
            table: mesh.clone(),
            name: 15..15,
            inline: None
        }
    );
    assert_eq!(
        at("[runtime.mesh]\nro|"),
        Place::Key {
            table: mesh.clone(),
            name: 15..17,
            inline: None
        }
    );
    for marked in [
        "[runtime.mesh]\n|\nenabled = true",
        "[runtime.mesh]\nro|\nenabled = true",
    ] {
        let typed = marked.find('|').expect("a position");
        assert_eq!(
            at(marked),
            Place::Key {
                table: mesh.clone(),
                name: 15..typed,
                inline: None
            },
            "{marked}"
        );
    }
    assert_eq!(
        at("[runtime.mesh]\nro| = \"peer\""),
        Place::Key {
            table: mesh.clone(),
            name: 15..17,
            inline: None
        }
    );
    assert_eq!(
        at("[runtime]\nmesh.ro|"),
        Place::Key {
            table: mesh,
            name: 15..17,
            inline: None
        }
    );
    assert_eq!(
        at("  |"),
        Place::Key {
            table: Vec::new(),
            name: 2..2,
            inline: None
        }
    );
    assert_eq!(
        at("[[io.drivers]]\nparams = { unit_id = 1, |}"),
        Place::Key {
            table: names(&["io", "drivers", "params"]),
            name: 39..39,
            inline: Some(24..40)
        }
    );
    assert_eq!(
        at("[[plants]]\nactuators = [{ kind = \"on-off\", | }]"),
        Place::Key {
            table: names(&["plants", "actuators"]),
            name: 43..43,
            inline: Some(24..45)
        }
    );
}

/// A value is after an entry's `=` up to the end of the value's first token, also in an inline
/// table and on a line between entries, where TOML reads the missing value as an error, with the
/// token at the position. Wrong behaviour caught: a value read as a key, or a
/// typed value that the item does not replace.
#[test]
fn a_value_after_the_equals_up_to_the_end_of_its_token() {
    let role = names(&["runtime", "mesh", "role"]);
    assert_eq!(
        at("[runtime.mesh]\nrole = |"),
        Place::Value {
            key: role.clone(),
            token: 22..22
        }
    );
    assert_eq!(
        at("[runtime.mesh]\nrole = |\nenabled = true"),
        Place::Value {
            key: role.clone(),
            token: 22..22
        }
    );
    assert_eq!(
        at("[runtime.mesh]\nrole =|"),
        Place::Value {
            key: role.clone(),
            token: 21..21
        }
    );
    assert_eq!(
        at("[runtime.mesh]\nrole = \"pe|\""),
        Place::Value {
            key: role.clone(),
            token: 22..26
        }
    );
    assert_eq!(
        at("[runtime.mesh]\nrole = \"peer\"|"),
        Place::Value {
            key: role,
            token: 22..28
        }
    );
    assert_eq!(
        at("params = { unit_id = |}"),
        Place::Value {
            key: names(&["params", "unit_id"]),
            token: 21..21
        }
    );
}

/// Nothing is at a position in a comment, after an entry's value until a `,` follows, inside an
/// array, or on a line that the parser recovered from an error before the position. Wrong
/// behaviour caught: keys offered in a comment, after a complete entry, as elements of a list, or
/// on a line that is no entry.
#[test]
fn nowhere_else() {
    for marked in [
        "[runtime.mesh]\n# ro|",
        "[runtime.mesh]\nrole = \"peer\" |",
        "p = { a = 1 |}",
        "[runtime.mesh]\nconnect = [|]",
        "connect = [\n  \"a\",\n  |\n]",
        "[runtime.mesh]\nrole peer|",
    ] {
        assert_eq!(at(marked), Place::Elsewhere, "{marked}");
    }
}
