//! The address of a member of a `STRUCT OVERLAP` (specification 02 §3.6; specification 44 §7.3):
//! `ADR`, `REF` and an in-out reach the member as the variable that lies at its bytes, and a write
//! through them is read through every member that shares those bytes. The arrays that bind a
//! `POINTER TO BYTE` are held in the bytes that `SIZEOF` counts (specification 02 §4.4). Values are
//! in the target's byte order, little-endian on every truST target; every expected value is worked
//! out by hand.
//!
//! The tests need the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`.

use trust_hir::Dialect;
use trust_runtime::harness::{CompileError, CompileSession, TestHarness};
use trust_runtime::value::Value;

/// An IPv4 address as socket libraries declare it, and the socket address that holds it.
const ADDRESS: &str = "
TYPE
Quad : ARRAY[0..3] OF BYTE;
Address : STRUCT OVERLAP
    b AT %B0 : Quad;
    w AT %B0 : ARRAY[0..1] OF WORD;
    n AT %B0 : UDINT;
END_STRUCT;
Endpoint : STRUCT
    family : INT;
    port : UINT;
    host : Address;
    zero : ARRAY[0..7] OF BYTE;
END_STRUCT;
END_TYPE

FUNCTION AddOne : BOOL
VAR_IN_OUT
    v : UDINT;
END_VAR
v := v + 1;
AddOne := TRUE;
END_FUNCTION
";

fn built(source: &str, dialect: Dialect) -> Result<TestHarness, CompileError> {
    TestHarness::from_session(CompileSession::from_source(source).with_language_profile(dialect))
}

/// One scan of `source` in `dialect`, which must run without a fault.
fn after_one_scan(source: &str, dialect: Dialect) -> TestHarness {
    let mut harness =
        built(source, dialect).unwrap_or_else(|error| panic!("{dialect:?}: must build: {error}"));
    let cycle = harness.cycle();
    assert!(cycle.errors.is_empty(), "{dialect:?}: {:?}", cycle.errors);
    harness
}

fn assert_values(harness: &TestHarness, dialect: Dialect, expected: &[(&str, Value)]) {
    for (name, value) in expected {
        assert_eq!(
            harness.get_output(name).as_ref(),
            Some(value),
            "{dialect:?}: {name}"
        );
    }
}

