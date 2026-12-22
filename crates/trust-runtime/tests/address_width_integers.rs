//! CODESYS's integers as wide as an address, `__XINT`, `__UXINT` and `__XWORD` (specification 02
//! §1, "Address-Width Integers"; specification 07 §2.11; specification 29 §1), compiled and run. On a
//! 64-bit computer they hold, compute and convert as the 64-bit `LINT`, `ULINT` and `LWORD` do. On a
//! 32-bit target, a chip or ARMv7, whose CI job runs these tests under QEMU, a value stays within 32
//! bits: an `__XINT` or `__UXINT` that leaves them is `Overflow`, a `__XWORD` keeps its low-order 32
//! bits and works in 32 bits, and a conversion into one goes into 32 bits as one into `DINT`, `UDINT`
//! or `DWORD` does under the project's rules.
//!
//! The tests need the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`. Each expected value is
//! worked out by hand from the specification for the address width of the target the test runs on
//! (`WIDE`), so that the 64-bit values are the computer's of today and the 32-bit values the narrowed
//! ones. A value that a program holds within 32 bits is the same on both.

use trust_runtime::error::RuntimeError;
use trust_runtime::harness::{CompileSession, TestHarness};
use trust_runtime::stdlib::conversions::ConversionProfile;
use trust_runtime::value::Value;

/// Whether an address has 64 bits, as on a computer, and not 32, as on a chip and on ARMv7.
const WIDE: bool = cfg!(target_pointer_width = "64");

/// What this target gives: `wide` on a 64-bit computer, `narrow` on a 32-bit target.
fn by_target<T>(wide: T, narrow: T) -> T {
    if WIDE {
        wide
    } else {
        narrow
    }
}

/// The program `source` built under `profile`, with its first cycle run.
fn first_cycle(source: &str, profile: ConversionProfile) -> (TestHarness, Vec<RuntimeError>) {
    let session = CompileSession::from_source(source).with_conversion_profile(profile);
    let mut harness = TestHarness::from_session(session)
        .unwrap_or_else(|error| panic!("the program builds: {error:?}\n{source}"));
    let cycle = harness.cycle();
    (harness, cycle.errors)
}

/// The POUs that the table's programs call: a function that takes and gives an `__XINT`, and a
/// function block whose output is a `LINT` that holds 2^32.
const POUS: &str = "
FUNCTION Echo : __XINT
VAR_INPUT
    n : __XINT;
END_VAR
Echo := n;
END_FUNCTION

FUNCTION_BLOCK Wider
VAR_OUTPUT
    o : LINT;
END_VAR
o := 4294967296;
END_FUNCTION_BLOCK
";

/// One program of a table: its statements set `got` to a value that lies outside 32 bits. On a
/// 64-bit computer the first cycle ends with `got` holding `wide`; on a 32-bit target it ends with
/// `RuntimeError::Overflow`.
struct Case {
    /// What the case shows, named when it fails.
    what: &'static str,
    /// The declarations of `Main`, `got` among them.
    declarations: &'static str,
    /// The statements of `Main`.
    body: &'static str,
    /// The value of `got` on a 64-bit computer.
    wide: Value,
}

impl Case {
    fn new(
        what: &'static str,
        declarations: &'static str,
        body: &'static str,
        wide: Value,
    ) -> Self {
        Self {
            what,
            declarations,
            body,
            wide,
        }
    }

    /// Builds the program under `profile`, runs one cycle and checks what this target gives.
    fn check(&self, profile: ConversionProfile) {
        let source = format!(
            "{POUS}\nPROGRAM Main\nVAR\n{}\nEND_VAR\n{}\nEND_PROGRAM\n",
            self.declarations, self.body
        );
        let (harness, errors) = first_cycle(&source, profile);
        if WIDE {
            assert!(errors.is_empty(), "{}: {errors:?}\n{source}", self.what);
            assert_eq!(
                harness.get_output("got"),
                Some(self.wide.clone()),
                "{}\n{source}",
                self.what
            );
        } else {
            assert_eq!(
                errors,
                [RuntimeError::Overflow],
                "{} must end the cycle with an overflow\n{source}",
                self.what
            );
        }
    }
}

