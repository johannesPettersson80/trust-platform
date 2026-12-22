//! The program's `Comm.EnipMessage` blocks (specification 50 §6). The runtime finds them through the
//! image's symbol and type tables, as it finds the socket blocks, and runs them after the inputs
//! are read and before the program runs: it starts a message at the rising edge the block's call
//! noted, takes the outcome of the block's thread, and writes the outputs and a read's bytes into
//! each block the program called since the last write. A block's messages run on a thread of its
//! own, so a scan never waits for the network (§6 item 6).

use std::time::Duration;

use rustc_hash::FxHashMap;
use smol_str::SmolStr;
use trust_enip::cause::Cause;
use trust_runtime_core::native::image::{type_kind, Header, Image, TypeRecord};
use trust_runtime_core::sockets::SocketAllowList;
use trust_runtime_services::events::EnipRecord;

use super::client_link::ClientLink;
use super::link_subsystem::{LinkReading, LinkState};
use super::program_access::{Located, ProgramRead, ProgramWrite, Walk};
use super::socket_subsystem::{buffer_at, buffer_variable, count, read, write, Written};
use crate::enip::{Allow, BlockState, Done, Failure, Machine, Message, Outcome, Service, Snapshot};
use crate::value::{EnumValue, Value};

/// The block the runtime runs (§6).
const BLOCK: &str = "Comm.EnipMessage";
/// Most blocks run.
const MAX_BLOCKS: usize = 1_000;
/// The default of `Timeout` (§6).
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(5);
/// The default of `Port` (§6).
const DEFAULT_PORT: u16 = trust_enip::encap::PORT;

/// Where the members of a block that the runtime reads and writes lie, each by its declared name;
/// a member the block's type lacks is none.
#[derive(Debug, Clone, Copy)]
struct Members {
    host: Option<Located>,
    port: Option<Located>,
    slot: Option<Located>,
    service: Option<Located>,
    tag: Option<Located>,
    elements: Option<Located>,
    timeout: Option<Located>,
    data: Option<Located>,
    busy: Option<Located>,
    done: Option<Located>,
    error: Option<Located>,
    error_id: Option<Located>,
    last_error: Option<Located>,
    status: Option<Located>,
    ext_status: Option<Located>,
    received: Option<Located>,
    data_type: Option<Located>,
    state: Option<Located>,
    calls: Option<Located>,
    starts: Option<Located>,
}

impl Members {
    /// The members of the block at `at`, compared without case.
    fn of<P: ProgramRead + ?Sized>(program: &P, at: &Located) -> Self {
        let member = |name: &str| program.member(at, name);
        Self {
            host: member("Host"),
            port: member("Port"),
            slot: member("Slot"),
            service: member("Service"),
            tag: member("Tag"),
            elements: member("Elements"),
            timeout: member("Timeout"),
            data: member("Data"),
            busy: member("Busy"),
            done: member("Done"),
            error: member("Error"),
            error_id: member("ErrorID"),
            last_error: member("LastError"),
            status: member("Status"),
            ext_status: member("ExtStatus"),
            received: member("Received"),
            data_type: member("DataType"),
            state: member("State"),
            calls: member("Calls"),
            starts: member("Starts"),
        }
    }

