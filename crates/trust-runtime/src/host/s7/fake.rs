//! A CPU stand-in on 127.0.0.1 for the driver's tests (specification 51 §13 item 3): it answers as
//! an S7-300 and an S7-1500 do, including their refusals: an ISO connection refused or closed, a
//! PUT/GET request refused with error 0x8104, a missing data block, an address out of range and a
//! request left unanswered. It reads the requests with a parser of its own, byte by byte as §10
//! gives them, so that the driver's frames are checked against a second reading of the
//! specification and not against the driver's own.
//! It is also included by the driver's integration tests, so it uses nothing of this crate.

#![allow(dead_code, missing_docs)]

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

/// The area codes of an item.
pub(crate) const INPUTS: u8 = 0x81;
pub(crate) const OUTPUTS: u8 = 0x82;
pub(crate) const FLAGS: u8 = 0x83;
pub(crate) const DATA_BLOCK: u8 = 0x84;

/// What the stand-in does with an ISO connection request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Iso {
    /// Confirms it.
    Accept,
    /// Answers with a disconnect request, as a CPU does for TSAPs it does not know.
    Refuse,
    /// Closes the TCP connection, as a CPU without a free connection does.
    Close,
}

/// How the stand-in behaves; a test changes it while the stand-in runs.
#[derive(Debug, Clone)]
pub(crate) struct Behaviour {
    /// The PDU size it takes: 240 for an S7-300, 480 or 960 for an S7-1500.
    pub pdu: u16,
    /// What it does with the ISO connection request.
    pub iso: Iso,
    /// Answers every read and write with this error class and code, as an S7-1200 or S7-1500 does
    /// while PUT/GET communication is not permitted: `(0x81, 0x04)`.
    pub header_error: Option<(u8, u8)>,
    /// Reads requests and answers none.
    pub silent: bool,
    /// Closes the connection after this many answered reads and writes.
    pub close_after: Option<usize>,
}

impl Default for Behaviour {
    fn default() -> Self {
        Self {
            pdu: 480,
            iso: Iso::Accept,
            header_error: None,
            silent: false,
            close_after: None,
        }
    }
}

/// One item of a request as the stand-in saw it: `(area, block, address in bits, length in bytes)`.
pub(crate) type SeenItem = (u8, u16, u32, u16);

/// What the stand-in saw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Seen {
    /// An ISO connection request with these TSAPs.
    Connect { local: u16, remote: u16 },
    /// A request to set up communication that asks for this PDU size.
    Setup { pdu: u16 },
    /// A read request, with its items.
    Read(Vec<SeenItem>),
    /// A write request, with its items and the bytes each carried.
    Write(Vec<(SeenItem, Vec<u8>)>),
}

struct Inner {
    stop: AtomicBool,
    behaviour: Mutex<Behaviour>,
    /// The areas, by `(area code, block)`; a missing block is no such object.
    memory: Mutex<HashMap<(u8, u16), Vec<u8>>>,
    seen: Mutex<Vec<Seen>>,
    connections: AtomicUsize,
    /// Each connection's TCP stream, so that a test can close them.
    streams: Mutex<Vec<TcpStream>>,
}

