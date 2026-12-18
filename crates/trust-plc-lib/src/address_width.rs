//! The address-width integers `__XINT`, `__UXINT` and `__XWORD` (specification 02 §1, "Address-Width
//! Integers"; specification 44 §6.2).
//!
//! The three types hold an address, so they are 64 bits wide on a computer and 32 bits wide on a
//! target whose pointers are 32 bits wide: the chips, an `ARMv7` board and `WebAssembly`. A compiled
//! program keeps them in the 8 bytes of `LINT`, `ULINT` and `LWORD` on every target, `__XINT`
//! sign-extended and the others zero-extended, and the code it holds is the same for every target.
//! These checks make the 8 bytes hold what the type allows: each decides by the width of the target
//! the library is compiled for, so on a 64-bit target they leave every value as it is.
//!
//! The functions with a `width` are the rules, which the library's tests prove for 32 and for 64
//! bits whatever the target; the `address_*` functions apply them at [`ADDRESS_BITS`]. A `width`
//! outside 1 to 64 is taken as the nearest of them.
//!
//! - A `__XINT` or a `__UXINT` that leaves its range is an `Overflow` (specification 05 §3 and
//!   §7.1): [`address_int`], [`address_uint`].
//! - A `__XWORD` keeps its low-order bits ([`address_bits`]), as the bit strings do (IEC 61131-3
//!   §6.6.2.5.7 and specification 07 §4), and `NOT`, `SHL`, `SHR`, `ROL` and `ROR` work in that
//!   width ([`address_not`], [`address_shl`], [`address_shr`], [`address_rol`], [`address_ror`]).
//! - A conversion into `__XINT` or `__UXINT` behaves as one into `DINT` or `UDINT` on a 32-bit
//!   target (specification 07 §2.10 and §2.11): the IEC rules check the range
//!   ([`address_int`], [`address_uint`]) and the CODESYS rules keep the low-order bits
//!   ([`address_int_cut`], [`address_bits`]); a bit string converts by its bits under both rules.

#![allow(
    clippy::cast_lossless,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]

use trust_plc_abi::module::fault;
use trust_plc_abi::{Cx, Fault, FaultCode};

/// The width of an address, in bits, on the target the library is compiled for: the width of
/// `__XINT`, `__UXINT` and `__XWORD` there, 32 or 64.
pub const ADDRESS_BITS: u32 = usize::BITS;

/// `width` as a bit count from 1 to 64.
const fn clamped(width: u32) -> u32 {
    if width == 0 {
        1
    } else if width > 64 {
        64
    } else {
        width
    }
}

/// The mask of the low `width` bits.
#[must_use]
pub const fn width_mask(width: u32) -> u64 {
    let width = clamped(width);
    if width == 64 {
        u64::MAX
    } else {
        (1u64 << width) - 1
    }
}

/// The low `width` bits of `bits`, zero-extended: a bit string or an unsigned integer of `width`
/// bits.
#[must_use]
pub const fn cut_unsigned(bits: u64, width: u32) -> u64 {
    bits & width_mask(width)
}

/// The low `width` bits of `bits` read as a two's-complement integer of `width` bits, sign-extended
/// to 64 bits.
#[must_use]
pub const fn cut_signed(bits: u64, width: u32) -> i64 {
    let shift = 64 - clamped(width);
    ((bits << shift) as i64) >> shift
}

/// Whether `value` lies in a signed integer of `width` bits, `-2^(width-1)` to `2^(width-1)-1`.
#[must_use]
pub const fn fits_signed(value: i64, width: u32) -> bool {
    cut_signed(value as u64, width) == value
}

/// Whether `value` lies in an unsigned integer of `width` bits, `0` to `2^width-1`.
#[must_use]
pub const fn fits_unsigned(value: u64, width: u32) -> bool {
    cut_unsigned(value, width) == value
}

/// `NOT bits` of a bit string of `width` bits: the ones' complement of its low `width` bits.
#[must_use]
pub const fn not_in(bits: u64, width: u32) -> u64 {
    !bits & width_mask(width)
}

/// `SHL(bits, count)` of a bit string of `width` bits: a count of `width` or more shifts every bit
/// out, and the bits shifted past `width` are lost.
#[must_use]
pub const fn shl_in(bits: u64, count: u64, width: u32) -> u64 {
    if count >= clamped(width) as u64 {
        0
    } else {
        (bits << count) & width_mask(width)
    }
}

