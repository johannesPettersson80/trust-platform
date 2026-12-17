//! The worked examples of specification 51 §10 item 7, byte by byte: the packets the runtime sends
//! for rack 0 and slot 1, and the CPU's answers as the runtime reads them.

use trust_s7::cotp::{self, ConnectionType, Tsaps};
use trust_s7::{pdu, Address, Error};

/// The bytes of `text`, pairs of hexadecimal digits separated by spaces.
fn hex(text: &str) -> Vec<u8> {
    text.split_whitespace()
        .map(|pair| u8::from_str_radix(pair, 16).unwrap())
        .collect()
}

/// The connection request for rack 0 and slot 1 of a PG connection: 22 bytes, the local TSAP 01 00
/// and the remote TSAP 01 01. A request with the slot in the rack's bits, or without the TPDU size,
/// would be refused or reach another CPU.
#[test]
fn the_connection_request_names_rack_0_slot_1() {
    let tsaps = Tsaps::of_rack_and_slot(ConnectionType::Pg, 0, 1).unwrap();
    let mut out = [0; 32];
    let length = cotp::encode_connection_request(tsaps, &mut out).unwrap();
    assert_eq!(
        out[..length],
        hex("03 00 00 16 11 E0 00 00 00 01 00 C0 01 0A C1 02 01 00 C2 02 01 01")
    );
}

/// The CPU's connection confirm accepts the connection, and its disconnect request refuses it
/// (§10 item 2), which `ConnectionRejected` names.
#[test]
fn a_confirm_accepts_and_a_disconnect_request_refuses_the_connection() {
    let confirm = hex("03 00 00 16 11 D0 00 01 00 44 00 C0 01 0A C1 02 01 00 C2 02 01 01");
    assert_eq!(cotp::decode_connection_reply(&confirm), Ok(()));
    let refusal = hex("03 00 00 0B 06 80 00 01 00 44 81");
    assert_eq!(
        cotp::decode_connection_reply(&refusal),
        Err(Error::ConnectionRefused)
    );
    let data = hex("03 00 00 07 02 F0 80");
    assert_eq!(
        cotp::decode_connection_reply(&data),
        Err(Error::UnexpectedTpdu(0xF0))
    );
}

/// Setting up communication for 960 bytes as request 1, and the CPU's answer of 480 bytes, which
/// the connection then uses.
#[test]
fn setting_up_communication_asks_960_and_takes_the_cpus_480() {
    let mut out = [0; 64];
    let length = pdu::encode_setup(1, 960, &mut out).unwrap();
    assert_eq!(
        out[..length],
        hex("03 00 00 19 02 F0 80 32 01 00 00 00 01 00 08 00 00 F0 00 00 01 00 01 03 C0")
    );
    let answer =
        hex("03 00 00 1B 02 F0 80 32 03 00 00 00 01 00 08 00 00 00 00 F0 00 00 01 00 01 01 E0");
    let (data, last) = cotp::data(&answer).unwrap();
    assert!(last);
    assert_eq!(pdu::decode_setup(data, 1, 960), Ok(480));
}

/// Reading `DB10.DBD4` as request 2, and the answer with the `REAL` 100.0, `42 C8 00 00`
/// big-endian.
#[test]
fn reading_db10_dbd4_gives_the_real_100() {
    let item = "DB10.DBD4".parse::<Address>().unwrap().item(4);
    let mut out = [0; 64];
    let length = pdu::encode_read(2, &[item], &mut out).unwrap();
    assert_eq!(
        out[..length],
        hex("03 00 00 1F 02 F0 80 32 01 00 00 00 02 00 0E 00 00 04 01 12 0A 10 02 00 04 00 0A 84 00 00 20")
    );
    let answer = hex(
        "03 00 00 1D 02 F0 80 32 03 00 00 00 02 00 02 00 08 00 00 04 01 FF 04 00 20 42 C8 00 00",
    );
    let (data, _) = cotp::data(&answer).unwrap();
    let mut answers = pdu::decode_read(data, 2, &[item]).unwrap();
    let bytes: [u8; 4] = answers.next().unwrap().unwrap().try_into().unwrap();
    assert!((f32::from_be_bytes(bytes) - 100.0).abs() < f32::EPSILON);
    assert_eq!(answers.next(), None);
}

/// Writing the `INT` 1234, `04 D2`, to `DB10.DBW2` as request 3, and the CPU's answer that took
/// it.
#[test]
fn writing_1234_to_db10_dbw2_is_answered_with_success() {
    let item = "DB10.DBW2".parse::<Address>().unwrap().item(2);
    let value = 1234_i16.to_be_bytes();
    let mut out = [0; 64];
    let length = pdu::encode_write(3, &[(item, &value[..])], &mut out).unwrap();
    assert_eq!(
        out[..length],
        hex("03 00 00 25 02 F0 80 32 01 00 00 00 03 00 0E 00 06 05 01 12 0A 10 02 00 02 00 0A 84 00 00 10 00 04 00 10 04 D2")
    );
    let answer = hex("03 00 00 16 02 F0 80 32 03 00 00 00 03 00 02 00 01 00 00 05 01 FF");
    let (data, _) = cotp::data(&answer).unwrap();
    let codes: Vec<_> = pdu::decode_write(data, 3, 1).unwrap().collect();
    assert_eq!(codes, [Ok(())]);
}
