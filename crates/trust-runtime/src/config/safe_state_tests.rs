//! Each `[[io.safe_state]]` entry of `io.toml` names one output, an address in the output area
//! `%Q` without a wildcard, and loading `io.toml` refuses any other entry with its index and
//! address (specification 11, §6.6; IEC 61131-3 Ed.3 §6.5.5.1, Table 16; checklist G592).

use super::parser::parse_io_toml_from_text;
use super::validate_io_toml_text;
use crate::value::Value;

/// An `io.toml` with the loopback driver and the safe-state entries `entries`, each an address and
/// a value.
fn io_toml(entries: &[(&str, &str)]) -> String {
    let mut text = String::from("[io]\ndriver = \"loopback\"\nparams = {}\n");
    for (address, value) in entries {
        text.push_str(&format!(
            "\n[[io.safe_state]]\naddress = \"{address}\"\nvalue = \"{value}\"\n"
        ));
    }
    text
}

#[test]
fn a_safe_state_entry_that_names_no_output_is_refused() {
    // Specification 11, §6.6: each entry names one output, and loading `io.toml` refuses any other
    // entry, naming its index and its address. Here the second entry, index 1, follows a valid
    // `%QX0.1`, and the refusal is the specification's text for it. A wrong implementation loads
    // `%IX0.0`, a typo for `%QX0.0`, so that a safe halt writes the input image and leaves the
    // intended output at its last value; or loads `%MW2` or `%I*`, which no driver drives as an
    // output; or `%Q*`, which names no one output; or names the wrong entry.
    let not_an_output = "is not an output: a safe-state entry names an output (%Q)";
    let a_wildcard = "is a wildcard: a safe-state entry names one output (%Q)";
    for (address, value, refusal) in [
        ("%IX0.0", "FALSE", not_an_output),
        ("%MW2", "0", not_an_output),
        ("%I*", "FALSE", not_an_output),
        ("%Q*", "FALSE", a_wildcard),
    ] {
        let text = io_toml(&[("%QX0.1", "TRUE"), (address, value)]);

        let error = validate_io_toml_text(&text).expect_err(address);

        let expected = format!("io.safe_state[1].address '{address}' {refusal}");
        assert!(error.to_string().contains(&expected), "{address}: {error}");
    }
}

#[test]
fn a_safe_state_entry_of_an_output_is_loaded() {
    // Specification 11, §6.6: a bit and a word of the output area are safe-state outputs, with the
    // values that the file gives them. A wrong implementation refuses an output as well, such as by
    // testing the wrong area, or drops an entry.
    let text = io_toml(&[("%QX0.1", "TRUE"), ("%QW2", "4242")]);

    let config = parse_io_toml_from_text(&text, "io.toml").expect("outputs load");

    let outputs: Vec<(String, Value)> = config
        .safe_state
        .outputs
        .iter()
        .map(|(address, value)| (address.to_string(), value.clone()))
        .collect();
    assert_eq!(
        outputs,
        vec![
            ("%QX0.1".to_owned(), Value::Bool(true)),
            ("%QW2".to_owned(), Value::Word(4242)),
        ]
    );
}
