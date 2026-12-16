//! The program's `Comm.S7Get` and `Comm.S7Put` blocks (specification 51 §6). The runtime finds them
//! through the image's symbol and type tables, as it finds the socket blocks, and before each scan
//! takes the request that a block's calls noted: it checks the request as §6 item 3 says, hands it
//! to its connection's worker, and when the worker has ended it writes the block's outputs, and a
//! get's bytes into `Data`. The scan never waits for the network.

use std::sync::Arc;

use rustc_hash::FxHashMap;
use smol_str::SmolStr;
use trust_runtime_core::native::image::{type_kind, Header, Image, TypeRecord};
use trust_runtime_core::native::memory::Place;
use trust_runtime_core::sockets::buffer::{self, Buffer, OutOfReach, IN_OUT_SIZE};
use trust_s7::address::{Address, Invalid, Width};
use trust_s7::Cause;

use super::program_access::{Located, ProgramRead, ProgramWrite, Walk};
use super::socket_subsystem::{buffer_variable, Written};
use crate::s7::{Failure, Order, Outcome, Shared};
use crate::value::{EnumValue, Value};

/// The block that reads, §6.
const GET_BLOCK: &str = "Comm.S7Get";
/// The block that writes, §6.
const PUT_BLOCK: &str = "Comm.S7Put";
/// Most blocks run.
const MAX_BLOCKS: usize = 1_000;
/// The most bytes one address range holds (§6 item 3).
const MOST_BYTES: usize = 65_535;

/// The connections that run, by name, as the blocks reach them.
pub(super) type Connections<'a> = [(&'a str, &'a Arc<Shared>)];

/// Where the members of a block that the runtime reads and writes lie, each by its declared name;
/// a member the block's type lacks is none.
#[derive(Debug, Clone, Copy)]
struct Members {
    connection: Option<Located>,
    address: Option<Located>,
    length: Option<Located>,
    data: Option<Located>,
    busy: Option<Located>,
    done: Option<Located>,
    error: Option<Located>,
    error_id: Option<Located>,
    last_error: Option<Located>,
    received: Option<Located>,
    calls: Option<Located>,
    requests: Option<Located>,
}

impl Members {
    /// The members of the block at `at`, compared without case.
    fn of<P: ProgramRead + ?Sized>(program: &P, at: &Located) -> Self {
        let member = |name: &str| program.member(at, name);
        Self {
            connection: member("Connection"),
            address: member("Address"),
            length: member("Length"),
            data: member("Data"),
            busy: member("Busy"),
            done: member("Done"),
            error: member("Error"),
            error_id: member("ErrorID"),
            last_error: member("LastError"),
            received: member("Received"),
            calls: member("Calls"),
            requests: member("Requests"),
        }
    }

    /// The outputs the runtime writes, each by its declared name, in the order that a cycle trace
    /// keeps them (§12 item 1).
    fn outputs(&self) -> [(&'static str, Option<Located>); 6] {
        [
            ("Busy", self.busy),
            ("Done", self.done),
            ("Error", self.error),
            ("ErrorID", self.error_id),
            ("LastError", self.last_error),
            ("Received", self.received),
        ]
    }
}

/// Where a block's request is (§6 items 4 and 5).
#[derive(Debug, Clone, PartialEq, Eq)]
enum Phase {
    /// No request.
    Idle,
    /// The request is the number `id` of `connection`'s worker.
    Running { connection: SmolStr, id: u64 },
    /// The request ended and `Done` or `Error` shows, until the program has called the block: its
    /// count of calls was `calls` when they were written.
    Showing { calls: u32 },
}

/// A `Comm.S7Get` or `Comm.S7Put` of the program.
struct Block {
    path: SmolStr,
    /// Whether it is a put.
    puts: bool,
    members: Members,
    /// The enumeration its `ErrorID` is of, which a written cause names.
    error_type: Option<SmolStr>,
    /// The block's count of requests when the runtime last looked: a change is a request. None
    /// before the runtime has seen the block, and after the program stopped, when the counts are
    /// taken as they are.
    requests_seen: Option<u32>,
    phase: Phase,
}

/// What a block asks for, checked (§6 item 3).
struct Asked {
    connection: Arc<Shared>,
    name: SmolStr,
    address: Address,
    order: Order,
}

/// The blocks of the program.
#[derive(Default)]
pub(super) struct S7Blocks {
    /// The program the blocks were found in, and whether it declares either block.
    program: Option<(Header, bool)>,
    blocks: Vec<Block>,
    /// What the runtime wrote into the blocks since it last took it, for a cycle trace (§12).
    written: Vec<Written>,
}

impl S7Blocks {
    /// Before a scan, after the inputs: takes each block's new request, hands it to its
    /// connection in `connections`, and writes the outputs of the requests that ended (§6 items 2
    /// to 5). With `record`, what it writes into the blocks is kept for [`Self::take_written`]
    /// (§12).
    pub(super) fn apply(
        &mut self,
        program: &mut dyn ProgramWrite,
        connections: &Connections<'_>,
        record: bool,
    ) {
        if !self.find_blocks(&*program, connections) {
            return;
        }
        for block in &mut self.blocks {
            block.apply(program, connections, record.then_some(&mut self.written));
        }
    }

