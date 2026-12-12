//! Specification 49 §5 item 1: each expected value is worked out by hand from the item's rules,
//! for blocks `A`, `B` and `C` that the walk meets in that order. Each test names the wrong
//! behaviour it catches.

use super::*;

const FIVE_SECONDS: Duration = Duration::from_secs(5);

/// The port with `blocks` enabled on it, in the order of the walk, each waiting 5 s to retry.
fn port(blocks: &[&'static str]) -> Port<&'static str> {
    let mut port = Port::default();
    port.set(blocks.iter().map(|block| (*block, FIVE_SECONDS)));
    port
}

/// Catches clients handed over in turn after the last block that got one, a block given a second
/// client, a client handed over while every block serves one, or a block that stays busy after its
/// client is gone.
#[test]
fn a_client_goes_to_the_first_block_in_the_walk_that_has_none() {
    let mut port = port(&["A", "B", "C"]);
    assert_eq!(port.hand_over(), Some(&"A"));
    assert_eq!(port.hand_over(), Some(&"B"));
    port.free(&"A");
    assert_eq!(
        port.hand_over(),
        Some(&"A"),
        "A is free again, and before C"
    );
    assert_eq!(port.hand_over(), Some(&"C"));
    assert_eq!(port.hand_over(), None, "every block serves a client");
    port.free(&"B");
    assert_eq!(port.hand_over(), Some(&"B"));
}

/// Catches a port that forgets its clients when the blocks enabled on it change, so that a block
/// gets a second client, or one that still counts a client for a block that was switched off and
/// on again.
#[test]
fn a_block_that_stays_keeps_its_client_and_one_that_left_has_none() {
    let mut port = port(&["A", "B"]);
    assert_eq!(port.hand_over(), Some(&"A"));
    port.set([
        ("B", FIVE_SECONDS),
        ("A", FIVE_SECONDS),
        ("C", FIVE_SECONDS),
    ]);
    assert_eq!(port.hand_over(), Some(&"B"));
    assert_eq!(port.hand_over(), Some(&"C"));
    assert_eq!(port.hand_over(), None, "A still serves its client");
    port.set([("B", FIVE_SECONDS), ("C", FIVE_SECONDS)]);
    port.set([
        ("A", FIVE_SECONDS),
        ("B", FIVE_SECONDS),
        ("C", FIVE_SECONDS),
    ]);
    assert_eq!(port.hand_over(), Some(&"A"), "A came back without a client");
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
    port.set([("B", FIVE_SECONDS)]);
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
        ("A", FIVE_SECONDS),
        ("B", Duration::from_secs(2)),
        ("C", Duration::from_secs(10)),
    ]);
    assert_eq!(port.retry(), Some(Duration::from_secs(2)));
    port.set([("A", FIVE_SECONDS), ("C", Duration::from_secs(10))]);
    assert_eq!(port.retry(), Some(FIVE_SECONDS));
    port.set([]);
    assert_eq!(port.retry(), None);
    assert!(port.is_empty());
}

/// Catches a port that tells a block of its listening twice, misses a block that joined, or tells
/// a block that left, as the runtime tells a block new to the port what the port did (§8 item 2).
#[test]
fn a_port_knows_its_blocks_in_the_order_of_the_walk() {
    let mut port = port(&["A", "B"]);
    assert!(port.contains(&"A") && port.contains(&"B"));
    assert!(!port.contains(&"C"), "C never joined");
    port.set([("B", FIVE_SECONDS), ("C", FIVE_SECONDS)]);
    assert!(!port.contains(&"A"), "A left");
    assert_eq!(port.blocks().copied().collect::<Vec<_>>(), ["B", "C"]);
}
