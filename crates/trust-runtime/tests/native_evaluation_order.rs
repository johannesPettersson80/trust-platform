//! The order in which a compiled statement reads its variables (specification 05 §3, rule 3; IEC
//! 61131-3 §7.3.2: "the leftmost operand shall be evaluated first"; specification 06 §3.1): an
//! operand, an input and the variable of an output are what they were where the statement names
//! them, whatever a later call of the statement writes.
//!
//! Each program runs as a debug image and as a release image. The tests need the toolchain of
//! specification 44 §4.6 at `TRUST_TOOLCHAIN`.

use trust_hir::Dialect;
use trust_runtime::harness::SourceFile;
use trust_runtime::native::{
    build_with_language, load, Device, HostCode, NativeProgram, NoHooks, Options, Target, Toolchain,
};
use trust_runtime::value::{Duration, Value};

type Program = NativeProgram<'static, HostCode>;

/// `source` built for this computer under the rules of `dialect`, loaded, started and run for one
/// scan, which must not fault: a debug image with `hooks`, a release image without.
fn after_one_scan(source: &str, name: &str, dialect: Dialect, hooks: bool) -> Program {
    let toolchain =
        Toolchain::find().expect("TRUST_TOOLCHAIN names the toolchain of specification 44 §4.6");
    let target = Target::this_cpu().expect("a computer target");
    let work = trust_test_support::unique_temp_path(&format!("trust-order-{name}-{hooks}"));
    let built = build_with_language(
        &[SourceFile::new(source)],
        &[],
        &Options { target, hooks },
        dialect,
        &toolchain,
        &work,
    )
    .unwrap_or_else(|error| panic!("{name} builds: {error}"));
    let _ = std::fs::remove_dir_all(&work);
    let device = Device {
        target,
        program_memory: 1 << 20,
        task_stack: 1 << 20,
        max_statements: 10_000,
        trusted_keys: &[],
    };
    let image: &'static [u8] = Box::leak(built.image.into_boxed_slice());
    let mut program = load(image, &device).expect("the image loads");
    program.cold_start(Duration::ZERO).expect("the cold start");
    program
        .scan(Duration::from_millis(10), &mut NoHooks)
        .unwrap_or_else(|error| panic!("{name}, hooks {hooks}: the scan runs: {error}"));
    program
}

/// Runs `source` for one scan in both images and checks the `DINT` variables of `MAIN` against
/// `expected`.
fn assert_after_one_scan(source: &str, name: &str, dialect: Dialect, expected: &[(&str, i32)]) {
    for (hooks, image) in [(true, "debug image"), (false, "release image")] {
        let program = after_one_scan(source, name, dialect, hooks);
        for (variable, value) in expected {
            match program.value(&format!("MAIN.{variable}")) {
                Some(Value::DInt(found)) => {
                    assert_eq!(found, *value, "{image}: {variable}");
                }
                other => panic!("{image}: {variable} is {other:?}"),
            }
        }
    }
}

/// `Change` writes `value` to its in-out and gives `gives`; `ClearMask` and `ClearReal` do so for a
/// bit string and a real.
const CHANGES: &str = "
FUNCTION Change : DINT
VAR_IN_OUT
    changed : DINT;
END_VAR
VAR_INPUT
    value : DINT;
    gives : DINT;
END_VAR
changed := value;
Change := gives;
END_FUNCTION

FUNCTION ClearMask : DWORD
VAR_IN_OUT
    changed : DWORD;
END_VAR
changed := 16#00;
ClearMask := 16#0F;
END_FUNCTION

FUNCTION ClearReal : REAL
VAR_IN_OUT
    changed : REAL;
END_VAR
changed := 0.0;
ClearReal := 1.0;
END_FUNCTION
";

