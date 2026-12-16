//! The thread of a connection's cyclic exchange (specification 50 §5 item 4, one worker for each
//! connection), which stops when the runtime stops (§5 item 7).

use std::io;
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use super::cyclic::{self, Shared};

/// The running exchange of one connection.
#[derive(Debug)]
pub struct Worker {
    shared: Arc<Shared>,
    handle: Option<JoinHandle<()>>,
}

impl Worker {
    /// Starts the exchange of `shared` on a thread of its own.
    ///
    /// # Errors
    ///
    /// The operating system's refusal to start a thread.
    pub fn spawn(shared: Arc<Shared>) -> io::Result<Self> {
        let running = Arc::clone(&shared);
        let handle = thread::Builder::new()
            .name(format!("enip-{}", shared.config.name))
            .spawn(move || cyclic::run(&running))?;
        Ok(Self {
            shared,
            handle: Some(handle),
        })
    }

    /// Ends the session and closes the connection (`UnRegisterSession`), and waits for the thread
    /// to end: at most the time a reply may take. Whether it ended without a panic.
    pub fn shutdown(&mut self) -> bool {
        self.shared.stop();
        self.handle
            .take()
            .is_none_or(|handle| handle.join().is_ok())
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.shutdown();
    }
}
