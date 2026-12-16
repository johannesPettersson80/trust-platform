//! The messages of the program's `Comm.EnipMessage` blocks (specification 50 §6). Each block keeps a
//! thread of its own that holds its session and runs one message at a time, so a scan never waits
//! for the network: the scan hands the thread the message and takes its outcome, which it delivers
//! into the block when the program calls it.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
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
#[derive(Debug, Default)]
struct Info {
    state: BlockState,
    failure: Option<Failure>,
    /// `<host>:<port> slot <slot>` of the latest message.
    place: String,
    tag: String,
    records: Vec<EnipRecord>,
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
    link: String,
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
            link,
            allow,
            idle: IDLE,
            info: Arc::new(Mutex::new(Info::default())),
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
            let recorder = Recorder::new(self.link.clone(), String::new(), None);
            let handle = thread::Builder::new()
                .name(String::from("enip-message"))
                .spawn(move || serve(&received, &sender, &info, recorder, (&allow, idle)))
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

    /// The outcome of the message, once it ended; none while it runs.
    pub fn poll(&mut self) -> Option<Outcome> {
        let outcome = self.running.as_ref()?.outcomes.try_recv().ok()?;
        self.in_flight = false;
        Some(outcome)
    }

    /// The link as it stands now.
    #[must_use]
    pub fn snapshot(&self) -> Snapshot {
        let info = lock(&self.info);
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
        std::mem::take(&mut lock(&self.info).records)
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
    mut recorder: Recorder,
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
            close_session(&mut open, None, info, &mut recorder);
            lock(info).state = BlockState::Disabled;
            continue;
        };
        let outcome = run(&message, &mut open, allow, info, &mut recorder, &mut streak);
        if outcomes.send(outcome).is_err() {
            break;
        }
    }
    close_session(&mut open, None, info, &mut recorder);
}

/// Ends the open session, if any, and records its end with `failure` as its cause.
fn close_session(
    open: &mut Option<Open>,
    failure: Option<&Failure>,
    info: &Mutex<Info>,
    recorder: &mut Recorder,
) {
    if let Some(held) = open.take() {
        let open_ms = u64::try_from(held.session.open_for().as_millis()).unwrap_or(u64::MAX);
        held.session.close();
        let record = recorder.closed(failure, open_ms);
        lock(info).records.extend(record);
    }
}

/// Runs one message and notes how its link stands after it (§9).
fn run(
    message: &Message,
    open: &mut Option<Open>,
    allow: &Allow,
    info: &Mutex<Info>,
    recorder: &mut Recorder,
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
        close_session(open, None, info, recorder);
    }
    let place = format!("{}:{}", message.host, message.port);
    {
        let mut shown = lock(info);
        shown.place = format!("{place} slot {}", message.slot);
        shown.tag.clone_from(&message.tag);
    }
    recorder.retarget(place, Some(message.slot));
    let outcome = attempt(message, &target, open, allow, info, recorder, streak);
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
                    .records
                    .extend(recorder.failed(failure, streak.attempts));
            }
            // A failure of the connection ends the session; the controller's answer about a tag
            // does not (§6 item 6).
            let keeps = is_point_failure(failure.cause())
                || matches!(failure.cause(), Cause::RouteFailed | Cause::BadInput);
            drop(shown);
            if !keeps {
                close_session(open, Some(failure), info, recorder);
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
    recorder: &mut Recorder,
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
        let record = recorder.connected(session.handle(), streak.attempts, down_ms);
        let mut shown = lock(info);
        shown.records.extend(record);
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
