//! CODESYS's integers as wide as an address, `__XINT`, `__UXINT` and `__XWORD` (specification 02
//! §1, "Address-Width Integers"; specification 07 §2.11; specification 29 §1), compiled and run: they
//! hold, compute and convert as the 64-bit `LINT`, `ULINT` and `LWORD` do, and `SIZEOF` gives the
//! address width.
//!
//! The tests need the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`. Their expected values
//! are those of a 64-bit computer, which the specification gives for them.

use trust_runtime::error::RuntimeError;
use trust_runtime::harness::TestHarness;
use trust_runtime::value::Value;

/// Declarations, initial values, arithmetic, bit operations, comparison and assignment with the
/// 64-bit types, worked by hand: `-5 + 8 = 3`, `7 * 6 = 42`, `16#F0 AND 16#3C = 16#30 = 48`,
/// `SHL(16#F0, 4) = 16#F00 = 3840`, `NOT 16#F0 = 2^64 - 1 - 240 = 18446744073709551375`, `-5 < 3`,
/// and an alias of `__XINT` counts as it does. Catches a type that computes as 32 bits (the
/// `NOT`), one that loses its sign (`-5`, `-6`) or one that compares as unsigned (`below`).
#[test]
fn address_width_integers_compute_as_the_64_bit_types() {
    let source = r#"
        TYPE Handle : __XINT; END_TYPE

        PROGRAM Main
        VAR
            a : __XINT := -5;
            b : __UXINT := 7;
            c : __XWORD := 16#F0;
            h : Handle := 41;
            sum : __XINT;
            prod : __UXINT;
            masked : __XWORD;
            shifted : __XWORD;
            flipped : __XWORD;
            below : BOOL;
            wide : LINT;
            fromWide : __XINT;
        END_VAR
        sum := a + 8;
        prod := b * 6;
        masked := c AND 16#3C;
        shifted := SHL(c, 4);
        flipped := NOT c;
        below := a < sum;
        wide := a;
        fromWide := wide - 1;
        h := h + 1;
        END_PROGRAM
    "#;
    let mut harness = TestHarness::from_source(source).expect("the address-width integers build");
    let cycle = harness.cycle();
    assert!(cycle.errors.is_empty(), "{:?}", cycle.errors);
    harness.assert_eq("a", Value::LInt(-5));
    harness.assert_eq("b", Value::ULInt(7));
    harness.assert_eq("c", Value::LWord(240));
    harness.assert_eq("sum", Value::LInt(3));
    harness.assert_eq("prod", Value::ULInt(42));
    harness.assert_eq("masked", Value::LWord(48));
    harness.assert_eq("shifted", Value::LWord(3840));
    harness.assert_eq("flipped", Value::LWord(18_446_744_073_709_551_375));
    harness.assert_eq("below", Value::Bool(true));
    harness.assert_eq("wide", Value::LInt(-5));
    harness.assert_eq("fromWide", Value::LInt(-6));
    harness.assert_eq("h", Value::LInt(42));
}

/// A value that leaves the type is the runtime error of an integer that does (specification 05 §3):
/// `__XINT` is as wide as `LINT` on a 64-bit computer, so `4294967295 + 1` is `4294967296` and
/// `9223372036854775807 + 1` is `RuntimeError::Overflow`. Catches an `__XINT` that wraps or
/// overflows at 32 bits on a 64-bit computer, and one that does not overflow at all.
#[test]
fn address_width_integer_overflow_is_the_overflow_of_its_64_bit_type() {
    let within = r#"
        PROGRAM Main
        VAR
            near : __XINT := 4294967295;
        END_VAR
        near := near + 1;
        END_PROGRAM
    "#;
    let mut harness = TestHarness::from_source(within).expect("the address-width integer builds");
    let cycle = harness.cycle();
    assert!(cycle.errors.is_empty(), "{:?}", cycle.errors);
    harness.assert_eq("near", Value::LInt(4_294_967_296));

    let beyond = r#"
        PROGRAM Main
        VAR
            top : __XINT := 9223372036854775807;
            more : __XINT;
        END_VAR
        more := top + 1;
        END_PROGRAM
    "#;
    let mut harness = TestHarness::from_source(beyond).expect("the address-width integer builds");
    let cycle = harness.cycle();
    assert_eq!(cycle.errors, vec![RuntimeError::Overflow]);
}

