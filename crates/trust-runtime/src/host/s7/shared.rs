//! What a connection's worker and the scan share (specification 51 §5 and §9): the points' latest
//! values and qualities, the values the program handed over to write, the link's state, its latest
//! error, its history and its counters. The worker changes it as the CPU answers; the scan reads
//! it before each program run and hands the program's values over after it. Neither waits for the
//! network while it holds the lock.

use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use trust_runtime_core::sockets::client::{Carried, Ends};
use trust_runtime_core::sockets::traffic::Direction;
use trust_runtime_services::events::S7Record;

use super::blocks::Queue;
use super::config::{S7Connection, S7Point};
use super::failure::Failure;
use super::history::{Counts, Event, History};
use super::session::Piece;
use crate::runtime::Standstill;

/// The most pieces of traffic kept until the scan takes them.
const MOST_PIECES: usize = 4_096;

/// A point's quality, `Comm.S7Quality` (§5 item 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    /// No answer yet, the connection is down, or the last good answer is too old.
    Stale,
    /// The CPU answered the read, or took the latest write.
    Good,
    /// The CPU refused the point.
    Error,
}

impl Quality {
    /// The member's name and value in `Comm.S7Quality`.
    pub(crate) const fn name_and_value(self) -> (&'static str, i64) {
        match self {
            Self::Stale => ("Stale", 0),
            Self::Good => ("Good", 1),
            Self::Error => ("Error", 2),
        }
    }
}

/// Where the connection is in its life (§9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Phase {
    /// The worker resolves, connects or opens the ISO and S7 connections, before its first
    /// failure.
    Connecting,
    /// The S7 connection is open.
    Open,
    /// After a failed attempt or a lost connection, until it is open again.
    Failed,
}

/// A connection's link state (§9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkKind {
    /// The worker resolves, connects or opens the ISO and S7 connections, before its first
    /// failure.
    Connecting,
    /// The connection is open and no point is `Error`.
    Connected,
    /// The connection is open and a point is `Error`.
    Degraded,
    /// After a failed attempt or a lost connection, until it is open again.
    Failed,
}

/// What the connection is open to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Opened {
    /// The two ends of the TCP connection.
    pub ends: Ends,
    /// The PDU size the CPU took.
    pub pdu: u16,
}

/// One point's state.
#[derive(Debug, Clone)]
pub(crate) struct PointState {
    /// The point's quality as the worker last set it.
    pub quality: Quality,
    /// A read point's latest good bytes, as the CPU holds them.
    pub value: Option<Vec<u8>>,
    /// When the latest good answer came, on the link's clock.
    pub good_at_ms: Option<u64>,
    /// Why the CPU refused the point, while its quality is `Error`.
    pub failure: Option<Failure>,
    /// A write point: the bytes the program last handed over.
    pub latest: Option<Vec<u8>>,
    /// A write point: whether the CPU has not taken `latest` yet.
    pub dirty: bool,
    /// How many values the program handed over, so that the worker clears `dirty` only for the one
    /// it wrote.
    pub version: u64,
}

impl PointState {
    const fn new() -> Self {
        Self {
            quality: Quality::Stale,
            value: None,
            good_at_ms: None,
            failure: None,
            latest: None,
            dirty: false,
            version: 0,
        }
    }
}

/// The scan's view of a read point before a program run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Reading {
    /// The point's quality now.
    pub quality: Quality,
    /// The bytes of its latest good answer, when its quality is `Good`.
    pub bytes: Option<Vec<u8>>,
}

