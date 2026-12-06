//! Under the CODESYS profile `:=` into a `REFERENCE TO` writes the variable it names for any value
//! but `NULL` (specification 06 §2, rule 5; docs/IEC_DEVIATIONS.md DEV-031), as CODESYS copies a
//! value whenever references are assigned with `:=`: `Ref1 := Ref2` is `Ref1^ := Ref2^`. A
//! `REF_TO`, and a reference of either spelling under the IEC rules, keep the IEC meaning: a
//! reference assigned to it rebinds it.

use super::*;

/// CODESYS's `Ref1 := Ref2` on two `REFERENCE TO INT`, two `REFERENCE TO` a structure, two
/// `REFERENCE TO STRING` and two `REFERENCE TO` an array, and a `REFERENCE TO` a block given an
/// instance; the same on two `REF_TO`; a `REFERENCE TO` given a `REF_TO`; a function's
/// `REFERENCE TO` result, bound with `REF=` and then assigned a reference; and `NULL`.
const COPIES: &str = r#"
TYPE Pair :
STRUCT
    x : INT;
    y : INT;
END_STRUCT
END_TYPE

FUNCTION_BLOCK Counter
VAR_INPUT
    n : INT;
END_VAR
END_FUNCTION_BLOCK

FUNCTION Pick : REFERENCE TO INT
VAR_INPUT
    into : REFERENCE TO INT;
    source : REFERENCE TO INT;
END_VAR
Pick REF= into;
Pick := source;
END_FUNCTION

PROGRAM Main
VAR
    a : INT;
    b : INT := 5;
    ra : REFERENCE TO INT;
    rb : REFERENCE TO INT;
    sa : Pair;
    sb : Pair := (x := 1, y := 2);
    rsa : REFERENCE TO Pair;
    rsb : REFERENCE TO Pair;
    h1 : Counter;
    h2 : Counter;
    rh : REFERENCE TO Counter;
    c : INT;
    d : INT;
    pc : REF_TO INT;
    pd : REF_TO INT;
    e : INT;
    f : INT := 3;
    pf : REF_TO INT;
    t : INT;
    u : INT := 6;
    picked : INT;
    s1 : STRING := 'a';
    s2 : STRING := 'bc';
    rs1 : REFERENCE TO STRING;
    rs2 : REFERENCE TO STRING;
    arr1 : ARRAY[0..1] OF INT;
    arr2 : ARRAY[0..1] OF INT := [3, 4];
    rarr1 : REFERENCE TO ARRAY[0..1] OF INT;
    rarr2 : REFERENCE TO ARRAY[0..1] OF INT;
    arr1First : INT;
    arr1Second : INT;
    cleared : BOOL;
    saX : INT;
    saY : INT;
    sbX : INT;
    sbY : INT;
    h1N : INT;
    h2N : INT;
END_VAR
ra REF= a;
rb REF= b;
ra := rb;
ra := 7;
rsa REF= sa;
rsb REF= sb;
rsa := rsb;
rsa.x := 9;
rh REF= h1;
h2.n := 2;
rh := h2;
rh.n := 10;
pc := REF(c);
pd := REF(d);
pc := pd;
pc^ := 8;
ra REF= e;
pf := REF(f);
ra := pf;
picked := Pick(into := t, source := u);
rs1 REF= s1;
rs2 REF= s2;
rs1 := rs2;
rarr1 REF= arr1;
rarr2 REF= arr2;
rarr1 := rarr2;
ra := NULL;
cleared := NOT __ISVALIDREF(ra);
saX := sa.x;
saY := sa.y;
sbX := sb.x;
sbY := sb.y;
h1N := h1.n;
h2N := h2.n;
arr1First := arr1[0];
arr1Second := arr1[1];
END_PROGRAM
"#;

