//! An edit of a configuration file writes each of its lines with the line end of the file's first
//! line, and a line end within a string value that spans lines stays as the value holds it
//! (specification 11, runtime configuration loading and validation contract; checklist G564).

use serde_json::json;

use super::*;
use crate::config::{
    add_io_driver, edit_runtime_toml_keys, remove_io_driver, remove_runtime_toml_key,
    replace_io_drivers, set_connections, set_io_driver_params, RuntimeTomlKey, RuntimeTomlValue,
};

/// `text` with each `\n` written as Windows writes it, `\r\n`.
fn crlf(text: &str) -> String {
    text.replace('\n', "\r\n")
}

/// A file written with Windows' line ends gets them on every line that toml_edit wrote with `\n`:
/// the comment, the blank line, the header, the kept value and the added one. Catches an edit that
/// leaves toml_edit's `\n`, which a version control system shows as a change of every line.
#[test]
fn every_line_of_an_edit_of_a_windows_file_ends_as_its_first_line() {
    assert_eq!(
        with_line_ends_of(
            "# Line 1\r\n\r\n[resource]\r\nname = \"Line1\"\r\n",
            "# Line 1\n\n[resource]\nname = \"Line1\"\ncycle_interval_ms = 20\n".to_owned(),
        ),
        "# Line 1\r\n\r\n[resource]\r\nname = \"Line1\"\r\ncycle_interval_ms = 20\r\n"
    );
}

/// A line that ends with `\r\n` already gets no second `\r`. Catches `\r\r\n`, which the next
/// reading counts as a line end after a stray carriage return.
#[test]
fn a_line_that_ends_with_crlf_already_stays_so() {
    assert_eq!(
        with_line_ends_of("a = 1\r\n", "a = 1\r\nb = 2\n".to_owned()),
        "a = 1\r\nb = 2\r\n"
    );
}

/// The first line decides: a file whose first line ends with `\n` stays as toml_edit wrote it, and
/// so does a file of one line without a line end. Catches a rule that looks for `\r\n` anywhere in
/// the file, and one that writes `\r\n` into a file of `\n`.
#[test]
fn a_file_whose_first_line_ends_with_a_newline_stays_as_toml_edit_wrote_it() {
    let edited = "a = 1\nb = 2\nc = 3\n";
    assert_eq!(
        with_line_ends_of("a = 1\nb = 2\r\n", edited.to_owned()),
        edited
    );
    assert_eq!(with_line_ends_of("a = 1", edited.to_owned()), edited);
    assert_eq!(with_line_ends_of("", edited.to_owned()), edited);
}

/// A line end within a string value that spans lines belongs to the value: a new note `a\nb` that
/// toml_edit writes as a string over three lines keeps its `\n`, and a stored text over lines keeps
/// its `\r\n`, so that each value reads as before. Catches a conversion of every `\n`, which makes
/// the new note `a\r\nb`.
#[test]
fn a_line_end_within_a_string_value_stays_as_the_value_holds_it() {
    let edited = "text = '''\r\nx\r\ny'''\nnote = \"\"\"\na\nb\"\"\"\n".to_owned();
    let written = with_line_ends_of("text = '''\r\nx\r\ny'''\r\n", edited);
    assert_eq!(
        written,
        "text = '''\r\nx\r\ny'''\r\nnote = \"\"\"\na\nb\"\"\"\r\n"
    );
    let values: toml::Table = toml::from_str(&written).expect("the written text parses");
    assert_eq!(values["text"].as_str(), Some("x\r\ny"));
    assert_eq!(values["note"].as_str(), Some("a\nb"));
}

/// A text that does not parse stays as it is, for its reader to refuse.
#[test]
fn a_text_that_does_not_parse_stays_as_it_is() {
    assert_eq!(
        with_line_ends_of("a = 1\r\n", "a = [1\n".to_owned()),
        "a = [1\n"
    );
}

/// An `io.toml` written with `\n` and with `\r\n`: two couplers with comments, a blank line and a
/// safe state.
const COUPLERS: &str = r#"# Line A field devices

