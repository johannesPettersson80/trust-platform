//! Under the CODESYS profile `:=` into a `REFERENCE TO` writes the variable it names for any value
//! but `NULL` (specification 06 §2, rule 5; docs/IEC_DEVIATIONS.md DEV-031), as CODESYS copies a
//! value whenever references are assigned with `:=`: `Ref1 := Ref2` is `Ref1^ := Ref2^`. A
//! `REF_TO`, and a reference of either spelling under the IEC rules, keep the IEC meaning: a
//! reference assigned to it rebinds it.

use super::*;
use trust_runtime::error::RuntimeError;
use trust_runtime::harness::SourceFile;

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

/// The sources a `REFERENCE TO` copies from, each into its own variable: `REF` of a string, into
/// strings of its length and of a shorter one, of a wide string, of an array and of a structure; a
/// function's result that is a reference to a structure; a method's result of the block's type,
/// which names `THIS`; `THIS` assigned to a reference input; another reference to a block; and,
/// beside them, what binds: a `REF_TO` given a `REFERENCE TO`, a function's `RETURN` of a
/// reference, and a reference to an array of variable length given another that names nothing. A
/// `REFERENCE TO` member of a structure copies as a variable does.
const SOURCES: &str = r#"
TYPE Pair :
STRUCT
    x : INT;
    y : INT;
END_STRUCT
END_TYPE

TYPE Link :
STRUCT
    slot : REFERENCE TO INT;
END_STRUCT
END_TYPE

FUNCTION_BLOCK Counter
VAR_INPUT
    n : INT;
END_VAR
METHOD PUBLIC CopyInto
VAR_INPUT
    into : REFERENCE TO Counter;
END_VAR
into := THIS;
END_METHOD
METHOD PUBLIC Same : Counter
Same := THIS;
END_METHOD
END_FUNCTION_BLOCK

FUNCTION PairOf : REFERENCE TO Pair
VAR_IN_OUT
    p : Pair;
END_VAR
PairOf REF= p;
END_FUNCTION

FUNCTION Back : REFERENCE TO INT
VAR_INPUT
    r : REFERENCE TO INT;
END_VAR
RETURN r;
END_FUNCTION

FUNCTION Rebound : INT
VAR_INPUT
    src : REFERENCE TO ARRAY[*] OF INT;
END_VAR
VAR_OUTPUT
    dst : REFERENCE TO ARRAY[*] OF INT;
END_VAR
dst := src;
Rebound := 1;
END_FUNCTION

PROGRAM Main
VAR
    s1 : STRING := 'a';
    s3 : STRING := 'xyz';
    rs1 : REFERENCE TO STRING;
    s5 : STRING[2];
    rs5 : REFERENCE TO STRING[2];
    w1 : WSTRING := "a";
    w3 : WSTRING := "uvw";
    rw1 : REFERENCE TO WSTRING;
    arr1 : ARRAY[0..1] OF INT;
    arr3 : ARRAY[0..1] OF INT := [5, 6];
    rarr1 : REFERENCE TO ARRAY[0..1] OF INT;
    sa : Pair;
    sb : Pair := (x := 1, y := 2);
    sc : Pair := (x := 3, y := 4);
    sd : Pair;
    rsa : REFERENCE TO Pair;
    rsd : REFERENCE TO Pair;
    h1 : Counter;
    h2 : Counter;
    h3 : Counter;
    h4 : Counter;
    rh : REFERENCE TO Counter;
    rh4 : REFERENCE TO Counter;
    a : INT;
    ra : REFERENCE TO INT;
    pf : REF_TO INT;
    b : INT := 5;
    rb : REFERENCE TO INT;
    c : INT;
    holder : Link;
    y : INT := 4;
    got : INT;
    reboundResult : INT;
    arr1First : INT;
    arr1Second : INT;
    saX : INT;
    saY : INT;
    sdX : INT;
    sdY : INT;
    h2N : INT;
    h3N : INT;
    h4N : INT;
END_VAR
rs1 REF= s1;
rs1 := REF(s3);
rs5 REF= s5;
rs5 := REF(s3);
rw1 REF= w1;
rw1 := REF(w3);
rarr1 REF= arr1;
rarr1 := REF(arr3);
rsa REF= sa;
rsa := PairOf(p := sb);
rsd REF= sd;
rsd := REF(sc);
h1.n := 7;
h2.n := 2;
h3.n := 3;
h4.n := 4;
rh REF= h2;
rh := h1.Same();
h1.CopyInto(into := h3);
rh4 REF= h4;
rh4 := rh;
ra REF= a;
pf := ra;
pf^ := 11;
rb REF= b;
holder.slot REF= c;
holder.slot := rb;
got := Back(r := y);
reboundResult := Rebound();
arr1First := arr1[0];
arr1Second := arr1[1];
saX := sa.x;
saY := sa.y;
sdX := sd.x;
sdY := sd.y;
h2N := h2.n;
h3N := h3.n;
h4N := h4.n;
END_PROGRAM
"#;