    /// What the runtime wrote into the blocks since the last call, oldest first: for each block,
    /// the bytes it put into `Data`, then each output whose value it changed (§12 items 1 and 2).
    pub(super) fn take_written(&mut self) -> Vec<Written> {
        std::mem::take(&mut self.written)
    }

    /// The program stops: the requests are forgotten, as the connections close (§6 item 8). A
    /// block that shows `Busy` is shown idle at the next scan.
    pub(super) fn forget(&mut self) {
        for block in &mut self.blocks {
            block.phase = Phase::Idle;
            block.requests_seen = None;
        }
    }

    /// Finds the blocks of the program when it is not the one they were found in. A block found
    /// again at its path, after an online change, keeps its request; a block that is gone leaves
    /// its request, which its connection forgets.
    fn find_blocks<P: ProgramRead + ?Sized>(
        &mut self,
        program: &P,
        connections: &Connections<'_>,
    ) -> bool {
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
            for (path, at, puts) in blocks_of(program) {
                let kept = previous.remove(&path).filter(|block| block.puts == puts);
                self.blocks.push(Block::new(program, path, &at, puts, kept));
            }
        }
        for gone in previous.into_values() {
            gone.leave(connections);
        }
        declares
    }
}

impl Block {
    /// The block at `at`, named `path`, a put when `puts`, keeping the request of `kept`, the block
    /// of the same kind found at that path in the program before an online change.
    fn new<P: ProgramRead + ?Sized>(
        program: &P,
        path: SmolStr,
        at: &Located,
        puts: bool,
        kept: Option<Self>,
    ) -> Self {
        let members = Members::of(program, at);
        let error_type = match members
            .error_id
            .and_then(|member| program.read_at(&member).ok())
        {
            Some(Value::Enum(value)) => Some(value.type_name().clone()),
            _ => None,
        };
        // The counts of the new program are the baseline: a request that the old one noted and the
        // runtime had not taken is forgotten with it.
        let (requests_seen, phase) = match kept {
            Some(block) => (Some(count(program, members.requests)), block.phase),
            None => (None, Phase::Idle),
        };
        Self {
            path,
            puts,
            members,
            error_type,
            requests_seen,
            phase,
        }
    }

    /// The block is gone from the program: the request it had running is forgotten.
    fn leave(&self, connections: &Connections<'_>) {
        if let Phase::Running { connection, id } = &self.phase
            && let Some((_, shared)) = connections
                .iter()
                .find(|(name, _)| *name == connection.as_str())
        {
            shared.lock().blocks.forget(*id);
        }
    }

