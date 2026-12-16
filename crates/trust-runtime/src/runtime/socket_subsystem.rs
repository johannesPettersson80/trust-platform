//! The program's `Comm.TcpClient` and `Comm.TcpServer` blocks (specification 49 §4, §5). The
//! runtime finds them through the image's symbol and type tables, as it finds `Comm.Link` blocks,
//! and runs them after the inputs are read and before the program runs. It reads what the
//! program's calls left, takes what each connection did and the send requests, and writes the
//! outputs and the received bytes into each block the program called since the last write. It
//! reaches a block's buffers through the references of its in-out members, after the checks of a
//! dereference (§2 item 5). Every connection is a task of one network thread, so a scan never waits
//! for the network (§10 item 1). The servers that give one address and port share one listening
//! task, which hands each client to a block (§5 item 1).
//! A block's rules are the runtime core's, the same on every runtime (§10 item 3), and so are the
//! events its link records, which the runtime takes into its event store (§8 item 2). While a
//! cycle trace records, it notes what it wrote, for the trace to keep (§11).

mod connection;
mod diagnosis;
mod os_errors;
mod tcp_options;
#[cfg(test)]
mod tests;
mod traffic;
mod turn;
mod written;

pub use self::diagnosis::diagnose_link;
pub use self::traffic::{new_traffic, LinkTimes, LinkView, SharedTraffic, TrafficStore};
pub(super) use self::written::{buffer_variable, Written};

use std::sync::Arc;
use std::time::{Duration, Instant};

use rustc_hash::FxHashMap;
use smol_str::SmolStr;
use trust_runtime_core::native::image::{type_kind, Header, Image, TypeRecord};
use trust_runtime_core::native::memory::Place;
use trust_runtime_core::sockets::buffer::{self, Buffer, OutOfReach, IN_OUT_SIZE};
use trust_runtime_core::sockets::cause::{BufferName, Failure, TEXT_LENGTH};
use trust_runtime_core::sockets::client::{
    Carried, Client, Event, Inputs, LinkState, Order, Outputs, Request,
};
use trust_runtime_core::sockets::history::{History, Record};
use trust_runtime_core::sockets::SocketAllowList;

use crate::value::{format_user_value, Duration as PlcTime, EnumValue, Value};

use self::connection::{AllowList, Connection, Last, Listeners, Network, Timing};
use self::traffic::{utc_us, Happened, Kept};
use self::turn::Turn;
use super::program_access::{Located, ProgramRead, ProgramWrite, Walk};

/// The client block the runtime runs (§4).
const CLIENT_BLOCK: &str = "Comm.TcpClient";
/// The server block the runtime runs (§5).
const SERVER_BLOCK: &str = "Comm.TcpServer";
/// Most blocks run.
const MAX_BLOCKS: usize = 1_000;
/// The shortest attempt the runtime makes (§4 item 1).
const SHORTEST_TIMEOUT: Duration = Duration::from_millis(1);
/// The shortest wait between two attempts, so that a block whose attempts fail at once does not
/// try a thousand times a second (§4 item 1).
const SHORTEST_RETRY: Duration = Duration::from_millis(100);
/// The defaults of `Timeout` and `RetryTime`, in milliseconds (§4).
const DEFAULT_MILLIS: i64 = 5_000;
/// How often at most the scans show the blocks' links to the fleet topology while the blocks and
/// their states stay, in milliseconds (specification 11 §6.8.1a, "Program socket blocks"), so that
/// a fast scan does not word every block's `Detail` each time.
const SHOW_PERIOD_MS: u64 = 500;
/// The default of `KeepAlive`, in milliseconds (§4).
const DEFAULT_KEEP_ALIVE_MILLIS: i64 = 30_000;
/// The longest idle time before the first probe, the largest Linux takes (§8 item 6).
const LONGEST_KEEP_ALIVE: Duration = Duration::from_secs(32_767);

/// Where the members of a block that the runtime reads and writes lie, each by its declared name;
/// a member the block's type lacks is none.
#[derive(Debug, Clone, Copy)]
struct Members {
    enable: Option<Located>,
    host: Option<Located>,
    local_host: Option<Located>,
    port: Option<Located>,
    timeout: Option<Located>,
    retry_time: Option<Located>,
    keep_alive: Option<Located>,
    rx_buffer: Option<Located>,
    tx_buffer: Option<Located>,
    connected: Option<Located>,
    client_host: Option<Located>,
    client_port: Option<Located>,
    received: Option<Located>,
    busy: Option<Located>,
    done: Option<Located>,
    error: Option<Located>,
    error_id: Option<Located>,
    last_error: Option<Located>,
    state: Option<Located>,
    calls: Option<Located>,
    send_requests: Option<Located>,
    send_length: Option<Located>,
}

