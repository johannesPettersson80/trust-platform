//! `STRUCT OVERLAP` with members that are structures or arrays (IEC 61131-3 §6.4.4.7.1 and its
//! example `Com_data`; specification 02 §3.6; specification 44 §6.2): each lies in the backing as
//! the bytes of its own layout, a write through one member is read through every member that
//! shares its bits, and a whole member is copied into and out of the backing member by member.
//! Every expected value is worked out by hand; the 10 ms task first runs at 10 ms (specification 10
//! §4.3); values are in the target's byte order, little-endian on every truST target.
//!
//! The tests need the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`.

use trust_runtime::harness::TestHarness;
use trust_runtime::value::{Duration, Value};

/// IEC §6.4.4.7.1's example types, as the standard writes them.
const COM_TYPES: &str = r#"
TYPE
Com1_data : STRUCT
    head AT %B0 : INT;
    length AT %B2 : USINT := 26;
    flag1 AT %X3.0 : BOOL;
    end AT %B25 : BYTE;
END_STRUCT;
Com2_data : STRUCT OVERLAP
    head AT %B0 : INT;
    length AT %B2 : USINT;
    flag2 AT %X3.3 : BOOL;
    data1 AT %B5 : BYTE;
    data2 AT %B5 : REAL;
    end AT %B19 : BYTE;
END_STRUCT;
Com_data : STRUCT OVERLAP
    C1 AT %B0 : Com1_data;
    C2 AT %B0 : Com2_data;
END_STRUCT;
END_TYPE
"#;

/// The program of `body`, its task and its configuration, compiled.
fn compiled(types: &str, body: &str) -> TestHarness {
    let source = format!(
        "{types}
{body}
CONFIGURATION Cell
RESOURCE Station ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM P WITH Fast : Main;
END_RESOURCE
END_CONFIGURATION
"
    );
    TestHarness::from_source(&source).unwrap_or_else(|error| panic!("must compile: {error}"))
}

/// One activation of the 10 ms task, and the errors of its cycle.
fn activate(harness: &mut TestHarness) -> Vec<String> {
    harness.advance_time(Duration::from_millis(10));
    harness
        .cycle()
        .errors
        .iter()
        .map(ToString::to_string)
        .collect()
}

/// IEC's `Com_data`: `C1` and `C2` lie over the same bytes. `C2.length := 9` is read as
/// `C1.length` (byte 2): 9; `C1.flag1` (bit 3.0) set leaves `C2.flag2` (bit 3.3) FALSE; `C1.end`
/// lies at byte 25, past `C2`. `Copy1 := D.C1` copies the member out: length 9, flag1 TRUE, end
/// 16#3C = 60; `D.C1 := Fresh` copies a `Com1_data` at its initial values in, so `C2.length` reads
/// its 26. Catches a structure member refused (as it was), members laid out by their own offsets
/// instead of their relative addresses (`end` at byte 4), a copy that moves the bytes of one
/// layout into the other, and `C1` and `C2` kept apart.
#[test]
fn iec_com_data_members_share_their_bytes_and_copy_member_by_member() {
    let mut harness = compiled(
        COM_TYPES,
        r#"
PROGRAM Main
VAR
    D : Com_data;
    Copy1 : Com1_data;
    Fresh : Com1_data;
    Len : USINT;
    Flag2 : BOOL;
    Back : USINT;
END_VAR
D.C2.length := USINT#9;
Len := D.C1.length;
D.C1.flag1 := TRUE;
Flag2 := D.C2.flag2;
D.C1.end := BYTE#16#3C;
Copy1 := D.C1;
D.C1 := Fresh;
Back := D.C2.length;
END_PROGRAM
"#,
    );
    let errors = activate(&mut harness);
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(harness.get_output("Len"), Some(Value::USInt(9)));
    assert_eq!(harness.get_output("Flag2"), Some(Value::Bool(false)));
    assert_eq!(harness.get_output("Copy1.length"), Some(Value::USInt(9)));
    assert_eq!(harness.get_output("Copy1.flag1"), Some(Value::Bool(true)));
    assert_eq!(harness.get_output("Copy1.end"), Some(Value::Byte(0x3C)));
    assert_eq!(harness.get_output("Back"), Some(Value::USInt(26)));
}

