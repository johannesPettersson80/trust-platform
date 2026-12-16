//! The traffic and the captures the blocks of a device keep (specification 49 §8 item 3; specification
//! 34 Appendix D.2): the order of its pieces, the smaller traffic of a chip, the latest capture and
//! the memory a block's traffic takes.

use trust_runtime_core::sockets::traffic::{Bytes, Content, Direction};

use super::*;

#[test]
fn the_traffic_keeps_each_blocks_events_and_bytes_in_order_and_answers_by_link() {
    // §8 item 3: the pieces of a block's traffic, its events among its bytes, are numbered from
    // one count and `comm.traffic` gives those after a piece; no other link has traffic.
    let mut program = switched_on_client();
    let mut bench = Bench::new(&mut program, Limits::COMPUTER);
    let sent = Bytes {
        direction: Direction::Out,
        cycle: 2,
        ends: ends(),
        data: b"abc".to_vec(),
        datagram: false,
    };
    bench.wire.borrow_mut().happened.extend([
        Happened::Event(Event::Connected(ends()), 5),
        Happened::Bytes(sent, 6),
    ]);
    program.call();
    bench.scan(&mut program, 20);
    let part = bench.blocks.traffic_part("tcp:Main.Block", None).unwrap();
    assert_eq!(part.pieces.len(), 2);
    assert!(matches!(part.pieces[0].content, Content::Event(_)));
    assert!(matches!(part.pieces[1].content, Content::Bytes(_)));
    assert_eq!(part.next, part.pieces[1].seq);
    let after = bench
        .blocks
        .traffic_part("tcp:Main.Block", Some(part.pieces[0].seq))
        .unwrap();
    assert_eq!(after.pieces.len(), 1);
    assert!(bench.blocks.traffic_part("tcp:Main.Other", None).is_none());
    assert_eq!(
        bench.blocks.traffic_pieces("tcp:Main.Block").unwrap().len(),
        2
    );
}

#[test]
fn a_chips_smaller_traffic_keeps_only_its_newest_bytes() {
    // Specification 34 Appendix H.4: a chip keeps `traffic_bytes` bytes in `traffic_pieces`
    // pieces; 512 bytes in 8 pieces keep the newest two of three 300-byte pieces.
    let mut program = switched_on_client();
    let limits = Limits {
        bytes: 512,
        pieces: 8,
    };
    let mut bench = Bench::new(&mut program, limits);
    let piece = |cycle: u64| {
        Happened::Bytes(
            Bytes {
                direction: Direction::In,
                cycle,
                ends: ends(),
                data: vec![u8::try_from(cycle).unwrap(); 300],
                datagram: false,
            },
            cycle,
        )
    };
    bench
        .wire
        .borrow_mut()
        .happened
        .extend([piece(1), piece(2), piece(3)]);
    program.call();
    bench.scan(&mut program, 20);
    // Asked after piece 0, the part tells that pieces after it were displaced.
    let part = bench
        .blocks
        .traffic_part("tcp:Main.Block", Some(0))
        .unwrap();
    let kept: Vec<u64> = part
        .pieces
        .iter()
        .filter_map(|piece| match &piece.content {
            Content::Bytes(bytes) => Some(bytes.cycle),
            Content::Event(_) => None,
        })
        .collect();
    assert_eq!(kept, vec![3]);
    assert!(part.lost);
}

#[test]
fn the_latest_capture_is_the_only_one_the_blocks_keep() {
    // §8 item 3: a capture is numbered from 1, a new one replaces the one before, and the older
    // id reads nothing.
    let mut program = switched_on_client();
    let mut bench = Bench::new(&mut program, Limits::COMPUTER);
    let first = bench.blocks.keep_capture(b"first".to_vec());
    assert_eq!(first, 1);
    assert_eq!(bench.blocks.capture_bytes(first), Some(5));
    let second = bench.blocks.keep_capture(b"second!".to_vec());
    assert_eq!(second, 2);
    assert_eq!(bench.blocks.capture_bytes(first), None);
    let mut out = [0u8; 4];
    assert_eq!(bench.blocks.capture_part(second, 3, &mut out), Some(4));
    assert_eq!(&out, b"ond!");
}

#[test]
fn the_memory_for_a_blocks_traffic_is_twice_its_bytes_and_pieces() {
    // Specification 34 Appendix D.2: a chip that keeps 512 bytes in 8 pieces of 192 bytes takes
    // 2 x (512 + 8 x 192) = 4,096 bytes for a block, 8,192 for two.
    let limits = Limits {
        bytes: 512,
        pieces: 8,
    };
    assert_eq!(DeviceBlocks::traffic_bytes(1, limits), 4_096);
    assert_eq!(DeviceBlocks::traffic_bytes(2, limits), 8_192);
}

#[test]
fn each_opening_and_end_of_a_connection_sits_in_the_traffic_while_the_link_counts_them() {
    // Specification 49 §8 items 2 and 3: a device that opens a connection for each request, three
    // times within a minute, leaves three `connected` and three `closed` in the traffic, each
    // connection's bytes between its own, at the times the connection did them, while the event
    // store records the first of each kind and counts the others. Catches a device that keeps in
    // the traffic only what the link records, or that gives every piece the scan's time.
    let mut program = switched_on_client();
    let mut bench = Bench::new(&mut program, Limits::COMPUTER);
    let time = |millis: u64| 1_800_000_000_000_000 + millis * 1_000;
    let mut happened = Vec::new();
    for request in 0..3u64 {
        let opened = 10 * request;
        happened.push(Happened::Event(Event::Connected(ends()), time(opened)));
        let bytes = Bytes {
            direction: Direction::In,
            cycle: 1,
            ends: ends(),
            data: vec![1, 2],
            datagram: false,
        };
        happened.push(Happened::Bytes(bytes, time(opened + 1)));
        let ended = Event::Ended(
            Failure::closed_by_peer("10.0.1.7", 102),
            Carried {
                bytes_in: 2,
                bytes_out: 0,
            },
        );
        happened.push(Happened::Event(ended, time(opened + 2)));
    }
    bench.wire.borrow_mut().happened.extend(happened);
    program.call();
    bench.scan(&mut program, 20);
    let part = bench.blocks.traffic_part("tcp:Main.Block", None).unwrap();
    let seen: Vec<(&str, u64)> = part
        .pieces
        .iter()
        .map(|piece| {
            let what = match &piece.content {
                Content::Event(record) if record.kind == Kind::Connected => "connected",
                Content::Event(record) if record.kind == Kind::Closed => "closed",
                Content::Event(_) => "other",
                Content::Bytes(_) => "bytes",
            };
            (what, piece.time_us)
        })
        .collect();
    let expected: Vec<(&str, u64)> = [
        ("connected", 0),
        ("bytes", 1),
        ("closed", 2),
        ("connected", 10),
        ("bytes", 11),
        ("closed", 12),
        ("connected", 20),
        ("bytes", 21),
        ("closed", 22),
    ]
    .into_iter()
    .map(|(what, millis)| (what, time(millis)))
    .collect();
    assert_eq!(seen, expected);
    let recorded: Vec<Kind> = bench.records.iter().map(|record| record.kind).collect();
    assert_eq!(recorded, vec![Kind::Connected, Kind::Closed]);
}
