//! The address-width integers in the generated code (specification 02 §1, "Address-Width Integers";
//! specification 44 §6.2). A value of `__XINT`, `__UXINT` or `__XWORD` is made in a few places, and
//! each gives it the library's check of its type, which decides by the width of the target the code
//! is compiled for (`lib::address_int`, `lib::address_uint`, `lib::address_bits`, and the bit
//! functions of the address width). The tests read the checks the generator writes, in order, for
//! one statement each; the library's tests prove what each check does at 32 and at 64 bits, and
//! `tests/address_width_integers.rs` runs the programs, on a 32-bit target too.
//!
//! The generated code is the same for every target, so a computer's output shows what a chip's holds.

use trust_runtime_core::native::image::Target;

use super::super::front::Front;
use super::super::prepare::{generate, Generation};
use crate::harness::SourceFile;
use trust_hir::Dialect;

/// The POUs of every test program: a function that takes the three types, and a function block that
/// takes one and gives a `LINT`.
const POUS: &str = "
FUNCTION Take : BOOL
VAR_INPUT
    n : __XINT;
    m : __UXINT;
    k : __XWORD;
END_VAR
Take := TRUE;
END_FUNCTION

FUNCTION_BLOCK Block
VAR_INPUT
    n : __XINT;
END_VAR
VAR_OUTPUT
    o : LINT;
END_VAR
o := n;
END_FUNCTION_BLOCK
";

/// The functions that return the type, which only the test of a function's result has: `Wide`
/// assigns its result, `Early` gives it by `RETURN`, which the CODESYS rules allow.
const RESULTS: &str = "
FUNCTION Wide : __XINT
VAR_INPUT
    p : LINT;
END_VAR
Wide := p;
END_FUNCTION

FUNCTION Early : __XINT
VAR_INPUT
    p : LINT;
END_VAR
RETURN p;
END_FUNCTION
";

/// The variables of every test program: the three types, the 64-bit types and some narrower ones.
const VARIABLES: &str = "
    a : __XINT;
    b : __XINT;
    c : __XINT;
    u : __UXINT;
    v : __UXINT;
    x : __XWORD;
    y : __XWORD;
    z : __XWORD;
    big : LINT;
    ubig : ULINT;
    lw : LWORD;
    d : DINT;
    ud : UDINT;
    dw : DWORD;
    r : REAL;
    flag : BOOL;
    fb : Block;
";

/// The Rust of the project whose program has the statements `body`, generated for a computer.
fn generated(profile: Dialect, pous: &str, variables: &str, body: &str) -> String {
    let text = format!(
        "{pous}\nPROGRAM Main\nVAR\n{variables}\nEND_VAR\n{body}\nEND_PROGRAM\n\n\
         CONFIGURATION Cell\nRESOURCE Station ON PLC\n    \
         TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);\n    \
         PROGRAM M WITH Fast : Main;\nEND_RESOURCE\nEND_CONFIGURATION\n"
    );
    let sources = [SourceFile::with_path("src/main.st", text.as_str())];
    let front = Front::analyze(&sources, &[], profile)
        .unwrap_or_else(|error| panic!("the test project checks: {error:?}\n{text}"));
    let prepared = generate(&front, &[], Generation::for_target(Target::X86_64), false)
        .unwrap_or_else(|error| panic!("the test project generates: {error:?}\n{text}"));
    prepared.generated.source.clone()
}

/// The library's address-width functions that `source` calls, in the order it calls them.
fn checks(source: &str) -> Vec<&str> {
    source
        .match_indices("lib::address_")
        .map(|(at, _)| {
            let rest = &source[at + "lib::".len()..];
            &rest[..rest.find('(').unwrap_or(rest.len())]
        })
        .collect()
}

/// `text` over the 64-bit types that the three stand for.
fn plain(text: &str) -> String {
    text.replace("__UXINT", "ULINT")
        .replace("__XINT", "LINT")
        .replace("__XWORD", "LWORD")
}

/// Each statement of `cases` in a program of its own: the checks its generated code calls.
fn assert_checks(profile: Dialect, cases: &[(&str, &[&str])]) {
    for (statement, expected) in cases {
        let source = generated(profile, POUS, VARIABLES, statement);
        assert_eq!(checks(&source), *expected, "{statement}\n{source}");
    }
}

