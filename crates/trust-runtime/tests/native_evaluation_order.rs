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
    build_with_language, load, Device, HostCode, NativeError, NativeProgram, NoHooks, Options,
    Target, Toolchain,
};
use trust_runtime::value::{Duration, Value};

#[path = "native_evaluation_order/transfer.rs"]
mod transfer;

type Program = NativeProgram<'static, HostCode>;

/// `source` built for this computer under the rules of `dialect`: a debug image with `hooks`, a
/// release image without.
fn image_of(
    source: &str,
    name: &str,
    dialect: Dialect,
    hooks: bool,
) -> Result<Vec<u8>, NativeError> {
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
    );
    let _ = std::fs::remove_dir_all(&work);
    built.map(|built| built.image)
}

/// `source` built, loaded, started and run for one scan, which must not fault.
fn after_one_scan(source: &str, name: &str, dialect: Dialect, hooks: bool) -> Program {
    let image = image_of(source, name, dialect, hooks)
        .unwrap_or_else(|error| panic!("{name} builds: {error}"));
    let device = Device {
        target: Target::this_cpu().expect("a computer target"),
        program_memory: 1 << 20,
        task_stack: 1 << 20,
        max_statements: 10_000,
        trusted_keys: &[],
        components: &trust_runtime_core::components::Component::ALL,
        wall_clock: true,
    };
    let image: &'static [u8] = Box::leak(image.into_boxed_slice());
    let mut program = load(image, &device).expect("the image loads");
    program.cold_start(Duration::ZERO).expect("the cold start");
    program
        .scan(Duration::from_millis(10), &mut NoHooks)
        .unwrap_or_else(|error| panic!("{name}, hooks {hooks}: the scan runs: {error}"));
    program
}