/// The state of a connection.
pub(crate) struct State {
    /// Where the connection is in its life.
    pub phase: Phase,
    /// What the connection is open to, while it is open.
    pub opened: Option<Opened>,
    /// The points, in the connection's order.
    pub points: Vec<PointState>,
    /// Whether the values that wait are kept back until the program runs a scan (§5 item 4).
    pub standstill: Standstill,
    /// The latest failure of the connection or of a point (§7 item 5), kept after it recovers.
    pub last_error: Option<Failure>,
    /// What the open connection carried each way.
    pub carried: Carried,
    /// When the next attempt comes, on the link's clock, while the connection is failing.
    pub next_attempt_ms: Option<u64>,
    /// The events and counters of the link.
    pub history: History,
    /// The packets that crossed the connection, until the scan takes them.
    pub pieces: VecDeque<Piece>,
    /// The requests of the program's blocks: those that wait for the worker, and the outcomes that
    /// wait for the scan (§6).
    pub blocks: Queue,
}

/// A connection's shared state with the means to wait for a change.
pub(crate) struct Shared {
    state: Mutex<State>,
    wake: Condvar,
    epoch: Instant,
    /// The program stops: the worker ends, and what it waits in ends at once.
    stop: Arc<AtomicBool>,
    /// A test makes the worker panic when it next takes a request, as a defect would (§7 item 6).
    #[cfg(test)]
    panic_on_request: AtomicBool,
}

impl Shared {
    /// The shared state of `connection`, whose link is `s7:<name>`, from now.
    pub(crate) fn new(connection: &S7Connection) -> Self {
        let link = format!("s7:{}", connection.name);
        Self {
            state: Mutex::new(State {
                phase: Phase::Connecting,
                opened: None,
                points: vec![PointState::new(); connection.points.len()],
                standstill: Standstill::default(),
                last_error: None,
                carried: Carried::default(),
                next_attempt_ms: None,
                history: History::new(link, &connection.host, connection.port, 0),
                pieces: VecDeque::new(),
                blocks: Queue::default(),
            }),
            wake: Condvar::new(),
            epoch: Instant::now(),
            stop: Arc::new(AtomicBool::new(false)),
            #[cfg(test)]
            panic_on_request: AtomicBool::new(false),
        }
    }

    /// Milliseconds on the link's clock, which only goes forward.
    pub(crate) fn now_ms(&self) -> u64 {
        u64::try_from(self.epoch.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    /// The state, locked.
    pub(crate) fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Wakes the worker: it has something to do, or the program stops.
    pub(crate) fn notify(&self) {
        self.wake.notify_all();
    }

    /// Waits for a change for at most `wait`, holding `state` until it waits: the state again.
    pub(crate) fn wait<'a>(
        &'a self,
        state: MutexGuard<'a, State>,
        wait: Duration,
    ) -> MutexGuard<'a, State> {
        self.wake
            .wait_timeout(state, wait)
            .unwrap_or_else(PoisonError::into_inner)
            .0
    }

    /// The program stops: the worker ends, and a request it waits in ends at once.
    pub(crate) fn close(&self) {
        self.stop.store(true, Ordering::Relaxed);
        self.notify();
    }

    /// Whether the program stops.
    pub(crate) fn stopping(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    /// The flag that ends what the worker waits in, for the session.
    pub(crate) const fn stop_flag(&self) -> &Arc<AtomicBool> {
        &self.stop
    }

    /// Makes the worker panic when it next takes a request, which it then holds: a stand-in for a
    /// defect that stops it, for a test of §7 item 6.
    #[cfg(test)]
    pub(crate) fn panic_on_next_request(&self) {
        self.panic_on_request.store(true, Ordering::Relaxed);
    }

    /// Panics when a test asked for it, once.
    #[cfg(test)]
    pub(crate) fn panic_if_asked(&self) {
        assert!(
            !self.panic_on_request.swap(false, Ordering::Relaxed),
            "a test makes the worker panic"
        );
    }
}

impl State {
    /// The connection opened with `ends` and the PDU size `pdu`, at `now`: every write point is
    /// written once with the latest value, so that the CPU holds what the program holds (§5
    /// item 4), with the next scan while the program is faulted.
    pub(crate) fn opened(&mut self, now: u64, ends: Ends, pdu: u16) {
        self.phase = Phase::Open;
        self.opened = Some(Opened { ends, pdu });
        self.carried = Carried::default();
        self.next_attempt_ms = None;
        self.standstill.connected();
        for point in &mut self.points {
            point.quality = Quality::Stale;
            point.failure = None;
            point.dirty = point.latest.is_some();
        }
        self.history.note(&Event::Connected(ends, pdu), now);
    }

