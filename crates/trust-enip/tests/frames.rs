//! Every frame of specification 50 §2, byte by byte, as worked out by hand from the layouts the
//! specification cites: the encapsulation header and its commands (Volume 2, chapter 2), the
//! Message Router's request and reply and `Unconnected_Send` (Volume 1, chapters 2 and 3), the
//! segments of a tag's path (Volume 1, Appendix C), the Logix tag services (1756-PM020) and
//! `Multiple_Service_Packet` (Volume 1, Appendix A).

use trust_enip::cip::{self, Parts, Reply, Request, Routed};
use trust_enip::encap;
use trust_enip::identity::{self, Identity};
use trust_enip::logix::{self, code, DataType, TagRequest};
use trust_enip::path::{self, Segment, TagError};
use trust_enip::{status, Error, Writer};

const CONTEXT: [u8; 8] = [1, 2, 3, 4, 5, 6, 7, 8];
const SESSION: u32 = 0x1234_5678;

/// What `build` writes into a fresh buffer.
fn written(build: impl FnOnce(&mut Writer<'_>) -> Result<(), Error>) -> Vec<u8> {
    let mut buf = [0u8; 600];
    let mut w = Writer::new(&mut buf);
    build(&mut w).expect("the frame fits");
    w.written().to_vec()
}

/// `Read Tag` of one element of `Speed`, by hand: service `4C`, a path of 4 words (`91`, the
/// length 5, `Speed`, a pad byte), and the count 1.
const READ_SPEED: [u8; 12] = [
    0x4C, 0x04, 0x91, 0x05, b'S', b'p', b'e', b'e', b'd', 0x00, 0x01, 0x00,
];

#[test]
fn register_session_is_version_1_with_no_options() {
    // Catches a version or options field out of place, a length that counts the header, and a
    // context that is not carried.
    let mut buf = [0u8; 64];
    let len = encap::register_session(&mut buf, CONTEXT).unwrap();
    assert_eq!(
        &buf[..len],
        &[
            0x65, 0x00, 0x04, 0x00, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 0, 0, 0, 0,
            0x01, 0x00, 0x00, 0x00,
        ]
    );
}

#[test]
fn a_registration_reply_gives_its_session_and_a_refusal_its_status() {
    // Catches a session read from the wrong bytes, a refusal taken as a session, and a session of
    // 0 taken as one.
    let mut reply = [
        0x65, 0x00, 0x04, 0x00, 0x78, 0x56, 0x34, 0x12, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 0, 0,
        0, 0, 0x01, 0x00, 0x00, 0x00,
    ];
    assert_eq!(encap::registered(&reply), Ok(SESSION));
    reply[8] = 0x69;
    assert_eq!(
        encap::registered(&reply),
        Err(Error::Encapsulation { status: 0x69 })
    );
    reply[8] = 0;
    reply[4..8].fill(0);
    assert_eq!(
        encap::registered(&reply),
        Err(Error::Session {
            expected: 0,
            actual: 0
        })
    );
}

#[test]
fn unregister_session_is_a_header_alone() {
    // Catches data after the header, which a controller refuses with an invalid length.
    let mut buf = [0u8; 64];
    let len = encap::unregister_session(&mut buf, SESSION, [0; 8]).unwrap();
    assert_eq!(
        &buf[..len],
        &[
            0x66, 0x00, 0x00, 0x00, 0x78, 0x56, 0x34, 0x12, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0,
        ]
    );
}

#[test]
fn a_read_goes_through_unconnected_send_to_the_slot() {
    // The whole frame of a read of `Speed` in slot 0, by hand: the header with 42 bytes of data;
    // interface 0, timeout 0, two items, the null address and 26 bytes of unconnected data; then
    // `Unconnected_Send` to `20 06 24 01` with tick `0A`, 5 ticks, the 12-byte request, and the
    // route `01 00` of one word. Catches a missing route, a size that counts the pad, and items
    // in the wrong order.
    let mut buf = [0u8; 128];
    let len = encap::send_rr_data(&mut buf, SESSION, [0; 8], |w| {
        cip::unconnected_send(w, 0, |w| logix::read_tag(w, "Speed", 1))
    })
    .unwrap();
    let mut expected = vec![
        0x6F, 0x00, 0x2A, 0x00, 0x78, 0x56, 0x34, 0x12, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, // header
        0, 0, 0, 0, 0, 0, 0x02, 0x00, // interface, timeout, two items
        0x00, 0x00, 0x00, 0x00, // null address
        0xB2, 0x00, 0x1A, 0x00, // unconnected data, 26 bytes
        0x52, 0x02, 0x20, 0x06, 0x24, 0x01, 0x0A, 0x05, 0x0C, 0x00,
    ];
    expected.extend_from_slice(&READ_SPEED);
    expected.extend_from_slice(&[0x01, 0x00, 0x01, 0x00]);
    assert_eq!(&buf[..len], expected.as_slice());
    assert_eq!(encap::frame_len(&buf[..4]), Some(66));

    // The routing module reads it back: the embedded request and slot 0.
    let (_, data) = encap::parse(&buf[..len]).unwrap();
    let request = Request::parse(encap::unconnected_data(data).unwrap()).unwrap();
    let routed = Routed::parse(&request).unwrap();
    assert_eq!(routed.embedded, READ_SPEED);
    assert_eq!(routed.slot(), Some(0));
}

#[test]
fn an_odd_embedded_request_is_padded_before_the_route() {
    // `Write Tag` of the SINT 5 to `A` is 11 bytes: `4D`, 2 words of path (`91 01 41 00`), the
    // type `C2 00`, one element, the byte. A pad byte follows it, which its size does not count,
    // and the route of slot 3. Catches a missing pad, which shifts the route by a byte.
    let bytes = written(|w| {
        cip::unconnected_send(w, 3, |w| {
            logix::write_tag(w, "A", DataType::Atomic(code::SINT), 1, &[5])
        })
    });
    assert_eq!(
        bytes,
        [
            0x52, 0x02, 0x20, 0x06, 0x24, 0x01, 0x0A, 0x05, 0x0B, 0x00, 0x4D, 0x02, 0x91, 0x01,
            0x41, 0x00, 0xC2, 0x00, 0x01, 0x00, 0x05, 0x00, 0x01, 0x00, 0x01, 0x03,
        ]
    );
    let routed = Routed::parse(&Request::parse(&bytes).unwrap()).unwrap();
    assert_eq!(routed.embedded.len(), 11);
    assert_eq!(routed.slot(), Some(3));
}

#[test]
fn indices_take_the_smallest_member_segment() {
    // `28 nn` up to 255, `29 00 nnnn` up to 65,535, `2A 00 nnnnnnnn` beyond (§C-1.4.2). Catches
    // an index written in one size for all, or without the pad byte of the larger sizes.
    let path = |tag: &str| written(|w| path::write_tag(w, tag));
    assert_eq!(
        path("Arr[3]"),
        [0x91, 0x03, b'A', b'r', b'r', 0x00, 0x28, 0x03]
    );
    assert_eq!(
        path("Arr[300]"),
        [0x91, 0x03, b'A', b'r', b'r', 0x00, 0x29, 0x00, 0x2C, 0x01]
    );
    assert_eq!(
        path("Arr[70000]"),
        [0x91, 0x03, b'A', b'r', b'r', 0x00, 0x2A, 0x00, 0x70, 0x11, 0x01, 0x00]
    );
    assert_eq!(
        path("M[1, 2]"),
        [0x91, 0x01, b'M', 0x00, 0x28, 0x01, 0x28, 0x02]
    );
    let mut program = vec![0x91, 0x0C];
    program.extend_from_slice(b"Program:Main");
    program.extend_from_slice(&[0x91, 0x05]);
    program.extend_from_slice(b"Count");
    program.push(0x00);
    assert_eq!(path("Program:Main.Count"), program);
    assert_eq!(
        path("Local:1:I.Data[0]")[..11],
        [0x91, 0x09, b'L', b'o', b'c', b'a', b'l', b':', b'1', b':', b'I']
    );
}

#[test]
fn a_malformed_tag_is_refused_before_a_byte_is_written() {
    // Specification 50 §4 item 1. Catches a name the controller would refuse with a path error
    // that the runtime could have named itself.
    let refused = |tag: &str| {
        let mut buf = [0u8; 64];
        let mut w = Writer::new(&mut buf);
        match path::write_tag(&mut w, tag) {
            Err(Error::Tag(error)) => error,
            other => panic!("{tag}: {other:?}"),
        }
    };
    assert_eq!(refused(""), TagError::Empty);
    assert_eq!(refused("a..b"), TagError::EmptyName);
    assert_eq!(refused("a.[1]"), TagError::EmptyName);
    assert_eq!(refused("1abc"), TagError::BadStart);
    assert_eq!(refused("a.5"), TagError::BadStart);
    assert_eq!(refused("a-b"), TagError::BadCharacter('-'));
    assert_eq!(refused("a[1"), TagError::BadIndex);
    assert_eq!(refused("a[x]"), TagError::BadIndex);
    assert_eq!(refused("a[]"), TagError::BadIndex);
    assert_eq!(refused("a[-1]"), TagError::BadIndex);
    assert_eq!(refused("a[4294967296]"), TagError::BadIndex);
    assert_eq!(refused("a[1,2,3,4]"), TagError::TooManyIndices);
    assert_eq!(refused(&"a".repeat(256)), TagError::NameTooLong);
}

#[test]
fn a_controller_reads_the_segments_back() {
    // Catches a pad byte read as a segment, and the 16- and 32-bit forms read without their pad.
    let bytes = written(|w| path::write_tag(w, "Odd.Arr[300,70000,7]"));
    let segments: Vec<Segment<'_>> = path::segments(&bytes).map(Result::unwrap).collect();
    assert_eq!(
        segments,
        [
            Segment::Symbol(b"Odd"),
            Segment::Symbol(b"Arr"),
            Segment::Member(300),
            Segment::Member(70_000),
            Segment::Member(7),
        ]
    );
    let route: Vec<_> = path::segments(&cip::CONNECTION_MANAGER)
        .map(Result::unwrap)
        .collect();
    assert_eq!(route, [Segment::Class(6), Segment::Instance(1)]);
    assert!(path::segments(&[0x91, 0x05, b'a']).next().unwrap().is_err());
}

#[test]
fn the_fragmented_services_carry_their_offset() {
    // `Read Tag Fragmented` of 10 elements of `A` from byte 400 (`90 01 00 00`), and `Write Tag
    // Fragmented` of one `STRING` (`A0 02 CE 0F`) from byte 0. Catches the offset before the
    // count, and a structure written without its handle.
    assert_eq!(
        written(|w| logix::read_tag_fragmented(w, "A", 10, 400)),
        [0x52, 0x02, 0x91, 0x01, b'A', 0x00, 0x0A, 0x00, 0x90, 0x01, 0x00, 0x00]
    );
    assert_eq!(
        written(|w| logix::write_tag_fragmented(
            w,
            "S",
            DataType::Structure(code::STRING_HANDLE),
            1,
            0,
            &[1, 2, 3, 4]
        )),
        [
            0x53, 0x02, 0x91, 0x01, b'S', 0x00, 0xA0, 0x02, 0xCE, 0x0F, 0x01, 0x00, 0, 0, 0, 0, 1,
            2, 3, 4,
        ]
    );
}

#[test]
fn a_read_reply_gives_its_type_and_its_bytes() {
    // A `DINT` of 1000 (`E8 03 00 00`) and a Logix `STRING` (`A0 02 CE 0F` and 88 bytes). Catches
    // a structure's handle taken for data, and a reply to another service taken for the read's.
    let dint = [0xCC, 0x00, 0x00, 0x00, 0xC4, 0x00, 0xE8, 0x03, 0x00, 0x00];
    let reply = Reply::answering(&dint, 0x4C).unwrap();
    assert_eq!(reply.status, 0);
    assert_eq!(
        logix::read_data(&reply).unwrap(),
        (DataType::Atomic(code::DINT), &[0xE8, 0x03, 0x00, 0x00][..])
    );
    let mut string = vec![0xCC, 0x00, 0x00, 0x00, 0xA0, 0x02, 0xCE, 0x0F];
    string.extend_from_slice(&[0u8; 88]);
    let reply = Reply::parse(&string).unwrap();
    let (ty, data) = logix::read_data(&reply).unwrap();
    assert_eq!(ty, DataType::Structure(code::STRING_HANDLE));
    assert_eq!((ty.name(), ty.code(), data.len()), ("STRING", 0x0FCE, 88));
    assert_eq!(
        Reply::answering(&dint, 0x4D),
        Err(Error::Service {
            expected: 0xCD,
            actual: 0xCC
        })
    );
}

#[test]
fn an_error_reply_gives_its_statuses() {
    // `05` without an extended status; `FF` with `07 21`, Logix's type mismatch; and a routing
    // module's `01` with `12 03` and the remaining path's size. Catches an extended status read
    // as data, and a missing one read as 0's neighbour.
    let unknown = Reply::parse(&[0xCC, 0x00, 0x05, 0x00]).unwrap();
    assert_eq!((unknown.status, unknown.ext_status()), (0x05, 0));
    let mismatch = Reply::parse(&[0xCD, 0x00, 0xFF, 0x01, 0x07, 0x21]).unwrap();
    assert_eq!((mismatch.status, mismatch.ext_status()), (0xFF, 0x2107));
    let route = Reply::parse(&[0xD2, 0x00, 0x01, 0x01, 0x12, 0x03, 0x00]).unwrap();
    assert_eq!(
        (route.status, route.ext_status(), route.data),
        (0x01, 0x0312, &[0x00][..])
    );
    assert_eq!(status::general(0x05), Some("path destination unknown"));
    assert_eq!(
        status::extended(0x01, 0x0312),
        Some("link address not valid")
    );
    assert_eq!(
        status::extended(0xFF, 0x2107),
        Some("data type does not match the tag")
    );
    assert_eq!(status::encapsulation(0x64), Some("invalid session handle"));
    assert_eq!(status::general(0x42), None);
}

#[test]
fn a_controller_writes_a_reply_as_the_client_reads_it() {
    // Catches a reply service without bit 7 and an extended status without its size.
    assert_eq!(
        written(|w| cip::write_reply(w, 0x4C, 0, &[], |w| {
            DataType::Atomic(code::DINT).write(w)?;
            w.u32(1000)
        })),
        [0xCC, 0x00, 0x00, 0x00, 0xC4, 0x00, 0xE8, 0x03, 0x00, 0x00]
    );
    assert_eq!(
        written(|w| cip::write_reply(w, 0x4D, 0xFF, &[0x2107], |_| Ok(()))),
        [0xCD, 0x00, 0xFF, 0x01, 0x07, 0x21]
    );
}

#[test]
fn a_controller_reads_the_tag_services() {
    // Catches the offset of a fragmented service read as data, and a write's type read short.
    let read = Request::parse(&READ_SPEED).unwrap();
    assert_eq!(
        TagRequest::parse(&read).unwrap(),
        Some(TagRequest::Read {
            path: &READ_SPEED[2..10],
            elements: 1,
            offset: 0,
            fragmented: false,
        })
    );
    let bytes = written(|w| {
        logix::write_tag_fragmented(w, "S", DataType::Structure(0x0FCE), 1, 88, &[9, 9])
    });
    let write = Request::parse(&bytes).unwrap();
    assert_eq!(
        TagRequest::parse(&write).unwrap(),
        Some(TagRequest::Write {
            path: &[0x91, 0x01, b'S', 0x00],
            ty: DataType::Structure(0x0FCE),
            elements: 1,
            offset: 88,
            data: &[9, 9],
            fragmented: true,
        })
    );
    let other = Request::parse(&[0x01, 0x02, 0x20, 0x01, 0x24, 0x01]).unwrap();
    assert_eq!(TagRequest::parse(&other).unwrap(), None);
}

#[test]
fn many_reads_go_in_one_multiple_service_packet() {
    // Two reads of 8 bytes each: `0A`, the Message Router's path `20 02 24 01`, the count 2, the
    // offsets 6 and 14 from the count, and the requests. The reply's offsets 6 and 16 mark a
    // 10-byte and an 8-byte reply. Catches offsets counted from the service instead of the
    // count, and a last part cut short.
    let first = [0x4C, 0x02, 0x91, 0x01, b'A', 0x00, 0x01, 0x00];
    let second = [0x4C, 0x02, 0x91, 0x01, b'B', 0x00, 0x01, 0x00];
    let bytes = written(|w| {
        cip::multiple_service(w, 2, |index, w| {
            logix::read_tag(w, if index == 0 { "A" } else { "B" }, 1)
        })
    });
    let mut expected = vec![
        0x0A, 0x02, 0x20, 0x02, 0x24, 0x01, 0x02, 0x00, 0x06, 0x00, 0x0E, 0x00,
    ];
    expected.extend_from_slice(&first);
    expected.extend_from_slice(&second);
    assert_eq!(bytes, expected);

    let request = Request::parse(&bytes).unwrap();
    let parts = Parts::parse(request.data).unwrap();
    assert_eq!(
        (parts.len(), parts.get(0), parts.get(1)),
        (2, Some(&first[..]), Some(&second[..]))
    );

    let first_reply = [0xCC, 0x00, 0x00, 0x00, 0xC4, 0x00, 0x01, 0x00, 0x00, 0x00];
    let second_reply = [0xCC, 0x00, 0x00, 0x00, 0xC3, 0x00, 0x02, 0x00];
    let replies = written(|w| {
        cip::write_reply(w, 0x0A, 0, &[], |w| {
            cip::write_replies(w, 2, |index, w| {
                w.bytes(if index == 0 {
                    &first_reply[..]
                } else {
                    &second_reply[..]
                })
            })
        })
    });
    let mut expected = vec![0x8A, 0x00, 0x00, 0x00, 0x02, 0x00, 0x06, 0x00, 0x10, 0x00];
    expected.extend_from_slice(&first_reply);
    expected.extend_from_slice(&second_reply);
    assert_eq!(replies, expected);
    let reply = Reply::answering(&replies, 0x0A).unwrap();
    let parts = Parts::parse(reply.data).unwrap();
    assert_eq!(parts.get(0), Some(&first_reply[..]));
    assert_eq!(parts.get(1), Some(&second_reply[..]));
    assert_eq!(parts.get(2), None);
    assert!(Parts::parse(&[0x02, 0x00, 0x06, 0x00, 0x40, 0x00]).is_err());
}

#[test]
fn list_identity_names_the_device() {
    // A reply by hand: one item `0C 00` of 45 bytes, version 1, the socket address 127.0.0.1:44818
    // big-endian (`00 02 AF 12 7F 00 00 01` and 8 zeros), vendor 1, type 14, product 54, revision
    // 33.11, status `16#3060`, serial `16#C0FFEE01`, the name `1756-L83E/B` and the state 0.
    // Catches the socket address read little-endian into the identity, and the name's length.
    let mut buf = [0u8; 128];
    let identity = Identity {
        vendor: 1,
        device_type: 14,
        product_code: 54,
        revision: (33, 11),
        status: 0x3060,
        serial: 0xC0FF_EE01,
        product_name: b"1756-L83E/B",
    };
    let len = identity::write_listed(&mut buf, CONTEXT, [127, 0, 0, 1], 44818, &identity).unwrap();
    let mut expected = vec![
        0x63, 0x00, 0x33, 0x00, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 0, 0, 0,
        0, // header
        0x01, 0x00, 0x0C, 0x00, 0x2D, 0x00, 0x01, 0x00, 0x00, 0x02, 0xAF, 0x12, 0x7F, 0x00, 0x00,
        0x01, 0, 0, 0, 0, 0, 0, 0, 0, // item and socket address
        0x01, 0x00, 0x0E, 0x00, 0x36, 0x00, 0x21, 0x0B, 0x60, 0x30, 0x01, 0xEE, 0xFF, 0xC0, 0x0B,
    ];
    expected.extend_from_slice(b"1756-L83E/B");
    expected.push(0x00);
    assert_eq!(&buf[..len], expected.as_slice());
    assert_eq!(identity::listed(&buf[..len]), Ok(identity));
    let mut request = [0u8; 24];
    assert_eq!(encap::list_identity(&mut request, CONTEXT).unwrap(), 24);
    assert_eq!(request[..4], [0x63, 0x00, 0x00, 0x00]);
}

#[test]
fn a_frame_that_does_not_fit_or_does_not_read_is_refused() {
    // Catches a frame written past its buffer, a length that is not checked, and a reply of
    // another session taken.
    let mut short = [0u8; 27];
    assert_eq!(
        encap::register_session(&mut short, CONTEXT),
        Err(Error::BufferTooSmall {
            needed: 28,
            available: 27
        })
    );
    let mut buf = [0u8; 128];
    let len =
        encap::send_rr_data(&mut buf, SESSION, [0; 8], |w| w.bytes(&[0xCC, 0, 0, 0])).unwrap();
    assert_eq!(
        encap::parse(&buf[..len - 1]),
        Err(Error::Length {
            declared: 20,
            actual: 19
        })
    );
    assert_eq!(
        encap::rr_data(&buf[..len], SESSION),
        Ok(&[0xCC, 0, 0, 0][..])
    );
    assert_eq!(
        encap::rr_data(&buf[..len], 7),
        Err(Error::Session {
            expected: 7,
            actual: SESSION
        })
    );
    assert_eq!(encap::frame_len(&buf[..3]), None);
}