/// Declarations, initial values, arithmetic, bit operations, comparison and assignment with the
/// address-width types, worked by hand: `-5 + 8 = 3`, `7 * 6 = 42`, `16#F0 AND 16#3C = 16#30 = 48`,
/// `SHL(16#F0, 4) = 16#F00 = 3840`, `-5 < 3`, and an alias of `__XINT` counts as it does. `NOT 16#F0`
/// is the complement in the address width: 2^64 - 1 - 240 = 18446744073709551375 on a 64-bit
/// computer and 2^32 - 1 - 240 = 4294967055 (`16#FFFF_FF0F`) on a 32-bit target. Catches a type that
/// computes as 32 bits on a computer (the `NOT`), one that complements 64 bits on a 32-bit target,
/// one that loses its sign (`-5`, `-6`) and one that compares as unsigned (`below`).
#[test]
fn address_width_integers_compute_in_the_address_width() {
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
    harness.assert_eq(
        "flipped",
        Value::LWord(by_target(18_446_744_073_709_551_375, 4_294_967_055)),
    );
    harness.assert_eq("below", Value::Bool(true));
    harness.assert_eq("wide", Value::LInt(-5));
    harness.assert_eq("fromWide", Value::LInt(-6));
    harness.assert_eq("h", Value::LInt(42));
}

/// The result of `+ - * /`, of a unary minus and of `ABS` and `ADD` on an `__XINT` or a `__UXINT`
/// that leaves 32 bits is the runtime error of an integer that leaves its type (specification 05
/// §3) on a 32-bit target, and the 64-bit value on a computer, worked by hand: `2147483647 + 1 =
/// 2^31`, `-2147483648 - 1 = -(2^31 + 1)`, `65536 * 32768 = 2^31`, `-(-2147483648) = 2^31`,
/// `-2147483648 / -1 = 2^31`, `ABS(-2147483648) = 2^31`, `4294967295 + 1 = 2^32` and `65536 * 65536 =
/// 2^32`. Catches a 32-bit target that computes in 64 bits and stores the wider value, and a
/// computer that overflows at 32.
#[test]
fn an_operators_result_outside_32_bits_is_an_overflow_on_a_32_bit_target() {
    let signed = "a : __XINT; b : __XINT; got : __XINT;";
    let unsigned = "u : __UXINT; got : __UXINT;";
    let cases = [
        Case::new(
            "2147483647 + 1",
            signed,
            "a := 2147483647; got := a + 1;",
            Value::LInt(2_147_483_648),
        ),
        Case::new(
            "-2147483648 - 1",
            signed,
            "a := -2147483648; got := a - 1;",
            Value::LInt(-2_147_483_649),
        ),
        Case::new(
            "65536 * 32768",
            signed,
            "a := 65536; got := a * 32768;",
            Value::LInt(2_147_483_648),
        ),
        Case::new(
            "-(-2147483648)",
            signed,
            "a := -2147483648; got := -a;",
            Value::LInt(2_147_483_648),
        ),
        Case::new(
            "-2147483648 / -1",
            signed,
            "a := -2147483648; b := -1; got := a / b;",
            Value::LInt(2_147_483_648),
        ),
        Case::new(
            "ABS(-2147483648)",
            signed,
            "a := -2147483648; got := ABS(a);",
            Value::LInt(2_147_483_648),
        ),
        Case::new(
            "ADD(2147483647, 1)",
            signed,
            "a := 2147483647; got := ADD(a, 1);",
            Value::LInt(2_147_483_648),
        ),
        Case::new(
            "4294967295 + 1 of unsigned",
            unsigned,
            "u := 4294967295; got := u + 1;",
            Value::ULInt(4_294_967_296),
        ),
        Case::new(
            "65536 * 65536 of unsigned",
            unsigned,
            "u := 65536; got := u * 65536;",
            Value::ULInt(4_294_967_296),
        ),
    ];
    for case in cases {
        case.check(ConversionProfile::Iec);
    }
}

