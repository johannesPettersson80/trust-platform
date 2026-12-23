//! CODESYS's implicit `FB_init` (specification 10 §4.8): when a restart calls it, in which order and with what, in a
//! module of its own so that the CODESYS profile's test program stays below the 1,000 lines of a file.

use trust_runtime::error::RuntimeError;
use trust_runtime::value::Duration;

use super::*;

// Specification 10 §4.8: under the CODESYS profiles a restart calls FB_init of every instance whose
// type declares it, before the first cycle; under the IEC profile nothing calls it. Catches FB_init
// never called (the CODESYS report's A4: the lamp would read FALSE), and called under the IEC
// profile, where a valid program may declare a method of that name.
const FB_INIT_LAMP: &str = r#"
FUNCTION_BLOCK FB_Lamp
VAR_OUTPUT
    initialized : BOOL;
END_VAR
METHOD FB_init : BOOL
VAR_INPUT
    bInitRetains : BOOL;
    bInCopyCode : BOOL;
END_VAR
initialized := TRUE;
FB_init := TRUE;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    lamp : FB_Lamp;
    seen : BOOL;
END_VAR
seen := lamp.initialized;
END_PROGRAM
"#;

#[test]
fn fb_init_runs_before_the_first_cycle_under_the_codesys_profile_only() {
    for (profile, expected) in [
        (ConversionProfile::Codesys, true),
        (ConversionProfile::Iec, false),
    ] {
        let session = CompileSession::from_source(FB_INIT_LAMP).with_conversion_profile(profile);
        let mut harness = TestHarness::from_session(session)
            .unwrap_or_else(|error| panic!("{profile:?}: {error}"));
        let cycle = harness.cycle();
        assert!(cycle.errors.is_empty(), "{profile:?}: {:?}", cycle.errors);
        assert_eq!(
            harness.get_output("seen"),
            Some(Value::Bool(expected)),
            "{profile:?}"
        );
    }
}

// Specification 10 §4.8: the order of the implicit calls and what they are passed. Each FB_init
// writes its digit into `trace`: FB_Leaf 1, FB_Base 2, FB_Derived 3, FB_Kept 4. Worked by hand from
// the declarations: the retained global `kept` (4), then the global `gLeaf` (1); then Main's
// variables in order: `derived` calls its base part (2), its own nested `leaf` (1) and its own
// FB_init (3); each of the two `children`, whose type inherits FB_Base's FB_init and declares none,
// calls it once (2, 2); the four elements of `grid` (1, 1, 1, 1); the leaf in the structure
// `holder` (1); the leaf in `plain`, a block without FB_init (1). So 4121322111111, thirteen calls.
// A cold start passes bInitRetains TRUE to all thirteen, a warm restart FALSE, neither passes
// bInCopyCode TRUE. Catches an instance left out (a retained or a plain global, a nested one, an
// array element, a structure member), an inherited FB_init called twice, a base after its derived
// part or members after their block, and the two flags swapped or fixed.
const FB_INIT_ORDER: &str = r#"
VAR_GLOBAL RETAIN
    kept : FB_Kept;
END_VAR
VAR_GLOBAL
    gLeaf : FB_Leaf;
    trace : LINT;
    calls : INT;
    retaining : INT;
    copying : INT;
END_VAR

FUNCTION Note : BOOL
VAR_INPUT
    digit : LINT;
    retains : BOOL;
    copies : BOOL;
END_VAR
trace := trace * 10 + digit;
calls := calls + 1;
IF retains THEN
    retaining := retaining + 1;
END_IF
IF copies THEN
    copying := copying + 1;
END_IF
Note := TRUE;
END_FUNCTION

FUNCTION_BLOCK FB_Leaf
METHOD FB_init : BOOL
VAR_INPUT
    bInitRetains : BOOL;
    bInCopyCode : BOOL;
END_VAR
FB_init := Note(1, bInitRetains, bInCopyCode);
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Kept
METHOD FB_init : BOOL
VAR_INPUT
    bInitRetains : BOOL;
    bInCopyCode : BOOL;
END_VAR
FB_init := Note(4, bInitRetains, bInCopyCode);
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Base
METHOD FB_init : BOOL
VAR_INPUT
    bInitRetains : BOOL;
    bInCopyCode : BOOL;
END_VAR
FB_init := Note(2, bInitRetains, bInCopyCode);
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Derived EXTENDS FB_Base
VAR
    leaf : FB_Leaf;
