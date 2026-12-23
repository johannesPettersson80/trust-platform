//! The program's `Comm.TcpClient`, `Comm.TcpServer` and `Comm.UdpSocket` blocks (specification 49
//! §4 to §6). The runtime finds them through the image's symbol and type tables, as it finds `Comm.Link` blocks,
//! and runs them after the inputs are read and before the program runs. It reads what the
//! program's calls left, takes what each connection did and the send requests, and writes the
//! outputs and the received bytes into each block the program called since the last write. It
//! reaches a block's buffers through the references of its in-out members, after the checks of a
//! dereference (§2 item 5). Every connection is a task of one network thread, so a scan never waits
//! for the network (§10 item 1). The servers that give one address and port share one listening
//! task, which hands each client to a block (§5 item 1). A UDP socket is a task of its own that
//! receives datagrams and sends them (§6).
//! A block's rules are the runtime core's, the same on every runtime (§10 item 3), and so are the
//! events its link records, which the runtime takes into its event store (§8 item 2). While a
//! cycle trace records, it notes what it wrote, for the trace to keep (§11).

mod block_io;
mod connection;
mod diagnosis;
mod members;
mod os_errors;
mod tcp_options;
#[cfg(test)]
mod tests;
mod traffic;
mod turn;
mod written;

pub use self::diagnosis::diagnose_link;
pub(super) use self::members::{buffer_at, count, read, write};
pub use self::traffic::{new_traffic, LinkTimes, LinkView, SharedTraffic, TrafficStore};
pub(super) use self::written::{buffer_variable, Written};

use std::sync::Arc;
use std::time::{Duration, Instant};

use rustc_hash::FxHashMap;
use smol_str::SmolStr;
use trust_runtime_core::native::image::Header;
use trust_runtime_core::sockets::buffer::Buffer;
use trust_runtime_core::sockets::client::{
    BlockKind, Carried, Client, Event, Inputs, LinkState, Order,
};
use trust_runtime_core::sockets::history::{History, Record};
use trust_runtime_core::sockets::SocketAllowList;

use crate::value::{format_user_value, Duration as PlcTime, Value};

use self::connection::{AllowList, Connection, Last, Listeners, Network, Timing};
use self::members::{blocks_of, declares_block, Members};
use self::traffic::{utc_us, Happened, Kept};
use self::turn::Turn;
use super::program_access::{Located, ProgramRead, ProgramWrite};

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