/// `host.n` is 16#0700000A after the write through `ADR`: byte 0 is 10 and byte 3 is 7. The
/// reference and the function's in-out each add 1 (11, 12) and the block's in-out 16 (28), all in
/// byte 0. The `WORD` at bytes 2 and 3 set to 16#0102 makes them 2 and 1. A pointer to byte 1
/// reaches the whole array: two bytes on is byte 3, one back byte 0. The array is then 5, 0, 2, 9,
/// and 9, 2, 0, 5 reversed, whose number is 16#05000209 and whose sum is 16. An output of 4, 3, 2, 1
/// makes 16#01020304. The function's own socket address gives 10 * 100 + 7. In an array of
/// addresses the third gets 17, and the first keeps 0. The second address of two over eight bytes
/// lies at byte 4, and the number over the second half of a `LREAL` at byte 4 too: 2.0 is
/// 16#4000000000000000, so the number is 16#40000000 and 16#3FF00000 makes it 1.0. The port beside
/// the address keeps 4001.
///
/// Catches an address refused, one that names another member's bytes or a copy, a pointer that
/// reaches only its element, and a backing that lies where the member cannot be read.
#[test]
fn a_member_of_an_overlap_has_an_address() {
    let source = format!(
        "{ADDRESS}
TYPE
Two : STRUCT OVERLAP
    first AT %B0 : Address;
    second AT %B4 : Address;
    raw AT %B0 : ARRAY[0..7] OF BYTE;
END_STRUCT;
Halves : STRUCT OVERLAP
    whole AT %B0 : LREAL;
    high AT %B4 : UDINT;
END_STRUCT;
END_TYPE

FUNCTION Reverse : BOOL
VAR_IN_OUT
    q : Quad;
END_VAR
VAR
    t : BYTE;
END_VAR
t := q[0];
q[0] := q[3];
q[3] := t;
t := q[1];
q[1] := q[2];
q[2] := t;
Reverse := TRUE;
END_FUNCTION

FUNCTION SumOf : DINT
VAR_IN_OUT
    a : ARRAY[*] OF BYTE;
END_VAR
VAR
    i : DINT;
END_VAR
FOR i := 0 TO 3 DO
    SumOf := SumOf + BYTE_TO_DINT(a[i]);
END_FOR;
END_FUNCTION

FUNCTION SetAddress : BOOL
VAR_IN_OUT
    address : Address;
END_VAR
address.n := 16#01020304;
SetAddress := TRUE;
END_FUNCTION

FUNCTION InFunction : UDINT
VAR
    e : Endpoint;
    p : POINTER TO UDINT;
END_VAR
p := ADR(e.host.n);
p^ := 16#0700000A;
InFunction := BYTE_TO_UDINT(e.host.b[0]) * 100 + BYTE_TO_UDINT(e.host.b[3]);
END_FUNCTION

FUNCTION_BLOCK Keeper
VAR_IN_OUT
    v : UDINT;
END_VAR
v := v + 16;
END_FUNCTION_BLOCK

FUNCTION_BLOCK Source
VAR_OUTPUT
    y : Quad;
END_VAR
y[0] := 4;
y[1] := 3;
y[2] := 2;
y[3] := 1;
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    e : Endpoint;
    many : ARRAY[0..2] OF Address;
    two : Two;
    halves : Halves;
    p : POINTER TO UDINT;
    pw : POINTER TO WORD;
    q : POINTER TO BYTE;
    r : REF_TO UDINT;
    keeper : Keeper;
    source : Source;
    i : DINT := 2;
    done : BOOL;
    first : BYTE;
    last : BYTE;
    by_reference : BYTE;
    by_in_out : BYTE;
    by_block : BYTE;
    low : BYTE;
    high : BYTE;
    onward : BYTE;
    back : BYTE;
    reversed : UDINT;
    sum : DINT;
    output : UDINT;
    own : UDINT;
    third : BYTE;
    first_of_many : BYTE;
    second : BYTE;
    half : UDINT;
    whole : LREAL;
    port : UINT;
END_VAR
e.port := 4001;
p := ADR(e.host.n);
p^ := 16#0700000A;
first := e.host.b[0];
last := e.host.b[3];
r := REF(e.host.n);
r^ := r^ + 1;
by_reference := e.host.b[0];
done := AddOne(v := e.host.n);
by_in_out := e.host.b[0];
keeper(v := e.host.n);
by_block := e.host.b[0];
pw := ADR(e.host.w[1]);
pw^ := 16#0102;
low := e.host.b[2];
high := e.host.b[3];
q := ADR(e.host.b[1]);
q[2] := 9;
onward := e.host.b[3];
q[-1] := 5;
back := e.host.b[0];
done := Reverse(q := e.host.b);
reversed := e.host.n;
sum := SumOf(a := e.host.b);
source(y => e.host.b);
output := e.host.n;
own := InFunction();
p := ADR(many[i].n);
p^ := 17;
third := many[2].b[0];
first_of_many := many[0].b[0];
done := SetAddress(address := two.second);
second := two.raw[4];
halves.whole := 2.0;
p := ADR(halves.high);
half := p^;
p^ := 16#3FF00000;
whole := halves.whole;
port := e.port;
END_PROGRAM
"
    );
    for dialect in [Dialect::Iec, Dialect::Codesys] {
        let harness = after_one_scan(&source, dialect);
        assert_values(
            &harness,
            dialect,
            &[
                ("first", Value::Byte(10)),
                ("last", Value::Byte(7)),
                ("by_reference", Value::Byte(11)),
                ("by_in_out", Value::Byte(12)),
                ("by_block", Value::Byte(28)),
                ("low", Value::Byte(2)),
                ("high", Value::Byte(1)),
                ("onward", Value::Byte(9)),
                ("back", Value::Byte(5)),
                ("reversed", Value::UDInt(0x0500_0209)),
                ("sum", Value::DInt(16)),
                ("output", Value::UDInt(0x0102_0304)),
                ("own", Value::UDInt(1007)),
                ("third", Value::Byte(17)),
                ("first_of_many", Value::Byte(0)),
                ("second", Value::Byte(4)),
                ("half", Value::UDInt(0x4000_0000)),
                ("whole", Value::LReal(1.0)),
                ("port", Value::UInt(4001)),
            ],
        );
    }
}

