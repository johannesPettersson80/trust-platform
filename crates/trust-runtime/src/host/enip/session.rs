//! One EtherNet/IP session to a controller (specification 50 §2): the TCP connection, the
//! registered session, and each CIP request sent through `Unconnected_Send` to the controller's
//! slot. Every wait has a deadline, and a failure says why in the words of §7.

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpStream, ToSocketAddrs};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use trust_enip::{cip, encap, Error as CodecError, Writer};
use trust_runtime_core::sockets::cause::Failure as NetworkFailure;
use trust_runtime_core::sockets::{AddressCheck, NameCheck, SocketAllowList};

use super::failure::{of_codec, Failure};

/// The longest request the session builds: a message of 480 bytes of CIP data with its wrappers
/// fits well inside it (§2 item 6).
const REQUEST_BUFFER: usize = 1_024;
/// A socket option's `EINVAL` (`WSAEINVAL` on Windows).
const INVALID_ARGUMENT: i32 = if cfg!(windows) { 10_022 } else { 22 };

/// What `[runtime.sockets] connect` allows, which a message block's attempts read when they
/// start, so that a changed list applies at once (specification 49 §3 item 5).
#[derive(Debug, Clone, Default)]
pub struct Allow(Arc<Mutex<SocketAllowList>>);

impl Allow {
    /// The list `list` gives.
    #[must_use]
    pub fn new(list: SocketAllowList) -> Self {
        Self(Arc::new(Mutex::new(list)))
    }

    /// Takes `list` for the attempts that follow.
    pub fn set(&self, list: SocketAllowList) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = list;
    }

    /// The list as it is now.
    #[must_use]
    pub fn get(&self) -> SocketAllowList {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// Where a session goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// The controller's address, or its Ethernet module's: an IPv4 address or a host name.
    pub host: String,
    /// The TCP port.
    pub port: u16,
    /// The controller's slot in the chassis.
    pub slot: u8,
}

/// The session: an open connection and the handle that the controller gave.
#[derive(Debug)]
pub struct Session {
    stream: TcpStream,
    handle: u32,
    target: Target,
    timeout: Duration,
    context: u64,
    /// Whether a point sent a request in this turn of the worker.
    pub(super) exchanged: bool,
    buffer: Vec<u8>,
    opened: Instant,
    /// When it last sent a request.
    asked: Instant,
}

