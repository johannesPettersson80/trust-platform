//! The messages of the program's `Comm.EnipMessage` blocks (specification 50 §6). Each block keeps a
//! thread of its own that holds its session and runs one message at a time, so a scan never waits
//! for the network: the scan hands the thread the message and takes its outcome, which it delivers
//! into the block when the program calls it.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use trust_enip::cause::Cause;
use trust_enip::logix::DataType;
use trust_runtime_services::events::EnipRecord;

use super::config::check_tag;
use super::failure::Failure;
use super::record::Recorder;
use super::session::{Allow, Session, Target};
use super::tags::is_point_failure;

/// How long a session stays open after the last message (§6 item 6): a Logix controller closes a
/// connection idle for 120 s by default, so the runtime is the one that closes it.
pub const IDLE: Duration = Duration::from_secs(60);
/// The shortest time a message gets (§6 item 7).
const SHORTEST_TIMEOUT: Duration = Duration::from_millis(10);

/// What a message does (`EnipService`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Service {
    /// Reads `Elements` elements of the tag.
    ReadTag,
    /// Writes `Elements` elements of the tag.
    WriteTag,
}

/// A message as the runtime took the block's inputs when it started (§6 item 1).
#[derive(Debug, Clone)]
pub struct Message {
    /// The controller's address, or its Ethernet module's.
    pub host: String,
    /// The TCP port.
    pub port: u16,
    /// The controller's slot.
    pub slot: u8,
    /// What it does.
    pub service: Service,
    /// The tag.
    pub tag: String,
    /// The elements to read or write.
    pub elements: u16,
    /// How long the whole message may take.
    pub timeout: Duration,
    /// For a write, the bytes of `Data` as they were when the message started.
    pub data: Vec<u8>,
}

/// What a succeeded message gives the block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Done {
    /// The tag's type code from the reply (`DataType`).
    pub data_type: u16,
    /// For a read, the bytes the reply carried; none for a write.
    pub bytes: Vec<u8>,
}

/// What a message came to.
pub type Outcome = Result<Done, Failure>;

/// How a block's link stands (§9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BlockState {
    /// Before its first message.
    #[default]
    Unknown,
    /// Its message is connecting.
    Connecting,
    /// Its session is open.
    Connected,
    /// After a failed message, until one succeeds.
    Failed,
    /// Its session closed after its idle time.
    Disabled,
}

/// A block's link as `Comm.Link` shows it (§9).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    /// How it stands.
    pub state: BlockState,
    /// The latest failure's text; empty without one.
    pub last_error: String,
    /// The cause of the latest failure.
    pub cause: Cause,
    /// The link summed up in words: where it goes and its last tag.
    pub detail: String,
}

/// What the thread tells the scan.
#[derive(Debug)]
struct Info {
    state: BlockState,
    failure: Option<Failure>,
    /// `<host>:<port> slot <slot>` of the latest message.
    place: String,
    tag: String,
    /// The link's events, which the thread records and the scans take (§8 item 2): the scan
    /// reaches them to end the waits of its throttles, which no thread need be awake for.
    recorder: Recorder,
}

impl Info {
    /// What the block's link `link` tells before its first message.
    fn new(link: String) -> Self {
        Self {
            state: BlockState::Unknown,
            failure: None,
            place: String::new(),
            tag: String::new(),
            recorder: Recorder::new(link, String::new(), None),
        }
    }
}

/// The session the thread holds, and what it learned of the tags (§6 items 4 and 6).
struct Open {
    session: Session,
    target: Target,
    /// When its last message ended.
    used: Instant,
    /// A tag's type and the bytes of one element, which a write needs.
    types: Vec<(String, DataType, usize)>,
}

/// What the thread keeps of the failures in a row, for its link's events (§8 item 2).
#[derive(Debug, Default)]
struct Streak {
    failed_with: Option<Cause>,
    attempts: u32,
    down_since: Option<Instant>,
}

/// The thread of a block, and the way to it.
#[derive(Debug)]
struct Running {
    messages: Sender<Message>,
    outcomes: Receiver<Outcome>,
    handle: JoinHandle<()>,
}

