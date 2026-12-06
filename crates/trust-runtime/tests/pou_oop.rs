use trust_runtime::harness::TestHarness;

#[test]
fn polymorphism() {
    let source = r#"
CLASS BaseDevice
VAR PUBLIC
    base_val : INT := INT#5;
END_VAR
METHOD PUBLIC GetBase : INT
GetBase := base_val;
END_METHOD
END_CLASS

FUNCTION_BLOCK DerivedFromClass EXTENDS BaseDevice
VAR PUBLIC
    delta : INT := INT#2;
END_VAR
METHOD PUBLIC GetBasePlus : INT
GetBasePlus := base_val + delta;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK BaseFb
VAR PUBLIC
    count : INT := INT#10;
END_VAR
METHOD PUBLIC GetCount : INT
GetCount := count;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK DerivedFb EXTENDS BaseFb
VAR PUBLIC
    extra : INT := INT#3;
END_VAR
METHOD PUBLIC OVERRIDE GetCount : INT
GetCount := count + extra;
END_METHOD
METHOD PUBLIC GetSuper : INT
GetSuper := SUPER.GetCount();
END_METHOD
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    fb_class : DerivedFromClass;
    fb_derived : DerivedFb;
    out_base : INT := INT#0;
    out_plus : INT := INT#0;
    out_count : INT := INT#0;
    out_override : INT := INT#0;
    out_super : INT := INT#0;
END_VAR
out_base := fb_class.GetBase();
out_plus := fb_class.GetBasePlus();
out_count := fb_derived.count;
out_override := fb_derived.GetCount();
out_super := fb_derived.GetSuper();
END_PROGRAM
"#;

    let mut harness = TestHarness::from_source(source).unwrap();
    let result = harness.cycle();
    assert!(result.errors.is_empty(), "{:?}", result.errors);
    harness.assert_eq("out_base", 5i16);
    harness.assert_eq("out_plus", 7i16);
    harness.assert_eq("out_count", 10i16);
    harness.assert_eq("out_override", 13i16);
    harness.assert_eq("out_super", 10i16);
}

/// Specification 04: an interface that extends CODESYS's `__SYSTEM.IQueryInterface`, and a block
/// that names it among its interfaces, build and run as without it. Worked by hand: three calls of
/// Toggle through the interface turn the lamp on, off and on again. Catches the build refusing the
/// system interface, or losing the block's own interface beside it.
#[test]
fn an_interface_that_extends_the_system_query_interface_runs() {
    let source = r#"
INTERFACE ILamp EXTENDS __SYSTEM.IQueryInterface
METHOD Toggle : BOOL
END_METHOD
END_INTERFACE

FUNCTION_BLOCK FB_Lamp IMPLEMENTS __SYSTEM.IQueryInterface, ILamp
VAR
    isOn : BOOL;
END_VAR
METHOD PUBLIC Toggle : BOOL
isOn := NOT isOn;
Toggle := isOn;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    lamp : FB_Lamp;
    itf : ILamp;
    first : BOOL;
    second : BOOL;
    third : BOOL;
END_VAR
itf := lamp;
first := itf.Toggle();
second := itf.Toggle();
third := itf.Toggle();
END_PROGRAM
"#;

    let mut harness = TestHarness::from_source(source).unwrap();
    let result = harness.cycle();
    assert!(result.errors.is_empty(), "{:?}", result.errors);
    harness.assert_eq("first", true);
    harness.assert_eq("second", false);
    harness.assert_eq("third", true);
}