/// The left operand keeps the value it had before the right operand's call changed its variable:
/// `x` is 2, the call writes 5 and gives 1, so the sum is 2 + 1 = 3. The other operators, the
/// comparison and the bit string likewise. An operand after the call reads what the call wrote: 2 *
/// 3 = 6. Catches a left operand that is read after the call: 6 for the sum, 4, 15, 0, 2, 0 and 1
/// for the others.
#[test]
fn a_left_operand_keeps_its_value_when_the_right_one_changes_the_variable() {
    let source = format!(
        "{CHANGES}
PROGRAM Main
VAR
    x : DINT;
    mask : DWORD := 16#FF;
    a : REAL := 3.0;
    sum : DINT;
    difference : DINT;
    product : DINT;
    less : DINT;
    nested : DINT;
    bits : DINT;
    real_sum : DINT;
    after_call : DINT;
END_VAR
x := 2;
sum := x + Change(changed := x, value := 5, gives := 1);
x := 9;
difference := x - Change(changed := x, value := 5, gives := 1);
x := 2;
product := x * Change(changed := x, value := 5, gives := 3);
x := 0;
less := BOOL_TO_DINT(x < Change(changed := x, value := 5, gives := 1));
x := 7;
nested := (x + 1) * Change(changed := x, value := 0, gives := 2);
bits := DWORD_TO_DINT(mask AND ClearMask(changed := mask));
real_sum := REAL_TO_DINT(a + ClearReal(changed := a));
x := 7;
after_call := Change(changed := x, value := 3, gives := 2) * x;
END_PROGRAM
"
    );
    assert_after_one_scan(
        &source,
        "operands",
        Dialect::Iec,
        &[
            ("SUM", 3),
            ("DIFFERENCE", 8),
            ("PRODUCT", 6),
            ("LESS", 1),
            ("NESTED", 16),
            ("BITS", 15),
            ("REAL_SUM", 4),
            ("AFTER_CALL", 6),
        ],
    );
}

/// The inputs of a standard function and the indices of an array are read from left to right: with
/// `x` 2 before the call, which writes 5 and gives 1, `MAX(2, 1)`, `LIMIT(2, 1, 9)` and `SEL(FALSE,
/// 2, 1)` are 2, and `grid[0, 1]` is 2. Catches 5 for the three functions and the element `grid[1,
/// 1]`, 4.
#[test]
fn the_inputs_of_a_standard_function_and_the_indices_are_read_in_their_order() {
    let source = format!(
        "{CHANGES}
PROGRAM Main
VAR
    x : DINT;
    i : DINT;
    grid : ARRAY[0..1, 0..1] OF DINT := [1, 2, 3, 4];
    largest : DINT;
    limited : DINT;
    selected : DINT;
    cell : DINT;
END_VAR
x := 2;
largest := MAX(x, Change(changed := x, value := 5, gives := 1));
x := 2;
limited := LIMIT(x, Change(changed := x, value := 5, gives := 1), 9);
x := 2;
selected := SEL(FALSE, x, Change(changed := x, value := 5, gives := 1));
i := 0;
cell := grid[i, Change(changed := i, value := 1, gives := 1)];
END_PROGRAM
"
    );
    assert_after_one_scan(
        &source,
        "standard-functions",
        Dialect::Iec,
        &[("LARGEST", 2), ("LIMITED", 2), ("SELECTED", 2), ("CELL", 2)],
    );
}

/// The conditions and the result of `RETURN` follow the rule too, and a statement inside another
/// one changes nothing for the outer one: the `UNTIL` after the loop's body is 2 + 1 = 3 in the
/// first pass. Catches an `IF` not taken (6 = 3), a `RETURN` of 6, and a loop of three passes.
#[test]
fn a_condition_and_a_returned_value_read_their_variables_in_order() {
    let source = format!(
        "{CHANGES}
FUNCTION Returned : DINT
VAR
    x : DINT := 2;
END_VAR
RETURN x + Change(changed := x, value := 5, gives := 1);
END_FUNCTION

PROGRAM Main
VAR
    x : DINT;
    taken : DINT;
    returned_value : DINT;
    passes : DINT;
    inner : DINT;
END_VAR
x := 2;
IF x + Change(changed := x, value := 5, gives := 1) = 3 THEN
    taken := 1;
END_IF;
returned_value := Returned();
x := 2;
REPEAT
    passes := passes + 1;
    inner := passes;
UNTIL x + Change(changed := x, value := 5, gives := 1) = 3 OR passes >= 3
END_REPEAT;
END_PROGRAM
"
    );
    assert_after_one_scan(
        &source,
        "conditions",
        Dialect::Iec,
        &[("TAKEN", 1), ("RETURNED_VALUE", 3), ("PASSES", 1)],
    );
}

