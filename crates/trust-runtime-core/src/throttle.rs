//! How often a link records the events of one kind (specification 49 §8 item 2, which
//! specification 50 §8 item 2 follows): one at once, then, for a wait of a minute, it counts those
//! that follow, and when the wait ends it records the last of them with how many came, and waits
//! twice as long, up to an hour. A link's history keeps one [`Throttle`](crate::throttle::Throttle)
//! for each kind of event it records, whatever the record holds, so that every link keeps to the
//! same rule. The times are milliseconds from a clock of the caller's own that only goes forward.

/// How long a link counts the events of a kind after it recorded one, at first: a minute, in
/// milliseconds.
pub(crate) const MINUTE: u64 = 60_000;

/// The longest it counts them: an hour.
pub(crate) const HOUR: u64 = 60 * MINUTE;

/// An event a link records, which says how many events of its kind it stands for.
pub trait Repeats {
    /// Notes that `count` events of its kind came while the link counted them, the record being
    /// the last of them: its `repeats` member.
    fn set_repeats(&mut self, count: u32);
}

/// How often a link records the events of one kind: one at once, then, for a wait of a minute,
/// it counts those that follow, and when the wait ends records the last of them with how many
/// came, and waits twice as long, up to an hour. A minute without one ends the doubling: when
/// the last of them came a minute or more before the wait ended, or none came, the next is
/// recorded at once again.
#[derive(Debug, Clone)]
pub struct Throttle<R> {
    /// How long the current or the next wait is.
    pub(crate) wait: u64,
    /// When the current wait ends; none while the next event is recorded at once.
    pub(crate) until: Option<u64>,
    /// The last event counted in the current wait, and how many came.
    counted: Option<(R, u32)>,
    /// When the last event came.
    last: u64,
}

impl<R> Default for Throttle<R> {
    fn default() -> Self {
        Self {
            wait: MINUTE,
            until: None,
            counted: None,
            last: 0,
        }
    }
}

impl<R: Repeats> Throttle<R> {
    /// Takes `record`, which came at `now`: recorded into `due` at once, or counted.
    pub fn offer(&mut self, record: R, now: u64, due: &mut impl Extend<R>) {
        self.flush(now, due);
        self.last = now;
        if self.until.is_some() {
            let count = self.counted.as_ref().map_or(0, |(_, count)| *count);
            self.counted = Some((record, count.saturating_add(1)));
        } else {
            due.extend([record]);
            self.until = Some(now.saturating_add(self.wait));
        }
    }

    /// Ends each wait that has ended by `now`, recording the last event it counted into `due`.
    pub fn flush(&mut self, now: u64, due: &mut impl Extend<R>) {
        while let Some(until) = self.until
            && now >= until
        {
            match self.counted.take() {
                Some((mut record, count)) => {
                    record.set_repeats(count);
                    due.extend([record]);
                    if until.saturating_sub(self.last) >= MINUTE {
                        self.end();
                    } else {
                        self.wait = self.wait.saturating_mul(2).min(HOUR);
                        self.until = Some(until.saturating_add(self.wait));
                    }
                }
                None => self.end(),
            }
        }
    }

    /// Records the last event counted in the current wait into `due` before the wait ends, with
    /// how many came: the link records nothing after it.
    pub fn finish(&mut self, due: &mut impl Extend<R>) {
        if let Some((mut record, count)) = self.counted.take() {
            record.set_repeats(count);
            due.extend([record]);
        }
        self.end();
    }

    /// Ends the doubling: the next event is recorded at once.
    fn end(&mut self) {
        self.wait = MINUTE;
        self.until = None;
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec;
    use alloc::vec::Vec;

    use super::*;

    /// A record that is not a socket's, with its number and its `repeats`.
    #[derive(Debug, PartialEq, Eq)]
    struct Note {
        id: u32,
        repeats: Option<u32>,
    }

    impl Repeats for Note {
        fn set_repeats(&mut self, count: u32) {
            self.repeats = Some(count);
        }
    }

    fn note(id: u32) -> Note {
        Note { id, repeats: None }
    }

    /// Catches a throttle that only takes one link's record, and a rule that differs from
    /// specification 49 §8 item 2: notes at 0, 10 and 20 s are one recorded at once and two
    /// counted; nothing more is recorded before the minute ends at 60 s, and then the last of
    /// the counted, the third, comes with `repeats` 2 (those after the first), and the wait
    /// doubles to 2 min.
    #[test]
    fn a_record_of_any_kind_is_recorded_at_once_and_counted_for_a_minute() {
        let mut throttle = Throttle::default();
        let mut due = Vec::new();
        throttle.offer(note(1), 0, &mut due);
        throttle.offer(note(2), 10_000, &mut due);
        throttle.offer(note(3), 20_000, &mut due);
        throttle.flush(59_999, &mut due);
        assert_eq!(due, vec![note(1)]);
        throttle.flush(60_000, &mut due);
        assert_eq!(
            due,
            vec![
                note(1),
                Note {
                    repeats: Some(2),
                    ..note(3)
                }
            ]
        );
        assert_eq!(
            (throttle.wait, throttle.until),
            (2 * MINUTE, Some(3 * MINUTE))
        );
    }
}
