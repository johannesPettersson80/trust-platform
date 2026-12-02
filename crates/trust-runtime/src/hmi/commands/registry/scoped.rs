//! The replay records of HMI commands, writes, alarm actions and method commands alike
//! (specification 39, §12.8 item 5, §21.5 item 2): one per user and command id, made only once the
//! command is authorized, so a browser's retry gets the first answer without a second write or
//! call, and another user's command with the same id is a command of its own. A record is kept
//! for its ten minutes, never forgotten earlier: a user with 64 commands still open, or with 4,096
//! records, gets a refusal for a new command until an answer or the ten minutes make room. One
//! user's records never take another user's room.
use super::{CommandAnswer, CommandRegistry, Outcome, REMEMBER};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::time::Instant;

/// The most commands one user has open.
const OPEN_PER_USER: usize = 64;
/// The most records one user keeps: about seven commands a second for ten minutes.
const RECORDS_PER_USER: usize = 4096;
/// The longest description of a command.
const MAX_PAYLOAD: usize = 16384;

/// What a command asks, kept as its SHA-256 digest so a record's size does not follow the request's.
type Request = [u8; 32];

fn request_of(payload: &str) -> Request {
    Sha256::digest(payload.as_bytes()).into()
}

#[derive(Default)]
pub(super) struct ScopedState {
    /// Each user's records by command id.
    users: HashMap<String, HashMap<String, Record>>,
    /// The last record's number.
    next: u64,
}

struct Record {
    created: Instant,
    /// What the command asked, so an id used again for another command is refused.
    request: Request,
    /// Tells this record from an earlier one of the same id.
    ticket: u64,
    /// The first answer; none while the command is open.
    answer: Option<CommandAnswer>,
}

impl Record {
    fn answered(&self) -> bool {
        self.answer.is_some()
    }

    /// What a command of the record's id gets: the first answer for the same command, a refusal
    /// for another.
    fn replay(&self, id: &str, request: &Request) -> Replay {
        if self.request != *request {
            return Replay::Refused(CommandAnswer::refused(
                id,
                "this command id was already used for another command",
            ));
        }
        Replay::First(
            self.answer
                .clone()
                .unwrap_or_else(|| CommandAnswer::new(id, Outcome::Pending)),
        )
    }
}

/// An authorized command's record, for its answer. A ticket dropped without an answer, as when
/// its command's execution panics and the dispatcher catches it, answers `unknown`, never assumed
/// successful (specification 39 §12.5 item 2, §21.5 item 2), so the record is not open for good.
#[derive(Debug)]
pub(crate) struct Ticket<'a> {
    registry: &'a CommandRegistry,
    principal: String,
    id: String,
    number: u64,
    answered: bool,
}

impl Ticket<'_> {
    /// Gives the command's first answer, which its repeats get.
    pub(crate) fn answer(mut self, answer: CommandAnswer) {
        self.answered = true;
        self.registry.answer_scoped(&self, answer);
    }
}

impl Drop for Ticket<'_> {
    fn drop(&mut self) {
        if !self.answered {
            let unknown = CommandAnswer::new(&self.id, Outcome::Unknown);
            self.registry.answer_scoped(self, unknown);
        }
    }
}

/// What a command that is not executed gets.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Replay {
    /// The user's same command again: its first answer, or pending while it is executed. It is
    /// no command of its own, so nothing is executed or audited again.
    First(CommandAnswer),
    /// Refused before it is recorded: its id used for another command, or the user's records
    /// full. It is a command of its own, which the audit log records as refused (specification
    /// 39, §12.7).
    Refused(CommandAnswer),
}

/// Whether an authorized command is new.
pub(crate) enum ScopedBegin<'a> {
    /// Recorded now: execute it and give its answer with the ticket.
    New(Ticket<'a>),
    /// Not executed: what it gets.
    Replay(Replay),
}

/// Forgets answered records older than ten minutes; an open command's record stays, so a command
/// still being executed is never executed again.
fn forget_old(records: &mut HashMap<String, Record>, now: Instant) {
    records.retain(|_, record| !record.answered() || now.duration_since(record.created) < REMEMBER);
}

impl CommandRegistry {
    /// What a repeated command gets, looked up before the command is authorized again: its first
    /// answer, pending while it is executed, or a refusal when the id was used for another
    /// command. `None` for a command id the user has not sent; nothing is recorded.
    pub(crate) fn replay_scoped(&self, principal: &str, id: &str, payload: &str) -> Option<Replay> {
        let now = (self.now)();
        let mut state = self.lock();
        let records = state.scoped.users.get_mut(principal)?;
        forget_old(records, now);
        records
            .get(id)
            .map(|record| record.replay(id, &request_of(payload)))
    }