/// The typed and the overloaded conversions of specification 07 §2.11, worked by hand:
/// `DINT_TO___XINT(-5) = -5`, `__XINT_TO_DINT(-5) = -5`, `TO___UXINT(DINT#7) = 7`,
/// `__UXINT_TO___XWORD(7) = 16#7`, `REAL_TO___XINT(2.75) = 3` (a real rounds to the nearest),
/// `__XINT_TO_REAL(-5) = -5.0` and `TO___XINT(-5) = -5`. Catches a conversion name that builds as an
/// unknown function, or one that converts as another pair of types.
#[test]
fn address_width_conversions_convert_as_their_64_bit_types_do() {
    let source = r#"
        PROGRAM Main
        VAR
            d : DINT := -5;
            r : REAL := 2.75;
            a : __XINT;
            back : DINT;
            u : __UXINT;
            w : __XWORD;
            rounded : __XINT;
            asReal : REAL;
            overloaded : __XINT;
        END_VAR
        a := DINT_TO___XINT(d);
        back := __XINT_TO_DINT(a);
        u := TO___UXINT(DINT#7);
        w := __UXINT_TO___XWORD(u);
        rounded := REAL_TO___XINT(r);
        asReal := __XINT_TO_REAL(a);
        overloaded := TO___XINT(d);
        END_PROGRAM
    "#;
    let mut harness = TestHarness::from_source(source).expect("the conversions build");
    let cycle = harness.cycle();
    assert!(cycle.errors.is_empty(), "{:?}", cycle.errors);
    harness.assert_eq("a", Value::LInt(-5));
    harness.assert_eq("back", Value::DInt(-5));
    harness.assert_eq("u", Value::ULInt(7));
    harness.assert_eq("w", Value::LWord(7));
    harness.assert_eq("rounded", Value::LInt(3));
    harness.assert_eq("asReal", Value::Real(-5.0));
    harness.assert_eq("overloaded", Value::LInt(-5));
}

/// `SIZEOF` of each of the three, of a value and of an alias is the address width, 8 bytes on a
/// 64-bit computer and 4 on a 32-bit target, as a pointer's is, while `SIZEOF(LINT)` stays 8
/// (specification 29 §1). Catches the alias followed to `LINT`'s 8 bytes everywhere, and the code of
/// one target chosen for another.
#[test]
fn sizeof_an_address_width_integer_is_the_address_width() {
    let source = r#"
        TYPE Handle : __XINT; END_TYPE

        PROGRAM Main
        VAR
            a : __XINT;
            p : POINTER TO BYTE;
            ofType : DINT;
            ofUnsigned : DINT;
            ofBits : DINT;
            ofValue : DINT;
            ofAlias : DINT;
            ofLong : DINT;
            ofPointer : DINT;
        END_VAR
        ofType := SIZEOF(__XINT);
        ofUnsigned := SIZEOF(__UXINT);
        ofBits := SIZEOF(__XWORD);
        ofValue := SIZEOF(a);
        ofAlias := SIZEOF(Handle);
        ofLong := SIZEOF(LINT);
        ofPointer := SIZEOF(p);
        END_PROGRAM
    "#;
    let mut harness = TestHarness::from_source(source).expect("SIZEOF of the types builds");
    let cycle = harness.cycle();
    assert!(cycle.errors.is_empty(), "{:?}", cycle.errors);
    let address = if cfg!(target_pointer_width = "64") {
        8
    } else {
        4
    };
    for name in [
        "ofType",
        "ofUnsigned",
        "ofBits",
        "ofValue",
        "ofAlias",
        "ofPointer",
    ] {
        harness.assert_eq(name, Value::DInt(address));
    }
    harness.assert_eq("ofLong", Value::DInt(8));
}