/// `SHR(bits, count)` of a bit string of `width` bits: a count of `width` or more shifts every bit
/// out.
#[must_use]
pub const fn shr_in(bits: u64, count: u64, width: u32) -> u64 {
    if count >= clamped(width) as u64 {
        0
    } else {
        cut_unsigned(bits, width) >> count
    }
}

/// `ROL(bits, count)` of a bit string of `width` bits: the count is taken modulo `width`, and the
/// bits that leave on the left come back on the right.
#[must_use]
pub const fn rol_in(bits: u64, count: u64, width: u32) -> u64 {
    let width = clamped(width);
    let shift = count % width as u64;
    let bits = cut_unsigned(bits, width);
    if shift == 0 {
        bits
    } else {
        ((bits << shift) | (bits >> (width as u64 - shift))) & width_mask(width)
    }
}

/// `ROR(bits, count)` of a bit string of `width` bits: the count is taken modulo `width`, and the
/// bits that leave on the right come back on the left.
#[must_use]
pub const fn ror_in(bits: u64, count: u64, width: u32) -> u64 {
    let width = clamped(width);
    let shift = count % width as u64;
    let bits = cut_unsigned(bits, width);
    if shift == 0 {
        bits
    } else {
        ((bits >> shift) | (bits << (width as u64 - shift))) & width_mask(width)
    }
}

/// `value` as a `__XINT`: itself, when it lies in the signed range of an address. It is every
/// integer result and assignment of the type, and the IEC rules' conversion into it.
///
/// # Errors
///
/// `Overflow` with the value outside the range: below `-2^31` or above `2^31-1` on a 32-bit target.
#[inline]
pub fn address_int(cx: &mut Cx, value: i64) -> Result<i64, Fault> {
    if fits_signed(value, ADDRESS_BITS) {
        Ok(value)
    } else {
        Err(fault(cx, FaultCode::Overflow, value, 0, 0))
    }
}

/// `value` as a `__UXINT`: itself, when it lies in the unsigned range of an address. It is every
/// integer result and assignment of the type, and the IEC rules' conversion into it.
///
/// # Errors
///
/// `Overflow` with the value outside the range: above `2^32-1` on a 32-bit target.
#[inline]
pub fn address_uint(cx: &mut Cx, value: u64) -> Result<u64, Fault> {
    if fits_unsigned(value, ADDRESS_BITS) {
        Ok(value)
    } else {
        Err(fault(cx, FaultCode::Overflow, value as i64, 0, 0))
    }
}

/// The low-order address bits of `bits`, zero-extended: a `__XWORD` of any value, a `__UXINT` of the
/// CODESYS rules' conversion, and a `__UXINT` converted from a bit string.
#[inline]
#[must_use]
pub const fn address_bits(bits: u64) -> u64 {
    cut_unsigned(bits, ADDRESS_BITS)
}

/// The low-order address bits of `bits` read as a `__XINT` and sign-extended: the CODESYS rules'
/// conversion of an integer into `__XINT`, and a `__XINT` converted from a bit string under either
/// rule. `bits` are the integer's two's-complement bits, `value as u64`.
#[inline]
#[must_use]
pub const fn address_int_cut(bits: u64) -> i64 {
    cut_signed(bits, ADDRESS_BITS)
}

/// `NOT bits` of a `__XWORD`, in the address width.
#[inline]
#[must_use]
pub const fn address_not(bits: u64) -> u64 {
    not_in(bits, ADDRESS_BITS)
}

/// `SHL(bits, count)` of a `__XWORD`, in the address width.
#[inline]
#[must_use]
pub const fn address_shl(bits: u64, count: u64) -> u64 {
    shl_in(bits, count, ADDRESS_BITS)
}

/// `SHR(bits, count)` of a `__XWORD`, in the address width.
#[inline]
#[must_use]
pub const fn address_shr(bits: u64, count: u64) -> u64 {
    shr_in(bits, count, ADDRESS_BITS)
}

/// `ROL(bits, count)` of a `__XWORD`, in the address width.
#[inline]
#[must_use]
pub const fn address_rol(bits: u64, count: u64) -> u64 {
    rol_in(bits, count, ADDRESS_BITS)
}

/// `ROR(bits, count)` of a `__XWORD`, in the address width.
#[inline]
#[must_use]
pub const fn address_ror(bits: u64, count: u64) -> u64 {
    ror_in(bits, count, ADDRESS_BITS)
}
