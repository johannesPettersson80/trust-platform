//! Specification 53 §4. Exercise the CLI and the actual host-to-target contract.
#![cfg(feature = "full")]

use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const MAIN: &str = include_str!("../../../examples/siemens_scl_v1/src/Main.st");
const CONFIG: &str = include_str!("../../../examples/siemens_scl_v1/src/Configuration.st");

#[path = "siemens_plan/blocks.rs"]
mod blocks;
#[path = "siemens_plan/configuration.rs"]
mod configuration;
#[path = "siemens_plan/external.rs"]
mod external;
#[path = "siemens_plan/shared.rs"]
mod shared;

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

    fn install_runtime_settings(&self) {
        fs::write(
            self.0.join("runtime.toml"),
            include_str!("../../../examples/siemens_scl_v1/runtime.toml"),
        )
        .unwrap();
    }

    fn text_command(&self) -> Command {
        let runtime = std::env::var_os("CARGO_BIN_EXE_trust-runtime")
            .expect("Cargo provides trust-runtime to its integration tests");
        let mut command = Command::new(runtime);
        command.args(["siemens", "plan", "--project"]).arg(&self.0);
        command
    }

    fn command(&self) -> Command {
        let mut command = self.text_command();
        command.arg("--json");
        command
    }

    fn preview(&self) -> Output {
        self.command().output().unwrap()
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
fn malformed_inventory_does_not_change_or_hide_the_source() {
    let demo = Demo::new();
    let target = demo.0.join("target.json");
    let pending = include_str!("../../trust-tia/tests/fixtures/pending.json");
    let preview = demo.report();
    for invalid in [
        pending.replace("\"1\"", "\"99\""),
        pending.replace("phase_us", "phase_ms"),
        pending.replace("50000", "50.5"),
    ] {
        fs::write(&target, invalid).unwrap();
        let before = snapshot(&demo.0);
        let output = demo
            .command()
            .arg("--target")
            .arg(&target)
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("target.json"));
        assert_eq!(snapshot(&demo.0), before);
        assert_eq!(demo.report(), preview);
    }
}

#[test]
fn siemens_override_conflict_is_visible() {
    let demo = Demo::new();
    let runtime = demo.0.join("runtime.toml");
    let settings = include_str!("../../../examples/siemens_scl_v1/runtime.toml");
    let target = demo.0.join("target.json");
    fs::write(
        &target,
        include_str!("../../trust-tia/tests/fixtures/pending.json"),
    )
    .unwrap();
    assert_eq!(demo.report()["deployment"], Value::Null);
    let inspect = || {
        let before = snapshot(&demo.0);
        let output = demo
            .command()
            .arg("--target")
            .arg(&target)
            .output()
            .unwrap();
        assert_eq!(snapshot(&demo.0), before);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice::<Value>(&output.stdout).unwrap()
    };
    fs::write(&runtime, settings).unwrap();
    let declared = inspect();
    assert_eq!(declared["deployment"]["cycle_interval_ns"], 50_000_000);
    assert_eq!(declared["deployment"]["task_overrides"], Value::Null);
    assert_eq!(declared["schedule"]["status"], "incomplete");
    assert_eq!(declared["target"]["event"]["priority_class"], Value::Null);
    fs::write(
        &runtime,
        settings.replace("[resource]", "[resource]\ntasks = []"),
    )
    .unwrap();
    let empty = inspect();
    assert_eq!(empty["deployment"]["task_overrides"], json!([]));
    assert_eq!(empty["schedule"]["status"], "incompatible");
    fs::write(&runtime, format!("{settings}\n[[resource.tasks]]\nname='Other'\ninterval_ms=10\npriority=4\nprograms=['P1']\n")).unwrap();
    let conflict = inspect();
    assert_eq!(conflict["application"], declared["application"]);
    assert_eq!(
        conflict["application"]["tasks"][0]["interval_ns"],
        50_000_000
    );
    assert_eq!(
        conflict["deployment"]["task_overrides"][0]["interval_ns"],
        10_000_000
    );
    assert_eq!(conflict["deployment"]["task_overrides"][0]["priority"], 4);
    assert_eq!(conflict["status"], "incompatible");
    assert!(conflict["issues"]
        .as_array()
        .unwrap()
        .contains(&json!("task_override")));
}

#[test]
fn host_projection_matches_target_fixture() {
    // A hand-derived fixture in the independent consumer catches dropped VAR_CONFIG bindings,
    // reordered names, a period in milliseconds, or a leaked host offset.
    let demo = Demo::new();
    let report = demo.report();
    let mut expected: Value = serde_json::from_str(include_str!(
        "../../trust-tia/tests/fixtures/siemens_demo.json"
    ))
    .unwrap();
    expected["function_blocks"] =
        serde_json::from_str(include_str!("../../trust-tia/tests/fixtures/counter.json")).unwrap();
    expected["programs"] = serde_json::from_str(include_str!(
        "../../trust-tia/tests/fixtures/counter_program.json"
    ))
    .unwrap();
    expected["bindings"][0]["origin"] =
        json!({"file":"src/Configuration.st", "span":{"start":159,"end":184}});
    expected["bindings"][1]["origin"] =
        json!({"file":"src/Configuration.st", "span":{"start":190,"end":222}});
    expected["configuration_effects"] = json!([]);
    assert_eq!(report["application"], expected);
    assert_eq!(
        report["bit_mappings"],
        json!([
            {"path":"P1.Pulse","address":"%I0.0"},
            {"path":"P1.CountNonZero","address":"%Q0.0"}
        ])
    );
    assert_eq!(report["status"], "incomplete");
    assert_eq!(report["issues"], json!(["missing_target"]));
    let output = demo.text_command().output().unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("Proposed bit P1.Pulse AT %I0.0"));
    assert!(text.contains("Proposed bit P1.CountNonZero AT %Q0.0"));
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
    // The overlap's two backing bytes have no bit equivalent. Preserve the remaining
    // paths with the actual array subscripts, byte boundaries and I/Q direction.
    assert_eq!(
        report["bit_mappings"],
        json!([
            {"path":"P1.Signal.Right","address":"%I4.3"},
            {"path":"P1.Signal.Left","address":"%Q0.1"},
            {"path":"P1.Pairs[2].Left","address":"%I0.0"},
            {"path":"P1.Pairs[2].Right","address":"%I0.1"},
            {"path":"P1.Pairs[3].Left","address":"%I1.0"},
            {"path":"P1.Pairs[3].Right","address":"%I1.1"}
        ])
    );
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