/// A value stored into an `__XINT` or a `__UXINT` from a wider one is checked as an assignment of an
/// integer that leaves its type is: a `LINT` or a `ULINT` that holds 2^32, the literal 4294967296, an
/// argument for an input, an output copied into the variable, a literal compared with it, and the
/// bounds and the increment of a `FOR` loop over it (specification 10 §5.3: the increment past 2^31 - 1
/// is a fault, not a stored value). The 64-bit computer stores them. Catches a check missing in
/// one of these places, which stores a 33-bit value in a 32-bit type on a chip.
#[test]
fn a_wider_value_stored_into_an_address_width_integer_is_an_overflow_on_a_32_bit_target() {
    let cases = [
        Case::new(
            "a LINT assigned",
            "wide : LINT := 4294967296; got : __XINT;",
            "got := wide;",
            Value::LInt(4_294_967_296),
        ),
        Case::new(
            "a literal assigned",
            "got : __XINT;",
            "got := 4294967296;",
            Value::LInt(4_294_967_296),
        ),
        Case::new(
            "a ULINT assigned",
            "big : ULINT := 4294967296; got : __UXINT;",
            "got := big;",
            Value::ULInt(4_294_967_296),
        ),
        Case::new(
            "an argument",
            "wide : LINT := 4294967296; got : __XINT;",
            "got := Echo(wide);",
            Value::LInt(4_294_967_296),
        ),
        Case::new(
            "an output",
            "block : Wider; got : __XINT;",
            "block(o => got);",
            Value::LInt(4_294_967_296),
        ),
        Case::new(
            "a literal in a comparison",
            "a : __XINT; got : BOOL;",
            "a := 5; got := a < 4294967296;",
            Value::Bool(true),
        ),
        Case::new(
            "the bound of a loop",
            "wide : LINT := 4294967296; got : __XINT; flag : BOOL;",
            "FOR got := 0 TO wide BY 4294967296 DO flag := TRUE; END_FOR",
            Value::LInt(8_589_934_592),
        ),
        Case::new(
            "the increment of a loop",
            "got : __XINT; flag : BOOL;",
            "FOR got := 2147483646 TO 2147483647 DO flag := TRUE; END_FOR",
            Value::LInt(2_147_483_648),
        ),
    ];
    for case in cases {
        case.check(ConversionProfile::Iec);
    }
}

/// A value within 32 bits is the same on every target: the greatest and the least `__XINT`, the
/// greatest `__UXINT`, a `DINT` stored into an `__XINT`, an argument within them and the whole
/// range of a loop. Catches a check that rejects a value the type holds on a chip (the limits
/// `2147483647`, `-2147483648` and `4294967295`).
#[test]
fn a_value_within_32_bits_is_held_on_every_target() {
    let source = r#"
        FUNCTION Echo : __XINT
        VAR_INPUT
            n : __XINT;
        END_VAR
        Echo := n;
        END_FUNCTION

        PROGRAM Main
        VAR
            greatest : __XINT;
            least : __XINT;
            most : __UXINT;
            d : DINT := -2147483648;
            fromDint : __XINT;
            passed : __XINT;
            sum : __XINT;
            last : __XINT;
            count : __XINT;
        END_VAR
        greatest := 2147483647;
        least := -2147483648;
        most := 4294967295;
        fromDint := d;
        passed := Echo(least);
        sum := greatest + least;
        FOR last := 2147483644 TO 2147483646 DO
            count := count + 1;
        END_FOR
        END_PROGRAM
    "#;
    let (harness, errors) = first_cycle(source, ConversionProfile::Iec);
    assert!(errors.is_empty(), "{errors:?}");
    harness.assert_eq("greatest", Value::LInt(2_147_483_647));
    harness.assert_eq("least", Value::LInt(-2_147_483_648));
    harness.assert_eq("most", Value::ULInt(4_294_967_295));
    harness.assert_eq("fromDint", Value::LInt(-2_147_483_648));
    harness.assert_eq("passed", Value::LInt(-2_147_483_648));
    harness.assert_eq("sum", Value::LInt(-1));
    harness.assert_eq("last", Value::LInt(2_147_483_647));
    harness.assert_eq("count", Value::LInt(3));
}