END_VAR
METHOD FB_init : BOOL
VAR_INPUT
    bInitRetains : BOOL;
    bInCopyCode : BOOL;
END_VAR
FB_init := Note(3, bInitRetains, bInCopyCode);
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Child EXTENDS FB_Base
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Plain
VAR
    inner : FB_Leaf;
END_VAR
END_FUNCTION_BLOCK

TYPE S_Holder :
STRUCT
    leaf : FB_Leaf;
END_STRUCT
END_TYPE

PROGRAM Main
VAR
    derived : FB_Derived;
    children : ARRAY[1..2] OF FB_Child;
    grid : ARRAY[1..2, 1..2] OF FB_Leaf;
    holder : S_Holder;
    plain : FB_Plain;
    traceSeen : LINT;
    callsSeen : INT;
    retainingSeen : INT;
    copyingSeen : INT;
END_VAR
traceSeen := trace;
callsSeen := calls;
retainingSeen := retaining;
copyingSeen := copying;
END_PROGRAM
"#;

#[test]
fn fb_init_runs_for_every_instance_in_order_with_the_restart_flags() {
    let session = CompileSession::from_source(FB_INIT_ORDER)
        .with_conversion_profile(ConversionProfile::Codesys);
    let mut harness = TestHarness::from_session(session).expect("the CODESYS profile builds it");
    for (restart, retaining) in [("cold", 13), ("warm", 0)] {
        if restart == "warm" {
            harness
                .restart(RestartMode::Warm)
                .expect("the warm restart runs");
        }
        let cycle = harness.cycle();
        assert!(cycle.errors.is_empty(), "{restart}: {:?}", cycle.errors);
        assert_eq!(
            harness.get_output("traceSeen"),
            Some(Value::LInt(4_121_322_111_111)),
            "{restart}"
        );
        assert_eq!(
            harness.get_output("callsSeen"),
            Some(Value::Int(13)),
            "{restart}"
        );
        assert_eq!(
            harness.get_output("retainingSeen"),
            Some(Value::Int(retaining)),
            "{restart}"
        );
        assert_eq!(
            harness.get_output("copyingSeen"),
            Some(Value::Int(0)),
            "{restart}"
        );
    }
}

// Specification 10 §4.8: the inputs of FB_init after the first two take the arguments of the
// instance's declaration, by name or all in order, else their initial value, else their type's default;
// a member's declaration in a function block and a global's declaration give theirs, and a base
// part's FB_init takes the same arguments. Worked by hand from the declarations: `named` gets port
// 3, the default speed 50 and fast TRUE; `positional` port 7, speed 80 and fast FALSE; the
// holder's `inner` port 9; the global `gPort` port 11 and speed 20; `derived`, whose FB_init
// repeats FB_Port's inputs and adds a name code, has its base part set by FB_Port's FB_init to port
// 5 and its own code 42. Catches the arguments ignored (port 0), bound one input too early (to
// bInCopyCode), the default lost, and a base part called without them.
const FB_INIT_ARGUMENTS: &str = r#"
FUNCTION_BLOCK FB_Port
VAR_OUTPUT
    port : INT;
    speed : INT;
    fast : BOOL;
END_VAR
METHOD FB_init : BOOL
VAR_INPUT
    bInitRetains : BOOL;
    bInCopyCode : BOOL;
    iPort : INT;
    nSpeed : INT := 50;
    bFast : BOOL;
END_VAR
port := iPort;
speed := nSpeed;
fast := bFast;
FB_init := TRUE;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Coded EXTENDS FB_Port
VAR_OUTPUT
    code : DINT;
END_VAR
METHOD FB_init : BOOL
VAR_INPUT
    bInitRetains : BOOL;
    bInCopyCode : BOOL;
    iPort : INT;
    nSpeed : INT := 50;
    bFast : BOOL;
    nCode : DINT;
END_VAR
code := nCode;
FB_init := TRUE;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Holder
VAR
    inner : FB_Port(iPort := 9);
END_VAR
END_FUNCTION_BLOCK

VAR_GLOBAL
    gPort : FB_Port(11, 20, FALSE);
END_VAR

PROGRAM Main
VAR
    named : FB_Port(bFast := TRUE, iPort := 3);
    positional : FB_Port(7, 80, FALSE);
    holder : FB_Holder;
    derived : FB_Coded(iPort := 5, nCode := 42);
    s1, s2, s3, s4, s5, s6, s7, s8, s9, s10 : DINT;
