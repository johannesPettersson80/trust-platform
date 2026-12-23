//! TCP receive queues shared by the client and server blocks (specification 49 §4 items 3 and 5).

use std::io;

use tokio::io::AsyncReadExt;
use tokio::net::tcp::OwnedReadHalf;

use super::{Connection, RECEIVE_LIMIT};

/// With no room, look for the end without taking a byte. If a byte waits, leave this branch
/// pending until a send or a wake starts the next turn, so we never spin on the same byte.
pub(super) async fn read_some(reader: &mut OwnedReadHalf, buffer: &mut [u8]) -> io::Result<usize> {
    if !buffer.is_empty() {
        return reader.read(buffer).await;
    }
    match reader.peek(&mut [0]).await? {
        0 => Ok(0),
        _ => std::future::pending().await,
    }
}

impl Connection {
    /// Offers the bytes that arrived, at most `limit`, in order, to `deliver`, and drops those it
    /// took, all of them when it gives true: how many. The bytes of a connection that the scan has
    /// not seen open wait ([`Self::take_happened`]).
    pub(in crate::runtime::socket_subsystem) fn receive(
        &self,
        limit: usize,
        deliver: impl FnOnce(&[u8]) -> bool,
    ) -> usize {
        let mut state = self.shared.lock();
        if state.number != state.seen {
            return 0;
        }
        let count = state.incoming.len().min(limit);
        if count == 0 || !deliver(&state.incoming.make_contiguous()[..count]) {
            return 0;
        }
        state.incoming.drain(..count);
        drop(state);
        // A connection that waits for room reads on.
        self.shared.wake.notify_one();
        count
    }

    /// How many bytes of the connection that ended the block has not taken, for which the next one
    /// waits (§4 item 3); 0 while a connection is open.
    pub(in crate::runtime::socket_subsystem) fn left(&self) -> usize {
        let state = self.shared.lock();
        if state.open {
            0
        } else {
            state.incoming.len()
        }
    }

    /// With no reachable `RxBuffer`, drop a full queue so the task can read up to the peer's end,
    /// and drop any bytes left at the end so the next connection can begin (§4 item 5).
    pub(in crate::runtime::socket_subsystem) fn drop_left(&self) {
        let mut state = self.shared.lock();
        if !state.open || state.incoming.len() >= RECEIVE_LIMIT {
            state.incoming.clear();
            drop(state);
            self.shared.wake.notify_one();
        }
    }
}
