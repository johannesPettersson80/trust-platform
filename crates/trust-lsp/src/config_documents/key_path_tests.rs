//! The key part that a position names in a configuration document (specification 14 §6.6.12;
//! specification 25 §12.2). Each expected path is worked out by hand from the TOML below.

use super::{key_at, read, Entries, Heading, NamedKey, Text};

/// A `runtime.toml` with every form of key: headings, an array of tables, bare, quoted and dotted
/// keys, an inline table, an array of inline tables, values and comments.
const DOCUMENT: &str = r#"# The runtime of the plant.
[bundle]
version = 1

[resource]
name = "plant"

[[resource.tasks]]
name = "Fast"

[runtime.mesh]
"enabled" = true
connect = ["tcp/10.0.0.2:5200"]

[runtime]
control.mode = "debug"
log = { level = "info" }

[runtime.cloud.wan]
allow_write = [
  { action = "cfg_apply", target = "site-b/*" },
]
"#;

/// The key part at the `nth` (from 1) occurrence of `text` in `document`, `at` bytes into it.
fn key_in(document: &str, text: &str, nth: usize, at: usize) -> Option<NamedKey> {
    let start = document
        .match_indices(text)
        .nth(nth - 1)
        .unwrap_or_else(|| panic!("{text} occurs {nth} times"))
        .0;
    key_at(document, start + at)
}

/// The path that the `nth` occurrence of `text` names, from its first byte.
fn path(text: &str, nth: usize) -> Option<Vec<String>> {
    key_in(DOCUMENT, text, nth, 0).map(|key| key.path)
}

fn names(names: &[&str]) -> Option<Vec<String>> {
    Some(names.iter().map(|name| (*name).to_owned()).collect())
}

/// Each part of a heading names the heading up to that part: `runtime` in `[runtime.mesh]` names
/// `runtime`, and `mesh` names `runtime.mesh`; an array of tables names its key the same way.
/// Wrong behaviour caught: a part that names the whole heading, or a heading read as an entry.
#[test]
fn each_part_of_a_heading_names_the_heading_up_to_it() {
    assert_eq!(path("bundle", 1), names(&["bundle"]));
    // The first "runtime" is in the comment on the first line.
    assert_eq!(path("runtime", 2), names(&["runtime"]));
    assert_eq!(path("mesh", 1), names(&["runtime", "mesh"]));
    assert_eq!(path("tasks", 1), names(&["resource", "tasks"]));
    assert_eq!(path("wan", 1), names(&["runtime", "cloud", "wan"]));
}

/// An entry's key names the entry in the table of the heading above it: a bare key, a quoted key
/// by the name inside its quotes, and a key under an array of tables in that array's table.
/// Wrong behaviour caught: an entry read in the wrong table, or a quoted key with its quotes.
#[test]
fn an_entrys_key_names_it_in_the_table_of_its_heading() {
    assert_eq!(path("version", 1), names(&["bundle", "version"]));
    assert_eq!(path("name", 1), names(&["resource", "name"]));
    assert_eq!(path("name", 2), names(&["resource", "tasks", "name"]));
    assert_eq!(
        path("\"enabled\"", 1),
        names(&["runtime", "mesh", "enabled"])
    );
    assert_eq!(path("connect", 1), names(&["runtime", "mesh", "connect"]));
}

/// Each part of a dotted key names the key up to that part, and a key in an inline table, also in
/// an array of inline tables, names it below the entry that holds the table. Wrong behaviour
/// caught: a dotted key read as one name, and an inline table's keys read in the heading's table.
#[test]
fn dotted_keys_and_inline_tables_name_the_key_below_their_entry() {
    assert_eq!(path("control", 1), names(&["runtime", "control"]));
    assert_eq!(path("mode", 1), names(&["runtime", "control", "mode"]));
    assert_eq!(path("log", 1), names(&["runtime", "log"]));
    assert_eq!(path("level", 1), names(&["runtime", "log", "level"]));
    assert_eq!(
        path("action", 1),
        names(&["runtime", "cloud", "wan", "allow_write", "action"])
    );
    assert_eq!(
        path("target", 1),
        names(&["runtime", "cloud", "wan", "allow_write", "target"])
    );
}

