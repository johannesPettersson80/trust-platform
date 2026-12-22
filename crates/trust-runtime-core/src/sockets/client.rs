//! The rules of a `Comm.TcpClient` between its program's calls and its connection (specification
//! 49 §4, §9): when the runtime connects, closes and connects again; which send requests it starts
//! and which it refuses, in their order; and what each write puts into the block's outputs. The
//! runtime that runs the block does the network work and reaches the block's members; these rules
//! are the same on every runtime (§10 item 3).
//!
//! A `Comm.TcpServer` follows the same rules for its sends, its receiving and its writes (§5 item
//! 4), so [`Client::server`] gives its rules: it listens where a client connects, a client's end
//! returns it to listening, and its outputs give the connected client's address (§5).
//!
//! A `Comm.UdpSocket` follows them too (§6), so [`Client::udp`] gives its rules: it opens a socket
//! where a client connects, its sends are datagrams of at most 65,507 bytes, a `TxLength` of 0
//! among them, and its socket's end makes it `Failed` until the socket opens again.
//!
//! A block of the SysSocket layer, one of the three with the layer's own members, sends, shows a
//! failed send and closes as a CODESYS program expects of a socket (§14 item 2):
//! [`Client::of_sys_socket`].

use alloc::string::{String, ToString};
use core::net::SocketAddrV4;

use super::buffer::OutOfReach;
use super::cause::{BufferName, Cause, Failure};
use super::udp::DATAGRAM_MAX;

/// A difference between the requests the block counted and those taken that only counters started
/// again give: the block's instance was started anew, and its count with it.
const RESTARTED: u32 = 1 << 20;

/// How many requests of a block of the SysSocket layer are on their way when `Busy` keeps the next
/// one back (§14 item 2). A block of the Comm library has one (§4 item 4).
const SYS_SOCKET_SENDS: u32 = 64;

/// How long the close of a block of the SysSocket layer waits for its sends, in milliseconds (§14
/// item 2).
const SYS_SOCKET_CLOSE: u64 = 5_000;

/// Which of the Comm library's socket blocks a block is (§2), which its link's name gives (§9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockKind {
    /// `Comm.TcpClient` (§4).
    TcpClient,
    /// `Comm.TcpServer` (§5).
    TcpServer,
    /// `Comm.UdpSocket` (§6).
    UdpSocket,
}

impl BlockKind {
    /// The kind its link's name starts with, before the colon (§9): `tcp`, `tcp_server` or `udp`.
    #[must_use]
    pub const fn link_kind(self) -> &'static str {
        match self {
            Self::TcpClient => "tcp",
            Self::TcpServer => "tcp_server",
            Self::UdpSocket => "udp",
        }
    }

    /// The kind of the block whose link is named `link` (§9); none for a link of no socket block.
    #[must_use]
    pub fn of_link(link: &str) -> Option<Self> {
        let (kind, _) = link.split_once(':')?;
        [Self::TcpClient, Self::TcpServer, Self::UdpSocket]
            .into_iter()
            .find(|candidate| candidate.link_kind() == kind)
    }
}

/// A socket block's state as a link (§9), as `Comm.LinkState` names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkState {
    /// `Enable` is FALSE.
    Disabled,
    /// The block resolves or connects.
    Connecting,
    /// The connection is open.
    Connected,
    /// After a failed attempt, a lost connection or a refusal, until it connects again.
    Failed,
}

impl LinkState {
    /// Its name in `Comm.LinkState` (specification 42 §3).
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Disabled => "Disabled",
            Self::Connecting => "Connecting",
            Self::Connected => "Connected",
            Self::Failed => "Failed",
        }
    }
}

/// What the program's calls left in a block, read before a scan (§4 item 1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inputs {
    /// How often the program called the block, as its body counts.
    pub calls: u32,
    /// `Enable`.
    pub enable: bool,
    /// `Host`, without the spaces around it.
    pub host: String,
    /// `Port`.
    pub port: u16,
    /// How many send requests the block's calls noted, as its body counts.
    pub requests: u32,
    /// The `TxLength` the last request noted.
    pub tx_length: u32,
}

/// The two ends of an open connection (§8 item 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ends {
    /// This runtime's address and port, when the operating system gives them.
    pub local: Option<SocketAddrV4>,
    /// The address and port the connection reached.
    pub peer: SocketAddrV4,
}

/// The bytes a connection carried each way (§8 item 2).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Carried {
    /// The bytes that arrived.
    pub bytes_in: u64,
    /// The bytes handed to the network.
    pub bytes_out: u64,
}

