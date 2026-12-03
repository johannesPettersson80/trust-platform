//! Specification 39, §16.2 item 2, with §7.2, §7 item 6 and §21.2 item 5: the running program
//! answers as its declarations do also for a program instance that a configuration names unlike
//! its type, for paths that name nothing, for the constants of a block and of a block that
//! extends it, for an enumeration named in another case, and for commands through an interface
//! that extends another. Each answer is compared with the declarations' and worked out by hand
//! from the program below.

use super::running_tests::{command, path, running};
use super::*;
use crate::harness::CompileSession;
use crate::hmi::commands::capability::Argument;

/// `Plant` is an instance of `Main`. `Pump` implements `ISetpoint` through `IBoost`, which extends
/// it, and `BigPump` extends `Pump`, so its instances have `Pump`'s constant.
const PROGRAM: &str = r#"
TYPE Modes : (Auto := 10, Manual := 20); END_TYPE

INTERFACE ISetpoint
METHOD SetSetpoint : BOOL
VAR_INPUT
    Value : REAL;
END_VAR
END_METHOD
END_INTERFACE

INTERFACE IBoost EXTENDS ISetpoint
METHOD Boost : BOOL
VAR_INPUT
    Amount : REAL;
END_VAR
END_METHOD
END_INTERFACE

FUNCTION_BLOCK Pump IMPLEMENTS IBoost
VAR_OUTPUT
    Speed : REAL;
END_VAR
VAR CONSTANT
    MaxSpeed : REAL := 50.0;
END_VAR
METHOD PUBLIC SetSetpoint : BOOL
VAR_INPUT
    Value : REAL;
END_VAR
    Speed := Value;
    SetSetpoint := TRUE;
END_METHOD
METHOD PUBLIC Boost : BOOL
VAR_INPUT
    Amount : REAL;
END_VAR
    Speed := Speed + Amount;
    Boost := Speed <= MaxSpeed;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK BigPump EXTENDS Pump
VAR
    Extra : INT;
END_VAR
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    P101 : Pump;
    P102 : BigPump;
    Level : REAL;
    Mode : Modes;
    Trace : ARRAY[0..9] OF REAL;
END_VAR
    P101();
    P102();
    Level := Level + 1.0;
END_PROGRAM

CONFIGURATION Cell
RESOURCE Cpu ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM Plant WITH Fast : Main;
END_RESOURCE
END_CONFIGURATION
"#;

const PATHS: &[&str] = &[
    "Plant",
    "Plant.Level",
    "Plant.P101",
    "Plant.P101.MaxSpeed",
    "Plant.P102.MaxSpeed",
    "Plant.Trace[9]",
    "Plant.Trace[10]",
    "Main",
    "Main.Level",
    "Level",
];

#[test]
fn a_configured_instance_answers_by_its_own_name_as_its_declarations_do() {
    let declarations = CompileSession::from_source(PROGRAM)
        .declarations()
        .expect("the program compiles");
    let compiled = Program {
        metadata: declarations.metadata(),
        storage: declarations.storage(),
    };
    let (_harness, image) = running(PROGRAM);
    let running = RunningProgram::new(image.image());
    let mut differences = Vec::new();
    for text in PATHS {
        let at = path(text);
        let (expected, actual) = (compiled.named(&at), running.named(&at));
        if expected != actual {
            differences.push(format!("named {text}: {expected:?} / {actual:?}"));
        }
        let (expected, actual) = (compiled.write_block(&at), running.write_block(&at));
        if expected != actual {
            differences.push(format!("write block {text}: {expected:?} / {actual:?}"));
        }
    }
    for name in ["modes", "MODES"] {
        let (expected, actual) = (
            compiled.enumeration_values(name),
            running.enumeration_values(name),
        );
        if expected != actual {
            differences.push(format!("values {name}: {expected:?} / {actual:?}"));
        }
    }
    let entered = || Argument::Input { input: true };
    let commands = [
        command(
            "Plant.P101",
            "ISetpoint",
            "SetSetpoint",
            &[("Value", entered())],
        ),
        command(
            "Plant.P101",
            "IBoost",
            "SetSetpoint",
            &[("Value", entered())],
        ),
        command("Plant.P101", "IBoost", "Boost", &[("Amount", entered())]),
        command(
            "Plant.P102",
            "ISetpoint",
            "SetSetpoint",
            &[("Value", entered())],
        ),
        command(
            "Main.P101",
            "ISetpoint",
            "SetSetpoint",
            &[("Value", entered())],
        ),
        command("Plant", "ISetpoint", "SetSetpoint", &[("Value", entered())]),
    ];
    for command in &commands {
        let at = path(&command.instance);
        let (expected, actual) = (
            compiled.check_command(&at, command),
            running.check_command(&at, command),
        );
        if expected != actual {
            differences.push(format!(
                "command {} {}.{}: {expected:?} / {actual:?}",
                command.instance, command.interface, command.method
            ));
        }
    }
    assert!(differences.is_empty(), "{differences:#?}");

    // By hand. A configured instance is named by its program's type (IEC 61131-3 §6.8.1, Table 62
    // feature 6a), and the type names no instance; a path's first name is a global or a program instance, never a member (§7.2); an
    // index outside the array's bounds names nothing.
    assert_eq!(
        running.named(&path("Plant")),
        Some(Named::Instance("Main".into()))
    );
    for nothing in ["Main", "Main.Level", "Level", "Plant.Trace[10]"] {
        assert_eq!(running.named(&path(nothing)), None, "{nothing}");
    }
    match running.named(&path("Plant.Trace[9]")) {
        Some(Named::Value(held)) => assert!(held.is(ValueKind::Number), "{held:?}"),
        other => panic!("Plant.Trace[9] names {other:?}"),
    }
    // A block's constant, also one its base declares, cannot be written (§7 item 6).
    for constant in ["Plant.P101.MaxSpeed", "Plant.P102.MaxSpeed"] {
        assert_eq!(
            running.write_block(&path(constant)).as_deref(),
            Some("is a constant"),
            "{constant}"
        );
    }
    assert_eq!(running.write_block(&path("Plant.Level")), None);
    // The case of letters is not significant in identifiers (IEC 61131-3 §6.1.2).
    let modes = Some(vec![("Auto".into(), 10), ("Manual".into(), 20)]);
    assert_eq!(running.enumeration_values("modes"), modes);
    assert_eq!(running.enumeration_values("MODES"), modes);
    // An instance takes a command of an interface that its block implements through one that
    // extends it, also where the extending interface names the method, and through its base
    // (§21.2 item 5; IEC 61131-3 §6.6.6.4). A path that names no instance takes none.
    for command in &commands[..4] {
        assert_eq!(
            running.check_command(&path(&command.instance), command),
            Ok(()),
            "{} {}.{}",
            command.instance,
            command.interface,
            command.method
        );
    }
    assert_eq!(
        running.check_command(&path("Main.P101"), &commands[4]),
        Err("command target is not a PLC instance".to_string())
    );
    // A program implements no interface, and the refusal names its type.
    assert_eq!(
        running.check_command(&path("Plant"), &commands[5]),
        Err("Main does not implement ISetpoint".to_string())
    );
}
