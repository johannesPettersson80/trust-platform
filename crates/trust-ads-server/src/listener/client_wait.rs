//! How the server waits on a client's connection (specification 11, 6.5, "Connections that wait for
//! bytes"). Every wait has a time limit, and a connection whose wait ran out is shut down at once and
//! never read again: on Windows a receive or send that ran out of time leaves the connection in an
//! indeterminate state.

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::time::{Duration, Instant};

/// The time limits of one client's connection.
#[derive(Clone, Copy, Debug)]
pub(super) struct ClientLimits {
    /// How long the rest of a request may take once its first byte came, in all, and how long a
    /// write may wait for the connection to take its bytes: `[runtime.ads_server] read_timeout_ms`.
    pub(super) read: Duration,
    /// How long the connection may go without a request, counted from the end of the previous one:
    /// `[runtime.ads_server] idle_timeout_ms`.
    pub(super) idle: Duration,
}

/// The waits for the bytes of one request: its first byte may come until the idle limit runs out,
/// and the rest of it, once that byte came, within the read limit.
pub(super) struct RequestWait {
    first_byte_by: Instant,
    rest_within: Duration,
    rest_by: Option<Instant>,
}

impl RequestWait {
    /// The waits for the request that follows a request that ended at `last_request`, or the first
    /// request of a connection opened then.
    pub(super) fn new(last_request: Instant, limits: ClientLimits) -> Self {
        Self {
            first_byte_by: last_request + limits.idle,
            rest_within: limits.read,
            rest_by: None,
        }
    }

    /// Fills `bytes` with the next bytes of the request: `Ok(true)` when they all came, and
    /// `Ok(false)` when the client closed the connection or a wait ran out. A receive that ran out
    /// of time is never tried again.
    ///
    /// # Errors
    ///
    /// Returns the connection's error, and the error of setting the receive's time limit.
    pub(super) fn read_exact(
        &mut self,
        stream: &mut TcpStream,
        bytes: &mut [u8],
    ) -> io::Result<bool> {
        let mut filled = 0_usize;
        while filled < bytes.len() {
            let by = self.rest_by.unwrap_or(self.first_byte_by);
            let left = by.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(false);
            }
            stream.set_read_timeout(Some(left))?;
            match stream.read(&mut bytes[filled..]) {
                Ok(0) => return Ok(false),
                Ok(count) => {
                    filled += count;
                    if self.rest_by.is_none() {
                        self.rest_by = Some(Instant::now() + self.rest_within);
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) =>
                {
                    return Ok(false);
                }
                Err(error) => return Err(error),
            }
        }
        Ok(true)
    }
}

/// Writes `bytes` to the client, each wait for the connection limited by the socket's send time
/// limit. A write that fails, or runs out of time, shuts the connection down, so that neither the
/// request loop nor the notification loop uses it again; it returns `false` then.
pub(super) fn write_or_close(writer: &mut TcpStream, bytes: &[u8]) -> bool {
    if writer.write_all(bytes).is_ok() {
        return true;
    }
    let _ = writer.shutdown(Shutdown::Both);
    false
}
