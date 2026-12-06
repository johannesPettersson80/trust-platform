//! Under the CODESYS profile a `REFERENCE TO` input given a variable binds to it (specification 06
//! §3.1, docs/IEC_DEVIATIONS.md DEV-031): CODESYS's `fbDoIt(riInput := iValue)` is the reference
//! form of `fbDoIt_1(piInput := ADR(iValue))`, and a value assigned to the input in its POU writes
//! the variable it names (specification 02 §4.4).

use super::*;

/// CODESYS's example of a reference input, `fbDoIt(riInput := iValue)`, with a block that adds 2
/// through its input, called again without the input; a function that does the same and returns
/// what its input names; blocks given a member, an element and a reference; a block that inherits
/// the input; a method's input; and a program's input, the program called by its name.
const BINDING: &str = r#"
FUNCTION_BLOCK FB_DoIt
VAR_INPUT
    riInput : REFERENCE TO INT;
END_VAR
riInput := riInput + 2;
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_More EXTENDS FB_DoIt
riInput := riInput + 3;
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_Methods
METHOD PUBLIC AddFour
VAR_INPUT
    target : REFERENCE TO INT;
END_VAR
target := target + 4;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM Adder
VAR_INPUT
    rs : REFERENCE TO INT;
END_VAR
IF __ISVALIDREF(rs) THEN
    rs := rs + 5;
END_IF;
END_PROGRAM

FUNCTION AddTwo : INT
VAR_INPUT
    r : REFERENCE TO INT;
END_VAR
r := r + 2;
AddTwo := r;
END_FUNCTION

TYPE Pair : STRUCT
    a : INT;
    b : INT;
END_STRUCT;
END_TYPE

PROGRAM Main
VAR
    fb : FB_DoIt;
    iValue : INT := 40;
    afterFirst : INT;
    afterSecond : INT;
    jValue : INT := 40;
    returned : INT;
    pair : Pair := (a := 1, b := 10);
    pairFb : FB_DoIt;
    pairA : INT;
    pairB : INT;
    values : ARRAY[1..2] OF INT := [100, 200];
    elementFb : FB_DoIt;
    first : INT;
    second : INT;
    kValue : INT := 7;
    other : REFERENCE TO INT;
    referenceFb : FB_DoIt;
    more : FB_More;
    mValue : INT := 40;
    methods : FB_Methods;
    hValue : INT := 40;
    sValue : INT := 40;
    seen : INT;
END_VAR
fb(riInput := iValue);
afterFirst := iValue;
fb();
afterSecond := iValue;
returned := AddTwo(jValue);
pairFb(riInput := pair.b);
pairA := pair.a;
pairB := pair.b;
elementFb(riInput := values[2]);
first := values[1];
second := values[2];
other REF= kValue;
referenceFb(riInput := other);
more(riInput := mValue);
methods.AddFour(hValue);
Adder(rs := sValue);
seen := sValue;
END_PROGRAM
"#;

// Worked by hand, in one cycle: the call binds `riInput` to `iValue` and the body adds 2 through
// it, 40 to 42; the call without the input keeps the binding and adds 2 again, 44. `AddTwo` adds 2
// to `jValue`, 40 to 42, and returns the 42 its input names. The member `pair.b` goes from 10 to 12
// and `pair.a` stays 1; the element `values[2]` from 200 to 202 and `values[1]` stays 100. The
// reference `other` names `kValue`, so the input names it too: 7 to 9. `FB_More`'s body adds 3
// through the input it inherits, 40 to 43, and the method adds 4 to `hValue`, 40 to 44. The program
// `Adder` adds 5 through its input when it names a variable: Main's call takes `sValue` from 40 to
// 45, read into `seen` at once, whether the cycle runs `Adder` itself before Main (its input names
// nothing yet) or after (it adds 5 again, to `sValue` alone). Catches the argument written through
// the input's unbound reference (a null reference at the first call, as before G471c), the
// function's and the method's input refused ("a value that is no reference"), an inherited or a
// program's input not bound, and a binding to a copy of the argument (the caller's variables would
// keep their first values).
#[test]
fn a_reference_to_input_binds_the_variable_its_call_gives() {
    let session =
        CompileSession::from_source(BINDING).with_conversion_profile(ConversionProfile::Codesys);
    let mut harness = TestHarness::from_session(session).expect("the CODESYS profile builds it");
    let cycle = harness.cycle();
    assert!(cycle.errors.is_empty(), "{:?}", cycle.errors);
    for (name, value) in [
        ("afterFirst", 42),
        ("afterSecond", 44),
        ("iValue", 44),
        ("jValue", 42),
        ("returned", 42),
        ("pairA", 1),
        ("pairB", 12),
        ("first", 100),
        ("second", 202),
        ("kValue", 9),
        ("mValue", 43),
        ("hValue", 44),
        ("seen", 45),
    ] {
        assert_eq!(harness.get_output(name), Some(Value::Int(value)), "{name}");
    }
}

// Specification 02 §4.4: the IEC rules keep an input read-only in its POU, so the block's
// assignment to its reference input is refused. Catches the CODESYS rules applied under the IEC
// profile.
#[test]
fn the_iec_rules_refuse_a_value_assigned_to_a_reference_input() {
    let Err(error) = TestHarness::from_session(CompileSession::from_source(BINDING)) else {
        panic!("the IEC rules refuse the assignment to the input");
    };
    let text = error.to_string();
    assert!(
        text.contains("cannot assign to input parameter 'riInput'"),
        "{text}"
    );
}

// Specification 06 §3.1 and 02 §4.4: a `REF_TO` input binds nothing at the call. It takes
// `REF(z)`, and a value its block assigns to it is written through it; a variable given to it is
// taken as an assignment takes it, so its value is written through the reference the input holds.
// Worked by hand: the first call binds `p` to `z` and the body adds 1, 0 to 1; the second call
// writes `w`'s 8 into `z` through `p` and the body adds 1, 9; `w` stays 8. Catches the block's
// assignment refused as an assignment to its input (as before G471c), a value stored into the
// input itself, and the binding of a `REFERENCE TO` applied to `REF_TO` (`w` would become 9 and
// `z` stay 1).
#[test]
fn a_ref_to_input_takes_its_argument_as_an_assignment_does() {
    let session = CompileSession::from_source(
        r#"
FUNCTION_BLOCK FB_Pointed
VAR_INPUT
    p : REF_TO INT;
END_VAR
p := p + 1;
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    z : INT;
    w : INT := 8;
    fb : FB_Pointed;
END_VAR
fb(p := REF(z));
fb(p := w);
END_PROGRAM
"#,
    )
    .with_conversion_profile(ConversionProfile::Codesys);
    let mut harness = TestHarness::from_session(session).expect("the CODESYS profile builds it");
    let cycle = harness.cycle();
    assert!(cycle.errors.is_empty(), "{:?}", cycle.errors);
    assert_eq!(harness.get_output("z"), Some(Value::Int(9)));
    assert_eq!(harness.get_output("w"), Some(Value::Int(8)));
}