/// A `__XWORD` works in the address width: it keeps the low-order 32 bits of a wider value on a
/// 32-bit target, and `NOT`, `SHL`, `ROL` and `ROR` work in 32 bits. Worked by hand with `edge =
/// 16#8000_0001`: `ROL(edge, 1)` is `16#0000_0003` in 32 bits, where the top bit comes round to the
/// bottom, and `16#1_0000_0002` in 64; `ROR(edge, 1)` is `16#C000_0000` in 32 bits and
/// `16#8000_0000_4000_0000` in 64; `SHL(edge, 4)` is `16#10` in 32 bits, the top nibble shifted out,
/// and `16#8_0000_0010` in 64; `SHR(edge, 4)` is `16#0800_0000` in both; `NOT edge` is `16#7FFF_FFFE`
/// and `16#FFFF_FFFF_7FFF_FFFE`; a `LWORD` of `16#1_0000_00FF` assigned or converted by
/// `LWORD_TO___XWORD`, which keeps the low-order bits under both conversion rules, is `16#FF` in 32
/// bits and the whole value in 64. Catches a rotation that wraps at 64 bits on a chip, a shift that
/// keeps the bits above 32, a `NOT` that sets them, and a store that keeps them.
#[test]
fn an_xword_works_in_the_address_width() {
    let source = r#"
        PROGRAM Main
        VAR
            lw : LWORD := 16#1_0000_00FF;
            edge : __XWORD := 16#8000_0001;
            copied : __XWORD;
            converted : __XWORD;
            rolled : __XWORD;
            rotated : __XWORD;
            shifted : __XWORD;
            lowered : __XWORD;
            flipped : __XWORD;
            masked : __XWORD;
        END_VAR
        copied := lw;
        converted := LWORD_TO___XWORD(lw);
        rolled := ROL(edge, 1);
        rotated := ROR(edge, 1);
        shifted := SHL(edge, 4);
        lowered := SHR(edge, 4);
        flipped := NOT edge;
        masked := edge AND 16#FFFF_0000;
        END_PROGRAM
    "#;
    for profile in [ConversionProfile::Iec, ConversionProfile::Codesys] {
        let (harness, errors) = first_cycle(source, profile);
        assert!(errors.is_empty(), "{profile:?}: {errors:?}");
        harness.assert_eq("copied", Value::LWord(by_target(4_294_967_551, 255)));
        harness.assert_eq("converted", Value::LWord(by_target(4_294_967_551, 255)));
        harness.assert_eq("rolled", Value::LWord(by_target(4_294_967_298, 3)));
        harness.assert_eq(
            "rotated",
            Value::LWord(by_target(9_223_372_037_928_517_632, 3_221_225_472)),
        );
        harness.assert_eq("shifted", Value::LWord(by_target(34_359_738_384, 16)));
        harness.assert_eq("lowered", Value::LWord(134_217_728));
        harness.assert_eq(
            "flipped",
            Value::LWord(by_target(18_446_744_071_562_067_966, 2_147_483_646)),
        );
        harness.assert_eq("masked", Value::LWord(2_147_483_648));
    }
}

/// The CODESYS rules let the bit functions take integers (specification 07 §4 and §5; DEV-065), and
/// those of an `__XINT` and a `__UXINT` move within the address width. Worked by hand with `edge =
/// 16#8000_0001`: `SHL(edge, 1)` is 2 in 32 bits and `16#1_0000_0002` in 64, `ROL(edge, 1)` 3 and
/// `16#1_0000_0002`, `ROR(edge, 1)` `16#C000_0000` and `16#8000_0000_4000_0000`, `NOT edge`
/// `16#7FFF_FFFE` and `16#FFFF_FFFF_7FFF_FFFE`. With `low = -2147483647`, whose 32 bits are `edge`'s,
/// `SHL(low, 1)` is 2 in 32 bits and -4294967294 in 64, `ROL(low, 1)` 3 and -4294967293, as the sign
/// comes round to the bottom; `ROR(low, 1)` is -1073741824 in both, `SHR(low, 4)`, which fills with
/// the sign, -134217728 and `NOT low` 2147483646. Catches a shift of a 32-bit target that keeps the
/// bits above 32 or leaves them out of the sign, and a `SHR` that fills with zeros.
#[test]
fn the_bits_of_an_address_width_integer_move_within_the_address_width() {
    let source = r#"
        PROGRAM Main
        VAR
            edge : __UXINT := 16#8000_0001;
            low : __XINT := -2147483647;
            u_left : __UXINT;
            u_rolled : __UXINT;
            u_rotated : __UXINT;
            u_right : __UXINT;
            u_flipped : __UXINT;
            left : __XINT;
            rolled : __XINT;
            rotated : __XINT;
            right : __XINT;
            flipped : __XINT;
        END_VAR
        u_left := SHL(edge, 1);
        u_rolled := ROL(edge, 1);
        u_rotated := ROR(edge, 1);
        u_right := SHR(edge, 4);
        u_flipped := NOT edge;
        left := SHL(low, 1);
        rolled := ROL(low, 1);
        rotated := ROR(low, 1);
        right := SHR(low, 4);
        flipped := NOT low;
        END_PROGRAM
    "#;
    let (harness, errors) = first_cycle(source, ConversionProfile::Codesys);
    assert!(errors.is_empty(), "{errors:?}");
    harness.assert_eq("u_left", Value::ULInt(by_target(4_294_967_298, 2)));
    harness.assert_eq("u_rolled", Value::ULInt(by_target(4_294_967_298, 3)));
    harness.assert_eq(
        "u_rotated",
        Value::ULInt(by_target(9_223_372_037_928_517_632, 3_221_225_472)),
    );
    harness.assert_eq("u_right", Value::ULInt(134_217_728));
    harness.assert_eq(
        "u_flipped",
        Value::ULInt(by_target(18_446_744_071_562_067_966, 2_147_483_646)),
    );
    harness.assert_eq("left", Value::LInt(by_target(-4_294_967_294, 2)));
    harness.assert_eq("rolled", Value::LInt(by_target(-4_294_967_293, 3)));
    harness.assert_eq("rotated", Value::LInt(-1_073_741_824));
    harness.assert_eq("right", Value::LInt(-134_217_728));
    harness.assert_eq("flipped", Value::LInt(2_147_483_646));
}

