//! The rules of a block's traffic (specification 49 §8 item 3). Each expected value is worked out
//! from the specification's limits: 64 KiB of bytes and 4,096 pieces kept, 256 pieces and 4,096
//! bytes to a part.

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use core::net::{Ipv4Addr, SocketAddrV4};

use super::{Bytes, Content, Direction, Limits, Traffic, PART_BYTES, PART_PIECES};
use crate::sockets::client::Ends;
use crate::sockets::history::{Kind, Record};

/// The connection every piece of these tests went on.
const ENDS: Ends = Ends {
    local: Some(SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 2), 50_312)),
    peer: SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 5), 502),
};

/// `data`, which went `direction` in `cycle` on [`ENDS`].
fn sent(cycle: u64, direction: Direction, data: Vec<u8>) -> Bytes {
    Bytes {
        direction,
        cycle,
        ends: ENDS,
        data,
        datagram: false,
    }
}

fn record(kind: Kind) -> Record {
    Record {
        link: String::from("tcp:Main.Client"),
        kind,
        local: None,
        peer: String::from("10.0.0.5:502"),
        address: None,
        error: None,
        text: None,
        attempts: None,
        down_ms: None,
        open_ms: None,
        carried: None,
        repeats: None,
    }
}

fn numbers(part: &super::Part) -> Vec<u64> {
    part.pieces.iter().map(|piece| piece.seq).collect()
}

/// Catches pieces kept out of their order, or with another piece's direction or cycle.
#[test]
fn the_traffic_holds_the_bytes_each_way_in_order_with_their_cycles() {
    let mut traffic = Traffic::new(Limits::COMPUTER);
    traffic.bytes(1, 1_000, sent(7, Direction::Out, vec![1, 2, 3]));
    traffic.bytes(2, 1_500, sent(7, Direction::In, vec![4, 5]));
    traffic.bytes(3, 2_000, sent(8, Direction::In, vec![6]));
    let part = traffic.part(None);
    assert_eq!(numbers(&part), [1, 2, 3]);
    assert_eq!(part.next, 3);
    assert!(!part.lost);
    let kept: Vec<(u64, Direction, u64, Vec<u8>)> = part
        .pieces
        .iter()
        .map(|piece| match &piece.content {
            Content::Bytes(bytes) => {
                assert_eq!(bytes.ends, ENDS, "each piece keeps its connection");
                (
                    piece.time_us,
                    bytes.direction,
                    bytes.cycle,
                    bytes.data.clone(),
                )
            }
            Content::Event(_) => panic!("no event was kept"),
        })
        .collect();
    assert_eq!(
        kept,
        [
            (1_000, Direction::Out, 7, vec![1, 2, 3]),
            (1_500, Direction::In, 7, vec![4, 5]),
            (2_000, Direction::In, 8, vec![6]),
        ]
    );
}

/// Catches an event appended after bytes that came later, instead of in its place.
#[test]
fn an_event_sits_in_its_place_among_the_bytes() {
    let mut traffic = Traffic::new(Limits::COMPUTER);
    traffic.event(1, 100, record(Kind::Connected));
    traffic.bytes(2, 200, sent(1, Direction::Out, vec![9]));
    traffic.event(3, 300, record(Kind::Closed));
    let kinds: Vec<&str> = traffic
        .part(None)
        .pieces
        .iter()
        .map(|piece| match &piece.content {
            Content::Bytes(_) => "bytes",
            Content::Event(record) => record.kind.name(),
        })
        .collect();
    assert_eq!(kinds, ["connected", "bytes", "closed"]);
}

/// Catches a limit of 64 KiB not kept, or the newest piece displaced instead of the oldest: five
/// pieces of 16,384 bytes hold 81,920 bytes, so the first goes and the other four hold exactly
/// 65,536.
#[test]
fn the_oldest_piece_is_displaced_beyond_64_kib() {
    let mut traffic = Traffic::new(Limits::COMPUTER);
    for seq in 1..=5 {
        traffic.bytes(seq, seq * 10, sent(seq, Direction::In, vec![0; 16_384]));
    }
    let kept: Vec<u64> = traffic.pieces().map(|piece| piece.seq).collect();
    assert_eq!(kept, [2, 3, 4, 5]);
    assert_eq!(
        traffic.pieces().map(super::Piece::len).sum::<usize>(),
        65_536
    );
}

/// Catches the limit of 4,096 pieces not kept for small pieces, which a chatty protocol gives.
#[test]
fn at_most_4096_pieces_are_kept() {
    let mut traffic = Traffic::new(Limits::COMPUTER);
    for seq in 1..=4_097 {
        traffic.bytes(seq, seq, sent(0, Direction::Out, vec![1]));
    }
    let kept: Vec<u64> = traffic.pieces().map(|piece| piece.seq).collect();
    assert_eq!(kept.len(), 4_096);
    assert_eq!(kept.first(), Some(&2));
    assert_eq!(kept.last(), Some(&4_097));
}

/// Catches an event that does not count as a piece, which would let events grow without a bound.
#[test]
fn events_count_as_pieces_but_hold_no_bytes() {
    let mut traffic = Traffic::new(Limits {
        bytes: 1_000,
        pieces: 3,
    });
    traffic.bytes(1, 1, sent(0, Direction::In, vec![0; 10]));
    traffic.event(2, 2, record(Kind::Failed));
    traffic.event(3, 3, record(Kind::Failed));
    traffic.event(4, 4, record(Kind::Failed));
    let kept: Vec<u64> = traffic.pieces().map(|piece| piece.seq).collect();
    assert_eq!(kept, [2, 3, 4]);
    assert!(traffic.pieces().all(super::Piece::is_empty));
}

