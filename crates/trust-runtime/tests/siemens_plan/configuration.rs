//! Specification 53 §4.4. Configuration belongs to the individual root.
//! Never silently replace a configured startup value or parameter transfer.

use super::{fs, json, Demo, CONFIG, MAIN};

fn preview(main: &str, config: &str, expected: &[(&str, &str)]) {
    let demo = Demo::new();
    fs::write(demo.0.join("src/Main.st"), main).unwrap();
    fs::write(demo.0.join("src/Configuration.st"), config).unwrap();
    demo.install_runtime_settings();
    let report = demo.report();
    let effects = report["application"]["configuration_effects"]
        .as_array()
        .unwrap();
    assert_eq!(effects.len(), expected.len());
    let text = demo.text_command().output().unwrap();
    assert!(text.status.success());
    let stdout = String::from_utf8(text.stdout).unwrap();
    for (effect, (kind, source)) in effects.iter().zip(expected) {
        let start = config.find(source).unwrap();
        assert_eq!(
            effect,
            &json!({
                "kind":kind, "file":"src/Configuration.st",
                "span":{"start":start,"end":start + source.len()}
            })
        );
        assert!(stdout.contains(kind));
    }
    let app: trust_tia::Application =
        serde_json::from_value(report["application"].clone()).unwrap();
    let deployment = serde_json::from_value(report["deployment"].clone()).unwrap();
    let review = trust_tia::review::Review::new(&app, &deployment);
    if let Some((kind, _)) = expected.first() {
        assert_eq!(review.unwrap_err().reason, *kind);
    } else {
        assert!(review.is_ok(), "{review:?}");
    }
}

#[test]
fn configured_retention_and_initializer_belong_to_one_root() {
    let retained = "PROGRAM RETAIN P2 WITH Cycle : Main;";
    let initial = "P2.Total : DINT := 42";
    let config = CONFIG
        .replace("END_RESOURCE", &format!("{retained}\nEND_RESOURCE"))
        .replace("END_VAR", &format!("{initial};\nEND_VAR"));
    preview(
        MAIN,
        &config,
        &[
            ("retained_program", retained),
            ("configured_initializer", initial),
        ],
    );
    let single = CONFIG.replace("END_VAR", "P1.Total : DINT := 7;\nEND_VAR");
    preview(
        MAIN,
        &single,
        &[("configured_initializer", "P1.Total : DINT := 7")],
    );
}

#[test]
fn parameter_transfers_outside_the_body_are_never_dropped() {
    let main = "PROGRAM Main
VAR_INPUT Pulse : BOOL; END_VAR
VAR_OUTPUT Lamp : BOOL; END_VAR
Lamp := Pulse;
END_PROGRAM";
    let config = "CONFIGURATION SiemensDemo
RESOURCE SiemensRes ON PLC
TASK Cycle (INTERVAL := T#50ms, PRIORITY := 1);
PROGRAM P1 WITH Cycle : Main(Pulse := TRUE, Lamp => %QX0.0);
END_RESOURCE
END_CONFIGURATION";
    preview(
        main,
        config,
        &[
            ("program_input", "Pulse := TRUE"),
            ("program_output", "Lamp => %QX0.0"),
        ],
    );
}

#[test]
fn a_bit_location_and_explicit_nonretain_do_not_change_startup() {
    let config = CONFIG
        .replace("PROGRAM P1", "PROGRAM NON_RETAIN P1")
        .replace("VAR_CONFIG", "VAR_CONFIG\n  (* P1.Total : DINT := 9; *)");
    preview(MAIN, &config, &[]);
}

#[test]
fn missing_tag_points_to_configuration() {
    let demo = Demo::new();
    let declaration = "p1 (* %QX0.0 *) . pUlSe AT %IX0.0 : BOOL";
    let config = format!("// Å🌱\n{CONFIG}")
        .replace("P1.Pulse AT %IX0.0 : BOOL", declaration)
        .replace("\r\n", "\n")
        .replace('\n', "\r\n");
    fs::write(demo.0.join("src/Configuration.st"), &config).unwrap();
    demo.install_runtime_settings();
    let preview = demo.report();
    let app = serde_json::from_value(preview["application"].clone()).unwrap();
    let deployment = serde_json::from_value(preview["deployment"].clone()).unwrap();
    let draft = trust_tia::draft::render(&app, &deployment).unwrap();
    let caller = draft.documents.last().unwrap();
    for (tag, entry) in [
        ("P1_Pulse", declaration),
        ("P1_CountNonZero", "P1.CountNonZero AT %QX0.0 : BOOL"),
    ] {
        let origin = caller.origin_at(caller.text.find(tag).unwrap()).unwrap();
        assert_eq!(origin.file, "src/Configuration.st");
        assert_eq!(
            &config[origin.source.start as usize..origin.source.end as usize],
            entry
        );
    }
    // Neither the DB nor the arrow is a tag reference.
    for glue in ["DB_P1", "=>"] {
        assert!(caller.origin_at(caller.text.find(glue).unwrap()).is_none());
    }
}