/// The stand-in: a listener on 127.0.0.1 with a thread for each connection.
pub(crate) struct FakeCpu {
    port: u16,
    inner: Arc<Inner>,
    accept: Option<JoinHandle<()>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl FakeCpu {
    /// Starts a stand-in that behaves as `behaviour` says, on a port of its own.
    pub(crate) fn start(behaviour: Behaviour) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port on 127.0.0.1");
        let port = listener.local_addr().expect("its address").port();
        listener
            .set_nonblocking(true)
            .expect("a listener that does not block");
        let inner = Arc::new(Inner {
            stop: AtomicBool::new(false),
            behaviour: Mutex::new(behaviour),
            memory: Mutex::new(HashMap::new()),
            seen: Mutex::new(Vec::new()),
            connections: AtomicUsize::new(0),
            streams: Mutex::new(Vec::new()),
        });
        let accepting = Arc::clone(&inner);
        let accept = std::thread::spawn(move || {
            let mut handlers = Vec::new();
            while !accepting.stop.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        // Some systems give the accepted stream the listener's mode.
                        let _ = stream.set_nonblocking(false);
                        accepting.connections.fetch_add(1, Ordering::Relaxed);
                        if let Ok(copy) = stream.try_clone() {
                            lock(&accepting.streams).push(copy);
                        }
                        let inner = Arc::clone(&accepting);
                        handlers.push(std::thread::spawn(move || serve(stream, &inner)));
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(5)),
                }
            }
            for handler in handlers {
                let _ = handler.join();
            }
        });
        Self {
            port,
            inner,
            accept: Some(accept),
        }
    }

    /// The port it listens on.
    pub(crate) const fn port(&self) -> u16 {
        self.port
    }

    /// Changes how it behaves from the next request on.
    pub(crate) fn behave(&self, change: impl FnOnce(&mut Behaviour)) {
        change(&mut lock(&self.inner.behaviour));
    }

    /// Gives `area` of `block` (0 for inputs, outputs and flags) these bytes.
    pub(crate) fn set(&self, area: u8, block: u16, bytes: &[u8]) {
        lock(&self.inner.memory).insert((area, block), bytes.to_vec());
    }

    /// The bytes of `area` of `block` now; empty for one the CPU does not have.
    pub(crate) fn get(&self, area: u8, block: u16) -> Vec<u8> {
        lock(&self.inner.memory)
            .get(&(area, block))
            .cloned()
            .unwrap_or_default()
    }

    /// Everything it saw, oldest first.
    pub(crate) fn seen(&self) -> Vec<Seen> {
        lock(&self.inner.seen).clone()
    }

    /// How many TCP connections it accepted.
    pub(crate) fn connections(&self) -> usize {
        self.inner.connections.load(Ordering::Relaxed)
    }

    /// Closes every open connection, as a CPU that restarts does.
    pub(crate) fn drop_connections(&self) {
        for stream in lock(&self.inner.streams).drain(..) {
            let _ = stream.shutdown(Shutdown::Both);
        }
    }

    /// Stops the CPU and returns once it has reset its one connection. Let the handler drop its
    /// copy first so that closing the last handle with `SO_LINGER` zero sends a reset.
    pub(crate) fn reset(mut self) {
        self.inner.stop.store(true, Ordering::Relaxed);
        let accept = self.accept.take().expect("the CPU is running");
        accept.join().expect("the connection handlers have stopped");
        assert_eq!(self.connections(), 1, "one connection to reset");
        let stream = lock(&self.inner.streams).pop().expect("an open connection");
        trust_test_support::reset_connection(stream);
    }
}

impl Drop for FakeCpu {
    fn drop(&mut self) {
        self.inner.stop.store(true, Ordering::Relaxed);
        self.drop_connections();
        if let Some(accept) = self.accept.take() {
            let _ = accept.join();
        }
    }
}

/// While running, shut down the connection even though the stand-in holds another handle.
/// On stop, leave the last handle to the stand-in so it can reset without first sending a FIN.
fn serve(mut stream: TcpStream, inner: &Inner) {
    serve_requests(&mut stream, inner);
    if !inner.stop.load(Ordering::Relaxed) {
        let _ = stream.shutdown(Shutdown::Both);
    }
}

