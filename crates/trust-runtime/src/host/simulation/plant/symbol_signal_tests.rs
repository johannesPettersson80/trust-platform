//! Symbolic plant signals (Specification 46 §13.1–§13.3): program variables without an address.
use super::*;
use crate::harness::TestHarness;
use crate::simulation::SimulationConfig;

const PROGRAM: &str =
    "PROGRAM Main VAR Command : LREAL := 38.0; Measurement : LREAL; END_VAR END_PROGRAM";

fn load(config: &str) -> Result<SimulationConfig, RuntimeError> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = trust_test_support::unique_temp_path(&format!(
        "trust-symbol-signal-{}-{stamp}.toml",
        std::process::id()
    ));
    std::fs::write(&path, config).unwrap();
    let loaded = SimulationConfig::load(&path);
    let _ = std::fs::remove_file(path);
    loaded
}

fn plants(targets: &[&str]) -> String {
    let mut config = "[simulation]\nenabled = true\nplant_step_ms = 100\n".to_string();
    for (index, target) in targets.iter().enumerate() {
        config.push_str(&format!(
            "\n[[plants]]\nid = \"plant-{index}\"\nmodel = \"static_gain\"\ncommand_sources = [\"Main.Command\"]\nfeedback_targets = [\"{target}\"]\n[plants.parameters]\ngain = 0.5\n"
        ));
    }
    config
}

fn value(runtime: &CompiledRuntime, symbol: &str) -> f64 {
    match runtime.with_program_view(|program| program.value(symbol)) {
        Some(crate::value::Value::LReal(value)) => value,
        other => panic!("expected LREAL at {symbol}, got {other:?}"),
    }
}

#[test]
fn a_program_variable_without_an_address_commands_the_plant_and_receives_its_feedback() {
    let config = load(&plants(&["Main.Measurement"]))
        .expect("an unaddressed program variable is a valid command source and feedback target");
    let mut harness = TestHarness::from_source(PROGRAM).unwrap();
    let mut system = PlantSystem::new(&config.plant_system);

    system
        .advance(Duration::from_millis(100), harness.runtime())
        .unwrap();
    system.publish(harness.runtime_mut()).unwrap();

    assert!((value(harness.runtime(), "Main.Measurement") - 19.0).abs() < 1e-12);
}

#[test]
fn two_plants_cannot_publish_to_the_same_program_variable() {
    let error = load(&plants(&["Main.Measurement", "main.measurement"]))
        .expect_err("a program variable has one feedback owner");
    assert!(error.to_string().contains("already owned"), "{error}");
}

#[test]
fn an_unknown_program_variable_faults_the_plant_with_its_name() {
    let config = load(&plants(&["Main.Missing"])).unwrap();
    let mut harness = TestHarness::from_source(PROGRAM).unwrap();
    let mut system = PlantSystem::new(&config.plant_system);
    system
        .advance(Duration::from_millis(100), harness.runtime())
        .unwrap();
    let error = system
        .publish(harness.runtime_mut())
        .expect_err("the target does not exist");
    assert!(error.to_string().contains("Main.Missing"), "{error}");
}

/// Specification 46 §13.1 and §13.2 (the CODESYS toolkit's B10): a plant is wired to a global of a
/// namespace, a CODESYS GVL member, by its qualified name, as to a program variable. Worked by hand:
/// the static gain 0.5 of the command `GVL_IO.Command`, 38.0, is 19.0 in `GVL_IO.Measurement`.
/// Catches a path whose first name had to be a global or a program instance, which refused
/// `GVL_IO.Measurement` as "program instance not found".
#[test]
fn a_global_of_a_namespace_commands_the_plant_and_receives_its_feedback() {
    let source =
        "NAMESPACE GVL_IO VAR_GLOBAL Command : LREAL := 38.0; Measurement : LREAL; END_VAR \
                  END_NAMESPACE PROGRAM Main END_PROGRAM";
    let config = load(
        "[simulation]\nenabled = true\nplant_step_ms = 100\n\n[[plants]]\nid = \"gvl\"\n\
         model = \"static_gain\"\ncommand_sources = [\"GVL_IO.Command\"]\n\
         feedback_targets = [\"GVL_IO.Measurement\"]\n[plants.parameters]\ngain = 0.5\n",
    )
    .expect("a GVL member is a valid command source and feedback target");
    let mut harness = TestHarness::from_source(source).unwrap();
    let mut system = PlantSystem::new(&config.plant_system);

    system
        .advance(Duration::from_millis(100), harness.runtime())
        .unwrap();
    system.publish(harness.runtime_mut()).unwrap();

    assert!((value(harness.runtime(), "GVL_IO.Measurement") - 19.0).abs() < 1e-12);
}

