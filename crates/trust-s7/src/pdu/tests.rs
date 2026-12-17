//! The PDUs against bytes worked out by hand from specification 51 §10 items 4 to 6; the frames of
//! §10 item 7 are checked in the crate's integration tests.

use super::*;
use crate::address::Area;

/// An answer PDU numbered `reference` with `parameters` and `data`.
fn answer_pdu(reference: u16, parameters: &[u8], data: &[u8]) -> [u8; 64] {
    let mut out = [0; 64];
    let [r0, r1] = reference.to_be_bytes();
    let [p0, p1] = u16::try_from(parameters.len()).unwrap().to_be_bytes();
    let [d0, d1] = u16::try_from(data.len()).unwrap().to_be_bytes();
    out[..12].copy_from_slice(&[0x32, 0x03, 0x00, 0x00, r0, r1, p0, p1, d0, d1, 0, 0]);
    out[12..12 + parameters.len()].copy_from_slice(parameters);
    out[12 + parameters.len()..12 + parameters.len() + data.len()].copy_from_slice(data);
    out
}

/// Four items in one answer (§10 item 6): a bit, three bytes, a refused item and one byte. The
/// bit and the three bytes are odd and not last, so each is followed by a fill byte; the last
/// byte is not. A decoder without the fill bytes would read the second item's header from the
/// fill, and one that put a fill after the last would run past the answer.
#[test]
fn a_read_answer_skips_the_fill_bytes_between_odd_items() {
    let items = [
        Item::bit(Area::Flags, 10, 3),
        Item::bytes(Area::DataBlock(1), 0, 3),
        Item::bytes(Area::DataBlock(99), 0, 2),
        Item::bytes(Area::Flags, 0, 1),
    ];
    let data = [
        0xFF, 0x03, 0x00, 0x01, 0x01, 0x00, // the bit, its length 1 bit, and the fill
        0xFF, 0x04, 0x00, 0x18, 0xAA, 0xBB, 0xCC, 0x00, // 24 bits, and the fill
        0x0A, 0x00, 0x00, 0x00, // refused: the object does not exist
        0xFF, 0x04, 0x00, 0x08, 0x7F, // the last item, without a fill
    ];
    let pdu = answer_pdu(7, &[READ, 4], &data);
    let answers: [Option<Result<&[u8], u8>>; 5] = {
        let mut answers = decode_read(&pdu[..12 + 2 + data.len()], 7, &items).unwrap();
        [
            answers.next(),
            answers.next(),
            answers.next(),
            answers.next(),
            answers.next(),
        ]
    };
    assert_eq!(
        answers,
        [
            Some(Ok(&[0x01][..])),
            Some(Ok(&[0xAA, 0xBB, 0xCC][..])),
            Some(Err(0x0A)),
            Some(Ok(&[0x7F][..])),
            None
        ]
    );
}

/// Some devices answer bytes as an octet string (transport size 09), whose length counts bytes,
/// not bits: 4 here, not 32.
#[test]
fn an_octet_string_answer_counts_bytes() {
    let items = [Item::bytes(Area::DataBlock(5), 0, 4)];
    let data = [0xFF, 0x09, 0x00, 0x04, 1, 2, 3, 4];
    let pdu = answer_pdu(1, &[READ, 1], &data);
    let mut answers = decode_read(&pdu[..12 + 2 + data.len()], 1, &items).unwrap();
    assert_eq!(answers.next(), Some(Ok(&[1, 2, 3, 4][..])));
}

/// An S7-1200 or S7-1500 without PUT/GET permission refuses a read with class 81 and code 04 in
/// the header (§7 item 1); the decoder gives the class and code, which name `NotPermitted`, not a
/// malformed answer.
#[test]
fn a_header_error_is_the_cpus_refusal_with_its_class_and_code() {
    let mut pdu = answer_pdu(5, &[READ, 0], &[]);
    pdu[10] = 0x81;
    pdu[11] = 0x04;
    let items = [Item::bytes(Area::DataBlock(1), 0, 2)];
    assert_eq!(
        decode_read(&pdu[..14], 5, &items).map(|_| ()),
        Err(Error::Refused {
            class: 0x81,
            code: 0x04
        })
    );
}

/// An answer that does not answer the request: another number, another function, another count
/// of items, another length of an item, an unknown transport size, a request instead of an answer,
/// or no S7 PDU at all. Taking any of them would give a point another point's value.
#[test]
fn an_answer_that_answers_another_request_is_refused() {
    let items = [Item::bytes(Area::DataBlock(1), 0, 4)];
    let data = [0xFF, 0x04, 0x00, 0x20, 1, 2, 3, 4];
    let good = answer_pdu(9, &[READ, 1], &data);
    let length = 12 + 2 + data.len();
    assert!(decode_read(&good[..length], 9, &items).is_ok());
    assert_eq!(
        decode_read(&good[..length], 8, &items).map(|_| ()),
        Err(Error::WrongReference {
            expected: 8,
            got: 9
        })
    );
    assert_eq!(
        decode_write(&good[..length], 9, 1).map(|_| ()),
        Err(Error::WrongFunction {
            expected: WRITE,
            got: READ
        })
    );
    let two = [items[0], items[0]];
    assert_eq!(
        decode_read(&good[..length], 9, &two).map(|_| ()),
        Err(Error::WrongItemCount {
            expected: 2,
            got: 1
        })
    );
    let short = [0xFF, 0x04, 0x00, 0x10, 1, 2];
    let pdu = answer_pdu(9, &[READ, 1], &short);
    assert_eq!(
        decode_read(&pdu[..12 + 2 + short.len()], 9, &items).map(|_| ()),
        Err(Error::WrongDataLength {
            item: 0,
            expected: 4,
            got: 2
        })
    );
    // §10 item 6 defines the sizes 03, 04, 05, 07 and 09; another size has no length to count.
    for size in [0x06, 0x08] {
        let unknown = [0xFF, size, 0x00, 0x04, 1, 2, 3, 4];
        let pdu = answer_pdu(9, &[READ, 1], &unknown);
        assert_eq!(
            decode_read(&pdu[..length], 9, &items).map(|_| ()),
            Err(Error::UnknownTransportSize(size))
        );
    }
    let mut job = good;
    job[1] = 0x01;
    assert_eq!(
        decode_read(&job[..length], 9, &items).map(|_| ()),
        Err(Error::UnexpectedType(0x01))
    );
    assert_eq!(
        decode_read(&[0x33, 0x03], 9, &items).map(|_| ()),
        Err(Error::NotS7(0x33))
    );
    assert_eq!(
        decode_read(&good[..length - 1], 9, &items).map(|_| ()),
        Err(Error::TruncatedS7)
    );
}

