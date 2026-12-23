//! One connection's worker thread (specification 51 §5): it checks the list, connects, opens the
//! ISO and S7 connections, then reads the read points every `cycle_ms` and writes what the program
//! handed over before each read, and after a failure waits `retry_ms` and tries again, for as long
//! as the runtime runs the program. It never touches the program: it changes what the scan shares
//! with it (`shared.rs`).

use std::collections::BTreeMap;
use std::io;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use trust_runtime_core::sockets::client::Ends;
use trust_runtime_core::sockets::SocketAllowList;
use trust_s7::address::Area;
use trust_s7::Item;

use super::blocks;
use super::config::{S7Connection, S7Point};
use super::exchange::{write_requests, Gathered, Plan};
use super::failure::Failure;
use super::session::{Interrupt, Lookup, Session, SessionError};
use super::shared::Shared;

/// The longest wait for work, so that a change the worker is not told of is still seen.
const IDLE: Duration = Duration::from_millis(200);

/// How long a connection without read points is quiet before its worker asks the CPU whether it is
/// still there (§5 item 2).
const QUIET: Duration = Duration::from_secs(1);

/// What the worker asks then: one byte of the flags, which every CPU has.
const SIGN_OF_LIFE: Item = Item::bytes(Area::Flags, 0, 1);

/// What the connections may reach: `[runtime.sockets]`, whose change applies from the next attempt
/// on, an open connection staying open (§3 item 2).
#[derive(Debug, Default)]
pub(crate) struct AllowList(Mutex<Arc<SocketAllowList>>);

impl AllowList {
    /// Takes `allow` as what the connections may reach from their next attempt on.
    pub(crate) fn set(&self, allow: SocketAllowList) {
        *self.guard() = Arc::new(allow);
    }

    /// What the connections may reach now.
    pub(crate) fn current(&self) -> Arc<SocketAllowList> {
        Arc::clone(&self.guard())
    }