/// A member that has no address is refused by the build with the reason: a bit; a number at byte 2;
/// a number in five bytes, two of which lie side by side in an array at addresses 0 and 5; a word in
/// structures of three bytes, of which the second starts at byte 3; and a structure. The same number
/// at byte 4 of eight bytes builds. Catches a member that builds and stops the program, or that one
/// processor reads and another does not, and an error of the Rust compiler in place of the reason.
#[test]
fn a_member_without_an_address_is_refused_with_the_reason() {
    let types = "
TYPE
Row : STRUCT
    w AT %B0 : WORD;
    b AT %B2 : BYTE;
END_STRUCT;
Inner : STRUCT
    x : UDINT;
END_STRUCT;
Eight : STRUCT OVERLAP
    raw AT %B0 : ARRAY[0..7] OF BYTE;
    at_two AT %B2 : UDINT;
    at_four AT %B4 : UDINT;
    bit AT %X1.3 : BOOL;
    rows AT %B0 : ARRAY[0..1] OF Row;
    inner AT %B0 : Inner;
END_STRUCT;
Five : STRUCT OVERLAP
    n AT %B0 : UDINT;
    rest AT %B4 : BYTE;
END_STRUCT;
END_TYPE

FUNCTION SetBit : BOOL
VAR_IN_OUT
    bit : BOOL;
END_VAR
bit := TRUE;
SetBit := TRUE;
END_FUNCTION

FUNCTION SetWord : BOOL
VAR_IN_OUT
    w : WORD;
END_VAR
w := 1;
SetWord := TRUE;
END_FUNCTION

FUNCTION SetInner : BOOL
VAR_IN_OUT
    inner : Inner;
END_VAR
inner.x := 1;
SetInner := TRUE;
END_FUNCTION
";
    let program = |statement: &str| {
        format!(
            "{ADDRESS}{types}
PROGRAM Main
VAR
    eight : Eight;
    five : Five;
    p : POINTER TO UDINT;
    done : BOOL;
END_VAR
{statement}
END_PROGRAM
"
        )
    };
    for (statement, member, why) in [
        (
            "done := SetBit(bit := eight.bit);",
            "eight.bit",
            "it is one bit of a byte",
        ),
        (
            "p := ADR(eight.at_two);",
            "eight.at_two",
            "must be multiples of 4",
        ),
        ("p := ADR(five.n);", "five.n", "must be multiples of 4"),
        (
            "done := SetWord(w := eight.rows[0].w);",
            "eight.rows[0].w",
            "must be multiples of 2",
        ),
        (
            "done := SetInner(inner := eight.inner);",
            "eight.inner",
            "a structure lies there in the layout of its SIZEOF",
        ),
    ] {
        let refusal = match built(&program(statement), Dialect::Iec) {
            Ok(_) => panic!("{statement} must not build"),
            Err(error) => error.to_string(),
        };
        for part in [
            format!("the member {member} of a STRUCT OVERLAP has no address"),
            why.to_string(),
        ] {
            assert!(refusal.contains(&part), "{statement}: {refusal}");
        }
    }
    after_one_scan(&program("p := ADR(eight.at_four);\np^ := 1;"), Dialect::Iec);
}

/// An index past the array in the backing ends the scan with `IndexOutOfBounds` before the write, as
/// for any array: the pointer to byte 1 of four reaches two bytes on, not three. Catches a pointer
/// that reaches past its array into the rest of the structure.
#[test]
fn a_pointer_into_an_overlap_ends_with_its_array() {
    let source = format!(
        "{ADDRESS}
PROGRAM Main
VAR
    e : Endpoint;
    q : POINTER TO BYTE;
    beside : BYTE;
END_VAR
beside := e.zero[0];
q := ADR(e.host.b[1]);
q[3] := 9;
END_PROGRAM
"
    );
    let mut harness = built(&source, Dialect::Codesys).expect("must build");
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
    assert_eq!(harness.get_output("beside"), Some(Value::Byte(0)));
}

/// The bytes that `{attribute 'pack_mode' := '1'}` gives a telegram are read and sent through an
/// array of `BYTE` over it: `kind` 16#AA at byte 0 and `value` 16#04030201 at bytes 1 to 4, five
/// bytes in all, as CODESYS lays the telegram out. Catches the telegram's padding among the bytes
/// (0, 0, 0 after the first) and a pointer that is refused.
#[test]
fn an_array_over_a_packed_structure_has_the_bytes_of_its_pack_mode() {
    let source = "
{attribute 'pack_mode' := '1'}
TYPE Telegram : STRUCT
    kind : BYTE;
    value : DINT;
END_STRUCT
END_TYPE
TYPE Frame : STRUCT OVERLAP
    telegram AT %B0 : Telegram;
    raw AT %B0 : ARRAY[0..4] OF BYTE;
END_STRUCT
END_TYPE
PROGRAM Main
VAR
    frame : Frame;
    telegram : Telegram;
    p : POINTER TO BYTE;
    size : DINT;
    b0 : BYTE;
    b1 : BYTE;
    b2 : BYTE;
    b3 : BYTE;
    b4 : BYTE;
END_VAR
telegram.kind := 16#AA;
telegram.value := 16#04030201;
frame.telegram := telegram;
p := ADR(frame.raw);
size := SIZEOF(frame.raw);
b0 := p[0];
b1 := p[1];
b2 := p[2];
b3 := p[3];
b4 := p[4];
END_PROGRAM
";
    let harness = after_one_scan(source, Dialect::Codesys);
    assert_values(
        &harness,
        Dialect::Codesys,
        &[
            ("size", Value::DInt(5)),
            ("b0", Value::Byte(0xAA)),
            ("b1", Value::Byte(1)),
            ("b2", Value::Byte(2)),
            ("b3", Value::Byte(3)),
            ("b4", Value::Byte(4)),
        ],
    );
}

