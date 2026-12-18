//! Specification 53 §4. Exercise the CLI and the actual host-to-target contract.
#![cfg(feature = "full")]

use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const MAIN: &str = include_str!("../../../examples/siemens_scl_v1/src/Main.st");
const CONFIG: &str = include_str!("../../../examples/siemens_scl_v1/src/Configuration.st");

struct Demo(PathBuf);

impl Demo {
    fn new() -> Self {
        let root = trust_test_support::unique_temp_path("siemens-plan");
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(
            root.join("trust-lsp.toml"),
            "[project]\nvendor_profile = 'siemens'\n",
        )
        .unwrap();
        // The golden source hash covers the two LF files, labelled src/Configuration.st and
        // src/Main.st in byte order (44 §5.2), independent of the checkout's line endings.
        fs::write(root.join("src/Main.st"), MAIN.replace("\r\n", "\n")).unwrap();
        fs::write(
            root.join("src/Configuration.st"),
            CONFIG.replace("\r\n", "\n"),
        )
        .unwrap();
        Self(root)
    }

    fn preview(&self) -> Output {
        let runtime = std::env::var_os("CARGO_BIN_EXE_trust-runtime")
            .expect("Cargo provides trust-runtime to its integration tests");
        Command::new(runtime)
            .args(["siemens", "plan", "--project"])
            .arg(&self.0)
            .arg("--json")
            .output()
            .unwrap()
    }

    fn report(&self) -> Value {
        let output = self.preview();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice(&output.stdout).unwrap()
    }
}

impl Drop for Demo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn host_projection_matches_target_fixture() {
    // A hand-derived fixture in the independent consumer catches dropped VAR_CONFIG bindings,
    // reordered names, a period in milliseconds, or a leaked host offset.
    let demo = Demo::new();
    let report = demo.report();
    let expected: Value = serde_json::from_str(include_str!(
        "../../trust-tia/tests/fixtures/siemens_demo.json"
    ))
    .unwrap();
    assert_eq!(report["application"], expected);
    assert_eq!(report["status"], "incomplete");
    assert_eq!(report["issues"], json!(["missing_target"]));
    let _: trust_tia::Application = serde_json::from_value(report["application"].clone()).unwrap();

    fs::write(
        demo.0.join("trust-lsp.toml"),
        "[project]\nvendor_profile = ' TwinCAT '",
    )
    .unwrap();
    let changed = demo.report();
    assert_eq!(changed["application"]["vendor_profile"], "twincat");
    assert_eq!(changed["application"]["conversion_profile"], "codesys");
}

#[test]
fn preview_does_not_change_project_rounding() {
    use trust_runtime::harness::{CompileSession, TestHarness};
    use trust_runtime::value::Value;

    // Specifications 07 §2.10 and 53 §4. A destination cannot change a
    // CODESYS tie (3) to the IEC nearest even integer (2). Reload only the
    // settings between runs so stale language or source caches are visible.
    let demo = Demo::new();
    let main = MAIN
        .replace(
            "Total : DINT;",
            "Total : DINT; Half : REAL := 2.5; Rounded : INT;",
        )
        .replace("END_PROGRAM", "Rounded := REAL_TO_INT(Half);\nEND_PROGRAM");
    fs::write(demo.0.join("src/Main.st"), &main).unwrap();
    let run = || {
        let language = trust_runtime::native::language_profile(&demo.0).unwrap();
        let session = CompileSession::from_source(format!("{main}\n{CONFIG}"))
            .with_language_profile(language);
        let mut harness = TestHarness::from_session(session).unwrap();
        harness.cycle();
        harness.try_get_output("P1.Rounded").unwrap()
    };
    for (profile, expected) in [("codesys", 3), ("siemens", 2)] {
        fs::write(
            demo.0.join("trust-lsp.toml"),
            format!("[project]\nvendor_profile = '{profile}'\n"),
        )
        .unwrap();
        assert_eq!(run(), Value::Int(expected));
        assert_eq!(demo.report()["application"]["vendor_profile"], profile);
        assert_eq!(run(), Value::Int(expected));
    }
}

#[test]
fn siemens_preview_keeps_declared_call_order() {
    // Sorting the XML view would incorrectly put P1 first. Sharing a type must not merge roots.
    let demo = Demo::new();
    let config = CONFIG.replace(
        "PROGRAM P1 WITH Cycle : Main;",
        "PROGRAM Zeta WITH Cycle : Main;\nPROGRAM P1 WITH Cycle : Main;\nPROGRAM P2 WITH Cycle : Main;",
    );
    fs::write(demo.0.join("src/Configuration.st"), config).unwrap();
    let app = &demo.report()["application"];
    assert_eq!(app["tasks"][0]["programs"], json!(["Zeta", "P1", "P2"]));
    assert_eq!(
        app["instances"],
        json!([
            {"name":"Zeta","program":"Main"},
            {"name":"P1","program":"Main"},
            {"name":"P2","program":"Main"}
        ])
    );
}