/// Specification 04, "Interface Inheritance": a value of an interface that extends two interfaces
/// calls the methods of both bases, converts to each base, and a query from a value of the first base
/// for the second finds the instance (IEC 61131-3 Ed.3 §6.6.6.6, §6.6.6.5.1, §6.6.6.7). Worked by
/// hand: the count starts at 0; Add(5) through ICounter makes 5; Add(2) through the ICount variable
/// makes 7; Total reads 7; Reset through ICounter returns 7 and clears the count; Reset through the
/// IReset variable returns 0; Add(4) makes 4; `__QUERYINTERFACE` from ICount for IReset is TRUE,
/// and Reset through the queried value returns 4. Catches the second base lost: its method missing
/// from the derived interface, no class answering a call or a query through it.
#[test]
fn an_interface_that_extends_two_interfaces_calls_and_converts_to_both() {
    let source = r#"
INTERFACE ICount
METHOD Add : INT
VAR_INPUT
    amount : INT;
END_VAR
END_METHOD
END_INTERFACE

INTERFACE IReset
METHOD Reset : INT
END_METHOD
END_INTERFACE

INTERFACE ICounter EXTENDS ICount, IReset
METHOD Total : INT
END_METHOD
END_INTERFACE

FUNCTION_BLOCK FB_Counter IMPLEMENTS ICounter
VAR
    count : INT;
END_VAR
METHOD PUBLIC Add : INT
VAR_INPUT
    amount : INT;
END_VAR
count := count + amount;
Add := count;
END_METHOD
METHOD PUBLIC Reset : INT
Reset := count;
count := 0;
END_METHOD
METHOD PUBLIC Total : INT
Total := count;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    counter : FB_Counter;
    itf : ICounter;
    adder : ICount;
    resetter : IReset;
    queried : IReset;
    after_add : INT;
    through_first : INT;
    total : INT;
    reset_from : INT;
    through_second : INT;
    after_reset : INT;
    found : BOOL;
    queried_reset : INT;
END_VAR
itf := counter;
after_add := itf.Add(amount := 5);
adder := itf;
through_first := adder.Add(amount := 2);
resetter := itf;
total := itf.Total();
reset_from := itf.Reset();
through_second := resetter.Reset();
after_reset := itf.Add(amount := 4);
found := __QUERYINTERFACE(adder, queried);
IF found THEN
    queried_reset := queried.Reset();
END_IF
END_PROGRAM
"#;

    let mut harness = TestHarness::from_source(source).unwrap();
    let result = harness.cycle();
    assert!(result.errors.is_empty(), "{:?}", result.errors);
    harness.assert_eq("after_add", 5i16);
    harness.assert_eq("through_first", 7i16);
    harness.assert_eq("total", 7i16);
    harness.assert_eq("reset_from", 7i16);
    harness.assert_eq("through_second", 0i16);
    harness.assert_eq("after_reset", 4i16);
    harness.assert_eq("found", true);
    harness.assert_eq("queried_reset", 4i16);
}

/// IEC 61131-3 Edition 3, 6.6.5.3: a derived function block inherits its base's input and output
/// variables, so a call of the derived block binds them like its own (specification 04).
#[test]
fn a_derived_function_block_call_binds_inherited_inputs_and_outputs() {
    let source = r#"
FUNCTION_BLOCK Base
VAR_INPUT
    Gain : INT := 1;
END_VAR
VAR_OUTPUT
    Result : INT;
END_VAR
METHOD PROTECTED Apply
VAR_INPUT
    Input : INT;
END_VAR
    Result := Input * Gain;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK Scaled EXTENDS Base
VAR_INPUT
    Value : INT;
END_VAR
    Apply(Input := Value);
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    Block : Scaled;
    Named : INT;
    Formal : INT;
END_VAR
    Block(Value := 7, Gain := 3, Result => Formal);
    Named := Block.Result;
END_PROGRAM
"#;
    let harness = TestHarness::from_source(source);
    assert!(
        harness.is_ok(),
        "inherited inputs and outputs are parameters of the derived block: {:?}",
        harness.as_ref().err()
    );
    let mut harness = harness.expect("compiled");
    harness.cycle();
    harness.assert_eq("Named", 21i16);
    harness.assert_eq("Formal", 21i16);
}

/// Specification 04: a method's `VAR_INST` variable lives in the instance, one per instance and
/// method, starts at its initial value and keeps its value between calls and cycles; CODESYS's
/// example method returns the input of the call before. Worked by hand: in cycle 1, `a` answers its
/// starting 42, then 5, then 7; `b`, another instance, answers its own 42. In cycle 2, `a` answers 1,
/// the input of its last call in cycle 1, and `b` answers 9. Catches the variable started again at
/// each call (42 each time), shared by the instances (`b` would answer 7), or started again each
/// cycle.
#[test]
fn a_var_inst_variable_is_kept_per_instance_between_calls() {
    let source = r#"
FUNCTION_BLOCK FB_Memory
METHOD PUBLIC Remember : INT
VAR_INPUT
    value : INT;
END_VAR
VAR_INST
    previous : INT := 42;
END_VAR
Remember := previous;
previous := value;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    a : FB_Memory;
    b : FB_Memory;
    a1 : INT;
    a2 : INT;
    b1 : INT;
    a3 : INT;
END_VAR
a1 := a.Remember(5);
a2 := a.Remember(7);
b1 := b.Remember(9);
a3 := a.Remember(1);
END_PROGRAM
"#;

    let mut harness = TestHarness::from_source(source).unwrap();
    for (a1, a2, b1, a3) in [(42i16, 5i16, 42i16, 7i16), (1, 5, 9, 7)] {
        let result = harness.cycle();
        assert!(result.errors.is_empty(), "{:?}", result.errors);
        harness.assert_eq("a1", a1);
        harness.assert_eq("a2", a2);
        harness.assert_eq("b1", b1);
        harness.assert_eq("a3", a3);
    }
}

