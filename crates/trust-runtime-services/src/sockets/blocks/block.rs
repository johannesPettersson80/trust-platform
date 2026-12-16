//! One `Comm.TcpClient`, `Comm.TcpServer` or `Comm.UdpSocket` of the program: its rules, its
//! connection, and what its link records and its traffic keeps (specification 49 §4 to §6 and §8).
//! The rules are the portable core's, as on a computer; the connection is the chip network's.

use alloc::boxed::Box;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use smol_str::SmolStr;
use trust_runtime_core::sockets::buffer::OutOfReach;
use trust_runtime_core::sockets::cause::{BufferName, Failure};
use trust_runtime_core::sockets::client::{
    BlockKind, Client, Event, Inputs, LinkState, Order, Request,
};
use trust_runtime_core::sockets::diagnose::Block as DiagnosedBlock;
use trust_runtime_core::sockets::history::{History, Record};
use trust_runtime_core::sockets::link::{Happened, Last, Timing};
use trust_runtime_core::sockets::traffic::{Bytes, Limits, Part, Piece, Traffic};
use trust_runtime_core::sockets::udp::Delivery;
use trust_runtime_core::value::{format_user_value, Duration as PlcTime, Value};

use super::members::{buffer_at, Members};
use super::program::{BlockProgram, Located};
use super::{BlockConnection, BlockNetwork};

/// What a block's traffic is to keep: bytes that went, or an event the link recorded, each with
/// its time in microseconds since 1970 (§8 item 3).
enum Kept {
    Bytes(Bytes, u64),
    Event(Record, u64),
}

/// A block of the program: where its members lie, its rules' state and its connection.
pub(super) struct Block {
    /// Which block it is (§2).
    kind: BlockKind,
    members: Members,
    /// The enumerations its `State` and its `ErrorID` are of, which a written value names.
    state_type: Option<SmolStr>,
    error_type: Option<SmolStr>,
    client: Client,
    /// The connection the network gave it, idle until the block asks for one.
    connection: Box<dyn BlockConnection>,
    /// The timing its connection was last given.
    times: Timing,
    /// Its `KeepAlive` as the program gave it, which its diagnosis words (§8 item 6).
    keep_alive: PlcTime,
    /// A UDP socket's `RemoteHost` and `RemotePort` as the program's last scan left them, while it
    /// has a `RemoteHost`: where its diagnosis tests (§8 item 4).
    remote: Option<(String, u16)>,
    /// What its link records (§8 item 2).
    history: History,
    /// What its link recorded since the blocks last took it, for the event store.
    pub(super) records: Vec<Record>,
    /// What its traffic is to keep, in order, since the blocks last gave it to the traffic.
    to_keep: Vec<Kept>,
    /// The traffic it keeps, which the control requests read (§8 item 3).
    traffic: Traffic,
}

impl Block {
    /// The block at `at`, named `path`, of the kind `kind`, keeping the traffic within `limits`,
    /// with the next connection of `network`.
    pub(super) fn new<P: BlockProgram + ?Sized>(
        program: &P,
        path: &str,
        at: &Located,
        kind: BlockKind,
        limits: Limits,
        network: &mut dyn BlockNetwork,
    ) -> Self {
        let members = Members::of(program, at);
        let times = members.timing(program);
        let keep_alive = members.keep_alive_given(program);
        let client = match kind {
            BlockKind::TcpClient => Client::default(),
            BlockKind::TcpServer => Client::server(),
            BlockKind::UdpSocket => Client::udp(),
        };
        Self {
            kind,
            state_type: members.state_type(program),
            error_type: members.error_type(program),
            members,
            client,
            connection: network.connection(kind, times.clone()),
            times,
            keep_alive,
            remote: None,
            history: History::new(format!("{}:{path}", kind.link_kind())),
            records: Vec::new(),
            to_keep: Vec::new(),
            traffic: Traffic::new(limits),
        }
    }

    /// The name of its link, which the control requests give (§8).
    pub(super) fn link(&self) -> &str {
        self.history.link()
    }

    /// The part of its traffic that follows piece `after` (§8 item 3).
    pub(super) fn traffic_part(&self, after: Option<u64>) -> Part {
        self.traffic.part(after)
    }

    /// Every piece of its traffic it keeps now, oldest first.
    pub(super) fn traffic_pieces(&self) -> Vec<Piece> {
        self.traffic.pieces().cloned().collect()
    }

    /// Moves what the block's traffic is to keep into its traffic, each piece numbered from `seq`
    /// on, the number that no other block's piece has (§8 item 3).
    pub(super) fn keep_traffic(&mut self, seq: &mut u64) {
        for kept in core::mem::take(&mut self.to_keep) {
            *seq += 1;
            match kept {
                Kept::Bytes(bytes, time_us) => self.traffic.bytes(*seq, time_us, bytes),
                Kept::Event(record, time_us) => self.traffic.event(*seq, time_us, record),
            }
        }
    }