/// A block's messages: its session, its thread and its link.
#[derive(Debug)]
pub struct Machine {
    allow: Allow,
    /// How long a session stays open after its last message.
    idle: Duration,
    info: Arc<Mutex<Info>>,
    running: Option<Running>,
    /// Whether a message was handed to the thread and its outcome not yet taken.
    in_flight: bool,
}

impl Machine {
    /// The machine of the block whose link is `link`, whose messages `allow` bounds (§3 item 2).
    #[must_use]
    pub fn new(link: String, allow: Allow) -> Self {
        Self {
            allow,
            idle: IDLE,
            info: Arc::new(Mutex::new(Info::new(link))),
            running: None,
            in_flight: false,
        }
    }

    /// The machine with a session that stays open for `idle` after its last message, which a test
    /// shortens from [`IDLE`].
    #[cfg(test)]
    #[must_use]
    pub(super) fn with_idle(mut self, idle: Duration) -> Self {
        self.idle = idle;
        self
    }

    /// Whether a message runs, or has an outcome the scan has not taken.
    #[must_use]
    pub fn busy(&self) -> bool {
        self.in_flight
    }

    /// Starts `message` on the block's thread, which it starts first when the block has none.
    ///
    /// # Errors
    ///
    /// The operating system's refusal to start the thread, as `Other`.
    pub fn start(&mut self, message: Message) -> Result<(), Failure> {
        if self
            .running
            .as_ref()
            .is_none_or(|running| running.handle.is_finished())
        {
            let (messages, received) = mpsc::channel();
            let (sender, outcomes) = mpsc::channel();
            let info = Arc::clone(&self.info);
            let allow = self.allow.clone();
            let idle = self.idle;
            let handle = thread::Builder::new()
                .name(String::from("enip-message"))
                .spawn(move || serve(&received, &sender, &info, (&allow, idle)))
                .map_err(|error| Failure::other("start the message's thread", &error))?;
            self.running = Some(Running {
                messages,
                outcomes,
                handle,
            });
        }
        let sent = self
            .running
            .as_ref()
            .is_some_and(|running| running.messages.send(message).is_ok());
        if sent {
            self.in_flight = true;
            Ok(())
        } else {
            Err(Failure::other(
                "hand the message to its thread",
                &std::io::Error::from(std::io::ErrorKind::BrokenPipe),
            ))
        }
    }

