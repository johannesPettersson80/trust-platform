//! A simulated Logix controller for the driver's tests: a TCP server on the loopback that speaks
//! the encapsulation and the CIP of specification 50 §2 as a controller does, with the tags the
//! test gives it. It is also included by the driver's integration tests, so it uses nothing of
//! this crate but `trust_enip`.

#![allow(dead_code, missing_docs)]

use std::collections::BTreeMap;
use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use trust_enip::cip::{self, service, Parts, Request, Routed};
use trust_enip::encap::{self, command};
use trust_enip::logix::{DataType, TagRequest};
use trust_enip::path::{self, Segment};
use trust_enip::{Error, Writer};

/// A tag of the simulated controller.
#[derive(Debug, Clone)]
pub struct FakeTag {
    pub ty: DataType,
    /// The bytes of one element.
    pub element: usize,
    /// The bytes of every element.
    pub data: Vec<u8>,
    pub writable: bool,
}

/// How the simulated controller behaves.
#[derive(Debug, Clone)]
pub struct Settings {
    /// The only slot the routing module reaches.
    pub slot: u8,
    /// The encapsulation status that `RegisterSession` is answered with; none accepts.
    pub refuse_session: Option<u32>,
    /// Whether `SendRRData` is never answered.
    pub silent: bool,
    /// The most bytes of tag data in one reply: more is a partial transfer.
    pub max_data: usize,
    /// Ends the connection, without a reply, at this many `SendRRData` requests; none never.
    pub hang_up_at: Option<u32>,
    /// Simulates a controller restart after this reply so a reconnect must restore the outputs.
    pub close_after: Option<u32>,
    /// How long each `SendRRData` waits for its answer, as a busy controller's does.
    pub delay: Duration,
}

#[derive(Debug)]
struct Inner {
    tags: BTreeMap<String, FakeTag>,
    settings: Settings,
    /// What the controller was asked, in order: `register`, `unregister`, and each service with its
    /// tag, for example `read_tag Speed`, `multi 3`, `write_fragmented Big@8`.
    log: Vec<String>,
    requests: u32,
}

/// The simulated controller, which serves until it is dropped.
pub struct Controller {
    port: u16,
    inner: Arc<Mutex<Inner>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Controller {
    /// A controller on a free loopback port whose routing module reaches `slot`.
    pub fn start(slot: u8) -> Self {
        Self::start_on(slot, 0)
    }

    /// A controller on loopback port `port`, 0 for a free one, whose routing module reaches
    /// `slot`.
    pub fn start_on(slot: u8, port: u16) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", port)).expect("a free loopback port");
        listener
            .set_nonblocking(true)
            .expect("a non-blocking listener");
        let port = listener.local_addr().expect("an address").port();
        let inner = Arc::new(Mutex::new(Inner {
            tags: BTreeMap::new(),
            settings: Settings {
                slot,
                refuse_session: None,
                silent: false,
                max_data: 400,
                hang_up_at: None,
                close_after: None,
                delay: Duration::ZERO,
            },
            log: Vec::new(),
            requests: 0,
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let (inner, stop) = (Arc::clone(&inner), Arc::clone(&stop));
            thread::spawn(move || accept(&listener, &inner, &stop))
        };
        Self {
            port,
            inner,
            stop,
            thread: Some(thread),
        }
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// Adds a tag of `count` elements of `ty`, `element` bytes each, holding `data`.
    pub fn add(&self, name: &str, ty: DataType, element: usize, data: Vec<u8>, writable: bool) {
        self.lock().tags.insert(
            name.to_string(),
            FakeTag {
                ty,
                element,
                data,
                writable,
            },
        );
    }

    /// The bytes of tag `name` now.
    pub fn bytes(&self, name: &str) -> Option<Vec<u8>> {
        self.lock().tags.get(name).map(|tag| tag.data.clone())
    }

    /// Replaces the bytes of tag `name`, as the controller's program would.
    pub fn set_bytes(&self, name: &str, data: Vec<u8>) {
        if let Some(tag) = self.lock().tags.get_mut(name) {
            tag.data = data;
        }
    }

    pub fn remove(&self, name: &str) {
        self.lock().tags.remove(name);
    }

    pub fn settings(&self, change: impl FnOnce(&mut Settings)) {
        change(&mut self.lock().settings);
    }

    /// Ends the connection at the next `SendRRData` request, without a reply.
    pub fn hang_up_next(&self) {
        let mut inner = self.lock();
        inner.settings.hang_up_at = Some(inner.requests + 1);
    }

    /// What the controller was asked, in order.
    pub fn log(&self) -> Vec<String> {
        self.lock().log.clone()
    }

    /// How often `entry` is in the log.
    pub fn count(&self, entry: &str) -> usize {
        self.lock().log.iter().filter(|line| *line == entry).count()
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for Controller {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn lock(inner: &Mutex<Inner>) -> MutexGuard<'_, Inner> {
    inner.lock().unwrap_or_else(PoisonError::into_inner)
}

fn accept(listener: &TcpListener, inner: &Arc<Mutex<Inner>>, stop: &Arc<AtomicBool>) {
    let mut served = Vec::new();
    while !stop.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, _)) => {
                let (inner, stop) = (Arc::clone(inner), Arc::clone(stop));
                served.push(thread::spawn(move || serve(stream, &inner, &stop)));
            }
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(2));
            }
            Err(_) => break,
        }
    }
    for connection in served {
        let _ = connection.join();
    }
}

