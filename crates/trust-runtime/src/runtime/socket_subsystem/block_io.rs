//! What the runtime reads from a socket block and writes into it between the scans (specification
//! 49 §4 items 2 to 4, §5 item 4, §6 items 2 and 3): the inputs its calls left, the send requests
//! it takes, the bytes or the datagram it receives into `RxBuffer`, and the outputs. A UDP socket
//! receives one datagram a write and sends each request as one datagram to `RemoteHost` and
//! `RemotePort` as they stand when the runtime takes it.

use smol_str::SmolStr;
use trust_runtime_core::sockets::buffer::{Buffer, OutOfReach};
use trust_runtime_core::sockets::cause::{BufferName, Failure, TEXT_LENGTH};
use trust_runtime_core::sockets::client::{BlockKind, Event, Inputs, Outputs, Request};
use trust_runtime_core::sockets::codesys;
use trust_runtime_core::sockets::udp::Delivery;

use super::super::program_access::{ProgramRead, ProgramWrite};
use super::connection::Connection;
use super::members::{buffer_at, count, enumerated, port_at, read, state_of, text_at, write};
use super::{written, Block, Times, Written, DEFAULT_KEEP_ALIVE_MILLIS, DEFAULT_MILLIS};
use crate::value::{Duration as PlcTime, Value};

impl Block {
    /// What the program's calls left in the block (§4 item 1); a server's host is its `LocalHost`
    /// (§5 item 1), and a UDP socket's host and port its `LocalHost` and `LocalPort` (§6 item 1).
    pub(super) fn inputs<P: ProgramRead + ?Sized>(&self, program: &P) -> Inputs {
        let members = &self.members;
        Inputs {
            calls: count(program, members.calls),
            enable: matches!(read(program, members.enable), Some(Value::Bool(true))),
            host: text_at(program, members.address_host(self.kind)),
            port: port_at(program, members.address_port(self.kind)),
            requests: count(program, members.send_requests),
            tx_length: count(program, members.send_length),
        }
    }

    /// The block's `Timeout`, `RetryTime` and `KeepAlive` (§4 item 1, §8 item 6); a UDP socket has
    /// no `Timeout` and no `KeepAlive`, so it takes the default `Timeout` for its sends' name
    /// resolution (§6 item 3).
    pub(super) fn times<P: ProgramRead + ?Sized>(&self, program: &P) -> Times {
        let time = |member: Option<_>, default: i64| match read(program, member) {
            Some(Value::Time(time)) => time,
            _ => PlcTime::from_millis(default),
        };
        Times {
            timeout: time(self.members.timeout, DEFAULT_MILLIS),
            retry: time(self.members.retry_time, DEFAULT_MILLIS),
            keep_alive: time(self.members.keep_alive, DEFAULT_KEEP_ALIVE_MILLIS),
        }
    }

    /// A UDP socket's `RemoteHost` and `RemotePort` as the program's calls left them, none for a
    /// socket without a `RemoteHost` (§8 item 4); none for a TCP block.
    pub(super) fn remote_of<P: ProgramRead + ?Sized>(&self, program: &P) -> Option<(String, u16)> {
        if self.kind != BlockKind::UdpSocket {
            return None;
        }
        let host = text_at(program, self.members.remote_host);
        (!host.is_empty()).then(|| (host, port_at(program, self.members.remote_port)))
    }

