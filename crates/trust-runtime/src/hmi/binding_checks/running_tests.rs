//! Specification 39, §16.2 item 2: the runtime checks a bundle against the program it runs, by
//! its image's tables, with the rules the editor checks it by against the program's
//! declarations (§7 item 6, §21.2 item 2). One program, compiled to its declarations and built to
//! its image, answers every question alike: what each path names, why it cannot be written, an
//! enumeration's values and whether a block takes a command. The expected values beside the
//! comparison are worked out by hand from the program below.

use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use trust_runtime_core::native::program::AdmittedImage;

use super::*;
use crate::debug::DebugControl;
use crate::harness::{CompileSession, TestHarness};
use crate::hmi::commands::capability::{Argument, MethodCommand};
use crate::hmi::page_files::HmiScalar;

/// Every kind of value, an enumeration without a value 0, a union, an interface's variable, a
/// reference, constants, outputs of a block and of a block it extends, an array of instances and
/// the methods a command calls.
const PROGRAM: &str = r#"
TYPE Modes : (Auto := 10, Manual := 20); END_TYPE
TYPE Speeds : (Off, Low, High); END_TYPE
TYPE Tag : WSTRING[3]; END_TYPE
TYPE Point :
STRUCT
    X : REAL;
    Y : REAL;
END_STRUCT
END_TYPE
TYPE Either :
UNION
    A : INT;
    B : REAL;
END_UNION
END_TYPE

INTERFACE ISetpoint
METHOD SetSetpoint : BOOL
VAR_INPUT
    Value : REAL;
END_VAR
END_METHOD
METHOD SetRange : BOOL
VAR_INPUT
    Low : REAL;
    High : REAL;
    Margin : REAL;
END_VAR
END_METHOD
METHOD SetName : BOOL
VAR_INPUT
    Name : STRING[4];
    Wide : Tag;
END_VAR
END_METHOD
METHOD Follow : BOOL
VAR_INPUT
    Leader : TON;
END_VAR
END_METHOD
METHOD SetMany : BOOL
VAR_INPUT
    Values : ARRAY[*] OF REAL;
END_VAR
END_METHOD
METHOD Measure : REAL
VAR_INPUT
    Leader : TON;
END_VAR
END_METHOD
END_INTERFACE

FUNCTION_BLOCK Pump IMPLEMENTS ISetpoint
VAR_INPUT
    StartCmd : BOOL;
END_VAR
VAR_OUTPUT
    Running : BOOL;
    Speed : REAL;
END_VAR
METHOD PUBLIC SetSetpoint : BOOL
VAR_INPUT
    Value : REAL;
END_VAR
    Speed := Value;
    SetSetpoint := TRUE;
END_METHOD
METHOD PUBLIC SetRange : BOOL
VAR_INPUT
    Low : REAL;
    High : REAL;
    Margin : REAL;
END_VAR
    SetRange := Low + Margin < High;
END_METHOD
METHOD PUBLIC SetName : BOOL
VAR_INPUT
    Name : STRING[4];
    Wide : Tag;
END_VAR
    SetName := LEN(Name) > 0;
END_METHOD
METHOD PUBLIC Follow : BOOL
VAR_INPUT
    Leader : TON;
END_VAR
    Follow := Leader.Q;
END_METHOD
METHOD PUBLIC SetMany : BOOL
VAR_INPUT
    Values : ARRAY[*] OF REAL;
END_VAR
    SetMany := TRUE;
END_METHOD
METHOD PUBLIC Measure : REAL
VAR_INPUT
    Leader : TON;
END_VAR
    Measure := Speed;
END_METHOD
    Running := StartCmd;
END_FUNCTION_BLOCK

FUNCTION_BLOCK BigPump EXTENDS Pump
VAR
    Extra : INT;
END_VAR
END_FUNCTION_BLOCK

VAR_GLOBAL CONSTANT
    Limit : REAL := 5.0;
END_VAR
VAR_GLOBAL
    Shared : REAL;
END_VAR

PROGRAM Main
VAR
    P101 : Pump;
    P102 : BigPump;
    Pumps : ARRAY[1..2] OF Pump;
    Level : REAL;
    Run : BOOL;
    Count : INT;
    Big : LINT;
    Raw : WORD;
    Name : STRING[20];
    Wide : WSTRING;
    Letter : CHAR;
    Delay : TIME;
    Day : DATE;
    Clock : TOD;
    Stamp : DT;
    Mode : Modes;
    FanSpeed : Speeds;
    Where : Point;
    Trace : ARRAY[0..9] OF REAL;
    Percent : INT(0..100);
    Choice : Either;
    Target : ISetpoint;
    Link : REF_TO INT;