    /// Takes what the link recorded by `now` into the block's records, and the events that its
    /// traffic keeps into the traffic, each at the time the connection did it (§8 items 2 and 3).
    pub(super) fn place_records(&mut self, now: u64) {
        self.records.extend(self.history.take(now));
        for (record, time_us) in self.history.take_traffic(now) {
            self.to_keep.push(Kept::Event(record, time_us));
        }
    }

    /// Notes at `now` what the block's connection did since the scan took it last, in the order it
    /// happened: its link notes each event, each client its port turned away and each datagram its
    /// socket dropped at its time, and the traffic keeps each piece of bytes, which the link counts
    /// (§5 item 1, §6 item 2, §8 items 2, 3 and 7). The events, for the block's rules.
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

    /// Ends the block as the program ends: its connection closes, and its link records its last
    /// events at `now` (§8 item 2), noted at `utc_us`, which the traffic keeps too (§8 item 3).
    pub(super) fn finish(&mut self, now: u64, utc_us: u64) {
        let last = self.connection.close();
        self.note_happened(last.happened, now);
        let records = self.history.finish(now, utc_us, last.carried);
        self.records.extend(records);
        self.place_records(now);
    }

    /// Runs the block once, after the inputs are read and before the program runs (§4 item 2):
    /// what the program's calls left in it sets the connection, what the connection did since
    /// the last scan reaches the block's rules, and the rules write the block's outputs. `now` is
    /// the scan's time in milliseconds on the device's clock, `utc_us` the time of day in
    /// microseconds since 1970 that its own orders carry in the traffic.
    pub(super) fn run<P: BlockProgram + ?Sized>(&mut self, program: &mut P, now: u64, utc_us: u64) {
        let inputs = self.members.inputs(&*program, self.kind);
        if !self.client.started(&inputs) {
            return;
        }
        let times = self.members.timing(&*program);
        self.keep_alive = self.members.keep_alive_given(&*program);
        if self.kind == BlockKind::UdpSocket {
            let (host, port) = self.members.remote(&*program);
            self.remote = (!host.is_empty()).then_some((host, port));
        }
        let order = self.client.order(&inputs);
        // The link notes what the connection did before the order, which may close or replace it,
        // so that it records each connection with its own end and bytes (§5 item 1, §8 item 2). A
        // connection that the order ends gives them as it closes, so that none comes between. The
        // block takes those events from a connection that it keeps only.
        let kept = matches!(order, Order::Keep);
        let last = if kept {
            Last {
                happened: self.connection.take_happened(),
                carried: self.connection.carried(),
            }
        } else {
            self.connection.close()
        };
        let earlier = self.note_happened(last.happened, now);
        // A close the order makes is the program's, at the scan's time (§8 item 3).
        self.history.order(&order, now, utc_us, last.carried);
        self.place_records(now);
        let mut refused = None;
        match order {
            Order::Keep | Order::Close => {
                // A kept connection goes on with the timing that the inputs give now.
                if self.times != times {
                    self.connection.set_timing(times.clone());
                    self.times = times;
                }
            }
            Order::Connect { host, port } => {
                self.connection.connect(&host, port, times.clone());
                self.times = times;
            }
            Order::Listen { host, port } => {
                self.connection.listen(&host, port, times.clone());
                self.times = times;
            }
            Order::Open { host, port } => {
                // A device that cannot open the socket says why at once (§6 item 1).
                refused = self
                    .connection
                    .open(&host, port, times.clone())
                    .err()
                    .map(|failure| Happened::Event(Event::Failed(failure), utc_us));
                self.times = times;
            }
        }
        let mut happened = self.connection.take_happened();
        happened.extend(refused);
        let later = self.note_happened(happened, now);
        let earlier = if kept { earlier } else { Vec::new() };
        for event in earlier.into_iter().chain(later) {
            self.client.note(event);
        }
        self.send(program, &inputs);
        if self.client.called(&inputs) {
            let (received, delivery) = self.receive(program);
            let outputs = self.client.write(&inputs, received);
            self.members.write(
                program,
                &outputs,
                &delivery,
                self.kind,
                self.state_type.as_ref(),
                self.error_type.as_ref(),
            );
        }
    }

