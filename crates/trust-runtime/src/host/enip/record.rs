//! What a link of the EtherNet/IP driver records into the event store (specification 50 §8
//! item 2): the events of its sessions and points. Each kind is recorded at once and then less
//! and less often while it repeats, by the rule every link keeps (specification 49 §8 item 2),
//! whose code is [`trust_runtime_core::throttle`]. The kinds count apart, and so do the points of
//! a connection.

use std::collections::BTreeMap;
use std::time::Instant;

use trust_runtime_core::throttle::Throttle;
use trust_runtime_services::events::{EnipEvent, EnipRecord};

use super::failure::Failure;

/// How many records wait for a scan to take them at most: a runtime that does not scan (a program
/// stopped, say) takes none, so the oldest go past this count.
const MAX_PENDING_RECORDS: usize = 256;

/// What an event counts with (§8 item 2): its kind, and for the event of a point, the point.
/// `connected`, `failed` and `closed` have no point, so each counts for the whole link.
type Counts = (u8, Option<String>);

/// The place of `kind` among the kinds, which orders what the recorder hands out at one time.
const fn index(kind: EnipEvent) -> u8 {
    match kind {
        EnipEvent::Connected => 0,
        EnipEvent::Failed => 1,
        EnipEvent::Closed => 2,
        EnipEvent::PointFailed => 3,
        EnipEvent::PointRecovered => 4,
    }
}