    /// An attempt to open the connection failed at `now`; the next comes `retry` later.
    pub(crate) fn attempt_failed(&mut self, now: u64, failure: Failure, retry: Duration) {
        self.phase = Phase::Failed;
        self.next_attempt_ms = Some(now.saturating_add(duration_ms(retry)));
        self.history.note(&Event::Failed(failure.clone()), now);
        self.last_error = Some(failure);
    }

    /// The open connection ended with `failure` at `now`: every point is stale until it is open
    /// again.
    pub(crate) fn ended(&mut self, now: u64, failure: Failure, retry: Duration) {
        self.phase = Phase::Failed;
        self.opened = None;
        self.next_attempt_ms = Some(now.saturating_add(duration_ms(retry)));
        for point in &mut self.points {
            point.quality = Quality::Stale;
        }
        self.history
            .note(&Event::Ended(failure.clone(), self.carried), now);
        self.last_error = Some(failure);
    }

    /// Takes the answers of a cycle's reads, by point, at `now`: a point the CPU answered is
    /// `Good` with its bytes; one it refused is `Error`, recorded when it turns `Error` or its
    /// cause changes (§8 item 2).
    pub(crate) fn read_answers(
        &mut self,
        now: u64,
        points: &[S7Point],
        answers: BTreeMap<usize, Result<Vec<u8>, Failure>>,
    ) {
        for (index, answer) in answers {
            let Some(state) = self.points.get_mut(index) else {
                continue;
            };
            match answer {
                Ok(bytes) => {
                    state.quality = Quality::Good;
                    state.value = Some(bytes);
                    state.good_at_ms = Some(now);
                    state.failure = None;
                    self.history
                        .note(&Event::PointGood(points[index].var.to_string()), now);
                }
                Err(failure) => self.point_failed(now, index, &points[index], failure),
            }
        }
    }

    /// The CPU took the write of point `index` that carried version `version`, at `now`; the point
    /// stays `dirty` when the program handed over a newer value meanwhile.
    pub(crate) fn written(&mut self, now: u64, index: usize, version: u64, points: &[S7Point]) {
        let Some(state) = self.points.get_mut(index) else {
            return;
        };
        if state.version == version {
            state.dirty = false;
        }
        state.quality = Quality::Good;
        state.failure = None;
        self.history
            .note(&Event::PointGood(points[index].var.to_string()), now);
    }

    /// The CPU refused the write of point `index` that carried version `version`, with `failure` at
    /// `now`. The CPU would only refuse the same value again, so the write is not tried again until
    /// the program hands over another value or the connection opens anew: `dirty` clears. It stays
    /// when the program handed over a newer value meanwhile, which is written next (§5 item 4), as
    /// `written` leaves it.
    pub(crate) fn refused(
        &mut self,
        now: u64,
        index: usize,
        version: u64,
        point: &S7Point,
        failure: Failure,
    ) {
        if let Some(state) = self.points.get_mut(index)
            && state.version == version
        {
            state.dirty = false;
        }
        self.point_failed(now, index, point, failure);
    }

    /// The CPU refused point `index` with `failure` at `now`: its quality is `Error`, recorded when
    /// it turns `Error` or its cause changes (§8 item 2).
    fn point_failed(&mut self, now: u64, index: usize, point: &S7Point, failure: Failure) {
        let Some(state) = self.points.get_mut(index) else {
            return;
        };
        state.quality = Quality::Error;
        state.failure = Some(failure.clone());
        self.history.note(
            &Event::PointFailed {
                point: point.var.to_string(),
                address: point.address.to_string(),
                failure: failure.clone(),
            },
            now,
        );
        self.last_error = Some(failure);
    }

