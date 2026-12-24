//! The store of the blocks' traffic (specification 49 §8 item 3): one count numbers the pieces of
//! every block, each block keeps the computer's 64 KiB, and the traffic of a block that is no
//! longer in the program is dropped. Beside it, the blocks' links as the fleet topology lists them
//! (specification 11 §6.8.1a, "Program socket blocks"): stopped once the program stops, and gone
//! with a block that is no longer in the program. The expected values are worked out from the
//! specifications.

use rustc_hash::FxHashMap;
use smol_str::SmolStr;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::sync::Arc;

use trust_runtime_core::sockets::cause::Cause;
use trust_runtime_core::sockets::client::{BlockKind, Ends, LinkState};
use trust_runtime_core::sockets::history::{Counts, Kind, Record};
use trust_runtime_core::sockets::traffic::{Bytes, Content, Direction};

use super::super::turn::Turn;
use super::{Kept, LinkView, TrafficStore};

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
            datagram: false,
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
            address: None,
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

/// The links `names`, each with a block's turn of its own.
fn links(names: &[&str]) -> FxHashMap<SmolStr, Arc<Turn>> {
    names
        .iter()
        .map(|name| (SmolStr::new(name), Arc::default()))
        .collect()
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
/// unknown, and the traffic of a block that stays dropped. Beside it, a diagnosis that finds no
/// turn for a block in the program, which would test beside its attempts (§8 item 4), or another
/// block's.
#[test]
fn the_traffic_of_a_block_no_longer_in_the_program_is_dropped() {
    let store = TrafficStore::default();
    store.keep("tcp:Main.a", vec![bytes(vec![1])]);
    store.keep("tcp:Main.b", vec![bytes(vec![2])]);
    let retained = links(&["tcp:Main.b", "tcp_server:Main.c"]);
    store.retain(&retained);
    let turn = store.turn("tcp:Main.b").expect("b's turn");
    assert!(Arc::ptr_eq(&turn, &retained["tcp:Main.b"]), "b's own turn");
    assert!(store.turn("tcp:Main.a").is_none(), "a's turn is gone");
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

/// The link of the client at `path` whose attempts to 10.0.0.5:502 are refused, as a scan shows it
/// (specification 49 §7: the refusal's text, with the protocol port 502 names and the operating
/// system's code), after its two attempts, each a failure (§8 item 7).
fn failing(path: &str) -> LinkView {
    LinkView {
        link: SmolStr::new(format!("tcp:{path}")),
        path: SmolStr::new(path),
        kind: BlockKind::TcpClient,
        of_layer: false,
        target: Some(("10.0.0.5".to_string(), 502)),
        last_use: None,
        remote: None,
        answers: false,
        state: Some(LinkState::Failed),
        last_error: "connection refused by 10.0.0.5:502 (Modbus TCP) (os error 111)".to_string(),
        cause: Cause::Refused,
        detail: "10.0.0.5:502, attempt 2, next in 5 s".to_string(),
        counts: Counts {
            failures: 2,
            ..Counts::default()
        },
        times: None,
        open: None,
    }
}

/// Catches a stop that drops the blocks' links or loses a link's address, its `LastError`, that
/// error's cause or its counters, and one that leaves a link in the state the last scan showed:
/// the program stopped, so the topology lists each block stopped, as the stop showed it last, and
/// a block whose communication failed can still be found (specification 49 §8 item 7: the
/// counters stay as the stop left them).
#[test]
fn a_stop_keeps_each_blocks_link_with_its_state_stopped() {
    let store = TrafficStore::default();
    store.show(vec![failing("Main.a"), failing("Main.b")]);
    store.stopped();
    let stopped = |path| LinkView {
        state: None,
        ..failing(path)
    };
    assert_eq!(store.link_views(), [stopped("Main.a"), stopped("Main.b")]);
}

/// Catches the link of a block that an online change removed still listed, and the link of a
/// block that stays dropped with it.
#[test]
fn the_link_of_a_block_no_longer_in_the_program_is_dropped() {
    let store = TrafficStore::default();
    store.show(vec![failing("Main.a"), failing("Main.b")]);
    store.retain(&links(&["tcp:Main.b"]));
    assert_eq!(store.link_views(), [failing("Main.b")]);
}

/// Catches a capture taken from another block's traffic or from part of it: `pieces` gives every
/// piece the block keeps, oldest first, and none for a link no block has.
#[test]
fn the_pieces_of_a_block_are_every_piece_it_keeps_oldest_first() {
    let store = TrafficStore::default();
    store.keep("tcp:Main.a", vec![connected("tcp:Main.a"), bytes(vec![1])]);
    store.keep("tcp:Main.b", vec![bytes(vec![2])]);
    store.keep("tcp:Main.a", vec![bytes(vec![3])]);
    let pieces = store.pieces("tcp:Main.a").expect("a's traffic");
    let seqs: Vec<u64> = pieces.iter().map(|piece| piece.seq).collect();
    assert_eq!(seqs, [1, 2, 4]);
    assert!(store.pieces("tcp:Main.c").is_none());
}

/// Catches a runtime that keeps more than its latest capture, numbers a new capture as the one
/// before, or copies other bytes of the file than those from the offset (§8 item 3).
#[test]
fn the_store_keeps_the_latest_capture_and_copies_it_from_an_offset() {
    let store = TrafficStore::default();
    assert_eq!(store.keep_capture(vec![1, 2, 3]), 1);
    assert_eq!(store.keep_capture(vec![10, 11, 12, 13, 14]), 2);
    assert_eq!(store.capture_bytes(1), None, "capture 1 is gone");
    assert_eq!(store.capture_bytes(2), Some(5));
    let mut out = [0; 3];
    assert_eq!(store.capture_part(2, 1, &mut out), Some(3));
    assert_eq!(out, [11, 12, 13]);
    assert_eq!(
        store.capture_part(2, 3, &mut out),
        Some(2),
        "the rest of the file"
    );
    assert_eq!(out[..2], [13, 14]);
    assert_eq!(store.capture_part(1, 0, &mut out), None);
    assert_eq!(
        store.capture_part(2, 6, &mut out),
        None,
        "past the file's end"
    );
}
