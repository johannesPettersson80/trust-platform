//! Where the members of a socket block lie, and what the runtime reads of them and writes into
//! them (specification 49 §4 item 2 and §5). The block's own body counts its calls and send
//! requests; the runtime finds the rest by the members' declared names.

use alloc::string::{String, ToString};
use core::time::Duration;

use smol_str::SmolStr;
use trust_runtime_core::native::memory::Place;
use trust_runtime_core::sockets::buffer::{self, Buffer, OutOfReach, IN_OUT_SIZE};
use trust_runtime_core::sockets::cause::TEXT_LENGTH;
use trust_runtime_core::sockets::client::{BlockKind, Inputs, LinkState, Outputs};
use trust_runtime_core::sockets::link::Timing;
use trust_runtime_core::sockets::udp::Delivery;
use trust_runtime_core::value::{format_user_value, Duration as PlcTime, EnumValue, Value};

use super::program::{BlockProgram, BlockStructure, Located};

/// A `Timeout` or `RetryTime` the block left unset reads as five seconds, and a `KeepAlive` as
/// thirty (specification 49 §4 item 1, §8 item 6).
const DEFAULT_MILLIS: i64 = 5_000;
const DEFAULT_KEEP_ALIVE_MILLIS: i64 = 30_000;

/// Where the members of a block that the runtime reads and writes lie, each by its declared name;
/// a member the block's type lacks is none.
#[derive(Debug, Clone, Copy)]
pub(super) struct Members {
    enable: Option<Located>,
    host: Option<Located>,
    local_host: Option<Located>,
    port: Option<Located>,
    local_port: Option<Located>,
    timeout: Option<Located>,
    retry_time: Option<Located>,
    keep_alive: Option<Located>,
    remote_host: Option<Located>,
    remote_port: Option<Located>,
    pub(super) rx_buffer: Option<Located>,
    pub(super) tx_buffer: Option<Located>,
    connected: Option<Located>,
    ready: Option<Located>,
    client_host: Option<Located>,
    client_port: Option<Located>,
    from_host: Option<Located>,
    from_port: Option<Located>,
    truncated: Option<Located>,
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
    pub(super) fn of<S: BlockStructure + ?Sized>(program: &S, at: &Located) -> Self {
        let member = |name: &str| program.member(at, name);
        Self {
            enable: member("Enable"),
            host: member("Host"),
            local_host: member("LocalHost"),
            port: member("Port"),
            local_port: member("LocalPort"),
            timeout: member("Timeout"),
            retry_time: member("RetryTime"),
            keep_alive: member("KeepAlive"),
            remote_host: member("RemoteHost"),
            remote_port: member("RemotePort"),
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
            calls: member("Calls"),
            send_requests: member("SendRequests"),
            send_length: member("SendLength"),
        }
    }

    /// What the program's calls left in the block (§4 item 1); a server's host is its `LocalHost`
    /// (§5 item 1), and a UDP socket's host and port its `LocalHost` and `LocalPort` (§6 item 1).
    pub(super) fn inputs<P: BlockProgram + ?Sized>(&self, program: &P, kind: BlockKind) -> Inputs {
        let (host, port) = match kind {
            BlockKind::TcpClient => (self.host, self.port),
            BlockKind::TcpServer => (self.local_host, self.port),
            BlockKind::UdpSocket => (self.local_host, self.local_port),
        };
        Inputs {
            calls: count(program, self.calls),
            enable: matches!(read(program, self.enable), Some(Value::Bool(true))),
            host: match read(program, host) {
                Some(Value::String(host)) => host.trim().to_string(),
                _ => String::new(),
            },
            port: match read(program, port) {
                Some(Value::UInt(port)) => port,
                _ => 0,
            },
            requests: count(program, self.send_requests),
            tx_length: count(program, self.send_length),
        }
    }

    /// The timing of the block's attempts from its `Timeout`, `RetryTime` and `KeepAlive` (§4
    /// item 1, §8 item 6): `Timeout` and `RetryTime` each at least the shortest the runtime
    /// takes; `KeepAlive` in whole seconds, rounded up, at most 32,767 s, and no probes for
    /// `T#0s` or less.
    pub(super) fn timing<P: BlockProgram + ?Sized>(&self, program: &P) -> Timing {
        let time = |member: Option<Located>, default: i64| match read(program, member) {
            Some(Value::Time(time)) => time,
            _ => PlcTime::from_millis(default),
        };
        let length = |time: PlcTime| {
            u64::try_from(time.as_nanos()).map_or(Duration::ZERO, Duration::from_nanos)
        };
        let timeout = time(self.timeout, DEFAULT_MILLIS);
        Timing::new(
            length(timeout),
            format_user_value(&Value::Time(timeout)),
            length(time(self.retry_time, DEFAULT_MILLIS)),
            length(time(self.keep_alive, DEFAULT_KEEP_ALIVE_MILLIS)),
        )
    }

