//! The rules of a `Comm.TcpClient` between its program's calls and its connection (specification
//! 49 §4, §9): when the runtime connects, closes and connects again; which send requests it starts
//! and which it refuses, in their order; and what each write puts into the block's outputs. The
//! runtime that runs the block does the network work and reaches the block's members; these rules
//! are the same on every runtime (§10 item 3).

use alloc::string::{String, ToString};
use core::net::SocketAddrV4;

use super::buffer::OutOfReach;
use super::cause::{BufferName, Cause, Failure};

/// A difference between the requests the block counted and those taken that only counters started
/// again give: the block's instance was started anew, and its count with it.
const RESTARTED: u32 = 1 << 20;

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
    /// The connection opened, between its ends.
    Connected(Ends),
    /// An attempt failed, for the failure's cause.
    Failed(Failure),
    /// The open connection ended, for the failure's cause, having carried the bytes.
    Ended(Failure, Carried),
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
    /// The send in progress.
    sending: Option<u32>,
    /// The number the next send takes.
    next_send: u32,
    /// Whether a send was done since the last write.
    done: bool,
    state: LinkState,
    connected: bool,
    /// The latest failure, until a connection opens or a send is done.
    error: Option<Failure>,
    last_error: String,
    /// An online change came since the last write: the block's buffers are out of reach until
    /// the program calls it again (§4 items 5 and 6).
    changed: bool,
}

impl Default for Client {
    fn default() -> Self {
        Self {
            written: None,
            started: false,
            target: None,
            taken: 0,
            sending: None,
            next_send: 0,
            done: false,
            state: LinkState::Disabled,
            connected: false,
            error: None,
            last_error: String::new(),
            changed: false,
        }
    }
}

impl Client {
    /// Whether the program has called the block since the resource started: before its first call
    /// a block does nothing (§4 item 1).
    pub fn started(&mut self, inputs: &Inputs) -> bool {
        self.started |= inputs.calls != 0;
        self.started
    }

    /// What the connection is to do after the inputs (§4 item 1): connect while `Enable` is TRUE,
    /// to the new address when `Host` or `Port` changed, and close when `Enable` is FALSE. A change
    /// ends a send in progress with `Aborted`.
    pub fn order(&mut self, inputs: &Inputs) -> Order {
        let wanted = inputs.enable.then(|| (inputs.host.clone(), inputs.port));
        if wanted == self.target {
            return Order::Keep;
        }
        if self.sending.take().is_some() {
            self.fail(if inputs.enable {
                Failure::aborted_by_address()
            } else {
                Failure::aborted_by_enable()
            });
        }
        self.target.clone_from(&wanted);
        self.connected = false;
        match wanted {
            Some((host, port)) => {
                self.state = LinkState::Connecting;
                Order::Connect { host, port }
            }
            None => {
                self.state = LinkState::Disabled;
                Order::Close
            }
        }
    }

    /// Notes what the connection did (§4, §9). A connection that opens or a send that is done ends
    /// the error; `LastError` keeps its text. A connection's end ends the send in progress with its
    /// cause, whether or not the connection had taken the send (§4 item 4).
    pub fn note(&mut self, event: Event) {
        match event {
            Event::Connected(_) if self.target.is_some() => {
                self.connected = true;
                self.state = LinkState::Connected;
                self.error = None;
            }
            Event::Failed(failure) | Event::Ended(failure, _) if self.target.is_some() => {
                self.connected = false;
                self.state = LinkState::Failed;
                self.sending = None;
                self.fail(failure);
            }
            Event::Sent(id) if self.sending == Some(id) => {
                self.sending = None;
                self.done = true;
                self.error = None;
            }
            Event::SendFailed(id, failure) if self.sending == Some(id) => {
                self.sending = None;
                self.fail(failure);
            }
            _ => {}
        }
    }

    /// Takes the block's next send request, if it noted one, and checks it in the order of §4
    /// item 4: a send in progress, no open connection, a `TxBuffer` out of reach, a `TxLength`
    /// larger than `TxBuffer`, whose elements `tx` counts once the first two checks passed. A
    /// refusal shows at the next write. After an online change, the requests wait until the
    /// program calls the block again, which binds its buffers (§4 items 5 and 6).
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
        self.taken = self.taken.wrapping_add(1);
        let length = usize::try_from(inputs.tx_length).unwrap_or(usize::MAX);
        let refusal = if self.sending.is_some() {
            Some(Failure::send_busy())
        } else if !self.connected {
            Some(Failure::not_connected())
        } else {
            match tx() {
                Err(why) => Some(Failure::no_buffer(BufferName::Tx, why.why())),
                Ok(len) if length > len => {
                    Some(Failure::tx_length_too_large(inputs.tx_length, len))
                }
                Ok(_) => None,
            }
        };
        if let Some(refusal) = refusal {
            self.fail(refusal);
            return Some(Request::Settled);
        }
        if inputs.tx_length == 0 {
            self.done = true;
            self.error = None;
            return Some(Request::Settled);
        }
        let id = self.next_send;
        self.next_send = self.next_send.wrapping_add(1);
        self.sending = Some(id);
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
    /// `RxBuffer`: `Done` shows a send done since the last write for this write only.
    pub fn write(&mut self, inputs: &Inputs, received: u32) -> Outputs {
        self.written = Some(inputs.calls);
        self.changed = false;
        Outputs {
            connected: self.connected,
            received,
            busy: self.sending.is_some(),
            done: core::mem::take(&mut self.done),
            error: self.error.is_some(),
            error_id: self.error.as_ref().map_or(Cause::None, Failure::cause),
            last_error: self.last_error.clone(),
            state: self.state,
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
        &self.last_error
    }

    /// The send in progress, which the connection's events name.
    #[must_use]
    pub const fn sending(&self) -> Option<u32> {
        self.sending
    }

    fn fail(&mut self, failure: Failure) {
        self.last_error = failure.text().to_string();
        self.error = Some(failure);
    }
}

#[cfg(test)]
mod tests;
