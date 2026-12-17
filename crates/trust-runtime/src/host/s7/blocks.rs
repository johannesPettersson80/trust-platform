//! The requests of the program's `Comm.S7Get` and `Comm.S7Put` blocks to a connection
//! (specification 51 §6). The scan queues what a block asks for; the connection's worker runs the
//! requests before its other work (§5 item 6), one after the other, a range longer than one PDU
//! carries going in several requests (§10 item 6), and keeps each outcome until the scan takes it.
//! A connection that is not open fails the requests it holds with `NotConnected` (§6 item 4), and
//! each request that fails is recorded as `request_failed` on the connection's link (§8 item 2).

use std::collections::{BTreeMap, VecDeque};
use std::time::Duration;

use trust_s7::address::Address;
use trust_s7::plan::{read_part, write_part};
use trust_s7::Cause;

use super::failure::Failure;
use super::history::Event;
use super::session::{Interrupt, Session, SessionError};
use super::shared::{Shared, State};
use super::worker::account;

/// What a block asks of the CPU.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Order {
    /// Read this many bytes: `Comm.S7Get`.
    Get(u16),
    /// Write these bytes, which the runtime copied from `Data` when it took the request:
    /// `Comm.S7Put`.
    Put(Vec<u8>),
}

impl Order {
    /// How many bytes the order moves: 1 for a bit address (§6 item 6).
    const fn length(&self) -> usize {
        match self {
            Self::Get(length) => *length as usize,
            Self::Put(bytes) => bytes.len(),
        }
    }
}

/// One request of a block (§6 item 2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Request {
    /// Which request it is, so that the scan finds its outcome.
    pub id: u64,
    /// The block's instance path, for the events (§8 item 2).
    pub block: String,
    /// Where the bytes start in the CPU.
    pub address: Address,
    /// What to do.
    pub order: Order,
}

/// How a request ended: the bytes a get read, no byte for a put, or why it failed.
pub(crate) type Outcome = Result<Vec<u8>, Failure>;

/// The requests of a connection's blocks: those that wait for the worker, the one the worker took
/// and has not ended, and the outcomes that wait for the scan.
#[derive(Debug, Default)]
pub(crate) struct Queue {
    next: u64,
    waiting: VecDeque<Request>,
    /// The request that the worker took, which a worker that stopped leaves behind (§7 item 6).
    running: Option<Request>,
    ended: BTreeMap<u64, Outcome>,
}

impl Queue {
    /// Queues a request of the block `block` for `address`, and gives its number.
    pub(crate) fn add(&mut self, block: &str, address: Address, order: Order) -> u64 {
        let id = self.next;
        self.next += 1;
        self.waiting.push_back(Request {
            id,
            block: block.to_string(),
            address,
            order,
        });
        id
    }

    /// The oldest request that waits, which the worker takes.
    pub(crate) fn next_request(&mut self) -> Option<Request> {
        let request = self.waiting.pop_front()?;
        self.running = Some(request.clone());
        Some(request)
    }

    /// Whether a request waits for the worker.
    pub(crate) fn has_waiting(&self) -> bool {
        !self.waiting.is_empty()
    }

    /// The outcome of request `id`, when it ended; the scan takes it once.
    pub(crate) fn outcome(&mut self, id: u64) -> Option<Outcome> {
        self.ended.remove(&id)
    }

    /// Forgets request `id`, whether it waits or ended: its block is gone.
    pub(crate) fn forget(&mut self, id: u64) {
        self.waiting.retain(|request| request.id != id);
        self.ended.remove(&id);
    }
}

impl State {
    /// Request `request` ended with `outcome` at `now`: a failure is recorded on the link, and the
    /// outcome waits for the scan. A block's failure is the block's own: the connection's latest
    /// error and its points stay as they are (§7 item 5).
    pub(crate) fn end_request(&mut self, now: u64, request: &Request, outcome: Outcome) {
        if let Err(failure) = &outcome {
            self.history.note(
                &Event::RequestFailed {
                    block: request.block.clone(),
                    address: request.address.to_string(),
                    failure: failure.clone(),
                },
                now,
            );
        }
        if self
            .blocks
            .running
            .as_ref()
            .is_some_and(|running| running.id == request.id)
        {
            self.blocks.running = None;
        }
        self.blocks.ended.insert(request.id, outcome);
    }

    /// The connection `connection` is not open at `now`: every request that waits fails with
    /// `NotConnected`, which words the connection's latest error (§6 item 4).
    pub(crate) fn refuse_waiting(&mut self, now: u64, connection: &str) {
        while let Some(request) = self.blocks.waiting.pop_front() {
            let latest = self
                .last_error
                .as_ref()
                .map_or("connecting", |failure| failure.text());
            let failure = Failure::new(
                Cause::NotConnected,
                &format!("not connected to {connection}: {latest}"),
            );
            self.end_request(now, &request, Err(failure));
        }
    }
}