impl Members {
    /// The members of the block at `at`, compared without case.
    fn of<P: ProgramRead + ?Sized>(program: &P, at: &Located) -> Self {
        let member = |name: &str| program.member(at, name);
        Self {
            enable: member("Enable"),
            host: member("Host"),
            local_host: member("LocalHost"),
            port: member("Port"),
            timeout: member("Timeout"),
            retry_time: member("RetryTime"),
            keep_alive: member("KeepAlive"),
            rx_buffer: member("RxBuffer"),
            tx_buffer: member("TxBuffer"),
            connected: member("Connected"),
            client_host: member("ClientHost"),
            client_port: member("ClientPort"),
            received: member("Received"),
            busy: member("Busy"),
            done: member("Done"),
            error: member("Error"),
            error_id: member("ErrorID"),
            last_error: member("LastError"),
            state: member("State"),
            calls: member("Calls"),
            send_requests: member("SendRequests"),
            send_length: member("SendLength"),
        }
    }

    /// The outputs the runtime writes, each by its declared name (§4 item 2, §5).
    fn outputs(&self) -> [(&'static str, Option<Located>); 10] {
        [
            ("Connected", self.connected),
            ("ClientHost", self.client_host),
            ("ClientPort", self.client_port),
            ("Received", self.received),
            ("Busy", self.busy),
            ("Done", self.done),
            ("Error", self.error),
            ("ErrorID", self.error_id),
            ("LastError", self.last_error),
            ("State", self.state),
        ]
    }
}

/// A `Comm.TcpClient` or `Comm.TcpServer` of the program: where its members lie in the program it
/// was found in, its rules' state and its connection.
struct Block {
    path: SmolStr,
    /// Whether it is a server (§5).
    serves: bool,
    members: Members,
    /// The enumerations its `State` and its `ErrorID` are of, which a written value names.
    state_type: Option<SmolStr>,
    error_type: Option<SmolStr>,
    client: Client,
    connection: Option<Connection>,
    /// Its turn on the network, which its connections and diagnoses share (§8 item 4).
    turn: Arc<Turn>,
    /// A server's `LocalHost` and `Port` while it is enabled on them (§5 item 1).
    listens_on: Option<(String, u16)>,
    /// The times its connection was last given.
    times: Option<Times>,
    /// What its link records (§8 item 2).
    history: History,
    /// The variable its `RxBuffer` named when it last received while a trace recorded, by its path
    /// and its type's name, with the buffer's place (§11).
    buffer_named: Option<(Buffer, SmolStr, SmolStr)>,
    /// What its link recorded since the subsystem last took it, for the event store (§8 item 2).
    records: Vec<Record>,
    /// What its traffic is to keep, in order, since the subsystem last gave it to the store (§8
    /// item 3).
    to_keep: Vec<Kept>,
}

/// A block's `Timeout`, `RetryTime` and `KeepAlive` (§4 item 1, §8 item 6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Times {
    timeout: PlcTime,
    retry: PlcTime,
    keep_alive: PlcTime,
}

/// The program's `Comm.TcpClient` and `Comm.TcpServer` blocks and what they may reach.
#[derive(Default)]
pub(super) struct SocketSubsystem {
    /// `[runtime.sockets]` (§3).
    allow: Arc<AllowList>,
    network: Network,
    /// The program the blocks were found in, by its image's header, and whether its types hold the
    /// block at all.
    program: Option<(Header, bool)>,
    blocks: Vec<Block>,
    /// The ports the servers listen on (§5 item 1).
    listeners: Listeners,
    /// Whether the blocks enabled on the servers' ports changed since the ports were last set.
    ports_changed: bool,
    clock: Clock,
    /// What the blocks' links recorded since the runtime last took it.
    records: Vec<Record>,
    /// What the runtime wrote into the blocks while a trace recorded, since it last took it (§11).
    written: Vec<Written>,
    /// The blocks' traffic, which the control requests read (§8 item 3).
    traffic: SharedTraffic,
    /// When the scans last showed the blocks' links to the fleet topology, by the clock.
    shown_at: Option<u64>,
    /// The links and their states that the scans last showed, in the blocks' order: none since
    /// the program stopped, as the topology shows the links stopped.
    shown: Vec<(SmolStr, LinkState)>,
}

