//! The address-width rules (specification 02 §1, "Address-Width Integers"; specification 44 §6.2),
//! each value worked out by hand. The width-parameterised functions run at 32 and at 64 bits on
//! every host; the `address_*` functions run at the width of the host, so their tests state what each
//! width gives.

use trust_plc_abi::kernel::WITHOUT_DEBUGGER;
use trust_plc_abi::{Cx, Fault, FaultCode};

use crate::address_width::{
    address_bits, address_int, address_int_cut, address_not, address_rol, address_ror, address_shl,
    address_shr, address_uint, cut_signed, cut_unsigned, fits_signed, fits_unsigned, not_in,
    rol_in, ror_in, shl_in, shr_in, width_mask, ADDRESS_BITS,
};

const OVERFLOW: u32 = FaultCode::Overflow as u32;

/// Whether the host's pointers are 64 bits wide, which decides what the `address_*` functions give.
const WIDE: bool = cfg!(target_pointer_width = "64");

fn cx() -> Cx {
    Cx::new(&WITHOUT_DEBUGGER)
}

fn code<T: core::fmt::Debug>(result: Result<T, Fault>) -> u32 {
    result.expect_err("a fault").raw()
}

/// The mask of the low `width` bits is `2^width - 1`: 1 bit is 1, a byte is 255, 32 bits are
/// 4,294,967,295 and 64 bits are every bit. It catches a mask that is one bit short or a shift by 64
/// that wraps to no shift at all.
#[test]
fn the_mask_of_a_width_is_its_low_bits() {
    assert_eq!(width_mask(1), 1);
    assert_eq!(width_mask(8), 0xFF);
    assert_eq!(width_mask(32), 0xFFFF_FFFF);
    assert_eq!(width_mask(63), 0x7FFF_FFFF_FFFF_FFFF);
    assert_eq!(width_mask(64), u64::MAX);
    // A width outside 1 to 64 is the nearest of them, and nothing panics.
    assert_eq!(width_mask(0), 1);
    assert_eq!(width_mask(65), u64::MAX);
}

/// A signed integer of 32 bits holds -2,147,483,648 to 2,147,483,647, one of 8 bits -128 to 127, and
/// one of 64 bits every `i64`. It catches a range that is one value short on either side, a range
/// fixed to 32 bits whatever the width, and one that calls an `i64` too wide for 64 bits.
#[test]
fn a_signed_value_fits_the_twos_complement_range_of_its_width() {
    assert!(fits_signed(2_147_483_647, 32));
    assert!(!fits_signed(2_147_483_648, 32));
    assert!(fits_signed(-2_147_483_648, 32));
    assert!(!fits_signed(-2_147_483_649, 32));
    assert!(fits_signed(0, 32));
    assert!(fits_signed(127, 8));
    assert!(!fits_signed(128, 8));
    assert!(fits_signed(-128, 8));
    assert!(!fits_signed(-129, 8));
    assert!(fits_signed(i64::MAX, 64));
    assert!(fits_signed(i64::MIN, 64));
}

/// An unsigned integer of 32 bits holds 0 to 4,294,967,295, one of 8 bits 0 to 255, and one of 64
/// bits every `u64`. It catches a range of 31 bits, which would refuse 2,147,483,648 to
/// 4,294,967,295 that a `UDINT` holds.
#[test]
fn an_unsigned_value_fits_the_range_of_its_width() {
    assert!(fits_unsigned(4_294_967_295, 32));
    assert!(!fits_unsigned(4_294_967_296, 32));
    assert!(fits_unsigned(2_147_483_648, 32));
    assert!(fits_unsigned(255, 8));
    assert!(!fits_unsigned(256, 8));
    assert!(fits_unsigned(u64::MAX, 64));
}

/// Keeping the low 32 bits of `16#1_0000_00FF` gives `16#FF`, and at 64 bits nothing is lost; read as
/// a signed 32-bit integer `16#8000_0000` is -2,147,483,648, `16#FFFF_FFFF` is -1, `16#1_0000_0001`
/// is 1 and `16#7FFF_FFFF` is 2,147,483,647, and at 64 bits `16#8000_0000` stays 2,147,483,648. It
/// catches a cut that does not sign-extend its result, which would give 4,294,967,295 for -1, and
/// one that sign-extends at 64 bits.
#[test]
fn a_cut_keeps_the_low_bits_and_a_signed_cut_extends_the_sign() {
    assert_eq!(cut_unsigned(0x1_0000_00FF, 32), 0xFF);
    assert_eq!(cut_unsigned(0x1_0000_00FF, 64), 0x1_0000_00FF);
    assert_eq!(cut_unsigned(u64::MAX, 32), 0xFFFF_FFFF);
    assert_eq!(cut_signed(0x8000_0000, 32), -2_147_483_648);
    assert_eq!(cut_signed(0xFFFF_FFFF, 32), -1);
    assert_eq!(cut_signed(0x1_0000_0001, 32), 1);
    assert_eq!(cut_signed(0x7FFF_FFFF, 32), 2_147_483_647);
    assert_eq!(cut_signed(u64::MAX, 64), -1);
    assert_eq!(cut_signed(0x8000_0000, 64), 2_147_483_648);
}