END_VAR
VAR CONSTANT
    MaxLevel : REAL := 100.0;
END_VAR
    P101(StartCmd := Run);
    P102(StartCmd := Run);
    Level := Level + Limit + Shared;
END_PROGRAM
"#;

const PATHS: &[&str] = &[
    "Main",
    "Main.P101",
    "Main.P101.StartCmd",
    "Main.P101.Running",
    "Main.P101.Speed",
    "Main.P102",
    "Main.P102.Running",
    "Main.P102.Extra",
    "Main.Pumps",
    "Main.Pumps[1]",
    "Main.Pumps[1].Running",
    "Main.Level",
    "Main.Run",
    "Main.Count",
    "Main.Big",
    "Main.Raw",
    "Main.Name",
    "Main.Wide",
    "Main.Letter",
    "Main.Delay",
    "Main.Day",
    "Main.Clock",
    "Main.Stamp",
    "Main.Mode",
    "Main.FanSpeed",
    "Main.Where",
    "Main.Where.X",
    "Main.Trace",
    "Main.Trace[3]",
    "Main.Percent",
    "Main.Choice",
    "Main.Choice.A",
    "Main.Target",
    "Main.Link",
    "Main.MaxLevel",
    "Limit",
    "Shared",
    "Main.Nothing",
    "Main.P101.Nothing",
    "Nothing",
];

/// The program's image after one scan, as the web server reads it: from the runtime's debug
/// control, here with debugging disabled, the production default.
pub(crate) fn running(source: &str) -> (TestHarness, Arc<AdmittedImage>) {
    let mut harness = TestHarness::from_source(source).expect("the program builds");
    let debug = DebugControl::new().with_enabled_flag(Arc::new(AtomicBool::new(false)));
    harness.runtime_mut().set_debug_control(debug.clone());
    let cycle = harness.cycle();
    assert!(cycle.errors.is_empty(), "{:?}", cycle.errors);
    let image = debug
        .program_image()
        .expect("the image of the program that runs");
    (harness, image)
}

pub(super) fn command(
    instance: &str,
    interface: &str,
    method: &str,
    arguments: &[(&str, Argument)],
) -> MethodCommand {
    MethodCommand {
        interface: interface.into(),
        method: method.into(),
        instance: instance.into(),
        arguments: arguments
            .iter()
            .map(|(name, argument)| ((*name).to_string(), argument.clone()))
            .collect(),
    }
}

pub(super) fn path(text: &str) -> MemberPath {
    MemberPath::parse(text).expect("a path")
}

