//! TOML's refusal of a configuration file's text quotes no line of the text, and a refusal of a
//! secret key's value names the key and not the value (specification 11, "Runtime configuration
//! loading and validation contract"; checklist G573).

use super::*;
use crate::config::{validate_io_toml_text, validate_runtime_toml_text};

/// The minimal `runtime.toml` of its reference page, as `refusal_tests.rs` has it: line 6 is
/// `cycle_interval_ms = 100` and line 9 `mode = "production"` in `[runtime.control]`.
const MINIMAL_RUNTIME_TOML: &str = "[bundle]\nversion = 1\n\n[resource]\nname = \"main\"\n\
                                    cycle_interval_ms = 100\n\n[runtime.control]\n\
                                    mode = \"production\"\n\n[runtime.log]\nlevel = \"info\"\n\n\
                                    [runtime.retain]\nmode = \"none\"\nsave_interval_ms = 1000\n\n\
                                    [runtime.watchdog]\nenabled = false\ntimeout_ms = 5000\n\
                                    action = \"halt\"\n\n[runtime.fault]\npolicy = \"halt\"\n";

/// `MINIMAL_RUNTIME_TOML` with `from`, which it holds once, replaced by `to`.
fn minimal_with(from: &str, to: &str) -> String {
    assert_eq!(MINIMAL_RUNTIME_TOML.matches(from).count(), 1, "{from}");
    MINIMAL_RUNTIME_TOML.replacen(from, to, 1)
}

#[test]
fn a_refused_value_of_a_secret_names_its_line_and_key_and_not_the_value() {
    // Specification 11: a refusal of the value of a secret key names the file, the line and column
    // where TOML's refusal starts and the key with what TOML expected, and not the value. Line 10
    // is `auth_token = 12345` in `[runtime.control]`, whose value starts in column 14, after
    // `auth_token = `. A wrong implementation quotes the line, as TOML's own error text does, or
    // the value, as TOML's message does (`invalid type: integer `12345``), so a stored token
    // reaches the caller and, through the canvas, the language server and the webview.
    let text = minimal_with(
        "mode = \"production\"\n",
        "mode = \"production\"\nauth_token = 12345\n",
    );

    let refusal = runtime_toml_refusal(&text).expect("a refusal");
    let error = validate_runtime_toml_text(&text).expect_err("a refusal");

    let start = text.find("12345").expect("the value");
    assert_eq!(
        refusal,
        ConfigRefusal {
            message: "the value of `auth_token` is not valid: expected a string".into(),
            span: Some(start..start + "12345".len()),
        }
    );
    assert_eq!(
        error.to_string(),
        "invalid config 'runtime.toml: TOML parse error at line 10, column 14: the value of \
         `auth_token` is not valid: expected a string'"
    );
}

#[test]
fn a_secret_in_a_line_that_is_not_toml_is_left_out() {
    // Specification 11: TOML's refusal of a text that is not TOML names the line and quotes none
    // of it. Each `io.toml` below breaks off a password's string on line 4: in a table of the
    // driver's parameters, and in an inline table after another key's `=`. A wrong implementation
    // quotes the line with the password's text `s3cret`, or names the key before the first `=`,
    // `params`, and keeps TOML's message about the password's value.
    for text in [
        "[io]\ndriver = \"mqtt\"\n[io.params]\npassword = \"s3cret\n",
        "[io]\ndriver = \"mqtt\"\n\nparams = { broker = \"tcp://b:1883\", password = \"s3cret }\n",
    ] {
        let error = validate_io_toml_text(text).expect_err(text).to_string();

        assert!(
            error.starts_with("invalid config 'io.toml: TOML parse error at line 4, column "),
            "{error}"
        );
        assert!(
            error.contains("the value of `password` is not valid"),
            "{error}"
        );
        assert!(!error.contains("s3cret"), "{error}");
    }
}

#[test]
fn a_refusal_names_its_line_and_column_and_quotes_no_line() {
    // Specification 11: a refusal of a file's text by TOML's reading names the file, the line and
    // the column where TOML's refusal starts, and TOML's message. Line 6 is
    // `cycle_interval_ms = "ten"`, whose value starts in column 21, after `cycle_interval_ms = `.
    // A wrong implementation quotes the line under the message, as TOML's own error text does, or
    // counts the line or the column from 0.
    let text = minimal_with("cycle_interval_ms = 100\n", "cycle_interval_ms = \"ten\"\n");

    let error = validate_runtime_toml_text(&text).expect_err("a refusal");

    assert_eq!(
        error.to_string(),
        "invalid config 'runtime.toml: TOML parse error at line 6, column 21: invalid type: \
         string \"ten\", expected u64'"
    );
}

#[test]
fn a_communication_apply_quotes_no_line_of_a_stored_file_that_is_not_toml() {
    // Specification 11: a communication apply that cannot read the project's stored `io.toml`
    // refuses it by its line and column and quotes none of it. The stored file breaks off a
    // password's string on line 4. A wrong implementation answers TOML's own error text, which
    // quotes the line with the password's text `s3cret`, and the canvas passes that answer to the
    // language server and the webview (checklist G573).
    let root = trust_test_support::unique_temp_path(&format!(
        "trust-config-secret-refusal-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).expect("create the project");
    std::fs::write(
        root.join("io.toml"),
        "[io]\ndriver = \"mqtt\"\n[io.params]\npassword = \"s3cret\n",
    )
    .expect("write io.toml");

    let answer = crate::control::offline_comm_apply_json(
        &root,
        serde_json::json!({
            "protocol": "modbus_tcp",
            "action": "add",
            "params": { "address": "127.0.0.1:1502", "unit_id": 1 },
        }),
    );

    let answer = format!("{answer:?}");
    std::fs::remove_dir_all(&root).ok();
    assert!(
        answer.contains("TOML parse error at line 4, column "),
        "{answer}"
    );
    assert!(
        answer.contains("the value of `password` is not valid"),
        "{answer}"
    );
    assert!(!answer.contains("s3cret"), "{answer}");
}