/// The next frame of the stream; none when it ended or the controller stops.
fn read_frame(stream: &mut TcpStream, stop: &AtomicBool) -> Option<Vec<u8>> {
    let mut header = [0u8; encap::HEADER_LEN];
    read_all(stream, &mut header, stop)?;
    let total = encap::frame_len(&header)?;
    let mut frame = header.to_vec();
    frame.resize(total, 0);
    read_all(stream, &mut frame[encap::HEADER_LEN..], stop)?;
    Some(frame)
}

fn read_all(stream: &mut TcpStream, bytes: &mut [u8], stop: &AtomicBool) -> Option<()> {
    let mut done = 0;
    while done < bytes.len() {
        if stop.load(Ordering::SeqCst) {
            return None;
        }
        match stream.read(&mut bytes[done..]) {
            Ok(0) => return None,
            Ok(count) => done += count,
            Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(_) => return None,
        }
    }
    Some(())
}

/// One connection: its frames until it ends.
fn serve(mut stream: TcpStream, inner: &Mutex<Inner>, stop: &AtomicBool) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(20)));
    let session = 0x1122_3344_u32;
    while let Some(frame) = read_frame(&mut stream, stop) {
        let Ok((header, data)) = encap::parse(&frame) else {
            return;
        };
        let mut buf = [0u8; 8192];
        let mut close_after = false;
        let reply = match header.command {
            command::REGISTER_SESSION => {
                lock(inner).log.push(String::from("register"));
                let refused = lock(inner).settings.refuse_session;
                let (handle, status) = match refused {
                    Some(status) => (0, status),
                    None => (session, 0),
                };
                encap::message(
                    &mut buf,
                    command::REGISTER_SESSION,
                    handle,
                    status,
                    header.context,
                    |w| {
                        w.u16(1)?;
                        w.u16(0)
                    },
                )
            }
            command::UNREGISTER_SESSION => {
                lock(inner).log.push(String::from("unregister"));
                return;
            }
            command::SEND_RR_DATA => {
                let (silent, hang_up, delay) = {
                    let mut inner = lock(inner);
                    inner.requests += 1;
                    close_after = inner.settings.close_after == Some(inner.requests);
                    (
                        inner.settings.silent,
                        inner.settings.hang_up_at == Some(inner.requests),
                        inner.settings.delay,
                    )
                };
                if hang_up {
                    return;
                }
                if silent {
                    continue;
                }
                thread::sleep(delay);
                if header.session != session {
                    // A controller refuses a handle it did not give.
                    encap::message(
                        &mut buf,
                        command::SEND_RR_DATA,
                        header.session,
                        encap::status::INVALID_SESSION,
                        header.context,
                        |_| Ok(()),
                    )
                } else {
                    let Some(answer) = answer(inner, data) else {
                        return;
                    };
                    encap::send_rr_data(&mut buf, session, header.context, |w| w.bytes(&answer))
                }
            }
            _ => return,
        };
        let Ok(length) = reply else {
            return;
        };
        if stream.write_all(&buf[..length]).is_err() {
            return;
        }
        if close_after {
            for tag in lock(inner).tags.values_mut() {
                tag.data.fill(0);
            }
            return;
        }
    }
}

/// The CIP reply to the `SendRRData` data `data`: an `Unconnected_Send`, whose route the routing
/// module follows and whose embedded request the controller answers directly.
fn answer(inner: &Mutex<Inner>, data: &[u8]) -> Option<Vec<u8>> {
    let cip_bytes = encap::unconnected_data(data).ok()?;
    let request = Request::parse(cip_bytes).ok()?;
    let routed = Routed::parse(&request).ok()?;
    let slot = lock(inner).settings.slot;
    if routed.slot() != Some(slot) {
        // The routing module's own refusal: connection failure, link address not valid.
        return reply(request.service, 0x01, &[0x0312], |_| Ok(()));
    }
    let embedded = Request::parse(routed.embedded).ok()?;
    Some(handle(inner, &embedded))
}