impl Session {
    /// Connects to `target` and registers a session, all before `deadline`; `timeout` is the time
    /// the texts name when it passes. A message block's `allow` is its `[runtime.sockets]
    /// connect`; a cyclic connection has none, for `enip.toml` is itself the engineer's list (§3).
    ///
    /// # Errors
    ///
    /// Why it did not open, as one of the causes of §7: the list, the name, the connection, the
    /// session.
    pub fn open(
        target: &Target,
        deadline: Instant,
        timeout: Duration,
        allow: Option<&Allow>,
    ) -> Result<Self, Failure> {
        let addresses = addresses(target, allow, deadline, timeout)?;
        let mut last = None;
        let mut stream = None;
        for address in addresses {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                break;
            }
            let socket = SocketAddr::V4(SocketAddrV4::new(address, target.port));
            match TcpStream::connect_timeout(&socket, remaining) {
                Ok(connected) => {
                    stream = Some(connected);
                    break;
                }
                Err(error) => {
                    last = Some(Failure::connect(&error, &target.host, target.port, timeout));
                }
            }
        }
        let Some(stream) = stream else {
            return Err(last.unwrap_or_else(|| {
                Failure::connect(
                    &io::Error::from(io::ErrorKind::TimedOut),
                    &target.host,
                    target.port,
                    timeout,
                )
            }));
        };
        let mut session = Self::connected(stream, target, timeout)?;
        session.register(deadline)?;
        Ok(session)
    }

    /// Bound both directions before registration, even if the first deadline update fails.
    fn connected(stream: TcpStream, target: &Target, timeout: Duration) -> Result<Self, Failure> {
        stream
            .set_read_timeout(Some(timeout))
            .and_then(|()| stream.set_write_timeout(Some(timeout)))
            .and_then(|()| crate::s7::keep_alive(&stream))
            .map_err(|error| Failure::lost(&error, &target.host, target.port, timeout))?;
        // A request is a few bytes that must not wait to be gathered with the next (no Nagle).
        let _ = stream.set_nodelay(true);
        Ok(Self {
            stream,
            handle: 0,
            target: target.clone(),
            timeout,
            context: 0,
            exchanged: false,
            buffer: vec![0; REQUEST_BUFFER],
            opened: Instant::now(),
            asked: Instant::now(),
        })
    }

    /// The session handle the controller gave.
    #[must_use]
    pub fn handle(&self) -> u32 {
        self.handle
    }

    /// Where the session goes.
    #[must_use]
    pub fn target(&self) -> &Target {
        &self.target
    }

    /// How long the session has been open.
    #[must_use]
    pub fn open_for(&self) -> Duration {
        self.opened.elapsed()
    }

    /// How long ago the session last sent something.
    pub(super) fn quiet_for(&self) -> Duration {
        self.asked.elapsed()
    }

    /// A turn without a request still notices a controller that closed the connection (§5 item 6).
    pub(super) fn check_idle(&self) -> Result<(), Failure> {
        if !self.exchanged {
            crate::s7::peek_idle(&self.stream, &self.target.host, self.target.port)
                .map_err(|error| Failure::from_network(&error))?;
        }
        Ok(())
    }

    fn register(&mut self, deadline: Instant) -> Result<(), Failure> {
        let context = self.next_context();
        let length = encap::register_session(&mut self.buffer, context).map_err(|error| {
            Failure::bad_input(&format!("the registration does not fit: {error}"))
        })?;
        self.send(length, deadline)?;
        let frame = self.read_frame(deadline)?;
        self.handle = encap::registered(&frame)
            .map_err(|error| of_codec(&error, &self.target.host, self.target.port))?;
        Ok(())
    }

    fn next_context(&mut self) -> [u8; 8] {
        self.context += 1;
        self.context.to_le_bytes()
    }

    /// Sends a CIP request through `Unconnected_Send` to the controller's slot and waits for its
    /// reply: the CIP reply's bytes. `embedded` writes the request itself. A reply of a CIP
    /// error is a reply: the caller reads its status.
    ///
    /// # Errors
    ///
    /// The connection's failures, for which the session is to be dropped: no reply within the
    /// deadline, a connection that ended, a reply that is not EtherNet/IP.
    pub fn exchange(
        &mut self,
        deadline: Instant,
        embedded: impl FnOnce(&mut Writer<'_>) -> Result<(), CodecError>,
    ) -> Result<Vec<u8>, Failure> {
        let context = self.next_context();
        let (handle, slot) = (self.handle, self.target.slot);
        let length = encap::send_rr_data(&mut self.buffer, handle, context, |w| {
            cip::unconnected_send(w, slot, embedded)
        })
        .map_err(|error| Failure::bad_input(&format!("the request does not fit: {error}")))?;
        self.send(length, deadline)?;
        self.exchanged = true;
        let frame = self.read_frame(deadline)?;
        if frame.get(12..20) != Some(&context[..]) {
            return Err(Failure::bad_reply(
                &self.target.host,
                self.target.port,
                &"it does not echo the request's context",
            ));
        }
        encap::rr_data(&frame, handle)
            .map(<[u8]>::to_vec)
            .map_err(|error| of_codec(&error, &self.target.host, self.target.port))
    }

    /// Ends the session and closes the connection. Nothing is reported: the session is over.
    pub fn close(mut self) {
        let context = self.next_context();
        if let Ok(length) = encap::unregister_session(&mut self.buffer, self.handle, context) {
            let deadline = Instant::now() + Duration::from_millis(200);
            let _ = self.send(length, deadline);
        }
        let _ = self.stream.shutdown(std::net::Shutdown::Both);
    }

    /// macOS can refuse a timeout update with `EINVAL` after a reset. Keep the previous finite
    /// timeout in that case so the read or write reports the connection's failure (§7).
    fn update_timeout(
        &self,
        deadline: Instant,
        set: fn(&TcpStream, Option<Duration>) -> io::Result<()>,
    ) -> Result<(), Failure> {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(self.no_reply());
        }
        match set(&self.stream, Some(remaining)) {
            Err(error) if error.raw_os_error() != Some(INVALID_ARGUMENT) => Err(self.lost(&error)),
            _ => Ok(()),
        }
    }

    /// Writes the first `length` bytes of the buffer before `deadline`.
    fn send(&mut self, length: usize, deadline: Instant) -> Result<(), Failure> {
        self.update_timeout(deadline, TcpStream::set_write_timeout)?;
        self.asked = Instant::now();
        self.stream
            .write_all(&self.buffer[..length])
            .map_err(|error| self.lost(&error))
    }

    /// Reads the next frame, its header and then its data, before `deadline`.
    fn read_frame(&mut self, deadline: Instant) -> Result<Vec<u8>, Failure> {
        let mut header = [0u8; encap::HEADER_LEN];
        self.read_exactly(&mut header, deadline)?;
        let total = encap::frame_len(&header).unwrap_or(encap::HEADER_LEN);
        let mut frame = header.to_vec();
        frame.resize(total, 0);
        self.read_exactly(&mut frame[encap::HEADER_LEN..], deadline)?;
        Ok(frame)
    }

    fn read_exactly(&mut self, bytes: &mut [u8], deadline: Instant) -> Result<(), Failure> {
        let mut done = 0;
        while done < bytes.len() {
            self.update_timeout(deadline, TcpStream::set_read_timeout)?;
            match self.stream.read(&mut bytes[done..]) {
                Ok(0) => {
                    return Err(Failure::from_network(&NetworkFailure::closed_by_peer(
                        &self.target.host,
                        self.target.port,
                    )))
                }
                Ok(count) => done += count,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(self.lost(&error)),
            }
        }
        Ok(())
    }

    fn no_reply(&self) -> Failure {
        Failure::no_reply(&self.target.host, self.target.port, self.timeout)
    }

    fn lost(&self, error: &io::Error) -> Failure {
        Failure::lost(error, &self.target.host, self.target.port, self.timeout)
    }
}

