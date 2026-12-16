//! The worker thread of a computer's `modbus-tcp` driver: the transport that carries the shared
//! exchange's bytes over a `std::net::TcpStream`, so that connections and round trips happen on the
//! worker and never on the scan (specification 11 §6.5). The worker asks the exchange for its next
//! step with `poll`, connects, sends, reads and closes as the exchange says, and tells it what
//! happened with `connected`, `received` and `failed`; it decides nothing itself. It holds the
//! shared lock only while it calls the exchange, never while it waits for the network.
//!
//! The connection is non-blocking, and no read or write on it waits with a time limit: on Windows
//! a connection whose blocking receive or send ran out of time is in an indeterminate state and
//! should be closed (Microsoft, `SO_RCVTIMEO` and `SO_SNDTIMEO`), while the worker keeps its
//! connection from one request to the next (specification 11 §6.5, "Connections that wait for
//! bytes"; checklist G507).

use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::sync::{MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use trust_runtime_services::io_drivers::modbus::ModbusPoll;

use super::{Shared, State};

/// The bytes of the largest Modbus TCP frame, `trust_modbus::tcp::MAX_ADU_LEN`: the 7 bytes of the
/// MBAP header and a PDU of at most 253 (Modbus Messaging on TCP/IP V1.0b §3.1.3). The exchange
/// writes each request into a buffer of this size, and a read takes at most one frame.
const FRAME_BYTES: usize = 260;

/// The pause before the worker looks at the connection again when the bytes it waits for did not
/// come yet, or the connection took no byte of a request: a response reaches the exchange at most
/// this long after it arrived, and the worker sees a stop as soon.
const LOOK: Duration = Duration::from_millis(1);

/// What the exchange is told when a read gives no bytes: the server closed the connection, in the
/// words of the chips' network.
const CLOSED: &str = "the server closed the connection";

/// Carries the exchange of `shared` until the driver asks the worker to stop: one step of the
/// exchange at a time, with the connection that the exchange asked for, if it is open.
pub(super) fn run(shared: &Shared) {
    let timeout = Duration::from_millis(u64::from(shared.lock().exchange.params().timeout_ms));
    let mut frame = [0_u8; FRAME_BYTES];
    let mut incoming = [0_u8; FRAME_BYTES];
    let mut stream: Option<TcpStream> = None;
    while let Some(step) = next_step(shared, &mut frame, stream.is_some()) {
        match step {
            ModbusPoll::Connect(address) => {
                let opened =
                    TcpStream::connect_timeout(&address.socket, timeout).and_then(configure);
                let mut state = shared.lock();
                match opened {
                    Ok(opened) => {
                        stream = Some(opened);
                        state.exchange.connected();
                    }
                    Err(error) => state.exchange.failed(shared.now_ms(), &error.to_string()),
                }
                shared.to_scan.notify_all();
            }
            ModbusPoll::Send(len) => {
                let sent = match (stream.as_mut(), frame.get(..len)) {
                    (Some(open), Some(request)) => send(open, request, timeout),
                    _ => Err(ErrorKind::NotConnected.into()),
                };
                if let Err(error) = sent {
                    shared
                        .lock()
                        .exchange
                        .failed(shared.now_ms(), &error.to_string());
                    shared.to_scan.notify_all();
                }
            }
            ModbusPoll::Close => {
                // The exchange gave the connection up, which failed the request on its way, such
                // as a response past `timeout_ms`: a scan that waits for it can take the failure.
                stream = None;
                shared.to_scan.notify_all();
            }
            ModbusPoll::Wait(_) => {
                if let Some(open) = stream.as_mut() {
                    receive(shared, open, &mut incoming);
                }
            }
        }
    }
}

/// The exchange's next step for the worker, or `None` when the driver asks the worker to stop.
/// While the exchange has nothing to carry, the worker waits here for the scan or for the time the
/// exchange gives, such as the end of a backoff; with the connection open, a wait with a time is a
/// request on the wire, whose response the worker reads (`open` says whether it is).
fn next_step(shared: &Shared, frame: &mut [u8; FRAME_BYTES], open: bool) -> Option<ModbusPoll> {
    let mut state = shared.lock();
    loop {
        if state.stop {
            return None;
        }
        let now = shared.now_ms();
        match state.exchange.poll(now, frame) {
            ModbusPoll::Wait(None) => state = wait(shared, state, None),
            ModbusPoll::Wait(Some(until)) if !open => {
                let left = Duration::from_millis(until.saturating_sub(now));
                state = wait(shared, state, Some(left));
            }
            step => return Some(step),
        }
    }
}

/// Waits for the scan or for the driver's drop, at most `timeout` when it is given.
fn wait<'a>(
    shared: &'a Shared,
    state: MutexGuard<'a, State>,
    timeout: Option<Duration>,
) -> MutexGuard<'a, State> {
    match timeout {
        Some(timeout) => {
            shared
                .to_worker
                .wait_timeout(state, timeout)
                .unwrap_or_else(PoisonError::into_inner)
                .0
        }
        None => shared
            .to_worker
            .wait(state)
            .unwrap_or_else(PoisonError::into_inner),
    }
}

/// Reads what came on `open` for the request on the wire and hands it to the exchange: the bytes
/// that came, or the connection's failure. When nothing came yet, the worker pauses for [`LOOK`]
/// and tells the exchange nothing; the next step lets it see its own deadline, the time at which it
/// gives the response up.
fn receive(shared: &Shared, open: &mut TcpStream, incoming: &mut [u8; FRAME_BYTES]) {
    let read = open.read(incoming);
    let mut state = shared.lock();
    match read {
        Ok(0) => state.exchange.failed(shared.now_ms(), CLOSED),
        Ok(count) => {
            let bytes = incoming.get(..count).unwrap_or_default();
            state.exchange.received(shared.now_ms(), bytes);
        }
        Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {
            drop(state);
            thread::sleep(LOOK);
            return;
        }
        Err(error) => state.exchange.failed(shared.now_ms(), &error.to_string()),
    }
    shared.to_scan.notify_all();
}

/// Writes the whole `request` to `open`, looking again every [`LOOK`] while the connection takes
/// no byte of it; a request that the connection did not take within `timeout` failed rather than
/// blocking the worker.
fn send(open: &mut TcpStream, request: &[u8], timeout: Duration) -> std::io::Result<()> {
    let deadline = Instant::now() + timeout;
    let mut sent = 0;
    while let Some(rest) = request.get(sent..).filter(|rest| !rest.is_empty()) {
        match open.write(rest) {
            Ok(0) => return Err(ErrorKind::WriteZero.into()),
            Ok(count) => sent += count,
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                if Instant::now() >= deadline {
                    return Err(std::io::Error::new(
                        ErrorKind::TimedOut,
                        format!(
                            "the server took no more of the request within {} ms",
                            timeout.as_millis()
                        ),
                    ));
                }
                thread::sleep(LOOK);
            }
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

/// `opened` ready for the exchange: requests sent without delay, as each is a whole frame, and
/// non-blocking, so that the worker never waits on the connection with a time limit.
fn configure(opened: TcpStream) -> std::io::Result<TcpStream> {
    opened.set_nodelay(true)?;
    opened.set_nonblocking(true)?;
    Ok(opened)
}

#[cfg(test)]
mod tests;