// Worked by hand, in one cycle, from CODESYS's rule that `Ref1 := Ref2` writes the value `Ref2`
// names where `Ref1` points. `ra := rb` writes `b`'s 5 into `a`, and `ra := 7` then writes 7 into
// `a`: `a` = 7, `b` = 5. `rsa := rsb` copies `sb` (1, 2) into `sa`, and `rsa.x := 9` writes into
// `sa`: `sa` = (9, 2), `sb` = (1, 2). `rh := h2` copies `h2`, whose `n` is 2, into `h1`, and
// `rh.n := 10` writes into `h1`: `h1.n` = 10, `h2.n` = 2. The `REF_TO` `pc := pd` rebinds `pc` to
// `d`, so `pc^ := 8` writes `d`: `c` = 0, `d` = 8. `ra`, bound to `e`, given the `REF_TO` `pf`
// copies `f`'s 3 into `e`: `e` = 3. `Pick`'s result, bound to `t`, assigned `source` copies `u`'s 6
// into `t`, and the call reads 6 through the result: `t` = 6, `u` = 6, `picked` = 6. `rs1 := rs2`
// copies `s2`'s 'bc' into `s1`, and `rarr1 := rarr2` copies `arr2`'s [3, 4] into `arr1`. `NULL`
// clears `ra`: `cleared`. Catches each reference assignment rebinding its target, as before G471b
// (`a` = 0 and `b` = 7, `sa` = (0, 0) and `sb` = (9, 2), `h1.n` = 0 and `h2.n` = 10, `e` = 0,
// `t` = 0, `s1` = 'a', `arr1` = [0, 0]), the copy applied to a `REF_TO` (a null reference at
// `pc := REF(c)`), and `NULL` written through the reference.
#[test]
fn a_reference_to_copies_what_it_is_assigned_where_a_ref_to_rebinds() {
    let session =
        CompileSession::from_source(COPIES).with_conversion_profile(ConversionProfile::Codesys);
    let mut harness = TestHarness::from_session(session).expect("the CODESYS profile builds it");
    let cycle = harness.cycle();
    assert!(cycle.errors.is_empty(), "{:?}", cycle.errors);
    for (name, value) in [
        ("a", 7),
        ("b", 5),
        ("saX", 9),
        ("saY", 2),
        ("sbX", 1),
        ("sbY", 2),
        ("h1N", 10),
        ("h2N", 2),
        ("c", 0),
        ("d", 8),
        ("e", 3),
        ("f", 3),
        ("t", 6),
        ("u", 6),
        ("picked", 6),
        ("arr1First", 3),
        ("arr1Second", 4),
    ] {
        assert_eq!(harness.get_output(name), Some(Value::Int(value)), "{name}");
    }
    assert_eq!(harness.get_output("s1"), Some(Value::String("bc".into())));
    assert_eq!(harness.get_output("s2"), Some(Value::String("bc".into())));
    assert_eq!(harness.get_output("cleared"), Some(Value::Bool(true)));
}

// Specification 06 §2, rule 5: under the IEC rules `:=` rebinds a `REFERENCE TO` as it rebinds a
// `REF_TO`. Worked by hand: `ra := rb` makes `ra` name `b`, so `ra^ := 7` writes 7 into `b`, and
// `a` keeps its 0. Catches the CODESYS copy applied under the IEC rules (`a` = 7 and `b` = 5).
#[test]
fn the_iec_rules_rebind_a_reference_to_assigned_a_reference() {
    let session = CompileSession::from_source(
        r#"
PROGRAM Main
VAR
    a : INT;
    b : INT := 5;
    ra : REFERENCE TO INT;
    rb : REFERENCE TO INT;
END_VAR
ra REF= a;
rb REF= b;
ra := rb;
ra^ := 7;
END_PROGRAM
"#,
    );
    let mut harness = TestHarness::from_session(session).expect("the IEC rules build it");
    let cycle = harness.cycle();
    assert!(cycle.errors.is_empty(), "{:?}", cycle.errors);
    assert_eq!(harness.get_output("a"), Some(Value::Int(0)));
    assert_eq!(harness.get_output("b"), Some(Value::Int(7)));
}
