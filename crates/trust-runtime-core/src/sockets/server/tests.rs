//! Specification 49 §5 item 1: each expected value is worked out by hand from the item's rules,
//! for blocks `A`, `B` and `C` that the walk meets in that order. Each test names the wrong
//! behaviour it catches.

use super::NewClient::{Served, TurnedAway, Waits};
use super::*;

const FIVE_SECONDS: Duration = Duration::from_secs(5);

/// The port with `blocks` enabled on it, in the order of the walk, each waiting 5 s to retry.
fn port(blocks: &[&'static str]) -> Port<&'static str> {
    let mut port = Port::default();
    port.set(blocks.iter().map(|block| (*block, FIVE_SECONDS, false)));
    port
}

/// Catches clients handed over in turn after the last block that got one, a block given a second
/// client, a client handed over while every block serves one, or a block that stays busy after its
/// client is gone.
#[test]
fn a_client_goes_to_the_first_block_in_the_walk_that_has_none() {
    let mut port = port(&["A", "B", "C"]);
    assert_eq!(port.hand_over(), Served(&"A"));
    assert_eq!(port.hand_over(), Served(&"B"));
    port.free(&"A");
    assert_eq!(
        port.hand_over(),
        Served(&"A"),
        "A is free again, and before C"
    );
    assert_eq!(port.hand_over(), Served(&"C"));
    assert_eq!(port.hand_over(), TurnedAway, "every block serves a client");
    port.free(&"B");
    assert_eq!(port.hand_over(), Served(&"B"));
}

/// §5 item 1 (checklist G878): a client that finds no free block waits for one whose client has left, until
/// the block has taken the last of its bytes, and is turned away only while every block's client is
/// connected. Worked by hand: with A's client gone, a new client goes to C, which is free; the next waits,
/// also after the blocks are set again, gets A once it is free, and the one after it is turned away. A
/// block whose client leaves and which then goes off the port holds up nobody. Catches the next client
/// turned away, or given to the block at once, so that the last bytes of the one before are lost, and a
/// client that waits beside a free block or for one that is gone.
#[test]
fn a_client_waits_for_a_block_whose_client_has_left_unless_another_is_free() {
    let all = ["A", "B", "C"].map(|block| (block, FIVE_SECONDS, false));
    let mut port = port(&["A", "B", "C"]);
    assert_eq!(port.hand_over(), Served(&"A"));
    assert_eq!(port.hand_over(), Served(&"B"));
    assert!(port.left(&"A"));
    assert_eq!(port.hand_over(), Served(&"C"));
    assert_eq!(port.hand_over(), Waits);
    port.set(all);
    assert_eq!(port.hand_over(), Waits);
    port.free(&"A");
    assert_eq!(port.hand_over(), Served(&"A"));
    assert_eq!(port.hand_over(), TurnedAway);

    assert!(port.left(&"A"));
    assert_eq!(port.hand_over(), Waits);
    port.set([("B", FIVE_SECONDS, false), ("C", FIVE_SECONDS, false)]);
    assert_eq!(port.hand_over(), TurnedAway);
}

/// Catches a port that forgets its clients when the blocks enabled on it change, so that a block
/// gets a second client, or one that still counts a client for a block that was switched off and
/// on again.
#[test]
fn a_block_that_stays_keeps_its_client_and_one_that_left_has_none() {
    let mut port = port(&["A", "B"]);
    assert_eq!(port.hand_over(), Served(&"A"));
    port.set([
        ("B", FIVE_SECONDS, false),
        ("A", FIVE_SECONDS, false),
        ("C", FIVE_SECONDS, false),
    ]);
    assert_eq!(port.hand_over(), Served(&"B"));
    assert_eq!(port.hand_over(), Served(&"C"));
    assert_eq!(port.hand_over(), TurnedAway, "A still serves its client");
    port.set([("B", FIVE_SECONDS, false), ("C", FIVE_SECONDS, false)]);
    port.set([
        ("A", FIVE_SECONDS, false),
        ("B", FIVE_SECONDS, false),
        ("C", FIVE_SECONDS, false),
    ]);
    assert_eq!(
        port.hand_over(),
        Served(&"A"),
        "A came back without a client"
    );
}

/// Catches the clients a port turns away recorded by the block that served last, by a block that
/// is no longer enabled, or by no block while the first serves a client (§8 item 2).
#[test]
fn the_first_block_in_the_walk_records_the_clients_turned_away() {
    let mut port = port(&["A", "B"]);
    assert_eq!(port.recorder(), Some(&"A"));
    port.hand_over();
    port.hand_over();
    assert_eq!(
        port.recorder(),
        Some(&"A"),
        "A records though it serves a client"
    );
    port.set([("B", FIVE_SECONDS, false)]);
    assert_eq!(port.recorder(), Some(&"B"));
    port.set([]);
    assert_eq!(port.recorder(), None);
    assert!(
        port.is_empty(),
        "no block gives the port, so nothing listens on it"
    );
}

/// Catches a port that waits the `RetryTime` of its first block or the longest one, so that a
/// block waits longer than its own, or that keeps the `RetryTime` of a block that left.
#[test]
fn a_port_waits_the_shortest_retry_time_of_its_blocks() {
    let mut port = Port::default();
    port.set([
        ("A", FIVE_SECONDS, false),
        ("B", Duration::from_secs(2), false),
        ("C", Duration::from_secs(10), false),
    ]);
    assert_eq!(port.retry(), Some(Duration::from_secs(2)));
    port.set([
        ("A", FIVE_SECONDS, false),
        ("C", Duration::from_secs(10), false),
    ]);
    assert_eq!(port.retry(), Some(FIVE_SECONDS));
    port.set([]);
    assert_eq!(port.retry(), None);
    assert!(port.is_empty());
}

/// Catches a port that misses a block that joined, keeps one that left, or has them in another
/// order than the walk's (§5 item 1).
#[test]
fn a_port_knows_its_blocks_in_the_order_of_the_walk() {
    let mut port = port(&["A", "B"]);
    assert_eq!(port.blocks().copied().collect::<Vec<_>>(), ["A", "B"]);
    port.set([("B", FIVE_SECONDS, false), ("C", FIVE_SECONDS, false)]);
    assert_eq!(port.blocks().copied().collect::<Vec<_>>(), ["B", "C"]);
}

/// Specification 49 §14 item 8: a block that serves one client only, as a block of the SysSocket
/// layer does, is not free when its client is gone, so the next client goes to another block. Each
/// expected owner is worked out by hand from the walk's order: A first, then B. Catches a block
/// that takes the next client while the program still holds the first one's socket, so that the
/// handle of the first names the second and the second ends with the first.
#[test]
fn a_block_that_serves_one_client_only_does_not_take_a_second() {
    let mut port = Port::default();
    port.set([
        ("A", FIVE_SECONDS, true),
        ("B", FIVE_SECONDS, true),
        ("C", FIVE_SECONDS, true),
    ]);
    assert_eq!(port.hand_over(), Served(&"A"));
    assert!(!port.left(&"A"));
    port.free(&"A");
    assert_eq!(
        port.hand_over(),
        Served(&"B"),
        "A keeps its client's place though the client is gone"
    );
    port.free(&"B");
    assert_eq!(port.hand_over(), Served(&"C"));
    assert!(!port.left(&"C"));
    assert_eq!(
        port.hand_over(),
        TurnedAway,
        "no block is free: the client is turned away"
    );
}

/// Specification 49 §14 item 8: a block that serves one client only is free for another when it
/// has left the port, as a layer's slot is when the program closed its socket and the slot took
/// a new one. Catches a block that stays occupied for good, so that the port ends up with no block
/// for a client, and one that comes back already serving the client it had.
#[test]
fn a_block_that_serves_one_client_only_has_none_once_it_left_the_port_and_came_back() {
    let mut port = Port::default();
    port.set([("A", FIVE_SECONDS, true), ("B", FIVE_SECONDS, true)]);
    assert_eq!(port.hand_over(), Served(&"A"));
    port.free(&"A");
    port.set([("B", FIVE_SECONDS, true)]);
    port.set([("A", FIVE_SECONDS, true), ("B", FIVE_SECONDS, true)]);
    assert_eq!(
        port.hand_over(),
        Served(&"A"),
        "A came back without a client"
    );
}

/// Specification 49 §5 item 2 and §14 item 8: next to a block that serves one client only, a block
/// of the program keeps serving one client after another. Catches a rule for one kind that
/// changes the other: the program's block that is not free again, or the layer's block that is.
#[test]
fn a_block_that_serves_one_client_after_another_stays_free_next_to_one_that_serves_one_only() {
    let mut port = Port::default();
    port.set([("A", FIVE_SECONDS, false), ("B", FIVE_SECONDS, true)]);
    assert_eq!(port.hand_over(), Served(&"A"));
    assert_eq!(port.hand_over(), Served(&"B"));
    port.free(&"A");
    port.free(&"B");
    assert_eq!(
        port.hand_over(),
        Served(&"A"),
        "A, which serves one client after another, is free again"
    );
    assert_eq!(
        port.hand_over(),
        TurnedAway,
        "B keeps its client's place, so no block is free"
    );
}

/// Specification 49 §14 item 2: from its client on, a block that serves one client only is that
/// client's socket and follows its port no further; a block of the program follows it always (§5
/// item 1). A and B serve one client only and C is the program's. Catches a port whose failure goes
/// to a block that has had its client and hides how its connection ended, one whose waiting blocks
/// hear nothing, and one that forgets the client when its blocks are set again.
#[test]
fn a_block_that_has_had_its_one_client_follows_its_port_no_further() {
    let all = [
        ("A", FIVE_SECONDS, true),
        ("B", FIVE_SECONDS, true),
        ("C", FIVE_SECONDS, false),
    ];
    let followers = |port: &Port<&'static str>| port.followers().copied().collect::<Vec<_>>();
    let mut port = Port::default();
    port.set(all);
    assert_eq!(followers(&port), ["A", "B", "C"], "each waits for a client");
    assert_eq!(port.hand_over(), Served(&"A"));
    assert_eq!(followers(&port), ["B", "C"], "A is its client's socket");
    assert!(!port.left(&"A"), "A follows the port no further");
    port.set(all);
    assert_eq!(followers(&port), ["B", "C"], "A had its client before");
    assert_eq!(port.hand_over(), Served(&"B"));
    assert_eq!(port.hand_over(), Served(&"C"));
    assert_eq!(followers(&port), ["C"]);
    assert!(port.left(&"C"), "C follows the port for the next client");
    assert_eq!(port.blocks().copied().collect::<Vec<_>>(), ["A", "B", "C"]);

    port.set([("B", FIVE_SECONDS, true), ("C", FIVE_SECONDS, false)]);
    assert!(!port.left(&"A"), "A is not on the port");
    port.set(all);
    assert_eq!(followers(&port), ["A", "C"], "A came back and waits again");
}

/// Specification 49 §5 item 2 and §14 item 8: an online change may make a block of the SysSocket
/// layer one of the program's own, which serves one client after another. A's client left before the
/// change and B's leaves after it. Catches a block that keeps the layer's rule and turns every later
/// client away.
#[test]
fn a_block_that_becomes_the_programs_own_serves_the_next_client() {
    let mut port = Port::default();
    port.set([("A", FIVE_SECONDS, true), ("B", FIVE_SECONDS, true)]);
    assert_eq!(port.hand_over(), Served(&"A"));
    assert_eq!(port.hand_over(), Served(&"B"));
    port.free(&"A");
    port.set([("A", FIVE_SECONDS, false), ("B", FIVE_SECONDS, false)]);
    assert_eq!(port.hand_over(), Served(&"A"));
    assert!(port.left(&"B"));
    port.free(&"B");
    assert_eq!(port.hand_over(), Served(&"B"));
}