/// The clock of the links' events: milliseconds since the subsystem started, which only go
/// forward (§8 item 2).
struct Clock(Instant);

impl Default for Clock {
    fn default() -> Self {
        Self(Instant::now())
    }
}

impl Clock {
    fn now(&self) -> u64 {
        self.at(Instant::now())
    }

    /// `instant` on this clock; 0 before it started.
    fn at(&self, instant: Instant) -> u64 {
        u64::try_from(instant.saturating_duration_since(self.0).as_millis()).unwrap_or(u64::MAX)
    }
}

/// A block's link as `Comm.Link` shows it (specification 42 §3 item 4, specification 49 §9).
pub(super) struct SocketLink {
    /// `tcp:` and the block's instance path.
    pub(super) name: SmolStr,
    pub(super) state: LinkState,
    /// The block's `LastError`.
    pub(super) last_error: String,
    /// The link summed up in words.
    pub(super) detail: String,
}

impl SocketSubsystem {
    /// Takes `allow` for the attempts that follow, those of the open connections' blocks
    /// included (§3).
    pub(super) fn set_allow_list(&self, allow: SocketAllowList) {
        self.allow.set(allow);
    }

    /// Keeps the blocks' traffic in `traffic`, which the control requests read, from now on (§8
    /// item 3).
    pub(super) fn set_traffic(&mut self, traffic: SharedTraffic) {
        self.traffic = traffic;
    }

    /// Notes that the scans are at `cycle`: the scan that runs, or between two scans the next one,
    /// which the pieces of the blocks' traffic take (§8 item 3).
    pub(super) fn set_cycle(&self, cycle: u64) {
        self.network.set_cycle(cycle);
    }

    /// Closes every connection, stops listening and forgets the blocks: the resource stopped or
    /// restarted, and a block connects or listens anew once the program calls it again (§4 item 7,
    /// §5 item 6). Each link's last records wait for [`Self::take_records`] (§8 item 2), and its
    /// traffic, with what its connection did since the last scan, stays (§8 item 3), its link
    /// reading stopped in the fleet topology (specification 11 §6.8.1a, "Program socket blocks"):
    /// its address and latest error as the last scan left them, its counters with what its
    /// connection did since, as its traffic has it (§8 item 7).
    pub(super) fn reset(&mut self) {
        let now = self.clock.now();
        let mut views = Vec::new();
        for mut block in self.blocks.drain(..) {
            let mut view = block.view(&self.clock, now);
            self.records.extend(block.finish(now, &self.traffic));
            view.counts = block.history.counts();
            views.push(view);
        }
        // A stop that finds no block, as a second one does, leaves the links the first one showed.
        if !views.is_empty() {
            self.traffic.show(views);
        }
        self.traffic.stopped();
        self.shown.clear();
        self.listeners.clear();
        self.program = None;
    }

    /// Notes an online change: the blocks are found again in the changed program before its first
    /// scan, even one whose image is the same (§4 item 6).
    pub(super) fn program_changed(&mut self) {
        self.program = None;
    }

    /// Runs the program's blocks after the inputs are read and before the program runs (§4 item
    /// 2), noting what it wrote into them when `record`, while a cycle trace records (§11). A
    /// program without the block is skipped.
    pub(super) fn apply(&mut self, program: &mut dyn ProgramWrite, record: bool) {
        let now = self.clock.now();
        if !self.find_blocks(&*program, now) {
            return;
        }
        let Self {
            allow,
            network,
            blocks,
            listeners,
            ports_changed,
            records,
            written,
            traffic,
            ..
        } = self;
        for block in blocks.iter_mut() {
            *ports_changed |= block.run(
                program,
                allow,
                network,
                now,
                record.then_some(&mut *written),
            );
            // The records whose wait ended now, each at the time of the last event it counts (§8
            // items 2 and 3).
            block.place_records(now);
            records.append(&mut block.records);
            if !block.to_keep.is_empty() {
                traffic.keep(block.history.link(), std::mem::take(&mut block.to_keep));
            }
        }
        if std::mem::take(ports_changed) {
            listeners.set(blocks.iter().filter_map(Block::port));
        }
        listeners.start(network, allow);
        self.show(now);
    }