END_VAR
s1 := named.port;
s2 := named.speed;
s3 := BOOL_TO_DINT(named.fast);
s4 := positional.port;
s5 := positional.speed;
s6 := BOOL_TO_DINT(positional.fast);
s7 := holder.inner.port;
s8 := gPort.port * 100 + gPort.speed;
s9 := derived.port;
s10 := derived.code;
END_PROGRAM
"#;

#[test]
fn fb_init_takes_the_arguments_of_the_declaration() {
    let harness = codesys_run(FB_INIT_ARGUMENTS, 1);
    let seen: Vec<Value> = (1..=10)
        .map(|index| {
            harness
                .get_output(&format!("s{index}"))
                .unwrap_or(Value::Null)
        })
        .collect();
    assert_eq!(
        seen,
        [3, 50, 1, 7, 80, 0, 9, 1120, 5, 42]
            .into_iter()
            .map(Value::DInt)
            .collect::<Vec<_>>()
    );
}

// Specification 10 §4.8. The hundreds digit records the argument, the tens digit the value
// during FB_init and the units digit the value when the after-init method runs.
const STATIC_CHILD: &str = "
VAR_GLOBAL
    InitTrace : DINT;
    {attribute 'noinit'}
    ExitTrace : DINT;
    ReinitTrace : DINT;
END_VAR

{attribute 'call_after_init'}
FUNCTION_BLOCK FB_Child
VAR_INPUT
    Setting : DINT := 3;
END_VAR
VAR_OUTPUT
    Seen : DINT;
END_VAR
VAR
    Id : DINT;
END_VAR
METHOD FB_init : BOOL
VAR_INPUT
    bInitRetains : BOOL;
    bInCopyCode : BOOL;
    Seed : DINT := 2;
END_VAR
Id := Seed;
InitTrace := InitTrace * 10 + Id;
Seen := Seed * 100 + Setting * 10;
FB_init := TRUE;
END_METHOD
{attribute 'call_after_init'}
METHOD AfterInit
Seen := Seen + Setting;
END_METHOD
METHOD FB_exit : BOOL
VAR_INPUT bInCopyCode : BOOL; END_VAR
ExitTrace := ExitTrace * 10 + Id;
FB_exit := TRUE;
END_METHOD
METHOD FB_reinit : BOOL
ReinitTrace := ReinitTrace * 10 + Id;
FB_reinit := TRUE;
END_METHOD
END_FUNCTION_BLOCK
";

// The ordinary child starts first, then the two methods' children in declaration order.
// The reverse walk skips 5. Dropping the methods leaves just 1 in each trace.
#[test]
fn program_method_statics_start_leave_and_reinitialize_in_order() {
    let source = format!(
        "{STATIC_CHILD}
PROGRAM Main
VAR
    Ordinary : FB_Child(Seed := 1);
    LeftSeen, RightSeen : DINT;
END_VAR
LeftSeen := ReadLeft();
RightSeen := ReadRight();
METHOD ReadLeft : DINT
VAR_STAT
    Child : FB_Child(Seed := 4);
    {{attribute 'no-exit'}}
    Silent : FB_Child(Seed := 5);
    {{attribute 'noinit'}}
    Calls : DINT;
END_VAR
Calls := Calls + 1;
ReadLeft := Child.Seen + Calls;
END_METHOD
METHOD ReadRight : DINT
VAR_STAT
    Child : FB_Child(Seed := 6);
END_VAR
ReadRight := Child.Seen;
END_METHOD
END_PROGRAM
"
    );
    let mut harness = codesys_run(&source, 1);
    assert_eq!(harness.get_output("InitTrace"), Some(Value::DInt(1456)));
    assert_eq!(harness.get_output("LeftSeen"), Some(Value::DInt(434)));
    assert_eq!(harness.get_output("RightSeen"), Some(Value::DInt(633)));
    harness.restart(RestartMode::Warm).expect("warm restart");
    let cycle = harness.cycle();
    assert!(cycle.errors.is_empty(), "{:?}", cycle.errors);
    assert_eq!(harness.get_output("InitTrace"), Some(Value::DInt(1456)));
    assert_eq!(harness.get_output("ExitTrace"), Some(Value::DInt(641)));
    assert_eq!(harness.get_output("LeftSeen"), Some(Value::DInt(435)));
    harness
        .reload_source(&source.replace("Id : DINT;", "Id, Extra : DINT;"))
        .expect("copy the changed children");
    assert_eq!(harness.get_output("ExitTrace"), Some(Value::DInt(641_641)));
    assert_eq!(harness.get_output("ReinitTrace"), Some(Value::DInt(1456)));
}