/// Specification 46 §13.2 and IEC 61131-3 §6.5.2.1 (`CONSTANT`: the variable cannot be modified):
/// a symbolic feedback target is written as every named write is, so a constant of the program and
/// a constant global of a namespace each fault the plant at its first publish, naming the target
/// and saying why, and keep their value. Worked by hand: the static gain 0.5 of the command 38.0
/// would write 19.0; each constant still reads its declared value, 5.0 and 7.0. Catches the read
/// path's resolution, which wrote the constant at every publish (G670).
#[test]
fn a_constant_feedback_target_faults_the_plant_and_keeps_its_value() {
    let source = "NAMESPACE GVL_IO VAR_GLOBAL CONSTANT Ceiling : LREAL := 7.0; END_VAR \
                  END_NAMESPACE \
                  PROGRAM Main VAR Command : LREAL := 38.0; Measurement : LREAL; END_VAR \
                  VAR CONSTANT Limit : LREAL := 5.0; END_VAR END_PROGRAM";
    for (target, declared) in [("Main.Limit", 5.0), ("GVL_IO.Ceiling", 7.0)] {
        let config =
            load(&plants(&[target])).expect("a target is checked when the plant publishes");
        let mut harness = TestHarness::from_source(source).unwrap();
        let mut system = PlantSystem::new(&config.plant_system);
        system
            .advance(Duration::from_millis(100), harness.runtime())
            .unwrap();
        let error = system
            .publish(harness.runtime_mut())
            .expect_err("a constant is never written");
        let message = error.to_string();
        assert!(
            message.contains(&format!("plant signal {target}"))
                && message.contains("is a constant"),
            "{target}: {message}"
        );
        assert!(
            (value(harness.runtime(), target) - declared).abs() < 1e-12,
            "{target} keeps its value"
        );
    }
}

/// Specification 46 §13.1 and §13.2: a bit string is a plant signal as an integer is, read and
/// written as the unsigned integer of its width, as the address form does. Worked by hand with the
/// static gain 0.5: the command `Main.Command : WORD := 40000` is 40000, not the -25536 of a signed
/// read, and gives 20000 in an `LWORD` target; a `DWORD` 400 gives 200, which a `BYTE` holds, as a
/// signed byte could not. A command of 600 gives 300, past a `BYTE`'s 255, so the plant faults
/// naming the target, which keeps its 7. Catches the symbolic form's refusal of a bit string
/// (`TypeMismatch`, G668) and a bit string read or written signed.
#[test]
fn a_bit_string_signal_is_read_and_written_as_an_unsigned_integer() {
    use crate::value::Value;
    let measured = |harness: &TestHarness| {
        harness
            .runtime()
            .with_program_view(|program| program.value("Main.Measurement"))
    };
    for (command, given, target, expected) in [
        ("WORD", 40_000, "LWORD", Value::LWord(20_000)),
        ("DWORD", 400, "BYTE", Value::Byte(200)),
    ] {
        let source = format!(
            "PROGRAM Main VAR Command : {command} := {given}; Measurement : {target}; END_VAR \
             END_PROGRAM"
        );
        let config = load(&plants(&["Main.Measurement"])).unwrap();
        let mut harness = TestHarness::from_source(&source).unwrap();
        let mut system = PlantSystem::new(&config.plant_system);
        system
            .advance(Duration::from_millis(100), harness.runtime())
            .unwrap();
        system.publish(harness.runtime_mut()).unwrap();
        assert_eq!(
            measured(&harness),
            Some(expected),
            "{command} into {target}"
        );
    }

    let config = load(&plants(&["Main.Measurement"])).unwrap();
    let mut harness = TestHarness::from_source(
        "PROGRAM Main VAR Command : WORD := 600; Measurement : BYTE := 7; END_VAR END_PROGRAM",
    )
    .unwrap();
    let mut system = PlantSystem::new(&config.plant_system);
    system
        .advance(Duration::from_millis(100), harness.runtime())
        .unwrap();
    let error = system
        .publish(harness.runtime_mut())
        .expect_err("300 is past a BYTE's 255");
    assert!(error.to_string().contains("Main.Measurement"), "{error}");
    assert_eq!(measured(&harness), Some(Value::Byte(7)));
}