    /// Shows the blocks' links to the fleet topology at `now` (specification 11 §6.8.1a, "Program
    /// socket blocks"): at once when the blocks or a link's state changed since the last show, and
    /// otherwise at most every [`SHOW_PERIOD_MS`], for the times and counts their `Detail` gives.
    fn show(&mut self, now: u64) {
        let unchanged = self
            .blocks
            .iter()
            .map(|block| (block.history.link(), block.client.state()))
            .eq(self
                .shown
                .iter()
                .map(|(link, state)| (link.as_str(), *state)));
        if unchanged
            && self
                .shown_at
                .is_some_and(|at| now.saturating_sub(at) < SHOW_PERIOD_MS)
        {
            return;
        }
        self.shown_at = Some(now);
        self.shown = self
            .blocks
            .iter()
            .map(|block| (SmolStr::new(block.history.link()), block.client.state()))
            .collect();
        let views = self
            .blocks
            .iter()
            .map(|block| block.view(&self.clock, now))
            .collect();
        self.traffic.show(views);
    }

    /// What the runtime wrote into the blocks in the scans it noted them for, in the order it
    /// wrote them, since the last call (§11).
    pub(super) fn take_written(&mut self) -> Vec<Written> {
        std::mem::take(&mut self.written)
    }

    /// The blocks' links as they are now (§9), in the program's order: none before the program's
    /// first scan, after a stop, or for a block an online change removed.
    pub(super) fn links(&self) -> Vec<SocketLink> {
        let now = self.clock.now();
        self.blocks
            .iter()
            .map(|block| block.link(&self.clock, now))
            .collect()
    }

    /// What the blocks' links recorded since the last call, oldest first, for the event store (§8
    /// item 2).
    pub(super) fn take_records(&mut self) -> Vec<Record> {
        std::mem::take(&mut self.records)
    }

    /// Finds the program's blocks in a program other than the one they were found in: at the
    /// start, and after an online change, whose places are that program's alone. A block found at
    /// the same path keeps its connection, and the connection of a block that is gone closes (§4
    /// item 6), at `now` for its link's last records (§8 item 2); a block that changed from client
    /// to server, or back, is a new block. False for a program whose types hold neither block,
    /// which leaves no port listening.
    fn find_blocks<P: ProgramRead + ?Sized>(&mut self, program: &P, now: u64) -> bool {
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
            for (path, at, serves) in blocks_of(program) {
                let kept = match previous.remove(&path) {
                    Some(mut block) if block.serves != serves => {
                        self.records.extend(block.finish(now, &self.traffic));
                        None
                    }
                    kept => kept,
                };
                self.blocks
                    .push(Block::new(program, path, &at, serves, kept, &self.traffic));
            }
        } else {
            self.listeners.clear();
        }
        self.ports_changed = true;
        let mut gone: Vec<Block> = previous.into_values().collect();
        gone.sort_by(|one, other| one.path.cmp(&other.path));
        for mut block in gone {
            self.records.extend(block.finish(now, &self.traffic));
        }
        // The traffic of a block that is no longer in the program is dropped, after its last
        // pieces were added above (§8 item 3), and so are its link in the topology and its turn.
        let links: FxHashMap<SmolStr, Arc<Turn>> = self
            .blocks
            .iter()
            .map(|block| (SmolStr::new(block.history.link()), Arc::clone(&block.turn)))
            .collect();
        self.traffic.retain(&links);
        declares
    }
}

impl Block {
    /// The block at `at`, named `path`, a server when `serves`, keeping the rules' state, the
    /// connection and the turn of `kept`, the block of the same kind found at that path before an
    /// online change; without it, taking the turn its link has in `traffic` (§8 item 4).
    fn new<P: ProgramRead + ?Sized>(
        program: &P,
        path: SmolStr,
        at: &Located,
        serves: bool,
        kept: Option<Block>,
        traffic: &SharedTraffic,
    ) -> Self {
        let members = Members::of(program, at);
        let type_of =
            |member: Option<Located>| match member.and_then(|at| program.read_at(&at).ok()) {
                Some(Value::Enum(value)) => Some(value.type_name().clone()),
                _ => None,
            };
        let turn = kept.as_ref().map(|kept| Arc::clone(&kept.turn));
        let (client, connection, listens_on, times, history) = match kept {
            Some(block) => {
                let mut client = block.client;
                client.program_changed(count(program, members.calls));
                (
                    client,
                    block.connection,
                    block.listens_on,
                    block.times,
                    block.history,
                )
            }
            None if serves => (
                Client::server(),
                None,
                None,
                None,
                History::new(format!("tcp_server:{path}")),
            ),
            None => (
                Client::default(),
                None,
                None,
                None,
                History::new(format!("tcp:{path}")),
            ),
        };
        // A block found again after the resource restarted takes the turn its link has, which a
        // diagnosis that still runs holds.
        let turn = turn.unwrap_or_else(|| traffic.turn_or_new(history.link()));
        Self {
            path,
            serves,
            state_type: type_of(members.state),
            error_type: type_of(members.error_id),
            members,
            client,
            connection,
            turn,
            listens_on,
            times,
            history,
            buffer_named: None,
            records: Vec::new(),
            to_keep: Vec::new(),
        }
    }

