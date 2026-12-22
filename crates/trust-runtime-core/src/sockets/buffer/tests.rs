//! Specification 49 §2 item 5 and specification 44 §7.3: each member is laid out by hand as a
//! reference's bytes and its bounds. Each test names the wrong behaviour it catches.

use super::*;

/// The bytes of an in-out member whose reference has `area`, `kind`, `offset`, `extent` and
/// `generation`, with the bounds 0 and `extent` - 1.
fn member(area: u8, kind: u8, offset: u32, extent: u32, generation: u16) -> [u8; IN_OUT_SIZE] {
    let mut bytes = [0u8; IN_OUT_SIZE];
    bytes[0] = area;
    bytes[1] = kind;
    bytes[2..4].copy_from_slice(&generation.to_le_bytes());
    bytes[4..8].copy_from_slice(&offset.to_le_bytes());
    bytes[8..12].copy_from_slice(&extent.to_le_bytes());
    bytes[24..32].copy_from_slice(&(i64::from(extent) - 1).to_le_bytes());
    bytes
}

/// Catches a buffer in `M`, `G`, `R` or `P` refused, or reached at another offset or length than
/// its reference gives: a program's, an instance's, a global list's and a retained variable lie
/// there.
#[test]
fn a_variable_in_m_g_r_or_p_is_reached_at_its_offset_and_extent() {
    for area in [3, 4, 5, 6] {
        assert_eq!(
            buffer(&member(area, 1, 40, 10, 1), |_| true),
            Ok(Buffer {
                area,
                offset: 40,
                len: 10
            }),
            "area {area}"
        );
    }
}

/// Catches a dereference of `NULL`, or of a reference to an instance or a text, as a buffer.
#[test]
fn a_null_reference_or_one_to_no_variable_is_out_of_reach() {
    assert_eq!(
        buffer(&member(0, 0, 0, 0, 0), |_| true),
        Err(OutOfReach::Null)
    );
    for kind in [2, 3, 4, 5, 6] {
        assert_eq!(
            buffer(&member(6, kind, 40, 10, 1), |_| true),
            Err(OutOfReach::NotAVariable),
            "kind {kind}"
        );
    }
}

/// Catches a buffer in the inputs, the outputs, the stack or an area that does not exist, whose
/// bytes do not keep their values between the scans.
#[test]
fn an_area_whose_variables_keep_no_value_is_out_of_reach() {
    for area in [0, 1, 2, 7, 8, 255] {
        assert_eq!(
            buffer(&member(area, 1, 40, 10, 1), |_| true),
            Err(OutOfReach::AreaKeepsNothing),
            "area {area}"
        );
    }
}

/// A reference to a call's own variable, area 8, holds a number in place of its generation and
/// offset (specification 44 §7.3), and the variable keeps no value between the scans whatever that
/// number is. Catches such a buffer reported as one that another program's reference names.
#[test]
fn a_calls_own_variable_keeps_no_value_whatever_its_number() {
    for upper in [0, 1, 2, u16::MAX] {
        assert_eq!(
            buffer(&member(8, 1, 40, 10, upper), |_| true),
            Err(OutOfReach::AreaKeepsNothing),
            "the number's upper 16 bits are {upper}"
        );
    }
}

/// Catches a reference that another installation of the program took, which may name another
/// variable now (specification 44 §7.3).
#[test]
fn a_reference_of_another_generation_is_out_of_reach() {
    for generation in [0, 2, u16::MAX] {
        assert_eq!(
            buffer(&member(6, 1, 40, 10, generation), |_| true),
            Err(OutOfReach::OtherProgram),
            "generation {generation}"
        );
    }
}

/// Catches an extent that leaves its area reached all the same: the area's own check decides, on
/// the buffer the reference gives.
#[test]
fn an_extent_outside_its_area_is_out_of_reach() {
    let mut asked = None;
    let found = buffer(&member(4, 1, 90, 20, 1), |buffer| {
        asked = Some(*buffer);
        false
    });
    assert_eq!(found, Err(OutOfReach::OutsideArea));
    assert_eq!(
        asked,
        Some(Buffer {
            area: 4,
            offset: 90,
            len: 20
        })
    );
}