    /// One scan of the block (see [`Self::scan`]). `written`, when given, takes what the runtime
    /// wrote: the bytes into `Data`, then each output whose value changed (§12 items 1 and 2).
    fn apply(
        &mut self,
        program: &mut dyn ProgramWrite,
        connections: &Connections<'_>,
        mut written: Option<&mut Vec<Written>>,
    ) {
        let before = written
            .is_some()
            .then(|| self.members.outputs().map(|(_, at)| read(&*program, at)));
        self.scan(program, connections, written.as_deref_mut());
        if let (Some(written), Some(before)) = (written, before) {
            for ((name, at), old) in self.members.outputs().into_iter().zip(before) {
                if read(&*program, at) != old {
                    let path = format!("{}.{name}", self.path);
                    written.push(Written::Output(SmolStr::new(path)));
                }
            }
        }
    }

    /// One scan of the block: the answer that shows is cleared once the program has called the
    /// block, a request that ended is shown, and a request that the calls noted is taken.
    fn scan(
        &mut self,
        program: &mut dyn ProgramWrite,
        connections: &Connections<'_>,
        mut written: Option<&mut Vec<Written>>,
    ) {
        let calls = count(&*program, self.members.calls);
        let requests = count(&*program, self.members.requests);
        let Some(seen) = self.requests_seen else {
            // The first sight of the block, or the first after the program stopped: its counts are
            // the baseline, and one that shows `Busy` has lost its request (§6 item 8).
            self.requests_seen = Some(requests);
            if matches!(read(&*program, self.members.busy), Some(Value::Bool(true))) {
                write(program, self.members.busy, Value::Bool(false));
            }
            return;
        };
        if let Phase::Showing { calls: shown } = self.phase
            && calls != shown
        {
            write(program, self.members.done, Value::Bool(false));
            write(program, self.members.error, Value::Bool(false));
            self.phase = Phase::Idle;
        }
        if let Phase::Running { connection, id } = self.phase.clone() {
            self.take_outcome(
                program,
                connections,
                &connection,
                id,
                calls,
                written.as_deref_mut(),
            );
        }
        if requests != seen {
            self.requests_seen = Some(requests);
            // The body starts a request only while `Busy` is FALSE, so an edge that comes while
            // one runs is the program's own doing and starts nothing (§6 item 1).
            if !matches!(self.phase, Phase::Running { .. }) {
                self.start(program, connections, calls, written);
            }
        }
    }

    /// Takes the outcome of the request `id` of `connection`, when it ended, and shows it.
    fn take_outcome(
        &mut self,
        program: &mut dyn ProgramWrite,
        connections: &Connections<'_>,
        connection: &str,
        id: u64,
        calls: u32,
        written: Option<&mut Vec<Written>>,
    ) {
        let Some((_, shared)) = connections.iter().find(|(name, _)| *name == connection) else {
            // The connection is gone: nothing will answer.
            self.phase = Phase::Idle;
            write(program, self.members.busy, Value::Bool(false));
            return;
        };
        let outcome = shared.lock().blocks.outcome(id);
        if let Some(outcome) = outcome {
            self.show(program, outcome, calls, written);
        }
    }

    /// Takes the request that the block's calls noted: refused at once, with its cause, or handed
    /// to the connection's worker (§6 items 2 and 3).
    fn start(
        &mut self,
        program: &mut dyn ProgramWrite,
        connections: &Connections<'_>,
        calls: u32,
        written: Option<&mut Vec<Written>>,
    ) {
        match self.asked(&*program, connections) {
            Ok(Asked {
                connection,
                name,
                address,
                order,
            }) => {
                let id = connection.lock().blocks.add(&self.path, address, order);
                connection.notify();
                self.phase = Phase::Running {
                    connection: name,
                    id,
                };
            }
            Err(failure) => self.show(program, Err(failure), calls, written),
        }
    }