// Even in a retained holder this child is NON_RETAIN. Its declaration supplies 7 to
// FB_init and sets 9 afterwards. Losing the declaration gives the default seed 2 and
// leaves the exit enabled. Losing the mark on Calls gives 740 again after the restart.
#[test]
fn a_block_method_static_keeps_its_own_declaration_in_a_retained_holder() {
    let source = format!(
        "{STATIC_CHILD}
FUNCTION_BLOCK FB_Holder
METHOD PUBLIC ReadChild : DINT
VAR_STAT NON_RETAIN
    {{attribute 'no-exit'}}
    Child : FB_Child(Seed := 7) := (Setting := 9);
    {{attribute 'noinit'}}
    Calls : DINT;
END_VAR
Calls := Calls + 1;
ReadChild := Child.Seen + Calls;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM Main
VAR RETAIN
    Holder : FB_Holder;
END_VAR
VAR
    Result : DINT;
END_VAR
Result := Holder.ReadChild();
END_PROGRAM
"
    );
    let mut harness = codesys_run(&source, 1);
    assert_eq!(harness.get_output("Result"), Some(Value::DInt(740)));
    harness.restart(RestartMode::Warm).expect("warm restart");
    let cycle = harness.cycle();
    assert!(cycle.errors.is_empty(), "{:?}", cycle.errors);
    assert_eq!(harness.get_output("Result"), Some(Value::DInt(741)));
    assert_eq!(harness.get_output("ExitTrace"), Some(Value::DInt(0)));
}

// A function static starts once as a global. Falling back to the type's defaults loses
// its seed and initializer order, and ignoring no-exit appends 8 at the restart.
#[test]
fn a_function_static_supplies_its_initializer_arguments_and_exit_mark() {
    let source = format!(
        "{STATIC_CHILD}
FUNCTION ReadChild : DINT
VAR_STAT
    {{attribute 'no-exit'}}
    Child : FB_Child(Seed := 8) := (Setting := 4);
END_VAR
ReadChild := Child.Seen;
END_FUNCTION

PROGRAM Main
VAR
    Result : DINT;
END_VAR
Result := ReadChild();
END_PROGRAM
"
    );
    let mut harness = codesys_run(&source, 2);
    assert_eq!(harness.get_output("InitTrace"), Some(Value::DInt(8)));
    assert_eq!(harness.get_output("Result"), Some(Value::DInt(834)));
    harness.restart(RestartMode::Cold).expect("cold restart");
    assert_eq!(harness.get_output("ExitTrace"), Some(Value::DInt(0)));
}

// Specification 44 §6.7: an FB_init input of a type that is no scalar takes the declaration's
// argument, by name or in order, else its default, as an input a call leaves out does (contributor
// issue #419: a bare `fbLogger : FbLogger;` whose FB_init declares a STRING input). Worked by hand:
// `named` passes 'pump' and leaves sLabel to its 'dflt'; `positional` passes 'valve' and
// 'abcdefgh', sLabel's full 8 characters, in order; the bare `bare` and the bare global `gBare`
// take '' (STRING's default) and 'dflt'; `ranged` leaves its structure input to the type's
// initial values, lo 0 and hi 10, so 10. Catches the build refusing such an input, an argument
// dropped or given to another input, and a default ignored.
const FB_INIT_TEXT: &str = r#"
TYPE ST_Range :
STRUCT
    lo : INT;
    hi : INT := 10;
END_STRUCT
END_TYPE

FUNCTION_BLOCK FB_Named
VAR
    title : STRING(20);
    label : STRING(8);
END_VAR
METHOD FB_init : BOOL
VAR_INPUT
    bInitRetains : BOOL;
    bInCopyCode : BOOL;
    sTitle : STRING(20);
    sLabel : STRING(8) := 'dflt';
END_VAR
title := sTitle;
label := sLabel;
FB_init := TRUE;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Ranged
VAR
    span : INT;
END_VAR
METHOD FB_init : BOOL
VAR_INPUT
    bInitRetains : BOOL;
    bInCopyCode : BOOL;
    rRange : ST_Range;
END_VAR
span := rRange.hi - rRange.lo;
FB_init := TRUE;
END_METHOD
END_FUNCTION_BLOCK

VAR_GLOBAL
    gBare : FB_Named;
