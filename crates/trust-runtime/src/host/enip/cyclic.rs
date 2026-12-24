//! The cyclic exchange of one connection (specification 50 §5): what the worker thread and the
//! scan share, and the worker, which connects, reads each point's type once and then, every
//! cycle, writes what waits and reads the points. The scan never waits for the network.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use trust_enip::cause::Cause;
use trust_enip::logix::DataType;
use trust_runtime_services::events::EnipRecord;

use super::config::{Access, EnipConnection};
use super::failure::Failure;
use super::layout::{Layout, Wire};
use super::record::Recorder;
use super::session::{Session, Target};
use super::tags::{is_point_failure, TagData, MAX_CIP_BYTES};
use crate::runtime::Standstill;
use crate::value::Value;

/// How long a session is quiet before the worker asks the controller whether it is still there (§5
/// item 4).
const QUIET: Duration = Duration::from_secs(1);

/// How a connection stands (§9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Connecting or registering its session.
    Connecting,
    /// The session is open.
    Connected,
    /// A failure, until it connects again.
    Failed,
}

/// A point's quality (§5 item 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    /// No value yet, the connection is down, or the latest value is older than a time-out and
    /// two cycles.
    Stale,
    /// The latest read or write succeeded in time.
    Good,
    /// The point itself failed.
    Error,
}

impl Quality {
    /// The value in `Comm.PointQuality`.
    #[must_use]
    pub fn value(self) -> i64 {
        match self {
            Self::Stale => 0,
            Self::Good => 1,
            Self::Error => 2,
        }
    }

    /// The name in `Comm.PointQuality`.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Stale => "Stale",
            Self::Good => "Good",
            Self::Error => "Error",
        }
    }
}

/// What the exchange knows of a point.
#[derive(Debug)]
pub struct PointState {
    /// The var, the tag and the access.
    pub var: String,
    /// The tag.
    pub tag: String,
    /// Which way the value goes.
    pub access: Access,
    /// How the global lies over the tag's bytes.
    pub layout: Layout,
    /// What the first read learned of the tag.
    pub wire: Option<Wire>,
    /// The latest reading or acknowledged write. A write-only point keeps its write for reconnect.
    pub value: Option<Value>,
    /// When the latest read or write succeeded.
    pub updated: Option<Instant>,
    /// Why the point failed; it is tried again at the next connection.
    pub error: Option<Failure>,
    /// Why the program's value is no value to write, a number that is not finite (§5 item 4).
    pub value_error: Option<Failure>,
    /// The value that waits to be written; the newest wins.
    pub pending: Option<Value>,
    /// Replies already on the way must not restore a discarded value.
    generation: u64,
    /// The cause of the latest `point_failed` event, so that only a change records another.
    pub reported: Cause,
}

impl PointState {
    fn new(var: String, tag: String, access: Access, layout: Layout) -> Self {
        Self {
            var,
            tag,
            access,
            layout,
            wire: None,
            value: None,
            updated: None,
            error: None,
            value_error: None,
            pending: None,
            generation: 0,
            reported: Cause::None,
        }
    }

    /// A discarded command must not go out again when the controller reconnects.
    pub(super) fn cancel_write(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.pending = None;
        if self.access == Access::Write {
            self.value = None;
        }
    }
}

/// What the worker and the scan share.
#[derive(Debug)]
pub struct State {
    /// Whether the connection is to end.
    pub stop: bool,
    /// How the connection stands.
    pub phase: Phase,
    /// The latest failure of the connection, which is the link's latest error.
    pub failure: Option<Failure>,
    /// The failed attempts since the connection was last open.
    pub attempts: u32,
    /// When the next attempt comes.
    pub next_attempt: Option<Instant>,
    /// When the session opened.
    pub opened: Option<Instant>,
    /// The points, in the file's order.
    pub points: Vec<PointState>,
    /// Whether the values that wait are kept back until the program runs a scan (§5 item 4).
    pub(super) standstill: Standstill,
    /// The link's events, which the scans take (§8 item 2).
    recorder: Recorder,
}

/// The state, the configuration and the worker's wake-up.
#[derive(Debug)]
pub struct Shared {
    /// The connection as `enip.toml` gives it.
    pub config: EnipConnection,
    state: Mutex<State>,
    wake: Condvar,
}