/// An operator's result is checked as the type its operands are of: an `__XINT` or a `__UXINT` that
/// leaves the range is an `Overflow` on a 32-bit target (specification 05 §3). An operand of a type
/// of at most 32 bits that the type holds (`DINT` with an `__XINT`) and an untyped literal join the
/// operation; one of a 64-bit type (`LINT`) makes it a 64-bit operation, which the assignment
/// checks. trust-hir types each result as the 64-bit type, so a check taken from its type would be
/// missing from every one of these. A comparison and a bit operator make no value that can leave
/// the range, so they have none.
#[test]
fn an_operators_result_is_checked_as_the_type_of_its_operands() {
    let int = &["address_int"][..];
    assert_checks(
        Dialect::Iec,
        &[
            ("a := b + c;", int),
            ("a := b - c;", int),
            ("a := b * c;", int),
            ("a := b / c;", int),
            ("a := b MOD c;", int),
            ("a := -b;", int),
            ("a := b + 1;", int),
            ("a := (b + c) * 2;", &["address_int", "address_int"]),
            ("u := v + 1;", &["address_uint"]),
            ("u := v * u;", &["address_uint"]),
            ("big := b + c;", int),
            ("a := b + big;", int),
            ("flag := b + d > 7;", int),
            ("flag := d - c > 7;", int),
            ("flag := v + ud > 7;", &["address_uint"]),
            ("flag := b + big > 7;", &[]),
            ("flag := b + c > 7;", int),
            ("flag := b > c;", &[]),
        ],
    );
    // A `__XWORD` keeps the low-order bits of an arithmetic result, which the CODESYS rules allow
    // for bit strings; its bit operators need no check.
    assert_checks(
        Dialect::Codesys,
        &[
            ("x := y + z;", &["address_bits"]),
            ("x := y * 3;", &["address_bits"]),
            ("x := y AND z;", &[]),
            ("x := y OR 16#F0;", &[]),
            ("x := y XOR z;", &[]),
        ],
    );
}

/// A value assigned to a variable of the type is checked as the type when it can lie outside 32
/// bits: a `LINT`, a `ULINT`, an `LWORD`, a literal beyond them. A value of the type itself, of a
/// type of at most 32 bits, and a literal within them need no check on any target, so that the code
/// of a program that never leaves 32 bits is what it was. A variable of a 64-bit type takes its
/// value as it did.
#[test]
fn an_assignment_is_checked_as_the_type_it_stores_into() {
    let int = &["address_int"][..];
    let uint = &["address_uint"][..];
    let bits = &["address_bits"][..];
    assert_checks(
        Dialect::Iec,
        &[
            ("a := big;", int),
            ("a := 5;", &[]),
            ("a := -5;", &[]),
            ("a := 2147483647;", &[]),
            ("a := 2147483648;", int),
            ("a := -2147483648;", &[]),
            ("a := -2147483649;", int),
            ("a := d;", &[]),
            ("a := b;", &[]),
            ("u := 4294967295;", &[]),
            ("u := 4294967296;", uint),
            ("u := ubig;", uint),
            ("u := v;", &[]),
            ("x := 16#FFFF_FFFF;", &[]),
            ("x := 16#1_0000_0000;", bits),
            ("x := lw;", bits),
            ("x := dw;", &[]),
            ("big := a;", &[]),
            ("big := 4294967296;", &[]),
        ],
    );
}

/// A literal that trust-hir types as the type of the operand it meets is checked where it stands,
/// so that `a < 4294967296` is an `Overflow` on a 32-bit target, where no variable of the type can
/// be compared with it, and not a comparison that is always true. A literal within 32 bits is the
/// same on every target and is left as it is.
#[test]
fn a_literal_beyond_32_bits_is_checked_where_it_is_compared() {
    let source = generated(Dialect::Iec, POUS, VARIABLES, "flag := a < 4294967296;");
    assert_eq!(checks(&source), ["address_int"], "{source}");
    assert!(
        source.contains("lib::address_int(cx, 4294967296i64)"),
        "the literal is the one checked: {source}"
    );
    assert_checks(
        Dialect::Iec,
        &[
            ("flag := a < 5;", &[]),
            ("flag := u > 4294967295;", &[]),
            ("flag := u > 4294967296;", &["address_uint"]),
            ("flag := x = 16#1_0000_0000;", &["address_bits"]),
        ],
    );
}