/// `NOT 16#FF` is `16#FFFF_FF00` in 32 bits and `16#FFFF_FFFF_FFFF_FF00` in 64, `NOT 0` is every bit
/// of the width and `NOT` of every bit is 0. It catches a `NOT` that sets the bits above the width,
/// which a 32-bit `__XWORD` would then hold as a value no 32-bit word has.
#[test]
fn not_complements_the_bits_of_the_width_only() {
    assert_eq!(not_in(0xFF, 32), 0xFFFF_FF00);
    assert_eq!(not_in(0xFF, 64), 0xFFFF_FFFF_FFFF_FF00);
    assert_eq!(not_in(0, 32), 0xFFFF_FFFF);
    assert_eq!(not_in(0xFFFF_FFFF, 32), 0);
    assert_eq!(not_in(0, 64), u64::MAX);
}

/// `SHL(16#8000_0001, 1)` is `16#2` in 32 bits (the top bit is lost) and `16#1_0000_0002` in 64,
/// `SHL(1, 31)` is `16#8000_0000`, and a count of the width or more shifts every bit out. It catches
/// a shift that keeps the bit that left a 32-bit word, and a count of exactly the width that is taken
/// as no shift.
#[test]
fn shl_loses_the_bits_shifted_past_the_width() {
    assert_eq!(shl_in(0x8000_0001, 1, 32), 0x2);
    assert_eq!(shl_in(0x8000_0001, 1, 64), 0x1_0000_0002);
    assert_eq!(shl_in(1, 31, 32), 0x8000_0000);
    assert_eq!(shl_in(1, 0, 32), 1);
    assert_eq!(shl_in(1, 32, 32), 0);
    assert_eq!(shl_in(1, 63, 64), 0x8000_0000_0000_0000);
    assert_eq!(shl_in(1, 64, 64), 0);
}

/// `SHR(16#8000_0001, 1)` is `16#4000_0000`, `SHR(16#8000_0001, 31)` is 1, and a count of the width
/// or more gives 0, in 32 bits as in 64 for a value that is in range. It catches a count of the width
/// that is taken as no shift.
#[test]
fn shr_shifts_the_bits_of_the_width_out() {
    assert_eq!(shr_in(0x8000_0001, 1, 32), 0x4000_0000);
    assert_eq!(shr_in(0x8000_0001, 31, 32), 1);
    assert_eq!(shr_in(0x8000_0001, 32, 32), 0);
    assert_eq!(shr_in(0x8000_0001, 1, 64), 0x4000_0000);
    assert_eq!(shr_in(0x1_0000_0000, 1, 64), 0x8000_0000);
    assert_eq!(shr_in(1, 64, 64), 0);
}

/// `ROL(16#8000_0001, 1)` is `16#0000_0003` in 32 bits, where the top bit comes back at the bottom,
/// and `16#1_0000_0002` in 64 bits, where it does not; a count is taken modulo the width, so 32
/// leaves a 32-bit word as it is and 33 rotates by 1. It catches a rotation that works in 64 bits on
/// a 32-bit word, and a count that is not reduced.
#[test]
fn rol_brings_the_bits_back_within_the_width() {
    assert_eq!(rol_in(0x8000_0001, 1, 32), 0x0000_0003);
    assert_eq!(rol_in(0x8000_0001, 1, 64), 0x1_0000_0002);
    assert_eq!(rol_in(0x8000_0001, 32, 32), 0x8000_0001);
    assert_eq!(rol_in(0x8000_0001, 33, 32), 0x0000_0003);
    assert_eq!(rol_in(1, 31, 32), 0x8000_0000);
    assert_eq!(rol_in(0x8000_0000, 1, 32), 1);
    assert_eq!(rol_in(0x8000_0000_0000_0000, 1, 64), 1);
}

