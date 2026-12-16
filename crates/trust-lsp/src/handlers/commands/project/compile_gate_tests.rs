//! The sidebar's gates (specification 25 §6.6). The first three cases are the extension's former
//! `compileGate.ts` assertions, moved here with the rule.

use super::*;

fn gate(argument: Value) -> Value {
    let answer = answer(argument).expect("answer");
    assert_eq!(answer["ok"], json!(true));
    answer
}

#[test]
fn source_errors_in_problems_block_with_their_count() {
    // Two errors in one source: every verb names them. Catches: a count of files instead of errors.
    let answer = gate(json!({ "diagnostics": [{ "path": "/p/src/Main.st", "errors": 2 }] }));
    assert_eq!(
        answer["reasons"]["update"],
        json!("Fix 2 errors to update.")
    );
    assert_eq!(answer["reasons"]["start"], json!("Fix 2 errors to start."));
    assert_eq!(
        answer["validity"]["label"],
        json!("2 errors — see Problems")
    );
    assert_eq!(answer["validity"]["sourceErrors"], json!(2));
}

#[test]
fn a_settings_error_in_problems_names_runtime_toml() {
    // One error in runtime.toml (any letter case, either separator): the settings reason, even with a
    // source error beside it. Catches: settings errors counted as source errors.
    let answer = gate(json!({ "diagnostics": [
        { "path": "C:\\p\\Runtime.TOML", "errors": 1 },
        { "path": "/p/src/Main.st", "errors": 4 },
    ] }));
    assert_eq!(
        answer["reasons"]["start"],
        json!("Fix runtime.toml to start.")
    );
    assert_eq!(answer["validity"]["configErrors"], json!(1));
    assert_eq!(answer["validity"]["errors"], json!(5));
}

#[test]
fn a_failed_compile_blocks_when_problems_shows_none() {
    // No error in Problems; the last Compile failed with three source errors.
    let answer = gate(json!({
        "diagnostics": [],
        "compile": { "state": "failed", "report": {
            "errors": 3,
            "issues": [
                { "severity": "error", "code": "compile", "file": "/p/src/Main.st" },
                { "severity": "error", "code": "compile" },
                { "severity": "error", "code": "sources" },
                { "severity": "warning", "code": "config.resource" },
            ],
        } },
    }));
    assert_eq!(answer["reasons"]["debug"], json!("Fix 3 errors to debug."));
    assert_eq!(answer["validity"]["label"], json!("No known errors"));
    assert_eq!(
        answer["compile"],
        json!({ "errors": 3, "sourceErrors": 3, "configErrors": 0 }),
        "a warning is no error"
    );
}

#[test]
fn each_configuration_file_in_problems_gates_with_its_name() {
    // One error in each file whose text the runtime checks, and in the settings file by each of its
    // names, in any letter case and with either separator: every verb names the file. Catches:
    // io.toml, simulation.toml, ads.toml, opcua_client.toml and the settings file's other names
    // ignored, which left Start, Update and Debug open, and trust-lsp.toml named runtime.toml.
    for (path, name) in [
        ("/p/runtime.toml", "runtime.toml"),
        ("/p/io.toml", "io.toml"),
        ("C:\\p\\Simulation.toml", "simulation.toml"),
        ("/p/ads.toml", "ads.toml"),
        ("/p/OPCUA_CLIENT.TOML", "opcua_client.toml"),
        ("/p/trust-lsp.toml", "trust-lsp.toml"),
        ("/p/.trust-lsp.toml", ".trust-lsp.toml"),
        ("C:\\p\\trustlsp.toml", "trustlsp.toml"),
    ] {
        let answer = gate(json!({ "diagnostics": [{ "path": path, "errors": 1 }] }));
        for verb in ["start", "update", "debug"] {
            assert_eq!(
                answer["reasons"][verb],
                json!(format!("Fix {name} to {verb}.")),
                "{path}"
            );
        }
        assert_eq!(answer["validity"]["configErrors"], json!(1), "{path}");
    }
}

#[test]
fn the_configuration_files_in_error_are_named_once_each_in_their_order() {
    // Errors in opcua_client.toml, in io.toml of two folders, in runtime.toml and in a source, and a
    // warning alone in trust-lsp.toml: the three files in error, once each, in the order runtime.toml,
    // io.toml, simulation.toml, ads.toml, opcua_client.toml, then the settings file; every error
    // counts. Catches: a file named twice or in the order of Problems, a file without an error named.
    let answer = gate(json!({ "diagnostics": [
        { "path": "/p/opcua_client.toml", "errors": 2 },
        { "path": "/p/io.toml", "errors": 1 },
        { "path": "/q/io.toml", "errors": 1 },
        { "path": "/p/runtime.toml", "errors": 1 },
        { "path": "/p/src/Main.st", "errors": 3 },
        { "path": "/p/trust-lsp.toml", "errors": 0 },
    ] }));
    assert_eq!(
        answer["reasons"]["start"],
        json!("Fix runtime.toml, io.toml and opcua_client.toml to start.")
    );
    assert_eq!(answer["validity"]["configErrors"], json!(5));
    assert_eq!(answer["validity"]["errors"], json!(8));
    let answer = gate(json!({ "diagnostics": [
        { "path": "/p/ads.toml", "errors": 1 },
        { "path": "/p/simulation.toml", "errors": 1 },
    ] }));
    assert_eq!(
        answer["reasons"]["debug"],
        json!("Fix simulation.toml and ads.toml to debug.")
    );
}