    /// The outputs the runtime writes, each by its declared name (§6 item 2).
    fn outputs(&self) -> [(&'static str, Option<Located>); 10] {
        [
            ("Busy", self.busy),
            ("Done", self.done),
            ("Error", self.error),
            ("ErrorID", self.error_id),
            ("LastError", self.last_error),
            ("Status", self.status),
            ("ExtStatus", self.ext_status),
            ("Received", self.received),
            ("DataType", self.data_type),
            ("State", self.state),
        ]
    }
}

/// A `Comm.EnipMessage` of the program: where its members lie in the program it was found in, and
/// its messages.
struct Block {
    path: SmolStr,
    members: Members,
    /// The enumerations its `State` and its `ErrorID` are of, which a written value names.
    state_type: Option<SmolStr>,
    error_type: Option<SmolStr>,
    machine: Machine,
    /// The block's `Calls` when the runtime last wrote its outputs: a different count is a call
    /// since (§6 item 2).
    last_calls: u32,
    /// The block's `Starts` when the runtime last looked: a different count is a rising edge of
    /// `Execute` that the call noted (§6 item 1).
    last_starts: u32,
    /// What the message came to, which waits for the program's next call.
    outcome: Option<Outcome>,
}

/// The program's `Comm.EnipMessage` blocks.
#[derive(Default)]
pub(super) struct EnipMessageSubsystem {
    /// `[runtime.sockets]` (§3 item 2).
    allow: Allow,
    /// The program the blocks were found in, by its image's header, and whether its types hold the
    /// block at all.
    program: Option<(Header, bool)>,
    blocks: Vec<Block>,
    /// What the blocks' links recorded since the runtime last took it.
    records: Vec<EnipRecord>,
    /// What the runtime wrote into the blocks since it last took it, for a cycle trace (§10).
    written: Vec<Written>,
}

impl EnipMessageSubsystem {
    /// Takes `allow` for the messages that follow (§3 item 2).
    pub(super) fn set_allow_list(&self, allow: SocketAllowList) {
        self.allow.set(allow);
    }

    /// Closes every session and forgets the blocks: the resource stopped or restarted, and a
    /// block connects anew once the program calls it again (§6 item 6).
    pub(super) fn reset(&mut self) {
        for mut block in self.blocks.drain(..) {
            block.machine.close();
            self.records.extend(block.machine.take_records());
        }
        self.program = None;
    }

    /// Notes an online change: the blocks are found again in the changed program before its first
    /// scan, even one whose image is the same.
    pub(super) fn program_changed(&mut self) {
        self.program = None;
    }

    /// Runs the program's blocks after the inputs are read and before the program runs. A
    /// program without the block is skipped. With `record`, what it writes into the blocks is kept
    /// for [`Self::take_written`] (§10).
    pub(super) fn apply(&mut self, program: &mut dyn ProgramWrite, record: bool) {
        if !self.find_blocks(&*program) {
            return;
        }
        for block in &mut self.blocks {
            block.run(program, record.then_some(&mut self.written));
            self.records.extend(block.machine.take_records());
        }
    }

    /// What the runtime wrote into the blocks since the last call, oldest first: for each block,
    /// the bytes it put into `Data`, then each output whose value it changed (§10).
    pub(super) fn take_written(&mut self) -> Vec<Written> {
        std::mem::take(&mut self.written)
    }

    /// Replaces the thread of every block with a stand-in that holds its message and answers none
    /// until the sender it gives is dropped, for a test of §7 item 4.
    #[cfg(test)]
    pub(super) fn hold_workers(&mut self) -> Vec<std::sync::mpsc::Sender<()>> {
        self.blocks
            .iter_mut()
            .map(|block| block.machine.hold_worker())
            .collect()
    }

    /// Whether the thread of every block has ended, which a test of §7 item 4 waits for.
    #[cfg(test)]
    pub(super) fn workers_ended(&self) -> bool {
        self.blocks.iter().all(|block| block.machine.worker_ended())
    }

    /// What the blocks' links recorded since the last call, oldest first, for the event store.
    pub(super) fn take_records(&mut self) -> Vec<EnipRecord> {
        std::mem::take(&mut self.records)
    }

    /// The blocks' links as `Comm.Link` shows them (§9), in the program's order.
    pub(super) fn readings(&self) -> Vec<LinkReading> {
        self.blocks.iter().map(Block::reading).collect()
    }

    /// Each message block has its own link, even while it has no destination yet.
    pub(super) fn fleet_links(&self) -> impl Iterator<Item = ClientLink> + '_ {
        self.blocks.iter().map(|block| {
            let (address, snapshot) = block.machine.fleet_snapshot();
            let cause = Some((snapshot.cause.name(), snapshot.cause.check()));
            ClientLink::of_block(address, block.reading_of(snapshot), cause)
        })
    }

