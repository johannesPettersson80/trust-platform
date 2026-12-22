//! The pointers to another type that a pointer binds under the CODESYS profile (specification 02
//! §4.4; specification 44 §7.3; docs/IEC_DEVIATIONS.md DEV-039, round 5): the bytes of a structure
//! and of any other value, a whole number as another of its size, and the pointer behind a pointer.
//! Values are in the target's byte order, little-endian on every truST target; every expected value
//! is worked out by hand.
//!
//! The tests need the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`.

use trust_hir::Dialect;
use trust_runtime::harness::{CompileSession, TestHarness};
use trust_runtime::value::Value;

fn built(source: &str) -> TestHarness {
    let session =
        CompileSession::from_source(source.to_string()).with_language_profile(Dialect::Codesys);
    TestHarness::from_session(session).unwrap_or_else(|error| panic!("must build: {error}"))
}

fn assert_values(harness: &TestHarness, expected: &[(&str, Value)]) {
    for (name, value) in expected {
        assert_eq!(harness.get_output(name).as_ref(), Some(value), "{name}");
    }
}

/// `Telegram` takes 12 bytes: `kind` at 0, one left out, `length` at 2, `number` at 4, `flag` at 8
/// and three left out. With 16#0201 and 16#06050403 the bytes 2 to 7 are 1 to 6, and the sum of all
/// is 9 + 21 + 1 = 31. A byte written through the pointer changes the member at it: 16#FF at byte 7
/// makes the number 16#FF050403. The function and the block get the same pointer as an argument, the
/// function sums to 31 and the block reads byte 4, 3. `ADR(number)` reaches that number's four bytes
/// only. In the array of telegrams the second one's `kind` lies at byte 12 of 24: from the pointer to
/// it, byte -10 is the first's `length`, 7.
#[test]
fn the_address_of_a_structure_binds_a_pointer_to_its_bytes() {
    let source = "
TYPE Telegram : STRUCT
    kind : BYTE;
    length : UINT;
    number : UDINT;
    flag : BOOL;
END_STRUCT
END_TYPE

FUNCTION SumOf : DINT
VAR_INPUT
    data : POINTER TO BYTE;
    size : DINT;
END_VAR
VAR
    i : DINT;
END_VAR
FOR i := 0 TO size - 1 DO
    SumOf := SumOf + BYTE_TO_DINT(data[i]);
END_FOR;
END_FUNCTION

FUNCTION_BLOCK Fourth
VAR_INPUT
    data : POINTER TO BYTE;
END_VAR
VAR_OUTPUT
    y : BYTE;
END_VAR
y := data[4];
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    t : Telegram;
    many : ARRAY[0..1] OF Telegram;
    p : POINTER TO BYTE;
    fourth : Fourth;
    size : DINT;
    sum : DINT;
    low : BYTE;
    high : BYTE;
    by_block : BYTE;
    number : UDINT;
    of_number : BYTE;
    kind : BYTE;
    before : BYTE;
END_VAR
t.kind := 9;
t.length := 16#0201;
t.number := 16#06050403;
t.flag := TRUE;
size := SIZEOF(t);
sum := SumOf(ADR(t), SIZEOF(t));
p := ADR(t);
low := p[2];
high := p[7];
fourth(data := ADR(t), y => by_block);
p[7] := 16#FF;
number := t.number;
p := ADR(t.number);
of_number := p[1];
many[0].length := 7;
many[1].kind := 5;
p := ADR(many[1]);
kind := p^;
before := p[-10];
END_PROGRAM
";
    let mut harness = built(source);
    let cycle = harness.cycle();
    assert!(cycle.errors.is_empty(), "{:?}", cycle.errors);
    assert_values(
        &harness,
        &[
            ("size", Value::DInt(12)),
            ("sum", Value::DInt(31)),
            ("low", Value::Byte(1)),
            ("high", Value::Byte(6)),
            ("by_block", Value::Byte(3)),
            ("number", Value::UDInt(0xFF05_0403)),
            ("of_number", Value::Byte(4)),
            ("kind", Value::Byte(5)),
            ("before", Value::Byte(7)),
        ],
    );
}

