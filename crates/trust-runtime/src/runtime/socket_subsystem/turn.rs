//! A block's turn on the network (specification 49 §8 item 4): the attempts of a client's
//! connections and the test connection of its diagnosis never overlap, and a diagnosis sees the
//! block's connection open as it is now, not only as the last scan showed it.

use std::net::SocketAddrV4;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

use tokio::sync::Notify;

use super::traffic::utc_us;

/// A block's turn, which each connection the block opens and each of its diagnoses share: a
/// connection the scan closed may still end its own attempt as the block's next one starts.
#[derive(Debug, Default)]
pub(super) struct Turn {
    state: Mutex<State>,
    /// Wakes a diagnosis that waits for an attempt, or another diagnosis, to end.
    free: Condvar,
    /// Wakes a connection's task that waits for a diagnosis to end.
    tested: Notify,
}

#[derive(Debug, Default)]
struct State {
    /// The attempts that run.
    attempts: usize,
    /// A diagnosis runs.
    testing: bool,
    /// The open connections, each with the address it reached and since when, in microseconds
    /// since 1970 (UTC), the latest last.
    open: Vec<(SocketAddrV4, u64)>,
}

impl Turn {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// An attempt of the block's connection, once no diagnosis runs: until the attempt ends, a
    /// diagnosis waits for it.
    pub(super) async fn attempt(&self) -> Attempt<'_> {
        loop {
            // Made before the check, so that a diagnosis that ends after it wakes it.
            let tested = self.tested.notified();
            {
                let mut state = self.lock();
                if !state.testing {
                    state.attempts += 1;
                    return Attempt(self);
                }
            }
            tested.await;
        }
    }

    /// A diagnosis's turn, once no attempt and no other diagnosis runs: until it is dropped, the
    /// block's next attempt waits. The wait ends, as an attempt ends within the block's `Timeout`
    /// (§4 item 1), and as its connection's task ends it when the scan closes the connection.
    pub(super) fn test(&self) -> Testing<'_> {
        let mut state = self
            .free
            .wait_while(self.lock(), |state| state.attempts > 0 || state.testing)
            .unwrap_or_else(PoisonError::into_inner);
        state.testing = true;
        Testing {
            turn: self,
            open: state.open.last().copied(),
        }
    }
}

/// An attempt of the block's connection that runs.
pub(super) struct Attempt<'a>(&'a Turn);

impl<'a> Attempt<'a> {
    /// The attempt reached `peer`: its connection is open from now on, and the attempt ends once
    /// it counts as open, so that no diagnosis comes between them.
    pub(super) fn opened(self, peer: SocketAddrV4) -> Open<'a> {
        let connection = (peer, utc_us());
        self.0.lock().open.push(connection);
        Open {
            turn: self.0,
            connection,
        }
    }
}

impl Drop for Attempt<'_> {
    fn drop(&mut self) {
        self.0.lock().attempts -= 1;
        self.0.free.notify_all();
    }
}

/// An open connection of the block, which a diagnosis sees until it is dropped as it closes.
pub(super) struct Open<'a> {
    turn: &'a Turn,
    connection: (SocketAddrV4, u64),
}

impl Drop for Open<'_> {
    fn drop(&mut self) {
        let mut state = self.turn.lock();
        if let Some(at) = state.open.iter().position(|open| *open == self.connection) {
            state.open.remove(at);
        }
    }
}

/// A diagnosis that runs: the block makes no attempt until it is dropped.
pub(super) struct Testing<'a> {
    turn: &'a Turn,
    open: Option<(SocketAddrV4, u64)>,
}

impl Testing<'_> {
    /// The block's open connection as the diagnosis started: the address it reached and since
    /// when, in microseconds since 1970 (UTC). While a connection the scan closed still ends, the
    /// block's latest one.
    pub(super) const fn open(&self) -> Option<(SocketAddrV4, u64)> {
        self.open
    }
}

impl Drop for Testing<'_> {
    fn drop(&mut self) {
        self.turn.lock().testing = false;
        self.turn.free.notify_all();
        self.turn.tested.notify_waiters();
    }
}

#[cfg(test)]
mod tests;
