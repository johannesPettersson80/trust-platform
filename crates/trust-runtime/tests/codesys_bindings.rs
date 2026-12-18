//! Two bindings that CODESYS socket code relies on, and that the build refused with "not compiled
//! yet" (specification 44 NX-09): a pointer compared with another pointer, as `hSocket =
//! RTS_INVALID_HANDLE` does, and an integer stored as a bit string of its width or the other way,
//! as `sin_port := SysSockHtons(8080)` does (a `WORD` into a `UINT`).
//!
//! The tests need the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`.

use trust_runtime::harness::{CompileSession, TestHarness};
use trust_runtime::stdlib::conversions::ConversionProfile;
use trust_runtime::value::Value;

/// The program of `a_pointer_equals_another_pointer_when_both_point_at_the_same_object`.
const POINTERS: &str = r#"
VAR_GLOBAL CONSTANT
    NoHandle : POINTER TO BYTE := 0;
END_VAR

FUNCTION Names : BOOL
VAR_INPUT
    a : POINTER TO BYTE;
    b : POINTER TO BYTE;
END_VAR
Names := a = b;
END_FUNCTION

PROGRAM Main
VAR
    cells : ARRAY[0..3] OF BYTE;
    p : POINTER TO BYTE;
    q : POINTER TO BYTE;
    r : POINTER TO BYTE;
    empty : POINTER TO BYTE;
    same : BOOL;
    other : BOOL;
    differs : BOOL;
    again : BOOL;
    by_call : BOOL;
    none_set : BOOL;
    none_unset : BOOL;
    none_differs : BOOL;
END_VAR
p := ADR(cells[1]);
q := ADR(cells[1]);
r := ADR(cells[2]);
same := p = q;
other := p = r;
differs := p <> r;
again := p = ADR(cells[1]);
by_call := Names(a := q, b := p);
none_set := p = NoHandle;
none_unset := empty = NoHandle;
none_differs := empty <> NoHandle;
END_PROGRAM
"#;

/// Two pointers are equal when they point at the same object, whatever the objects hold, under
/// both profiles. Worked by hand, with the four bytes of `cells` all 0: `p` and `q` both point at
/// `cells[1]`, so `p = q` is TRUE, and so are `p = ADR(cells[1])` and the call `Names(q, p)`; `r`
/// points at `cells[2]`, so `p = r` is FALSE and `p <> r` TRUE, though both bytes hold 0; `p`
/// against the constant pointer `NoHandle`, which is `NULL`, is FALSE; the unset `empty` equals
/// `NoHandle` (TRUE) and so does not differ from it (FALSE). Catches a CODESYS profile that
/// compares a pointer as the value it points at (`p = r` would be TRUE, the two bytes being equal),
/// and the build that refuses two pointers compared with "a value that is no scalar where a scalar
/// is needed".
#[test]
fn a_pointer_equals_another_pointer_when_both_point_at_the_same_object() {
    for profile in [ConversionProfile::Iec, ConversionProfile::Codesys] {
        let session = CompileSession::from_source(POINTERS).with_conversion_profile(profile);
        let mut harness = TestHarness::from_session(session)
            .unwrap_or_else(|error| panic!("{profile:?}: the pointer comparisons build: {error}"));
        let cycle = harness.cycle();
        assert!(cycle.errors.is_empty(), "{profile:?}: {:?}", cycle.errors);
        for (name, expected) in [
            ("same", true),
            ("other", false),
            ("differs", true),
            ("again", true),
            ("by_call", true),
            ("none_set", false),
            ("none_unset", true),
            ("none_differs", false),
        ] {
            assert_eq!(
                harness.get_output(name),
                Some(Value::Bool(expected)),
                "{profile:?}: {name}"
            );
        }
    }
}

/// The program of `an_integer_and_a_bit_string_of_one_width_keep_their_bits_in_a_store`.
const BITS_AND_INTEGERS: &str = r#"
FUNCTION Pass : WORD
VAR_INPUT
    value : WORD;
END_VAR
Pass := value;
END_FUNCTION

PROGRAM Main
VAR
    bits : WORD := 16#FFFE;
    unsigned : UINT;
    signed : INT;
    back : WORD;
    word32 : DWORD := 16#FFFFFFFF;
    count : DINT;
    number : UDINT := 4000000000;
    word_of_number : DWORD;
    byte_bits : BYTE := 16#80;
    small : SINT;
    wide_bits : LWORD := 16#8000000000000000;
    wide_number : LINT;
    passed : UINT := 65535;
    through : WORD;
END_VAR
unsigned := bits;
signed := bits;
back := signed;
count := word32;
word_of_number := number;
small := byte_bits;
wide_number := wide_bits;
through := Pass(value := passed);
END_PROGRAM
"#;

/// Under the CODESYS profile an integer and a bit string of one width keep their bits when one is
/// stored as the other, in an assignment and as a call's argument (docs/IEC_DEVIATIONS.md DEV-037).
/// Worked by hand: `WORD#16#FFFE` stored in a `UINT` is 65534 and in an `INT` is 65534 - 65536 = -2,
/// which stored back in a `WORD` is 16#FFFE again; `DWORD#16#FFFFFFFF` in a `DINT` is -1; the `UDINT`
/// 4,000,000,000 is 16#EE6B2800 as a `DWORD` (4,000,000,000 = 14 x 2^28 + 14 x 2^24 + 6 x 2^20 + 11
/// x 2^16 + 2 x 2^12 + 8 x 2^8); `BYTE#16#80` in a `SINT` is 128 - 256 = -128; `LWORD#16#8000...0`
/// in a `LINT` is -2^63; and the `UINT` 65535 given to a `WORD` parameter is 16#FFFF. Catches a
/// build that refuses the store ("the implicit conversion of WORD to UINT is not compiled yet"), and
/// a conversion by value, which would fault or saturate on 65534 stored as an `INT` where the bits
/// say -2.
#[test]
fn an_integer_and_a_bit_string_of_one_width_keep_their_bits_in_a_store() {
    let session = CompileSession::from_source(BITS_AND_INTEGERS)
        .with_conversion_profile(ConversionProfile::Codesys);
    let mut harness = TestHarness::from_session(session)
        .unwrap_or_else(|error| panic!("the stores build: {error}"));
    let cycle = harness.cycle();
    assert!(cycle.errors.is_empty(), "{:?}", cycle.errors);
    for (name, expected) in [
        ("unsigned", Value::UInt(65534)),
        ("signed", Value::Int(-2)),
        ("back", Value::Word(0xFFFE)),
        ("count", Value::DInt(-1)),
        ("word_of_number", Value::DWord(0xEE6B_2800)),
        ("small", Value::SInt(-128)),
        ("wide_number", Value::LInt(i64::MIN)),
        ("through", Value::Word(0xFFFF)),
    ] {
        assert_eq!(harness.get_output(name), Some(expected), "{name}");
    }
}