/// Answers the packets of one connection until it ends or the stand-in stops.
fn serve_requests(stream: &mut TcpStream, inner: &Inner) {
    let _ = stream.set_read_timeout(Some(Duration::from_millis(50)));
    let mut answered = 0;
    while !inner.stop.load(Ordering::Relaxed) {
        let Some(packet) = read_packet(stream, inner) else {
            return;
        };
        if packet.len() < 7 {
            return;
        }
        let behaviour = lock(&inner.behaviour).clone();
        let reply = match packet[5] {
            0xE0 => connection_request(&packet, &behaviour, inner),
            0xF0 => {
                let reply = request(&packet[7..], &behaviour, inner);
                // Only reads and writes count: function 0x04 or 0x05, first byte of the parameters.
                if reply.is_some() && matches!(packet.get(17), Some(0x04 | 0x05)) {
                    answered += 1;
                }
                reply
            }
            _ => None,
        };
        match reply {
            Some(Reply::Packet(bytes)) => {
                if stream.write_all(&bytes).is_err() {
                    return;
                }
            }
            Some(Reply::Close) => return,
            None => {}
        }
        if behaviour.close_after.is_some_and(|limit| answered >= limit) {
            return;
        }
    }
}

/// What the stand-in does for a packet.
enum Reply {
    Packet(Vec<u8>),
    Close,
}

/// Reads one packet, whole; none when the connection ends or the stand-in stops.
fn read_packet(stream: &mut TcpStream, inner: &Inner) -> Option<Vec<u8>> {
    let mut header = [0u8; 4];
    fill(stream, &mut header, inner)?;
    let length = usize::from(u16::from_be_bytes([header[2], header[3]]));
    let mut packet = vec![0; length.max(4)];
    packet[..4].copy_from_slice(&header);
    fill(stream, &mut packet[4..], inner)?;
    Some(packet)
}

/// Fills `buffer`; none at the end of the stream, at an error or when the stand-in stops.
fn fill(stream: &mut TcpStream, buffer: &mut [u8], inner: &Inner) -> Option<()> {
    let mut filled = 0;
    while filled < buffer.len() {
        if inner.stop.load(Ordering::Relaxed) {
            return None;
        }
        match stream.read(&mut buffer[filled..]) {
            Ok(0) => return None,
            Ok(count) => filled += count,
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(_) => return None,
        }
    }
    Some(())
}

/// Answers an ISO connection request: a confirm that echoes the TSAPs, a disconnect request, or
/// nothing but the end of the connection.
fn connection_request(packet: &[u8], behaviour: &Behaviour, inner: &Inner) -> Option<Reply> {
    // The parameters after the 7 fixed bytes after TPKT: each is its code, its length and its bytes.
    let (mut local, mut remote) = (0, 0);
    let mut at = 11;
    while at + 2 <= packet.len() {
        let (code, length) = (packet[at], usize::from(packet[at + 1]));
        let value = packet.get(at + 2..at + 2 + length)?;
        if length == 2 {
            let tsap = u16::from_be_bytes([value[0], value[1]]);
            match code {
                0xC1 => local = tsap,
                0xC2 => remote = tsap,
                _ => {}
            }
        }
        at += 2 + length;
    }
    lock(&inner.seen).push(Seen::Connect { local, remote });
    match behaviour.iso {
        Iso::Close => Some(Reply::Close),
        Iso::Refuse => Some(Reply::Packet(vec![
            0x03, 0x00, 0x00, 0x0B, 0x06, 0x80, 0x00, 0x01, 0x00, 0x01, 0x00,
        ])),
        Iso::Accept => {
            let [lh, ll] = local.to_be_bytes();
            let [rh, rl] = remote.to_be_bytes();
            Some(Reply::Packet(vec![
                0x03, 0x00, 0x00, 0x16, 0x11, 0xD0, 0x00, 0x01, 0x00, 0x01, 0x00, 0xC0, 0x01, 0x0A,
                0xC1, 0x02, lh, ll, 0xC2, 0x02, rh, rl,
            ]))
        }
    }
}

/// A packet that carries an S7 PDU, with the data header `02 F0 80`.
fn packet(pdu: &[u8]) -> Reply {
    let length = u16::try_from(7 + pdu.len()).expect("a PDU that fits a packet");
    let mut bytes = vec![0x03, 0x00];
    bytes.extend_from_slice(&length.to_be_bytes());
    bytes.extend_from_slice(&[0x02, 0xF0, 0x80]);
    bytes.extend_from_slice(pdu);
    Reply::Packet(bytes)
}