# The filling station's coupler
[[io.drivers]]
name = "modbus-tcp"
[io.drivers.params]
address = "10.0.0.2:502" # filling
unit_id = 1

# The capping station's coupler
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

/// Asserts that `edit` makes of the text written with `\r\n` the text that it makes of the text
/// written with `\n`, with `\r\n` for each `\n`, and that it writes no `\r` into the file of `\n`.
fn keeps_line_ends(text: &str, edit: impl Fn(&str) -> String) {
    let edited = edit(text);
    assert!(!edited.contains('\r'), "{edited:?}");
    assert_eq!(edit(&crlf(text)), crlf(&edited));
}

/// Each edit of `io.toml` that the I/O configuration routes make keeps a Windows file's line ends:
/// a set that adds a parameter, an add, a remove and a replace. Catches an edit whose lines toml_edit
/// writes with `\n`.
#[test]
fn every_edit_of_io_toml_keeps_the_files_line_ends() {
    let set = serde_json::from_value(json!({ "unit_id": 5, "timeout_ms": 500 })).expect("params");
    keeps_line_ends(COUPLERS, |text| {
        set_io_driver_params(text, 1, &set).expect("set")
    });
    let new = [("address".to_owned(), json!("10.0.0.4:502"))];
    keeps_line_ends(COUPLERS, |text| {
        add_io_driver(text, "modbus-tcp", &new).expect("add")
    });
    keeps_line_ends(COUPLERS, |text| remove_io_driver(text, 0).expect("remove"));
    keeps_line_ends(COUPLERS, |text| {
        replace_io_drivers(text, "loopback", &[]).expect("replace")
    });
    // A file of one driver, which an add turns into driver tables.
    keeps_line_ends(
        "# The bench\n[io]\ndriver = \"loopback\"\nparams = {}\n",
        |text| add_io_driver(text, "modbus-tcp", &new).expect("add"),
    );
}

/// A `runtime.toml` with comments, a blank line and two tables.
const RUNTIME: &str = r#"# Plant line A
[resource]
name = "LineA" # the PLC name
cycle_interval_ms = 10

[runtime.control]
endpoint = "unix:///tmp/trust-runtime.sock"
"#;

/// A key edit of `runtime.toml` keeps a Windows file's line ends, where it sets a key, adds a table
/// and removes a key. Catches the Web IDE's settings and the console's control settings writing the
/// file's lines with `\n`.
#[test]
fn every_key_edit_of_runtime_toml_keeps_the_files_line_ends() {
    let set = [
        RuntimeTomlValue {
            section: "resource".to_owned(),
            key: "cycle_interval_ms".to_owned(),
            value: json!(20),
        },
        RuntimeTomlValue {
            section: "runtime.web".to_owned(),
            key: "listen".to_owned(),
            value: json!("127.0.0.1:8080"),
        },
    ];
    let remove = [RuntimeTomlKey {
        section: "runtime.control".to_owned(),
        key: "endpoint".to_owned(),
    }];
    keeps_line_ends(RUNTIME, |text| {
        edit_runtime_toml_keys(text, &set, &remove).expect("edit")
    });
    keeps_line_ends(RUNTIME, |text| {
        remove_runtime_toml_key(text, "resource", "cycle_interval_ms").expect("remove")
    });
}

/// A set of the connections of an `ads.toml` keeps a Windows file's line ends, where it changes a
/// connection and adds one with a point. Catches Devices & Connections writing a sidecar's lines
/// with `\n`.
#[test]
fn a_set_of_a_sidecars_connections_keeps_the_files_line_ends() {
    let stored = "# The line's PLCs\n[[connections]]\nname = \"line1\"\nhost = \"192.168.10.5\"\n";
    let connections = [
        json!({ "name": "line1", "host": "192.168.10.6" }),
        json!({ "name": "line2", "host": "192.168.10.7",
                "points": [{ "symbol": "MAIN.Temperature", "var": "line2_temp" }] }),
    ];
    keeps_line_ends(stored, |text| {
        set_connections(text, &connections).expect("set")
    });
}
