//! ISO transport, class 0 (ISO 8073; specification 51 §10 items 2 and 3), after the TPKT header:
//! the connection request with the TSAPs that name the CPU, the CPU's confirm or refusal, and the
//! data packets that carry the S7 PDUs.

use crate::tpkt;
use crate::Error;

/// The code of a connection request.
const CONNECTION_REQUEST: u8 = 0xE0;
/// The code of a connection confirm.
const CONNECTION_CONFIRM: u8 = 0xD0;
/// The code of a disconnect request.
const DISCONNECT_REQUEST: u8 = 0x80;
/// The code of a data packet.
const DATA: u8 = 0xF0;
/// The bit of a data packet that marks the last packet of a PDU.
const LAST: u8 = 0x80;

/// The bytes before an S7 PDU in a packet the runtime sends: the TPKT header and the data header
/// `02 F0 80`.
pub const DATA_PACKET_HEADER: usize = tpkt::HEADER + 3;

/// The bytes of the connection request the runtime sends.
pub const CONNECTION_REQUEST_LENGTH: usize = 22;

/// The runtime's TSAP: `01 00` (§10 item 3).
pub const LOCAL_TSAP: u16 = 0x0100;

/// The kind of connection the CPU counts the runtime's connection as (§4 item 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionType {
    /// A programming device's connection, `pg`.
    Pg,
    /// An operator panel's connection, `op`.
    Op,
    /// An S7 basic connection, `basic`.
    Basic,
}

impl ConnectionType {
    /// The type that `name` names in `s7.toml`: `pg`, `op` or `basic`.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "pg" => Some(Self::Pg),
            "op" => Some(Self::Op),
            "basic" => Some(Self::Basic),
            _ => None,
        }
    }

    /// Its name in `s7.toml`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Pg => "pg",
            Self::Op => "op",
            Self::Basic => "basic",
        }
    }

    /// The remote TSAP's high byte that names it.
    const fn code(self) -> u8 {
        match self {
            Self::Pg => 0x01,
            Self::Op => 0x02,
            Self::Basic => 0x03,
        }
    }
}

/// The TSAPs of a connection: the runtime's, which calls, and the CPU's, which is called.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tsaps {
    /// The runtime's TSAP, the calling one.
    pub local: u16,
    /// The CPU's TSAP, the called one.
    pub remote: u16,
}

impl Tsaps {
    /// The TSAPs that name the CPU in `rack` (0 to 7) and `slot` (0 to 31) for a connection of
    /// `kind`: [`LOCAL_TSAP`], and the kind's byte and `rack × 32 + slot` (§10 item 3). None for a
    /// rack or a slot out of range.
    #[must_use]
    pub fn of_rack_and_slot(kind: ConnectionType, rack: u8, slot: u8) -> Option<Self> {
        if rack > 7 || slot > 31 {
            return None;
        }
        Some(Self {
            local: LOCAL_TSAP,
            remote: u16::from_be_bytes([kind.code(), rack * 32 + slot]),
        })
    }
}

/// Writes the connection request for `tsaps` into `out` (§10 item 2): the whole packet of
/// [`CONNECTION_REQUEST_LENGTH`] bytes, asking for packets of up to 1,024 bytes. It gives the
/// packet's length.
///
/// # Errors
///
/// [`Error::BufferTooSmall`] for an `out` shorter than the packet.
pub fn encode_connection_request(tsaps: Tsaps, out: &mut [u8]) -> Result<usize, Error> {
    let packet = out
        .get_mut(..CONNECTION_REQUEST_LENGTH)
        .ok_or(Error::BufferTooSmall {
            needed: CONNECTION_REQUEST_LENGTH,
        })?;
    tpkt::encode_header(CONNECTION_REQUEST_LENGTH, packet)?;
    let [local_high, local_low] = tsaps.local.to_be_bytes();
    let [remote_high, remote_low] = tsaps.remote.to_be_bytes();
    packet[tpkt::HEADER..].copy_from_slice(&[
        // The length of the rest, the destination reference, the runtime's reference, class 0.
        0x11,
        CONNECTION_REQUEST,
        0x00,
        0x00,
        0x00,
        0x01,
        0x00,
        // The largest packet, 1,024 bytes.
        0xC0,
        0x01,
        0x0A,
        // The calling and the called TSAP.
        0xC1,
        0x02,
        local_high,
        local_low,
        0xC2,
        0x02,
        remote_high,
        remote_low,
    ]);
    Ok(CONNECTION_REQUEST_LENGTH)
}

/// Reads the CPU's answer to the connection request, the whole packet `packet`: a confirm accepts
/// the connection.
///
/// # Errors
///
/// [`Error::ConnectionRefused`] for a disconnect request, the CPU's refusal, and an error that
/// names what is wrong for any other packet.
pub fn decode_connection_reply(packet: &[u8]) -> Result<(), Error> {
    match tpdu_code(packet)? {
        CONNECTION_CONFIRM => Ok(()),
        DISCONNECT_REQUEST => Err(Error::ConnectionRefused),
        code => Err(Error::UnexpectedTpdu(code)),
    }
}