/// A text is what it was where the expression names it: `Rename` writes 'new' to its in-out and
/// gives 'old', and `Cut` writes 'x' and gives 2. `'old' = 'old'` is TRUE, the concatenation is
/// 'oldold', `LEFT('abcdef', 2)` is 'ab' and `MIN('old', 'old')` is 'old'. Catches the text read
/// after the call: FALSE, 'newold', 'x' and 'new'.
#[test]
fn a_text_keeps_its_value_when_a_later_operand_changes_it() {
    let source = "
FUNCTION Rename : STRING[8]
VAR_IN_OUT
    name : STRING[8];
END_VAR
name := 'new';
Rename := 'old';
END_FUNCTION

FUNCTION Cut : INT
VAR_IN_OUT
    name : STRING[8];
END_VAR
name := 'x';
Cut := 2;
END_FUNCTION

PROGRAM Main
VAR
    s : STRING[8];
    joined : STRING[16];
    start : STRING[8];
    smallest : STRING[8];
    same : DINT;
    joined_right : DINT;
    start_right : DINT;
    smallest_right : DINT;
END_VAR
s := 'old';
same := BOOL_TO_DINT(s = Rename(name := s));
s := 'old';
joined := CONCAT(s, Rename(name := s));
s := 'abcdef';
start := LEFT(s, Cut(name := s));
s := 'old';
smallest := MIN(s, Rename(name := s));
joined_right := BOOL_TO_DINT(joined = 'oldold');
start_right := BOOL_TO_DINT(start = 'ab');
smallest_right := BOOL_TO_DINT(smallest = 'old');
END_PROGRAM
";
    assert_after_one_scan(
        source,
        "texts",
        Dialect::Iec,
        &[
            ("SAME", 1),
            ("JOINED_RIGHT", 1),
            ("START_RIGHT", 1),
            ("SMALLEST_RIGHT", 1),
        ],
    );
}

/// An array and a structure given as inputs are passed by value at their place (specification 10
/// §7.5, step 4), before the next actual's call clears them: 1 + 2 + 3 + 10 = 16 for a function and
/// for a block, 4 + 5 + 10 = 19 for the structure. Catches the cleared values: 10.
#[test]
fn an_array_or_a_structure_input_is_passed_before_a_later_actual_changes_it() {
    let source = "
TYPE Pair : STRUCT
    first : DINT;
    second : DINT;
END_STRUCT
END_TYPE

FUNCTION ClearRow : DINT
VAR_IN_OUT
    row : ARRAY[0..2] OF DINT;
END_VAR
row[0] := 0;
row[1] := 0;
row[2] := 0;
ClearRow := 10;
END_FUNCTION

FUNCTION ClearPair : DINT
VAR_IN_OUT
    pair : Pair;
END_VAR
pair.first := 0;
pair.second := 0;
ClearPair := 10;
END_FUNCTION

FUNCTION SumOfRow : DINT
VAR_INPUT
    row : ARRAY[0..2] OF DINT;
    extra : DINT;
END_VAR
SumOfRow := row[0] + row[1] + row[2] + extra;
END_FUNCTION

FUNCTION SumOfPair : DINT
VAR_INPUT
    pair : Pair;
    extra : DINT;
END_VAR
SumOfPair := pair.first + pair.second + extra;
END_FUNCTION

FUNCTION_BLOCK RowBlock
VAR_INPUT
    row : ARRAY[0..2] OF DINT;
    extra : DINT;
END_VAR
VAR_OUTPUT
    sum : DINT;
END_VAR
sum := row[0] + row[1] + row[2] + extra;
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    start : ARRAY[0..2] OF DINT := [1, 2, 3];
    row : ARRAY[0..2] OF DINT;
    again : ARRAY[0..2] OF DINT;
    pair : Pair;
    summing : RowBlock;
    of_row : DINT;
    of_pair : DINT;
    of_block : DINT;
END_VAR
row := start;
again := start;
pair.first := 4;
pair.second := 5;
of_row := SumOfRow(row := row, extra := ClearRow(row := row));
of_pair := SumOfPair(pair := pair, extra := ClearPair(pair := pair));
summing(row := again, extra := ClearRow(row := again), sum => of_block);
END_PROGRAM
";
    assert_after_one_scan(
        source,
        "aggregates",
        Dialect::Iec,
        &[("OF_ROW", 16), ("OF_PAIR", 19), ("OF_BLOCK", 16)],
    );
}