    /// Finds the program's blocks in a program other than the one they were found in: at the
    /// start, and after an online change, whose places are that program's alone. A block found at
    /// the same path keeps its session, and the session of a block that is gone closes (§6 item
    /// 6). False for a program whose types do not hold the block.
    fn find_blocks<P: ProgramRead + ?Sized>(&mut self, program: &P) -> bool {
        let image = program.program_image();
        let header = *image.header();
        if let Some((found_in, declares)) = self.program
            && found_in == header
        {
            return declares;
        }
        let declares = declares_block(&image);
        self.program = Some((header, declares));
        let mut previous: FxHashMap<SmolStr, Block> = std::mem::take(&mut self.blocks)
            .into_iter()
            .map(|block| (block.path.clone(), block))
            .collect();
        if declares {
            for (path, at) in blocks_of(program) {
                let kept = previous.remove(&path);
                self.blocks
                    .push(Block::new(program, path, &at, kept, &self.allow));
            }
        }
        let mut gone: Vec<Block> = previous.into_values().collect();
        gone.sort_by(|one, other| one.path.cmp(&other.path));
        for mut block in gone {
            block.machine.close();
            self.records.extend(block.machine.take_records());
        }
        declares
    }
}

impl Block {
    /// The block at `at`, named `path`, keeping the messages and the counts of `kept`, the block
    /// found at that path in the program before an online change.
    fn new<P: ProgramRead + ?Sized>(
        program: &P,
        path: SmolStr,
        at: &Located,
        kept: Option<Block>,
        allow: &Allow,
    ) -> Self {
        let members = Members::of(program, at);
        let type_of =
            |member: Option<Located>| match member.and_then(|at| program.read_at(&at).ok()) {
                Some(Value::Enum(value)) => Some(value.type_name().clone()),
                _ => None,
            };
        let (machine, outcome) = match kept {
            Some(block) => (block.machine, block.outcome),
            None => (
                Machine::new(format!("enip_msg:{path}"), allow.clone()),
                None,
            ),
        };
        Self {
            state_type: type_of(members.state),
            error_type: type_of(members.error_id),
            last_calls: count(program, members.calls),
            last_starts: count(program, members.starts),
            path,
            members,
            machine,
            outcome,
        }
    }

    /// One scan of the block (§6): a message the call started, the outcome of the thread, and the
    /// write, when the program called the block since the last. `written`, when given, takes what
    /// the runtime wrote: the bytes into `Data`, then each output whose value changed (§10).
    fn run(&mut self, program: &mut dyn ProgramWrite, mut written: Option<&mut Vec<Written>>) {
        let before = written
            .is_some()
            .then(|| self.members.outputs().map(|(_, at)| read(&*program, at)));
        let starts = count(&*program, self.members.starts);
        if starts != self.last_starts {
            self.last_starts = starts;
            // An edge while the block is busy is ignored (§6 item 1).
            if !self.machine.busy() && self.outcome.is_none() {
                self.start(program);
            }
        }
        if self.outcome.is_none() {
            self.outcome = self.machine.poll();
        }
        let calls = count(&*program, self.members.calls);
        if calls != self.last_calls {
            self.last_calls = calls;
            self.deliver(program, written.as_deref_mut());
        }
        if let (Some(written), Some(before)) = (written, before) {
            for ((name, at), old) in self.members.outputs().into_iter().zip(before) {
                if read(&*program, at) != old {
                    let path = format!("{}.{name}", self.path);
                    written.push(Written::Output(SmolStr::new(path)));
                }
            }
        }
    }