impl Shared {
    /// The state of `config`'s connection, its points laid out by `layouts` in the file's order.
    #[must_use]
    pub fn new(config: EnipConnection, layouts: Vec<Layout>) -> Self {
        let points = config
            .points
            .iter()
            .zip(layouts)
            .map(|(point, layout)| {
                PointState::new(point.var.clone(), point.tag.clone(), point.access, layout)
            })
            .collect();
        let recorder = Recorder::new(
            format!("enip:{}", config.name),
            format!("{}:{}", config.host, config.port),
            Some(config.slot),
        );
        Self {
            config,
            state: Mutex::new(State {
                stop: false,
                phase: Phase::Connecting,
                failure: None,
                attempts: 0,
                next_attempt: None,
                opened: None,
                points,
                standstill: Standstill::default(),
                recorder,
            }),
            wake: Condvar::new(),
        }
    }

    /// The state, locked.
    pub fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Ends the exchange: the worker closes its session and returns.
    pub fn stop(&self) {
        self.lock().stop = true;
        self.wake.notify_all();
    }

    /// Waits until `until` or until the exchange is to end; whether it is.
    fn sleep_until(&self, until: Instant) -> bool {
        let mut state = self.lock();
        loop {
            if state.stop {
                return true;
            }
            let wait = until.saturating_duration_since(Instant::now());
            if wait.is_zero() {
                return false;
            }
            state = self
                .wake
                .wait_timeout(state, wait)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    /// A point's quality at `now` (§5 item 5).
    #[must_use]
    pub fn quality(&self, state: &State, index: usize, now: Instant) -> Quality {
        let point = &state.points[index];
        if state.phase != Phase::Connected {
            return Quality::Stale;
        }
        if point.error.is_some() || point.value_error.is_some() {
            return Quality::Error;
        }
        let Some(updated) = point.updated else {
            return Quality::Stale;
        };
        // A point that is only written has no value to age: its latest write succeeded, and the
        // session is open.
        if !point.access.reads() {
            return Quality::Good;
        }
        let fresh = self.config.timeout + 2 * self.config.cycle;
        if now.saturating_duration_since(updated) <= fresh {
            Quality::Good
        } else {
            Quality::Stale
        }
    }
}

/// Runs the exchange of `shared` until it is stopped: connects, exchanges the points, and after a
/// failure waits `retry_ms` and connects again (§5 items 4 and 6). When it is stopped, the link
/// records what it counted and the end of the session that was open (§5 item 7, §8 item 2).
pub fn run(shared: &Shared) {
    let open_ms = connect_until_stopped(shared);
    shared.lock().record_stop(open_ms);
}

/// The connecting and the exchange of [`run`], until the connection is stopped: how long the
/// session that the stop ended had been open, when one was.
fn connect_until_stopped(shared: &Shared) -> Option<u64> {
    let config = &shared.config;
    let target = Target {
        host: config.host.clone(),
        port: config.port,
        slot: config.slot,
    };
    let started = Instant::now();
    let mut down_since = Some(started);
    let mut failed_with = Cause::None;
    loop {
        {
            let mut state = shared.lock();
            if state.stop {
                return None;
            }
            // The phase stays: a lost controller is lost until it connects again (§9).
            state.next_attempt = None;
        }
        let attempt = Instant::now() + config.timeout;
        let failure = match Session::open(&target, attempt, config.timeout, None) {
            Ok(session) => {
                {
                    let mut state = shared.lock();
                    for point in &mut state.points {
                        point.wire = None;
                        point.updated = None;
                        let last = point.value.take();
                        if point.access == Access::Write && point.pending.is_none() {
                            point.pending = last;
                        }
                    }
                    state.standstill.connected();
                    state.phase = Phase::Connected;
                    state.failure = None;
                    state.opened = Some(Instant::now());
                    let attempts = std::mem::take(&mut state.attempts);
                    let down_ms = down_since
                        .map(|since| millis(since.elapsed()))
                        .filter(|_| attempts > 0);
                    state.record_connected(session.handle(), attempts, down_ms);
                }
                failed_with = Cause::None;
                let opened = Instant::now();
                let outcome = exchange(shared, session);
                let mut state = shared.lock();
                state.opened = None;
                let open_ms = millis(opened.elapsed());
                match outcome {
                    // The stop: its link records the end of this session with what it counted.
                    Ok(()) => return Some(open_ms),
                    Err(failure) => {
                        state.record_closed(Some(&failure), open_ms);
                        down_since = Some(Instant::now());
                        failure
                    }
                }
            }
            Err(failure) => {
                let mut state = shared.lock();
                state.attempts += 1;
                if failed_with != failure.cause() {
                    failed_with = failure.cause();
                    state.record_failed(&failure);
                }
                failure
            }
        };
        let until = Instant::now() + config.retry;
        {
            let mut state = shared.lock();
            state.phase = Phase::Failed;
            state.failure = Some(failure);
            state.next_attempt = Some(until);
        }
        if shared.sleep_until(until) {
            return None;
        }
    }
}

impl State {
    fn record_connected(&mut self, session: u32, attempts: u32, down_ms: Option<u64>) {
        self.recorder
            .connected(session, attempts, down_ms, Instant::now());
    }

    fn record_failed(&mut self, failure: &Failure) {
        self.recorder.failed(failure, self.attempts, Instant::now());
    }

    fn record_closed(&mut self, failure: Option<&Failure>, open_ms: u64) {
        self.recorder.closed(failure, open_ms, Instant::now());
    }

    /// The connection goes: its link records at once the last event of each kind and point that
    /// it counted, and `closed`, with no cause, for the session that was open for `open_ms`
    /// (§8 item 2). Nothing follows, so the stop's `closed` is not counted with an earlier one.
    fn record_stop(&mut self, open_ms: Option<u64>) {
        self.recorder.finish(open_ms, Instant::now());
    }

    /// What the link recorded since the scans last took it, oldest first (§8 item 2): the events
    /// recorded at once, and the last of those counted whose wait has ended, with how many came.
    pub fn take_records(&mut self) -> Vec<EnipRecord> {
        self.recorder.take(Instant::now())
    }

    /// Sets why the point `index` failed, or that it did not: its read or write, or its tag.
    pub fn set_point_error(&mut self, index: usize, failure: Option<Failure>) {
        self.points[index].error = failure;
        self.refresh_point(index);
    }

    /// Sets why the program's value of point `index` is no value to write, or that it is one.
    pub fn set_value_error(&mut self, index: usize, failure: Option<Failure>) {
        self.points[index].value_error = failure;
        self.refresh_point(index);
    }

    /// Records a `point_failed` or a `point_recovered` event when the cause of the point's
    /// failure changed (§8 item 2): each point records the first of each, and each change of its
    /// cause.
    fn refresh_point(&mut self, index: usize) {
        let point = &mut self.points[index];
        let now = point
            .value_error
            .as_ref()
            .or(point.error.as_ref())
            .map(|failure| (failure.cause(), failure.clone()));
        match now {
            Some((cause, failure)) if cause != point.reported => {
                point.reported = cause;
                self.recorder
                    .point_failed(&point.var, &failure, Instant::now());
            }
            None if point.reported != Cause::None => {
                point.reported = Cause::None;
                self.recorder.point_recovered(&point.var, Instant::now());
            }
            _ => {}
        }
    }
}

/// One session's worth of exchange: learns the points, then every cycle writes and reads. Ends
/// with `Ok` when the exchange is stopped, and with the failure that ended the session.
fn exchange(shared: &Shared, mut session: Session) -> Result<(), Failure> {
    let result = cycle(shared, &mut session);
    if result.is_ok() {
        session.close();
    }
    result
}

fn cycle(shared: &Shared, session: &mut Session) -> Result<(), Failure> {
    let config = &shared.config;
    learn(shared, session)?;
    let mut next = Instant::now();
    loop {
        if shared.sleep_until(next) {
            return Ok(());
        }
        next = Instant::now() + config.cycle;
        session.exchanged = false;
        write_pending(shared, session)?;
        read_points(shared, session)?;
        if stopping(shared) {
            continue;
        }
        session.check_idle()?;
        if session.quiet_for() >= QUIET {
            ask(shared, session)?;
        }
    }
}

/// Reads the tag of the first point, whose value and refusal tell nothing new: that the controller
/// answers shows that it is still there.
fn ask(shared: &Shared, session: &mut Session) -> Result<(), Failure> {
    let tag = shared.lock().points.first().map(|point| point.tag.clone());
    let Some(tag) = tag else {
        return Ok(());
    };
    match session.read_tag(deadline(shared), &tag, 1) {
        Err(failure) if !is_point_failure(failure.cause()) => Err(failure),
        _ => Ok(()),
    }
}

fn deadline(shared: &Shared) -> Instant {
    Instant::now() + shared.config.timeout
}

/// Whether the exchange is to end. The worker looks between its requests, so that a stop ends it
/// after the request it is in, within one `timeout_ms`, and it sends no further request (§5 item
/// 7). A tag read or written in parts is one request here: its parts share one deadline, and a
/// write in parts ends, so that no tag is left half written.
fn stopping(shared: &Shared) -> bool {
    shared.lock().stop
}

fn millis(time: Duration) -> u64 {
    u64::try_from(time.as_millis()).unwrap_or(u64::MAX)
}

/// Reads each tag once to check its type against the global's (§5 item 4).
fn learn(shared: &Shared, session: &mut Session) -> Result<(), Failure> {
    let count = shared.lock().points.len();
    for index in 0..count {
        if stopping(shared) {
            return Ok(());
        }
        let (tag, var, layout, generation) = {
            let state = shared.lock();
            let point = &state.points[index];
            (
                point.tag.clone(),
                point.var.clone(),
                point.layout.clone(),
                point.generation,
            )
        };
        let elements = u16::try_from(layout.request_elements()).unwrap_or(u16::MAX);
        let outcome = session.read_tag(deadline(shared), &tag, elements);
        let mut state = shared.lock();
        match outcome {
            Ok(data) => match layout.check(data.ty, data.bytes.len()) {
                Ok(wire) => {
                    state.set_point_error(index, None);
                    let point = &mut state.points[index];
                    point.wire = Some(wire);
                    if point.access == Access::Write && point.pending.is_none() {
                        point.updated = Some(Instant::now());
                    } else if point.access.reads()
                        && point.generation == generation
                        && let Ok(value) = layout.decode(&wire, &data.bytes)
                    {
                        point.value = Some(value);
                        point.updated = Some(Instant::now());
                    }
                }
                Err(mismatch) => {
                    let failure = Failure::type_mismatch(
                        &tag,
                        &mismatch.controller,
                        &var,
                        &layout.declared(),
                    );
                    state.set_point_error(index, Some(failure));
                }
            },
            Err(failure) if is_point_failure(failure.cause()) => {
                state.set_point_error(index, Some(failure));
            }
            Err(failure) => return Err(failure),
        }
    }
    Ok(())
}

/// Writes the value that waits for each point, one request each (§5 item 4), and nothing before the next
/// scan to a controller that connected while the program stood still. A refused write leaves the point in
/// error and its value waiting for the next cycle.
fn write_pending(shared: &Shared, session: &mut Session) -> Result<(), Failure> {
    let count = shared.lock().points.len();
    for index in 0..count {
        if stopping(shared) {
            return Ok(());
        }
        let job = {
            let state = shared.lock();
            if state.standstill.keeps_back() {
                return Ok(());
            }
            let point = &state.points[index];
            match (&point.pending, point.wire, &point.error) {
                (Some(value), Some(wire), None) => Some((
                    point.tag.clone(),
                    point.layout.clone(),
                    wire,
                    value.clone(),
                    point.generation,
                )),
                _ => None,
            }
        };
        let Some((tag, layout, wire, value, generation)) = job else {
            continue;
        };
        let elements = u16::try_from(layout.request_elements()).unwrap_or(u16::MAX);
        let result = layout
            .encode(&wire, &value)
            .map_err(|why| Failure::new(Cause::BadInput, &format!("{tag}: {why}")))
            .and_then(|bytes| {
                session.write_tag(
                    deadline(shared),
                    &tag,
                    wire.ty,
                    (elements, wire.element),
                    &bytes,
                )
            });
        let mut state = shared.lock();
        match result {
            Ok(()) => {
                let point = &mut state.points[index];
                // A command that was discarded meanwhile is the point's no more.
                if point.generation != generation {
                    continue;
                }
                // A newer value, which the program gave while the answer was outstanding, still waits.
                if point.pending.as_ref() == Some(&value) {
                    point.pending = None;
                }
                // The controller holds what was written, so a read that was taken before the write
                // cannot put the old value back into the global (§5 item 4).
                point.value = Some(value);
                point.updated = Some(Instant::now());
                state.set_value_error(index, None);
            }
            Err(failure)
                if is_point_failure(failure.cause()) || failure.cause() == Cause::BadInput =>
            {
                if state.points[index].generation == generation {
                    state.set_point_error(index, Some(failure));
                }
            }
            Err(failure) => return Err(failure),
        }
    }
    Ok(())
}

/// What a read of one point asks and expects.
struct Read {
    index: usize,
    generation: u64,
    tag: String,
    elements: u16,
    wire: Wire,
    layout: Layout,
    /// The bytes its reply takes in a packet: the service, the status, the type and the data.
    reply: usize,
    /// The bytes its request takes in a packet: the service, the path and the count.
    request: usize,
}

/// Reads the points that read, as many to a `Multiple_Service_Packet` as fit within 480 bytes of
/// request and of expected reply; a point whose reply does not fit one is read alone, in parts
/// (§5 item 4).
fn read_points(shared: &Shared, session: &mut Session) -> Result<(), Failure> {
    let reads: Vec<Read> = {
        let state = shared.lock();
        state
            .points
            .iter()
            .enumerate()
            .filter(|(_, point)| point.access.reads() && point.error.is_none())
            .filter_map(|(index, point)| {
                let wire = point.wire?;
                let elements = u16::try_from(point.layout.request_elements()).ok()?;
                let kind = match wire.ty {
                    DataType::Atomic(_) => 2,
                    DataType::Structure(_) => 4,
                };
                let path = path_len(&point.tag);
                Some(Read {
                    index,
                    generation: point.generation,
                    tag: point.tag.clone(),
                    elements,
                    wire,
                    layout: point.layout.clone(),
                    reply: 4 + kind + usize::from(elements) * wire.element,
                    request: 2 + path + 2,
                })
            })
            .collect()
    };
    // A packet's own bytes: the service and the path of the request; the service and the status of
    // the reply; the count and an offset for each read.
    let (request_base, reply_base) = (6 + 2, 4 + 2);
    let mut batch: Vec<&Read> = Vec::new();
    let (mut request, mut reply) = (request_base, reply_base);
    for read in &reads {
        if stopping(shared) {
            return Ok(());
        }
        if request_base + 2 + read.request > MAX_CIP_BYTES
            || reply_base + 2 + read.reply > MAX_CIP_BYTES
        {
            read_alone(shared, session, read)?;
            continue;
        }
        if request + 2 + read.request > MAX_CIP_BYTES || reply + 2 + read.reply > MAX_CIP_BYTES {
            read_batch(shared, session, &batch)?;
            batch.clear();
            (request, reply) = (request_base, reply_base);
        }
        request += 2 + read.request;
        reply += 2 + read.reply;
        batch.push(read);
    }
    if stopping(shared) {
        return Ok(());
    }
    read_batch(shared, session, &batch)
}

/// The bytes of a tag's path.
fn path_len(tag: &str) -> usize {
    let mut scratch = [0u8; 600];
    let mut w = trust_enip::Writer::new(&mut scratch);
    let _ = trust_enip::path::write_tag(&mut w, tag);
    w.len()
}

fn read_alone(shared: &Shared, session: &mut Session, read: &Read) -> Result<(), Failure> {
    let outcome = session.read_large(deadline(shared), &read.tag, read.elements);
    take(shared, read, outcome)
}

fn read_batch(shared: &Shared, session: &mut Session, batch: &[&Read]) -> Result<(), Failure> {
    if batch.is_empty() {
        return Ok(());
    }
    let wanted: Vec<(&str, u16)> = batch
        .iter()
        .map(|read| (read.tag.as_str(), read.elements))
        .collect();
    let answers = session.read_many(deadline(shared), &wanted)?;
    for (read, answer) in batch.iter().zip(answers) {
        take(shared, read, answer)?;
    }
    Ok(())
}

/// Takes one read's answer into the point: its value, or its failure (§5 item 5).
fn take(shared: &Shared, read: &Read, answer: Result<TagData, Failure>) -> Result<(), Failure> {
    let mut state = shared.lock();
    match answer {
        Err(failure) if !is_point_failure(failure.cause()) => Err(failure),
        _ if state.points[read.index].generation != read.generation => Ok(()),
        Ok(data) => {
            let matches = data.ty == read.wire.ty
                && data.bytes.len() == usize::from(read.elements) * read.wire.element;
            if !matches {
                let controller = match read.layout.check(data.ty, data.bytes.len()) {
                    Ok(_) => data.ty.name().to_string(),
                    Err(mismatch) => mismatch.controller,
                };
                let var = state.points[read.index].var.clone();
                let failure =
                    Failure::type_mismatch(&read.tag, &controller, &var, &read.layout.declared());
                state.set_point_error(read.index, Some(failure));
                return Ok(());
            }
            match read.layout.decode(&read.wire, &data.bytes) {
                Ok(value) => {
                    state.set_point_error(read.index, None);
                    let point = &mut state.points[read.index];
                    point.value = Some(value);
                    point.updated = Some(Instant::now());
                }
                Err(why) => {
                    let failure = Failure::new(Cause::BadReply, &format!("{}: {why}", read.tag));
                    state.set_point_error(read.index, Some(failure));
                }
            }
            Ok(())
        }
        Err(failure) => {
            state.set_point_error(read.index, Some(failure));
            Ok(())
        }
    }
}