/// An argument for an input of the type, and a value given to an input of a function block, is
/// checked as an assignment is, and an output is checked on its way to a variable of the type. A
/// call whose arguments are of the type already, or lie within 32 bits, has no check.
#[test]
fn an_argument_and_an_output_are_checked_as_the_type_they_become() {
    assert_checks(
        Dialect::Iec,
        &[
            (
                "flag := Take(big, ubig, lw);",
                &["address_int", "address_uint", "address_bits"],
            ),
            ("flag := Take(a, u, x);", &[]),
            ("flag := Take(5, 6, 7);", &[]),
            (
                "flag := Take(4294967296, 4294967296, 16#1_0000_0000);",
                &["address_int", "address_uint", "address_bits"],
            ),
            ("fb(n := big);", &["address_int"]),
            ("fb(n := a);", &[]),
            ("fb(n := 1, o => a);", &["address_int"]),
        ],
    );
}

/// An explicit conversion into one of the types converts as the 64-bit type does and then goes into
/// 32 bits as a conversion into `DINT`, `UDINT` or `DWORD` does (specification 07 §2.11): the IEC
/// rules check the range, the CODESYS rules keep the low-order bits, a bit string converts by its
/// bits under both, and a `__XWORD` keeps them under both. A conversion from a type of at most 32
/// bits that the type holds, or from the type itself, has none.
#[test]
fn a_conversion_into_the_type_goes_into_32_bits_by_the_projects_rules() {
    assert_checks(
        Dialect::Iec,
        &[
            ("a := TO___XINT(big);", &["address_int"]),
            ("a := LINT_TO___XINT(big);", &["address_int"]),
            ("a := DINT_TO___XINT(d);", &[]),
            ("a := REAL_TO___XINT(r);", &["address_int"]),
            ("a := TO___XINT(b);", &[]),
            ("u := TO___UXINT(big);", &["address_uint"]),
            ("u := ULINT_TO___UXINT(ubig);", &["address_uint"]),
            ("x := TO___XWORD(big);", &["address_bits"]),
            ("a := LWORD_TO___XINT(lw);", &["address_int_cut"]),
            ("u := LWORD_TO___UXINT(lw);", &["address_bits"]),
            ("x := LWORD_TO___XWORD(lw);", &["address_bits"]),
        ],
    );
    assert_checks(
        Dialect::Codesys,
        &[
            ("a := TO___XINT(big);", &["address_int_cut"]),
            ("a := REAL_TO___XINT(r);", &["address_int_cut"]),
            ("a := DINT_TO___XINT(d);", &[]),
            ("u := TO___UXINT(big);", &["address_bits"]),
            ("x := TO___XWORD(big);", &["address_bits"]),
            ("a := LWORD_TO___XINT(lw);", &["address_int_cut"]),
        ],
    );
}

/// `NOT`, `SHL`, `SHR`, `ROL` and `ROR` of a `__XWORD` work in the address width, so that a 32-bit
/// target gives `ROL(16#8000_0001, 1) = 16#0000_0003` and `NOT 16#FF = 16#FFFF_FF00`. The same
/// functions of an `LWORD` are the bit string's own, and `AND`, `OR` and `XOR` need no width.
#[test]
fn the_bit_functions_of_an_xword_work_in_the_address_width() {
    assert_checks(
        Dialect::Iec,
        &[
            ("x := NOT y;", &["address_not"]),
            ("x := SHL(y, 3);", &["address_shl"]),
            ("x := SHR(y, 3);", &["address_shr"]),
            ("x := ROL(y, 1);", &["address_rol"]),
            ("x := ROR(y, 1);", &["address_ror"]),
            ("x := NOT (y AND z);", &["address_not"]),
            ("x := ROL(NOT y, 1);", &["address_not", "address_rol"]),
            ("x := y AND z;", &[]),
            ("lw := NOT lw;", &[]),
            ("lw := ROL(lw, 1);", &[]),
        ],
    );
}