#[test]
fn the_running_program_answers_every_check_as_its_declarations_do() {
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
    for name in ["Modes", "Speeds", "Point", "Nothing"] {
        let (expected, actual) = (
            compiled.enumeration_values(name),
            running.enumeration_values(name),
        );
        if expected != actual {
            differences.push(format!("values {name}: {expected:?} / {actual:?}"));
        }
    }
    let entered = || Argument::Input { input: true };
    let five = || Argument::Constant(HmiScalar::Number(5.0));
    let fast = || Argument::Constant(HmiScalar::Text("fast".into()));
    let text = |value: &str| Argument::Constant(HmiScalar::Text(value.into()));
    let name =
        |arguments: &[(&str, Argument)]| command("Main.P101", "ISetpoint", "SetName", arguments);
    let set = |instance, arguments: &[(&str, Argument)]| {
        command(instance, "ISetpoint", "SetSetpoint", arguments)
    };
    let commands = [
        set("Main.P101", &[("Value", entered())]),
        set("Main.P101", &[("Value", five())]),
        set("Main.P102", &[("Value", entered())]),
        set("Main.Pumps[2]", &[("Value", entered())]),
        set("Main.P101", &[("Value", fast())]),
        set("Main.P101", &[("Wrong", entered())]),
        command(
            "Main.P101",
            "ISetpoint",
            "SetRange",
            &[("Low", entered()), ("High", five())],
        ),
        command(
            "Main.P101",
            "ISetpoint",
            "SetRange",
            &[("Low", entered()), ("High", entered())],
        ),
        set("Main.Level", &[]),
        set("Main.Nothing", &[]),
        command("Main.P101", "IOther", "SetSetpoint", &[]),
        command("Main.P101", "ISetpoint", "Missing", &[]),
        name(&[("Name", text("pump")), ("Wide", text("abc"))]),
        name(&[("Name", text("toolong"))]),
        name(&[("Name", text("pümp"))]),
        name(&[("Wide", text("abcd"))]),
        command("Main.P101", "ISetpoint", "Follow", &[]),
        command("Main.P101", "ISetpoint", "SetMany", &[]),
    ];
    for command in &commands {
        let at = path(&command.instance);
        let (expected, actual) = (
            compiled.check_command(&at, command),
            running.check_command(&at, command),
        );
        if expected != actual {
            differences.push(format!(
                "command {} {}.{} {:?}: {expected:?} / {actual:?}",
                command.instance, command.interface, command.method, command.arguments
            ));
        }
    }
    assert!(differences.is_empty(), "{differences:#?}");

    // By hand: an enumeration without a value 0 is an enumeration; a union is a structure, which
    // a table shows; an output a block inherits is its base's; a constant global and a program's
    // constant cannot be written.
    match running.named(&path("Main.Mode")) {
        Some(Named::Value(held)) => {
            assert!(held.is(ValueKind::Enumeration));
            assert_eq!(held.enumeration(), Some("Modes"));
        }
        other => panic!("Main.Mode names {other:?}"),
    }
    match running.named(&path("Main.Choice")) {
        Some(Named::Value(held)) => {
            assert!(held.is(ValueKind::Structure));
            assert_eq!(held.type_name(), "Either");
        }
        other => panic!("Main.Choice names {other:?}"),
    }
    assert_eq!(
        running.enumeration_values("Modes"),
        Some(vec![("Auto".into(), 10), ("Manual".into(), 20)])
    );
    assert_eq!(
        running.write_block(&path("Main.P102.Running")).as_deref(),
        Some("is an output of Pump")
    );
    assert_eq!(
        running.write_block(&path("Limit")).as_deref(),
        Some("is a constant")
    );
    assert_eq!(
        running.write_block(&path("Main.MaxLevel")).as_deref(),
        Some("is a constant")
    );
    assert_eq!(running.write_block(&path("Main.Level")), None);
    assert_eq!(
        running.named(&path("Main.P102")),
        Some(Named::Instance("BigPump".into()))
    );
    let check = |index: usize| {
        let command = &commands[index];
        running.check_command(&path(&command.instance), command)
    };
    assert_eq!(check(2), Ok(()), "an instance of a block that extends Pump");
    assert_eq!(check(3), Ok(()), "an instance in an array");
    assert_eq!(check(6), Ok(()), "one entered value and one fixed");
    assert_eq!(
        check(7),
        Err("One visual control supplies one entered value".to_string())
    );
    assert_eq!(
        check(8),
        Err("command target is not a PLC instance".to_string())
    );
    assert_eq!(check(10), Err("Pump does not implement IOther".to_string()));
    assert_eq!(
        check(11),
        Err("ISetpoint has no method Missing".to_string())
    );
    // A fixed text within its input's declared capacity, and texts that are not (§21.2 item 5):
    // STRING[4] holds 4 bytes of UTF-8, so "pümp", whose ü takes two, does not fit, and the alias
    // Tag, WSTRING[3], holds 3 UTF-16 code units. The declarations, which the editor checks,
    // refuse them as the image does (G401).
    assert_eq!(check(12), Ok(()), "texts that fit");
    for (index, refusal) in [
        (
            13,
            "\"Name\" holds at most 4 bytes of UTF-8; the text has 7",
        ),
        (
            14,
            "\"Name\" holds at most 4 bytes of UTF-8; the text has 5",
        ),
        (
            15,
            "\"Wide\" holds at most 3 UTF-16 code units; the text has 4",
        ),
    ] {
        let command = &commands[index];
        let refused = Err(refusal.to_string());
        assert_eq!(
            compiled.check_command(&path(&command.instance), command),
            refused,
            "the declarations"
        );
        assert_eq!(check(index), refused, "the image");
    }
    // A method that takes a function block instance or an `ARRAY[*]` has no tool entry, since its
    // call block cannot hold the caller's variable that such an input names (§21.2 item 5). The
    // declarations refuse it as the image does (G401).
    for index in [16, 17] {
        let command = &commands[index];
        let refused = Err("HMI methods accept only input parameters".to_string());
        assert_eq!(
            compiled.check_command(&path(&command.instance), command),
            refused,
            "the declarations, {}",
            command.method
        );
        assert_eq!(check(index), refused, "the image, {}", command.method);
    }
}

