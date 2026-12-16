//! The targets of specification 44 §4.4, by the numbers that the header gives them (§5.2).

use super::*;

/// Specification 44 §5.2 numbers the targets 1 to 5, the ARMv7 computer 5, and a number of none
/// names no target; specification 29 §1 gives an address 4 bytes on a 32-bit CPU and 8 on a 64-bit
/// one; §4.4 has three computers' CPUs, whose modules take the memory functions from the toolchain
/// (§4.5), and only the U5A9's entries carry the Thumb bit. Wrong behaviour caught: an ARMv7 image
/// read as the U5A9's or as no target's, an ARMv7 program laid out with the 8-byte references of a
/// 64-bit computer, an ARMv7 module built without the memory functions that it calls, and ARM
/// entries called in the Thumb state.
#[test]
fn each_target_has_its_number_its_address_size_and_its_kind() {
    let targets = [
        (1, Target::Rv32imac, 4, false),
        (2, Target::ThumbV8mMainHf, 4, false),
        (3, Target::X86_64, 8, true),
        (4, Target::Aarch64, 8, true),
        (5, Target::Armv7, 4, true),
        (0x4d53_4157, Target::Wasm, 4, false),
    ];
    for (raw, target, pointer_bytes, computer) in targets {
        assert_eq!(Target::from_raw(raw), Some(target), "{raw}");
        assert_eq!(target as u32, raw, "{target:?}");
        assert_eq!(target.pointer_bytes(), pointer_bytes, "{target:?}");
        assert_eq!(target.is_computer(), computer, "{target:?}");
        assert_eq!(
            target.thumb(),
            target == Target::ThumbV8mMainHf,
            "{target:?}"
        );
    }
    assert_eq!(Target::from_raw(0), None);
    assert_eq!(Target::from_raw(6), None);
}