/// A function block may extend a base declared in a namespace; its body calls the base's methods
/// and its callers bind the inherited parameters (IEC 61131-3 Edition 3, 6.6.5.3, Tables 64–66).
#[test]
fn a_function_block_extends_a_base_in_a_namespace() {
    let library = r#"
NAMESPACE Lib
FUNCTION_BLOCK Base
VAR_INPUT
    Gain : INT := 1;
END_VAR
VAR_OUTPUT
    Result : INT;
END_VAR
METHOD PROTECTED Apply
VAR_INPUT
    Input : INT;
END_VAR
    Result := Input * Gain;
END_METHOD
END_FUNCTION_BLOCK
END_NAMESPACE
"#;
    let program = r#"
FUNCTION_BLOCK Scaled EXTENDS Lib.Base
VAR_INPUT
    Value : INT;
END_VAR
    Apply(Input := Value);
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    Block : Scaled;
    Out : INT;
END_VAR
    Block(Value := 7, Gain := 3);
    Out := Block.Result;
END_PROGRAM
"#;
    let mut harness = TestHarness::from_sources(&[library, program]).expect("compiled");
    let result = harness.cycle();
    assert!(
        result.errors.is_empty(),
        "the scan runs: {:?}",
        result.errors
    );
    harness.assert_eq("Out", 21i16);
}

/// IEC 61131-3 Edition 3, 6.6.5.3 (Tables 48 and 64–66): a function block that extends a base
/// declared in a namespace holds the base's variables, so its method writes an inherited variable
/// and the program reads it through the instance. Two calls of `Start`: `Running` is TRUE and
/// `Starts` is 2. Catches a derived instance laid out without its base, whose method cannot name
/// `Running`, and a base's variable that the derived instance holds twice.
#[test]
fn a_method_writes_a_variable_inherited_from_a_base_in_a_namespace() {
    let library = r#"
NAMESPACE Lib
FUNCTION_BLOCK Device
VAR_OUTPUT
    Running : BOOL;
    Starts : DINT;
END_VAR
END_FUNCTION_BLOCK
END_NAMESPACE
"#;
    let program = r#"
FUNCTION_BLOCK Pump EXTENDS Lib.Device
METHOD PUBLIC Start
    Running := TRUE;
    Starts := Starts + 1;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    Feed : Pump;
    IsRunning : BOOL;
    Count : DINT;
END_VAR
    Feed.Start();
    IsRunning := Feed.Running;
    Count := Feed.Starts;
END_PROGRAM
"#;
    let mut harness = TestHarness::from_sources(&[library, program]).expect("compiled");
    for _ in 0..2 {
        let result = harness.cycle();
        assert!(
            result.errors.is_empty(),
            "the scan runs: {:?}",
            result.errors
        );
    }
    harness.assert_eq("IsRunning", true);
    harness.assert_eq("Count", 2i32);
}

/// Specification 04: CODESYS's `THIS^` and `SUPER^` are `THIS` and `SUPER` under every profile.
/// Worked by hand: `fb.Advance()` runs the base's Advance through `SUPER^` (n = 1), adds 10 through
/// `THIS^` (n = 11) and copies it (m = 11); `fb()` runs the derived body, whose `SUPER^()` runs the
/// base's body once (bodyRuns = 1). Catches `SUPER^.Advance()` dispatched to the derived method (it
/// would recurse), and `SUPER^()` refused or run as anything but the base's body.
#[test]
fn this_and_super_with_a_caret_run_as_this_and_super() {
    let source = r#"
FUNCTION_BLOCK FB_Base
VAR_OUTPUT
    n : INT;
    bodyRuns : INT;
END_VAR
bodyRuns := bodyRuns + 1;
METHOD PUBLIC Advance
n := n + 1;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Derived EXTENDS FB_Base
VAR_OUTPUT
    m : INT;
END_VAR
SUPER^();
METHOD PUBLIC OVERRIDE Advance
SUPER^.Advance();
THIS^.n := THIS^.n + 10;
m := THIS^.n;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    fb : FB_Derived;
    n : INT;
    m : INT;
    runs : INT;
END_VAR
fb.Advance();
fb();
n := fb.n;
m := fb.m;
runs := fb.bodyRuns;
END_PROGRAM
"#;

    let mut harness = TestHarness::from_source(source).unwrap();
    let result = harness.cycle();
    assert!(result.errors.is_empty(), "{:?}", result.errors);
    harness.assert_eq("n", 11i16);
    harness.assert_eq("m", 11i16);
    harness.assert_eq("runs", 1i16);
}

#[path = "pou_oop/abstract_methods.rs"]
mod abstract_methods;

#[path = "pou_oop/instance_copies.rs"]
mod instance_copies;

#[path = "pou_oop/namespace_bodies.rs"]
mod namespace_bodies;