    /// Takes the inputs as they are now and starts the message; a message that cannot start has
    /// its failure as its outcome (§6 items 1 and 5).
    fn start(&mut self, program: &mut dyn ProgramWrite) {
        let members = self.members;
        write(program, members.error, Value::Bool(false));
        if let Some(type_name) = &self.error_type {
            write(
                program,
                members.error_id,
                enumerated(type_name, Cause::None),
            );
        }
        let failed = |failure| -> Option<Outcome> { Some(Err(failure)) };
        let service = match read(&*program, members.service) {
            Some(Value::Enum(value)) => match value.numeric_value() {
                0 => Service::ReadTag,
                1 => Service::WriteTag,
                _ => {
                    self.outcome = failed(Failure::bad_input("Service is not ReadTag or WriteTag"));
                    return;
                }
            },
            _ => Service::ReadTag,
        };
        let data = match buffer_at(&*program, members.data) {
            Ok(buffer) => buffer,
            Err(why) => {
                self.outcome = failed(Failure::no_buffer(why.why()));
                return;
            }
        };
        let mut bytes = Vec::new();
        if service == Service::WriteTag {
            bytes = vec![0u8; data.len];
            if !program.read_bytes(data.area, data.offset, &mut bytes) {
                self.outcome = failed(Failure::no_buffer(
                    trust_runtime_core::sockets::buffer::OutOfReach::OutsideArea.why(),
                ));
                return;
            }
        }
        let text = |at| match read(&*program, at) {
            Some(Value::String(text)) => text.trim().to_string(),
            _ => String::new(),
        };
        let message = Message {
            host: text(members.host),
            port: match read(&*program, members.port) {
                Some(Value::UInt(port)) => port,
                _ => DEFAULT_PORT,
            },
            slot: match read(&*program, members.slot) {
                Some(Value::USInt(slot)) => slot,
                _ => 0,
            },
            service,
            tag: text(members.tag),
            elements: match read(&*program, members.elements) {
                Some(Value::UInt(elements)) => elements,
                _ => 0,
            },
            timeout: match read(&*program, members.timeout) {
                Some(Value::Time(time)) => {
                    u64::try_from(time.as_nanos()).map_or(Duration::ZERO, Duration::from_nanos)
                }
                _ => DEFAULT_TIMEOUT,
            },
            data: bytes,
        };
        if let Err(failure) = self.machine.start(message) {
            self.outcome = failed(failure);
        }
    }

    /// Writes the block's outputs, and a read's bytes into `Data`, as the program's call finds
    /// them (§6 item 2): `Done` is TRUE for this write only, when the message just succeeded.
    /// `written`, when given, takes the bytes, by the variable that `Data` names (§10).
    fn deliver(&mut self, program: &mut dyn ProgramWrite, written: Option<&mut Vec<Written>>) {
        let members = self.members;
        let outcome = self.outcome.take().map(|outcome| match outcome {
            Ok(done) => put_bytes(program, members, done, written),
            Err(failure) => Err(failure),
        });
        let busy = outcome.is_none() && self.machine.busy();
        write(program, members.busy, Value::Bool(busy));
        write(
            program,
            members.done,
            Value::Bool(matches!(outcome, Some(Ok(_)))),
        );
        match &outcome {
            Some(Ok((done, received))) => {
                write(program, members.status, Value::USInt(0));
                write(program, members.ext_status, Value::UInt(0));
                write(program, members.received, Value::UDInt(*received));
                write(program, members.data_type, Value::UInt(done.data_type));
            }
            Some(Err(failure)) => {
                write(program, members.error, Value::Bool(true));
                if let Some(type_name) = &self.error_type {
                    write(
                        program,
                        members.error_id,
                        enumerated(type_name, failure.cause()),
                    );
                }
                write(
                    program,
                    members.last_error,
                    Value::String(SmolStr::new(failure.text())),
                );
                write(program, members.status, Value::USInt(failure.status()));
                write(
                    program,
                    members.ext_status,
                    Value::UInt(failure.ext_status()),
                );
                write(program, members.received, Value::UDInt(0));
                write(program, members.data_type, Value::UInt(0));
            }
            None => {}
        }
        if let Some(type_name) = &self.state_type {
            let (name, value) = state_of(self.machine.snapshot().state);
            write(
                program,
                members.state,
                enumerated_value(type_name, name, value),
            );
        }
    }

    /// Its link as `Comm.Link` shows it (§9).
    fn reading(&self) -> LinkReading {
        self.reading_of(self.machine.snapshot())
    }