    fn guard(&self) -> MutexGuard<'_, Arc<SocketAllowList>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Starts the worker of `connection`, which changes `shared`.
///
/// # Errors
///
/// The operating system's error for a thread that does not start.
pub(crate) fn spawn(
    connection: Arc<S7Connection>,
    shared: Arc<Shared>,
    allow: Arc<AllowList>,
) -> io::Result<JoinHandle<()>> {
    start(connection, shared, allow, false)
}

/// Starts the worker that follows one that stopped (§7 item 6): it waits `retry_ms` before its
/// first attempt, as a worker does after any failure (§5 item 1).
///
/// # Errors
///
/// The operating system's error for a thread that does not start.
pub(crate) fn respawn(
    connection: Arc<S7Connection>,
    shared: Arc<Shared>,
    allow: Arc<AllowList>,
) -> io::Result<JoinHandle<()>> {
    start(connection, shared, allow, true)
}

/// The thread of a worker, which first waits for the retry when `after_failure`.
fn start(
    connection: Arc<S7Connection>,
    shared: Arc<Shared>,
    allow: Arc<AllowList>,
    after_failure: bool,
) -> io::Result<JoinHandle<()>> {
    std::thread::Builder::new()
        .name(format!("s7-{}", connection.name))
        .spawn(move || run(&connection, &shared, &allow, after_failure))
}

/// The worker's life: attempts and the connections they open, until the program stops.
fn run(connection: &S7Connection, shared: &Shared, allow: &AllowList, after_failure: bool) {
    let mut lookup = Lookup::default();
    if after_failure {
        wait_for_retry(connection, shared);
    }
    while !shared.stopping() {
        let allowed = allow.current();
        let mut pieces = Vec::new();
        let attempt = Session::open(
            connection,
            &allowed,
            &mut lookup,
            shared.stop_flag(),
            &mut pieces,
        );
        shared.lock().account(pieces);
        let failure = match attempt {
            Err(Interrupt::Closing) => return,
            Err(Interrupt::Failed(failure)) => failure,
            Ok(session) => {
                let (local, peer) = session.ends();
                shared.lock().opened(
                    shared.now_ms(),
                    Ends {
                        local: Some(local),
                        peer,
                    },
                    session.pdu_size(),
                );
                match serve(connection, shared, session) {
                    Interrupt::Closing => return,
                    Interrupt::Failed(failure) => failure,
                }
            }
        };
        // An end that the connection meets once the program stops is the stop's, which the stop
        // records as `closed` with no cause (§5 item 7, §8 item 2): a peer of the same program, a
        // simulated CPU on a socket block, closes with it.
        if shared.stopping() {
            return;
        }
        let now = shared.now_ms();
        let mut state = shared.lock();
        if state.opened.is_some() {
            state.ended(now, failure, connection.retry());
        } else {
            state.attempt_failed(now, failure, connection.retry());
        }
        drop(state);
        wait_for_retry(connection, shared);
    }
}

/// Waits until the next attempt is due, or the program stops.
fn wait_for_retry(connection: &S7Connection, shared: &Shared) {
    let due = Instant::now() + connection.retry();
    let mut state = shared.lock();
    while !shared.stopping() {
        // A request of a block that comes while the connection is down fails at once (§6 item 4).
        state.refuse_waiting(shared.now_ms(), &connection.name);
        let wait = due.saturating_duration_since(Instant::now());
        if wait.is_zero() {
            return;
        }
        state = shared.wait(state, wait.min(IDLE));
    }
}

/// Serves an open connection until it ends: a request of a block first, then the writes the
/// program handed over, then, when the cycle is due, the reads (§5 item 6).
fn serve(connection: &S7Connection, shared: &Shared, mut session: Session) -> Interrupt {
    let pdu = session.pdu_size();
    let plan = Plan::new(&connection.points, pdu);
    let reads = plan.read_requests(pdu);
    let mut due = Instant::now();
    let mut asked = Instant::now();
    loop {
        if shared.stopping() {
            return Interrupt::Closing;
        }
        session.exchanged = false;
        if let Err(interrupt) = blocks::serve(shared, &mut session) {
            return interrupt;
        }
        if let Err(interrupt) = write_handed_over(connection, shared, &mut session, &plan) {
            return interrupt;
        }
        if Instant::now() >= due {
            let started = Instant::now();
            if let Err(interrupt) = read_points(connection, shared, &mut session, &plan, &reads) {
                return interrupt;
            }
            due = started + connection.cycle();
        }
        if let Err(interrupt) = session.check_idle() {
            return interrupt;
        }
        if reads.is_empty() && asked.elapsed() >= QUIET {
            if let Err(interrupt) = ask(shared, &mut session) {
                return interrupt;
            }
            asked = Instant::now();
        }
        let state = shared.lock();
        let work = state.has_writes() || state.blocks.has_waiting();
        if !work && !shared.stopping() {
            let wait = due.saturating_duration_since(Instant::now());
            if !wait.is_zero() {
                drop(shared.wait(state, wait.min(IDLE)));
            }
        }
    }
}

/// Asks the CPU whether it is still there. Its answer shows it, also one that refuses the read.
fn ask(shared: &Shared, session: &mut Session) -> Result<(), Interrupt> {
    let outcome = session.read(&[SIGN_OF_LIFE]);
    account(shared, session);
    match outcome {
        Ok(_) | Err(SessionError::Refused(_)) => Ok(()),
        Err(SessionError::Ended(failure)) => Err(Interrupt::Failed(failure)),
        Err(SessionError::Closing) => Err(Interrupt::Closing),
    }
}

/// Reads every read point in as few requests as the PDU size allows (§5 item 2), and gives the
/// answers to the shared state.
fn read_points(
    connection: &S7Connection,
    shared: &Shared,
    session: &mut Session,
    plan: &Plan,
    requests: &[std::ops::Range<usize>],
) -> Result<(), Interrupt> {
    let mut gathered = Gathered::default();
    for range in requests {
        blocks::serve(shared, session)?;
        let outcome = session.read(&plan.read_items[range.clone()]);
        let answer = match outcome {
            Ok(answers) => Ok(answers),
            Err(SessionError::Refused(failure)) => Err(failure),
            Err(SessionError::Ended(failure)) => {
                account(shared, session);
                return Err(Interrupt::Failed(failure));
            }
            Err(SessionError::Closing) => return Err(Interrupt::Closing),
        };
        account(shared, session);
        gathered.request(&connection.points, &plan.reads[range.clone()], answer);
    }
    let now = shared.now_ms();
    shared
        .lock()
        .read_answers(now, &connection.points, gathered.into_points());
    Ok(())
}

/// Writes every write point whose value the program handed over and the CPU has not taken, in as
/// few requests as the PDU size allows (§5 item 4).
fn write_handed_over(
    connection: &S7Connection,
    shared: &Shared,
    session: &mut Session,
    plan: &Plan,
) -> Result<(), Interrupt> {
    // What is to be written, as the program last handed it over: each point's bytes and version.
    let handed: BTreeMap<usize, (u64, Vec<u8>)> = {
        let state = shared.lock();
        if !state.has_writes() {
            return Ok(());
        }
        state
            .points
            .iter()
            .enumerate()
            .filter(|(_, point)| point.dirty)
            .filter_map(|(index, point)| Some((index, (point.version, point.latest.clone()?))))
            .collect()
    };
    let parts: Vec<_> = plan
        .writes
        .iter()
        .filter(|part| handed.contains_key(&part.point))
        .collect();
    let items: Vec<Item> = parts.iter().map(|part| part.item).collect();
    let mut results: BTreeMap<usize, Result<(), Failure>> = BTreeMap::new();
    for range in write_requests(session.pdu_size(), &items) {
        blocks::serve(shared, session)?;
        let carried: Vec<(Item, &[u8])> = parts[range.clone()]
            .iter()
            .map(|part| {
                let bytes = &handed[&part.point].1;
                let end = part.offset + usize::from(part.item.length);
                (part.item, &bytes[part.offset..end.min(bytes.len())])
            })
            .collect();
        let outcome = session.write(&carried);
        account(shared, session);
        match outcome {
            Ok(codes) => {
                for (part, code) in parts[range.clone()].iter().zip(codes) {
                    let point = &connection.points[part.point];
                    let entry = results.entry(part.point).or_insert(Ok(()));
                    if let Err(code) = code
                        && entry.is_ok()
                    {
                        *entry = Err(Failure::item(
                            code,
                            &point.address.to_string(),
                            Some(point.var.as_str()),
                        ));
                    }
                }
            }
            Err(SessionError::Refused(failure)) => {
                for part in &parts[range] {
                    results.insert(part.point, Err(failure.clone()));
                }
            }
            Err(SessionError::Ended(failure)) => return Err(Interrupt::Failed(failure)),
            Err(SessionError::Closing) => return Err(Interrupt::Closing),
        }
    }
    let now = shared.now_ms();
    let mut state = shared.lock();
    for (index, result) in results {
        let point: &S7Point = &connection.points[index];
        match result {
            Ok(()) => state.written(now, index, handed[&index].0, &connection.points),
            Err(failure) => state.refused(now, index, handed[&index].0, point, failure),
        }
    }
    Ok(())
}

/// Hands the packets of the last request to the shared state, which counts and keeps them.
pub(super) fn account(shared: &Shared, session: &mut Session) {
    let pieces = session.take_pieces();
    let mut state = shared.lock();
    state.history.request();
    state.account(pieces);
}

#[cfg(test)]
mod tests;
