use alloc::string::ToString;
use core::time::Duration;

use super::*;

fn timing(timeout_ms: u64, retry_ms: u64, keep_alive_ms: u64) -> Timing {
    Timing::new(
        Duration::from_millis(timeout_ms),
        "T#3s".to_string(),
        Duration::from_millis(retry_ms),
        Duration::from_millis(keep_alive_ms),
    )
}

/// Specification 49 §4 item 1: `Timeout` and `RetryTime` are at least the shortest the runtime
/// takes, 1 ms and 100 ms. Catches a `Timeout` of 0 that never lets an attempt start, and a retry
/// that spins.
#[test]
fn the_shortest_timeout_and_retry_are_kept() {
    let timing = timing(0, 10, 0);
    assert_eq!(timing.timeout, Duration::from_millis(1));
    assert_eq!(timing.retry, Duration::from_millis(100));
    let timing = self::timing(3_000, 5_000, 0);
    assert_eq!(timing.timeout, Duration::from_secs(3));
    assert_eq!(timing.retry, Duration::from_secs(5));
    assert_eq!(timing.timeout_text, "T#3s");
}

/// Specification 49 §8 item 6: `KeepAlive` is in whole seconds, rounded up, at most 32,767 s, and
/// `T#0s` sends no probes. Catches a rounding down, which probes sooner than asked, a missing
/// ceiling, and a zero that sends a probe each moment.
#[test]
fn keep_alive_is_whole_seconds_rounded_up_and_zero_sends_none() {
    assert_eq!(timing(3_000, 5_000, 0).keep_alive, None);
    assert_eq!(
        timing(3_000, 5_000, 1_500).keep_alive,
        Some(Duration::from_secs(2))
    );
    assert_eq!(
        timing(3_000, 5_000, 30_000).keep_alive,
        Some(Duration::from_secs(30))
    );
    assert_eq!(
        timing(3_000, 5_000, 40_000_000).keep_alive,
        Some(Duration::from_secs(32_767))
    );
}

/// Specification 49 §8 item 6: a peer that answers nothing for `KeepAlive` and three probes five
/// seconds apart is silent, so 30 s gives 45 s; a block without probes waits 45 s. Catches a
/// silence that omits the probes, or one that differs between the runtimes.
#[test]
fn the_silence_is_the_keep_alive_and_three_probes() {
    assert_eq!(
        timing(3_000, 5_000, 30_000).silence(),
        Duration::from_secs(45)
    );
    assert_eq!(
        timing(3_000, 5_000, 10_000).silence(),
        Duration::from_secs(25)
    );
    assert_eq!(timing(3_000, 5_000, 0).silence(), Duration::from_secs(45));
}