// Worked by hand, in one cycle, from specification 06 §2, rule 5. `rs1 := REF(s3)` copies 'xyz'
// into `s1`, and `rs5 := REF(s3)` copies it cut to the two characters of `s5`, 'xy'; `rw1 :=
// REF(w3)` copies "uvw" into `w1`; `rarr1 := REF(arr3)` copies [5, 6] into `arr1`; `rsa := PairOf(p
// := sb)`, whose result names `sb`, copies (1, 2) into `sa`; `rsd := REF(sc)` copies (3, 4) into
// `sd`. With `h1.n` 7: `rh := h1.Same()`, whose result names `h1`, copies `h1` into `h2`, and
// `h1.CopyInto(into := h3)` binds its input to `h3` (specification 06 §3.1) and copies `THIS`,
// `h1`, into it, so `h2.n` and `h3.n` are 7; `rh4 := rh` then copies `h2` into `h4`, so `h4.n` is 7
// too. The `REF_TO` `pf := ra` rebinds `pf` to the variable `ra` names, so `pf^ := 11` writes `a`:
// 11. `holder.slot := rb` copies `b`'s 5 into `c`. `RETURN r` binds `Back`'s result to `y`, so the
// call reads 4. In `Rebound`, called without its input, `dst := src` rebinds `dst` to the nothing
// `src` names, and the call gives 1. Catches each copy taken as a binding (`s1` = 'a', `s5` = '',
// `w1` = "a", `arr1` = [0, 0], `sa` = (0, 0), `sd` = (0, 0), `h2.n` = 2, `h3.n` = 3, `h4.n` = 4,
// `c` = 0), a build that refuses a source that is no variable's name (`REF`, a call, `THIS`) or an
// instance given to a method's reference input, a `REF_TO` or a `RETURN` that copies into the
// reference that names nothing (a null reference), and a reference to an array of variable length
// taken for a copy (a write through `dst`, which names nothing: a null reference, or no build).
#[test]
fn a_reference_to_copies_from_every_source_of_its_type() {
    let session =
        CompileSession::from_source(SOURCES).with_conversion_profile(ConversionProfile::Codesys);
    let mut harness = TestHarness::from_session(session).expect("the CODESYS profile builds it");
    let cycle = harness.cycle();
    assert!(cycle.errors.is_empty(), "{:?}", cycle.errors);
    for (name, value) in [
        ("arr1First", 5),
        ("arr1Second", 6),
        ("saX", 1),
        ("saY", 2),
        ("sdX", 3),
        ("sdY", 4),
        ("h2N", 7),
        ("h3N", 7),
        ("h4N", 7),
        ("a", 11),
        ("c", 5),
        ("got", 4),
        ("reboundResult", 1),
    ] {
        assert_eq!(harness.get_output(name), Some(Value::Int(value)), "{name}");
    }
    assert_eq!(harness.get_output("s1"), Some(Value::String("xyz".into())));
    assert_eq!(harness.get_output("s5"), Some(Value::String("xy".into())));
    assert_eq!(harness.get_output("w1"), Some(Value::WString("uvw".into())));
}

// Specification 06 §2, rule 5: a write through a reference that names nothing fails with a null
// reference at run time, and a copy into a `REFERENCE TO` is such a write. Worked by hand: `ra`
// names nothing, so `ra := rb` ends the cycle with `NullReference`. Catches a copy into a reference
// that names nothing taken for a binding (no error).
#[test]
fn a_copy_into_a_reference_that_names_nothing_fails() {
    let session = CompileSession::from_source(
        r#"
PROGRAM Main
VAR
    b : INT := 5;
    ra : REFERENCE TO INT;
    rb : REFERENCE TO INT;
END_VAR
rb REF= b;
ra := rb;
END_PROGRAM
"#,
    )
    .with_conversion_profile(ConversionProfile::Codesys);
    let mut harness = TestHarness::from_session(session).expect("the CODESYS profile builds it");
    let cycle = harness.cycle();
    assert!(
        matches!(cycle.errors.as_slice(), [RuntimeError::NullReference]),
        "{:?}",
        cycle.errors
    );
}

// Specification 06 §2, rule 5, with a reference type that another file declares: `RefInt` is a
// `REFERENCE TO INT`, so `ra := rb` copies. Worked by hand: `ra := rb` writes `b`'s 5 into `a`, and
// `ra := 6` then writes 6 into `a`: `a` = 6, `b` = 5. Catches the target's type read in another
// file's table of types (`a` = 0 and `b` = 6, as a binding gives, or a build that fails).
#[test]
fn a_reference_type_of_another_file_copies() {
    let session = CompileSession::from_sources(vec![
        SourceFile::with_path("types.st", "TYPE RefInt : REFERENCE TO INT;\nEND_TYPE\n"),
        SourceFile::with_path(
            "main.st",
            r#"
PROGRAM Main
VAR
    a : INT;
    b : INT := 5;
    ra : RefInt;
    rb : RefInt;
END_VAR
ra REF= a;
rb REF= b;
ra := rb;
ra := 6;
END_PROGRAM
"#,
        ),
    ])
    .with_conversion_profile(ConversionProfile::Codesys);
    let mut harness = TestHarness::from_session(session).expect("the CODESYS profile builds it");
    let cycle = harness.cycle();
    assert!(cycle.errors.is_empty(), "{:?}", cycle.errors);
    assert_eq!(harness.get_output("a"), Some(Value::Int(6)));
    assert_eq!(harness.get_output("b"), Some(Value::Int(5)));
}