/// An array over an `LREAL`, the bytes of a value: `1.0` is 16#3FF0000000000000, so byte 7 is
/// 16#3F = 63 and byte 6 16#F0 = 240, read with a variable and a constant index. The next scan's
/// index 8 lies outside `ARRAY[0..7]` and faults with the index and the bounds. Catches an array
/// member refused, elements at the wrong stride or byte order, and an index outside the array
/// read past it instead of faulting.
#[test]
fn an_array_over_a_value_reads_its_bytes_and_checks_its_index() {
    let mut harness = compiled(
        r#"
TYPE
Bytes8 : STRUCT OVERLAP
    raw AT %B0 : ARRAY[0..7] OF BYTE;
    value AT %B0 : LREAL;
END_STRUCT;
END_TYPE
"#,
        r#"
PROGRAM Main
VAR
    V : Bytes8;
    I : INT := 7;
    Top : BYTE;
    Low : BYTE;
END_VAR
V.value := LREAL#1.0;
Top := V.raw[I];
Low := V.raw[6];
I := I + 1;
END_PROGRAM
"#,
    );
    let errors = activate(&mut harness);
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(harness.get_output("Top"), Some(Value::Byte(0x3F)));
    assert_eq!(harness.get_output("Low"), Some(Value::Byte(0xF0)));
    let errors = activate(&mut harness);
    assert!(
        errors
            .iter()
            .any(|error| error.to_ascii_lowercase().contains("index")),
        "index 8 must fault: {errors:?}"
    );
}

/// Specification 29 §1 and specification 02 §3.6: a structure without relative addresses lies in a
/// backing as its own layout, which spans its `SIZEOF`, its end padding included, so an array of it
/// strides by `SIZEOF`, as CODESYS and TwinCAT stride one at pack mode 8. `Pair` (a DINT, then a
/// BOOL: 5 bytes of members, padded to 8) three times: `pairs[1].d := 16#04030201` lies at bytes 8
/// to 11, so byte 8 reads 16#01 and byte 11 16#04, and `pairs[2].b := TRUE` at byte 16 + 4 = 20,
/// which reads 1; byte 5, in the first element's padding, stays 0. `SIZEOF(Pair)` is 8 and
/// `SIZEOF(Held)` 24. Catches an element that spans only to the end of its last member (5 bytes:
/// `pairs[1].d` at bytes 5 to 8, so byte 5 16#01, byte 8 16#04 and byte 11 0, and `pairs[2].b` at
/// byte 14), which `SIZEOF` contradicts.
#[test]
fn an_array_of_a_structure_in_an_overlap_strides_by_its_sizeof() {
    let mut harness = compiled(
        r#"
TYPE
Pair : STRUCT
    d : DINT;
    b : BOOL;
END_STRUCT;
Held : STRUCT OVERLAP
    pairs AT %B0 : ARRAY[0..2] OF Pair;
    raw AT %B0 : ARRAY[0..23] OF BYTE;
END_STRUCT;
END_TYPE
"#,
        r#"
PROGRAM Main
VAR
    H : Held;
    Byte5 : BYTE;
    Byte8 : BYTE;
    Byte11 : BYTE;
    Byte20 : BYTE;
    PairBytes : DINT;
    HeldBytes : DINT;
END_VAR
H.pairs[1].d := DINT#16#04030201;
H.pairs[2].b := TRUE;
Byte5 := H.raw[5];
Byte8 := H.raw[8];
Byte11 := H.raw[11];
Byte20 := H.raw[20];
PairBytes := SIZEOF(Pair);
HeldBytes := SIZEOF(Held);
END_PROGRAM
"#,
    );
    let errors = activate(&mut harness);
    assert!(errors.is_empty(), "{errors:?}");
    for (name, expected) in [
        ("Byte5", 0),
        ("Byte8", 0x01),
        ("Byte11", 0x04),
        ("Byte20", 1),
    ] {
        assert_eq!(
            harness.get_output(name),
            Some(Value::Byte(expected)),
            "{name}"
        );
    }
    assert_eq!(harness.get_output("PairBytes"), Some(Value::DInt(8)));
    assert_eq!(harness.get_output("HeldBytes"), Some(Value::DInt(24)));
}