    /// Records an authorized command. The user is derived by the host from the session, never
    /// from the request; the payload describes what the command asks (its page, object, action
    /// and value, or its alarm, action and value).
    pub(crate) fn begin_scoped(
        &self,
        principal: &str,
        id: &str,
        payload: String,
    ) -> ScopedBegin<'_> {
        let refuse =
            |reason: &str| ScopedBegin::Replay(Replay::Refused(CommandAnswer::refused(id, reason)));
        if principal.is_empty()
            || principal.len() > 256
            || id.is_empty()
            || id.len() > 128
            || payload.len() > MAX_PAYLOAD
        {
            return refuse("invalid command identity or payload size");
        }
        let request = request_of(&payload);
        let now = (self.now)();
        let mut state = self.lock();
        let Some(number) = state.scoped.next.checked_add(1) else {
            return refuse("command identity space exhausted");
        };
        let records = state.scoped.users.entry(principal.to_owned()).or_default();
        forget_old(records, now);
        // A repeat that arrived while this one was authorized gets the first one's answer.
        if let Some(record) = records.get(id) {
            return ScopedBegin::Replay(record.replay(id, &request));
        }
        // A record is never forgotten before its ten minutes, so that a repeat is never executed
        // again: a full user waits instead.
        if records.values().filter(|record| !record.answered()).count() >= OPEN_PER_USER {
            return refuse("64 of your commands are still open; wait for their answers");
        }
        if records.len() >= RECORDS_PER_USER {
            return refuse(
                "4,096 of your commands in the last ten minutes; wait before sending more",
            );
        }
        records.insert(
            id.to_owned(),
            Record {
                created: now,
                request,
                ticket: number,
                answer: None,
            },
        );
        state.scoped.next = number;
        ScopedBegin::New(Ticket {
            registry: self,
            principal: principal.to_owned(),
            id: id.to_owned(),
            number,
            answered: false,
        })
    }

    /// The first answer of a recorded command, which its repeats get.
    fn answer_scoped(&self, ticket: &Ticket<'_>, answer: CommandAnswer) {
        if answer.id != ticket.id {
            return;
        }
        let mut state = self.lock();
        let record = state
            .scoped
            .users
            .get_mut(&ticket.principal)
            .and_then(|records| records.get_mut(&ticket.id));
        if let Some(record) = record
            && record.ticket == ticket.number
            && record.answer.is_none()
        {
            record.answer = Some(answer);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    const PAYLOAD: &str = "bundle/page/start";

    fn ticket<'a>(registry: &'a CommandRegistry, user: &str, id: &str) -> Ticket<'a> {
        match registry.begin_scoped(user, id, PAYLOAD.into()) {
            ScopedBegin::New(ticket) => ticket,
            ScopedBegin::Replay(replay) => panic!("expected a new command, got {replay:?}"),
        }
    }

    fn outcome(begin: ScopedBegin) -> Option<Outcome> {
        match begin {
            ScopedBegin::New(_) => None,
            ScopedBegin::Replay(replay) => replayed(Some(replay)),
        }
    }

    /// The outcome a repeat gets: the first answer's, or `Refused` for a refusal.
    fn replayed(replay: Option<Replay>) -> Option<Outcome> {
        replay.map(|replay| match replay {
            Replay::First(answer) | Replay::Refused(answer) => answer.outcome,
        })
    }

    /// The reason a command is refused with before it is recorded; `None` for a new command or
    /// a repeat.
    fn refusal(begin: ScopedBegin) -> Option<String> {
        match begin {
            ScopedBegin::Replay(Replay::Refused(answer)) => answer.reason,
            _ => None,
        }
    }

    fn clocked() -> (CommandRegistry, Arc<Mutex<Instant>>) {
        let time = Arc::new(Mutex::new(Instant::now()));
        let clock = time.clone();
        let registry = CommandRegistry::with_clock(Arc::new(move || *clock.lock().expect("clock")));
        (registry, time)
    }

    fn answered(registry: &CommandRegistry, user: &str, id: &str) {
        ticket(registry, user, id).answer(CommandAnswer::new(id, Outcome::Applied));
    }

    #[test]
    fn a_repeat_gets_the_first_answer_and_each_user_has_their_own_ids() {
        let registry = CommandRegistry::default();
        assert_eq!(registry.replay_scoped("alice", "same-id", PAYLOAD), None);
        let alice = ticket(&registry, "alice", "same-id");
        let _bob = ticket(&registry, "bob", "same-id");
        assert_eq!(
            replayed(registry.replay_scoped("alice", "same-id", PAYLOAD)),
            Some(Outcome::Pending),
            "still being executed"
        );
        alice.answer(CommandAnswer::new("same-id", Outcome::Applied));
        assert_eq!(
            outcome(registry.begin_scoped("alice", "same-id", PAYLOAD.into())),
            Some(Outcome::Applied)
        );
        assert_eq!(
            replayed(registry.replay_scoped("bob", "same-id", PAYLOAD)),
            Some(Outcome::Pending),
            "bob's command of the same id is his own"
        );
    }

    /// Specification 39, §12.8 item 5 and §12.7: the user's id used again for another command is
    /// refused as a command of its own, which the audit log records, while the same command again
    /// is a repeat. Catches a reused id answered as a repeat, and its refusal kept from the audit.
    #[test]
    fn an_id_used_again_for_another_command_is_refused() {
        let registry = CommandRegistry::default();
        let _open = ticket(&registry, "alice", "c1");
        assert_eq!(
            registry.replay_scoped("alice", "c1", "bundle/page/stop"),
            Some(Replay::Refused(CommandAnswer::refused(
                "c1",
                "this command id was already used for another command"
            )))
        );
        assert_eq!(
            registry.replay_scoped("alice", "c1", PAYLOAD),
            Some(Replay::First(CommandAnswer::new("c1", Outcome::Pending)))
        );
    }

    /// Specification 39, §21.5 item 2: a user has at most 64 commands open, and only the open
    /// ones count. Catches answered commands counted as open, and one user's open commands
    /// refusing another user's.
    #[test]
    fn one_users_open_commands_never_take_another_users_room() {
        let registry = CommandRegistry::default();
        for index in 0..100 {
            answered(&registry, "alice", &format!("answered-{index}"));
        }
        let _open: Vec<_> = (0..64)
            .map(|index| ticket(&registry, "alice", &index.to_string()))
            .collect();
        assert_eq!(
            refusal(registry.begin_scoped("alice", "overflow", PAYLOAD.into())).as_deref(),
            Some("64 of your commands are still open; wait for their answers"),
            "64 open commands of one user"
        );
        ticket(&registry, "bob", "first");
        assert_eq!(
            outcome(registry.begin_scoped("alice", "0", PAYLOAD.into())),
            Some(Outcome::Pending),
            "an open command is never forgotten"
        );
    }

    /// Specification 39, §12.5 item 3, §12.8 item 5 and §21.5 item 2: a record is kept for its ten
    /// minutes however many commands follow, so a repeat is never executed again, and a user with
    /// 4,096 records is refused a new command until the oldest are ten minutes old. Catches the
    /// oldest answered record forgotten to make room, which let a late repeat write a second time.
    #[test]
    fn a_record_is_kept_for_its_ten_minutes_however_many_commands_follow() {
        let (registry, time) = clocked();
        for index in 0..4096 {
            answered(&registry, "alice", &index.to_string());
        }
        let full = "4,096 of your commands in the last ten minutes; wait before sending more";
        assert_eq!(
            refusal(registry.begin_scoped("alice", "next", PAYLOAD.into())).as_deref(),
            Some(full)
        );
        assert_eq!(
            replayed(registry.replay_scoped("alice", "0", PAYLOAD)),
            Some(Outcome::Applied),
            "the first command is still a repeat"
        );
        ticket(&registry, "bob", "next");
        *time.lock().expect("clock") += Duration::from_secs(9 * 60 + 59);
        assert_eq!(
            refusal(registry.begin_scoped("alice", "next", PAYLOAD.into())).as_deref(),
            Some(full),
            "9 minutes 59 seconds later"
        );
        *time.lock().expect("clock") += Duration::from_secs(1);
        ticket(&registry, "alice", "next");
    }

    /// Specification 39, §12.8 item 5 and §21.8 item 2: an answered record is remembered for ten
    /// minutes, an open one until its answer. Catches another window, and an open command
    /// forgotten while it is executed.
    #[test]
    fn a_record_is_forgotten_after_ten_minutes_but_never_while_its_command_is_open() {
        let (registry, time) = clocked();
        answered(&registry, "alice", "answered");
        let _open = ticket(&registry, "alice", "open");
        *time.lock().expect("clock") += Duration::from_secs(9 * 60 + 59);
        assert_eq!(
            replayed(registry.replay_scoped("alice", "answered", PAYLOAD)),
            Some(Outcome::Applied),
            "remembered for ten minutes"
        );
        *time.lock().expect("clock") += Duration::from_secs(2);
        assert_eq!(registry.replay_scoped("alice", "answered", PAYLOAD), None);
        assert!(registry.replay_scoped("alice", "open", PAYLOAD).is_some());
    }

    /// Specification 39, §12.5 item 2 and §21.5 item 2: a ticket dropped without an answer, as
    /// when its command's execution panics and the dispatcher catches it, answers `unknown`: its
    /// repeat gets `unknown`, never assumed successful, and the user has the open command back.
    /// Catches checklist G391, the record left open for good: its repeats answered pending until a
    /// restart, and the user had one open command fewer of the 64.
    #[test]
    fn a_ticket_dropped_without_an_answer_answers_unknown() {
        let registry = CommandRegistry::default();
        let mut open: Vec<_> = (0..63)
            .map(|index| ticket(&registry, "alice", &index.to_string()))
            .collect();
        drop(ticket(&registry, "alice", "dropped"));
        assert_eq!(
            replayed(registry.replay_scoped("alice", "dropped", PAYLOAD)),
            Some(Outcome::Unknown),
            "its repeat gets unknown, not pending"
        );
        open.push(ticket(&registry, "alice", "64th"));
        assert_eq!(
            refusal(registry.begin_scoped("alice", "65th", PAYLOAD.into())).as_deref(),
            Some("64 of your commands are still open; wait for their answers"),
            "the dropped command no longer counts as open, the 64 kept ones do"
        );
    }
}
