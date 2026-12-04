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
mod tests;