/// What the block's connection did, in the order it did it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The connection opened, between its ends; a server's client connected, `peer` being the
    /// client.
    Connected(Ends),
    /// An attempt failed, for the failure's cause; for a server, listening on its port failed,
    /// which a block that serves a client does not show (§5 item 1).
    Failed(Failure),
    /// A server's port listens for the block: after it started listening or joined a port that
    /// listens, and again after the port failed to listen (§5 item 1).
    Listening,
    /// The open connection ended, for the failure's cause, having carried the bytes; a UDP
    /// socket closed for an error of its own (§6 item 1).
    Ended(Failure, Carried),
    /// A UDP socket opened, receiving on this address and port: the port the network chose for
    /// `LocalPort` 0 (§6 item 1).
    Opened(SocketAddrV4),
    /// Send `id` handed all its bytes to the network.
    Sent(u32),
    /// Send `id` ended with the failure, as the connection ended.
    SendFailed(u32, Failure),
}

/// What the runtime is to do with the block's connection after its inputs (§4 item 1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Order {
    /// Nothing changes.
    Keep,
    /// Connect to `host` and `port`, closing the connection to another address first.
    Connect {
        /// The block's `Host`.
        host: String,
        /// The block's `Port`.
        port: u16,
    },
    /// A server's order: serve a client on `host` and `port`, closing the client's connection on
    /// another address first (§5 items 1 and 2).
    Listen {
        /// The block's `LocalHost`: an address of the computer, or empty for every interface.
        host: String,
        /// The block's `Port`.
        port: u16,
    },
    /// A UDP socket's order: open a socket on `host` and `port`, closing the socket on another
    /// address first (§6 item 1).
    Open {
        /// The block's `LocalHost`: an address of the computer, or empty for every interface.
        host: String,
        /// The block's `LocalPort`; 0 for one the network chooses.
        port: u16,
    },
    /// Close the connection.
    Close,
}

/// A send request, once taken (§4 item 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    /// Send the first `len` bytes of `TxBuffer`, as send `id`.
    Send {
        /// The send's number, which the connection's events give back.
        id: u32,
        /// How many bytes, from the first element of `TxBuffer`.
        len: usize,
    },
    /// Refused, or done at once with a `TxLength` of 0: nothing to send.
    Settled,
}

/// What a write puts into the block's outputs (§4 item 2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outputs {
    /// `Connected`.
    pub connected: bool,
    /// `Received`.
    pub received: u32,
    /// `Busy`.
    pub busy: bool,
    /// `Done`.
    pub done: bool,
    /// `Error`.
    pub error: bool,
    /// `ErrorID`.
    pub error_id: Cause,
    /// `LastError`.
    pub last_error: String,
    /// `State`.
    pub state: LinkState,
    /// A server's `ClientHost` and `ClientPort`: its client's address and port; none without a
    /// client, and for a client block (§5).
    pub client: Option<SocketAddrV4>,
}

/// The state of one block's rules between the scans.
#[derive(Debug, Clone)]
pub struct Client {
    /// The block's count of calls at the last write; none before the first write.
    written: Option<u32>,
    /// Whether the program has called the block since the resource started.
    started: bool,
    /// The address the connection was last ordered to; none while the block is switched off.
    target: Option<(String, u16)>,
    /// The send requests taken.
    taken: u32,
    /// How many sends are in progress, the last ones that took a number.
    sending: u32,
    /// The number the next send takes.
    next_send: u32,
    /// Whether a send was done since the last write.
    done: bool,
    state: LinkState,
    connected: bool,
    /// `Connected` as the last write showed it.
    shown_connected: bool,
    /// The end of the connection that the last write showed open, until the next write shows it (§4
    /// item 2): what the program asked of that connection meanwhile ends with it (§4 item 4).
    unseen_end: Option<Failure>,
    /// Whether another connection has opened since that end.
    opened_since: bool,
    /// The latest failure, until a connection opens or a send is done.
    error: Option<Failure>,
    /// The latest failure, kept after the block recovers: its text is the block's `LastError`
    /// (§4), and its cause the one the link's latest error gives (§7).
    latest: Option<Failure>,
    /// An online change came since the last write: the block's buffers are out of reach until
    /// the program calls it again (§4 items 5 and 6).
    changed: bool,
    /// Which block's rules these are.
    kind: BlockKind,
    /// A server's client while its connection is open.
    peer: Option<SocketAddrV4>,
    /// The block is one of the SysSocket layer (§14 item 2).
    sys_socket: bool,
    /// Since when the close of a block of the SysSocket layer waits for its sends.
    close_from: Option<u64>,
}