/// Catches a part longer than 256 pieces, or a client that follows with `after` and misses or
/// repeats a piece: 300 pieces of one byte come as 256 and 44, and then none.
#[test]
fn a_part_holds_at_most_256_pieces_and_after_follows_on() {
    let mut traffic = Traffic::new(Limits::COMPUTER);
    for seq in 1..=300 {
        traffic.bytes(seq, seq, sent(0, Direction::In, vec![7]));
    }
    let first = traffic.part(None);
    assert_eq!(first.pieces.len(), PART_PIECES);
    assert_eq!(first.next, 256);
    let second = traffic.part(Some(first.next));
    assert_eq!(numbers(&second), (257..=300).collect::<Vec<u64>>());
    assert_eq!(second.next, 300);
    let third = traffic.part(Some(second.next));
    assert!(third.pieces.is_empty());
    assert_eq!(third.next, 300);
    assert!(!third.lost);
}

/// Catches a part whose bytes exceed 4,096: five pieces of 1,000 bytes come four in the first part,
/// as a fifth would make 5,000.
#[test]
fn a_part_holds_at_most_4096_bytes() {
    let mut traffic = Traffic::new(Limits::COMPUTER);
    for seq in 1..=5 {
        traffic.bytes(seq, seq, sent(0, Direction::Out, vec![0; 1_000]));
    }
    let part = traffic.part(None);
    assert_eq!(numbers(&part), [1, 2, 3, 4]);
    assert!(part.pieces.iter().map(super::Piece::len).sum::<usize>() <= PART_BYTES);
    assert_eq!(numbers(&traffic.part(Some(4))), [5]);
}

/// Catches a piece longer than a part that never comes, which would stop a client for good.
#[test]
fn a_piece_longer_than_a_part_comes_alone() {
    let mut traffic = Traffic::new(Limits::COMPUTER);
    traffic.bytes(1, 1, sent(0, Direction::In, vec![0; 16_384]));
    traffic.bytes(2, 2, sent(0, Direction::In, vec![0; 10]));
    assert_eq!(numbers(&traffic.part(None)), [1]);
    assert_eq!(numbers(&traffic.part(Some(1))), [2]);
}

/// Catches `lost` set for a gap in the numbers that another block's pieces took, or not set when
/// pieces after `after` were displaced.
#[test]
fn lost_says_that_pieces_after_the_number_were_displaced() {
    let mut traffic = Traffic::new(Limits {
        bytes: 10,
        pieces: 100,
    });
    traffic.bytes(10, 1, sent(0, Direction::In, vec![0; 6]));
    traffic.bytes(20, 2, sent(0, Direction::In, vec![0; 6]));
    let behind = traffic.part(Some(5));
    assert!(behind.lost);
    assert_eq!(numbers(&behind), [20]);
    let caught_up = traffic.part(Some(10));
    assert!(!caught_up.lost);
    assert_eq!(numbers(&caught_up), [20]);
    let mut gaps = Traffic::new(Limits::COMPUTER);
    gaps.bytes(10, 1, sent(0, Direction::In, vec![1]));
    gaps.bytes(20, 2, sent(0, Direction::In, vec![2]));
    let followed = gaps.part(Some(15));
    assert!(!followed.lost);
    assert_eq!(numbers(&followed), [20]);
}

/// Catches an empty answer whose `next` is not what the client followed, or 0 without it.
#[test]
fn next_without_pieces_is_the_number_followed_or_0() {
    let traffic = Traffic::new(Limits::COMPUTER);
    assert_eq!(traffic.part(None).next, 0);
    assert_eq!(traffic.part(Some(42)).next, 42);
}

/// Catches a read of no bytes, a connection's end, kept as a piece.
#[test]
fn nothing_that_went_is_no_piece() {
    let mut traffic = Traffic::new(Limits::COMPUTER);
    traffic.bytes(1, 1, sent(0, Direction::In, Vec::new()));
    assert!(traffic.part(None).pieces.is_empty());
}

/// Catches a UDP datagram without bytes dropped from the traffic, as a TCP read of no bytes is
/// (§8 item 3): a program sees an empty datagram by its sender, so the traffic keeps it, with the
/// peer it came from, and counts it as a piece but adds no bytes to the limit.
#[test]
fn a_datagram_without_bytes_is_a_piece() {
    let mut traffic = Traffic::new(Limits {
        bytes: 4,
        pieces: 3,
    });
    let empty = Bytes {
        datagram: true,
        ..sent(0, Direction::In, Vec::new())
    };
    traffic.bytes(1, 1, empty.clone());
    traffic.bytes(2, 2, empty);
    let kept: Vec<(u64, usize)> = traffic
        .pieces()
        .map(|piece| (piece.seq, piece.len()))
        .collect();
    assert_eq!(kept, [(1, 0), (2, 0)]);
    // The pieces limit holds for them: a third and a fourth displace the first.
    traffic.bytes(3, 3, sent(0, Direction::In, vec![9]));
    traffic.bytes(4, 4, sent(0, Direction::In, vec![9]));
    let kept: Vec<u64> = traffic.pieces().map(|piece| piece.seq).collect();
    assert_eq!(kept, [2, 3, 4]);
}

/// Catches a piece longer than the limit that displaces itself: it stays, alone.
#[test]
fn a_piece_longer_than_the_limit_stays_alone() {
    let mut traffic = Traffic::new(Limits {
        bytes: 4,
        pieces: 10,
    });
    traffic.bytes(1, 1, sent(0, Direction::In, vec![0; 3]));
    traffic.bytes(2, 2, sent(0, Direction::In, vec![0; 8]));
    let kept: Vec<u64> = traffic.pieces().map(|piece| piece.seq).collect();
    assert_eq!(kept, [2]);
}
