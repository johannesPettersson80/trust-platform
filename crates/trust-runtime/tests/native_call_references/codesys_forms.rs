//! The references that CODESYS code takes to a call's own variables beside `ADR` of the variable
//! (specification 44 §7.3): `REF=`, a `REFERENCE TO` input given the variable, and the bytes of an
//! array or a string through a `POINTER TO BYTE` (docs/IEC_DEVIATIONS.md DEV-039).

use super::*;

/// A function that binds references to its own variable and to a block's input, and loops whose
/// body writes the control variable through a reference.
const REFERENCES: &str = "
FUNCTION_BLOCK Doubler
VAR_INPUT
    target : REFERENCE TO DINT;
END_VAR
target := target * 2;
END_FUNCTION_BLOCK

FUNCTION ThroughReferences : DINT
VAR_IN_OUT
    double : Doubler;
END_VAR
VAR
    own : DINT := 5;
    alias : REFERENCE TO DINT;
END_VAR
double(target := own);
alias REF= own;
alias := alias + 1;
ThroughReferences := own;
END_FUNCTION

PROGRAM Main
VAR
    double : Doubler;
    result : DINT;
    i : DINT;
    alias : REFERENCE TO DINT;
    passes : DINT;
END_VAR
result := ThroughReferences(double := double);
alias REF= i;
passes := 0;
FOR i := 1 TO 10 DO
    passes := passes + 1;
    alias := alias + 1;
END_FOR
END_PROGRAM
";

/// Specification 06 §3.1 and 44 §7.3 and §6.6: the block doubles the function's `own` from 5 to 10
/// and `alias` adds 1, so 11; each pass of the loop adds one to `i` through `alias` and the step
/// another, so the passes are those of 1, 3, 5, 7 and 9: 5. Catches the scan's end with
/// `ReferenceLifetime` at the block's call or at `REF=`, a reference that names a copy, and a
/// release image that does not take a use of `alias` for a dereference and counts 10 passes.
#[test]
fn a_reference_to_an_own_variable_reads_and_writes_it() {
    in_both_images(
        REFERENCES,
        "call-references",
        Dialect::Codesys,
        |program, image| {
            scan(program, image);
            assert_numbers(program, image, &[("MAIN.RESULT", 11), ("MAIN.PASSES", 5)]);
        },
    );
}

/// `Fill` writes the letters from `A` through a pointer to bytes: to a function's own string, to
/// its own array of bytes and to its result, which is a string.
const BYTES: &str = "
FUNCTION Fill : INT
VAR_INPUT
    place : POINTER TO BYTE;
    count : INT;
END_VAR
VAR
    i : INT;
END_VAR
FOR i := 0 TO count - 1 DO
    place[i] := INT_TO_BYTE(65 + i);
END_FOR
Fill := count;
END_FUNCTION

FUNCTION OwnBytes : STRING[20]
VAR_OUTPUT
    text : STRING[20];
END_VAR
VAR
    own : STRING[20] := 'xxxxxx';
    list : ARRAY[0..3] OF BYTE;
    filled : INT;
END_VAR
filled := Fill(place := ADR(own), count := 3);
filled := Fill(place := ADR(list), count := 4);
own[5] := list[3];
text := own;
OwnBytes := 'yyyy';
filled := Fill(place := ADR(OwnBytes), count := 6);
END_FUNCTION

PROGRAM Main
VAR
    result : STRING[20];
    text : STRING[20];
END_VAR
result := OwnBytes(text => text);
END_PROGRAM
";

/// Specification 44 §7.3: `Fill` writes `ABC` over the first three of the six x, and the byte at 5
/// takes the fourth of the array, `D`, so `ABCxxD`. Six letters over the result's four y extend it:
/// a byte written over the 0 after the text extends the text, so `ABCDEF`. Catches the scan's end
/// with `ReferenceLifetime`, a string whose length the writes do not follow, and a result that the
/// caller gets as it was before the writes.
#[test]
fn the_bytes_of_an_own_string_and_array_are_written_through_a_pointer() {
    in_both_images(BYTES, "call-bytes", Dialect::Codesys, |program, image| {
        scan(program, image);
        for (name, expected) in [("MAIN.TEXT", "ABCxxD"), ("MAIN.RESULT", "ABCDEF")] {
            assert_eq!(
                program.value(name),
                Some(Value::String(expected.into())),
                "{image}: {name}"
            );
        }
    });
}

/// A function binds a reference to an instance of its own without `REF`: under the CODESYS profile
/// an instance assigned to a `REF_TO` of its type binds it (specification 06 §3.1).
const BOUND_INSTANCE: &str = "
FUNCTION_BLOCK Counter
VAR_INPUT
    amount : DINT;
END_VAR
VAR_OUTPUT
    total : DINT;
END_VAR
total := total + amount;
END_FUNCTION_BLOCK

FUNCTION CountTwice : DINT
VAR_INPUT
    amount : DINT;
END_VAR
VAR
    own : Counter;
    named : REF_TO Counter;
END_VAR
named := own;
named^(amount := amount);
named^(amount := amount + 1);
CountTwice := own.total;
END_FUNCTION

PROGRAM Main
VAR
    result : DINT;
END_VAR
result := CountTwice(amount := 3);
END_PROGRAM
";

/// Specification 06 §3.1 and 44 §7.3: the calls through the reference add 3 and 4 to the function's
/// own counter, so its total is 7, and 7 again in the next scan, whose call has a counter of its
/// own. The assignment alone refers to `own` here. Catches the scan's end with `ReferenceLifetime`
/// at the assignment in a release image, and a reference that names a copy, which leaves 0.
#[test]
fn a_reference_takes_an_instance_of_the_calls_own() {
    in_both_images(
        BOUND_INSTANCE,
        "call-instance-bound",
        Dialect::Codesys,
        |program, image| {
            for _ in 0..2 {
                scan(program, image);
                assert_numbers(program, image, &[("MAIN.RESULT", 7)]);
            }
        },
    );
}