impl Default for Client {
    fn default() -> Self {
        Self {
            written: None,
            started: false,
            target: None,
            taken: 0,
            sending: 0,
            next_send: 0,
            done: false,
            state: LinkState::Disabled,
            connected: false,
            shown_connected: false,
            unseen_end: None,
            opened_since: false,
            error: None,
            latest: None,
            changed: false,
            kind: BlockKind::TcpClient,
            peer: None,
            sys_socket: false,
            close_from: None,
        }
    }
}

impl Client {
    /// The rules of a `Comm.TcpServer` (§5).
    #[must_use]
    pub fn server() -> Self {
        Self {
            kind: BlockKind::TcpServer,
            ..Self::default()
        }
    }

    /// The rules of a `Comm.UdpSocket` (§6).
    #[must_use]
    pub fn udp() -> Self {
        Self {
            kind: BlockKind::UdpSocket,
            ..Self::default()
        }
    }

    /// These rules for a block of the SysSocket layer when `layer` is TRUE (§14 item 2): it takes a
    /// request while earlier ones are on their way, shows a failed send at one write, and closes
    /// after its sends; otherwise for one of the Comm library.
    #[must_use]
    pub fn of_sys_socket(self, layer: bool) -> Self {
        Self {
            sys_socket: layer,
            ..self
        }
    }

    /// How many sends the block has in progress when it is busy.
    fn most_sends(&self) -> u32 {
        if self.sys_socket {
            SYS_SOCKET_SENDS
        } else {
            1
        }
    }

    /// Which block's rules these are.
    #[must_use]
    pub const fn kind(&self) -> BlockKind {
        self.kind
    }

    /// Whether these are a server's rules (§5).
    fn serves(&self) -> bool {
        self.kind == BlockKind::TcpServer
    }

    /// Whether the program has called the block since the resource started: before its first call
    /// a block does nothing (§4 item 1).
    pub fn started(&mut self, inputs: &Inputs) -> bool {
        self.started |= inputs.calls != 0;
        self.started
    }

    /// Whether the block's close waits at `now`, in milliseconds, so that [`Client::order`] is not
    /// asked yet: a block of the SysSocket layer whose `Enable` is FALSE stays open while its sends
    /// are on their way, the one that the last scan asked for among them, for 5 s at most (§14 item
    /// 2). A block of the Comm library closes at once (§4 item 1).
    pub fn close_waits(&mut self, inputs: &Inputs, now: u64) -> bool {
        let sends = self.sending > 0 || inputs.requests != self.taken;
        if !self.sys_socket || inputs.enable || !self.connected || !sends {
            self.close_from = None;
            return false;
        }
        now.saturating_sub(*self.close_from.get_or_insert(now)) < SYS_SOCKET_CLOSE
    }

    /// What the connection is to do after the inputs (§4 item 1): connect while `Enable` is TRUE,
    /// to the new address when `Host` or `Port` changed, and close when `Enable` is FALSE. A change
    /// ends a send in progress with `Aborted`. A server listens instead, `Host` being its
    /// `LocalHost`, and a change closes its client's connection (§5 items 1 and 2). A UDP socket
    /// opens its socket on its `LocalHost` and `LocalPort` (§6 item 1).
    pub fn order(&mut self, inputs: &Inputs) -> Order {
        let wanted = inputs.enable.then(|| (inputs.host.clone(), inputs.port));
        if wanted == self.target {
            return Order::Keep;
        }
        if core::mem::take(&mut self.sending) > 0 {
            self.fail(match (inputs.enable, self.kind) {
                (false, _) => Failure::aborted_by_enable(),
                (true, BlockKind::TcpClient) => Failure::aborted_by_address(),
                (true, BlockKind::TcpServer) => Failure::aborted_by_local_address(),
                (true, BlockKind::UdpSocket) => Failure::aborted_by_local_port(),
            });
        }
        self.target.clone_from(&wanted);
        self.connected = false;
        self.peer = None;
        match wanted {
            Some((host, port)) => {
                self.state = LinkState::Connecting;
                match self.kind {
                    BlockKind::TcpClient => Order::Connect { host, port },
                    BlockKind::TcpServer => Order::Listen { host, port },
                    BlockKind::UdpSocket => Order::Open { host, port },
                }
            }
            None => {
                self.state = LinkState::Disabled;
                Order::Close
            }
        }
    }