    /// The link's last records as the runtime closes the block's connection at `now`, before it
    /// drops the block (§8 item 2): what the connection did since the last scan, which the close
    /// takes and the link counts (§8 item 7), then the history's last records. The block's traffic
    /// in `traffic` takes them too (§8 item 3).
    fn finish(&mut self, now: u64, traffic: &TrafficStore) -> Vec<Record> {
        let last = self
            .connection
            .take()
            .map_or_else(Last::default, Connection::close);
        self.note_happened(last.happened, now);
        let records = self.history.finish(now, utc_us(), last.carried);
        self.records.extend(records);
        self.place_records(now);
        traffic.keep(self.history.link(), std::mem::take(&mut self.to_keep));
        std::mem::take(&mut self.records)
    }

    /// Notes at `now` what the block's connection did since the scan last took it, in the order it
    /// happened: its link notes each event and each client its port turned away at its time, and
    /// the traffic keeps each piece of bytes, which the link counts (§5 item 1, §8 items 2, 3 and
    /// 7). The events, for the block's rules.
    fn note_happened(&mut self, happened: Vec<Happened>, now: u64) -> Vec<Event> {
        let mut events = Vec::new();
        for item in happened {
            match item {
                Happened::Event(event, time_us) => {
                    self.history.note(&event, now, time_us);
                    self.place_records(now);
                    events.push(event);
                }
                Happened::TurnedAway(ends, time_us) => {
                    self.history.turned_away(ends, now, time_us);
                    self.place_records(now);
                }
                Happened::Bytes(bytes, time_us) => {
                    self.history
                        .piece(bytes.direction, bytes.data.len(), time_us);
                    self.to_keep.push(Kept::Bytes(bytes, time_us));
                }
            }
        }
        events
    }

    /// Takes what the link recorded by `now` into the block's records, and the events that its
    /// traffic keeps into the traffic, each at the time the connection did it (§8 items 2 and 3).
    fn place_records(&mut self, now: u64) {
        self.records.extend(self.history.take(now));
        for (record, time_us) in self.history.take_traffic(now) {
            self.to_keep.push(Kept::Event(record, time_us));
        }
    }

    /// Its link at `now` on `clock` (§9).
    fn link(&self, clock: &Clock, now: u64) -> SocketLink {
        let connection = self.connection.as_ref();
        let carried = connection.map_or_else(Carried::default, Connection::carried);
        let next = connection
            .and_then(Connection::next_attempt)
            .map(|at| clock.at(at));
        let state = self.client.state();
        SocketLink {
            name: SmolStr::new(self.history.link()),
            state,
            last_error: self.client.last_error().to_string(),
            detail: self.history.detail(state, now, carried, next),
        }
    }

    /// The block's link at `now` as the fleet topology lists it (specification 11 §6.8.1a,
    /// "Program socket blocks").
    fn view(&self, clock: &Clock, now: u64) -> LinkView {
        let SocketLink {
            name,
            state,
            last_error,
            detail,
        } = self.link(clock, now);
        LinkView {
            link: name,
            path: self.path.clone(),
            serves: self.serves,
            target: self
                .history
                .target()
                .map(|(host, port)| (host.to_string(), port)),
            state: Some(state),
            last_error,
            cause: self.client.last_cause(),
            detail,
            counts: self.history.counts(),
            times: self.times.map(LinkTimes::of),
            // When it opened, as the computer's clock read it then: the time of its opening, which
            // a pause of the scans or a later change of the clock does not move (§8 item 4).
            open: self.history.open_connection(),
        }
    }

