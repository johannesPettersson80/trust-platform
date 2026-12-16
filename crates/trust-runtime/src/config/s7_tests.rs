//! `[runtime.s7]` and the bundle's `s7.toml` (specification 51 §4): the switch and the file's
//! place, the file read with the bundle, and its refusals before any connection opens.

use super::parser::parse_runtime_toml_from_text;
use super::tests::runtime_toml;
use super::RuntimeBundle;

const IO_TOML: &str = "[io]\ndriver = \"loopback\"\nparams = {}\n";

const S7_TOML: &str = r#"
[[connections]]
name = "press1"
host = "10.0.1.7"
slot = 1

[[connections.points]]
var = "press1_speed"
address = "DB10.DBD4"
type = "REAL"
"#;

/// The bundle folder holding a `runtime.toml` with `s7`, an `io.toml`, an empty program image and,
/// when given, an `s7.toml`.
fn bundle_folder(name: &str, s7: &str, s7_toml: Option<&str>) -> std::path::PathBuf {
    let root = trust_test_support::unique_temp_path(&format!("trust-runtime-config-s7-{name}"));
    std::fs::create_dir_all(&root).expect("create the folder");
    std::fs::write(
        root.join("runtime.toml"),
        format!("{}\n{s7}\n", runtime_toml()),
    )
    .expect("write runtime.toml");
    std::fs::write(root.join("io.toml"), IO_TOML).expect("write io.toml");
    std::fs::write(root.join(crate::native::PROGRAM_IMAGE_FILE), []).expect("write the image");
    if let Some(text) = s7_toml {
        std::fs::write(root.join("s7.toml"), text).expect("write s7.toml");
    }
    root
}

/// Specification 51 §4: the driver is off unless `[runtime.s7]` switches it on, and its file is
/// `s7.toml` unless `config_path` names another. Catches a driver on by default, a pointer that is
/// ignored, a blank path taken, and a misspelt key taken silently.
#[test]
fn the_switch_is_off_by_default_and_the_file_is_s7_toml() {
    let off = parse_runtime_toml_from_text(&runtime_toml(), "runtime.toml").expect("parses");
    assert!(!off.s7.enabled);
    assert_eq!(off.s7.config_path, std::path::PathBuf::from("s7.toml"));

    let text = format!(
        "{}\n[runtime.s7]\nenabled = true\nconfig_path = \"config/s7.toml\"\n",
        runtime_toml()
    );
    let on = parse_runtime_toml_from_text(&text, "runtime.toml").expect("parses");
    assert!(on.s7.enabled);
    assert_eq!(
        on.s7.config_path,
        std::path::PathBuf::from("config/s7.toml")
    );

    let blank = format!("{}\n[runtime.s7]\nconfig_path = \"   \"\n", runtime_toml());
    let error = parse_runtime_toml_from_text(&blank, "runtime.toml").expect_err("a blank path");
    assert!(
        error.to_string().contains("runtime.s7.config_path"),
        "{error}"
    );

    let unknown = format!("{}\n[runtime.s7]\nenable = true\n", runtime_toml());
    let error = parse_runtime_toml_from_text(&unknown, "runtime.toml").expect_err("a misspelt key");
    assert!(error.to_string().contains("unknown field"), "{error}");
}

/// Specification 51 §4 item 5: the bundle reads `s7.toml` when `[runtime.s7]` switches it on, keeps
/// the hash of its text for the status, and a bundle that does not switch it on reads no file.
/// Catches a bundle that loads no connections, a hash of another text, and a file read although
/// the driver is off.
#[test]
fn the_bundle_reads_s7_toml_when_it_is_switched_on() {
    let root = bundle_folder("on", "[runtime.s7]\nenabled = true\n", Some(S7_TOML));
    let bundle = RuntimeBundle::load(&root).expect("the bundle loads");
    let config = bundle.s7.expect("the connections are loaded");
    assert_eq!(config.connections.len(), 1);
    assert_eq!(config.connections[0].name, "press1");
    assert_eq!(config.connections[0].points[0].var, "press1_speed");
    let hash = crate::ads::diagnostics::sha256_evidence_hash(S7_TOML.as_bytes());
    assert_eq!(bundle.s7_config_hash.as_deref(), Some(hash.as_str()));

    let off = bundle_folder("off", "", Some("this is no toml {"));
    let bundle = RuntimeBundle::load(&off).expect("a file the driver does not use is not read");
    assert!(bundle.s7.is_none() && bundle.s7_config_hash.is_none());
}

/// Specification 51 §4 item 5: a switched-on driver with no file refuses the bundle, naming the
/// place; a file with an entry that is wrong refuses it with the text of the example of the
/// specification, naming the connection, the point and what to write. Catches a runtime that starts
/// without the connections the project asked for, and a refusal that does not say what to write.
#[test]
fn a_missing_or_wrong_s7_toml_refuses_the_bundle() {
    let missing = bundle_folder("missing", "[runtime.s7]\nenabled = true\n", None);
    let error = RuntimeBundle::load(&missing).expect_err("a missing file");
    assert!(
        error
            .to_string()
            .contains("runtime.s7.enabled=true but S7 config is missing at"),
        "{error}"
    );

    let wrong = S7_TOML.replace("DB10.DBD4", "DB10.DBW4");
    let root = bundle_folder("wrong", "[runtime.s7]\nenabled = true\n", Some(&wrong));
    let error = RuntimeBundle::load(&root).expect_err("a wrong address");
    assert!(
        error.to_string().contains(
            "s7.toml: connection 'press1': point 'press1_speed': address 'DB10.DBW4' is a word and REAL takes a double word: write DB10.DBD4"
        ),
        "{error}"
    );
}