/// Runs `source` for one scan in both images and checks the `DINT` variables of `MAIN` against
/// `expected`, all of them together, so that a failure names every wrong one.
fn assert_after_one_scan(source: &str, name: &str, dialect: Dialect, expected: &[(&str, i32)]) {
    for (hooks, image) in [(true, "debug image"), (false, "release image")] {
        let program = after_one_scan(source, name, dialect, hooks);
        let found: Vec<(&str, i32)> = expected
            .iter()
            .map(
                |(variable, _)| match program.value(&format!("MAIN.{variable}")) {
                    Some(Value::DInt(value)) => (*variable, value),
                    other => panic!("{image}: {variable} is {other:?}"),
                },
            )
            .collect();
        assert_eq!(found, expected, "{image}");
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

/// A block's inputs keep the values of their place in the call (specification 10 §7.5, step 4),
/// though a later input's or output's function clears the instance's input: 7 * 10, or 4 * 10 for
/// the array, with 0 from the later input. Catches 0, the input that the function cleared.
#[test]
fn a_blocks_inputs_are_those_that_the_call_gave() {
    let source = "
FUNCTION Clear : DINT
VAR_IN_OUT
    v : DINT;
END_VAR
v := 0;
Clear := 0;
END_FUNCTION

FUNCTION ClearRow : DINT
VAR_IN_OUT
    row : ARRAY[0..1] OF DINT;
END_VAR
row[1] := 0;
ClearRow := 0;
END_FUNCTION

FUNCTION_BLOCK Scale
VAR_INPUT
    x : DINT;
    row : ARRAY[0..1] OF DINT;
    offset : DINT;
END_VAR
VAR_OUTPUT
    y : DINT;
END_VAR
y := (x + row[1]) * 10 + offset;
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    scale : Scale;
    values : ARRAY[0..1] OF DINT := [1, 4];
    a : ARRAY[0..1] OF DINT;
    of_input : DINT;
    of_output : DINT;
    of_row : DINT;
END_VAR
scale(x := 7, offset := Clear(scale.x), y => of_input);
scale(x := 7, offset := 0, y => a[Clear(scale.x)]);
of_output := a[0];
scale(x := 0, row := values, offset := ClearRow(scale.row), y => of_row);
END_PROGRAM
";
    assert_after_one_scan(
        source,
        "block-inputs",
        Dialect::Iec,
        &[("OF_INPUT", 70), ("OF_OUTPUT", 70), ("OF_ROW", 40)],
    );
}

/// The same for a program called by its name under the CODESYS profile: 7 * 10. Catches 0, the
/// input that the later input's function cleared.
#[test]
fn a_programs_inputs_are_those_that_the_call_gave() {
    let source = "
FUNCTION Clear : DINT
VAR_IN_OUT
    v : DINT;
END_VAR
v := 0;
Clear := 0;
END_FUNCTION

PROGRAM Scale
VAR_INPUT
    x : DINT;
    offset : DINT;
END_VAR
VAR_OUTPUT
    y : DINT;
END_VAR
y := x * 10 + offset;
END_PROGRAM

PROGRAM Main
VAR
    of_input : DINT;
END_VAR
Scale(x := 7, offset := Clear(Scale.x), y => of_input);
END_PROGRAM
";
    assert_after_one_scan(
        source,
        "program-inputs",
        Dialect::Codesys,
        &[("OF_INPUT", 70)],
    );
}

/// A structure that holds a block's instance is given whole, the instance's variables included, as
/// it was where the call names it: the count 1 and the offset 5 give 15 to the function, and the
/// count 2 and the offset 5 give 25 to the block, though the later input's function counts and
/// clears the offset. Catches 20 and 30, the structure after that function, and 0 for the count, an
/// instance that the copy leaves out.
#[test]
fn an_input_that_holds_an_instance_follows_the_order_too() {
    let source = "
FUNCTION_BLOCK Counter
VAR_OUTPUT
    n : DINT;
END_VAR
n := n + 1;
END_FUNCTION_BLOCK

TYPE Station : STRUCT
    feed : Counter;
    offset : DINT;
END_STRUCT END_TYPE

FUNCTION Reset : DINT
VAR_IN_OUT
    s : Station;
END_VAR
s.feed();
s.offset := 0;
Reset := 0;
END_FUNCTION

FUNCTION Weigh : DINT
VAR_INPUT
    s : Station;
    extra : DINT;
END_VAR
Weigh := s.feed.n * 10 + s.offset + extra;
END_FUNCTION

FUNCTION_BLOCK Scale
VAR_INPUT
    s : Station;
    extra : DINT;
END_VAR
VAR_OUTPUT
    y : DINT;
END_VAR
y := s.feed.n * 10 + s.offset + extra;
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    station : Station;
    scale : Scale;
    of_function : DINT;
    of_block : DINT;
END_VAR
station.feed();
station.offset := 5;
of_function := Weigh(s := station, extra := Reset(station));
station.offset := 5;
scale(s := station, extra := Reset(station), y => of_block);
END_PROGRAM
";
    assert_after_one_scan(
        source,
        "instance-inputs",
        Dialect::Iec,
        &[("OF_FUNCTION", 15), ("OF_BLOCK", 25)],
    );
}

/// The outputs of a call reach their variables in the order of the callee's declaration
/// (specification 10 §7.5, step 6). `a[0]` and `a[i]` are one element while `i` is 0, so it keeps
/// `second`, which is declared last: 7. Catches 0, the order of the call, and element 1, which `i`
/// names after the call.
#[test]
fn outputs_that_name_one_element_are_copied_in_their_declarations_order() {
    let source = "
FUNCTION_BLOCK Give
VAR_OUTPUT
    k : DINT;
    first : DINT;
    second : DINT;
END_VAR
k := 1;
first := 0;
second := 7;
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    give : Give;
    i : DINT;
    a : ARRAY[0..1] OF DINT := [5, 5];
    a0 : DINT;
    a1 : DINT;
END_VAR
i := 0;
give(k => i, second => a[0], first => a[i]);
a0 := a[0];
a1 := a[1];
END_PROGRAM
";
    assert_after_one_scan(
        source,
        "output-order",
        Dialect::Iec,
        &[("A0", 7), ("A1", 5)],
    );
}

/// `MOVE` of a reference is the reference it was, `__QUERYINTERFACE` writes its target after the
/// operand before it was read, and it reads its source before its target's index is worked out:
/// `a[0]` keeps its part and `a[1]` takes it. A pointer to an open array is the one that the call
/// gave, 3 of the first array, though a later input's call sets the variable to the second array.
/// Catches each value read after the call: a comparison that fails, an `a[0]` set to `NULL`, 8.
#[test]
fn built_in_functions_and_open_arrays_follow_the_order() {
    let source = "
INTERFACE IPart
END_INTERFACE

FUNCTION_BLOCK Part IMPLEMENTS IPart
END_FUNCTION_BLOCK

FUNCTION_BLOCK Holder
VAR_OUTPUT
    moved : DINT;
END_VAR
VAR
    x : DINT;
    r : REF_TO DINT;
END_VAR
METHOD Detach : REF_TO DINT
Detach := r;
r := NULL;
END_METHOD
r := REF(x);
moved := BOOL_TO_DINT(MOVE(r) = THIS.Detach());
END_FUNCTION_BLOCK

FUNCTION One : DINT
VAR_IN_OUT
    k : DINT;
END_VAR
k := 1;
One := 1;
END_FUNCTION

FUNCTION First : DINT
VAR_INPUT
    p : POINTER TO ARRAY[*] OF DINT;
    n : DINT;
END_VAR
VAR_OUTPUT
    q : POINTER TO ARRAY[*] OF DINT;
END_VAR
q := p;
First := p^[0];
END_FUNCTION

FUNCTION Probe : DINT
VAR_INPUT
    a : POINTER TO ARRAY[*] OF DINT;
    b : POINTER TO ARRAY[*] OF DINT;
END_VAR
VAR_OUTPUT
    r : POINTER TO ARRAY[*] OF DINT;
END_VAR
r := a;
Probe := First(p := r, n := First(p := b, q => r));
END_FUNCTION

PROGRAM Main
VAR
    holder : Holder;
    part : Part;
    source : IPart;
    target : IPart;
    a : ARRAY[0..1] OF IPart;
    k : DINT;
    x : ARRAY[0..1] OF DINT := [3, 0];
    y : ARRAY[0..1] OF DINT := [8, 0];
    moved : DINT;
    queried : DINT;
    kept : DINT;
    given : DINT;
    of_first : DINT;
END_VAR
holder(moved => moved);
source := part;
target := NULL;
queried := BOOL_TO_DINT(NOT ((target = NULL) XOR __QUERYINTERFACE(source, target)));
k := 0;
a[0] := part;
a[1] := NULL;
given := BOOL_TO_DINT(__QUERYINTERFACE(a[k], a[One(k)]));
kept := BOOL_TO_DINT(a[0] <> NULL AND a[1] <> NULL);
of_first := Probe(a := ADR(x), b := ADR(y));
END_PROGRAM
";
    assert_after_one_scan(
        source,
        "built-in",
        Dialect::Iec,
        &[
            ("MOVED", 1),
            ("QUERIED", 1),
            ("GIVEN", 1),
            ("KEPT", 1),
            ("OF_FIRST", 3),
        ],
    );
}

/// An output cannot be connected to a property yet: the build says so and what to write instead.
/// Catches a build that drops the output's value, since the value then went to what the property's
/// `GET` had returned.
#[test]
fn an_output_connected_to_a_property_is_refused() {
    let source = "
FUNCTION_BLOCK Give
VAR_OUTPUT
    y : DINT;
END_VAR
VAR
    kept : DINT;
END_VAR
PUBLIC PROPERTY Level : DINT
GET
Level := kept;
END_GET
SET
kept := Level;
END_SET
END_PROPERTY
y := 7;
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    give : Give;
END_VAR
give(y => give.Level);
END_PROGRAM
";
    let error = image_of(source, "property-output", Dialect::Iec, false)
        .expect_err("the build refuses the output")
        .to_string();
    assert!(
        error.contains(
            "an output connected to a property; assign it to the property after the call"
        ),
        "{error}"
    );
}