/// An answer header: `32`, the type, the request's number, the lengths and the error.
fn header(
    kind: u8,
    reference: [u8; 2],
    parameters: usize,
    data: usize,
    error: (u8, u8),
) -> Vec<u8> {
    let parameters = u16::try_from(parameters).expect("parameters that fit");
    let data = u16::try_from(data).expect("data that fits");
    let mut bytes = vec![0x32, kind, 0x00, 0x00, reference[0], reference[1]];
    bytes.extend_from_slice(&parameters.to_be_bytes());
    bytes.extend_from_slice(&data.to_be_bytes());
    bytes.extend_from_slice(&[error.0, error.1]);
    bytes
}

/// Answers the S7 job `pdu`: the setup, a read or a write.
fn request(pdu: &[u8], behaviour: &Behaviour, inner: &Inner) -> Option<Reply> {
    if pdu.len() < 10 || pdu[0] != 0x32 || pdu[1] != 0x01 {
        return None;
    }
    let reference = [pdu[4], pdu[5]];
    let parameters = usize::from(u16::from_be_bytes([pdu[6], pdu[7]]));
    let data_length = usize::from(u16::from_be_bytes([pdu[8], pdu[9]]));
    let parameters = pdu.get(10..10 + parameters)?;
    let data = pdu.get(10 + parameters.len()..10 + parameters.len() + data_length)?;
    match parameters[0] {
        0xF0 => {
            let asked = u16::from_be_bytes([parameters[6], parameters[7]]);
            lock(&inner.seen).push(Seen::Setup { pdu: asked });
            let took = asked.min(behaviour.pdu).to_be_bytes();
            let mut bytes = header(0x03, reference, 8, 0, (0, 0));
            bytes.extend_from_slice(&[0xF0, 0x00, 0x00, 0x01, 0x00, 0x01, took[0], took[1]]);
            Some(packet(&bytes))
        }
        0x04 | 0x05 if behaviour.silent => {
            note_unanswered(parameters, inner);
            None
        }
        0x04 | 0x05 if behaviour.header_error.is_some() => {
            let error = behaviour.header_error?;
            note_unanswered(parameters, inner);
            Some(packet(&header(0x02, reference, 0, 0, error)))
        }
        0x04 => Some(packet(&read(parameters, reference, inner))),
        0x05 => Some(packet(&write(parameters, data, reference, inner))),
        _ => None,
    }
}

/// Notes a request that the stand-in does not serve: its items, and for a write no bytes.
fn note_unanswered(parameters: &[u8], inner: &Inner) {
    let seen = if parameters[0] == 0x04 {
        Seen::Read(items(parameters))
    } else {
        Seen::Write(
            items(parameters)
                .into_iter()
                .map(|item| (item, Vec::new()))
                .collect(),
        )
    };
    lock(&inner.seen).push(seen);
}

/// The items of a read or write request's `parameters`: `(area, block, address in bits, length)`.
fn items(parameters: &[u8]) -> Vec<SeenItem> {
    let count = usize::from(parameters[1]);
    (0..count)
        .map(|index| {
            let item = &parameters[2 + 12 * index..2 + 12 * (index + 1)];
            let length = u16::from_be_bytes([item[4], item[5]]);
            let block = u16::from_be_bytes([item[6], item[7]]);
            let address = u32::from_be_bytes([0, item[9], item[10], item[11]]);
            (item[8], block, address, length)
        })
        .collect()
}

/// Whether the item is a bit: its transport size is 1.
fn is_bit(parameters: &[u8], index: usize) -> bool {
    parameters[2 + 12 * index + 3] == 0x01
}