/// A `Comm.TcpClient`, `Comm.TcpServer` or `Comm.UdpSocket` of the program: where its members lie
/// in the program it was found in, its rules' state and its connection.
struct Block {
    path: SmolStr,
    /// Which block it is (§2).
    kind: BlockKind,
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
    /// A UDP socket's `RemoteHost` and `RemotePort` as the program's last scan left them, while it
    /// has a `RemoteHost`: where its diagnosis tests (§8 item 4).
    remote: Option<(String, u16)>,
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
    /// How many times the runtime has written its outputs, which a block of the SysSocket layer
    /// shows as `SockWrites` (§14 item 2); it goes back to 0 past its largest value.
    writes: u32,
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
        // Read once, before the first write: a connection that opens while the blocks are written
        // shows in the next scan (§5 item 1).
        let opened = network.opened();
        for block in blocks.iter_mut() {
            *ports_changed |= block.run(
                program,
                allow,
                network,
                (now, opened),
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
    /// item 6), at `now` for its link's last records (§8 item 2); a block that changed to another
    /// kind of block is a new block. False for a program whose types hold none of the blocks,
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
            for (path, at, kind) in blocks_of(program) {
                let kept = match previous.remove(&path) {
                    Some(mut block) if block.kind != kind => {
                        self.records.extend(block.finish(now, &self.traffic));
                        None
                    }
                    kept => kept,
                };
                self.blocks
                    .push(Block::new(program, path, &at, kind, kept, &self.traffic));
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
    /// The block at `at`, named `path`, of the kind `kind`, keeping the rules' state, the
    /// connection and the turn of `kept`, the block of the same kind found at that path before an
    /// online change; without it, taking the turn its link has in `traffic` (§8 item 4).
    fn new<P: ProgramRead + ?Sized>(
        program: &P,
        path: SmolStr,
        at: &Located,
        kind: BlockKind,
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
        let (client, connection, listens_on, times, history, writes) = match kept {
            Some(block) => {
                let mut client = block.client;
                client.program_changed(count(program, members.calls));
                (
                    client,
                    block.connection,
                    block.listens_on,
                    block.times,
                    block.history,
                    block.writes,
                )
            }
            None => (
                match kind {
                    BlockKind::TcpClient => Client::default(),
                    BlockKind::TcpServer => Client::server(),
                    BlockKind::UdpSocket => Client::udp(),
                },
                None,
                None,
                None,
                History::new(format!("{}:{path}", kind.link_kind())),
                0,
            ),
        };
        // An online change may give the block at the path another type (§14 item 2).
        let client = client.of_sys_socket(members.sys_socket());
        // A block found again after the resource restarted takes the turn its link has, which a
        // diagnosis that still runs holds.
        let turn = turn.unwrap_or_else(|| traffic.turn_or_new(history.link()));
        Self {
            path,
            kind,
            state_type: type_of(members.state),
            error_type: type_of(members.error_id),
            members,
            client,
            connection,
            turn,
            listens_on,
            times,
            remote: None,
            history,
            buffer_named: None,
            records: Vec::new(),
            to_keep: Vec::new(),
            writes,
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
                Happened::Dropped(ends, time_us) => {
                    self.history.dropped(ends, now, time_us);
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
        let left = connection.map_or(0, Connection::left);
        let next = connection
            .and_then(Connection::next_attempt)
            .map(|at| clock.at(at));
        let state = self.client.state();
        SocketLink {
            name: SmolStr::new(self.history.link()),
            state,
            last_error: self.client.last_error().to_string(),
            detail: self.history.detail(state, now, carried, next, left),
        }
    }

    /// Whether the block's `RemoteHost` and `RemotePort` are a sender that its socket took a
    /// datagram from and keeps, which its sends answer without an entry of `connect` (§6 item 3).
    fn answers(&self) -> bool {
        match (&self.remote, &self.connection) {
            (Some((host, port)), Some(connection)) => connection.answers(host, *port),
            _ => false,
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
            kind: self.kind,
            of_layer: self.members.sock_result.is_some(),
            target: self
                .history
                .target()
                .map(|(host, port)| (host.to_string(), port)),
            last_use: self.history.last_use().cloned(),
            remote: self.remote.clone(),
            answers: self.answers(),
            state: Some(state),
            last_error,
            cause: self.client.last_cause(),
            detail,
            counts: self.history.counts(),
            times: self.times.map(|times| LinkTimes::of(times, self.kind)),
            // When it opened, as the computer's clock read it then: the time of its opening, which
            // a pause of the scans or a later change of the clock does not move (§8 item 4).
            open: self.history.open_connection(),
        }
    }

    /// One scan of the block at `now` (§4, §5), whose writes began when `opened` of the blocks'
    /// connections had opened: its connection after its inputs, what the connection did, its send
    /// requests, and the write, when the program called it since the last. Its link notes each of
    /// them (§8 item 2), and `written`, when given, what it wrote: the bytes, then each output whose
    /// value changed (§11). Whether the blocks on the servers' ports changed: a server was enabled,
    /// switched off or moved, or its times changed (§5 item 1).
    fn run(
        &mut self,
        program: &mut dyn ProgramWrite,
        allow: &Arc<AllowList>,
        network: &mut Network,
        (now, opened): (u64, u64),
        mut written: Option<&mut Vec<Written>>,
    ) -> bool {
        let inputs = self.inputs(&*program);
        if !self.client.started(&inputs) {
            return false;
        }
        let times = self.times(&*program);
        self.remote = self.remote_of(&*program);
        let order = self.order(&inputs, now, opened);
        // The link notes what the connection did before the order, which may close or replace it,
        // so that it records each connection with its own end and bytes, and the clients a
        // server's port turned away with that port (§5 item 1, §8 item 2). A connection that the
        // order ends gives them as it closes, so that none comes between. The block takes those
        // events from a connection that it keeps only.
        let kept = matches!(order, Order::Keep);
        let last = match self.connection.take() {
            Some(connection) if kept => {
                let last = Last {
                    happened: connection.take_happened(opened),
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
        let mut ports_changed = self.kind == BlockKind::TcpServer && !kept;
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
            Order::Open { host, port } => {
                // The socket on the old address closed above, as the new one opens (§6 item 1).
                self.connection = Some(Connection::socket(
                    network,
                    &host,
                    port,
                    timing(times),
                    allow,
                ));
                self.times = Some(times);
            }
            Order::Close => self.listens_on = None,
        }
        if let Some(connection) = &mut self.connection {
            connection.start(network, allow);
            if self.times != Some(times) {
                connection.set_timing(timing(times));
                self.times = Some(times);
                ports_changed |= self.kind == BlockKind::TcpServer;
            }
            let happened = connection.take_happened(opened);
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
            let (received, delivery) = self.receive(program, written.as_deref_mut());
            let outputs = self.client.write(&inputs, received);
            self.writes = self.writes.wrapping_add(1);
            self.write(program, &outputs, &delivery);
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

    /// What the connection is to do after the inputs (§4 item 1). A block of the SysSocket layer closes
    /// behind its sends (§14 item 2), so what became of them since the last scan comes first.
    fn order(&mut self, inputs: &Inputs, now: u64, opened: u64) -> Order {
        if self.members.sys_socket()
            && !inputs.enable
            && let Some(connection) = &self.connection
        {
            let happened = connection.take_happened(opened);
            for event in self.note_happened(happened, now) {
                self.client.note(event);
            }
        }
        if self.client.close_waits(inputs, now) {
            Order::Keep
        } else {
            self.client.order(inputs)
        }
    }

    /// A server's port while it is enabled on it, with its connection, its `RetryTime` (§5 item 1)
    /// and whether it serves one client only, as a block of the SysSocket layer does: its slot is
    /// that client's socket (§14 item 8).
    fn port(&self) -> Option<(&str, u16, &Connection, Duration, bool)> {
        let (host, port) = self.listens_on.as_ref()?;
        let connection = self.connection.as_ref()?;
        let retry = timing(self.times?).retry;
        let once = self.members.sys_socket();
        Some((host.as_str(), *port, connection, retry, once))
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
