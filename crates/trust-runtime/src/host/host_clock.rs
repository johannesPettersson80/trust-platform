//! Compiler-independent host sampling; IEC clock encoding is owned by the core.
use std::sync::{Mutex, PoisonError};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use trust_runtime_core::{error::RuntimeError, value::DateTimeValue};

#[cfg(any(feature = "full", test))]
use trust_runtime_core::value::{Duration, Value};

/// Read logical elapsed time or the current host UTC date/time.
#[cfg(feature = "full")]
pub fn runtime_clock_value(name: &str, elapsed: Duration) -> Result<Value, RuntimeError> {
    runtime_clock_value_at(name, elapsed, SystemTime::now())
}

#[cfg(any(feature = "full", test))]
pub(crate) fn runtime_clock_value_at(
    name: &str,
    elapsed: Duration,
    host_now: SystemTime,
) -> Result<Value, RuntimeError> {
    trust_runtime_core::stdlib::time::runtime_clock_value(name, elapsed, || current_dt(host_now))
}

pub(crate) fn current_dt(now: SystemTime) -> Result<DateTimeValue, RuntimeError> {
    trust_runtime_core::stdlib::time::current_dt_from_epoch_elapsed(
        now.duration_since(UNIX_EPOCH).ok(),
    )
}

/// The computer's clock in milliseconds since 1970, by which a network client judges silence and the
/// order of events: it never goes back (specification 11, "OPC UA client worker, cache, and
/// scalar-output integrity").
pub(crate) fn steady_epoch_ms() -> u64 {
    static CLOCK: Mutex<SteadyClock> = Mutex::new(SteadyClock { ahead: None });
    let mut clock = CLOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let wall = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    clock.at(Instant::now(), milliseconds(wall))
}

/// A clock that goes on from the time that it had while the computer's clock shows an earlier one.
struct SteadyClock {
    /// When the computer's clock was last not behind, and what it showed.
    ahead: Option<(Instant, u64)>,
}

impl SteadyClock {
    /// The time at `now`, when the computer's clock shows `wall_ms`.
    fn at(&mut self, now: Instant, wall_ms: u64) -> u64 {
        let gone_on = self.ahead.map_or(0, |(since, shown_ms)| {
            shown_ms.saturating_add(milliseconds(now.saturating_duration_since(since)))
        });
        if wall_ms >= gone_on {
            self.ahead = Some((now, wall_ms));
        }
        wall_ms.max(gone_on)
    }
}

fn milliseconds(time: std::time::Duration) -> u64 {
    u64::try_from(time.as_millis()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Specification 11: the clients' clock is the computer's and never goes back. The computer shows
    /// 1000 ms, is set back to 400 ms as 50 ms have passed, shows 1200 ms after 100 ms, and is set back
    /// again to 1190 ms after 105 ms. Catches a client that drops its server's reports, or waits with
    /// its next attempt, until the computer's clock has caught up.
    #[test]
    fn the_clients_clock_goes_on_while_the_computers_is_set_back() {
        let start = Instant::now();
        let mut clock = SteadyClock { ahead: None };
        let mut at = |passed_ms, wall_ms| {
            clock.at(start + std::time::Duration::from_millis(passed_ms), wall_ms)
        };
        assert_eq!(at(0, 1_000), 1_000);
        assert_eq!(at(50, 400), 1_050);
        assert_eq!(at(100, 1_200), 1_200);
        assert_eq!(at(105, 1_190), 1_205);
    }

    #[test]
    fn every_host_composition_uses_the_shared_utc_clock_encoding() {
        let now = UNIX_EPOCH + std::time::Duration::from_nanos(1_999_999);
        assert_eq!(current_dt(now), Ok(DateTimeValue::new(1)));
        assert_eq!(
            runtime_clock_value_at("CURRENT_DT", Duration::from_secs(99), now),
            Ok(Value::Dt(DateTimeValue::new(1)))
        );
        assert_eq!(
            runtime_clock_value_at("TIME", Duration::from_millis(37), now),
            Ok(Value::Time(Duration::from_millis(37)))
        );
        // One microsecond, not one nanosecond: Windows clocks have 100 ns
        // resolution, so a 1 ns step before the epoch rounds to the epoch.
        assert_eq!(
            current_dt(UNIX_EPOCH - std::time::Duration::from_micros(1)),
            Err(RuntimeError::Overflow)
        );
    }
}