/// A pointer to the bytes of a structure ends with the structure: byte 4 of a four-byte one ends the
/// scan with `IndexOutOfBounds`, and the variable beside it keeps its value. Catches a pointer that
/// reaches on into the memory after the structure.
#[test]
fn a_pointer_to_a_structures_bytes_ends_with_the_structure() {
    let source = "
TYPE Small : STRUCT
    a : UINT;
    b : UINT;
END_STRUCT
END_TYPE
PROGRAM Main
VAR
    s : Small;
    beside : UDINT := 7;
    p : POINTER TO BYTE;
    last : BYTE;
END_VAR
s.b := 16#0201;
p := ADR(s);
last := p[3];
p[4] := 9;
END_PROGRAM
";
    let mut harness = built(source);
    let errors: Vec<String> = harness
        .cycle()
        .errors
        .iter()
        .map(ToString::to_string)
        .collect();
    assert!(
        errors.iter().any(|error| error.contains("index")),
        "{errors:?}"
    );
    assert_values(
        &harness,
        &[("last", Value::Byte(2)), ("beside", Value::UDInt(7))],
    );
}

/// A `DWORD` seen as a `UDINT` has the same bits, and a write through it is read by the owner:
/// 16#FFFF_FFFE as a `DINT` is -2. The pointer to the element 1 of three `UDINT` steps by an
/// element and reaches the array: `[1]` is 30 and `[-1]` 10. `ADR(p[1])`, taken as the other type,
/// reaches the array too.
#[test]
fn a_pointer_to_a_whole_number_binds_one_of_the_same_size() {
    let source = "
PROGRAM Main
VAR
    d : DWORD := 16#FFFFFFFE;
    a : ARRAY[0..2] OF UDINT := [10, 20, 30];
    pi : POINTER TO DINT;
    pu : POINTER TO UDINT;
    pd : POINTER TO DWORD;
    signed : DINT;
    changed : DWORD;
    here : DWORD;
    onward : DWORD;
    back : DWORD;
    moved : DWORD;
END_VAR
pi := ADR(d);
signed := pi^;
pi^ := 5;
changed := d;
pu := ADR(a[1]);
pd := pu;
here := pd^;
onward := pd[1];
back := pd[-1];
pd := ADR(pu[1]);
moved := pd[-2];
END_PROGRAM
";
    let mut harness = built(source);
    let cycle = harness.cycle();
    assert!(cycle.errors.is_empty(), "{:?}", cycle.errors);
    assert_values(
        &harness,
        &[
            ("signed", Value::DInt(-2)),
            ("changed", Value::DWord(5)),
            ("here", Value::DWord(20)),
            ("onward", Value::DWord(30)),
            ("back", Value::DWord(10)),
            ("moved", Value::DWord(10)),
        ],
    );
}

/// `list` holds the addresses of two numbers and `head` points at its first. `p := head` gives the
/// address of the first number, 11, as `head^` does, and `head[1]` the second's, 22; a `POINTER TO
/// DWORD` takes them too, and so does an argument. An empty `head` gives `NULL`, without a fault.
/// Catches the bytes of the pointer read as the number, and a `NULL` that stops the program.
#[test]
fn a_pointer_to_a_pointer_gives_the_pointer_behind_it() {
    let source = "
FUNCTION Read : UDINT
VAR_INPUT
    p : POINTER TO UDINT;
END_VAR
Read := p^;
END_FUNCTION

PROGRAM Main
VAR
    n : ARRAY[0..1] OF UDINT := [11, 22];
    list : ARRAY[0..1] OF POINTER TO UDINT;
    head : POINTER TO POINTER TO UDINT;
    empty : POINTER TO POINTER TO UDINT;
    p : POINTER TO UDINT;
    d : POINTER TO DWORD;
    first : UDINT;
    second : UDINT;
    as_bits : DWORD;
    second_as_bits : DWORD;
    argument : UDINT;
    set : BOOL;
    is_null : BOOL;
END_VAR
list[0] := ADR(n[0]);
list[1] := ADR(n[1]);
head := ADR(list[0]);
p := head;
first := p^;
p := head[1];
second := p^;
d := head;
as_bits := d^;
d := head[1];
second_as_bits := d^;
argument := Read(head);
set := head <> 0;
p := empty;
is_null := p = 0;
END_PROGRAM
";
    let mut harness = built(source);
    let cycle = harness.cycle();
    assert!(cycle.errors.is_empty(), "{:?}", cycle.errors);
    assert_values(
        &harness,
        &[
            ("first", Value::UDInt(11)),
            ("second", Value::UDInt(22)),
            ("as_bits", Value::DWord(11)),
            ("second_as_bits", Value::DWord(22)),
            ("argument", Value::UDInt(11)),
            ("set", Value::Bool(true)),
            ("is_null", Value::Bool(true)),
        ],
    );
}