    fn reading_of(&self, snapshot: Snapshot) -> LinkReading {
        let Snapshot {
            state,
            last_error,
            detail,
            ..
        } = snapshot;
        let state = match state {
            BlockState::Unknown => LinkState::Unknown,
            BlockState::Connecting => LinkState::Connecting,
            BlockState::Connected => LinkState::Connected,
            BlockState::Failed => LinkState::Failed,
            BlockState::Disabled => LinkState::Disabled,
        };
        LinkReading {
            name: SmolStr::new(format!("enip_msg:{}", self.path)),
            state,
            error: Some(last_error).filter(|text| !text.is_empty()),
            response_ms: 0,
            detail: Some(detail).filter(|text| !text.is_empty()),
        }
    }
}

/// Puts a read's bytes into `Data` (§6 item 3): none when `Data` holds fewer bytes than came, which
/// fails the message with `NoRoom`, nor when it is out of reach (`NoBuffer`). The bytes put, as
/// the number `Received` gives. `written`, when given, takes them as a write of part of the
/// variable that `Data` names, from its first element (§10).
fn put_bytes(
    program: &mut dyn ProgramWrite,
    members: Members,
    done: Done,
    written: Option<&mut Vec<Written>>,
) -> Result<(Done, u32), Failure> {
    if done.bytes.is_empty() {
        return Ok((done, 0));
    }
    let buffer = buffer_at(&*program, members.data).map_err(|why| Failure::no_buffer(why.why()))?;
    if done.bytes.len() > buffer.len {
        return Err(Failure::reply_too_large(buffer.len, done.bytes.len()));
    }
    if !program.write_bytes(buffer.area, buffer.offset, &done.bytes) {
        return Err(Failure::no_buffer(
            trust_runtime_core::sockets::buffer::OutOfReach::OutsideArea.why(),
        ));
    }
    // A checked reference names the whole of a declared array of bytes, as truST's pointers are
    // typed and have no arithmetic (specification 02 §4.2), so its variable is found.
    if let Some(written) = written
        && let Some((path, type_name)) = buffer_variable(&*program, buffer)
    {
        written.push(Written::Bytes {
            path,
            type_name,
            bytes: done.bytes.clone(),
        });
    }
    let received = u32::try_from(done.bytes.len()).unwrap_or(u32::MAX);
    Ok((done, received))
}

/// A link state's name and value in `Comm.LinkState` (specification 42 §3).
fn state_of(state: BlockState) -> (&'static str, i64) {
    match state {
        BlockState::Unknown => ("Unknown", 0),
        BlockState::Connecting => ("Connecting", 1),
        BlockState::Connected => ("Connected", 2),
        BlockState::Failed => ("Failed", 4),
        BlockState::Disabled => ("Disabled", 5),
    }
}

/// The value of `Comm.EnipError` that `cause` is, of the enumeration `type_name`.
fn enumerated(type_name: &SmolStr, cause: Cause) -> Value {
    enumerated_value(type_name, cause.name(), cause.value())
}

/// The value `name`, `value` of the enumeration `type_name`.
fn enumerated_value(type_name: &SmolStr, name: &str, value: i64) -> Value {
    Value::Enum(Box::new(EnumValue::from_canonical_parts(
        type_name.clone(),
        SmolStr::new(name),
        value,
    )))
}

/// Whether the program's types hold the block: a program without the Comm library is not
/// searched.
fn declares_block(image: &Image<'_>) -> bool {
    image.table::<TypeRecord>().is_ok_and(|types| {
        types.iter().any(|record| {
            record.kind == type_kind::FUNCTION_BLOCK
                && image
                    .string(record.name)
                    .is_some_and(|name| name.eq_ignore_ascii_case(BLOCK))
        })
    })
}

/// Every instance of the block or of a block derived from it, at any depth of the program, with
/// its path, in declaration order, at most [`MAX_BLOCKS`]; a block's own members are not searched.
fn blocks_of<P: ProgramRead + ?Sized>(program: &P) -> Vec<(SmolStr, Located)> {
    let mut found = Vec::new();
    program.instances(&mut |path, at| {
        if !program.is_a(&at, BLOCK) {
            return Walk::Descend;
        }
        found.push((SmolStr::new(path), at));
        if found.len() >= MAX_BLOCKS {
            Walk::Stop
        } else {
            Walk::Skip
        }
    });
    found
}

#[cfg(test)]
mod tests;
