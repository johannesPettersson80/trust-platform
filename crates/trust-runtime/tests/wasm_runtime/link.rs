//! The control link of a test host as a byte stream, so that the library's control client and
//! install path talk to the instance as to a chip over its serial port (specification 34 PORT-05).

use std::io::{self, Read, Write};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use trust_runtime_client::ByteStream;

use super::host::Host;

/// The frame of every chip's link, which the instance keeps (specification 34 PORT-05).
const FRAME_BYTES: usize = 8_192;

/// The longest monotonic time a reply may take, as the instance's clock counts it.
const REPLY_LIMIT_NS: u64 = 30_000_000_000;

/// The passes in a row without a deadline ahead after which a reply counts as lost.
const IDLE_PASSES: u32 = 100;

/// A local client's link to the instance of `host`: each line written is one request, and a read
/// runs the instance, moving its clock from deadline to deadline, until it replies.
#[derive(Debug)]
pub struct HostLink {
    host: Arc<Mutex<Host>>,
    written: Vec<u8>,
    reply: Vec<u8>,
}

impl HostLink {
    pub fn new(host: Arc<Mutex<Host>>) -> Self {
        Self {
            host,
            written: Vec::new(),
            reply: Vec::new(),
        }
    }
}

impl Write for HostLink {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.written.extend_from_slice(bytes);
        while let Some(end) = self.written.iter().position(|byte| *byte == b'\n') {
            let line: Vec<u8> = self.written.drain(..=end).take(end).collect();
            let mut host = self.host.lock().expect("the host");
            let state = host.state_mut();
            // A local client: tag 0 and no address (NX-19).
            state.requests.push_back((line, [0; 19]));
            state.wakes = state.wakes.wrapping_add(1);
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Read for HostLink {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.reply.is_empty() {
            let mut host = self.host.lock().expect("the host");
            let start = host.state().clock_ns;
            let mut idle_passes = 0;
            loop {
                host.poll();
                if let Some(mut reply) = host.state_mut().replies.pop_front() {
                    reply.push(b'\n');
                    self.reply = reply;
                    break;
                }
                if host.advance_to_deadline(REPLY_LIMIT_NS) {
                    idle_passes = 0;
                } else {
                    // A pass that named no deadline ahead is polled again, a few times at most.
                    idle_passes += 1;
                }
                if host.state().clock_ns - start > REPLY_LIMIT_NS || idle_passes > IDLE_PASSES {
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        format!("no reply; log {:?}", host.state().log),
                    ));
                }
            }
        }
        let len = buffer.len().min(self.reply.len());
        buffer[..len].copy_from_slice(&self.reply[..len]);
        self.reply.drain(..len);
        Ok(len)
    }
}

impl ByteStream for HostLink {
    fn set_timeout(&self, _timeout: Duration) -> io::Result<()> {
        Ok(())
    }

    fn frame_bytes(&self) -> Option<usize> {
        Some(FRAME_BYTES)
    }
}
