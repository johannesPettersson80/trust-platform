//! How long a reference to a call's own variable holds: from the start of the call to its end, the
//! instances' `FB_init` and `FB_exit` included, and never again, neither in a later call of the same
//! function nor after a restart or an online change (specification 44 §7.3).

use trust_runtime::error::RuntimeError;

use super::*;

/// One scan, which must end with `ReferenceLifetime` (specification 44 §6.5).
fn assert_lifetime_fault(program: &mut Program, image: &str) {
    let error = program
        .scan(Duration::from_millis(10), &mut NoHooks)
        .expect_err("the dereference ends the scan");
    assert_eq!(error, RuntimeError::ReferenceLifetime, "{image}");
    assert_eq!(
        program.last_fault().code,
        FaultCode::ReferenceLifetime as u32,
        "{image}"
    );
}

/// A pointer to a `VAR_TEMP` that the first scan keeps and the second uses.
const KEPT: &str = "
PROGRAM Main
VAR
    kept : POINTER TO DINT;
    before : DINT;
    seen : DINT;
    after : DINT;
END_VAR
VAR_TEMP
    temp : DINT;
END_VAR
before := before + 1;
temp := before * 5;
IF before = 1 THEN
    kept := ADR(temp);
END_IF;
seen := kept^;
after := after + 1;
END_PROGRAM
";

/// Specification 02 §4.4: the pointer names the `temp` of the first scan, which reads 5 through it,
/// and no variable in the second, whose `temp` lies at the same place in memory and holds 10.
/// Catches a pointer that reads the second scan's `temp`, or whatever lies where the first one was.
#[test]
fn a_pointer_kept_to_the_next_scan_names_no_variable() {
    in_both_images(KEPT, "call-kept", Dialect::Iec, |program, image| {
        scan(program, image);
        assert_numbers(program, image, &[("MAIN.SEEN", 5), ("MAIN.AFTER", 1)]);
        assert_lifetime_fault(program, image);
        assert_numbers(
            program,
            image,
            &[("MAIN.BEFORE", 2), ("MAIN.SEEN", 5), ("MAIN.AFTER", 1)],
        );
    });
}

/// A function that keeps the address of its variable in its first call and uses it in its second.
const LATER_CALL: &str = "
FUNCTION Keeps : DINT
VAR_IN_OUT
    kept : POINTER TO DINT;
END_VAR
VAR
    own : DINT := 9;
END_VAR
IF kept = NULL THEN
    kept := ADR(own);
END_IF;
Keeps := kept^;
END_FUNCTION

PROGRAM Main
VAR
    kept : POINTER TO DINT;
    first : DINT;
    second : DINT;
END_VAR
first := Keeps(kept := kept);
second := Keeps(kept := kept);
END_PROGRAM
";

/// Specification 44 §7.3: the second call's `own` is another variable than the first call's, though
/// both lie at the same place in memory. Catches a pointer that a later call of the function makes
/// valid again: `second` would be 9.
#[test]
fn a_later_call_of_the_function_has_other_variables() {
    in_both_images(LATER_CALL, "call-later", Dialect::Iec, |program, image| {
        assert_lifetime_fault(program, image);
        assert_numbers(program, image, &[("MAIN.FIRST", 9), ("MAIN.SECOND", 0)]);
    });
}

/// A function that returns the address of its own variable, which the program writes through.
const RETURNED: &str = "
FUNCTION Dangling : POINTER TO DINT
VAR
    own : DINT := 9;
END_VAR
Dangling := ADR(own);
END_FUNCTION

PROGRAM Main
VAR
    place : POINTER TO DINT;
    before : DINT;
    after : DINT;
END_VAR
place := Dangling();
before := before + 1;
place^ := 1;
after := after + 1;
END_PROGRAM
";

/// Specification 02 §4.4: the function has returned, so its variable is gone and the write is the
/// fault, before it reaches the task's stack. Catches a write into the stack's memory.
#[test]
fn the_address_a_function_returns_of_its_own_variable_names_nothing() {
    in_both_images(RETURNED, "call-returned", Dialect::Iec, |program, image| {
        assert_lifetime_fault(program, image);
        assert_numbers(program, image, &[("MAIN.BEFORE", 1), ("MAIN.AFTER", 0)]);
    });
}

/// A pointer to a `VAR_TEMP` that a variable marked `noinit` keeps through a restart.
const NOINIT: &str = "
PROGRAM Main
VAR
    {attribute 'noinit'}
    kept : POINTER TO DINT;
    {attribute 'noinit'}
    taken : BOOL;
    seen : DINT;
END_VAR
VAR_TEMP
    temp : DINT;
END_VAR
temp := 5;
IF NOT taken THEN
    kept := ADR(temp);
    taken := TRUE;
ELSE
    seen := kept^;
END_IF;
END_PROGRAM
";