END_VAR

PROGRAM Main
VAR
    named : FB_Named(sTitle := 'pump');
    positional : FB_Named('valve', 'abcdefgh');
    bare : FB_Named;
    ranged : FB_Ranged;
    t1, t2, t3, t4 : STRING(20);
    l1, l2, l3, l4 : STRING(8);
    span : INT;
END_VAR
t1 := named.title;
l1 := named.label;
t2 := positional.title;
l2 := positional.label;
t3 := bare.title;
l3 := bare.label;
t4 := gBare.title;
l4 := gBare.label;
span := ranged.span;
END_PROGRAM
"#;

#[test]
fn fb_init_takes_an_input_that_is_no_scalar_from_the_declaration_or_its_default() {
    let harness = codesys_run(FB_INIT_TEXT, 1);
    let text = |name: &str| harness.get_output(name).unwrap_or(Value::Null);
    let seen: Vec<Value> = ["t1", "l1", "t2", "l2", "t3", "l3", "t4", "l4"]
        .into_iter()
        .map(text)
        .collect();
    assert_eq!(
        seen,
        ["pump", "dflt", "valve", "abcdefgh", "", "dflt", "", "dflt"]
            .into_iter()
            .map(|text| Value::String(text.into()))
            .collect::<Vec<_>>()
    );
    assert_eq!(text("span"), Value::Int(10));
}

// Specification 44 §6.7: an argument that names a variable is not compiled yet (NX-09), for a
// string input as for a scalar one, so the build refuses it rather than pass something else.
// Catches the variable's name dropped and the input left at its default.
#[test]
fn an_fb_init_argument_that_names_a_variable_is_refused_at_build() {
    let source = r#"
FUNCTION_BLOCK FB_Named
VAR
    title : STRING;
END_VAR
METHOD FB_init : BOOL
VAR_INPUT
    bInitRetains : BOOL;
    bInCopyCode : BOOL;
    sTitle : STRING;
END_VAR
title := sTitle;
FB_init := TRUE;
END_METHOD
END_FUNCTION_BLOCK

VAR_GLOBAL
    gName : STRING := 'pump';
END_VAR

PROGRAM Main
VAR
    named : FB_Named(sTitle := gName);
END_VAR
END_PROGRAM
"#;
    let session =
        CompileSession::from_source(source).with_conversion_profile(ConversionProfile::Codesys);
    let error = TestHarness::from_session(session)
        .err()
        .expect("the build refuses it");
    assert!(
        error
            .to_string()
            .contains("FB_Named.FB_init's input sTitle from the instance's declaration"),
        "{error}"
    );
}

// Specification 34 §10: a restart whose initialization faults leaves the variables and the process images as
// they were, cold and warm. A restart keeps the logical time, so FB_init divides by 0 at each one but the first
// start, at T#0ms. `kept` and `counted` count the scans from their initial values 5 and 0: 2 scans give 7 and 2,
// the restart fails, and the third scan gives 8 and 3; the marker byte keeps the 9 that the program wrote. Catches
// the starting values left in place (checklist G890): a stop would then save them as the retained values.
#[test]
fn a_restart_whose_fb_init_faults_leaves_the_program_as_it_was() {
    let source = r#"
VAR_GLOBAL RETAIN
    kept : INT := 5;
END_VAR

FUNCTION_BLOCK FB_Starts
VAR
    ratio : INT;
END_VAR
METHOD FB_init : BOOL
VAR_INPUT
    bInitRetains : BOOL;
    bInCopyCode : BOOL;
END_VAR
%MB0 := 4;
IF TIME() > T#0ms THEN
    ratio := 10 / ratio;
END_IF;
FB_init := TRUE;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    starts : FB_Starts;
    counted : INT;
    marked : BYTE;
END_VAR
marked := %MB0;
%MB0 := 9;
kept := kept + 1;
counted := counted + 1;
END_PROGRAM
"#;
    for mode in [RestartMode::Cold, RestartMode::Warm] {
        let session =
            CompileSession::from_source(source).with_conversion_profile(ConversionProfile::Codesys);
        let mut harness =
            TestHarness::from_session(session).expect("the CODESYS profile builds it");
        harness.cycle();
        harness.advance_time(Duration::from_millis(10));
        harness.cycle();

        let error = harness.restart(mode).expect_err("FB_init faults");
        assert_eq!(error, RuntimeError::DivisionByZero, "{mode:?}");
        let values =
            |harness: &TestHarness| ["kept", "counted"].map(|name| harness.get_output(name));
        assert_eq!(
            values(&harness),
            [Some(Value::Int(7)), Some(Value::Int(2))],
            "{mode:?}"
        );
        let cycle = harness.cycle();
        assert!(cycle.errors.is_empty(), "{mode:?}: {:?}", cycle.errors);
        assert_eq!(
            values(&harness),
            [Some(Value::Int(8)), Some(Value::Int(3))],
            "{mode:?}"
        );
        assert_eq!(
            harness.get_output("marked"),
            Some(Value::Byte(9)),
            "{mode:?}"
        );
    }
}