/// A position anywhere in a key part names it, from its first byte to its last, and gives the
/// part's bytes; the byte after it names nothing. Wrong behaviour caught: a hover that misses the
/// key's last character, or that runs on past it.
#[test]
fn every_byte_of_a_key_part_names_it_and_none_after() {
    let start = DOCUMENT.find("connect").expect("connect");
    let expected = NamedKey {
        path: vec!["runtime".into(), "mesh".into(), "connect".into()],
        start,
        end: start + "connect".len(),
    };
    for at in 0.."connect".len() {
        assert_eq!(
            key_in(DOCUMENT, "connect", 1, at),
            Some(expected.clone()),
            "{at}"
        );
    }
    assert_eq!(key_in(DOCUMENT, "connect = ", 1, "connect".len()), None);
}

/// A value, a comment, a heading's brackets and the space between names name no key. Wrong
/// behaviour caught: a value described as if it were its key.
#[test]
fn values_comments_and_punctuation_name_no_key() {
    assert_eq!(path("\"plant\"", 1), None);
    assert_eq!(path("plant\"", 1), None);
    assert_eq!(path("# The runtime", 1), None);
    assert_eq!(path("runtime of", 1), None);
    assert_eq!(path("[runtime.mesh]", 1), None);
    assert_eq!(path("true", 1), None);
    assert_eq!(path("\"tcp/10.0.0.2:5200\"", 1), None);
    assert_eq!(path("\"cfg_apply\"", 1), None);
    assert_eq!(key_at(DOCUMENT, DOCUMENT.len()), None);
    assert_eq!(key_at(DOCUMENT, DOCUMENT.len() + 10), None);
}

/// Lines that are being typed, an entry without its value, a key without `=`, a heading without
/// its `]` and a stray `[`, hide no key on the other lines, and a heading without its `]` still
/// heads the entries below it, each in the heading's table. Wrong behaviour caught: a parse error
/// that ends every hover in the document, or an unclosed heading that takes in the keys below it.
#[test]
fn a_line_being_typed_hides_no_other_key() {
    let typing = "[runtime.web]\nlisten = \nenab\n[\n[runtime.tls\nmode = \"disabled\"\n\
                  require_remote = false\n[runtime.control]\nendpoint = \"unix:///run/plc.sock\"\n";
    assert_eq!(
        key_in(typing, "listen", 1, 0).map(|key| key.path),
        names(&["runtime", "web", "listen"])
    );
    assert_eq!(
        key_in(typing, "enab", 1, 0).map(|key| key.path),
        names(&["runtime", "web", "enab"])
    );
    assert_eq!(
        key_in(typing, "mode", 1, 0).map(|key| key.path),
        names(&["runtime", "tls", "mode"])
    );
    assert_eq!(
        key_in(typing, "require_remote", 1, 0).map(|key| key.path),
        names(&["runtime", "tls", "require_remote"])
    );
    assert_eq!(
        key_in(typing, "endpoint", 1, 0).map(|key| key.path),
        names(&["runtime", "control", "endpoint"])
    );
}

/// Arrays and inline tables nested deeper than the parser reads name no key and hide none after
/// them, and the deepest nesting is read without overflowing the stack. Wrong behaviour caught: a
/// crash of the language server on a pathological document.
#[test]
fn deeply_nested_values_name_no_key_and_hide_none_after() {
    let deep = format!(
        "[runtime]\nx = {}1{}\nafter = 1\n",
        "[".repeat(10_000),
        "]".repeat(10_000)
    );
    assert_eq!(
        key_in(&deep, "after", 1, 0).map(|key| key.path),
        names(&["runtime", "after"])
    );
    let nested_keys = format!(
        "[runtime]\nx = {}\n",
        "{ y = ".repeat(200) + &"}".repeat(200)
    );
    assert!(key_in(&nested_keys, "y", 1, 0).is_some());
    assert_eq!(key_in(&nested_keys, "y", 150, 0), None);
}