impl State {
    /// The connection's worker ended at `now` although the runtime did not close the connection
    /// (§7 item 6): every request that it held or that waited for it fails with the words that the
    /// worker stopped, and the connection fails with them, as an open connection that ended
    /// (`closed`) or an attempt that failed (`failed`); the next attempt is due `retry` later.
    pub(crate) fn worker_stopped(&mut self, now: u64, retry: Duration) {
        let failure = Failure::worker_stopped();
        let held: Vec<Request> = self
            .blocks
            .running
            .take()
            .into_iter()
            .chain(self.blocks.waiting.drain(..))
            .collect();
        for request in held {
            self.end_request(now, &request, Err(failure.clone()));
        }
        if self.opened.is_some() {
            self.ended(now, failure, retry);
        } else {
            self.attempt_failed(now, failure, retry);
        }
    }
}

/// Runs the requests that wait, in the order they came, each before the worker's other work (§5
/// item 6).
///
/// # Errors
///
/// The interrupt of a connection that ended during a request, the request having ended with the
/// connection's cause first, and [`Interrupt::Closing`] when the program stops.
pub(crate) fn serve(shared: &Shared, session: &mut Session) -> Result<(), Interrupt> {
    loop {
        let next = shared.lock().blocks.next_request();
        let Some(request) = next else {
            return Ok(());
        };
        #[cfg(test)]
        shared.panic_if_asked();
        let outcome = run(shared, session, &request);
        let now = shared.now_ms();
        match outcome {
            Ok(outcome) => shared.lock().end_request(now, &request, outcome),
            Err(Interrupt::Failed(failure)) => {
                shared
                    .lock()
                    .end_request(now, &request, Err(failure.clone()));
                return Err(Interrupt::Failed(failure));
            }
            Err(Interrupt::Closing) => return Err(Interrupt::Closing),
        }
    }
}

/// Runs one request: its range in parts that each fit one PDU (§10 item 6), one request after the
/// other. A part the CPU refuses ends the request with the item's failure and leaves the
/// connection open.
fn run(shared: &Shared, session: &mut Session, request: &Request) -> Result<Outcome, Interrupt> {
    let text = request.address.to_string();
    let length = u16::try_from(request.order.length()).unwrap_or(u16::MAX);
    let item = request.address.item(length);
    let pdu = session.pdu_size();
    match &request.order {
        Order::Get(_) => {
            let mut bytes = Vec::with_capacity(request.order.length());
            for part in item.parts(read_part(pdu)) {
                let answered = session.read(&[part]);
                account(shared, session);
                match answered.map(|mut answers| answers.pop()) {
                    Ok(Some(Ok(part_bytes))) => bytes.extend_from_slice(&part_bytes),
                    Ok(Some(Err(code))) => return Ok(Err(Failure::item(code, &text, None))),
                    Ok(None) => return Ok(Err(no_answer_for_item(&text))),
                    Err(error) => return ended(error),
                }
            }
            Ok(Ok(bytes))
        }
        Order::Put(data) => {
            let mut offset = 0;
            for part in item.parts(write_part(pdu)) {
                let end = (offset + usize::from(part.length)).min(data.len());
                let answered = session.write(&[(part, &data[offset..end])]);
                account(shared, session);
                offset = end;
                match answered.map(|answers| answers.into_iter().next()) {
                    Ok(Some(Ok(()))) => {}
                    Ok(Some(Err(code))) => return Ok(Err(Failure::item(code, &text, None))),
                    Ok(None) => return Ok(Err(no_answer_for_item(&text))),
                    Err(error) => return ended(error),
                }
            }
            Ok(Ok(Vec::new()))
        }
    }
}

/// The end of a request by a failure of the session: a request the CPU refused as a whole ends
/// that request only, and a connection that ended or closed ends the worker's connection.
fn ended(error: SessionError) -> Result<Outcome, Interrupt> {
    match error {
        SessionError::Refused(failure) => Ok(Err(failure)),
        SessionError::Ended(failure) => Err(Interrupt::Failed(failure)),
        SessionError::Closing => Err(Interrupt::Closing),
    }
}

/// An answer without the item that the request asked for: the CPU's answer is not S7's (§7,
/// `BadAnswer`).
fn no_answer_for_item(address: &str) -> Failure {
    Failure::new(
        Cause::BadAnswer,
        &format!("{address}: the answer holds no item for the request"),
    )
}

#[cfg(test)]
mod tests;