    /// The block's `KeepAlive` as the program gave it (§8 item 6), which the diagnosis words.
    pub(super) fn keep_alive_given<P: BlockProgram + ?Sized>(&self, program: &P) -> PlcTime {
        match read(program, self.keep_alive) {
            Some(Value::Time(time)) => time,
            _ => PlcTime::from_millis(DEFAULT_KEEP_ALIVE_MILLIS),
        }
    }

    /// A UDP socket's `RemoteHost`, without the spaces around it, and `RemotePort`, as the
    /// program's calls left them (§6 item 3).
    pub(super) fn remote<P: BlockProgram + ?Sized>(&self, program: &P) -> (String, u16) {
        let host = match read(program, self.remote_host) {
            Some(Value::String(host)) => host.trim().to_string(),
            _ => String::new(),
        };
        let port = match read(program, self.remote_port) {
            Some(Value::UInt(port)) => port,
            _ => 0,
        };
        (host, port)
    }

    /// The enumeration its `State` is of, which a written value names.
    pub(super) fn state_type<P: BlockProgram + ?Sized>(&self, program: &P) -> Option<SmolStr> {
        enum_type(program, self.state)
    }

    /// The enumeration its `ErrorID` is of, which a written value names.
    pub(super) fn error_type<P: BlockProgram + ?Sized>(&self, program: &P) -> Option<SmolStr> {
        enum_type(program, self.error_id)
    }

    /// Writes `outputs` into the block's outputs, through the runtime's checks: a member the
    /// runtime refuses keeps its value, and the block shows the rest. A UDP socket's datagram
    /// outputs show the datagram this write gave the block, or a write that found none (§6 item
    /// 2).
    pub(super) fn write<P: BlockProgram + ?Sized>(
        &self,
        program: &mut P,
        outputs: &Outputs,
        delivery: &Delivery,
        kind: BlockKind,
        state_type: Option<&SmolStr>,
        error_type: Option<&SmolStr>,
    ) {
        write(program, self.connected, &Value::Bool(outputs.connected));
        write(program, self.ready, &Value::Bool(outputs.connected));
        if kind == BlockKind::TcpServer {
            let (host, port) = outputs.client.map_or_else(
                || (SmolStr::default(), 0),
                |client| (SmolStr::new(client.ip().to_string()), client.port()),
            );
            write(program, self.client_host, &Value::String(host));
            write(program, self.client_port, &Value::UInt(port));
        }
        if kind == BlockKind::UdpSocket {
            let (host, port) = delivery.from.map_or_else(
                || (SmolStr::default(), 0),
                |from| (SmolStr::new(from.ip().to_string()), from.port()),
            );
            write(program, self.truncated, &Value::Bool(delivery.truncated));
            write(program, self.from_host, &Value::String(host));
            write(program, self.from_port, &Value::UInt(port));
        }
        write(program, self.received, &Value::UDInt(outputs.received));
        write(program, self.busy, &Value::Bool(outputs.busy));
        write(program, self.done, &Value::Bool(outputs.done));
        write(program, self.error, &Value::Bool(outputs.error));
        if let Some(type_name) = error_type {
            let cause = outputs.error_id;
            write(
                program,
                self.error_id,
                &enumerated(type_name, cause.name(), cause.value()),
            );
        }
        let text: String = outputs.last_error.chars().take(TEXT_LENGTH).collect();
        write(program, self.last_error, &Value::String(SmolStr::new(text)));
        if let Some(type_name) = state_type {
            let (name, value) = state_of(outputs.state);
            write(program, self.state, &enumerated(type_name, name, value));
        }
    }
}

/// The enumeration type of the member at `member`, which a written value names.
fn enum_type<P: BlockProgram + ?Sized>(program: &P, member: Option<Located>) -> Option<SmolStr> {
    match read(program, member) {
        Some(Value::Enum(value)) => Some(value.type_name().clone()),
        _ => None,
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
    Value::Enum(alloc::boxed::Box::new(EnumValue::from_canonical_parts(
        type_name.clone(),
        SmolStr::new(name),
        value,
    )))
}

/// The buffer the in-out member at `member` names, after the checks of a dereference (§2 item 5).
pub(super) fn buffer_at<P: BlockProgram + ?Sized>(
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

/// The value at the member `at`, when the block has it and it reads.
pub(super) fn read<P: BlockProgram + ?Sized>(program: &P, at: Option<Located>) -> Option<Value> {
    program.read_at(&at?).ok()
}

/// The count at the member `at`; 0 when it does not read as one.
pub(super) fn count<P: BlockProgram + ?Sized>(program: &P, at: Option<Located>) -> u32 {
    match read(program, at) {
        Some(Value::UDInt(count)) => count,
        _ => 0,
    }
}

/// Writes a member the block declares through the runtime's checks. A member the runtime refuses
/// keeps its value; the block shows the rest.
fn write<P: BlockProgram + ?Sized>(program: &mut P, at: Option<Located>, value: &Value) {
    if let Some(at) = at {
        let _ = program.write_at(&at, value);
    }
}