    /// The outcome of the message, once it ended; none while it runs. A thread that ended without
    /// answering the message it held, because it panicked or its channel closed, fails the
    /// message with `Other` and the words that its worker stopped, so that the block does not stay
    /// `Busy` for ever (§7 item 4).
    pub fn poll(&mut self) -> Option<Outcome> {
        match self.running.as_ref()?.outcomes.try_recv() {
            Ok(outcome) => {
                self.in_flight = false;
                Some(outcome)
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => self.worker_stopped(),
        }
    }

    /// The thread has ended: the next message starts another. The message it held fails, and the
    /// block's link is `Failed` with the same words and records a `failed` event (§7 item 4, §8
    /// item 2); none when it held none.
    fn worker_stopped(&mut self) -> Option<Outcome> {
        self.running = None;
        if !std::mem::take(&mut self.in_flight) {
            return None;
        }
        let failure = Failure::worker_stopped();
        let mut shown = lock(&self.info);
        shown.state = BlockState::Failed;
        shown.failure = Some(failure.clone());
        shown.recorder.failed(&failure, 1, Instant::now());
        drop(shown);
        Some(Err(failure))
    }

    /// The link as it stands now.
    #[must_use]
    pub fn snapshot(&self) -> Snapshot {
        Self::snapshot_of(&lock(&self.info))
    }

    /// The destination and state must be read together: the next message can change both.
    pub(crate) fn fleet_snapshot(&self) -> (Option<String>, Snapshot) {
        let info = lock(&self.info);
        (info.recorder.peer(), Self::snapshot_of(&info))
    }

    fn snapshot_of(info: &Info) -> Snapshot {
        let detail = match info.state {
            BlockState::Unknown => String::new(),
            _ if info.tag.is_empty() => info.place.clone(),
            _ => format!("{}, tag {}", info.place, info.tag),
        };
        Snapshot {
            state: info.state,
            last_error: info
                .failure
                .as_ref()
                .map_or_else(String::new, |failure| failure.text().to_string()),
            cause: info.failure.as_ref().map_or(Cause::None, Failure::cause),
            detail,
        }
    }

    /// What the link recorded since the last call, oldest first, for the event store (§8 item 2).
    pub fn take_records(&self) -> Vec<EnipRecord> {
        lock(&self.info).recorder.take(Instant::now())
    }

    /// Ends the session and closes the connection, and waits for the thread: the program stopped
    /// or an online change removed the block (§6 item 6).
    pub fn close(&mut self) {
        if let Some(Running {
            messages, handle, ..
        }) = self.running.take()
        {
            drop(messages);
            let _ = handle.join();
        }
        self.in_flight = false;
    }

    /// Replaces the thread with a stand-in that takes the messages it is handed and answers none,
    /// until `end` is sent to or dropped: it then ends with its side of the answers' channel
    /// dropped, as a thread that panicked leaves it (§7 item 4). The stand-in is for a test.
    #[cfg(test)]
    pub(crate) fn hold_worker(&mut self) -> Sender<()> {
        let (messages, held) = mpsc::channel::<Message>();
        let (answers, outcomes) = mpsc::channel::<Outcome>();
        let (end, ended) = mpsc::channel::<()>();
        let handle = thread::spawn(move || {
            let _ = ended.recv();
            drop((held, answers));
        });
        self.running = Some(Running {
            messages,
            outcomes,
            handle,
        });
        end
    }

    /// Whether the thread has ended, or never started, which a test of §7 item 4 waits for.
    #[cfg(test)]
    pub(crate) fn worker_ended(&self) -> bool {
        self.running
            .as_ref()
            .is_none_or(|running| running.handle.is_finished())
    }
}

impl Drop for Machine {
    fn drop(&mut self) {
        self.close();
    }
}

fn lock(info: &Mutex<Info>) -> MutexGuard<'_, Info> {
    info.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The thread: runs each message it is handed, and closes the session after the idle time and
/// when its block goes.
fn serve(
    messages: &Receiver<Message>,
    outcomes: &Sender<Outcome>,
    info: &Mutex<Info>,
    (allow, idle): (&Allow, Duration),
) {
    let mut open: Option<Open> = None;
    let mut streak = Streak::default();
    loop {
        let next = match &open {
            Some(held) => match messages.recv_timeout(idle.saturating_sub(held.used.elapsed())) {
                Ok(message) => Some(message),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            },
            None => match messages.recv() {
                Ok(message) => Some(message),
                Err(_) => break,
            },
        };
        let Some(message) = next else {
            close_session(&mut open, None, info);
            lock(info).state = BlockState::Disabled;
            continue;
        };
        let outcome = run(&message, &mut open, allow, info, &mut streak);
        if outcomes.send(outcome).is_err() {
            break;
        }
    }
    // The block goes: its link records at once what it counted, and the end of the session that
    // is still open (§8 item 2).
    let open_ms = open.take().map(end_session);
    lock(info).recorder.finish(open_ms, Instant::now());
}

/// Ends the session of `held`: how long it was open, in milliseconds.
fn end_session(held: Open) -> u64 {
    let open_ms = u64::try_from(held.session.open_for().as_millis()).unwrap_or(u64::MAX);
    held.session.close();
    open_ms
}

/// Ends the open session, if any, and records its end with `failure` as its cause.
fn close_session(open: &mut Option<Open>, failure: Option<&Failure>, info: &Mutex<Info>) {
    if let Some(held) = open.take() {
        let open_ms = end_session(held);
        lock(info).recorder.closed(failure, open_ms, Instant::now());
    }
}

/// Runs one message and notes how its link stands after it (§9).
fn run(
    message: &Message,
    open: &mut Option<Open>,
    allow: &Allow,
    info: &Mutex<Info>,
    streak: &mut Streak,
) -> Outcome {
    let target = Target {
        host: message.host.clone(),
        port: message.port,
        slot: message.slot,
    };
    // The next message names another host, port or slot: the session ends first, as the controller
    // it went to, before the recorder follows the message (§6 item 6).
    if open.as_ref().is_some_and(|held| held.target != target) {
        close_session(open, None, info);
    }
    let place = format!("{}:{}", message.host, message.port);
    {
        let mut shown = lock(info);
        shown.place = format!("{place} slot {}", message.slot);
        shown.tag.clone_from(&message.tag);
        shown.recorder.retarget(place, Some(message.slot));
    }
    let outcome = attempt(message, &target, open, allow, info, streak);
    let mut shown = lock(info);
    match &outcome {
        Ok(_) => {
            *streak = Streak::default();
            shown.state = BlockState::Connected;
            shown.failure = None;
        }
        Err(failure) => {
            shown.state = BlockState::Failed;
            shown.failure = Some(failure.clone());
            streak.attempts += 1;
            streak.down_since.get_or_insert_with(Instant::now);
            if streak.failed_with != Some(failure.cause()) {
                streak.failed_with = Some(failure.cause());
                shown
                    .recorder
                    .failed(failure, streak.attempts, Instant::now());
            }
            // A failure of the connection ends the session; the controller's answer about a tag
            // does not (§6 item 6).
            let keeps = is_point_failure(failure.cause())
                || matches!(failure.cause(), Cause::RouteFailed | Cause::BadInput);
            drop(shown);
            if !keeps {
                close_session(open, Some(failure), info);
            }
        }
    }
    outcome
}

/// The checks of §6 item 5, the session, and the service.
fn attempt(
    message: &Message,
    target: &Target,
    open: &mut Option<Open>,
    allow: &Allow,
    info: &Mutex<Info>,
    streak: &Streak,
) -> Outcome {
    if message.host.trim().is_empty() {
        return Err(Failure::bad_input("Host is empty"));
    }
    if message.elements == 0 {
        return Err(Failure::bad_input("Elements is 0"));
    }
    check_tag(&message.tag).map_err(|why| Failure::bad_tag(&message.tag, &why))?;
    let timeout = message.timeout.max(SHORTEST_TIMEOUT);
    let deadline = Instant::now() + timeout;
    if open.is_none() {
        lock(info).state = BlockState::Connecting;
        let session = Session::open(target, deadline, timeout, Some(allow))?;
        let down_ms = streak
            .down_since
            .map(|since| u64::try_from(since.elapsed().as_millis()).unwrap_or(u64::MAX));
        let mut shown = lock(info);
        shown
            .recorder
            .connected(session.handle(), streak.attempts, down_ms, Instant::now());
        shown.state = BlockState::Connected;
        drop(shown);
        *open = Some(Open {
            session,
            target: target.clone(),
            used: Instant::now(),
            types: Vec::new(),
        });
    }
    let Some(held) = open.as_mut() else {
        return Err(Failure::bad_input("no session"));
    };
    let outcome = match message.service {
        Service::ReadTag => read(held, message, deadline),
        Service::WriteTag => write(held, message, deadline),
    };
    held.used = Instant::now();
    outcome
}

/// `Read Tag` of `Elements` elements, and `Read Tag Fragmented` for the rest (§6 item 3).
fn read(held: &mut Open, message: &Message, deadline: Instant) -> Outcome {
    let data = held
        .session
        .read_tag(deadline, &message.tag, message.elements)?;
    Ok(Done {
        data_type: data.ty.code(),
        bytes: data.bytes,
    })
}

/// `Write Tag` of `Elements` elements: the tag's type is read once for the session, and a `Data`
/// shorter than the elements need fails before anything is written (§6 item 4).
fn write(held: &mut Open, message: &Message, deadline: Instant) -> Outcome {
    let known = held
        .types
        .iter()
        .find(|(tag, _, _)| *tag == message.tag)
        .map(|&(_, ty, size)| (ty, size));
    let (ty, size) = match known {
        Some(known) => known,
        None => {
            let one = held.session.read_tag(deadline, &message.tag, 1)?;
            let learned = (one.ty, one.bytes.len());
            held.types.push((message.tag.clone(), learned.0, learned.1));
            learned
        }
    };
    let needed = usize::from(message.elements) * size;
    if message.data.len() < needed {
        return Err(Failure::write_too_large(message.data.len(), needed));
    }
    let written = held.session.write_tag(
        deadline,
        &message.tag,
        ty,
        (message.elements, size),
        &message.data[..needed],
    );
    if written.is_err() {
        // The controller may have changed the tag: the next write learns its type again.
        held.types.retain(|(tag, _, _)| *tag != message.tag);
    }
    written?;
    Ok(Done {
        data_type: ty.code(),
        bytes: Vec::new(),
    })
}