/// The addresses the attempt may reach for the target (§3): an IPv4 address that `allow` allows,
/// or those a name resolves to before `deadline` that it allows; a name that cannot be allowed
/// is refused without being resolved.
fn addresses(
    target: &Target,
    allow: Option<&Allow>,
    deadline: Instant,
    timeout: Duration,
) -> Result<Vec<Ipv4Addr>, Failure> {
    let (host, port) = (target.host.as_str(), target.port);
    let list = allow.map(Allow::get);
    if let Ok(address) = host.parse::<Ipv4Addr>() {
        if let Some(list) = &list {
            match list.check_address(address, port) {
                AddressCheck::Allowed => {}
                AddressCheck::NotListed => return Err(Failure::not_allowed(host, port)),
                AddressCheck::Broadcast => {
                    return Err(Failure::from_network(&NetworkFailure::broadcast(address)));
                }
                AddressCheck::NoDestination => {
                    return Err(Failure::from_network(&NetworkFailure::no_destination(
                        address,
                    )));
                }
            }
        }
        return Ok(vec![address]);
    }
    let check = list
        .as_ref()
        .map_or(NameCheck::Allowed, |list| list.check_name(host, port));
    if check == NameCheck::Refused {
        return Err(Failure::not_allowed(host, port));
    }
    // The operating system's resolver blocks, so it runs on a thread of its own.
    let (sender, receiver) = mpsc::channel();
    let name = host.to_string();
    thread::spawn(move || {
        let found = (name.as_str(), port)
            .to_socket_addrs()
            .map(Iterator::collect::<Vec<_>>);
        let _ = sender.send(found);
    });
    let wait = deadline.saturating_duration_since(Instant::now());
    let found = match receiver.recv_timeout(wait) {
        Err(_) => return Err(Failure::cannot_resolve(host, Some(timeout))),
        Ok(Err(_)) => return Err(Failure::cannot_resolve(host, None)),
        Ok(Ok(found)) => found,
    };
    let resolved: Vec<Ipv4Addr> = found
        .into_iter()
        .filter_map(|address| match address {
            SocketAddr::V4(address) => Some(*address.ip()),
            SocketAddr::V6(_) => None,
        })
        .collect();
    if resolved.is_empty() {
        return Err(Failure::cannot_resolve(host, None));
    }
    let allowed: Vec<Ipv4Addr> = match &list {
        Some(list) => resolved
            .into_iter()
            .filter(|address| list.allows_resolved(check, *address, port))
            .collect(),
        None => resolved,
    };
    if allowed.is_empty() {
        return Err(Failure::not_allowed(host, port));
    }
    Ok(allowed)
}

#[cfg(test)]
mod tests;
