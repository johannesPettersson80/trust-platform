//! Where the members of a socket block that the runtime reads and writes lie, and how it finds the
//! blocks of a program and reads and writes their members (specification 49 §2 item 2). The three
//! blocks have members of their own: a client's `Host`, a server's `LocalHost` and `ClientHost`, a
//! UDP socket's `LocalPort`, `RemoteHost` and `FromHost`; a member that the block's type lacks is
//! none.

use smol_str::SmolStr;
use trust_runtime_core::native::image::{type_kind, Image, TypeRecord};
use trust_runtime_core::native::memory::Place;
use trust_runtime_core::sockets::buffer::{self, Buffer, OutOfReach, IN_OUT_SIZE};
use trust_runtime_core::sockets::client::{BlockKind, LinkState};

use super::super::program_access::{Located, ProgramRead, ProgramWrite, Walk};
use crate::value::{EnumValue, Value};

/// The client block the runtime runs (§4).
const CLIENT_BLOCK: &str = "Comm.TcpClient";
/// The server block the runtime runs (§5).
const SERVER_BLOCK: &str = "Comm.TcpServer";
/// The UDP block the runtime runs (§6).
const UDP_BLOCK: &str = "Comm.UdpSocket";
/// Most blocks run.
const MAX_BLOCKS: usize = 1_000;

/// Where the members of a block that the runtime reads and writes lie, each by its declared name;
/// a member the block's type lacks is none.
#[derive(Debug, Clone, Copy)]
pub(super) struct Members {
    pub(super) enable: Option<Located>,
    pub(super) host: Option<Located>,
    pub(super) local_host: Option<Located>,
    pub(super) port: Option<Located>,
    pub(super) local_port: Option<Located>,
    pub(super) remote_host: Option<Located>,
    pub(super) remote_port: Option<Located>,
    pub(super) timeout: Option<Located>,
    pub(super) retry_time: Option<Located>,
    pub(super) keep_alive: Option<Located>,
    pub(super) rx_buffer: Option<Located>,
    pub(super) tx_buffer: Option<Located>,
    pub(super) connected: Option<Located>,
    pub(super) ready: Option<Located>,
    pub(super) client_host: Option<Located>,
    pub(super) client_port: Option<Located>,
    pub(super) from_host: Option<Located>,
    pub(super) from_port: Option<Located>,
    pub(super) truncated: Option<Located>,
    pub(super) received: Option<Located>,
    pub(super) busy: Option<Located>,
    pub(super) done: Option<Located>,
    pub(super) error: Option<Located>,
    pub(super) error_id: Option<Located>,
    pub(super) last_error: Option<Located>,
    pub(super) state: Option<Located>,
    /// The SysSocket layer's outputs and its input, which only the layer's derived blocks have,
    /// `SockConnection` its TCP blocks alone (specification 49 §14 item 2).
    pub(super) sock_result: Option<Located>,
    pub(super) sock_writes: Option<Located>,
    pub(super) sock_connection: Option<Located>,
    pub(super) sock_hold: Option<Located>,
    pub(super) calls: Option<Located>,
    pub(super) send_requests: Option<Located>,
    pub(super) send_length: Option<Located>,
}

impl Members {
    /// The members of the block at `at`, compared without case. In a block without `SockResult`, a
    /// member with another name of the layer's is the program's own (§14 item 2).
    pub(super) fn of<P: ProgramRead + ?Sized>(program: &P, at: &Located) -> Self {
        let member = |name: &str| program.member(at, name);
        let sock_result = member("SockResult");
        let of_layer = |name: &str| sock_result.as_ref().and_then(|_| member(name));
        Self {
            enable: member("Enable"),
            host: member("Host"),
            local_host: member("LocalHost"),
            port: member("Port"),
            local_port: member("LocalPort"),
            remote_host: member("RemoteHost"),
            remote_port: member("RemotePort"),
            timeout: member("Timeout"),
            retry_time: member("RetryTime"),
            keep_alive: member("KeepAlive"),
            rx_buffer: member("RxBuffer"),
            tx_buffer: member("TxBuffer"),
            connected: member("Connected"),
            ready: member("Ready"),
            client_host: member("ClientHost"),
            client_port: member("ClientPort"),
            from_host: member("FromHost"),
            from_port: member("FromPort"),
            truncated: member("Truncated"),
            received: member("Received"),
            busy: member("Busy"),
            done: member("Done"),
            error: member("Error"),
            error_id: member("ErrorID"),
            last_error: member("LastError"),
            state: member("State"),
            sock_writes: of_layer("SockWrites"),
            sock_connection: of_layer("SockConnection"),
            sock_hold: of_layer("SockHold"),
            sock_result,
            calls: member("Calls"),
            send_requests: member("SendRequests"),
            send_length: member("SendLength"),
        }
    }

    /// Whether the block is one of the SysSocket layer, which its output `SockResult` tells (§14
    /// item 2).
    pub(super) fn sys_socket(&self) -> bool {
        self.sock_result.is_some()
    }