/// `ROR(16#0000_0003, 1)` is `16#8000_0001` in 32 bits and `16#8000_0000_0000_0001` in 64, and
/// `ROR(16#8000_0001, 33)` is `16#C000_0000` in 32 bits, a rotation by 1. It catches a rotation that
/// brings the low bit back at bit 63 of a 32-bit word.
#[test]
fn ror_brings_the_bits_back_within_the_width() {
    assert_eq!(ror_in(0x3, 1, 32), 0x8000_0001);
    assert_eq!(ror_in(0x3, 1, 64), 0x8000_0000_0000_0001);
    assert_eq!(ror_in(0x8000_0001, 33, 32), 0xC000_0000);
    assert_eq!(ror_in(0x8000_0001, 32, 32), 0x8000_0001);
    assert_eq!(ror_in(1, 1, 32), 0x8000_0000);
}

/// A value of the types a 32-bit target does not hold is an `Overflow` carrying the value, and the
/// same value is no fault at 64 bits: `__XINT` 2,147,483,648, `__XINT` -2,147,483,649 and `__UXINT`
/// 4,294,967,296. Both ends of the 32-bit range are no fault on any target. It catches a check that
/// faults at 64 bits (which would break every program on a computer), one that never faults at 32,
/// and a fault without the value.
#[test]
fn the_range_checks_fault_at_the_width_of_the_target() {
    let mut cx = cx();
    assert_eq!(ADDRESS_BITS, usize::BITS);
    assert_eq!(address_int(&mut cx, 2_147_483_647), Ok(2_147_483_647));
    assert_eq!(address_int(&mut cx, -2_147_483_648), Ok(-2_147_483_648));
    assert_eq!(address_uint(&mut cx, 4_294_967_295), Ok(4_294_967_295));
    assert_eq!(address_uint(&mut cx, 0), Ok(0));
    if WIDE {
        assert_eq!(address_int(&mut cx, 2_147_483_648), Ok(2_147_483_648));
        assert_eq!(address_int(&mut cx, i64::MIN), Ok(i64::MIN));
        assert_eq!(address_uint(&mut cx, u64::MAX), Ok(u64::MAX));
    } else {
        assert_eq!(code(address_int(&mut cx, 2_147_483_648)), OVERFLOW);
        assert_eq!(cx.fault.detail[0], 2_147_483_648);
        assert_eq!(code(address_int(&mut cx, -2_147_483_649)), OVERFLOW);
        assert_eq!(cx.fault.detail[0], -2_147_483_649);
        assert_eq!(code(address_uint(&mut cx, 4_294_967_296)), OVERFLOW);
        assert_eq!(cx.fault.detail[0], 4_294_967_296);
    }
}

/// The cuts and the bit functions at the width of the target: a `__XWORD` keeps the low 32 bits of
/// `16#1_0000_00FF` on a 32-bit target and all of it on a 64-bit one, `NOT 16#FF` and `ROL` are
/// those of the width, and a `__XINT` cut from `16#FFFF_FFFF` is -1 on a 32-bit target and
/// 4,294,967,295 on a 64-bit one. It catches wrappers that ignore the target's width.
#[test]
fn the_bit_functions_work_in_the_width_of_the_target() {
    if WIDE {
        assert_eq!(address_bits(0x1_0000_00FF), 0x1_0000_00FF);
        assert_eq!(address_int_cut(0xFFFF_FFFF), 4_294_967_295);
        assert_eq!(address_not(0xFF), 0xFFFF_FFFF_FFFF_FF00);
        assert_eq!(address_shl(0x8000_0001, 1), 0x1_0000_0002);
        assert_eq!(address_shr(0x8000_0001, 1), 0x4000_0000);
        assert_eq!(address_rol(0x8000_0001, 1), 0x1_0000_0002);
        assert_eq!(address_ror(0x3, 1), 0x8000_0000_0000_0001);
    } else {
        assert_eq!(address_bits(0x1_0000_00FF), 0xFF);
        assert_eq!(address_int_cut(0xFFFF_FFFF), -1);
        assert_eq!(address_not(0xFF), 0xFFFF_FF00);
        assert_eq!(address_shl(0x8000_0001, 1), 0x2);
        assert_eq!(address_shr(0x8000_0001, 1), 0x4000_0000);
        assert_eq!(address_rol(0x8000_0001, 1), 0x3);
        assert_eq!(address_ror(0x3, 1), 0x8000_0001);
    }
}