/// `s` is 'AB', the bytes 16#41 and 16#42. A `POINTER TO BYTE` given a `POINTER TO STRING`, a pointer
/// to that pointer or the address of what it points at reaches the text's bytes, and so do a pointer
/// to four bytes and an argument; an empty pointer gives `NULL`. 16#5A written through it makes the
/// text 'ZB'. Catches a pointer to what the runtime keeps in front of the bytes, the text's length:
/// it read 2 for the first byte.
#[test]
fn a_pointer_to_a_string_gives_a_pointer_to_its_bytes() {
    let source = "
FUNCTION First : BYTE
VAR_INPUT
    data : POINTER TO BYTE;
END_VAR
First := data^;
END_FUNCTION

PROGRAM Main
VAR
    s : STRING[4] := 'AB';
    ps : POINTER TO STRING[4];
    pp : POINTER TO POINTER TO STRING[4];
    none : POINTER TO STRING[4];
    p : POINTER TO BYTE;
    four : POINTER TO ARRAY[0..3] OF BYTE;
    of_pointer : BYTE;
    next : BYTE;
    of_element : BYTE;
    of_pointers : BYTE;
    of_array : BYTE;
    of_argument : BYTE;
    is_null : BOOL;
    text : STRING[4];
END_VAR
ps := ADR(s);
pp := ADR(ps);
p := ps;
of_pointer := p[0];
next := p[1];
p := ADR(ps[0]);
of_element := p^;
p := pp;
of_pointers := p^;
four := ps;
of_array := four^[1];
of_argument := First(ps);
p := none;
is_null := p = 0;
p := ps;
p^ := 16#5A;
text := s;
END_PROGRAM
";
    let mut harness = built(source);
    let cycle = harness.cycle();
    assert!(cycle.errors.is_empty(), "{:?}", cycle.errors);
    assert_values(
        &harness,
        &[
            ("of_pointer", Value::Byte(0x41)),
            ("next", Value::Byte(0x42)),
            ("of_element", Value::Byte(0x41)),
            ("of_pointers", Value::Byte(0x41)),
            ("of_array", Value::Byte(0x42)),
            ("of_argument", Value::Byte(0x41)),
            ("is_null", Value::Bool(true)),
            ("text", Value::String("ZB".into())),
        ],
    );
}

/// A text ends at its first 0. 0 written to the first unit of 'AB' through a `POINTER TO USINT`, and
/// of the `WSTRING` \"AB\" through a `POINTER TO UINT`, leaves texts of length 0; 67, a 'C', written
/// behind the two units makes texts of length 3. Catches a write through a pointer to a number that
/// changes the unit and leaves the text's length as it was.
#[test]
fn a_write_through_a_pointer_to_a_number_sets_the_texts_length() {
    let source = "
PROGRAM Main
VAR
    s : STRING[4] := 'AB';
    longer : STRING[4] := 'AB';
    ws : WSTRING[4] := \"AB\";
    wide_longer : WSTRING[4] := \"AB\";
    byte_at : POINTER TO USINT;
    unit_at : POINTER TO UINT;
    ended : INT;
    grown : INT;
    wide_ended : INT;
    wide_grown : INT;
END_VAR
byte_at := ADR(s[0]);
byte_at^ := 0;
ended := LEN(s);
byte_at := ADR(longer[0]);
byte_at[2] := 67;
grown := LEN(longer);
unit_at := ADR(ws[0]);
unit_at^ := 0;
wide_ended := LEN(ws);
unit_at := ADR(wide_longer[0]);
unit_at[2] := 67;
wide_grown := LEN(wide_longer);
END_PROGRAM
";
    let mut harness = built(source);
    let cycle = harness.cycle();
    assert!(cycle.errors.is_empty(), "{:?}", cycle.errors);
    assert_values(
        &harness,
        &[
            ("ended", Value::Int(0)),
            ("grown", Value::Int(3)),
            ("wide_ended", Value::Int(0)),
            ("wide_grown", Value::Int(3)),
        ],
    );
}