/// The bytes of a reply to `service` with the statuses and the data `data` writes.
fn reply(
    service: u8,
    status: u8,
    ext: &[u16],
    data: impl FnOnce(&mut Writer<'_>) -> Result<(), Error>,
) -> Option<Vec<u8>> {
    let mut buf = [0u8; 4096];
    let mut w = Writer::new(&mut buf);
    cip::write_reply(&mut w, service, status, ext, data).ok()?;
    Some(w.written().to_vec())
}

/// The reply to one request of the Message Router.
fn handle(inner: &Mutex<Inner>, request: &Request<'_>) -> Vec<u8> {
    if request.service == service::MULTIPLE_SERVICE_PACKET {
        let Ok(parts) = Parts::parse(request.data) else {
            return reply(request.service, 0x13, &[], |_| Ok(())).unwrap_or_default();
        };
        lock(inner).log.push(format!("multi {}", parts.len()));
        let mut replies = Vec::new();
        for index in 0..parts.len() {
            let part = parts.get(index).unwrap_or_default();
            replies.push(match Request::parse(part) {
                Ok(one) => handle_tag(inner, &one),
                Err(_) => Vec::new(),
            });
        }
        // Logix answers 0x1E when a service embedded in the packet failed.
        let failed = replies
            .iter()
            .any(|bytes| bytes.get(2).is_some_and(|s| *s != 0 && *s != 6));
        let status = if failed { 0x1E } else { 0 };
        let count = u16::try_from(replies.len()).unwrap_or(0);
        return reply(request.service, status, &[], |w| {
            cip::write_replies(w, count, |index, w| w.bytes(&replies[index]))
        })
        .unwrap_or_default();
    }
    handle_tag(inner, request)
}

/// The tag's name that a path gives.
fn name_of(path: &[u8]) -> String {
    let mut name = String::new();
    for segment in path::segments(path).flatten() {
        match segment {
            Segment::Symbol(symbol) => {
                if !name.is_empty() {
                    name.push('.');
                }
                name.push_str(&String::from_utf8_lossy(symbol));
            }
            Segment::Member(index) => name.push_str(&format!("[{index}]")),
            _ => {}
        }
    }
    name
}

fn handle_tag(inner: &Mutex<Inner>, request: &Request<'_>) -> Vec<u8> {
    let service = request.service;
    let refuse =
        |status: u8, ext: &[u16]| reply(service, status, ext, |_| Ok(())).unwrap_or_default();
    let Ok(Some(tag_request)) = TagRequest::parse(request) else {
        // Service not supported.
        return refuse(0x08, &[]);
    };
    let mut inner = lock(inner);
    match tag_request {
        TagRequest::Read {
            path,
            elements,
            offset,
            fragmented,
        } => {
            let name = name_of(path);
            let kind = if fragmented {
                "read_fragmented"
            } else {
                "read_tag"
            };
            let entry = if fragmented {
                format!("{kind} {name}@{offset}")
            } else {
                format!("{kind} {name}")
            };
            inner.log.push(entry);
            let max = inner.settings.max_data;
            let Some(tag) = inner.tags.get(&name) else {
                return refuse(0x04, &[]);
            };
            let wanted = usize::from(elements) * tag.element;
            if wanted > tag.data.len() {
                return refuse(0xFF, &[0x2105]);
            }
            let Ok(offset) = usize::try_from(offset) else {
                return refuse(0xFF, &[0x2104]);
            };
            if offset > wanted {
                return refuse(0xFF, &[0x2104]);
            }
            let rest = &tag.data[offset..wanted];
            let part = &rest[..rest.len().min(max)];
            let status = if part.len() < rest.len() { 0x06 } else { 0 };
            reply(service, status, &[], |w| {
                tag.ty.write(w)?;
                w.bytes(part)
            })
            .unwrap_or_default()
        }
        TagRequest::Write {
            path,
            ty,
            elements,
            offset,
            data,
            fragmented,
        } => {
            let name = name_of(path);
            let entry = if fragmented {
                format!("write_fragmented {name}@{offset}")
            } else {
                format!("write_tag {name}")
            };
            inner.log.push(entry);
            let Some(tag) = inner.tags.get_mut(&name) else {
                return refuse(0x04, &[]);
            };
            if !tag.writable {
                return refuse(0x0F, &[]);
            }
            if ty != tag.ty {
                return refuse(0xFF, &[0x2107]);
            }
            let wanted = usize::from(elements) * tag.element;
            let (Ok(offset), true) = (usize::try_from(offset), wanted <= tag.data.len()) else {
                return refuse(0xFF, &[0x2105]);
            };
            if offset + data.len() > wanted || (!fragmented && data.len() != wanted) {
                return refuse(0xFF, &[0x2104]);
            }
            tag.data[offset..offset + data.len()].copy_from_slice(data);
            reply(service, 0, &[], |_| Ok(())).unwrap_or_default()
        }
    }
}