    /// Counts the packets that crossed the connection and keeps them for the scan.
    pub(crate) fn account(&mut self, pieces: Vec<Piece>) {
        for piece in pieces {
            self.history
                .piece(piece.direction, piece.bytes.len(), piece.time_us);
            let len = u64::try_from(piece.bytes.len()).unwrap_or(u64::MAX);
            match piece.direction {
                Direction::In => {
                    self.carried.bytes_in = self.carried.bytes_in.saturating_add(len);
                }
                Direction::Out => {
                    self.carried.bytes_out = self.carried.bytes_out.saturating_add(len);
                }
            }
            if self.pieces.len() >= MOST_PIECES {
                self.pieces.pop_front();
            }
            self.pieces.push_back(piece);
        }
    }

    /// The connection's link state (§9).
    pub(crate) fn link(&self) -> LinkKind {
        match self.phase {
            Phase::Connecting => LinkKind::Connecting,
            Phase::Failed => LinkKind::Failed,
            Phase::Open if self.failed_points() > 0 => LinkKind::Degraded,
            Phase::Open => LinkKind::Connected,
        }
    }

    /// The link summed up at `now` (§9).
    pub(crate) fn detail(&self, now: u64) -> String {
        self.history.detail(
            self.opened.map(|opened| opened.pdu),
            self.phase == Phase::Failed,
            now,
            self.carried,
            self.failed_points(),
            self.next_attempt_ms,
        )
    }

    /// The points whose quality is `Error`.
    pub(crate) fn failed_points(&self) -> usize {
        self.points
            .iter()
            .filter(|point| point.quality == Quality::Error)
            .count()
    }

    /// The scan's view of read point `index` at `now`: its quality, with `Stale` for a last good
    /// answer older than `limit` (§5 item 5), and its bytes while `Good`.
    pub(crate) fn reading(&self, index: usize, now: u64, limit: Duration) -> Reading {
        let Some(point) = self.points.get(index) else {
            return Reading {
                quality: Quality::Stale,
                bytes: None,
            };
        };
        let old = point
            .good_at_ms
            .is_some_and(|at| now.saturating_sub(at) > duration_ms(limit));
        match point.quality {
            Quality::Good if old => Reading {
                quality: Quality::Stale,
                bytes: None,
            },
            Quality::Good => Reading {
                quality: Quality::Good,
                bytes: point.value.clone(),
            },
            quality => Reading {
                quality,
                bytes: None,
            },
        }
    }

    /// Whether a value that the program handed over is to be written now.
    pub(crate) fn has_writes(&self) -> bool {
        !self.standstill.keeps_back() && self.points.iter().any(|point| point.dirty)
    }

    /// The program handed over `bytes` for write point `index`: the latest value wins, and the
    /// worker writes it before its next read (§5 item 4).
    pub(crate) fn hand_over(&mut self, index: usize, bytes: Vec<u8>) {
        if let Some(point) = self.points.get_mut(index) {
            point.latest = Some(bytes);
            point.dirty = true;
            point.version = point.version.wrapping_add(1);
        }
    }

    /// What the link recorded by `now`, for the event store.
    pub(crate) fn take_records(&mut self, now: u64) -> Vec<S7Record> {
        self.history.take(now)
    }

    /// The link's last records when the runtime closes the connection at `now`: what it recorded
    /// and the program has not taken, and `closed` for a connection that is open.
    pub(crate) fn finish(&mut self, now: u64) -> Vec<S7Record> {
        let carried = self.carried;
        self.history.finish(now, carried)
    }

    /// The link's counters (§8 item 7).
    pub(crate) const fn counts(&self) -> Counts {
        self.history.counts()
    }
}

/// `duration` in whole milliseconds.
fn duration_ms(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests;