/// Specification 44 §8.5: a program starts and restarts on a stack whose end the kernel checks, whatever thread asks
/// for it. `FB_init` calls a function whose array takes 700,000 bytes of the 1 MiB that a computer admits, and the
/// thread that loads and restarts the program has 512 KiB. Worked by hand: `Fill` gives 87,499 + 174,999 = 262,498,
/// and the retained count of the starts is 1 after the load, 2 after the warm restart, 1 after the cold one and 2
/// after the warm restart of a stepped scan. Catches a start on the caller's own stack, which ends the whole process
/// when it is too small.
#[test]
fn a_program_starts_and_restarts_whatever_stack_its_caller_has() {
    use trust_runtime::harness::SourceFile;
    use trust_runtime::native::{build_with_language, Options, Target, Toolchain};
    use trust_runtime::runtime_core::native::image::Image;
    use trust_runtime::scheduler::StepRequest;
    use trust_runtime::CompiledRuntime;

    let source = "
VAR_GLOBAL RETAIN
    Started : DINT;
END_VAR
FUNCTION Fill : DINT
VAR_INPUT
    Last : DINT;
END_VAR
VAR
    Values : ARRAY[0..174999] OF DINT;
    Index : DINT;
END_VAR
FOR Index := 0 TO Last DO
    Values[Index] := Index;
END_FOR
Fill := Values[Last / DINT#2] + Values[Last];
END_FUNCTION
FUNCTION_BLOCK FB_Starts
VAR_OUTPUT
    Sum : DINT;
END_VAR
METHOD FB_init : BOOL
VAR_INPUT
    bInitRetains : BOOL;
    bInCopyCode : BOOL;
END_VAR
Started := Started + DINT#1;
Sum := Fill(Last := DINT#174999);
FB_init := TRUE;
END_METHOD
END_FUNCTION_BLOCK
PROGRAM Main
VAR
    Starts : FB_Starts;
END_VAR
END_PROGRAM
";
    let work = trust_test_support::unique_temp_path("trust-start-stack");
    let built = build_with_language(
        &[SourceFile::new(source)],
        &[],
        &Options {
            target: Target::this_cpu().expect("a computer target"),
            hooks: false,
        },
        trust_hir::Dialect::Codesys,
        &Toolchain::find().expect("TRUST_TOOLCHAIN names the toolchain"),
        &work,
    )
    .expect("the program compiles");
    let _ = std::fs::remove_dir_all(&work);
    let image = Image::parse(&built.image).expect("the image reads");
    assert!(image.memory_figure().stack > 700_000);

    let caller = std::thread::Builder::new().stack_size(512 << 10);
    let caller = caller.spawn(move || {
        let read = |runtime: &CompiledRuntime| {
            ["Started", "Main.Starts.Sum"].map(|name| runtime.read_variable(name))
        };
        let mut runtime = CompiledRuntime::load(built.image, "R").expect("the program starts");
        let mut seen = vec![read(&runtime)];
        for mode in [RestartMode::Warm, RestartMode::Cold] {
            runtime.restart(mode).expect("the program restarts");
            seen.push(read(&runtime));
        }
        let step = StepRequest {
            time: Duration::ZERO,
            restart: Some(RestartMode::Warm),
            inputs: Vec::new(),
            direct_inputs: Vec::new(),
            watch: Vec::new(),
            watch_direct: Vec::new(),
            run: None,
            io: false,
        };
        let stepped = runtime.step(&step, Duration::ZERO).expect("the step runs");
        assert_eq!(stepped.error, None);
        seen.push(read(&runtime));
        seen
    });
    let seen = caller.expect("the thread starts").join();
    let expected =
        [1, 2, 1, 2].map(|started| [started, 262_498].map(|value| Ok(Value::DInt(value))));
    assert_eq!(seen.expect("the thread returns"), expected);
}