    /// What the block's inputs ask for, checked in the order of §6 item 3: the connection, the
    /// address, the length and `Data`. A put's bytes are copied now, so that the program may change
    /// `Data` while the request runs (§6 item 2).
    fn asked<P: ProgramRead + ?Sized>(
        &self,
        program: &P,
        connections: &Connections<'_>,
    ) -> Result<Asked, Failure> {
        let text = |member: Option<Located>| match read(program, member) {
            Some(Value::String(text)) => text.trim().to_string(),
            _ => String::new(),
        };
        let name = text(self.members.connection);
        let Some((_, connection)) = connections.iter().find(|(known, _)| *known == name) else {
            return Err(Failure::new(
                Cause::UnknownConnection,
                &format!("no S7 connection '{name}' in s7.toml"),
            ));
        };
        let spelled = text(self.members.address);
        let address: Address = spelled.parse().map_err(|why: Invalid| {
            Failure::new(
                Cause::BadAddress,
                &format!("address '{spelled}': {why}, for example DB10.DBB0"),
            )
        })?;
        let length = match read(program, self.members.length) {
            Some(Value::UDInt(length)) => usize::try_from(length).unwrap_or(usize::MAX),
            _ => 0,
        };
        let bit = matches!(address.width, Width::Bit(_));
        if length == 0 {
            return Err(bad_length("Length 0 moves no byte"));
        }
        if bit && length != 1 {
            return Err(bad_length("a bit address moves Length 1"));
        }
        if length > MOST_BYTES {
            return Err(bad_length(&format!(
                "Length {length} exceeds 65,535, the most bytes of one address range"
            )));
        }
        let data = buffer_at(program, self.members.data).map_err(|why| no_data(why.why()))?;
        if length > data.len {
            return Err(bad_length(&format!(
                "Length {length} exceeds Data ({} bytes)",
                data.len
            )));
        }
        let order = if self.puts {
            let mut bytes = vec![0; length];
            if !program.read_bytes(data.area, data.offset, &mut bytes) {
                return Err(no_data(OutOfReach::OutsideArea.why()));
            }
            if bit {
                // A bit moves as one byte, 0 or 1 (§6 item 6).
                bytes = vec![u8::from(bytes[0] != 0)];
            }
            Order::Put(bytes)
        } else {
            Order::Get(u16::try_from(length).unwrap_or(u16::MAX))
        };
        Ok(Asked {
            connection: Arc::clone(connection),
            name: SmolStr::new(&name),
            address,
            order,
        })
    }

    /// Shows how the request ended (§6 item 5): `Busy` is FALSE, and `Done` is TRUE, with a get's
    /// bytes in `Data` and their number in `Received`; or `Error` is TRUE with the cause and its
    /// words. They show until the program has called the block, whose count of calls is `calls`.
    /// `written`, when given, takes a get's bytes, by the variable that `Data` names (§12 item 2).
    fn show(
        &mut self,
        program: &mut dyn ProgramWrite,
        outcome: Outcome,
        calls: u32,
        written: Option<&mut Vec<Written>>,
    ) {
        let outcome = match outcome {
            Ok(bytes) if !self.puts => self.deliver(program, &bytes, written),
            Ok(_) => Ok(()),
            Err(failure) => Err(failure),
        };
        let members = self.members;
        write(program, members.busy, Value::Bool(false));
        write(program, members.done, Value::Bool(outcome.is_ok()));
        write(program, members.error, Value::Bool(outcome.is_err()));
        let cause = outcome.as_ref().err().map_or(Cause::None, Failure::cause);
        if let Some(type_name) = &self.error_type {
            write(
                program,
                members.error_id,
                Value::Enum(Box::new(EnumValue::from_canonical_parts(
                    type_name.clone(),
                    SmolStr::new(cause.name()),
                    cause.value(),
                ))),
            );
        }
        if let Err(failure) = &outcome {
            write(
                program,
                members.last_error,
                Value::String(SmolStr::new(failure.text())),
            );
        }
        self.phase = Phase::Showing { calls };
    }

    /// Writes a get's `bytes` into `Data`, from its first element, and their number into
    /// `Received`; `Data` out of reach, or shorter than the bytes now, fails the request. `written`,
    /// when given, takes the bytes as a write of part of the variable that `Data` names, from its
    /// first element (§12 item 2).
    fn deliver(
        &self,
        program: &mut dyn ProgramWrite,
        bytes: &[u8],
        written: Option<&mut Vec<Written>>,
    ) -> Result<(), Failure> {
        let data = buffer_at(&*program, self.members.data).map_err(|why| no_data(why.why()))?;
        if bytes.len() > data.len {
            return Err(bad_length(&format!(
                "Length {} exceeds Data ({} bytes)",
                bytes.len(),
                data.len
            )));
        }
        if !program.write_bytes(data.area, data.offset, bytes) {
            return Err(no_data(OutOfReach::OutsideArea.why()));
        }
        // A checked reference names the whole of a declared array of bytes, as truST's pointers are
        // typed and have no arithmetic (specification 02 §4.2), so its variable is found.
        if let Some(written) = written
            && let Some((path, type_name)) = buffer_variable(&*program, data)
        {
            written.push(Written::Bytes {
                path,
                type_name,
                bytes: bytes.to_vec(),
            });
        }
        let received = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
        write(program, self.members.received, Value::UDInt(received));
        Ok(())
    }
}

