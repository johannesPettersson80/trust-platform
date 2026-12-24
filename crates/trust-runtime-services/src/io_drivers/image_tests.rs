//! The bytes of a driver's line in the process images (specification 11 §6.5, "An address that the
//! program does not use").

use super::{output_word, set_input_word};

/// The word at byte 2 of an image of 4 bytes is its bytes 2 and 3. At byte 3 the image has the first
/// byte alone, and from byte 4 on it has none: such a byte is 0, as in the empty image of a new
/// project. Catches a fault in place of the 0, the whole word dropped although the image has its first
/// byte, another byte of the image in its place, and an end that overflows.
#[test]
fn an_output_past_the_image_is_zero() {
    let image = [1, 2, 3, 4];
    for (byte, expected) in [(2, [3, 4]), (3, [4, 0]), (4, [0, 0]), (usize::MAX, [0, 0])] {
        assert_eq!(output_word::<2>(&image, byte), expected, "at byte {byte}");
    }
    assert_eq!(output_word::<2>(&[], 0), [0, 0]);
}

/// What a line read lands in the bytes that the image has: both at byte 2 of 4, the first alone at byte
/// 3, none from byte 4 on, and nothing happens to the other bytes. Catches a write that moves to the
/// image's start or end, one that drops the byte that fits, and an end that overflows.
#[test]
fn an_input_past_the_image_goes_nowhere() {
    for (byte, expected) in [
        (2, [1, 2, 0xAA, 0xBB]),
        (3, [1, 2, 3, 0xAA]),
        (4, [1, 2, 3, 4]),
        (usize::MAX, [1, 2, 3, 4]),
    ] {
        let mut image = [1, 2, 3, 4];
        set_input_word(&mut image, byte, &[0xAA, 0xBB]);
        assert_eq!(image, expected, "at byte {byte}");
    }
    set_input_word(&mut [], 0, &[0xAA, 0xBB]);
}
