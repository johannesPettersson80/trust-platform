//! What a link of the EtherNet/IP driver records into the event store (specification 50 §8
//! item 2): the events of its sessions and points. Each kind is recorded at once and then less
//! and less often while it repeats, by the rule every link keeps (specification 49 §8 item 2),
//! whose code is [`trust_runtime_core::throttle`].

use std::time::Instant;

use trust_runtime_core::throttle::Throttle;
use trust_runtime_services::events::{EnipEvent, EnipRecord};

use super::failure::Failure;

/// How many records wait for a scan to take them at most: a runtime that does not scan (a program
/// stopped, say) takes none, so the oldest go past this count.
const MAX_PENDING_RECORDS: usize = 256;

/// The kinds of event a link records (§8 item 2).
const KINDS: usize = 5;

/// The place of the throttle of `kind`.
const fn index(kind: EnipEvent) -> usize {
    match kind {
        EnipEvent::Connected => 0,
        EnipEvent::Failed => 1,
        EnipEvent::Closed => 2,
        EnipEvent::PointFailed => 3,
        EnipEvent::PointRecovered => 4,
    }
}

/// The events of one link: builds each with the members that apply to its kind, records it by
/// the throttle of its kind (§8 item 2), and keeps what was recorded for the scans to take.
///
/// The throttles run on milliseconds from the first time they are given, so that a test gives
/// each call its own time and the runtime gives `Instant::now()`.
#[derive(Debug)]
pub struct Recorder {
    link: String,
    peer: String,
    slot: Option<u8>,
    /// The time the throttles' clock counts from: the first one the recorder was given.
    epoch: Option<Instant>,
    /// One for each kind of event, at its [`index`].
    throttles: [Throttle<EnipRecord>; KINDS],
    /// What the link recorded since the scans last took it, oldest first.
    due: Vec<EnipRecord>,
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
            epoch: None,
            throttles: Default::default(),
            due: Vec::new(),
        }
    }

    /// Takes `peer` and `slot` for the events that follow: a block's message names another host.
    pub fn retarget(&mut self, peer: String, slot: Option<u8>) {
        self.peer = peer;
        self.slot = slot;
    }

    /// A session opened at `now`; after failed attempts, their number and how long the link was
    /// down.
    pub fn connected(&mut self, session: u32, attempts: u32, down_ms: Option<u64>, now: Instant) {
        let mut record = self.event(EnipEvent::Connected);
        record.session = Some(session);
        if attempts > 0 {
            record.attempts = Some(attempts);
            record.down_ms = down_ms;
        }
        self.offer(record, now);
    }

    /// An attempt failed at `now` with `failure`, the `attempts`-th since the link was last up.
    pub fn failed(&mut self, failure: &Failure, attempts: u32, now: Instant) {
        let mut record = self.event(EnipEvent::Failed);
        record.error = Some(failure.cause().name().to_string());
        record.text = Some(failure.text().to_string());
        record.attempts = Some(attempts);
        self.offer(record, now);
    }

    /// A session that was open for `open_ms` ended at `now` with `failure`, or by the runtime.
    pub fn closed(&mut self, failure: Option<&Failure>, open_ms: u64, now: Instant) {
        let mut record = self.event(EnipEvent::Closed);
        if let Some(failure) = failure {
            record.error = Some(failure.cause().name().to_string());
            record.text = Some(failure.text().to_string());
        }
        record.open_ms = Some(open_ms);
        self.offer(record, now);
    }

    /// The point of `var` failed at `now` with `failure`.
    pub fn point_failed(&mut self, var: &str, failure: &Failure, now: Instant) {
        let mut record = self.event(EnipEvent::PointFailed);
        record.point = Some(var.to_string());
        record.error = Some(failure.cause().name().to_string());
        record.text = Some(failure.text().to_string());
        self.offer(record, now);
    }

    /// The point of `var` is `Good` again at `now`.
    pub fn point_recovered(&mut self, var: &str, now: Instant) {
        let mut record = self.event(EnipEvent::PointRecovered);
        record.point = Some(var.to_string());
        self.offer(record, now);
    }

    /// What the link recorded by `now`, oldest first: the events it recorded at once, and the
    /// last of those it counted whose wait has ended, with how many came.
    pub fn take(&mut self, now: Instant) -> Vec<EnipRecord> {
        let now = self.millis(now);
        for throttle in &mut self.throttles {
            throttle.flush(now, &mut self.due);
        }
        std::mem::take(&mut self.due)
    }

    /// The link's last records at `now`, when its block goes (§8 item 2): the last event of each
    /// kind that it counted, with how many came, and then `closed`, with no cause, for a session
    /// that was open for `open_ms`. The link records nothing after them.
    pub fn finish(&mut self, open_ms: Option<u64>, now: Instant) {
        let now = self.millis(now);
        for throttle in &mut self.throttles {
            throttle.flush(now, &mut self.due);
            throttle.finish(&mut self.due);
        }
        if let Some(open_ms) = open_ms {
            let mut record = self.event(EnipEvent::Closed);
            record.open_ms = Some(open_ms);
            self.due.push(record);
        }
        self.keep_newest();
    }

    /// Records `record`, which came at `now`, by the throttle of its kind.
    fn offer(&mut self, record: EnipRecord, now: Instant) {
        let now = self.millis(now);
        self.throttles[index(record.event)].offer(record, now, &mut self.due);
        self.keep_newest();
    }

    /// Milliseconds from the first time the recorder was given to `now`.
    fn millis(&mut self, now: Instant) -> u64 {
        let epoch = *self.epoch.get_or_insert(now);
        u64::try_from(now.saturating_duration_since(epoch).as_millis()).unwrap_or(u64::MAX)
    }

    /// Lets the oldest records go when more than [`MAX_PENDING_RECORDS`] wait.
    fn keep_newest(&mut self) {
        let excess = self.due.len().saturating_sub(MAX_PENDING_RECORDS);
        self.due.drain(..excess);
    }

    /// An event of `kind` for the link, with the members every kind has.
    fn event(&self, kind: EnipEvent) -> EnipRecord {
        EnipRecord {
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
            repeats: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    /// A recorder of the link `enip:line1` to `192.168.1.10:44818`, slot 3, and `at`, which gives
    /// the instants the specification's times name: `at(ms)` is `ms` milliseconds after the
    /// instant of the first call, which each test makes at `at(0)`.
    fn recorder() -> (Recorder, impl Fn(u64) -> Instant) {
        let start = Instant::now();
        (
            Recorder::new(
                "enip:line1".to_string(),
                "192.168.1.10:44818".to_string(),
                Some(3),
            ),
            move |ms| start + Duration::from_millis(ms),
        )
    }

    /// A failure to record, of the cause `BadInput`.
    fn failure() -> Failure {
        Failure::bad_input("Host is empty")
    }

    /// The `attempts` and the `repeats` of each record, which tell the tests' events apart.
    fn counted(records: &[EnipRecord]) -> Vec<(Option<u32>, Option<u32>)> {
        records
            .iter()
            .map(|record| (record.attempts, record.repeats))
            .collect()
    }

    /// Catches a link that records every event of a kind (no throttle), a minute's record that is
    /// not the last event of it or whose `repeats` counts the one recorded at once, and one that
    /// comes before the minute ends: events of one kind at 0, 10 and 20 s (specification 50 §8
    /// item 2). The first is recorded at once; the other two are counted, and at 60 s the last of
    /// them, the third, is recorded with `repeats` 2.
    #[test]
    fn a_kind_is_recorded_at_once_and_its_minute_ends_with_the_last_and_its_repeats() {
        let (mut recorder, at) = recorder();
        let failure = failure();
        recorder.failed(&failure, 1, at(0));
        recorder.failed(&failure, 2, at(10_000));
        recorder.failed(&failure, 3, at(20_000));
        assert_eq!(counted(&recorder.take(at(30_000))), [(Some(1), None)]);
        assert!(
            recorder.take(at(59_999)).is_empty(),
            "the minute has not ended"
        );
        let minute = recorder.take(at(60_000));
        assert_eq!(counted(&minute), [(Some(3), Some(2))]);
        assert_eq!(minute[0].error.as_deref(), Some("BadInput"));
        assert!(
            recorder.take(at(3_600_000)).is_empty(),
            "nothing is left to record"
        );
    }

    /// Catches a wait that does not double, one that doubles twice for a record, and a count that
    /// carries over from one wait to the next: events at 0 and 10 s, then at 100 and 170 s, then at
    /// 400 s and at 880 s. The first is recorded at once; the minute's end at 60 s gives the
    /// second with `repeats` 1 and the wait of 2 min, to 180 s, which gives the 170 s event with
    /// `repeats` 2 (the event at 100 s and its own) and the wait of 4 min, to 420 s, which gives the
    /// 400 s event with `repeats` 1 and the wait of 8 min, to 900 s, which gives the last. Each of
    /// those events came less than a minute before its wait ended, so the doubling goes on.
    #[test]
    fn the_wait_doubles_each_time_it_ends_with_an_event_counted() {
        let (mut recorder, at) = recorder();
        let failure = failure();
        recorder.failed(&failure, 1, at(0));
        recorder.failed(&failure, 2, at(10_000));
        assert_eq!(
            counted(&recorder.take(at(60_000))),
            [(Some(1), None), (Some(2), Some(1))]
        );
        recorder.failed(&failure, 3, at(100_000));
        recorder.failed(&failure, 4, at(170_000));
        assert!(recorder.take(at(179_999)).is_empty());
        assert_eq!(counted(&recorder.take(at(180_000))), [(Some(4), Some(2))]);
        recorder.failed(&failure, 5, at(400_000));
        assert!(recorder.take(at(419_999)).is_empty());
        assert_eq!(counted(&recorder.take(at(420_000))), [(Some(5), Some(1))]);
        recorder.failed(&failure, 6, at(880_000));
        assert!(recorder.take(at(899_999)).is_empty());
        assert_eq!(counted(&recorder.take(at(900_000))), [(Some(6), Some(1))]);
    }

    /// Catches a doubling that a minute without an event does not end, and one that ends while
    /// events keep coming. Events at 0 and 10 s give the record of the second at 60 s and a wait of
    /// 2 min, to 180 s, in which none comes: the wait ends with nothing to record, and the event at
    /// 200 s is recorded at once. The event at 210 s is counted, its record at 260 s starts a wait
    /// of 2 min, to 380 s, whose last event came at 300 s, 80 s before it ended: that ends the
    /// doubling, so the event at 400 s is recorded at once, and the one at 401 s is counted for a
    /// minute only, to 460 s.
    #[test]
    fn a_minute_without_an_event_ends_the_doubling() {
        let (mut recorder, at) = recorder();
        let failure = failure();
        recorder.failed(&failure, 1, at(0));
        recorder.failed(&failure, 2, at(10_000));
        assert_eq!(
            counted(&recorder.take(at(60_000))),
            [(Some(1), None), (Some(2), Some(1))]
        );
        assert!(
            recorder.take(at(180_000)).is_empty(),
            "no event, nothing to record"
        );
        recorder.failed(&failure, 3, at(200_000));
        assert_eq!(counted(&recorder.take(at(200_000))), [(Some(3), None)]);
        recorder.failed(&failure, 4, at(210_000));
        assert_eq!(counted(&recorder.take(at(260_000))), [(Some(4), Some(1))]);
        recorder.failed(&failure, 5, at(300_000));
        assert_eq!(counted(&recorder.take(at(380_000))), [(Some(5), Some(1))]);
        recorder.failed(&failure, 6, at(400_000));
        assert_eq!(counted(&recorder.take(at(400_000))), [(Some(6), None)]);
        recorder.failed(&failure, 7, at(401_000));
        assert!(recorder.take(at(459_999)).is_empty());
        assert_eq!(counted(&recorder.take(at(460_000))), [(Some(7), Some(1))]);
    }

    /// Catches one throttle for the whole link, which would count the `failed` that follows the
    /// `connected`, and one for each point, which would record the second point's failure at once.
    /// Of 6 events in 5 s, each of the first 3 kinds is recorded at once, the failure of point `a`
    /// is, and its recovery, whose kind is another; the failure of point `b` is the second of its
    /// kind within the minute, so it is counted, and recorded at 63 s, a minute after the first,
    /// with `repeats` 1.
    #[test]
    fn the_kinds_count_apart_and_the_points_of_a_kind_count_together() {
        let (mut recorder, at) = recorder();
        let failure = failure();
        recorder.connected(7, 0, None, at(0));
        recorder.failed(&failure, 1, at(1_000));
        recorder.closed(None, 1_500, at(2_000));
        recorder.point_failed("a", &failure, at(3_000));
        recorder.point_failed("b", &failure, at(4_000));
        recorder.point_recovered("a", at(5_000));
        let taken = recorder.take(at(5_000));
        let now: Vec<(EnipEvent, Option<&str>)> = taken
            .iter()
            .map(|record| (record.event, record.point.as_deref()))
            .collect();
        assert_eq!(
            now,
            [
                (EnipEvent::Connected, None),
                (EnipEvent::Failed, None),
                (EnipEvent::Closed, None),
                (EnipEvent::PointFailed, Some("a")),
                (EnipEvent::PointRecovered, Some("a")),
            ]
        );
        assert!(recorder.take(at(62_999)).is_empty());
        let later = recorder.take(at(63_000));
        assert_eq!(later.len(), 1);
        assert_eq!(later[0].event, EnipEvent::PointFailed);
        assert_eq!(later[0].point.as_deref(), Some("b"));
        assert_eq!(later[0].repeats, Some(1));
    }

    /// Catches a stop that loses what was counted, one that records `closed` before it or gives
    /// it a cause, and `closed` counted as a repeat of an earlier one: a `failed` at 0 s is
    /// recorded at once, another at 10 s is counted, and the block goes at 20 s with its session
    /// open for 15 s. The link then records the counted `failed` with `repeats` 1 and `closed`
    /// with no cause, in that order, and nothing after.
    #[test]
    fn a_stop_records_what_was_counted_and_then_closed() {
        let (mut recorder, at) = recorder();
        let failure = failure();
        recorder.failed(&failure, 1, at(0));
        recorder.failed(&failure, 2, at(10_000));
        recorder.finish(Some(15_000), at(20_000));
        let last = recorder.take(at(20_000));
        assert_eq!(
            counted(&last),
            [(Some(1), None), (Some(2), Some(1)), (None, None)]
        );
        assert_eq!(last[2].event, EnipEvent::Closed);
        assert_eq!(
            (last[2].error.clone(), last[2].open_ms),
            (None, Some(15_000))
        );
        assert!(recorder.take(at(3_600_000)).is_empty());
    }

    /// Catches the members of one kind given to another, and a counted event that loses its own:
    /// `connected` gives `session`, and `attempts` and `down_ms` only after failed attempts; a
    /// `closed` that the runtime ended gives `open_ms` and no `error` and `text`; every event
    /// names the link's peer and slot. The second `connected` within the minute is counted, and
    /// comes at 60 s with its own `session`, `attempts` and `down_ms` and `repeats` 1.
    #[test]
    fn events_carry_the_members_of_their_kind() {
        let (mut recorder, at) = recorder();
        recorder.connected(7, 0, Some(5), at(0));
        recorder.closed(None, 1_500, at(0));
        recorder.connected(8, 2, Some(5_000), at(1_000));
        let now = recorder.take(at(1_000));
        assert_eq!(now.len(), 2);
        let (first, closed) = (&now[0], &now[1]);
        assert_eq!(
            (first.session, first.attempts, first.down_ms, first.repeats),
            (Some(7), None, None, None)
        );
        assert_eq!(
            (&closed.error, &closed.text, closed.open_ms),
            (&None, &None, Some(1_500))
        );
        for record in &now {
            assert_eq!(record.slot, Some(3));
            assert_eq!(record.peer, "192.168.1.10:44818");
            assert_eq!(record.link, "enip:line1");
        }
        let later = recorder.take(at(60_000));
        assert_eq!(later.len(), 1);
        assert_eq!(
            (
                later[0].session,
                later[0].attempts,
                later[0].down_ms,
                later[0].repeats
            ),
            (Some(8), Some(2), Some(5_000), Some(1))
        );
    }
}