/// The CPU answers the PDU size it takes, at most the size asked (§10 item 5). A size above the
/// one asked, or one below 64 that leaves too little room for an item, is refused: a driver that
/// took 1,024 after asking 960 would send requests the CPU refuses.
#[test]
fn a_pdu_size_above_the_one_asked_or_below_64_is_refused() {
    let setup = |size: u16| {
        let [high, low] = size.to_be_bytes();
        answer_pdu(1, &[SETUP, 0x00, 0x00, 0x01, 0x00, 0x01, high, low], &[])
    };
    assert_eq!(decode_setup(&setup(240)[..20], 1, 960), Ok(240));
    assert_eq!(decode_setup(&setup(960)[..20], 1, 960), Ok(960));
    assert_eq!(
        decode_setup(&setup(1_024)[..20], 1, 960),
        Err(Error::PduSize {
            asked: 960,
            answered: 1_024
        })
    );
    assert_eq!(
        decode_setup(&setup(63)[..20], 1, 960),
        Err(Error::PduSize {
            asked: 960,
            answered: 63
        })
    );
}

/// A write of a bit and of three bytes (§10 item 6): the bit as transport size 03 with a length
/// of 1 bit and a fill after its odd byte, the bytes as transport size 04 with 24 bits and no fill
/// as the last item. Worked out: data 6 + 7 = 13 bytes, parameters 2 + 2 × 12 = 26, a PDU of
/// 10 + 26 + 13 = 49 bytes and a packet of 56.
#[test]
fn a_write_of_a_bit_and_three_bytes_is_written_as_worked_out() {
    let bit = Item::bit(Area::Flags, 0, 1);
    let bytes = Item::bytes(Area::DataBlock(2), 5, 3);
    let mut out = [0; 64];
    let length = encode_write(9, &[(bit, &[1]), (bytes, &[1, 2, 3])], &mut out).unwrap();
    let expected = [
        0x03, 0x00, 0x00, 0x38, 0x02, 0xF0, 0x80, // TPKT and COTP
        0x32, 0x01, 0x00, 0x00, 0x00, 0x09, 0x00, 0x1A, 0x00, 0x0D, // the header
        0x05, 0x02, // write, two items
        0x12, 0x0A, 0x10, 0x01, 0x00, 0x01, 0x00, 0x00, 0x83, 0x00, 0x00, 0x01, // M0.1
        0x12, 0x0A, 0x10, 0x02, 0x00, 0x03, 0x00, 0x02, 0x84, 0x00, 0x00, 0x28, // DB2.DBB5
        0x00, 0x03, 0x00, 0x01, 0x01, 0x00, // the bit and its fill
        0x00, 0x04, 0x00, 0x18, 0x01, 0x02, 0x03, // the three bytes
    ];
    assert_eq!(&out[..length], &expected[..]);
}

/// A request of no item or of more than 20, and a write whose bytes are not as many as its item
/// moves, cannot be written: the CPU would refuse it or write the wrong bytes.
#[test]
fn a_request_of_no_item_more_than_20_or_mismatched_bytes_is_refused() {
    let mut out = [0; 512];
    let item = Item::bytes(Area::Flags, 0, 2);
    assert_eq!(encode_read(1, &[], &mut out), Err(Error::ItemCount(0)));
    assert_eq!(
        encode_read(1, &[item; 21], &mut out),
        Err(Error::ItemCount(21))
    );
    assert!(encode_read(1, &[item; 20], &mut out).is_ok());
    assert_eq!(
        encode_write(1, &[(item, &[1, 2, 3])], &mut out),
        Err(Error::BadItem)
    );
    assert_eq!(
        encode_read(1, &[item], &mut [0; 20]),
        Err(Error::BufferTooSmall { needed: 31 })
    );
}

/// The write answer's codes, in the items' order: success, or the code of a refused item.
#[test]
fn a_write_answer_gives_each_items_code() {
    let pdu = answer_pdu(4, &[WRITE, 3], &[0xFF, 0x05, 0xFF]);
    let mut codes = decode_write(&pdu[..12 + 2 + 3], 4, 3).unwrap();
    assert_eq!(
        [codes.next(), codes.next(), codes.next(), codes.next()],
        [Some(Ok(())), Some(Err(0x05)), Some(Ok(())), None]
    );
    assert_eq!(
        decode_write(&pdu[..12 + 2 + 2], 4, 3).map(|_| ()),
        Err(Error::TruncatedS7)
    );
}