/// The CODESYS rules admit `+` of two bit strings, as unsigned magnitudes that wrap (specification
/// 05, DEV-038), so that a `__XWORD` sum keeps the low-order bits of the address width:
/// `16#FFFF_FFFF + 1` is `16#1_0000_0000` in 64 bits and 0 in 32. Catches a sum that stores the
/// carry beyond 32 bits on a chip.
#[test]
fn an_xword_sum_keeps_the_low_order_bits_of_the_address_width() {
    let source = r#"
        PROGRAM Main
        VAR
            top : __XWORD := 16#FFFF_FFFF;
            one : __XWORD := 1;
            sum : __XWORD;
        END_VAR
        sum := top + one;
        END_PROGRAM
    "#;
    let (harness, errors) = first_cycle(source, ConversionProfile::Codesys);
    assert!(errors.is_empty(), "{errors:?}");
    harness.assert_eq("sum", Value::LWord(by_target(4_294_967_296, 0)));
}

/// The typed and the overloaded conversions of specification 07 §2.11, worked by hand:
/// `DINT_TO___XINT(-5) = -5`, `__XINT_TO_DINT(-5) = -5`, `TO___UXINT(DINT#7) = 7`,
/// `__UXINT_TO___XWORD(7) = 16#7`, `REAL_TO___XINT(2.75) = 3` (a real rounds to the nearest),
/// `__XINT_TO_REAL(-5) = -5.0` and `TO___XINT(-5) = -5`. Each is within 32 bits, so it is the same on
/// every target. Catches a conversion name that builds as an unknown function, one that converts as
/// another pair of types, and a 32-bit check that rejects a value the type holds.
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

/// A conversion into an `__XINT` or a `__UXINT` converts as the 64-bit type does and goes into 32
/// bits as a conversion into `DINT` or `UDINT` does (specification 07 §2.11), under the IEC rules:
/// `LINT_TO___XINT(LINT#16#1_0000_0000)`, `ULINT_TO___UXINT(ULINT#16#1_0000_0000)`,
/// `REAL_TO___XINT(3.0E9)` and the overloaded `TO___XINT` of the same `LINT` are
/// `RuntimeError::Overflow` on a 32-bit target (3.0E9 is above 2^31 - 1) and the 64-bit values on a
/// computer. Catches a conversion that keeps the 33rd bit on a chip, and one that rejects a value
/// on a computer.
#[test]
fn a_conversion_into_an_address_width_integer_is_an_overflow_outside_32_bits_under_the_iec_rules() {
    let cases = [
        Case::new(
            "LINT_TO___XINT",
            "wide : LINT := 16#1_0000_0000; got : __XINT;",
            "got := LINT_TO___XINT(wide);",
            Value::LInt(4_294_967_296),
        ),
        Case::new(
            "TO___XINT",
            "wide : LINT := 16#1_0000_0000; got : __XINT;",
            "got := TO___XINT(wide);",
            Value::LInt(4_294_967_296),
        ),
        Case::new(
            "ULINT_TO___UXINT",
            "big : ULINT := 16#1_0000_0000; got : __UXINT;",
            "got := ULINT_TO___UXINT(big);",
            Value::ULInt(4_294_967_296),
        ),
        Case::new(
            "REAL_TO___XINT",
            "r : REAL := 3.0E9; got : __XINT;",
            "got := REAL_TO___XINT(r);",
            Value::LInt(3_000_000_000),
        ),
    ];
    for case in cases {
        case.check(ConversionProfile::Iec);
    }
}