/// The bytes at `address` (in bits) of `area` of `block`, `length` of them: or the item's return
/// code, 0x0A for a block the CPU does not have and 0x05 for an address past its end.
fn load(inner: &Inner, (area, block, address, length): (u8, u16, u32, u16)) -> Result<Vec<u8>, u8> {
    let memory = lock(&inner.memory);
    let bytes = memory.get(&(area, block)).ok_or(0x0A_u8)?;
    let start = usize::try_from(address / 8).map_err(|_| 0x05_u8)?;
    bytes
        .get(start..start + usize::from(length))
        .map(<[u8]>::to_vec)
        .ok_or(0x05)
}

/// The answer to a read request.
fn read(parameters: &[u8], reference: [u8; 2], inner: &Inner) -> Vec<u8> {
    let items = items(parameters);
    lock(&inner.seen).push(Seen::Read(items.clone()));
    let mut data = Vec::new();
    for (index, item) in items.iter().enumerate() {
        match load(inner, *item) {
            Ok(bytes) => {
                let bit = is_bit(parameters, index);
                let (size, bits) = if bit { (0x03, 1) } else { (0x04, item.3 * 8) };
                let bytes = if bit {
                    // A bit comes as one byte, 0 or 1, from the addressed bit of its byte.
                    vec![(bytes[0] >> (item.2 % 8)) & 1]
                } else {
                    bytes
                };
                data.extend_from_slice(&[0xFF, size]);
                data.extend_from_slice(&bits.to_be_bytes());
                data.extend_from_slice(&bytes);
                if bytes.len() % 2 == 1 && index + 1 < items.len() {
                    data.push(0);
                }
            }
            Err(code) => data.extend_from_slice(&[code, 0x00, 0x00, 0x00]),
        }
    }
    let mut bytes = header(0x03, reference, 2, data.len(), (0, 0));
    bytes.extend_from_slice(&[0x04, parameters[1]]);
    bytes.extend_from_slice(&data);
    bytes
}

/// The answer to a write request: each item's code, after the bytes are stored.
fn write(parameters: &[u8], data: &[u8], reference: [u8; 2], inner: &Inner) -> Vec<u8> {
    let items = items(parameters);
    let mut at = 0;
    let mut carried = Vec::new();
    let mut codes = Vec::new();
    for (index, item) in items.iter().enumerate() {
        if data.get(at..at + 4).is_none() {
            codes.push(0x05);
            continue;
        }
        let bit = is_bit(parameters, index);
        let length = if bit { 1 } else { usize::from(item.3) };
        let bytes = data.get(at + 4..at + 4 + length).unwrap_or(&[]).to_vec();
        at += 4 + length;
        if length % 2 == 1 && index + 1 < items.len() {
            at += 1;
        }
        carried.push((*item, bytes.clone()));
        codes.push(store(inner, *item, &bytes, bit));
    }
    lock(&inner.seen).push(Seen::Write(carried));
    let mut bytes = header(0x03, reference, 2, codes.len(), (0, 0));
    bytes.extend_from_slice(&[0x05, parameters[1]]);
    bytes.extend_from_slice(&codes);
    bytes
}

/// Stores `bytes` at the item's address; the return code of the item.
fn store(
    inner: &Inner,
    (area, block, address, length): (u8, u16, u32, u16),
    bytes: &[u8],
    bit: bool,
) -> u8 {
    let mut memory = lock(&inner.memory);
    let Some(area_bytes) = memory.get_mut(&(area, block)) else {
        return 0x0A;
    };
    let Ok(start) = usize::try_from(address / 8) else {
        return 0x05;
    };
    let width = if bit { 1 } else { usize::from(length) };
    let Some(place) = area_bytes.get_mut(start..start + width) else {
        return 0x05;
    };
    if bit {
        let mask = 1u8 << (address % 8);
        place[0] = if bytes.first().is_some_and(|value| *value != 0) {
            place[0] | mask
        } else {
            place[0] & !mask
        };
    } else if let Some(bytes) = bytes.get(..width) {
        place.copy_from_slice(bytes);
    } else {
        return 0x05;
    }
    0xFF
}
