//! What a link of the EtherNet/IP driver records into the event store (specification 50 §8
//! item 2): the events of its sessions and points, at most 30 a minute.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use trust_runtime_services::events::{EnipEvent, EnipRecord};

use super::failure::Failure;

/// The most events a link records in a minute (§8 item 2).
const EVENTS_PER_MINUTE: usize = 30;
/// The minute.
const WINDOW: Duration = Duration::from_secs(60);

/// Keeps a link to 30 events a minute and counts the events it leaves out.
#[derive(Debug, Default)]
pub struct Limiter {
    /// When the events of the last minute were recorded.
    admitted: VecDeque<Instant>,
    /// The events left out since the last one recorded.
    dropped: u32,
}

impl Limiter {
    /// Whether an event at `now` is recorded; when it is, the number of events left out since the
    /// event recorded before it.
    pub fn admit(&mut self, now: Instant) -> Option<u32> {
        while self
            .admitted
            .front()
            .is_some_and(|at| now.saturating_duration_since(*at) >= WINDOW)
        {
            self.admitted.pop_front();
        }
        if self.admitted.len() >= EVENTS_PER_MINUTE {
            self.dropped = self.dropped.saturating_add(1);
            return None;
        }
        self.admitted.push_back(now);
        Some(std::mem::take(&mut self.dropped))
    }
}

/// The events of one link: builds each with the members that apply to its kind (§8 item 2).
#[derive(Debug)]
pub struct Recorder {
    link: String,
    peer: String,
    slot: Option<u8>,
    limiter: Limiter,
}

impl Recorder {
    /// The recorder of the link `link`, which goes to `peer`, `<host>:<port>`, and the controller
    /// in `slot`.
    #[must_use]
    pub fn new(link: String, peer: String, slot: Option<u8>) -> Self {
        Self {
            link,
            peer,
            slot,
            limiter: Limiter::default(),
        }
    }

    /// Takes `peer` and `slot` for the events that follow: a block's message names another host.
    pub fn retarget(&mut self, peer: String, slot: Option<u8>) {
        self.peer = peer;
        self.slot = slot;
    }

    /// The event of `kind`, when the limit lets it through.
    fn event(&mut self, kind: EnipEvent) -> Option<EnipRecord> {
        let dropped = self.limiter.admit(Instant::now())?;
        Some(EnipRecord {
            link: self.link.clone(),
            event: kind,
            peer: self.peer.clone(),
            slot: self.slot,
            session: None,
            point: None,
            error: None,
            text: None,
            attempts: None,
            down_ms: None,
            open_ms: None,
            dropped: (dropped > 0).then_some(dropped),
        })
    }

    /// A session opened; after failed attempts, their number and how long the link was down.
    pub fn connected(
        &mut self,
        session: u32,
        attempts: u32,
        down_ms: Option<u64>,
    ) -> Option<EnipRecord> {
        let mut record = self.event(EnipEvent::Connected)?;
        record.session = Some(session);
        if attempts > 0 {
            record.attempts = Some(attempts);
            record.down_ms = down_ms;
        }
        Some(record)
    }

    /// An attempt failed with `failure`, the `attempts`-th since the link was last up.
    pub fn failed(&mut self, failure: &Failure, attempts: u32) -> Option<EnipRecord> {
        let mut record = self.event(EnipEvent::Failed)?;
        record.error = Some(failure.cause().name().to_string());
        record.text = Some(failure.text().to_string());
        record.attempts = Some(attempts);
        Some(record)
    }

    /// A session that was open for `open_ms` ended with `failure`, or by the runtime.
    pub fn closed(&mut self, failure: Option<&Failure>, open_ms: u64) -> Option<EnipRecord> {
        let mut record = self.event(EnipEvent::Closed)?;
        if let Some(failure) = failure {
            record.error = Some(failure.cause().name().to_string());
            record.text = Some(failure.text().to_string());
        }
        record.open_ms = Some(open_ms);
        Some(record)
    }

    /// The point of `var` failed with `failure`.
    pub fn point_failed(&mut self, var: &str, failure: &Failure) -> Option<EnipRecord> {
        let mut record = self.event(EnipEvent::PointFailed)?;
        record.point = Some(var.to_string());
        record.error = Some(failure.cause().name().to_string());
        record.text = Some(failure.text().to_string());
        Some(record)
    }

    /// The point of `var` is `Good` again.
    pub fn point_recovered(&mut self, var: &str) -> Option<EnipRecord> {
        let mut record = self.event(EnipEvent::PointRecovered)?;
        record.point = Some(var.to_string());
        Some(record)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Catches a limit that is off by one (a 30th event dropped, a 31st let through), and a count
    /// of the events left out that is lost or given twice: of 33 events in one second, 30 are
    /// recorded and 3 left out, and the next event, a minute on, gives `3` once.
    #[test]
    fn a_link_records_thirty_events_a_minute_and_counts_the_rest() {
        let start = Instant::now();
        let mut limiter = Limiter::default();
        let admitted = (0..33)
            .filter(|n| limiter.admit(start + Duration::from_millis(*n)).is_some())
            .count();
        assert_eq!(admitted, 30);
        // At 59 s the events from the first second are still within the minute: left out, the
        // fourth.
        assert_eq!(limiter.admit(start + Duration::from_secs(59)), None);
        // At 60 s only the event from 0 s is a full minute old, which frees one place; the event
        // takes it and gives the 4 that were left out.
        assert_eq!(limiter.admit(start + Duration::from_secs(60)), Some(4));
        // At 61 s the rest of the first second has left the minute; the count was given once.
        assert_eq!(limiter.admit(start + Duration::from_secs(61)), Some(0));
    }

    /// Catches a recorder that gives `attempts` and `down_ms` for a session that opened at the
    /// first attempt, and one that names the wrong members for a closed session.
    #[test]
    fn events_carry_the_members_of_their_kind() {
        let mut recorder = Recorder::new(
            "enip:line1".to_string(),
            "192.168.1.10:44818".to_string(),
            Some(3),
        );
        let first = recorder.connected(7, 0, Some(5)).expect("recorded");
        assert_eq!(
            (first.session, first.attempts, first.down_ms),
            (Some(7), None, None)
        );
        let later = recorder.connected(8, 2, Some(5_000)).expect("recorded");
        assert_eq!((later.attempts, later.down_ms), (Some(2), Some(5_000)));
        let closed = recorder.closed(None, 1_500).expect("recorded");
        assert_eq!(
            (closed.error, closed.text, closed.open_ms),
            (None, None, Some(1_500))
        );
        assert_eq!(closed.slot, Some(3));
        assert_eq!(closed.peer, "192.168.1.10:44818");
    }
}
