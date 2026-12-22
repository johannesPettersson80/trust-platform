//! CODESYS's language forms that the owner admitted on 11 December 2026, so that existing CODESYS
//! code compiles and runs unchanged: the standard blocks named through the library namespace
//! `Standard` (specification 08 §1), a pointer compared with or assigned `0` and a pointer indexed
//! (specification 02 §4.2), an array's address as a `POINTER TO BYTE` (specification 02 §4.4,
//! docs/IEC_DEVIATIONS.md DEV-039) and the integers as wide as an address (specification 02 §1).
//!
//! The tests need the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`.

use trust_runtime::error::RuntimeError;
use trust_runtime::harness::{CompileSession, TestHarness};
use trust_runtime::stdlib::conversions::ConversionProfile;
use trust_runtime::value::{ArrayValue, Duration, Value};

/// `Standard.TON` is the standard `TON`, timed as specification 08 §5 times it: the call that samples
/// the starting edge gives `ET` 0 and each later call, here 5 ms on, adds 5 ms (IEC 61131-3 Ed.3
/// Table 46), so `Q` rises on the third call, when `ET` reaches `PT` = 10 ms. Catches a build that
/// refused the qualified name (an unknown type), or one that bound it to a block that does not time.
#[test]
fn standard_ton_times_as_ton_does() {
    let source = r#"
        PROGRAM Main
        VAR
            fbDelay : Standard.TON;
            start : BOOL;
            done : BOOL;
            elapsed : TIME;
        END_VAR
        fbDelay(IN := start, PT := T#10ms);
        done := fbDelay.Q;
        elapsed := fbDelay.ET;
        END_PROGRAM
    "#;
    let mut harness = TestHarness::from_source(source).expect("Standard.TON builds");

    harness.set_input("start", false);
    harness.cycle();
    harness.assert_eq("done", Value::Bool(false));

    // The call that samples the rising edge: ET 0.
    harness.set_input("start", true);
    harness.advance_time(Duration::from_millis(5));
    harness.cycle();
    harness.assert_eq("done", Value::Bool(false));
    harness.assert_eq("elapsed", Value::Time(Duration::ZERO));

    // 5 ms after the edge: ET 5 ms, below PT.
    harness.advance_time(Duration::from_millis(5));
    harness.cycle();
    harness.assert_eq("done", Value::Bool(false));
    harness.assert_eq("elapsed", Value::Time(Duration::from_millis(5)));

    // 10 ms after the edge: ET reaches PT, and Q rises.
    harness.advance_time(Duration::from_millis(5));
    harness.cycle();
    harness.assert_eq("done", Value::Bool(true));
    harness.assert_eq("elapsed", Value::Time(Duration::from_millis(10)));
}

/// Every spelling of the library's name and every block a program may name through it: the counters
/// and the edge detector count and detect as `CTU` and `R_TRIG` do. Catches a name matched by case
/// (`standard`, `STANDARD`), a block missing from the namespace, or an array of the blocks refused.
#[test]
fn standard_namespace_names_counters_and_edges_in_any_case() {
    let source = r#"
        PROGRAM Main
        VAR
            edge : standard.r_trig;
            counter : STANDARD.CTU;
            pulses : ARRAY[0..1] OF Standard.TP;
            level : BOOL;
            count : INT;
        END_VAR
        edge(CLK := level);
        counter(CU := edge.Q, R := FALSE, PV := 10);
        count := counter.CV;
        END_PROGRAM
    "#;
    let mut harness = TestHarness::from_source(source).expect("Standard.* builds");
    // Two rising edges of `level`, so two counts: the counter counts only on a rising edge of CU.
    for value in [false, true, false, true] {
        harness.set_input("level", value);
        harness.cycle();
    }
    harness.assert_eq("count", 2i16);
}

/// The program of `a_pointer_takes_zero_as_null`.
const ZERO_AS_NULL: &str = r#"
FUNCTION IsNull : BOOL
VAR_INPUT
    p : POINTER TO INT;
END_VAR
IsNull := p = 0;
END_FUNCTION

PROGRAM Main
VAR
    value : INT := 7;
    p : POINTER TO INT := 0;
    initial : BOOL;
    is_zero : BOOL;
    is_set : BOOL;
    check_set : BOOL;
    through : INT;
    cleared : BOOL;
    check_zero : BOOL;
END_VAR
initial := p = 0;
p := ADR(value);
is_zero := p = 0;
is_set := 0 <> p;
check_set := IsNull(p := p);
through := p^;
p := 0;
cleared := p = NULL;
check_zero := IsNull(p := 0);
END_PROGRAM
"#;

/// A pointer compared with `0` and assigned `0` is compared with and set to `NULL`, under both
/// profiles (specification 02 §4.2). Worked by hand, in one scan: `p` is declared with `0`, so
/// `initial` is TRUE; `ADR(value)` sets it, so `is_zero` is FALSE, `is_set` (`0 <> p`) TRUE,
/// `IsNull(p)` FALSE and `p^` reads 7; `p := 0` clears it, so `cleared` (`p = NULL`) is TRUE, and
/// `IsNull(p := 0)` is TRUE. Catches the `0` built as the integer, which no pointer takes, a
/// `p := 0` that leaves the pointer set, and a comparison with `0` that the CODESYS profile takes
/// by value.
#[test]
fn a_pointer_takes_zero_as_null() {
    for profile in [ConversionProfile::Iec, ConversionProfile::Codesys] {
        let session = CompileSession::from_source(ZERO_AS_NULL).with_conversion_profile(profile);
        let mut harness = TestHarness::from_session(session)
            .unwrap_or_else(|error| panic!("{profile:?}: the zero for a pointer builds: {error}"));
        let cycle = harness.cycle();
        assert!(cycle.errors.is_empty(), "{profile:?}: {:?}", cycle.errors);
        for (name, expected) in [
            ("initial", Value::Bool(true)),
            ("is_zero", Value::Bool(false)),
            ("is_set", Value::Bool(true)),
            ("check_set", Value::Bool(false)),
            ("through", Value::Int(7)),
            ("cleared", Value::Bool(true)),
            ("check_zero", Value::Bool(true)),
        ] {
            assert_eq!(
                harness.get_output(name),
                Some(expected),
                "{profile:?}: {name}"
            );
        }
    }
}

/// The ten elements of `a : ARRAY[0..9] OF INT`, as the program's array holds them.
fn ints(values: [i16; 10]) -> Value {
    Value::Array(Box::new(
        ArrayValue::from_untyped_parts(values.into_iter().map(Value::Int).collect(), vec![(0, 9)])
            .expect("valid expected array"),
    ))
}

/// `p[i]` is the element `i` places on from the one `p` points at (specification 02 §4.2). Worked by
/// hand, with `a` holding 10 to 19 at the indices 0 to 9 and `p := ADR(a[2])`: `p[0]` is `a[2]` = 12
/// and `p[7]` is `a[9]` = 19; the loop adds `p[0]` to `p[7]`, the values 12 to 19, whose sum is
/// (12 + 19) x 8 / 2 = 124; and `p[3] := 99` writes `a[5]`, the element 3 places on from `a[2]`,
/// and no other. Catches an index counted from the array's start (`p[0]` would be 10), one that
/// moves by bytes, and a write that lands on a neighbour of the element.
#[test]
fn a_pointer_indexes_the_elements_from_where_it_points() {
    let source = r#"
        PROGRAM Main
        VAR
            a : ARRAY[0..9] OF INT := [10, 11, 12, 13, 14, 15, 16, 17, 18, 19];
            p : POINTER TO INT;
            i : INT;
            first : INT;
            last : INT;
            sum : INT;
        END_VAR
        p := ADR(a[2]);
        first := p[0];
        last := p[7];
        FOR i := 0 TO 7 DO
            sum := sum + p[i];
        END_FOR;
        p[3] := 99;
        END_PROGRAM
    "#;
    let mut harness = TestHarness::from_source(source).expect("a pointer index builds");
    let cycle = harness.cycle();
    assert!(cycle.errors.is_empty(), "{:?}", cycle.errors);
    harness.assert_eq("first", 12i16);
    harness.assert_eq("last", 19i16);
    harness.assert_eq("sum", 124i16);
    harness.assert_eq("a", ints([10, 11, 12, 13, 14, 99, 16, 17, 18, 19]));
}

/// A pointer reaches the whole array it points into, the elements before its target as well as
/// those after it (specification 02 §4.2, specification 44 §7.3).
/// Worked by hand, with `a` holding 10 to 19 at the indices 0 to 9 and `p := ADR(a[5])`: `p[-1]` is
/// `a[4]` = 14, `p[-5]` is `a[0]` = 10 and `p[4]` is `a[9]` = 19; the loop from -5 to 4 adds all ten
/// elements, 10 + 11 + ... + 19 = 145; `p[-2] := 99` writes `a[3]`, the element 2 places back from
/// `a[5]`, and no other; and `q := ADR(p[-3])` points at `a[2]` and reaches the same array, so
/// `q[-2]` is `a[0]` = 10 and `q[7]` is `a[9]` = 19. Catches a pointer that reaches from its target
/// only (`p[-1]` would end the scan), a reach back that stops short of the first element, a write
/// that lands on a neighbour, and `ADR(p[i])` that forgets what lies before the new target.
#[test]
fn a_pointer_reaches_the_elements_before_its_target() {
    let source = r#"
        PROGRAM Main
        VAR
            a : ARRAY[0..9] OF INT := [10, 11, 12, 13, 14, 15, 16, 17, 18, 19];
            p : POINTER TO INT;
            q : POINTER TO INT;
            i : INT;
            before : INT;
            first : INT;
            ahead : INT;
            sum : INT;
            q_first : INT;
            q_last : INT;
        END_VAR
        p := ADR(a[5]);
        before := p[-1];
        first := p[-5];
        ahead := p[4];
        FOR i := -5 TO 4 DO
            sum := sum + p[i];
        END_FOR;
        p[-2] := 99;
        q := ADR(p[-3]);
        q_first := q[-2];
        q_last := q[7];
        END_PROGRAM
    "#;
    let mut harness = TestHarness::from_source(source).expect("a pointer index builds");
    let cycle = harness.cycle();
    assert!(cycle.errors.is_empty(), "{:?}", cycle.errors);
    harness.assert_eq("before", 14i16);
    harness.assert_eq("first", 10i16);
    harness.assert_eq("ahead", 19i16);
    harness.assert_eq("sum", 145i16);
    harness.assert_eq("a", ints([10, 11, 12, 99, 14, 15, 16, 17, 18, 19]));
    harness.assert_eq("q_first", 10i16);
    harness.assert_eq("q_last", 19i16);
}

/// A pointer index outside the object the pointer reaches ends the scan with `IndexOutOfBounds`
/// before any read or write (specification 02 §4.2, specification 44 §7.3). With `p := ADR(a[5])`
/// the pointer reaches the whole array: 5 elements back and 5 on, the indices -5 to 4, so `p[5]` (a
/// place beside the array's end) and `p[-6]` (beside its start) are refused with the details index,
/// -5 and 4, for a read and for a write alike. Catches a read or a write beside the object, a bound
/// taken from the pointee's own size (only `p[0]` would hold), and an index before the array's first
/// element read as the memory before the array.
#[test]
fn a_pointer_index_outside_its_object_ends_the_scan_before_any_access() {
    for index in [5i64, -6] {
        for access in ["value := p[i];", "p[i] := 77;"] {
            let source = format!(
                r#"
                PROGRAM Main
                VAR
                    neighbour_before : INT := 54;
                    a : ARRAY[0..9] OF INT := [10, 11, 12, 13, 14, 15, 16, 17, 18, 19];
                    neighbour : INT := 55;
                    p : POINTER TO INT;
                    i : INT := {index};
                    value : INT := 3;
                END_VAR
                p := ADR(a[5]);
                {access}
                END_PROGRAM
                "#
            );
            let mut harness = TestHarness::from_source(&source).expect("a pointer index builds");
            let cycle = harness.cycle();
            assert_eq!(
                cycle.errors,
                vec![RuntimeError::IndexOutOfBounds {
                    index,
                    lower: -5,
                    upper: 4,
                }],
                "{access} at {index}"
            );
            harness.assert_eq("a", ints([10, 11, 12, 13, 14, 15, 16, 17, 18, 19]));
            harness.assert_eq("neighbour_before", 54i16);
            harness.assert_eq("neighbour", 55i16);
            harness.assert_eq("value", 3i16);
        }
    }
}

/// A pointer to one variable reaches that variable only: with `q := ADR(x)` of an `INT` that is no
/// element of an array, `q[0]` is `x` = 7, and `q[-1]` and `q[1]`, the places beside it, end the
/// scan with `IndexOutOfBounds` for the index and the bounds 0 and 0, leaving the neighbours
/// untouched. Catches a pointer given a reach before its target that its object does not have.
#[test]
fn a_pointer_to_a_variable_reaches_only_that_variable() {
    for index in [-1i64, 1] {
        let source = format!(
            r#"
            PROGRAM Main
            VAR
                before : INT := 6;
                x : INT := 7;
                after : INT := 8;
                q : POINTER TO INT;
                i : INT := {index};
                same : INT;
                value : INT := 3;
            END_VAR
            q := ADR(x);
            same := q[0];
            value := q[i];
            END_PROGRAM
            "#
        );
        let mut harness = TestHarness::from_source(&source).expect("a pointer index builds");
        let cycle = harness.cycle();
        assert_eq!(
            cycle.errors,
            vec![RuntimeError::IndexOutOfBounds {
                index,
                lower: 0,
                upper: 0,
            }],
            "at {index}"
        );
        harness.assert_eq("same", 7i16);
        harness.assert_eq("value", 3i16);
        harness.assert_eq("before", 6i16);
        harness.assert_eq("after", 8i16);
    }
}

/// A pointer that was never set is `NULL`, and the index of `NULL` ends the scan with the error of
/// a `NULL` dereference (specification 02 §4.2): no bounds error, and no read. Catches an index that
/// reads at the offset 0 of an area, or one that reports a bound.
#[test]
fn indexing_a_null_pointer_ends_the_scan_with_a_null_reference() {
    let source = r#"
        PROGRAM Main
        VAR
            p : POINTER TO INT;
            x : INT := 5;
        END_VAR
        x := p[0];
        END_PROGRAM
    "#;
    let mut harness = TestHarness::from_source(source).expect("a pointer index builds");
    let cycle = harness.cycle();
    assert_eq!(cycle.errors, vec![RuntimeError::NullReference]);
    harness.assert_eq("x", 5i16);
}

/// `p[i]` of a pointer to a structure selects its members, writes them, and `ADR(p[i])` is the
/// pointer moved on, which reaches the same object as `p` (specification 02 §4.2, §44 §7.3).
/// Worked by hand: `points` holds the x values 1, 2 and 3; `p := ADR(points[0])`, so `sum_x` is
/// 1 + 2 + 3 = 6; `p[2].y := 30` sets `points[2].y`; `q := ADR(p[1])` points at `points[1]` and
/// reaches all 3 points, one back and one on, so `q[-1].x` is 1, `q[1].x` is 3 and `q[1].x := 7`
/// sets `points[2].x`; `q[2]`, the third point from `points[1]`, is beside the array and ends a
/// second scan with `IndexOutOfBounds` for the index 2 and the bounds -1 and 1. Catches `ADR(p[i])`
/// that reaches as far as `p` does from its target (index 2 would hold), one that forgets the
/// points before its target (`q[-1]` would end the scan), and members read through a copy.
#[test]
fn a_pointer_to_a_structure_selects_members_and_adr_of_an_element_reaches_the_array() {
    let source = r#"
        TYPE Point :
        STRUCT
            x : INT;
            y : INT;
        END_STRUCT
        END_TYPE

        PROGRAM Main
        VAR
            points : ARRAY[0..2] OF Point;
            p : POINTER TO Point;
            q : POINTER TO Point;
            i : INT := 2;
            sum_x : INT;
            back_q : INT;
            from_q : INT;
            x2 : INT;
            y2 : INT;
            past : INT := 9;
        END_VAR
        points[0].x := 1;
        points[1].x := 2;
        points[2].x := 3;
        p := ADR(points[0]);
        sum_x := p[0].x + p[1].x + p[2].x;
        p[2].y := 30;
        q := ADR(p[1]);
        back_q := q[-1].x;
        from_q := q[1].x;
        q[1].x := 7;
        x2 := points[2].x;
        y2 := points[2].y;
        past := q[i].x;
        END_PROGRAM
    "#;
    let mut harness = TestHarness::from_source(source).expect("a pointer to structures builds");
    let cycle = harness.cycle();
    assert_eq!(
        cycle.errors,
        vec![RuntimeError::IndexOutOfBounds {
            index: 2,
            lower: -1,
            upper: 1,
        }]
    );
    harness.assert_eq("sum_x", 6i16);
    harness.assert_eq("back_q", 1i16);
    harness.assert_eq("from_q", 3i16);
    harness.assert_eq("x2", 7i16);
    harness.assert_eq("y2", 30i16);
    harness.assert_eq("past", 9i16);
}

/// `ADR` of an element of an array of variable length reaches the caller's whole array, as `ADR` of an
/// element of any array does (specification 02 §4.2, specification 44 §7.3): from `values[4]` of an
/// `ARRAY[3..6]`, `p[-1]` is 30 and `p[2]` is 60, a write to `p[1]` changes the caller's `values[5]`,
/// and `p[3]` is outside, `IndexOutOfBounds` for the index 3 and the places -1 to 2. Parentheses around
/// the element change nothing: `q[2]` of `ADR((values[3]))` is 50, before the write. Catches a pointer
/// that reaches the one element it was taken of.
#[test]
fn adr_of_an_element_of_an_array_of_variable_length_reaches_the_callers_array() {
    let source = r#"
        FUNCTION PlaceOf : POINTER TO DINT
        VAR_IN_OUT
            given : ARRAY[*] OF DINT;
        END_VAR
        PlaceOf := ADR(given[4]);
        END_FUNCTION

        PROGRAM Main
        VAR
            values : ARRAY[3..6] OF DINT := [30, 40, 50, 60];
            p : POINTER TO DINT;
            q : POINTER TO DINT;
            in_parentheses : DINT;
            before : DINT;
            last : DINT;
            written : DINT;
            past : DINT := 9;
            i : INT := 3;
        END_VAR
        q := ADR((values[3]));
        in_parentheses := q[2];
        p := PlaceOf(given := values);
        before := p[-1];
        last := p[2];
        p[1] := 55;
        written := values[5];
        past := p[i];
        END_PROGRAM
    "#;
    let mut harness = TestHarness::from_source(source).expect("the pointer to the element builds");
    let cycle = harness.cycle();
    assert_eq!(
        cycle.errors,
        vec![RuntimeError::IndexOutOfBounds {
            index: 3,
            lower: -1,
            upper: 2,
        }]
    );
    harness.assert_eq("in_parentheses", 50i32);
    harness.assert_eq("before", 30i32);
    harness.assert_eq("last", 60i32);
    harness.assert_eq("written", 55i32);
    harness.assert_eq("past", 9i32);
}

/// `p[i][j]` of a `POINTER TO ARRAY` indexes the array first and then its element (specification 02
/// §4.2). `rows` holds two rows of three `INT`; `pr := ADR(rows[0])` reaches both, so `pr[1][2]` is
/// `rows[1][2]` = 42 and `pr[2]` is beside them: `IndexOutOfBounds` for the index 2 and the bounds 0
/// and 1, where `pr[0][3]` is refused by the row's own bounds 0 and 2 in a second scan. Catches an
/// index list read as two dimensions of one array, and a row index not bounded by the pointer.
#[test]
fn a_pointer_to_an_array_indexes_the_array_and_then_its_element() {
    let rows = r#"
        TYPE Row : ARRAY[0..2] OF INT; END_TYPE

        PROGRAM Main
        VAR
            rows : ARRAY[0..1] OF Row;
            pr : POINTER TO Row;
            i : INT := {i};
            j : INT := {j};
            cell : INT := 1;
        END_VAR
        rows[1][2] := 42;
        pr := ADR(rows[0]);
        cell := pr[i][j];
        END_PROGRAM
    "#;
    let run = |i: i64, j: i64| {
        let source = rows
            .replace("{i}", &i.to_string())
            .replace("{j}", &j.to_string());
        let mut harness = TestHarness::from_source(&source).expect("a pointer to rows builds");
        let cycle = harness.cycle();
        (cycle.errors, harness.get_output("cell"))
    };
    assert_eq!(run(1, 2), (vec![], Some(Value::Int(42))));
    assert_eq!(
        run(2, 0),
        (
            vec![RuntimeError::IndexOutOfBounds {
                index: 2,
                lower: 0,
                upper: 1,
            }],
            Some(Value::Int(1))
        )
    );
    assert_eq!(
        run(0, 3),
        (
            vec![RuntimeError::IndexOutOfBounds {
                index: 3,
                lower: 0,
                upper: 2,
            }],
            Some(Value::Int(1))
        )
    );
}

/// Under the CODESYS profile a pointer to a string's bytes indexes them (docs/IEC_DEVIATIONS.md
/// DEV-039): `p := ADR(s)` of `STRING[8]` names bytes 0 to 7, so `p[2]` is 'C' = 67 and `p[8]` ends
/// the scan with `IndexOutOfBounds` for the index 8 and the bounds 0 and 7, where CODESYS reads on
/// into the memory after the string. Catches an index that moves the string's bytes by the string's
/// 2-byte length header, and one that reaches past the capacity.
#[test]
fn a_pointer_to_a_strings_bytes_indexes_them_up_to_the_capacity() {
    let source = r#"
        PROGRAM Main
        VAR
            s : STRING[8] := 'ABCDEFGH';
            p : POINTER TO BYTE;
            i : INT := 8;
            third : BYTE;
            beyond : BYTE := 1;
        END_VAR
        p := ADR(s);
        third := p[2];
        beyond := p[i];
        END_PROGRAM
    "#;
    let session =
        CompileSession::from_source(source).with_conversion_profile(ConversionProfile::Codesys);
    let mut harness = TestHarness::from_session(session).expect("a pointer to bytes builds");
    let cycle = harness.cycle();
    assert_eq!(
        cycle.errors,
        vec![RuntimeError::IndexOutOfBounds {
            index: 8,
            lower: 0,
            upper: 7,
        }]
    );
    harness.assert_eq("third", Value::Byte(67));
    harness.assert_eq("beyond", Value::Byte(1));
}

/// Under the CODESYS profile `ADR(array)` is a pointer to the array's bytes from the first, which
/// reaches all of them (specification 02 §4.4, specification 44 §7.3; docs/IEC_DEVIATIONS.md
/// DEV-039). Worked by hand, with `words` holding 258, -2, 3 and 4, in the 8 bytes little-endian:
/// 258 = 16#0102 is 2, 1; -2 = 16#FFFE is 254, 255; 3 is 3, 0; 4 is 4, 0. So `p[0]` is 2, `p[1]` is
/// 1, the eight bytes add up to 2 + 1 + 254 + 255 + 3 + 0 + 4 + 0 = 519, `p[4] := 9` makes
/// `words[2]` 16#0009 = 9, and `p[8]`, the byte after the array, ends the scan with
/// `IndexOutOfBounds` for the index 8 and the bounds 0 and 7, leaving `beyond` at 1. Catches a
/// pointer that reaches the first element only (`p[1]` would fault), one that reaches past the array
/// into the next variable, and bytes taken in another order than the memory's.
#[test]
fn an_arrays_address_is_a_pointer_to_its_bytes() {
    let source = r#"
        PROGRAM Main
        VAR
            words : ARRAY[0..3] OF INT := [258, -2, 3, 4];
            p : POINTER TO BYTE;
            i : INT;
            n : INT := 8;
            low : BYTE;
            high : BYTE;
            total : UDINT;
            third : INT;
            beyond : BYTE := 1;
        END_VAR
        p := ADR(words);
        low := p[0];
        high := p[1];
        FOR i := 0 TO 7 DO
            total := total + BYTE_TO_UDINT(p[i]);
        END_FOR;
        p[4] := 9;
        third := words[2];
        beyond := p[n];
        END_PROGRAM
    "#;
    let session =
        CompileSession::from_source(source).with_conversion_profile(ConversionProfile::Codesys);
    let mut harness = TestHarness::from_session(session).expect("the array's address builds");
    let cycle = harness.cycle();
    assert_eq!(
        cycle.errors,
        vec![RuntimeError::IndexOutOfBounds {
            index: 8,
            lower: 0,
            upper: 7,
        }]
    );
    harness.assert_eq("low", Value::Byte(2));
    harness.assert_eq("high", Value::Byte(1));
    harness.assert_eq("total", Value::UDInt(519));
    harness.assert_eq("third", 9i16);
    harness.assert_eq("beyond", Value::Byte(1));
}

/// A function that takes a buffer as CODESYS code writes it: `Fill(ADR(buffer), SIZEOF(buffer))`
/// with a `POINTER TO BYTE` and its size writes every byte, and the array holds them. Worked by
/// hand: the function sets byte `i` to `i + 1`, so the 6-byte array of `UINT` holds 16#0201,
/// 16#0403 and 16#0605, which read as 513, 1027 and 1541. Catches a pointer taken from the
/// argument that reaches only the first element, and a size that is not the array's bytes.
#[test]
fn an_arrays_address_passes_a_buffer_to_a_function() {
    let source = r#"
        FUNCTION Fill : UDINT
        VAR_INPUT
            data : POINTER TO BYTE;
            size : UDINT;
        END_VAR
        VAR
            i : UDINT;
        END_VAR
        FOR i := 0 TO size - 1 DO
            data[i] := UDINT_TO_BYTE(i + 1);
        END_FOR;
        Fill := size;
        END_FUNCTION

        PROGRAM Main
        VAR
            buffer : ARRAY[0..2] OF UINT;
            written : UDINT;
            first : UINT;
            second : UINT;
            third : UINT;
        END_VAR
        written := Fill(data := ADR(buffer), size := SIZEOF(buffer));
        first := buffer[0];
        second := buffer[1];
        third := buffer[2];
        END_PROGRAM
    "#;
    let session =
        CompileSession::from_source(source).with_conversion_profile(ConversionProfile::Codesys);
    let mut harness = TestHarness::from_session(session).expect("the buffer function builds");
    let cycle = harness.cycle();
    assert!(cycle.errors.is_empty(), "{:?}", cycle.errors);
    harness.assert_eq("written", Value::UDInt(6));
    harness.assert_eq("first", Value::UInt(513));
    harness.assert_eq("second", Value::UInt(1027));
    harness.assert_eq("third", Value::UInt(1541));
}

/// A program that uses all five forms, as CODESYS code that scans a received buffer does, and
/// stops where the buffer ends (specification 02 §1, §4.2 and §4.4, specification 08 §1; the owner's
/// decisions of 11 December 2026). Worked by hand: `delay` is `Standard.TON` with `PT` 10 ms, so
/// its `Q` rises on the third call after the starting edge (specification 08 §5); `p := ADR(buffer)`
/// is a `POINTER TO BYTE` to the 8 bytes 10, 20, ..., 80; `unset := 0` is `NULL`, so `p <> 0` and
/// `unset = 0` both hold; the loop adds `p[0]` to `p[7]` as `__UXINT`: 10 + 20 + 30 + 40 + 50 + 60 +
/// 70 + 80 = 360, which `TO___XWORD` makes the `__XWORD` 360; `p[7]` is 80. Then `pick` is 8, one
/// past the buffer: the cycle ends with `IndexOutOfBounds` for the index 8 and the bounds 0 and 7,
/// and `last` keeps 80, so that no byte beside the buffer was read. Catches any one of the five
/// forms failing to build with the others, a sum that misses a byte or adds one beside the buffer,
/// and an index that is not bounded to the buffer.
#[test]
fn a_program_that_uses_all_five_forms_runs_and_stops_at_the_end_of_its_buffer() {
    let source = r#"
        PROGRAM Main
        VAR
            delay : Standard.TON;
            start : BOOL;
            ready : BOOL;
            buffer : ARRAY[0..7] OF BYTE := [10, 20, 30, 40, 50, 60, 70, 80];
            p : POINTER TO BYTE;
            unset : POINTER TO BYTE;
            i : __XINT;
            total : __UXINT;
            bits : __XWORD;
            pick : DINT := 7;
            named : BOOL;
            unnamed : BOOL;
            last : BYTE;
        END_VAR
        delay(IN := start, PT := T#10ms);
        ready := delay.Q;
        p := ADR(buffer);
        unset := 0;
        named := p <> 0;
        unnamed := unset = 0;
        total := 0;
        FOR i := 0 TO 7 DO
            total := total + TO___UXINT(BYTE_TO_USINT(p[i]));
        END_FOR;
        bits := TO___XWORD(total);
        last := p[pick];
        END_PROGRAM
    "#;
    let session =
        CompileSession::from_source(source).with_conversion_profile(ConversionProfile::Codesys);
    let mut harness = TestHarness::from_session(session).expect("the five forms build together");

    harness.set_input("start", false);
    harness.cycle();
    harness.set_input("start", true);
    for _ in 0..3 {
        harness.advance_time(Duration::from_millis(5));
        let cycle = harness.cycle();
        assert!(cycle.errors.is_empty(), "{:?}", cycle.errors);
    }
    harness.assert_eq("ready", Value::Bool(true));
    harness.assert_eq("named", Value::Bool(true));
    harness.assert_eq("unnamed", Value::Bool(true));
    harness.assert_eq("total", Value::ULInt(360));
    harness.assert_eq("bits", Value::LWord(360));
    harness.assert_eq("last", Value::Byte(80));

    harness.set_input("pick", 8i32);
    let cycle = harness.cycle();
    assert_eq!(
        cycle.errors,
        vec![RuntimeError::IndexOutOfBounds {
            index: 8,
            lower: 0,
            upper: 7,
        }]
    );
    harness.assert_eq("last", Value::Byte(80));
}