/// Three rows of two bytes lie one behind the other: 1, 2, 3, 4, 5, 6. From the address of the row
/// 1, whose first byte is 3, byte -1 is the 2 at the end of the row 0 and byte 2 the 5 of the row 2;
/// byte -3 lies before the array and stops the scan. Catches a pointer that ends with the row.
#[test]
fn the_address_of_a_row_reaches_the_rows_beside_it() {
    let program = |index: &str| {
        format!(
            "
PROGRAM Main
VAR
    rows : ARRAY[0..2] OF ARRAY[0..1] OF BYTE := [[1, 2], [3, 4], [5, 6]];
    p : POINTER TO BYTE;
    here : BYTE;
    before : BYTE;
    after : BYTE;
END_VAR
p := ADR(rows[1]);
here := p^;
before := p[{index}];
after := p[2];
END_PROGRAM
"
        )
    };
    let mut harness = built(&program("-1"));
    let cycle = harness.cycle();
    assert!(cycle.errors.is_empty(), "{:?}", cycle.errors);
    assert_values(
        &harness,
        &[
            ("here", Value::Byte(3)),
            ("before", Value::Byte(2)),
            ("after", Value::Byte(5)),
        ],
    );
    let mut outside = built(&program("-3"));
    assert_eq!(outside.cycle().errors.len(), 1, "a byte before the array");
}

/// `ppp` points at `pp`, which points at `p`, which points at 42. A `POINTER TO POINTER TO UDINT` given
/// `ppp` is `pp` itself, so its number is 42 and it equals `pp`. Catches the pointer three deep taken
/// two steps, or none, so that a pointer to a number stands where one to a pointer does.
#[test]
fn a_pointer_three_deep_gives_the_one_two_deep() {
    let source = "
PROGRAM Main
VAR
    n : UDINT := 42;
    p : POINTER TO UDINT;
    pp : POINTER TO POINTER TO UDINT;
    ppp : POINTER TO POINTER TO POINTER TO UDINT;
    q : POINTER TO POINTER TO UDINT;
    number : UDINT;
    same : BOOL;
END_VAR
p := ADR(n);
pp := ADR(p);
ppp := ADR(pp);
q := ppp;
number := q^^;
same := q = pp;
END_PROGRAM
";
    let mut harness = built(source);
    let cycle = harness.cycle();
    assert!(cycle.errors.is_empty(), "{:?}", cycle.errors);
    assert_values(
        &harness,
        &[("number", Value::UDInt(42)), ("same", Value::Bool(true))],
    );
}

/// A pointer to a subrange's base type does not take the subrange's address, under the CODESYS and
/// the IEC profile: a write through it would leave the range. Catches a program that stores 500 in
/// an `INT (0..100)` without a message.
#[test]
fn a_pointer_to_the_base_type_does_not_bind_a_subrange() {
    let source = "
TYPE Percent : INT (0..100);
END_TYPE
PROGRAM Main
VAR
    level : Percent;
    p : POINTER TO INT;
END_VAR
p := ADR(level);
p^ := 500;
END_PROGRAM
";
    for dialect in [Dialect::Codesys, Dialect::Iec] {
        let session =
            CompileSession::from_source(source.to_string()).with_language_profile(dialect);
        let error = TestHarness::from_session(session)
            .err()
            .unwrap_or_else(|| panic!("must be refused under {dialect:?}"))
            .to_string();
        assert!(error.contains("a variable of another type"), "{error}");
    }
}