    /// The outputs the runtime writes, each by its declared name (§4 item 2, §5, §6, §14 item 2):
    /// those that the block's type lacks are none, and a trace records no write of them (§11).
    pub(super) fn outputs(&self) -> [(&'static str, Option<Located>); 17] {
        [
            ("Connected", self.connected),
            ("Ready", self.ready),
            ("ClientHost", self.client_host),
            ("ClientPort", self.client_port),
            ("FromHost", self.from_host),
            ("FromPort", self.from_port),
            ("Truncated", self.truncated),
            ("Received", self.received),
            ("Busy", self.busy),
            ("Done", self.done),
            ("Error", self.error),
            ("ErrorID", self.error_id),
            ("LastError", self.last_error),
            ("State", self.state),
            ("SockResult", self.sock_result),
            ("SockWrites", self.sock_writes),
            ("SockConnection", self.sock_connection),
        ]
    }

    /// The member that holds where the block connects, listens or receives: a client's `Host`, or
    /// the `LocalHost` of a server and of a UDP socket (§4 item 1, §5 item 1, §6 item 1).
    pub(super) fn address_host(&self, kind: BlockKind) -> Option<Located> {
        match kind {
            BlockKind::TcpClient => self.host,
            BlockKind::TcpServer | BlockKind::UdpSocket => self.local_host,
        }
    }

    /// The member that holds the port the block connects to, listens on or receives on: `Port`, or
    /// a UDP socket's `LocalPort`.
    pub(super) fn address_port(&self, kind: BlockKind) -> Option<Located> {
        match kind {
            BlockKind::TcpClient | BlockKind::TcpServer => self.port,
            BlockKind::UdpSocket => self.local_port,
        }
    }
}

/// A link state's name and value in `Comm.LinkState` (specification 42 §3).
pub(super) fn state_of(state: LinkState) -> (&'static str, i64) {
    let value = match state {
        LinkState::Connecting => 1,
        LinkState::Connected => 2,
        LinkState::Failed => 4,
        LinkState::Disabled => 5,
    };
    (state.name(), value)
}

/// The value `name`, `value` of the enumeration `type_name`.
pub(super) fn enumerated(type_name: &SmolStr, name: &str, value: i64) -> Value {
    Value::Enum(Box::new(EnumValue::from_canonical_parts(
        type_name.clone(),
        SmolStr::new(name),
        value,
    )))
}

/// The buffer the in-out member at `member` names, after the checks of a dereference (§2 item 5).
pub(in crate::runtime) fn buffer_at<P: ProgramRead + ?Sized>(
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

/// Whether the program's types hold any of the blocks: a program without the Comm library is not
/// searched.
pub(super) fn declares_block(image: &Image<'_>) -> bool {
    image.table::<TypeRecord>().is_ok_and(|types| {
        types.iter().any(|record| {
            record.kind == type_kind::FUNCTION_BLOCK
                && image.string(record.name).is_some_and(|name| {
                    [CLIENT_BLOCK, SERVER_BLOCK, UDP_BLOCK]
                        .iter()
                        .any(|block| name.eq_ignore_ascii_case(block))
                })
        })
    })
}

/// Every instance of any of the blocks or of a block derived from one, at any depth of the
/// program, with its path and its kind, in declaration order, at most [`MAX_BLOCKS`]; a block's
/// own members are not searched.
pub(super) fn blocks_of<P: ProgramRead + ?Sized>(
    program: &P,
) -> Vec<(SmolStr, Located, BlockKind)> {
    let mut found = Vec::new();
    program.instances(&mut |path, at| {
        let kind = [
            (SERVER_BLOCK, BlockKind::TcpServer),
            (CLIENT_BLOCK, BlockKind::TcpClient),
            (UDP_BLOCK, BlockKind::UdpSocket),
        ]
        .into_iter()
        .find(|(name, _)| program.is_a(&at, name))
        .map(|(_, kind)| kind);
        let Some(kind) = kind else {
            return Walk::Descend;
        };
        found.push((SmolStr::new(path), at, kind));
        if found.len() >= MAX_BLOCKS {
            Walk::Stop
        } else {
            Walk::Skip
        }
    });
    found
}

/// The value at the member `at`, when the block has it and it reads.
pub(in crate::runtime) fn read<P: ProgramRead + ?Sized>(
    program: &P,
    at: Option<Located>,
) -> Option<Value> {
    program.read_at(&at?).ok()
}

/// The count at the member `at`; 0 when it does not read as one.
pub(in crate::runtime) fn count<P: ProgramRead + ?Sized>(program: &P, at: Option<Located>) -> u32 {
    match read(program, at) {
        Some(Value::UDInt(count)) => count,
        _ => 0,
    }
}

/// The text at the member `at`, without the spaces around it; empty when the block lacks it or it
/// does not read as text.
pub(super) fn text_at<P: ProgramRead + ?Sized>(program: &P, at: Option<Located>) -> String {
    match read(program, at) {
        Some(Value::String(text)) => text.trim().to_string(),
        _ => String::new(),
    }
}

/// The port at the member `at`; 0 when it does not read as one.
pub(super) fn port_at<P: ProgramRead + ?Sized>(program: &P, at: Option<Located>) -> u16 {
    match read(program, at) {
        Some(Value::UInt(port)) => port,
        _ => 0,
    }
}

/// Writes a member the block declares through the runtime's checks. A member the runtime refuses
/// keeps its value; the block shows the rest.
pub(in crate::runtime) fn write(program: &mut dyn ProgramWrite, at: Option<Located>, value: Value) {
    if let Some(at) = at {
        let _ = program.write_at(&at, &value);
    }
}