    /// Notes what the connection did (§4, §9). A connection that opens or a send that is done ends
    /// the error; `LastError` keeps its text. A connection's end ends the send in progress with its
    /// cause, whether or not the connection had taken the send (§4 item 4). A server's client
    /// that leaves returns it to listening, with how the connection ended (§5 item 2), and a
    /// server that listens again after a failure ends the error (§5 item 1). A UDP socket that
    /// opens is connected, as a connection that opens (§6 item 1, §9).
    pub fn note(&mut self, event: Event) {
        match event {
            Event::Connected(ends) if self.target.is_some() => {
                self.opened_since = true;
                self.connected = true;
                self.state = LinkState::Connected;
                self.error = None;
                self.peer = self.serves().then_some(ends.peer);
            }
            Event::Opened(_) if self.target.is_some() => {
                self.opened_since = true;
                self.connected = true;
                self.state = LinkState::Connected;
                self.error = None;
            }
            // A server's listening fails only for its blocks without a client (§5 item 1).
            Event::Failed(failure)
                if self.target.is_some() && !(self.serves() && self.connected) =>
            {
                self.down(LinkState::Failed, failure);
            }
            Event::Ended(failure, _) if self.target.is_some() => {
                // The end of a connection that no write showed is not that of the one shown.
                if self.shown_connected && self.unseen_end.is_none() {
                    self.unseen_end = Some(failure.clone());
                    self.opened_since = false;
                }
                self.down(self.ended_state(), failure);
            }
            // The port listens again after it failed: the failure ends (§5 item 1). A client's end
            // keeps its error until the next client (§5 item 2).
            Event::Listening if self.serves() && self.state == LinkState::Failed => {
                self.state = LinkState::Connecting;
                self.error = None;
            }
            Event::Sent(id) if self.in_progress(id) => {
                self.sending = self.sends_after(id);
                self.done = true;
                // The failure of an earlier send of the SysSocket layer waits for its write.
                if !self.sys_socket {
                    self.error = None;
                }
            }
            Event::SendFailed(id, failure) if self.in_progress(id) => {
                self.sending = self.sends_after(id);
                self.fail(failure);
            }
            _ => {}
        }
    }

    /// The state after a connection's end: a server listens again (§5 item 3).
    fn ended_state(&self) -> LinkState {
        if self.serves() {
            LinkState::Connecting
        } else {
            LinkState::Failed
        }
    }

    /// Whether the next write brings no bytes: it shows the end of the connection that the last one
    /// showed, and the bytes that wait are those of another that opened since (§4 item 2).
    #[must_use]
    pub const fn holds_bytes(&self) -> bool {
        self.opened_since && self.unseen_end.is_some()
    }

    /// How many sends took their number after send `id`: those in progress once it ends, as sends
    /// end in their order.
    const fn sends_after(&self, id: u32) -> u32 {
        self.next_send.wrapping_sub(id).wrapping_sub(1)
    }

    /// Whether send `id` is in progress.
    const fn in_progress(&self, id: u32) -> bool {
        self.sends_after(id) < self.sending
    }

    /// Takes the block's next send request, if it noted one, and checks it in the order of §4
    /// item 4: a send in progress, no open connection, a `TxBuffer` out of reach, a `TxLength`
    /// larger than `TxBuffer`, whose elements `tx` counts once the first two checks passed; for a
    /// UDP socket then a `TxLength` larger than a datagram carries (§6 item 3). A refusal shows at
    /// the next write. What the program asked of a connection that has ended since the write that
    /// showed it ends with that end, all of it, which the next write shows, so that no later
    /// connection gets any. After an online change, the requests wait until the program calls the
    /// block again, which binds its buffers (§4 items 5 and 6). What a scan asked of a block of the
    /// SysSocket layer is one request, of the last `TxLength` (§14 item 2).
    pub fn take_request(
        &mut self,
        inputs: &Inputs,
        tx: impl FnOnce() -> Result<usize, OutOfReach>,
    ) -> Option<Request> {
        if self.changed && !self.called(inputs) {
            return None;
        }
        if inputs.requests.wrapping_sub(self.taken) >= RESTARTED {
            self.taken = 0;
        }
        if inputs.requests == self.taken {
            return None;
        }
        self.taken = if self.sys_socket || self.unseen_end.is_some() {
            inputs.requests
        } else {
            self.taken.wrapping_add(1)
        };
        if self.unseen_end.is_some() {
            return Some(Request::Settled);
        }
        let length = usize::try_from(inputs.tx_length).unwrap_or(usize::MAX);
        let refusal = if self.sending >= self.most_sends() {
            Some(Failure::send_busy())
        } else if !self.connected {
            Some(Failure::not_connected())
        } else {
            match tx() {
                Err(why) => Some(Failure::no_buffer(BufferName::Tx, why.why())),
                Ok(len) if length > len => {
                    Some(Failure::tx_length_too_large(inputs.tx_length, len))
                }
                Ok(_) if self.kind == BlockKind::UdpSocket && inputs.tx_length > DATAGRAM_MAX => {
                    Some(Failure::datagram_too_large(inputs.tx_length))
                }
                Ok(_) => None,
            }
        };
        if let Some(refusal) = refusal {
            self.fail(refusal);
            return Some(Request::Settled);
        }
        // A UDP socket sends a datagram without bytes, as UDP allows (§6 item 3).
        if inputs.tx_length == 0 && self.kind != BlockKind::UdpSocket {
            self.done = true;
            self.error = None;
            return Some(Request::Settled);
        }
        let id = self.next_send;
        self.next_send = self.next_send.wrapping_add(1);
        self.sending += 1;
        Some(Request::Send { id, len: length })
    }