/// The same conversions under the CODESYS rules keep the low-order 32 bits on a 32-bit target, as a
/// conversion into `DINT` or `UDINT` does, read in two's complement (specification 07 §2.10, §2.11),
/// worked by hand: `16#1_8000_0000` is 6442450944 and its low 32 bits, `16#8000_0000`, are -2^31 as an
/// `__XINT`; `ULINT#16#1_0000_0005` keeps 5 as an `__UXINT`; 3.0E9 is `16#B2D0_5E00`, which as an
/// `__XINT` is 3000000000 - 2^32 = -1294967296. Catches a conversion that overflows where the CODESYS
/// rules cut, one that cuts without the sign, and one that keeps the high bits.
#[test]
fn a_codesys_conversion_into_an_address_width_integer_keeps_the_low_order_32_bits() {
    let source = r#"
        PROGRAM Main
        VAR
            wide : LINT := 16#1_8000_0000;
            big : ULINT := 16#1_0000_0005;
            r : REAL := 3.0E9;
            typed : __XINT;
            overloaded : __XINT;
            cut : __UXINT;
            fromReal : __XINT;
        END_VAR
        typed := LINT_TO___XINT(wide);
        overloaded := TO___XINT(wide);
        cut := ULINT_TO___UXINT(big);
        fromReal := REAL_TO___XINT(r);
        END_PROGRAM
    "#;
    let (harness, errors) = first_cycle(source, ConversionProfile::Codesys);
    assert!(errors.is_empty(), "{errors:?}");
    harness.assert_eq(
        "typed",
        Value::LInt(by_target(6_442_450_944, -2_147_483_648)),
    );
    harness.assert_eq(
        "overloaded",
        Value::LInt(by_target(6_442_450_944, -2_147_483_648)),
    );
    harness.assert_eq("cut", Value::ULInt(by_target(4_294_967_301, 5)));
    harness.assert_eq(
        "fromReal",
        Value::LInt(by_target(3_000_000_000, -1_294_967_296)),
    );
}

/// A bit string converts into an `__XINT` or a `__UXINT` by its bits under both rules (specification
/// 07 §2.3, Table 25), so on a 32-bit target `LWORD_TO___XINT(16#1_8000_0000)` is the low 32 bits
/// `16#8000_0000` read with the sign, -2^31, and `LWORD_TO___UXINT` of it is 2^31, under the IEC
/// rules as under the CODESYS rules, where a number would overflow. Catches an `Overflow` for a bit
/// string, and a cut that reads no sign.
#[test]
fn a_bit_string_converts_into_an_address_width_integer_by_its_bits_under_both_rules() {
    let source = r#"
        PROGRAM Main
        VAR
            bits : LWORD := 16#1_8000_0000;
            asInt : __XINT;
            asUInt : __UXINT;
        END_VAR
        asInt := LWORD_TO___XINT(bits);
        asUInt := LWORD_TO___UXINT(bits);
        END_PROGRAM
    "#;
    for profile in [ConversionProfile::Iec, ConversionProfile::Codesys] {
        let (harness, errors) = first_cycle(source, profile);
        assert!(errors.is_empty(), "{profile:?}: {errors:?}");
        harness.assert_eq(
            "asInt",
            Value::LInt(by_target(6_442_450_944, -2_147_483_648)),
        );
        harness.assert_eq(
            "asUInt",
            Value::ULInt(by_target(6_442_450_944, 2_147_483_648)),
        );
    }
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
    let address = by_target(8, 4);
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