/// The part of a PDU that the data packet `packet`, a whole packet, carries, and whether it is the
/// PDU's last part (§10 item 2).
///
/// # Errors
///
/// An error that names what is wrong for a packet that is no data packet; a disconnect request is
/// [`Error::ConnectionRefused`].
pub fn data(packet: &[u8]) -> Result<(&[u8], bool), Error> {
    match tpdu_code(packet)? {
        DATA => {}
        DISCONNECT_REQUEST => return Err(Error::ConnectionRefused),
        code => return Err(Error::UnexpectedTpdu(code)),
    }
    // The data header is its length byte, its code and the byte with the last-part bit.
    let header_length = usize::from(packet[tpkt::HEADER]);
    if header_length < 2 {
        return Err(Error::TruncatedCotp);
    }
    let last = packet[tpkt::HEADER + 2] & LAST != 0;
    Ok((&packet[tpkt::HEADER + 1 + header_length..], last))
}

/// The code of the COTP packet in `packet`, a whole packet whose TPKT length is its length and
/// whose COTP header lies within it.
fn tpdu_code(packet: &[u8]) -> Result<u8, Error> {
    let header: [u8; tpkt::HEADER] = packet
        .get(..tpkt::HEADER)
        .and_then(|header| header.try_into().ok())
        .ok_or(Error::PacketLength(packet.len()))?;
    let length = tpkt::packet_length(header)?;
    if length != packet.len() {
        return Err(Error::PacketLength(packet.len()));
    }
    let header_length = usize::from(packet[tpkt::HEADER]);
    if tpkt::HEADER + 1 + header_length > packet.len() || header_length < 2 {
        return Err(Error::TruncatedCotp);
    }
    Ok(packet[tpkt::HEADER + 1])
}

/// Writes the TPKT header and the data header `02 F0 80` of a packet that carries an S7 PDU of
/// `pdu_length` bytes into `out`'s first [`DATA_PACKET_HEADER`] bytes, and gives the packet's
/// length.
pub(crate) fn encode_data_header(pdu_length: usize, out: &mut [u8]) -> Result<usize, Error> {
    let length = DATA_PACKET_HEADER + pdu_length;
    if out.len() < length {
        return Err(Error::BufferTooSmall { needed: length });
    }
    tpkt::encode_header(length, out)?;
    out[tpkt::HEADER..DATA_PACKET_HEADER].copy_from_slice(&[0x02, DATA, LAST]);
    Ok(length)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A remote TSAP built as `slot × 32 + rack`, or without the connection type's byte, would
    /// reach another CPU or none: rack 0 and slot 2 of a PG connection are `01 02`, rack 1 and slot
    /// 3 of an OP connection `02 23`, and rack 0 and slot 1 of a basic one `03 01`.
    #[test]
    fn the_remote_tsap_is_the_type_and_rack_times_32_plus_slot() {
        let tsap = |kind, rack, slot| Tsaps::of_rack_and_slot(kind, rack, slot).unwrap().remote;
        assert_eq!(tsap(ConnectionType::Pg, 0, 2), 0x0102);
        assert_eq!(tsap(ConnectionType::Op, 1, 3), 0x0223);
        assert_eq!(tsap(ConnectionType::Basic, 0, 1), 0x0301);
        assert_eq!(tsap(ConnectionType::Pg, 7, 31), 0x01FF);
        assert_eq!(
            Tsaps::of_rack_and_slot(ConnectionType::Pg, 0, 1)
                .unwrap()
                .local,
            0x0100
        );
    }

    /// Rack 8 would carry into the slot's bits and slot 32 into the rack's: both name another CPU.
    #[test]
    fn a_rack_above_7_or_a_slot_above_31_names_no_cpu() {
        assert_eq!(Tsaps::of_rack_and_slot(ConnectionType::Pg, 8, 0), None);
        assert_eq!(Tsaps::of_rack_and_slot(ConnectionType::Pg, 0, 32), None);
    }

    /// The names of `s7.toml`'s `connection_type`, and no other.
    #[test]
    fn the_connection_types_have_their_file_names() {
        for kind in [
            ConnectionType::Pg,
            ConnectionType::Op,
            ConnectionType::Basic,
        ] {
            assert_eq!(ConnectionType::from_name(kind.name()), Some(kind));
        }
        assert_eq!(ConnectionType::from_name("PG"), None);
        assert_eq!(ConnectionType::from_name("s7"), None);
    }

    /// A data packet whose header claims more bytes than the packet holds would make the PDU start
    /// past its end.
    #[test]
    fn a_data_header_longer_than_its_packet_is_refused() {
        assert_eq!(
            data(&[0x03, 0x00, 0x00, 0x07, 0x05, 0xF0, 0x80]),
            Err(Error::TruncatedCotp)
        );
    }

    /// A packet whose TPKT length differs from the bytes read is a framing fault, not a PDU.
    #[test]
    fn a_packet_must_be_as_long_as_its_header_says() {
        assert_eq!(
            data(&[0x03, 0x00, 0x00, 0x09, 0x02, 0xF0, 0x80, 0x32]),
            Err(Error::PacketLength(8))
        );
    }

    /// A data packet without the last-part bit is one part of a PDU that continues; reading it as
    /// the whole PDU would decode half an answer.
    #[test]
    fn the_last_part_bit_marks_the_end_of_a_pdu() {
        let packet = [0x03, 0x00, 0x00, 0x09, 0x02, 0xF0, 0x00, 0x32, 0x03];
        assert_eq!(data(&packet), Ok((&[0x32, 0x03][..], false)));
        let packet = [0x03, 0x00, 0x00, 0x08, 0x02, 0xF0, 0x80, 0x00];
        assert_eq!(data(&packet), Ok((&[0x00][..], true)));
    }
}