/// A heading below an array or an inline table that is not closed yet still heads the entries
/// under it, as the user sees it, although TOML's parser reads the lines below as part of the
/// value. Wrong behaviour caught: a `[` or `{` being typed that hides every key below it, or that
/// names a key below it in the table above it.
#[test]
fn a_heading_below_an_unclosed_value_still_heads_its_entries() {
    let array = "[runtime.mesh]\nconnect = [\n[runtime.web]\nlisten = \"0.0.0.0:8080\"\n";
    assert_eq!(
        key_in(array, "web", 1, 0).map(|key| key.path),
        names(&["runtime", "web"])
    );
    assert_eq!(
        key_in(array, "listen", 1, 0).map(|key| key.path),
        names(&["runtime", "web", "listen"])
    );
    let inline_table = "[runtime.web]\nhmi = { idle_minutes = 5\n[runtime.mesh]\nenabled = true\n";
    assert_eq!(
        key_in(inline_table, "idle_minutes", 1, 0).map(|key| key.path),
        names(&["runtime", "web", "hmi", "idle_minutes"])
    );
    assert_eq!(
        key_in(inline_table, "enabled", 1, 0).map(|key| key.path),
        names(&["runtime", "mesh", "enabled"])
    );
}

/// A `[` that begins a line inside an array that is closed begins an element of the array, as TOML
/// reads it, not a heading. Wrong behaviour caught: an array of arrays cut apart at each of its
/// lines, so that the entries after it are named in a table that the document does not have.
#[test]
fn an_array_of_arrays_is_read_whole() {
    let arrays = "[runtime]\nx = [\n  [1],\n  [2]\n]\nafter = 1\n";
    assert_eq!(
        key_in(arrays, "after", 1, 0).map(|key| key.path),
        names(&["runtime", "after"])
    );
}

/// A `[` where an inline table expects a key ends no value when TOML's parser recovers from it:
/// the entries after it keep their place in the array. Wrong behaviour caught: the inline table and
/// the array that holds it ended early, so that the next entry's keys are named in the table of
/// the heading.
#[test]
fn a_stray_bracket_in_an_inline_table_ends_no_value() {
    let stray = "[runtime.observability]\nalerts = [{ [x] }, { name = \"Hot\" }]\n";
    assert_eq!(
        key_in(stray, "name", 1, 0).map(|key| key.path),
        names(&["runtime", "observability", "alerts", "name"])
    );
}

