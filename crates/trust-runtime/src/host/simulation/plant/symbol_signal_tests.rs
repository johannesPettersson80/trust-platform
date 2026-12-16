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

/// A plant converts a program variable of type `BOOL`, an integer type, a bit string, `REAL` or
/// `LREAL`, whatever its number (an `LINT` past 2^53, an `LWORD` at its largest, a `LREAL` that is
/// no number), and no time, string, character or enumeration's value (Specification 46 §13.1:
/// `BOOL`, integer, bit-string, `REAL` and `LREAL` values are converted; character, string,
/// aggregate and reference commands are invalid). Catches a type that the plant's reads and writes
/// refuse told as one that it converts, a `BOOL` or a bit string that they convert told as one
/// that they refuse, and a value's number counted in place of its type.
#[test]
fn a_plant_converts_a_variable_of_a_bool_integer_or_bit_string_type_real_or_lreal() {
    use crate::value::{Duration, EnumValue, Value};
    let numbers = [
        Value::Bool(false),
        Value::Bool(true),
        Value::SInt(-1),
        Value::Int(0),
        Value::DInt(0),
        Value::LInt(i64::MAX),
        Value::USInt(0),
        Value::UInt(0),
        Value::UDInt(0),
        Value::ULInt(u64::MAX),
        Value::Byte(0),
        Value::Word(0),
        Value::DWord(0),
        Value::LWord(u64::MAX),
        Value::Real(0.5),
        Value::LReal(f64::NAN),
    ];
    for value in numbers {
        assert!(plant_converts(&value), "{value:?}");
    }
    let others = [
        Value::Time(Duration::from_millis(250)),
        Value::String("Idle".into()),
        Value::Char(b'A'),
        Value::Enum(Box::new(EnumValue::from_canonical_parts(
            "STATE".into(),
            "Idle".into(),
            0,
        ))),
    ];
    for value in others {
        assert!(!plant_converts(&value), "{value:?}");
    }
}

/// The editor reads a plant's text as the runtime's parser does (Specification 46 §13.1, §13.2): an
/// address, also after spaces, names nothing of the program; a dotted path names a variable; a
/// feedback target's `pid:` names the Control.PID instance after it; and a `pid:` command source,
/// which the runtime refuses, and a text that is no path of names, such as an array element or a
/// name with a space, name nothing. Catches a text read otherwise than the parser reads it.
#[test]
fn a_plant_text_names_what_the_runtime_reads_in_it() {
    assert_eq!(plant_name(" %QL0", true), None);
    assert_eq!(
        plant_name("Main.Command", true),
        Some(PlantName::Variable("Main.Command"))
    );
    assert_eq!(
        plant_name("GVL_IO.lrLevel", false),
        Some(PlantName::Variable("GVL_IO.lrLevel"))
    );
    assert_eq!(
        plant_name("pid:Main.TIC101", false),
        Some(PlantName::Controller("Main.TIC101"))
    );
    assert_eq!(plant_name("pid:Main.TIC101", true), None);
    assert_eq!(plant_name("pid:Main.TIC[1]", false), None);
    assert_eq!(plant_name("Main.Levels[1]", false), None);
    assert_eq!(plant_name("Main. Command", true), None);
    assert_eq!(plant_name("", true), None);
}

