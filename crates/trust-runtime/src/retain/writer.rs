//! The retain writer: the thread that writes a due retained image into the retain store while the
//! next scans run, so that no scan waits for the storage (specification 11 §6.7, specification 34
//! §10; checklist G414).

use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};

use super::RetainStore;
use crate::error::RuntimeError;
use crate::value::Duration;

/// The retain store, shared by the scan thread, which loads it and writes a stop's save, and the
/// writer.
pub(crate) type SharedStore = Arc<Mutex<Box<dyn RetainStore>>>;

/// Runs `operation` on the store. A writer that panicked leaves the lock poisoned; the store is
/// still whole, because a write goes through a temporary file and a rename.
pub(crate) fn with_store<T>(
    store: &SharedStore,
    operation: impl FnOnce(&dyn RetainStore) -> T,
) -> T {
    let guard = store.lock().unwrap_or_else(PoisonError::into_inner);
    operation(guard.as_ref())
}

/// A write that the writer ended: the payload's buffer, given back for the next write, and the
/// store's answer.
struct Written {
    buffer: Vec<u8>,
    result: Result<(), RuntimeError>,
}

/// The writer thread of one retain store, with at most one write in flight.
pub(crate) struct RetainWriter {
    jobs: Option<Sender<Vec<u8>>>,
    written: Receiver<Written>,
    thread: Option<JoinHandle<()>>,
    /// The logical time of the scan whose image is being written.
    in_flight: Option<Duration>,
    /// The buffer that the next write copies its payload into.
    buffer: Vec<u8>,
}

impl RetainWriter {
    /// Starts the writer thread of `store`.
    ///
    /// # Errors
    ///
    /// [`RuntimeError::RetainStore`] when the thread does not start.
    pub(crate) fn start(store: SharedStore) -> Result<Self, RuntimeError> {
        let (jobs, queued) = mpsc::channel::<Vec<u8>>();
        let (done, written) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("trust-retain-writer".into())
            .spawn(move || {
                for buffer in queued {
                    let result = with_store(&store, |store| store.store_payload(&buffer));
                    if done.send(Written { buffer, result }).is_err() {
                        break;
                    }
                }
            })
            .map_err(|err| {
                RuntimeError::RetainStore(format!("start the retain writer: {err}").into())
            })?;
        Ok(Self {
            jobs: Some(jobs),
            written,
            thread: Some(thread),
            in_flight: None,
            buffer: Vec::new(),
        })
    }

    /// Whether a write is in flight.
    pub(crate) fn busy(&self) -> bool {
        self.in_flight.is_some()
    }

    /// Begins the write of `payload`, the image that the scan at logical time `captured_at`
    /// captured.
    ///
    /// # Errors
    ///
    /// [`RuntimeError::RetainStore`] when the writer has stopped.
    pub(crate) fn begin(
        &mut self,
        payload: &[u8],
        captured_at: Duration,
    ) -> Result<(), RuntimeError> {
        let mut buffer = std::mem::take(&mut self.buffer);
        buffer.clear();
        buffer.extend_from_slice(payload);
        let sent = self
            .jobs
            .as_ref()
            .is_some_and(|jobs| jobs.send(buffer).is_ok());
        if !sent {
            return Err(stopped());
        }
        self.in_flight = Some(captured_at);
        Ok(())
    }

    /// The write that ended since it began: the logical time of its scan and the store's answer.
    /// `None` when no write is in flight, or while it runs unless `wait`.
    pub(crate) fn ended(&mut self, wait: bool) -> Option<(Duration, Result<(), RuntimeError>)> {
        let captured_at = self.in_flight?;
        let written = if wait {
            self.written.recv().ok()
        } else {
            match self.written.try_recv() {
                Ok(written) => Some(written),
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => None,
            }
        };
        self.in_flight = None;
        match written {
            Some(Written { buffer, result }) => {
                self.buffer = buffer;
                Some((captured_at, result))
            }
            None => Some((captured_at, Err(stopped()))),
        }
    }
}

/// The answer of a writer whose thread ended, which only a panicking store ends.
fn stopped() -> RuntimeError {
    RuntimeError::RetainStore("the retain writer stopped".into())
}

impl Drop for RetainWriter {
    /// Lets the write in flight end before the store is given up, so that no write of a replaced
    /// manager races a later load or write of the same file.
    fn drop(&mut self) {
        self.jobs = None;
        if let Some(thread) = self.thread.take() {
            // A panic ended the thread; the write it ran did not complete and nothing is left
            // to wait for.
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
#[path = "writer_tests.rs"]
mod tests;