    /// One scan of the block at `now` (§4, §5): its connection after its inputs, what the
    /// connection did, its send requests, and the write, when the program called it since the
    /// last. Its link notes each of them (§8 item 2), and `written`, when given, what it wrote: the
    /// bytes, then each output whose value changed (§11). Whether the blocks on the servers' ports
    /// changed: a server was enabled, switched off or moved, or its times changed (§5 item 1).
    fn run(
        &mut self,
        program: &mut dyn ProgramWrite,
        allow: &Arc<AllowList>,
        network: &mut Network,
        now: u64,
        mut written: Option<&mut Vec<Written>>,
    ) -> bool {
        let inputs = self.inputs(&*program);
        if !self.client.started(&inputs) {
            return false;
        }
        let times = self.times(&*program);
        let order = self.client.order(&inputs);
        // The link notes what the connection did before the order, which may close or replace it,
        // so that it records each connection with its own end and bytes, and the clients a
        // server's port turned away with that port (§5 item 1, §8 item 2). A connection that the
        // order ends gives them as it closes, so that none comes between. The block takes those
        // events from a connection that it keeps only.
        let kept = matches!(order, Order::Keep);
        let last = match self.connection.take() {
            Some(connection) if kept => {
                let last = Last {
                    happened: connection.take_happened(),
                    carried: connection.carried(),
                };
                self.connection = Some(connection);
                last
            }
            Some(connection) => connection.close(),
            None => Last::default(),
        };
        let earlier = self.note_happened(last.happened, now);
        // A close the order makes is the program's, at the scan's time (§8 item 3).
        self.history.order(&order, now, utc_us(), last.carried);
        self.place_records(now);
        let mut ports_changed = self.serves && !kept;
        match order {
            Order::Keep => {}
            Order::Connect { host, port } => {
                // The connection to the old address closed above, as the new one starts.
                let turn = &self.turn;
                let opened = Connection::open(network, &host, port, timing(times), allow, turn);
                self.connection = Some(opened);
                self.times = Some(times);
            }
            Order::Listen { host, port } => {
                // The client's connection on the old address closed above, and the port's listener
                // hands the block its next client (§5 items 1 and 2).
                self.connection = Some(Connection::serving(network, timing(times)));
                self.listens_on = Some((host, port));
                self.times = Some(times);
            }
            Order::Close => self.listens_on = None,
        }
        if let Some(connection) = &mut self.connection {
            connection.start(network, allow);
            if self.times != Some(times) {
                connection.set_timing(timing(times));
                self.times = Some(times);
                ports_changed |= self.serves;
            }
            let happened = connection.take_happened();
            let later = self.note_happened(happened, now);
            let earlier = if kept { earlier } else { Vec::new() };
            for event in earlier.into_iter().chain(later) {
                self.client.note(event);
            }
        }
        self.send(program, &inputs);
        if self.client.called(&inputs) {
            let before = written
                .is_some()
                .then(|| self.members.outputs().map(|(_, at)| read(&*program, at)));
            let received = self.receive(program, written.as_deref_mut());
            let outputs = self.client.write(&inputs, received);
            self.write(program, &outputs);
            if let (Some(written), Some(before)) = (written, before) {
                for ((name, at), old) in self.members.outputs().into_iter().zip(before) {
                    if read(&*program, at) != old {
                        let path = format!("{}.{name}", self.path);
                        written.push(Written::Output(SmolStr::new(path)));
                    }
                }
            }
        }
        ports_changed
    }

    /// A server's port while it is enabled on it, with its connection and its `RetryTime` (§5 item
    /// 1).
    fn port(&self) -> Option<(&str, u16, &Connection, Duration)> {
        let (host, port) = self.listens_on.as_ref()?;
        let connection = self.connection.as_ref()?;
        let retry = timing(self.times?).retry;
        Some((host.as_str(), *port, connection, retry))
    }

    /// What the program's calls left in the block (§4 item 1); a server's host is its `LocalHost`
    /// (§5 item 1).
    fn inputs<P: ProgramRead + ?Sized>(&self, program: &P) -> Inputs {
        let members = &self.members;
        let host = if self.serves {
            members.local_host
        } else {
            members.host
        };
        Inputs {
            calls: count(program, members.calls),
            enable: matches!(read(program, members.enable), Some(Value::Bool(true))),
            host: match read(program, host) {
                Some(Value::String(host)) => host.trim().to_string(),
                _ => String::new(),
            },
            port: match read(program, members.port) {
                Some(Value::UInt(port)) => port,
                _ => 0,
            },
            requests: count(program, members.send_requests),
            tx_length: count(program, members.send_length),
        }
    }