/// The names `names` as a key path.
fn path_of(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

/// The reading gives each string that a key is given, with the key's names and the string's first
/// byte, the first byte of each `[[...]]` heading, and the bytes of each inline table that is an
/// element of a list, whether the document writes a list's entries as headings or inline. A
/// number, a table that is a value and an element that is no table are none of these; a number
/// that a key is given is among its numbers, `unit_id = 2` as 2. It also
/// gives each heading, with its first byte and the bytes of its last name, each key before its
/// `=`, with the bytes of its last name, and each string that a key is given or that a list holds,
/// with all of its bytes (specification 25 §12.6). Wrong behaviour caught: a driver's name read
/// from another entry, or an entry that ends before its last key, so that the hover of a driver's
/// setting asks the wrong driver; a refusal of the runtime placed on the wrong heading or key; or
/// a string of a list left out, or one that loses its last byte.
#[test]
fn the_reading_gives_the_strings_and_the_list_entries() {
    let at = |text: &str, needle: &str| text.find(needle).expect(needle);
    let headings = "[[io.drivers]]\nname = \"modbus-tcp\"\nparams = { unit_id = 2 }\n\n\
                    [[io.drivers]]\ndriver = 'mqtt'\n";
    let second = at(headings, "[[io.drivers]]\ndriver");
    let name = |needle: &str| at(headings, needle)..at(headings, needle) + needle.len();
    assert_eq!(
        read(headings, 0).1,
        Entries {
            strings: vec![
                (
                    path_of(&["io", "drivers", "name"]),
                    at(headings, "\"modbus"),
                    "modbus-tcp".into()
                ),
                (
                    path_of(&["io", "drivers", "driver"]),
                    at(headings, "'mqtt'"),
                    "mqtt".into()
                ),
            ],
            list_headings: vec![
                (path_of(&["io", "drivers"]), 0),
                (
                    path_of(&["io", "drivers"]),
                    at(headings, "[[io.drivers]]\ndriver")
                ),
            ],
            inline_entries: vec![],
            headings: vec![
                Heading {
                    path: path_of(&["io", "drivers"]),
                    start: 0,
                    name: 5..12,
                    list: true,
                },
                Heading {
                    path: path_of(&["io", "drivers"]),
                    start: second,
                    name: second + 5..second + 12,
                    list: true,
                },
            ],
            keys: vec![
                (path_of(&["io", "drivers", "name"]), name("name")),
                (path_of(&["io", "drivers", "params"]), name("params")),
                (
                    path_of(&["io", "drivers", "params", "unit_id"]),
                    name("unit_id")
                ),
                (
                    path_of(&["io", "drivers", "driver"]),
                    at(headings, "driver =")..at(headings, "driver =") + "driver".len()
                ),
            ],
            texts: vec![
                Text {
                    key: path_of(&["io", "drivers", "name"]),
                    element: false,
                    bytes: name("\"modbus-tcp\""),
                    text: "modbus-tcp".into(),
                },
                Text {
                    key: path_of(&["io", "drivers", "driver"]),
                    element: false,
                    bytes: name("'mqtt'"),
                    text: "mqtt".into(),
                },
            ],
            numbers: vec![(path_of(&["io", "drivers", "params", "unit_id"]), Some(2))],
        }
    );
    let inline_name = |text: &str, needle: &str| at(text, needle)..at(text, needle) + needle.len();
    let inline =
        "[io]\ndrivers = [{ name = \"loopback\" }, { driver = \"gpio\", params = {} }, \"x\"]\n";
    assert_eq!(
        read(inline, 0).1,
        Entries {
            strings: vec![
                (
                    path_of(&["io", "drivers", "name"]),
                    at(inline, "\"loopback"),
                    "loopback".into()
                ),
                (
                    path_of(&["io", "drivers", "driver"]),
                    at(inline, "\"gpio"),
                    "gpio".into()
                ),
            ],
            list_headings: vec![],
            inline_entries: vec![
                (
                    path_of(&["io", "drivers"]),
                    at(inline, "{ name")..at(inline, ", { driver")
                ),
                (
                    path_of(&["io", "drivers"]),
                    at(inline, "{ driver")..at(inline, ", \"x\"")
                ),
            ],
            headings: vec![Heading {
                path: path_of(&["io"]),
                start: 0,
                name: 1..3,
                list: false,
            }],
            keys: vec![
                (path_of(&["io", "drivers"]), inline_name(inline, "drivers")),
                (
                    path_of(&["io", "drivers", "name"]),
                    inline_name(inline, "name")
                ),
                (
                    path_of(&["io", "drivers", "driver"]),
                    at(inline, "driver =")..at(inline, "driver =") + "driver".len()
                ),
                (
                    path_of(&["io", "drivers", "params"]),
                    inline_name(inline, "params")
                ),
            ],
            texts: vec![
                Text {
                    key: path_of(&["io", "drivers", "name"]),
                    element: false,
                    bytes: inline_name(inline, "\"loopback\""),
                    text: "loopback".into(),
                },
                Text {
                    key: path_of(&["io", "drivers", "driver"]),
                    element: false,
                    bytes: inline_name(inline, "\"gpio\""),
                    text: "gpio".into(),
                },
                Text {
                    key: path_of(&["io", "drivers"]),
                    element: true,
                    bytes: inline_name(inline, "\"x\""),
                    text: "x".into(),
                },
            ],
            numbers: vec![],
        }
    );
}

/// Each value other than a string that a key is given is among the document's numbers, in the
/// order of the document: a whole number from 0 to 2^63 - 1, the largest that TOML holds, as its
/// value, written in decimal, with `_` between its digits or in hexadecimal (`0x10` is 16), and
/// every other value as none: a negative number, 2^63, a fraction, a boolean and a date. An element of a list is not, nor is a
/// string. Wrong behaviour caught: a setting's number read in another base or with its sign left
/// out, so that `-1` read as 1, or a list's numbers read as the setting's value.
#[test]
fn the_reading_gives_the_value_of_each_number_that_a_key_is_given() {
    let text = "[runtime.ads_server]\nmax_string_bytes = 8192\nmax_symbols = 1_000\n\
                ads_port = 0x10\nmax_clients = -1\nmax_frame_bytes = 9223372036854775808\n\
                read_timeout_ms = 1.5\nenabled = true\nsince = 1979-05-27\n\
                ports = [1, 2]\nlisten = \"5\"\n";
    let runtime = |name: &str| path_of(&["runtime", "ads_server", name]);
    assert_eq!(
        read(text, 0).1.numbers,
        vec![
            (runtime("max_string_bytes"), Some(8192)),
            (runtime("max_symbols"), Some(1000)),
            (runtime("ads_port"), Some(16)),
            (runtime("max_clients"), None),
            (runtime("max_frame_bytes"), None),
            (runtime("read_timeout_ms"), None),
            (runtime("enabled"), None),
            (runtime("since"), None),
        ]
    );
}