/// The variable of an output is resolved where the call names it (specification 06 §3.1): with an
/// index 0 at the call, element 0 takes the output, though the call writes 1 to the index first,
/// through another output or through an in-out. Catches element 1, which the index names after the
/// call, for a function, a method and a block.
#[test]
fn an_output_reaches_the_element_that_the_call_named() {
    let source = "
FUNCTION ReadBoth : BOOL
VAR_OUTPUT
    first : DINT;
    second : DINT;
END_VAR
first := 1;
second := 7;
ReadBoth := TRUE;
END_FUNCTION

FUNCTION_BLOCK WriteOne
VAR_IN_OUT
    index : DINT;
END_VAR
VAR_OUTPUT
    y : DINT;
END_VAR
index := 1;
y := 7;
END_FUNCTION_BLOCK

FUNCTION_BLOCK Reader
METHOD PUBLIC Both : BOOL
VAR_OUTPUT
    first : DINT;
    second : DINT;
END_VAR
first := 1;
second := 7;
Both := TRUE;
END_METHOD
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    done : BOOL;
    k : DINT;
    a : ARRAY[0..1] OF DINT;
    b : ARRAY[0..1] OF DINT;
    c : ARRAY[0..1] OF DINT;
    write : WriteOne;
    reader : Reader;
    a0 : DINT;
    a1 : DINT;
    b0 : DINT;
    b1 : DINT;
    c0 : DINT;
    c1 : DINT;
END_VAR
k := 0;
done := ReadBoth(first => k, second => a[k]);
k := 0;
write(y => b[k], index := k);
k := 0;
done := reader.Both(first => k, second => c[k]);
a0 := a[0];
a1 := a[1];
b0 := b[0];
b1 := b[1];
c0 := c[0];
c1 := c[1];
END_PROGRAM
";
    assert_after_one_scan(
        source,
        "outputs",
        Dialect::Iec,
        &[
            ("A0", 7),
            ("A1", 0),
            ("B0", 7),
            ("B1", 0),
            ("C0", 7),
            ("C1", 0),
        ],
    );
}

/// A property's `GET` is a call like any other: `counter.n + counter.Next` is 1 + 2 = 3, though the
/// `GET` adds 1 to `n`. A reference and an interface compared with what a call gives are the ones
/// they were before the call set them to `NULL`. Catches 4 for the sum and FALSE for the two
/// comparisons.
#[test]
fn a_property_and_a_reference_follow_the_order_too() {
    let source = "
INTERFACE IPart
METHOD Size : DINT
END_METHOD
END_INTERFACE

FUNCTION_BLOCK Part IMPLEMENTS IPart
METHOD PUBLIC Size : DINT
Size := 1;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION_BLOCK Counter
VAR_OUTPUT
    n : DINT := 1;
END_VAR
PUBLIC PROPERTY Next : DINT
GET
n := n + 1;
Next := n;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

FUNCTION_BLOCK Holder
VAR_OUTPUT
    same_reference : DINT;
    same_part : DINT;
END_VAR
VAR
    x : DINT;
    r : REF_TO DINT;
    part : Part;
    i : IPart;
END_VAR
METHOD Detach : REF_TO DINT
Detach := r;
r := NULL;
END_METHOD
METHOD Drop : IPart
Drop := i;
i := NULL;
END_METHOD
r := REF(x);
same_reference := BOOL_TO_DINT(r = THIS.Detach());
i := part;
same_part := BOOL_TO_DINT(i = THIS.Drop());
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    counter : Counter;
    holder : Holder;
    total : DINT;
    same_reference : DINT;
    same_part : DINT;
END_VAR
total := counter.n + counter.Next;
holder(same_reference => same_reference, same_part => same_part);
END_PROGRAM
";
    assert_after_one_scan(
        source,
        "properties",
        Dialect::Iec,
        &[("TOTAL", 3), ("SAME_REFERENCE", 1), ("SAME_PART", 1)],
    );
}

/// Under the CODESYS profile a function changes a variable through its address, a `REFERENCE TO` is
/// read as the value it names, and a program called by its name has outputs: 2 + 1 = 3 for the
/// `VAR_TEMP` and through the reference, and element 0 takes the program's output. Catches 6 for
/// both sums, and element 1.
#[test]
fn a_codesys_program_reads_its_variables_in_order() {
    let source = "
FUNCTION Put : DINT
VAR_INPUT
    place : POINTER TO DINT;
END_VAR
place^ := 5;
Put := 1;
END_FUNCTION

PROGRAM Both
VAR_OUTPUT
    first : DINT;
    second : DINT;
END_VAR
first := 1;
second := 7;
END_PROGRAM

PROGRAM Main
VAR
    x : DINT;
    r : REFERENCE TO DINT;
    k : DINT;
    a : ARRAY[0..1] OF DINT;
    of_temp : DINT;
    of_reference : DINT;
    a0 : DINT;
    a1 : DINT;
END_VAR
VAR_TEMP
    t : DINT;
END_VAR
t := 2;
of_temp := t + Put(ADR(t));
x := 2;
r REF= x;
of_reference := r + Put(ADR(x));
k := 0;
Both(first => k, second => a[k]);
a0 := a[0];
a1 := a[1];
END_PROGRAM
";
    assert_after_one_scan(
        source,
        "codesys",
        Dialect::Codesys,
        &[("OF_TEMP", 3), ("OF_REFERENCE", 3), ("A0", 7), ("A1", 0)],
    );
}