    /// The block's `Timeout`, `RetryTime` and `KeepAlive` (§4 item 1, §8 item 6).
    fn times<P: ProgramRead + ?Sized>(&self, program: &P) -> Times {
        let time = |member: Option<Located>, default: i64| match read(program, member) {
            Some(Value::Time(time)) => time,
            _ => PlcTime::from_millis(default),
        };
        Times {
            timeout: time(self.members.timeout, DEFAULT_MILLIS),
            retry: time(self.members.retry_time, DEFAULT_MILLIS),
            keep_alive: time(self.members.keep_alive, DEFAULT_KEEP_ALIVE_MILLIS),
        }
    }

    /// Takes the block's send requests in their order, each checked as §4 item 4 says, and hands
    /// those that pass to the connection, their bytes read from `TxBuffer` now.
    fn send(&mut self, program: &mut dyn ProgramWrite, inputs: &Inputs) {
        loop {
            let mut found = None;
            let tx = self.members.tx_buffer;
            let request = self.client.take_request(inputs, || {
                let buffer = buffer_at(&*program, tx)?;
                found = Some(buffer);
                Ok(buffer.len)
            });
            let Some(request) = request else {
                return;
            };
            let (Request::Send { id, len }, Some(buffer)) = (request, found) else {
                continue;
            };
            let mut bytes = vec![0u8; len];
            match &self.connection {
                Some(connection) if program.read_bytes(buffer.area, buffer.offset, &mut bytes) => {
                    connection.send(id, bytes);
                }
                _ => self.client.note(Event::SendFailed(
                    id,
                    Failure::no_buffer(BufferName::Tx, OutOfReach::OutsideArea.why()),
                )),
            }
        }
    }

    /// Writes the bytes that arrived into `RxBuffer`, as many as it holds, from its first element:
    /// how many (§4 item 3). A buffer out of reach receives nothing, and its bytes wait (§4 item
    /// 5). `written`, when given, takes the bytes, by the variable the buffer names (§11).
    fn receive(
        &mut self,
        program: &mut dyn ProgramWrite,
        written: Option<&mut Vec<Written>>,
    ) -> u32 {
        let Some(connection) = &self.connection else {
            return 0;
        };
        let buffer = match buffer_at(&*program, self.members.rx_buffer) {
            Ok(buffer) => buffer,
            Err(why) => {
                self.client.rx_out_of_reach(why);
                return 0;
            }
        };
        let keep = written.is_some();
        let mut kept = Vec::new();
        let count = connection.receive(buffer.len, |bytes| {
            let delivered = program.write_bytes(buffer.area, buffer.offset, bytes);
            if delivered && keep {
                kept.extend_from_slice(bytes);
            }
            delivered
        });
        // A checked reference names the whole of a declared array of bytes, as truST's pointers
        // are typed and have no arithmetic (specification 02 §4.2), so its variable is found.
        if let Some(written) = written
            && count > 0
            && let Some((path, type_name)) = self.buffer_variable(&*program, buffer)
        {
            written.push(Written::Bytes {
                path,
                type_name,
                bytes: kept,
            });
        }
        u32::try_from(count).unwrap_or(u32::MAX)
    }

    /// The variable `buffer` names, by its path and its type's name, found again only when the
    /// buffer takes another place (§11).
    fn buffer_variable<P: ProgramRead + ?Sized>(
        &mut self,
        program: &P,
        buffer: Buffer,
    ) -> Option<(SmolStr, SmolStr)> {
        if let Some((named, path, type_name)) = &self.buffer_named
            && *named == buffer
        {
            return Some((path.clone(), type_name.clone()));
        }
        let (path, type_name) = written::buffer_variable(program, buffer)?;
        self.buffer_named = Some((buffer, path.clone(), type_name.clone()));
        Some((path, type_name))
    }