/// Specification 39 §21.2 item 5: a command with several faults is refused for the first in the
/// runtime's order, by the declarations, which the editor and `hmi check` read, as by the running
/// program: the method's parameters before its result, then the arguments' names and the one
/// entered value, and last each fixed value's conversion. Worked by hand from `PROGRAM`: `Measure`
/// takes a `TON` and returns REAL; `SetSetpoint` has no input `Wrong`, and "fast" is no REAL;
/// `SetRange` is given two entered values beside `Margin := 'fast'`. Catches an editor that checks
/// the result before the parameters, or converts each fixed value as it names it (until 6 December
/// 2026, checklist G411, the editor and `hmi check` named another first fault than a deployment).
#[test]
fn a_command_with_several_faults_is_refused_for_the_first_in_the_runtimes_order() {
    let declarations = CompileSession::from_source(PROGRAM)
        .declarations()
        .expect("the program compiles");
    let compiled = Program {
        metadata: declarations.metadata(),
        storage: declarations.storage(),
    };
    let (_harness, image) = running(PROGRAM);
    let running = RunningProgram::new(image.image());
    let entered = || Argument::Input { input: true };
    let five = || Argument::Constant(HmiScalar::Number(5.0));
    let fast = || Argument::Constant(HmiScalar::Text("fast".into()));
    for (command, refusal) in [
        (
            command("Main.P101", "ISetpoint", "Measure", &[]),
            "HMI methods accept only input parameters",
        ),
        (
            command(
                "Main.P101",
                "ISetpoint",
                "SetSetpoint",
                &[("Value", fast()), ("Wrong", five())],
            ),
            "SetSetpoint has no argument Wrong",
        ),
        (
            command(
                "Main.P101",
                "ISetpoint",
                "SetRange",
                &[("High", entered()), ("Low", entered()), ("Margin", fast())],
            ),
            "One visual control supplies one entered value",
        ),
    ] {
        let at = path(&command.instance);
        let refused = Err(refusal.to_string());
        assert_eq!(
            compiled.check_command(&at, &command),
            refused,
            "the declarations, {}",
            command.method
        );
        assert_eq!(
            running.check_command(&at, &command),
            refused,
            "the image, {}",
            command.method
        );
    }
}

/// A block with in-outs, one it extends, and instances of both, one in an array, called with the
/// variables the in-outs refer to.
const IN_OUTS: &str = r#"
TYPE Point :
STRUCT
    X : REAL;
    Y : REAL;
END_STRUCT
END_TYPE

FUNCTION_BLOCK Valve
VAR_IN_OUT
    Demand : REAL;
    Feed : Point;
END_VAR
VAR
    Open : BOOL;
END_VAR
    Open := Demand > Feed.X;
END_FUNCTION_BLOCK

FUNCTION_BLOCK BigValve EXTENDS Valve
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    V1 : Valve;
    V2 : BigValve;
    Valves : ARRAY[1..2] OF Valve;
    Level : REAL;
    Where : Point;
END_VAR
    V1(Demand := Level, Feed := Where);
    V2(Demand := Level, Feed := Where);
END_PROGRAM
"#;

/// Specification 39 §7 item 2 (checklist G469): a path names no in-out of an instance, which
/// refers to the variable that the instance's call passes, nor a part of one: in an instance of
/// the block, of a block that extends it and in an array's element. The program's declarations,
/// which `trust-runtime hmi check` reads, and its image, which deployment reads, both name nothing
/// there, so the binding check refuses a binding to one in the same words ("is not a variable of
/// the program"). The block's own variable and the variables the call passes are named. Catches
/// the declarations naming `Main.V1.Demand` as the `REAL` it is declared as while the image named
/// it a reference (`REF`), so that `hmi check` took a page that deployment refused.
#[test]
fn a_path_names_no_in_out_in_the_declarations_or_the_image() {
    let declarations = CompileSession::from_source(IN_OUTS)
        .declarations()
        .expect("the program compiles");
    let compiled = Program {
        metadata: declarations.metadata(),
        storage: declarations.storage(),
    };
    let (_harness, image) = running(IN_OUTS);
    let running = RunningProgram::new(image.image());
    let programs: [(&str, &dyn CheckedProgram); 2] =
        [("the declarations", &compiled), ("the image", &running)];
    for (name, program) in programs {
        for nothing in [
            "Main.V1.Demand",
            "Main.V1.Feed",
            "Main.V1.Feed.X",
            "Main.V2.Demand",
            "Main.Valves[2].Feed",
        ] {
            assert_eq!(program.named(&path(nothing)), None, "{name}: {nothing}");
        }
        assert_eq!(
            program.named(&path("Main.V2")),
            Some(Named::Instance("BigValve".into())),
            "{name}"
        );
        for (value, type_name) in [
            ("Main.V1.Open", "BOOL"),
            ("Main.V2.Open", "BOOL"),
            ("Main.Valves[1].Open", "BOOL"),
            ("Main.Level", "REAL"),
            ("Main.Where.X", "REAL"),
        ] {
            match program.named(&path(value)) {
                Some(Named::Value(held)) => {
                    assert_eq!(held.type_name(), type_name, "{name}: {value}")
                }
                other => panic!("{name}: {value} names {other:?}"),
            }
        }
    }
}