/// Under the CODESYS rules the bit operators and functions take the integers too (specification 05
/// §4.3; specification 07 §4 and §5). The bits of an `__XINT` and of a `__UXINT` move within the
/// address width: on a 32-bit target `SHL(16#8000_0001, 1)` of a `__UXINT` is 2, and the shifted
/// bits of an `__XINT` are read as a number of 32 bits (`address_int_cut`). `SHR` of an `__XINT`,
/// which fills with the sign, and its `NOT`, `-1 - value`, stay in its range. An `__XINT` beside a
/// `__XWORD` is extended to 64 bits, so that the store cuts the result.
#[test]
fn the_bit_functions_of_an_address_width_integer_work_in_the_address_width() {
    assert_checks(
        Dialect::Codesys,
        &[
            ("u := NOT v;", &["address_not"]),
            ("u := SHL(v, 3);", &["address_shl"]),
            ("u := SHR(v, 3);", &["address_shr"]),
            ("u := ROL(v, 1);", &["address_rol"]),
            ("u := ROR(v, 1);", &["address_ror"]),
            ("a := SHL(b, 3);", &["address_int_cut", "address_shl"]),
            ("a := ROL(b, 1);", &["address_int_cut", "address_rol"]),
            ("a := ROR(b, 1);", &["address_int_cut", "address_ror"]),
            ("a := SHR(b, 3);", &[]),
            ("a := NOT b;", &[]),
            ("a := b AND c;", &[]),
            ("x := y OR b;", &["address_bits"]),
            ("big := SHL(big, 1);", &[]),
            ("ubig := NOT ubig;", &[]),
        ],
    );
}

/// The standard functions that compute a number check their result as the operators do: `ADD`,
/// `SUB`, `MUL`, `DIV`, `MOD` and `ABS` of the type, where `ABS` of the least `__XINT` is one past
/// the greatest. A function that gives one of its inputs, `MAX`, has no check.
#[test]
fn an_arithmetic_function_is_checked_as_the_operators_are() {
    assert_checks(
        Dialect::Iec,
        &[
            ("a := ADD(b, c);", &["address_int"]),
            ("a := SUB(b, 1);", &["address_int"]),
            ("a := MUL(b, c, 3);", &["address_int"]),
            ("a := DIV(b, c);", &["address_int"]),
            ("a := MOD(b, c);", &["address_int"]),
            ("a := ABS(b);", &["address_int"]),
            ("u := ADD(v, 1);", &["address_uint"]),
            ("a := MAX(b, c);", &[]),
            ("big := ADD(big, 1);", &[]),
        ],
    );
}

/// A `FOR` loop over a variable of the type checks its bounds and its step as an assignment does and
/// its increment as an operator's result: the increment that leaves the type is a fault, as one of
/// a `DINT` is (specification 10 §5.3), where the loop's last increment would otherwise store a
/// value no 32-bit `__XINT` has. A loop over a `LINT` has none.
#[test]
fn a_for_loop_over_the_type_keeps_its_variable_in_the_type() {
    assert_checks(
        Dialect::Iec,
        &[
            ("FOR a := 0 TO 7 DO flag := TRUE; END_FOR", &["address_int"]),
            (
                "FOR a := b TO c BY 2 DO flag := TRUE; END_FOR",
                &["address_int"],
            ),
            (
                "FOR a := 0 TO big DO flag := TRUE; END_FOR",
                &["address_int", "address_int"],
            ),
            (
                "FOR u := 0 TO 7 DO flag := TRUE; END_FOR",
                &["address_uint"],
            ),
            ("FOR big := 0 TO 7 DO flag := TRUE; END_FOR", &[]),
        ],
    );
}

/// The result of a function that returns the type is checked as an assignment into it is, whether
/// it is assigned to the function's name or given by `RETURN`.
#[test]
fn a_function_result_is_checked_as_the_type_it_returns() {
    let pous = format!("{POUS}{RESULTS}");
    // A function that nothing calls is not generated, so the program calls both.
    let source = generated(
        Dialect::Codesys,
        &pous,
        VARIABLES,
        "a := Wide(big);\na := Early(big);",
    );
    // `Wide` assigns its input to its result and `Early` returns it.
    assert_eq!(checks(&source), ["address_int", "address_int"], "{source}");
}

/// A program over the 64-bit types the three stand for gets no check, in any place above: nothing
/// about `LINT`, `ULINT` and `LWORD` changes. Catches a check taken from a value's native type
/// rather than from the address-width type it was declared as.
#[test]
fn the_64_bit_types_get_no_check() {
    let pous = plain(POUS);
    let variables = plain(VARIABLES);
    let body = "
big := big + 1;
big := -big;
big := ABS(big) MOD 3;
ubig := ubig * 2;
lw := (lw AND 16#FF) OR 16#1;
lw := SHL(lw, 2);
lw := ROL(lw, 1);
lw := NOT lw;
flag := Take(big, ubig, lw);
fb(n := big);
big := 4294967296;
a := big;
u := ubig;
x := lw;
a := TO_LINT(d);
FOR a := 0 TO big DO flag := TRUE; END_FOR";
    let source = generated(Dialect::Codesys, &pous, &variables, body);
    assert_eq!(checks(&source), Vec::<&str>::new(), "{source}");
}