    /// Writes `outputs` into the block's outputs, through the runtime's checks.
    fn write(&self, program: &mut dyn ProgramWrite, outputs: &Outputs) {
        let members = &self.members;
        write(program, members.connected, Value::Bool(outputs.connected));
        if self.serves {
            let (host, port) = outputs.client.map_or_else(
                || (SmolStr::default(), 0),
                |client| (SmolStr::new(client.ip().to_string()), client.port()),
            );
            write(program, members.client_host, Value::String(host));
            write(program, members.client_port, Value::UInt(port));
        }
        write(program, members.received, Value::UDInt(outputs.received));
        write(program, members.busy, Value::Bool(outputs.busy));
        write(program, members.done, Value::Bool(outputs.done));
        write(program, members.error, Value::Bool(outputs.error));
        if let Some(type_name) = &self.error_type {
            let cause = outputs.error_id;
            write(
                program,
                members.error_id,
                enumerated(type_name, cause.name(), cause.value()),
            );
        }
        let text: String = outputs.last_error.chars().take(TEXT_LENGTH).collect();
        write(
            program,
            members.last_error,
            Value::String(SmolStr::new(text)),
        );
        if let Some(type_name) = &self.state_type {
            let (name, value) = state_of(outputs.state);
            write(program, members.state, enumerated(type_name, name, value));
        }
    }
}

/// The timing of a block's connection from its times: `Timeout` and `RetryTime` each at least the
/// shortest the runtime takes (§4 item 1); `KeepAlive` in whole seconds, rounded up, at most
/// 32,767 s, and no probes for `T#0s` or less (§8 item 6).
fn timing(times: Times) -> Timing {
    let length =
        |time: PlcTime| u64::try_from(time.as_nanos()).map_or(Duration::ZERO, Duration::from_nanos);
    let keep_alive = length(times.keep_alive);
    Timing {
        timeout: length(times.timeout).max(SHORTEST_TIMEOUT),
        timeout_text: format_user_value(&Value::Time(times.timeout)),
        retry: length(times.retry).max(SHORTEST_RETRY),
        keep_alive: (!keep_alive.is_zero()).then(|| {
            let seconds = keep_alive.as_secs() + u64::from(keep_alive.subsec_nanos() > 0);
            Duration::from_secs(seconds).min(LONGEST_KEEP_ALIVE)
        }),
    }
}

/// A link state's name and value in `Comm.LinkState` (specification 42 §3).
fn state_of(state: LinkState) -> (&'static str, i64) {
    let value = match state {
        LinkState::Connecting => 1,
        LinkState::Connected => 2,
        LinkState::Failed => 4,
        LinkState::Disabled => 5,
    };
    (state.name(), value)
}

/// The value `name`, `value` of the enumeration `type_name`.
fn enumerated(type_name: &SmolStr, name: &str, value: i64) -> Value {
    Value::Enum(Box::new(EnumValue::from_canonical_parts(
        type_name.clone(),
        SmolStr::new(name),
        value,
    )))
}

/// The buffer the in-out member at `member` names, after the checks of a dereference (§2 item 5).
pub(super) fn buffer_at<P: ProgramRead + ?Sized>(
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
                    name.eq_ignore_ascii_case(CLIENT_BLOCK)
                        || name.eq_ignore_ascii_case(SERVER_BLOCK)
                })
        })
    })
}

/// Every instance of either block or of a block derived from one, at any depth of the program,
/// with its path and whether it is a server, in declaration order, at most [`MAX_BLOCKS`]; a
/// block's own members are not searched.
fn blocks_of<P: ProgramRead + ?Sized>(program: &P) -> Vec<(SmolStr, Located, bool)> {
    let mut found = Vec::new();
    program.instances(&mut |path, at| {
        let serves = program.is_a(&at, SERVER_BLOCK);
        if !serves && !program.is_a(&at, CLIENT_BLOCK) {
            return Walk::Descend;
        }
        found.push((SmolStr::new(path), at, serves));
        if found.len() >= MAX_BLOCKS {
            Walk::Stop
        } else {
            Walk::Skip
        }
    });
    found
}

/// The value at the member `at`, when the block has it and it reads.
pub(super) fn read<P: ProgramRead + ?Sized>(program: &P, at: Option<Located>) -> Option<Value> {
    program.read_at(&at?).ok()
}

/// The count at the member `at`; 0 when it does not read as one.
pub(super) fn count<P: ProgramRead + ?Sized>(program: &P, at: Option<Located>) -> u32 {
    match read(program, at) {
        Some(Value::UDInt(count)) => count,
        _ => 0,
    }
}

/// Writes a member the block declares through the runtime's checks. A member the runtime refuses
/// keeps its value; the block shows the rest.
pub(super) fn write(program: &mut dyn ProgramWrite, at: Option<Located>, value: Value) {
    if let Some(at) = at {
        let _ = program.write_at(&at, &value);
    }
}