    /// Takes the block's send requests in their order, each checked as §4 item 4 says (and §6 item
    /// 3), and hands those that pass to the connection, their bytes read from `TxBuffer` now. A
    /// UDP socket's datagram goes to the `RemoteHost` and `RemotePort` that stand now.
    pub(super) fn send(&mut self, program: &mut dyn ProgramWrite, inputs: &Inputs) {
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
            let remote = (self.kind == BlockKind::UdpSocket).then(|| {
                (
                    text_at(&*program, self.members.remote_host),
                    port_at(&*program, self.members.remote_port),
                )
            });
            match &self.connection {
                Some(connection) if program.read_bytes(buffer.area, buffer.offset, &mut bytes) => {
                    match remote {
                        Some((host, port)) => connection.send_to(id, bytes, host, port),
                        None => connection.send(id, bytes),
                    }
                }
                _ => self.client.note(Event::SendFailed(
                    id,
                    Failure::no_buffer(BufferName::Tx, OutOfReach::OutsideArea.why()),
                )),
            }
        }
    }

    /// Writes the bytes that arrived into `RxBuffer`, as many as it holds, from its first element:
    /// how many (§4 item 3); a UDP socket writes the oldest datagram, cut to the buffer, and says
    /// where it came from (§6 item 2). A buffer out of reach receives nothing, and its bytes
    /// wait, but those of a connection that has ended (§4 item 5). `written`, when given, takes the bytes, by the variable the buffer names
    /// (§11). A write that shows the end of a connection brings none of another's bytes (§4 item 2),
    /// and one of a block of the SysSocket layer whose `SockHold` is TRUE brings none at all (§14
    /// item 2).
    pub(super) fn receive(
        &mut self,
        program: &mut dyn ProgramWrite,
        written: Option<&mut Vec<Written>>,
    ) -> (u32, Delivery) {
        let held = self.client.holds_bytes()
            || read(&*program, self.members.sock_hold) == Some(Value::Bool(true));
        let Some(connection) = self.connection.as_ref().filter(|_| !held) else {
            return (0, Delivery::default());
        };
        let buffer = match buffer_at(&*program, self.members.rx_buffer) {
            Ok(buffer) => buffer,
            Err(why) => {
                connection.drop_left();
                self.client.rx_out_of_reach(why);
                return (0, Delivery::default());
            }
        };
        let keep = written.is_some();
        let mut kept = Vec::new();
        let mut delivery = Delivery::default();
        let count = if self.kind == BlockKind::UdpSocket {
            connection.receive_datagram(|datagram| {
                let (found, fits) = Delivery::of(datagram.from, datagram.data.len(), buffer.len);
                let bytes = &datagram.data[..fits];
                let delivered = program.write_bytes(buffer.area, buffer.offset, bytes);
                if delivered {
                    delivery = found;
                    if keep {
                        kept.extend_from_slice(bytes);
                    }
                }
                delivered
            });
            usize::try_from(delivery.received).unwrap_or(usize::MAX)
        } else {
            connection.receive(buffer.len, |bytes| {
                let delivered = program.write_bytes(buffer.area, buffer.offset, bytes);
                if delivered && keep {
                    kept.extend_from_slice(bytes);
                }
                delivered
            })
        };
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
        (u32::try_from(count).unwrap_or(u32::MAX), delivery)
    }

    /// Writes `outputs` into the block's outputs, through the runtime's checks, and for a UDP
    /// socket where the datagram it received came from (§6 item 2).
    pub(super) fn write(
        &self,
        program: &mut dyn ProgramWrite,
        outputs: &Outputs,
        delivery: &Delivery,
    ) {
        let members = &self.members;
        write(program, members.connected, Value::Bool(outputs.connected));
        write(program, members.ready, Value::Bool(outputs.connected));
        if self.kind == BlockKind::TcpServer {
            let (host, port) = outputs.client.map_or_else(
                || (SmolStr::default(), 0),
                |client| (SmolStr::new(client.ip().to_string()), client.port()),
            );
            write(program, members.client_host, Value::String(host));
            write(program, members.client_port, Value::UInt(port));
        }
        if self.kind == BlockKind::UdpSocket {
            let (host, port) = delivery.from.map_or_else(
                || (SmolStr::default(), 0),
                |from| (SmolStr::new(from.ip().to_string()), from.port()),
            );
            write(program, members.truncated, Value::Bool(delivery.truncated));
            write(program, members.from_host, Value::String(host));
            write(program, members.from_port, Value::UInt(port));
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
        let last_error: String = outputs.last_error.chars().take(TEXT_LENGTH).collect();
        write(
            program,
            members.last_error,
            Value::String(SmolStr::new(last_error)),
        );
        if let Some(type_name) = &self.state_type {
            let (name, value) = state_of(outputs.state);
            write(program, members.state, enumerated(type_name, name, value));
        }
        // A block of the SysSocket layer says what its write means as a CODESYS result, which write
        // it was and the number of its connection (§14 item 2); no other block has these outputs.
        write(
            program,
            members.sock_result,
            Value::UDInt(codesys::result(outputs)),
        );
        write(program, members.sock_writes, Value::UDInt(self.writes));
        let number = self.connection.as_ref().map_or(0, Connection::seen);
        write(program, members.sock_connection, Value::ULInt(number));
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
}