#[test]
fn preview_names_each_located_leaf() {
    // A symbol path alone collapses the fields of each pair. A flat element number
    // loses the declared lower bound. Each pair starts at the next byte (10 §2.5).
    let demo = Demo::new();
    fs::write(
        demo.0.join("src/Main.st"),
        "TYPE Pair : STRUCT Left : BOOL; Right : BOOL; END_STRUCT;
         Shared : STRUCT OVERLAP
             Raw AT %B0 : ARRAY[0..1] OF BYTE;
             WordValue AT %B0 : WORD;
         END_STRUCT; END_TYPE
         PROGRAM Main
         VAR
             Pairs AT %IB0 : ARRAY[2..3] OF Pair;
             View AT %QB2 : Shared;
             Signal : Pair;
         END_VAR
         END_PROGRAM",
    )
    .unwrap();
    fs::write(
        demo.0.join("src/Configuration.st"),
        CONFIG
            .replace("P1.Pulse AT %IX0.0", "P1.Signal.Right AT %IX4.3")
            .replace("P1.CountNonZero AT %QX0.0", "P1.Signal.Left AT %QX0.1"),
    )
    .unwrap();
    let report = demo.report();
    let bindings = report["application"]["bindings"].as_array().unwrap();
    let names = bindings
        .iter()
        .map(|b| (b["path"].as_str().unwrap(), b["address"].as_str().unwrap()))
        .collect::<Vec<_>>();
    assert_eq!(
        names,
        [
            ("P1.Signal.Right", "%IX4.3"),
            ("P1.Signal.Left", "%QX0.1"),
            ("P1.Pairs[2].Left", "%IX0.0"),
            ("P1.Pairs[2].Right", "%IX0.1"),
            ("P1.Pairs[3].Left", "%IX1.0"),
            ("P1.Pairs[3].Right", "%IX1.1"),
            ("P1.View[%B0]", "%QB2"),
            ("P1.View[%B1]", "%QB3"),
        ]
    );
}

fn snapshot(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut files = Vec::new();
    for entry in fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.push((path.clone(), Vec::new()));
            files.extend(snapshot(&path));
        } else {
            files.push((path.clone(), fs::read(path).unwrap()));
        }
    }
    files.sort();
    files
}

#[test]
fn siemens_preview_has_no_export_side_effects() {
    // A preview cannot run the image build or the v1 exporter, even on a failed parse.
    let demo = Demo::new();
    let before = snapshot(&demo.0);
    demo.report();
    assert_eq!(snapshot(&demo.0), before);
    fs::write(demo.0.join("src/Main.st"), "PROGRAM Main\nIF").unwrap();
    let broken = snapshot(&demo.0);
    assert!(!demo.preview().status.success());
    assert_eq!(snapshot(&demo.0), broken);
}

#[test]
fn siemens_preview_refuses_unbound_instance() {
    // A missing task must not be manufactured or silently become background work.
    let demo = Demo::new();
    fs::write(
        demo.0.join("src/Configuration.st"),
        CONFIG.replace("WITH Cycle", "WITH Absent"),
    )
    .unwrap();
    let result = demo.preview();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr)
        .to_lowercase()
        .contains("absent"));
}

#[test]
fn background_program_stays_unscheduled() {
    let demo = Demo::new();
    fs::remove_file(demo.0.join("src/Configuration.st")).unwrap();
    let app = &demo.report()["application"];
    assert_eq!(app["tasks"], json!([]));
    assert_eq!(app["background"], json!(["Main"]));
}

#[test]
fn preview_cannot_silently_change_source_rules_or_build_a_rust_crate() {
    let demo = Demo::new();
    let settings = demo.0.join("trust-lsp.toml");
    fs::write(&settings, "[project]\nvendor_profile = 'misspelt'").unwrap();
    let unknown = demo.preview();
    assert!(!unknown.status.success());
    assert!(String::from_utf8_lossy(&unknown.stderr).contains("misspelt"));

    fs::remove_file(settings).unwrap();
    assert_eq!(demo.report()["application"]["vendor_profile"], "iec");
    fs::create_dir(demo.0.join("rust")).unwrap();
    fs::write(demo.0.join("rust/Cargo.toml"), "[package]\nname='demo'").unwrap();
    let before = snapshot(&demo.0);
    let unsupported = demo.preview();
    assert!(!unsupported.status.success());
    assert!(String::from_utf8_lossy(&unsupported.stderr).contains("Rust crate"));
    assert_eq!(snapshot(&demo.0), before);
}