/// The events of one link: builds each with the members that apply to its kind, records it by
/// the throttle of its kind, and of its point when it has one (§8 item 2), and keeps what was
/// recorded for the scans to take.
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
    /// One for each kind and point an event came with. The points are those of the connection's
    /// file, so there are at most three throttles and two for each point, which keeps the
    /// history bounded.
    throttles: BTreeMap<Counts, Throttle<EnipRecord>>,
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
            throttles: BTreeMap::new(),
            due: Vec::new(),
        }
    }

    /// Takes `peer` and `slot` for the events that follow: a block's message names another host.
    pub fn retarget(&mut self, peer: String, slot: Option<u8>) {
        self.peer = peer;
        self.slot = slot;
    }

    /// The destination of the last message, absent until the first attempt.
    pub(super) fn peer(&self) -> Option<String> {
        (!self.peer.is_empty()).then(|| self.peer.clone())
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
        for throttle in self.throttles.values_mut() {
            throttle.flush(now, &mut self.due);
        }
        std::mem::take(&mut self.due)
    }

    /// The link's last records at `now`, when its block or its connection goes (§8 item 2): the
    /// last event of each kind, and of each point, that it counted, with how many came, and then
    /// `closed`, with no cause, for a session that was open for `open_ms`. That `closed` is not
    /// counted with the earlier ones of its kind. The link records nothing after them.
    pub fn finish(&mut self, open_ms: Option<u64>, now: Instant) {
        let now = self.millis(now);
        for throttle in self.throttles.values_mut() {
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

    /// Records `record`, which came at `now`, by the throttle of its kind, and of its point when
    /// it names one.
    fn offer(&mut self, record: EnipRecord, now: Instant) {
        let now = self.millis(now);
        let counts = (index(record.event), record.point.clone());
        self.throttles
            .entry(counts)
            .or_default()
            .offer(record, now, &mut self.due);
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

    /// What tells a record apart in the tests that need its point: its event, its point, its
    /// `attempts` and its `repeats`.
    type Seen<'a> = (EnipEvent, Option<&'a str>, Option<u32>, Option<u32>);

    /// The `Seen` of each record, where `counted` does not tell the events apart.
    fn named(records: &[EnipRecord]) -> Vec<Seen<'_>> {
        records
            .iter()
            .map(|record| {
                (
                    record.event,
                    record.point.as_deref(),
                    record.attempts,
                    record.repeats,
                )
            })
            .collect()
    }

    /// Catches one throttle for the whole link, which would count the `failed` that follows the
    /// `connected`; one for each kind that counts the points together, which would count the
    /// failure of the second point with the first's and record it only a minute later (§8 item 2);
    /// and one for each point that counts its failure with its recovery. Of 7 events in 6 s, each
    /// of the first 3 kinds is recorded at once; so are the failure of point `a`, the failure of
    /// point `b`, which is another point, and the recovery of `a`, which is another kind. The
    /// failure of `a` at 6 s is the second of its kind and its point within the minute, so it is
    /// counted, and recorded at 63 s, a minute after the first, with `repeats` 1; nothing else
    /// comes in between.
    #[test]
    fn the_kinds_count_apart_and_each_point_counts_by_its_name() {
        let (mut recorder, at) = recorder();
        let failure = failure();
        recorder.connected(7, 0, None, at(0));
        recorder.failed(&failure, 1, at(1_000));
        recorder.closed(None, 1_500, at(2_000));
        recorder.point_failed("a", &failure, at(3_000));
        recorder.point_failed("b", &failure, at(4_000));
        recorder.point_recovered("a", at(5_000));
        recorder.point_failed("a", &failure, at(6_000));
        let taken = recorder.take(at(6_000));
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
                (EnipEvent::PointFailed, Some("b")),
                (EnipEvent::PointRecovered, Some("a")),
            ]
        );
        assert!(recorder.take(at(62_999)).is_empty());
        let later = recorder.take(at(63_000));
        assert_eq!(
            named(&later),
            [(EnipEvent::PointFailed, Some("a"), None, Some(1))]
        );
    }

    /// Catches a point whose events are counted with another's by the throttle of the kind alone:
    /// the points `a` and `b` each fail at once, 1 s apart, and each is counted for its own
    /// minute, so `b`'s second failure, at 50 s, is recorded at 61 s, a minute after its first,
    /// and `a`'s, at 55 s, at 60 s, a minute after its first, each with `repeats` 1 and in the
    /// order in which the waits end.
    #[test]
    fn each_point_has_its_own_minute() {
        let (mut recorder, at) = recorder();
        let failure = failure();
        recorder.point_failed("a", &failure, at(0));
        recorder.point_failed("b", &failure, at(1_000));
        recorder.point_failed("b", &failure, at(50_000));
        recorder.point_failed("a", &failure, at(55_000));
        assert_eq!(recorder.take(at(55_000)).len(), 2, "one at once for each");
        assert_eq!(
            named(&recorder.take(at(60_000))),
            [(EnipEvent::PointFailed, Some("a"), None, Some(1))]
        );
        assert_eq!(
            named(&recorder.take(at(61_000))),
            [(EnipEvent::PointFailed, Some("b"), None, Some(1))]
        );
    }

    /// Catches a stop that loses what was counted, for a kind or for a point, one that records
    /// `closed` before it or gives it a cause, and `closed` counted as a repeat of an earlier one:
    /// a `failed` at 0 s is recorded at once, another at 10 s is counted; the point `a` fails at
    /// 1 s, recorded at once, and again at 2 s, counted; the point `b` fails at 3 s, recorded at
    /// once. The block, or the connection, goes at 20 s with its session open for 15 s. The link
    /// then records the counted `failed` with `repeats` 1, the counted `point_failed` of `a` with
    /// `repeats` 1 and `closed` with no cause, in that order, and nothing after; `b` counted none.
    #[test]
    fn a_stop_records_what_was_counted_and_then_closed() {
        let (mut recorder, at) = recorder();
        let failure = failure();
        recorder.failed(&failure, 1, at(0));
        recorder.failed(&failure, 2, at(10_000));
        recorder.point_failed("a", &failure, at(1_000));
        recorder.point_failed("a", &failure, at(2_000));
        recorder.point_failed("b", &failure, at(3_000));
        recorder.finish(Some(15_000), at(20_000));
        let last = recorder.take(at(20_000));
        assert_eq!(
            named(&last),
            [
                (EnipEvent::Failed, None, Some(1), None),
                (EnipEvent::PointFailed, Some("a"), None, None),
                (EnipEvent::PointFailed, Some("b"), None, None),
                (EnipEvent::Failed, None, Some(2), Some(1)),
                (EnipEvent::PointFailed, Some("a"), None, Some(1)),
                (EnipEvent::Closed, None, None, None),
            ]
        );
        assert_eq!(
            (last[5].error.clone(), last[5].open_ms),
            (None, Some(15_000))
        );
        assert!(recorder.take(at(3_600_000)).is_empty());
    }

    /// Catches a `closed` at the stop that is counted with the one that came a few seconds before
    /// it, and so is not recorded: a session ended with a cause at 5 s, which is recorded at once,
    /// and a second, opened after it, is open for 8 s when the runtime shuts down at 20 s. The
    /// stop records its `closed` with `open_ms` 8000 and no cause, though the wait of the kind
    /// runs to 65 s.
    #[test]
    fn the_closed_of_a_stop_is_not_counted_with_the_one_before() {
        let (mut recorder, at) = recorder();
        let failure = failure();
        recorder.closed(Some(&failure), 4_000, at(5_000));
        assert_eq!(recorder.take(at(5_000)).len(), 1, "recorded at once");
        recorder.finish(Some(8_000), at(20_000));
        let last = recorder.take(at(20_000));
        assert_eq!(named(&last), [(EnipEvent::Closed, None, None, None)]);
        assert_eq!(
            (last[0].error.clone(), last[0].open_ms),
            (None, Some(8_000))
        );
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