/// Specification 44 §7.3: the numbers of the calls go on through a restart, so the first scan after
/// it gives its `temp` another number than the first scan before it gave its own. Catches a count
/// that starts anew: the kept pointer would name the new `temp` and `seen` would be 5.
#[test]
fn a_pointer_kept_through_a_restart_names_no_variable() {
    in_both_images(NOINIT, "call-noinit", Dialect::Iec, |program, image| {
        scan(program, image);
        assert_eq!(
            program.value("MAIN.TAKEN"),
            Some(Value::Bool(true)),
            "{image}"
        );
        program
            .warm_start(Duration::from_millis(20))
            .expect("the warm restart");
        assert_eq!(
            program.value("MAIN.TAKEN"),
            Some(Value::Bool(true)),
            "{image}: noinit keeps the value"
        );
        assert_lifetime_fault(program, image);
        assert_numbers(program, image, &[("MAIN.SEEN", 0)]);
    });
}

/// A program that keeps the address of its `VAR_TEMP` from its first scan and tells whether it is
/// `NULL`; `ADDED` stands for a variable that only the changed program has.
const CHANGE: &str = "
PROGRAM Main
VAR
    kept : POINTER TO DINT;
    is_null : BOOL;
    scans : DINT;ADDED
END_VAR
VAR_TEMP
    temp : DINT;
END_VAR
IF scans = 0 THEN
    kept := ADR(temp);
END_IF;
is_null := kept = NULL;
scans := scans + 1;
END_PROGRAM
";

/// Specification 44 §12.2: no call runs at an online change, so a reference to a call's own variable
/// is `NULL` in the new program, which goes on from the running program's values: `scans` is 2 + 1.
/// Catches a reference carried as if it named a variable in an area, or one the change refuses.
#[test]
fn an_online_change_makes_a_reference_to_a_calls_variable_null() {
    for (hooks, image) in [(true, "debug image"), (false, "release image")] {
        let source = CHANGE.replace("ADDED", "");
        let mut running = started(&source, "call-change-running", Dialect::Iec, hooks);
        scan(&mut running, image);
        scan(&mut running, image);
        assert_eq!(
            running.value("MAIN.IS_NULL"),
            Some(Value::Bool(false)),
            "{image}"
        );
        let source = CHANGE.replace("ADDED", "\n    added : DINT := 1;");
        let mut changed = started(&source, "call-change-new", Dialect::Iec, hooks);
        changed
            .change_from(&mut running, Duration::from_millis(20))
            .expect("the change applies");
        scan(&mut changed, image);
        assert_eq!(
            changed.value("MAIN.IS_NULL"),
            Some(Value::Bool(true)),
            "{image}"
        );
        assert_numbers(&changed, image, &[("MAIN.SCANS", 3), ("MAIN.ADDED", 1)]);
    }
}

/// A function's own instances: one keeps the address of its own variable from `FB_init` on and
/// tells the last value at `FB_exit`; the other adds to the function's output at its `FB_exit`.
const INIT_AND_EXIT: &str = "
VAR_GLOBAL
    at_exit : DINT;
END_VAR

FUNCTION_BLOCK FB_Keeps
VAR
    count : DINT := 3;
    place : POINTER TO DINT;
END_VAR
METHOD FB_init : BOOL
VAR_INPUT
    bInitRetains : BOOL;
    bInCopyCode : BOOL;
END_VAR
place := ADR(count);
END_METHOD
METHOD FB_exit : BOOL
VAR_INPUT
    bInCopyCode : BOOL;
END_VAR
at_exit := place^;
END_METHOD
METHOD PUBLIC Bump : DINT
place^ := place^ + 1;
Bump := count;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK FB_AddsAtExit
VAR_INPUT
    place : POINTER TO DINT;
END_VAR
METHOD FB_exit : BOOL
VAR_INPUT
    bInCopyCode : BOOL;
END_VAR
IF place <> NULL THEN
    place^ := place^ + 100;
END_IF;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION WithInstances : DINT
VAR_OUTPUT
    out : DINT;
END_VAR
VAR
    keeps : FB_Keeps;
    adds : FB_AddsAtExit;
END_VAR
out := 7;
adds(place := ADR(out));
WithInstances := keeps.Bump() * 10;
WithInstances := WithInstances + keeps.Bump();
END_FUNCTION

PROGRAM Main
VAR
    result : DINT;
    out : DINT;
    exited : DINT;
END_VAR
result := WithInstances(out => out);
exited := at_exit;
END_PROGRAM
";

/// Specification 10 §4.8 and 44 §7.3: `FB_init` and `FB_exit` of a function's own instance run
/// inside the function's call, and the function gives its output to the caller after them. In each
/// scan `count` starts at 3 and `Bump` makes it 4 and 5, so the result is 45 and `FB_exit` reads 5;
/// the output is 7 + 100 = 107. Catches an address that `FB_init` takes before the call has its
/// numbers, one that `FB_exit` uses after the call gave them up, and an output copied to the caller
/// before the exits.
#[test]
fn an_address_holds_from_fb_init_to_fb_exit() {
    in_both_images(
        INIT_AND_EXIT,
        "call-init-exit",
        Dialect::Codesys,
        |program, image| {
            for _ in 0..2 {
                scan(program, image);
                assert_numbers(
                    program,
                    image,
                    &[("MAIN.RESULT", 45), ("MAIN.EXITED", 5), ("MAIN.OUT", 107)],
                );
            }
        },
    );
}