    /// Takes the block's send requests in their order, each checked as §4 item 4 says, and hands
    /// those that pass to the connection, their bytes read from `TxBuffer` now. A send too large
    /// for the memory the device has left fails with `NoBuffer`.
    fn send<P: BlockProgram + ?Sized>(&mut self, program: &mut P, inputs: &Inputs) {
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
            let mut bytes = Vec::new();
            let held = bytes.try_reserve_exact(len).is_ok();
            if held {
                bytes.resize(len, 0);
            }
            if held && program.read_bytes(buffer.area, buffer.offset, &mut bytes) {
                if self.kind == BlockKind::UdpSocket {
                    // The datagram goes where `RemoteHost` and `RemotePort` stand now (§6 item 3).
                    let (host, port) = self.members.remote(&*program);
                    self.connection.send_to(id, bytes, host, port);
                } else {
                    self.connection.send(id, bytes);
                }
            } else {
                let why = if held {
                    OutOfReach::OutsideArea.why()
                } else {
                    "the device has no memory left for it"
                };
                self.client.note(Event::SendFailed(
                    id,
                    Failure::no_buffer(BufferName::Tx, why),
                ));
            }
        }
    }

    /// Writes the bytes that arrived into `RxBuffer`, as many as it holds, from its first element:
    /// how many (§4 item 3). A UDP socket writes the oldest datagram, cut to the buffer, and says
    /// where it came from (§6 item 2). A buffer out of reach receives nothing, and its bytes wait
    /// (§4 item 5).
    fn receive<P: BlockProgram + ?Sized>(&mut self, program: &mut P) -> (u32, Delivery) {
        let buffer = match buffer_at(&*program, self.members.rx_buffer) {
            Ok(buffer) => buffer,
            Err(why) => {
                self.client.rx_out_of_reach(why);
                return (0, Delivery::default());
            }
        };
        if self.kind == BlockKind::UdpSocket {
            let mut delivery = Delivery::default();
            self.connection.receive_datagram(&mut |from, data| {
                let (found, fits) = Delivery::of(from, data.len(), buffer.len);
                let delivered = program.write_bytes(buffer.area, buffer.offset, &data[..fits]);
                if delivered {
                    delivery = found;
                }
                delivered
            });
            return (delivery.received, delivery);
        }
        let count = self.connection.receive(buffer.len, &mut |bytes| {
            program.write_bytes(buffer.area, buffer.offset, bytes)
        });
        (
            u32::try_from(count).unwrap_or(u32::MAX),
            Delivery::default(),
        )
    }

    /// Takes the block's turn for a diagnosis, once no attempt of the block is under way (§8 item
    /// 4). Only a `TcpClient` has attempts that a diagnosis's test connection must not overlap, as
    /// on a computer, so the other blocks give the turn at once.
    pub(super) fn take_turn(&mut self) -> bool {
        self.kind != BlockKind::TcpClient || self.connection.take_turn()
    }

    /// Gives the turn back: the block's next attempt may start.
    pub(super) fn give_turn(&mut self) {
        if self.kind == BlockKind::TcpClient {
            self.connection.give_turn();
        }
    }

    /// The block as its diagnosis tests it (§8 item 4): its link as the scan at `now`, in
    /// milliseconds on the device's clock, last showed it, `utc_us` being the time of day then in
    /// microseconds since 1970; a block whose program ended, `running` false, reads stopped. A
    /// client that the scan left connecting or failed counts as open when its connection opened
    /// since, with the counters as that scan left them.
    pub(super) fn diagnosis_view(&self, now: u64, utc_us: u64, running: bool) -> DiagnosedBlock {
        let state = self.client.state();
        let carried = self.connection.carried();
        let next = self
            .connection
            .next_attempt_us()
            .map(|until| now.saturating_add(until.div_ceil(1_000)));
        // The time it opened on the device's clock, as a time of day.
        let mut open = self.history.open_connection().map(|(peer, since)| {
            let ago_us = now.saturating_sub(since).saturating_mul(1_000);
            (peer, utc_us.saturating_sub(ago_us))
        });
        let mut shown = state;
        let not_open = matches!(state, LinkState::Connecting | LinkState::Failed);
        if self.kind == BlockKind::TcpClient
            && not_open
            && let Some(opened) = self.connection.opened_since()
        {
            shown = LinkState::Connected;
            open = Some(opened);
        }
        DiagnosedBlock {
            kind: self.kind,
            target: self
                .history
                .target()
                .map(|(host, port)| (host.to_string(), port)),
            remote: self.remote.clone(),
            state: running.then_some(shown),
            detail: self.history.detail(state, now, carried, next),
            last_error: self.client.last_error().to_string(),
            timeout_ms: u64::try_from(self.times.timeout.as_millis()).unwrap_or(u64::MAX),
            timeout: self.times.timeout_text.clone(),
            keep_alive: self
                .times
                .keep_alive
                .filter(|_| self.kind != BlockKind::UdpSocket)
                .map(|_| format_user_value(&Value::Time(self.keep_alive))),
            open: open.filter(|_| running),
            counts: self.history.counts(),
        }
    }
}
