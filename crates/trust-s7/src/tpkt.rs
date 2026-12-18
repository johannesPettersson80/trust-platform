//! The TPKT header of ISO transport on TCP (RFC 1006; specification 51 §10 item 1): `03 00` and
//! the packet's length in two bytes, the four header bytes included.

use crate::Error;

/// The header's bytes.
pub const HEADER: usize = 4;

/// The shortest packet: the header and a COTP data packet's three bytes.
pub const MIN_PACKET: usize = 7;

/// The longest packet, the largest length the header holds.
pub const MAX_PACKET: usize = 65_535;

/// Writes the header of a packet of `length` bytes into `out`'s first four bytes.
///
/// # Errors
///
/// [`Error::PacketLength`] for a length outside [`MIN_PACKET`] to [`MAX_PACKET`], and
/// [`Error::BufferTooSmall`] for an `out` shorter than the header.
pub fn encode_header(length: usize, out: &mut [u8]) -> Result<(), Error> {
    let length16 = u16::try_from(length).map_err(|_| Error::PacketLength(length))?;
    if length < MIN_PACKET {
        return Err(Error::PacketLength(length));
    }
    let header = out
        .get_mut(..HEADER)
        .ok_or(Error::BufferTooSmall { needed: HEADER })?;
    let [high, low] = length16.to_be_bytes();
    header.copy_from_slice(&[3, 0, high, low]);
    Ok(())
}

/// The length of the packet whose header is `header`, the header included.
///
/// # Errors
///
/// [`Error::NotTpkt`] for a header without version 3 and its reserved byte 0, and
/// [`Error::PacketLength`] for a length below [`MIN_PACKET`].
pub fn packet_length(header: [u8; HEADER]) -> Result<usize, Error> {
    if header[0] != 3 || header[1] != 0 {
        return Err(Error::NotTpkt);
    }
    let length = usize::from(u16::from_be_bytes([header[2], header[3]]));
    if length < MIN_PACKET {
        return Err(Error::PacketLength(length));
    }
    Ok(length)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A header that wrote the length without its own four bytes, or little-endian, would give
    /// `03 00 00 12` or `03 00 16 00`; RFC 1006 counts the whole packet, high byte first.
    #[test]
    fn the_header_counts_the_whole_packet_high_byte_first() {
        let mut out = [0; 4];
        encode_header(22, &mut out).unwrap();
        assert_eq!(out, [0x03, 0x00, 0x00, 0x16]);
        encode_header(967, &mut out).unwrap();
        assert_eq!(out, [0x03, 0x00, 0x03, 0xC7]);
    }

    /// A header read without its version check would take an HTTP answer's `HTTP` for a length.
    #[test]
    fn a_header_without_version_3_is_no_tpkt() {
        assert_eq!(packet_length(*b"HTTP"), Err(Error::NotTpkt));
        assert_eq!(packet_length([3, 1, 0, 22]), Err(Error::NotTpkt));
        assert_eq!(packet_length([3, 0, 0, 22]), Ok(22));
    }

    /// A length below the seven bytes of a header and a data packet's header leaves no PDU; a
    /// driver that took it would wait for a negative rest.
    #[test]
    fn a_length_below_seven_bytes_is_refused() {
        assert_eq!(packet_length([3, 0, 0, 6]), Err(Error::PacketLength(6)));
        assert_eq!(packet_length([3, 0, 0, 7]), Ok(7));
        assert_eq!(encode_header(6, &mut [0; 4]), Err(Error::PacketLength(6)));
        assert_eq!(
            encode_header(65_536, &mut [0; 4]),
            Err(Error::PacketLength(65_536))
        );
    }
}