/// A `pid:` target names an instance of `Control.PID` or of a block derived from it, whatever its
/// members; an instance of a block named `PID` counts only with the controller's parameter record
/// and state, `ParametersValue` and `StateValue`; and an instance of any other block is none
/// (Specification 46 §13.2). Each answer is worked out from that rule for the blocks and members
/// given. Catches a `PID` without its record or state taken for the Control library's, and the
/// library's own refused for the members that it need not be asked for.
#[test]
fn a_plant_controller_is_the_control_librarys_pid() {
    let controller = |blocks: &[&str], members: &[&str]| {
        is_plant_controller(
            |name| blocks.iter().any(|block| block.eq_ignore_ascii_case(name)),
            |member| members.iter().any(|it| it.eq_ignore_ascii_case(member)),
        )
    };
    assert!(controller(&["Control.PID"], &[]));
    assert!(controller(&["PID"], &["ParametersValue", "StateValue"]));
    assert!(!controller(&["PID"], &["ParametersValue"]));
    assert!(!controller(&["PID"], &["StateValue"]));
    assert!(!controller(
        &["Plant.PID"],
        &["ParametersValue", "StateValue"]
    ));
    assert!(!controller(
        &["LowPass"],
        &["ParametersValue", "StateValue"]
    ));
    assert_eq!(
        PLANT_CONTROLLER_MEMBERS,
        ["HeldMeasurement", "MeasurementHeld"]
    );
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

/// Specification 46 §13.1 and §13.2: a `BOOL` is a plant signal at a variable's path as at an
/// address. A `BOOL` command is read as 0 or 1, the value that IEC 61131-3 gives `BOOL_TO_*`
/// (Tables 24 and 25), as a pump's on/off command is; a `BOOL` target takes 0 as `FALSE` and 1 as
/// `TRUE`, and any other value faults the plant naming the target, which keeps its value. Worked
/// by hand with the static gain, `Main.Running` starting at the opposite of `Main.PumpOn`: gain 1
/// and `Main.PumpOn := TRUE` give 1 in an `LREAL` target and `TRUE` in `Main.Running`, and `FALSE`
/// gives `FALSE`; gain 0.5 and `TRUE` give 0.5, which no `BOOL` holds, so the plant faults naming
/// `Main.Running`, which keeps its `FALSE`. Catches the variable path's refusal of a `BOOL` (`TypeMismatch`, checklist
/// G614), a `BOOL` read as anything but 0 or 1, and a value that a `BOOL` target rounds.
#[test]
fn a_bool_signal_is_read_as_0_or_1_and_written_from_0_or_1_alone() {
    use crate::value::Value;
    let pump = |gain: f64, target: &str| {
        load(&format!(
            "[simulation]\nenabled = true\nplant_step_ms = 100\n\n[[plants]]\nid = \"pump\"\n\
             model = \"static_gain\"\ncommand_sources = [\"Main.PumpOn\"]\n\
             feedback_targets = [\"{target}\"]\n[plants.parameters]\ngain = {gain:?}\n"
        ))
        .expect("a BOOL is a valid command source and feedback target")
    };
    let published = |gain: f64, pump_on: bool, target: &str| {
        let (pump_on, running) = if pump_on {
            ("TRUE", "FALSE")
        } else {
            ("FALSE", "TRUE")
        };
        let source = format!(
            "PROGRAM Main VAR PumpOn : BOOL := {pump_on}; Flow : LREAL := 7.0; \
             Running : BOOL := {running}; END_VAR END_PROGRAM"
        );
        let mut harness = TestHarness::from_source(&source).unwrap();
        let mut system = PlantSystem::new(&pump(gain, target).plant_system);
        system
            .advance(Duration::from_millis(100), harness.runtime())
            .unwrap();
        let published = system.publish(harness.runtime_mut());
        let value = harness
            .runtime()
            .with_program_view(|program| program.value(target));
        (published, value)
    };

    for (gain, pump_on, target, expected) in [
        (1.0, true, "Main.Flow", Value::LReal(1.0)),
        (1.0, true, "Main.Running", Value::Bool(true)),
        (1.0, false, "Main.Running", Value::Bool(false)),
    ] {
        let (published, value) = published(gain, pump_on, target);
        published.unwrap_or_else(|error| panic!("PumpOn {pump_on} into {target}: {error}"));
        assert_eq!(value, Some(expected), "PumpOn {pump_on} into {target}");
    }

    let (published, value) = published(0.5, true, "Main.Running");
    let error = published.expect_err("0.5 is no BOOL");
    assert!(error.to_string().contains("Main.Running"), "{error}");
    assert_eq!(
        value,
        Some(Value::Bool(false)),
        "the target keeps its value"
    );
}