    /// Whether the program called the block since the runtime last wrote it: only then does the
    /// runtime write it (§4 item 2).
    #[must_use]
    pub fn called(&self, inputs: &Inputs) -> bool {
        self.written != Some(inputs.calls)
    }

    /// Notes an online change, the block's count of calls being `calls` in the new program: the
    /// block is written again, and its requests taken, once the program calls it there, as its
    /// buffers are out of reach until then (§4 items 2, 5 and 6).
    pub fn program_changed(&mut self, calls: u32) {
        self.written = Some(calls);
        self.changed = true;
    }

    /// Notes that `RxBuffer` is out of reach, for `why` (§4 item 5).
    pub fn rx_out_of_reach(&mut self, why: OutOfReach) {
        self.fail(Failure::no_buffer(BufferName::Rx, why.why()));
    }

    /// The outputs a write puts into the block, `received` bytes having been written into its
    /// `RxBuffer`: `Done` shows a send done since the last write for this write only, and a block
    /// of the SysSocket layer so a send that failed while it stayed open (§14 item 2). The end of
    /// the connection that the last write showed comes before what came after it (§4 item 2).
    pub fn write(&mut self, inputs: &Inputs, received: u32) -> Outputs {
        self.written = Some(inputs.calls);
        self.changed = false;
        let end = self.unseen_end.take();
        self.shown_connected = self.connected && end.is_none();
        if let Some(end) = end {
            return Outputs {
                connected: false,
                received,
                busy: false,
                done: core::mem::take(&mut self.done),
                error: true,
                error_id: end.cause(),
                last_error: end.text().to_string(),
                state: match self.target {
                    Some(_) => self.ended_state(),
                    None => LinkState::Disabled,
                },
                client: None,
            };
        }
        let error = self.error.as_ref().map(Failure::cause);
        if self.sys_socket && self.connected {
            self.error = None;
        }
        Outputs {
            connected: self.connected,
            received,
            busy: self.sending >= self.most_sends(),
            done: core::mem::take(&mut self.done),
            error: error.is_some(),
            error_id: error.unwrap_or(Cause::None),
            last_error: self.last_error().to_string(),
            state: self.state,
            client: self.peer,
        }
    }

    /// The block's state, which its link shows (§9).
    #[must_use]
    pub const fn state(&self) -> LinkState {
        self.state
    }

    /// The block's `LastError`, which its link shows (§9).
    #[must_use]
    pub fn last_error(&self) -> &str {
        self.latest.as_ref().map_or("", Failure::text)
    }

    /// The cause of the block's `LastError`, which its link's latest error gives (§7); `None`
    /// before the block's first failure.
    #[must_use]
    pub fn last_cause(&self) -> Cause {
        self.latest.as_ref().map_or(Cause::None, Failure::cause)
    }

    /// How many sends are in progress.
    #[must_use]
    pub const fn sending(&self) -> u32 {
        self.sending
    }

    /// The connection is down, or never came, for `failure`, the block showing `state`: a send in
    /// progress ends with the failure's cause (§4 item 4).
    fn down(&mut self, state: LinkState, failure: Failure) {
        self.connected = false;
        self.peer = None;
        self.state = state;
        self.sending = 0;
        self.fail(failure);
    }

    fn fail(&mut self, failure: Failure) {
        self.latest = Some(failure.clone());
        self.error = Some(failure);
    }
}

#[cfg(test)]
mod server_tests;
#[cfg(test)]
mod sys_socket_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod udp_tests;