/// Specification 29 §1 and specification 02 §3.6: a `STRUCT OVERLAP` is aligned to 1, so in a
/// structure it lies at the byte after the member before it. `ByteThenOv` is a `BYTE` and then
/// `Ov4`, a `DINT` at `%B0`: `held.b := 16#AA` lies at byte 0 and `held.o.d := 16#04030201` at
/// bytes 1 to 4, so byte 0 reads 16#AA, byte 1 16#01 and byte 4 16#04, and byte 5, past
/// `ByteThenOv`'s 5 bytes, stays 0. `SIZEOF(ByteThenOv)` is 5 and `SIZEOF(Frame)` 8. Catches
/// `SIZEOF` aligning the overlap at its `DINT` (8, the `DINT` at bytes 4 to 7), which the bytes
/// contradict, and a layout that puts the `DINT` at byte 4 (byte 1 0, byte 4 16#01).
#[test]
fn an_overlap_in_a_structure_lies_at_the_next_byte_as_its_sizeof_counts() {
    let mut harness = compiled(
        r#"
TYPE
Ov4 : STRUCT OVERLAP
    d AT %B0 : DINT;
END_STRUCT;
ByteThenOv : STRUCT
    b : BYTE;
    o : Ov4;
END_STRUCT;
Frame : STRUCT OVERLAP
    held AT %B0 : ByteThenOv;
    raw AT %B0 : ARRAY[0..7] OF BYTE;
END_STRUCT;
END_TYPE
"#,
        r#"
PROGRAM Main
VAR
    F : Frame;
    Byte0 : BYTE;
    Byte1 : BYTE;
    Byte4 : BYTE;
    Byte5 : BYTE;
    HeldBytes : DINT;
    FrameBytes : DINT;
END_VAR
F.held.b := 16#AA;
F.held.o.d := DINT#16#04030201;
Byte0 := F.raw[0];
Byte1 := F.raw[1];
Byte4 := F.raw[4];
Byte5 := F.raw[5];
HeldBytes := SIZEOF(ByteThenOv);
FrameBytes := SIZEOF(Frame);
END_PROGRAM
"#,
    );
    let errors = activate(&mut harness);
    assert!(errors.is_empty(), "{errors:?}");
    for (name, expected) in [
        ("Byte0", 0xAA),
        ("Byte1", 0x01),
        ("Byte4", 0x04),
        ("Byte5", 0),
    ] {
        assert_eq!(
            harness.get_output(name),
            Some(Value::Byte(expected)),
            "{name}"
        );
    }
    assert_eq!(harness.get_output("HeldBytes"), Some(Value::DInt(5)));
    assert_eq!(harness.get_output("FrameBytes"), Some(Value::DInt(8)));
}

/// A string is no member of an overlap: "Overlapping of strings is beyond the scope of this
/// standard" (IEC §6.4.4.7.1). The build refuses it and says why. Catches a string laid over other
/// members without a word.
#[test]
fn a_string_member_of_an_overlap_is_refused_with_the_reason() {
    let source = r#"
TYPE
Texts : STRUCT OVERLAP
    text AT %B0 : STRING[4];
    code AT %B0 : DINT;
END_STRUCT;
END_TYPE
PROGRAM Main
VAR
    T : Texts;
END_VAR
T.code := 1;
END_PROGRAM
CONFIGURATION Cell
RESOURCE Station ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM P WITH Fast : Main;
END_RESOURCE
END_CONFIGURATION
"#;
    let refusal = match TestHarness::from_source(source) {
        Ok(_) => panic!("the build must refuse a string in an overlap"),
        Err(error) => error.to_string(),
    };
    assert!(
        refusal.contains("the member text of STRUCT OVERLAP Texts, a string"),
        "{refusal}"
    );
}