#[test]
fn a_page_of_the_hmi_named_like_a_configuration_file_does_not_gate() {
    // `hmi/pages/io.toml` is a page of the HMI (specification 39 §8.7), no configuration file.
    // Catches: a file told by its name alone, which named io.toml for the page's errors.
    let answer = gate(json!({ "diagnostics": [{ "path": "/p/hmi/pages/io.toml", "errors": 2 }] }));
    assert_eq!(answer["reasons"]["start"], Value::Null);
    assert_eq!(answer["validity"]["ok"], json!(true));
}

#[test]
fn a_compile_error_about_the_configuration_names_its_file() {
    // A failed Compile's error issue about a configuration file names that file, and one whose code
    // names the configuration without a file names runtime.toml. Catches: every settings error
    // named runtime.toml, and a code that names the configuration counted as a source error.
    for (issue, name) in [
        (
            json!({ "severity": "error", "code": "config.io", "file": "/p/io.toml" }),
            "io.toml",
        ),
        (
            json!({ "severity": "error", "code": "config.simulation", "file": "C:\\p\\simulation.toml" }),
            "simulation.toml",
        ),
        (
            json!({ "severity": "Error", "code": "config.resource", "file": "/p/runtime.toml" }),
            "runtime.toml",
        ),
        (
            json!({ "severity": "Error", "code": "config.resource" }),
            "runtime.toml",
        ),
        (
            json!({ "severity": "error", "code": "compile", "file": "/p/trust-lsp.toml" }),
            "trust-lsp.toml",
        ),
    ] {
        let answer = gate(json!({
            "compile": { "state": "failed", "report": { "errors": 1, "issues": [issue] } },
        }));
        assert_eq!(
            answer["reasons"]["update"],
            json!(format!("Fix {name} to update.")),
            "{name}"
        );
        assert_eq!(answer["compile"]["configErrors"], json!(1), "{name}");
    }
    let answer = gate(json!({
        "compile": { "state": "failed", "report": { "errors": 3, "issues": [
            { "severity": "error", "code": "config.opcua_client", "file": "/p/opcua_client.toml" },
            { "severity": "error", "code": "config.ads", "file": "/p/ads.toml" },
            { "severity": "error", "code": "compile", "file": "/p/src/Main.st" },
        ] } },
    }));
    assert_eq!(
        answer["reasons"]["start"],
        json!("Fix ads.toml and opcua_client.toml to start.")
    );
    assert_eq!(
        answer["compile"],
        json!({ "errors": 3, "sourceErrors": 1, "configErrors": 2 })
    );
}

#[test]
fn a_clean_dirty_or_unknown_compile_and_other_files_do_not_block() {
    // An error in README.md is not a project error; a Compile that did not fail blocks nothing.
    for state in ["clean", "dirty", "unknown"] {
        let answer = gate(json!({
            "diagnostics": [{ "path": "/p/README.md", "errors": 9 }],
            "compile": { "state": state },
        }));
        assert_eq!(answer["reasons"]["start"], Value::Null, "{state}");
        assert_eq!(answer["validity"]["ok"], json!(true), "{state}");
        assert_eq!(answer["compile"], Value::Null, "{state}");
    }
}

#[test]
fn one_error_is_singular_and_a_failed_compile_without_a_report_counts_one() {
    let answer = gate(json!({ "diagnostics": [{ "path": "/p/src/a.POU", "errors": 1 }] }));
    assert_eq!(answer["reasons"]["start"], json!("Fix 1 error to start."));
    assert_eq!(answer["validity"]["label"], json!("1 error — see Problems"));
    let answer = gate(json!({ "compile": { "state": "failed" } }));
    assert_eq!(answer["reasons"]["start"], json!("Fix 1 error to start."));
}

#[test]
fn debug_needs_a_reachable_target_and_no_gate() {
    // Catches: Debug offered while the target starts or cannot be reached.
    for (status, enabled, title) in [
        ("running", true, "Start debugging"),
        ("stopped", true, "Start debugging"),
        (
            "starting",
            false,
            "Debug is unavailable until the target is reachable.",
        ),
        (
            "unreachable",
            false,
            "Debug is unavailable until the target is reachable.",
        ),
    ] {
        let answer = gate(json!({ "target": { "status": status } }));
        assert_eq!(answer["debug"]["enabled"], json!(enabled), "{status}");
        assert_eq!(answer["debug"]["title"], json!(title), "{status}");
    }
    let gated = gate(json!({
        "diagnostics": [{ "path": "/p/src/Main.st", "errors": 2 }],
        "target": { "status": "running" },
    }));
    assert_eq!(gated["debug"]["enabled"], json!(false));
    assert_eq!(gated["debug"]["title"], json!("Fix 2 errors to debug."));
}
