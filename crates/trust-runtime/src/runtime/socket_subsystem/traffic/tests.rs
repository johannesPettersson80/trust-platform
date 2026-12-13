//! The store of the blocks' traffic (specification 49 §8 item 3): one count numbers the pieces of
//! every block, each block keeps the computer's 64 KiB, and the traffic of a block that is no
//! longer in the program is dropped. The expected values are worked out from the specification.

use rustc_hash::FxHashSet;
use smol_str::SmolStr;
use std::net::{Ipv4Addr, SocketAddrV4};

use trust_runtime_core::sockets::client::Ends;
use trust_runtime_core::sockets::history::{Kind, Record};
use trust_runtime_core::sockets::traffic::{Bytes, Content, Direction};

use super::{Kept, TrafficStore};

fn bytes(data: Vec<u8>) -> Kept {
    Kept::Bytes(
        Bytes {
            direction: Direction::Out,
            cycle: 1,
            ends: Ends {
                local: Some(SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 2), 50_312)),
                peer: SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 5), 502),
            },
            data,
        },
        10,
    )
}

fn connected(link: &str) -> Kept {
    Kept::Event(
        Record {
            link: link.to_string(),
            kind: Kind::Connected,
            local: None,
            peer: "10.0.0.5:502".to_string(),
            error: None,
            text: None,
            attempts: None,
            down_ms: None,
            open_ms: None,
            carried: None,
            repeats: None,
        },
        20,
    )
}

/// The numbers of the pieces the part from the oldest piece of `link` holds.
fn numbers(store: &TrafficStore, link: &str) -> Vec<u64> {
    store
        .part(link, None)
        .expect("the link's traffic")
        .pieces
        .iter()
        .map(|piece| piece.seq)
        .collect()
}

fn links(names: &[&str]) -> FxHashSet<SmolStr> {
    names.iter().copied().map(SmolStr::new).collect()
}

/// Catches pieces numbered for each block on its own: a client that follows one block would then
/// skip or repeat pieces.
#[test]
fn one_count_numbers_the_pieces_of_every_block_in_the_order_they_are_kept() {
    let store = TrafficStore::default();
    store.keep("tcp:Main.a", vec![bytes(vec![1])]);
    store.keep("tcp:Main.b", vec![bytes(vec![2]), connected("tcp:Main.b")]);
    store.keep("tcp:Main.a", vec![bytes(vec![3])]);
    assert_eq!(numbers(&store, "tcp:Main.a"), [1, 4]);
    assert_eq!(numbers(&store, "tcp:Main.b"), [2, 3]);
    let b = store.part("tcp:Main.b", None).expect("b's traffic");
    assert!(
        matches!(&b.pieces[1].content, Content::Event(record) if record.kind == Kind::Connected),
        "the event in its place"
    );
    assert_eq!(b.pieces[1].time_us, 20, "the event at its own time");
}

/// Catches a store that keeps more or less than a computer's 64 KiB for a block: of five pieces of
/// 16,384 bytes, 81,920 in all, the newest four, 65,536 bytes, stay, and the first is lost.
#[test]
fn a_block_keeps_the_newest_64_kib() {
    let store = TrafficStore::default();
    for _ in 0..5 {
        store.keep("tcp:Main.a", vec![bytes(vec![0; 16_384])]);
    }
    // A piece longer than a part comes alone (§8 item 3).
    let first = store.part("tcp:Main.a", Some(0)).expect("the traffic");
    assert_eq!(first.pieces.len(), 1);
    assert_eq!(first.pieces[0].seq, 2);
    assert!(first.lost, "piece 1 was displaced");
    let mut kept = 0;
    let mut after = Some(0);
    loop {
        let part = store.part("tcp:Main.a", after).expect("the traffic");
        if part.pieces.is_empty() {
            break;
        }
        kept += part.pieces.iter().map(|piece| piece.len()).sum::<usize>();
        after = Some(part.next);
    }
    assert_eq!(kept, 65_536);
}

/// Catches the traffic of a block that is gone kept, a block that has kept nothing refused as
/// unknown, and the traffic of a block that stays dropped.
#[test]
fn the_traffic_of_a_block_no_longer_in_the_program_is_dropped() {
    let store = TrafficStore::default();
    store.keep("tcp:Main.a", vec![bytes(vec![1])]);
    store.keep("tcp:Main.b", vec![bytes(vec![2])]);
    store.retain(&links(&["tcp:Main.b", "tcp_server:Main.c"]));
    assert!(store.part("tcp:Main.a", None).is_none(), "a is gone");
    assert_eq!(numbers(&store, "tcp:Main.b"), [2]);
    let c = store
        .part("tcp_server:Main.c", None)
        .expect("c has a traffic");
    assert!(c.pieces.is_empty());
    assert_eq!(c.next, 0);
}

/// Catches a numbering that starts again with a block's new traffic: a client that read piece 1
/// of the block before its traffic was dropped would take the new first piece for one it read.
#[test]
fn a_traffic_that_begins_again_continues_the_count() {
    let store = TrafficStore::default();
    store.keep("tcp:Main.a", vec![bytes(vec![1])]);
    store.retain(&links(&[]));
    store.retain(&links(&["tcp:Main.a"]));
    store.keep("tcp:Main.a", vec![bytes(vec![2])]);
    assert_eq!(numbers(&store, "tcp:Main.a"), [2]);
    let after_the_old_piece = store.part("tcp:Main.a", Some(1)).expect("the traffic");
    assert_eq!(
        after_the_old_piece.pieces.len(),
        1,
        "the new piece is not skipped"
    );
    assert!(!after_the_old_piece.lost);
}
