//! S7's `STRING[n]` in the CPU (specification 51 §4 item 4): its declared length n, its current
//! length, and n characters, one byte each.

use crate::Error;

/// The bytes of a `STRING[capacity]` in the CPU: 2 + capacity.
#[must_use]
pub const fn string_bytes(capacity: u8) -> u16 {
    // `u16::from` is not `const`; the cast cannot lose a bit.
    capacity as u16 + 2
}

/// The characters of the string in `bytes`, a `STRING[capacity]` as the CPU holds it: as many as
/// its current length gives, at most its declared length, `capacity` and the bytes there are.
#[must_use]
pub fn decode_string(bytes: &[u8], capacity: u8) -> &[u8] {
    let [declared, current, characters @ ..] = bytes else {
        return &[];
    };
    let length = usize::from(*current)
        .min(usize::from(*declared))
        .min(usize::from(capacity))
        .min(characters.len());
    &characters[..length]
}

/// Writes `text` as a `STRING[capacity]` into `out`, its first [`string_bytes`] bytes: the
/// declared length `capacity`, the current length, at most `capacity`, the characters, and zeros
/// up to `capacity`.
///
/// # Errors
///
/// [`Error::BufferTooSmall`] for an `out` shorter than the string.
pub fn encode_string(text: &[u8], capacity: u8, out: &mut [u8]) -> Result<(), Error> {
    let needed = usize::from(string_bytes(capacity));
    let out = out
        .get_mut(..needed)
        .ok_or(Error::BufferTooSmall { needed })?;
    let length = text.len().min(usize::from(capacity));
    out.fill(0);
    out[0] = capacity;
    // At most `capacity`, which is a byte.
    out[1] = u8::try_from(length).unwrap_or(capacity);
    out[2..2 + length].copy_from_slice(&text[..length]);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `STRING[8]` holding `Pump` in the CPU: declared 8, current 4, `Pump` and four zeros, ten
    /// bytes. A writer that left out the two length bytes, or wrote the current length as the
    /// declared one, would corrupt the CPU's string.
    #[test]
    fn a_string_is_its_declared_and_current_length_and_its_characters() {
        let mut out = [0xEE; 12];
        encode_string(b"Pump", 8, &mut out).unwrap();
        assert_eq!(out, [8, 4, b'P', b'u', b'm', b'p', 0, 0, 0, 0, 0xEE, 0xEE]);
        assert_eq!(string_bytes(8), 10);
        assert_eq!(decode_string(&out[..10], 8), b"Pump");
    }

    /// A text longer than the capacity is cut to it; a current length beyond the declared length,
    /// the capacity or the bytes read is cut too, so a damaged string never reads past its bytes.
    #[test]
    fn a_length_beyond_the_string_is_cut() {
        let mut out = [0; 5];
        encode_string(b"Valve7", 3, &mut out).unwrap();
        assert_eq!(out, [3, 3, b'V', b'a', b'l']);
        assert_eq!(decode_string(&[3, 9, b'a', b'b', b'c'], 3), b"abc");
        assert_eq!(decode_string(&[9, 9, b'a', b'b', b'c'], 2), b"ab");
        assert_eq!(decode_string(&[2, 9, b'a', b'b', b'c'], 8), b"ab");
        assert_eq!(decode_string(&[9, 9, b'a'], 8), b"a");
        assert_eq!(decode_string(&[9], 8), b"");
        assert_eq!(
            encode_string(b"x", 8, &mut [0; 9]),
            Err(Error::BufferTooSmall { needed: 10 })
        );
    }
}