/// The bytes that a `POINTER TO BYTE` reaches in an array are those that `SIZEOF` counts: the same
/// values assigned to the array over the bytes of an overlap, which lies there in the layout of its
/// `SIZEOF` (specification 02 §3.6), give the same bytes, one by one. For numbers, an enumeration, a
/// structure with padding, one that holds an overlap at a multiple of its alignment, and one whose
/// pack mode moves no field. Catches a type that the check lets through and the storage holds
/// otherwise.
#[test]
fn a_pointer_to_byte_reaches_the_bytes_that_sizeof_counts() {
    let types = "
TYPE Colour : (Red := 1, Green := 2, Blue := 515); END_TYPE
TYPE Padded : STRUCT
    a : BYTE;
    b : DINT;
    c : INT;
END_STRUCT
END_TYPE
TYPE Four : STRUCT OVERLAP
    n AT %B0 : UDINT;
    b AT %B0 : ARRAY[0..3] OF BYTE;
END_STRUCT
END_TYPE
TYPE Held : STRUCT
    id : UDINT;
    four : Four;
    flag : BYTE;
END_STRUCT
END_TYPE
{attribute 'pack_mode' := '1'}
TYPE Tight : STRUCT
    x : INT;
    y : INT;
    z : BYTE;
    s : SINT;
END_STRUCT
END_TYPE
";
    for (element, size, first, second) in [
        ("INT", 4, "a[0] := -2;", "a[1] := 16#0102;"),
        ("LREAL", 16, "a[0] := 1.5;", "a[1] := -0.25;"),
        ("Colour", 4, "a[0] := Blue;", "a[1] := Green;"),
        (
            "Padded",
            24,
            "a[0].a := 16#11; a[0].b := 16#55443322; a[0].c := 16#7766;",
            "a[1].a := 1; a[1].b := -2; a[1].c := -3;",
        ),
        (
            "Held",
            24,
            "a[0].id := 16#04030201; a[0].four.n := 16#08070605; a[0].flag := 9;",
            "a[1].id := 1; a[1].four.b[3] := 2; a[1].flag := 3;",
        ),
        (
            "Tight",
            12,
            "a[0].x := 16#0201; a[0].y := 16#0403; a[0].z := 5; a[0].s := 6;",
            "a[1].x := -1; a[1].y := 1; a[1].z := 2; a[1].s := -3;",
        ),
    ] {
        let last = size - 1;
        let source = format!(
            "{types}
TYPE Over : STRUCT OVERLAP
    v AT %B0 : ARRAY[0..1] OF {element};
    raw AT %B0 : ARRAY[0..{last}] OF BYTE;
END_STRUCT
END_TYPE
PROGRAM Main
VAR
    a : ARRAY[0..1] OF {element};
    over : Over;
    p : POINTER TO BYTE;
    i : DINT;
    size : DINT;
    different : DINT;
    written : DINT;
END_VAR
{first}
{second}
over.v := a;
size := SIZEOF(a);
p := ADR(a);
FOR i := 0 TO {last} DO
    IF p[i] <> over.raw[i] THEN
        different := different + 1;
    END_IF;
    IF p[i] <> 0 THEN
        written := written + 1;
    END_IF;
END_FOR;
END_PROGRAM
"
        );
        let harness = after_one_scan(&source, Dialect::Codesys);
        assert_eq!(
            harness.get_output("size"),
            Some(Value::DInt(size)),
            "{element}"
        );
        assert_eq!(
            harness.get_output("different"),
            Some(Value::DInt(0)),
            "{element}"
        );
        // The loop has compared bytes that hold something.
        assert_ne!(
            harness.get_output("written"),
            Some(Value::DInt(0)),
            "{element}"
        );
    }
}