/// A failure of `BadLength` that `text` words.
fn bad_length(text: &str) -> Failure {
    Failure::new(Cause::BadLength, text)
}

/// A failure of `NoBuffer`: `Data` is out of reach, for `why` (§6 item 3).
fn no_data(why: &str) -> Failure {
    Failure::new(Cause::NoBuffer, &format!("no Data: {why}"))
}

/// The buffer the in-out member at `member` names, after the checks of a dereference
/// (specification 49 §2 item 5).
fn buffer_at<P: ProgramRead + ?Sized>(
    program: &P,
    member: Option<Located>,
) -> Result<Buffer, OutOfReach> {
    let Some(Located {
        place: Place::Area { area, offset },
        ..
    }) = member
    else {
        return Err(OutOfReach::Null);
    };
    let mut bytes = [0u8; IN_OUT_SIZE];
    let offset = usize::try_from(offset).map_err(|_| OutOfReach::Null)?;
    if !program.read_bytes(area, offset, &mut bytes) {
        return Err(OutOfReach::Null);
    }
    buffer::buffer(&bytes, |found| {
        // The whole extent lies inside the area when its last element does.
        let mut last = [0u8; 1];
        match found.len {
            0 => program.read_bytes(found.area, found.offset, &mut []),
            len => program.read_bytes(found.area, found.offset + (len - 1), &mut last),
        }
    })
}

/// Whether the program's types hold either block: a program without the Comm library is not
/// searched.
fn declares_block(image: &Image<'_>) -> bool {
    image.table::<TypeRecord>().is_ok_and(|types| {
        types.iter().any(|record| {
            record.kind == type_kind::FUNCTION_BLOCK
                && image.string(record.name).is_some_and(|name| {
                    name.eq_ignore_ascii_case(GET_BLOCK) || name.eq_ignore_ascii_case(PUT_BLOCK)
                })
        })
    })
}

/// Every instance of either block or of a block derived from one, at any depth of the program,
/// with its path and whether it is a put, in declaration order, at most [`MAX_BLOCKS`]; a block's
/// own members are not searched.
fn blocks_of<P: ProgramRead + ?Sized>(program: &P) -> Vec<(SmolStr, Located, bool)> {
    let mut found = Vec::new();
    program.instances(&mut |path, at| {
        let puts = program.is_a(&at, PUT_BLOCK);
        if !puts && !program.is_a(&at, GET_BLOCK) {
            return Walk::Descend;
        }
        found.push((SmolStr::new(path), at, puts));
        if found.len() >= MAX_BLOCKS {
            Walk::Stop
        } else {
            Walk::Skip
        }
    });
    found
}

/// The value at the member `at`, when the block has it and it reads.
fn read<P: ProgramRead + ?Sized>(program: &P, at: Option<Located>) -> Option<Value> {
    program.read_at(&at?).ok()
}

/// The count at the member `at`; 0 when it does not read as one.
fn count<P: ProgramRead + ?Sized>(program: &P, at: Option<Located>) -> u32 {
    match read(program, at) {
        Some(Value::UDInt(count)) => count,
        _ => 0,
    }
}

/// Writes a member the block declares through the runtime's checks. A member the runtime refuses
/// keeps its value; the block shows the rest.
fn write(program: &mut dyn ProgramWrite, at: Option<Located>, value: Value) {
    if let Some(at) = at {
        let _ = program.write_at(&at, &value);
    }
}

#[cfg(test)]
mod tests;
