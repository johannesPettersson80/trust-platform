//! A computer's communication worker (specification 44 NX-27 and NX-33): the thread that runs the
//! operations of a program's block families, one call at a time, between the program's exchange
//! points, and so also while the debugger holds a scan.
//!
//! A resource has one worker, which each program that it loads in place of another uses too, so that
//! no operation runs again once a call of one did not return. The hang supervisor checks the call
//! that runs as it checks a cycle.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use smol_str::SmolStr;
use trust_runtime_core::native::image::{FamilyRecord, Image};
use trust_runtime_core::native::library_code::{LibraryCode, OperationEnd};
use trust_runtime_core::ports::MonotonicClock;
use trust_runtime_services::runner::OperationWorker;

use crate::error::RuntimeError;
use crate::metrics::HostMonotonicClock;
use crate::native::HostCode;
use crate::scheduler::SCAN_THREAD_STACK_BYTES;

/// The communication worker of a resource; a clone shares it. Its thread ends with the last of them.
#[derive(Clone, Default)]
pub(crate) struct CommunicationWorker {
    owner: Arc<Owner>,
}

/// The share of the worker that is not its thread's.
#[derive(Default)]
struct Owner {
    shared: Arc<Shared>,
}

impl Drop for Owner {
    fn drop(&mut self) {
        self.shared.lock().closing = true;
        self.shared.changed.notify_all();
    }
}

impl std::fmt::Debug for CommunicationWorker {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("CommunicationWorker")
            .finish_non_exhaustive()
    }
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    /// The thread waits here for library code and for the next deadline, and a scan that quiesces
    /// the operations for the end of the call that runs.
    changed: Condvar,
}

#[derive(Default)]
struct State {
    /// Whether the thread was started.
    started: bool,
    closing: bool,
    /// The program's library code between two of its exchange points.
    lent: Option<Lent>,
    running: Option<Running>,
    /// The end of a call that a quiescing scan waits for.
    ended: Option<OperationEnd>,
    /// The longest that a call may take: the watchdog's timeout, while the watchdog is enabled.
    timeout: Option<Duration>,
    /// The call that did not return, once the supervisor declared it. It stays for as long as the
    /// process runs (NX-33).
    hung: Option<HungOperation>,
}

/// A program's library code while its operations run.
struct Lent {
    library: LibraryCode,
    program: Arc<Program>,
}

/// What a program's operations need besides their library code. A call keeps it until it returns.
struct Program {
    /// The module, whose code must stay mapped while a call runs in it.
    _code: HostCode,
    /// The clock of the program's cycle, on which the operations' deadlines are.
    clock: HostMonotonicClock,
    /// What a message calls each family's operation, by the family's index.
    operations: Vec<SmolStr>,
}

/// The call that runs.
struct Running {
    operation: HungOperation,
    /// When its deadline passes; none with the watchdog disabled.
    deadline: Option<Instant>,
}

/// An operation whose call did not return.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct HungOperation {
    /// Its family's index in the program's `FAMILIES`.
    pub family: u32,
    /// What a message calls it, with its library and its family.
    pub name: SmolStr,
}

/// The reading of `clock` in the nanoseconds that library code gets.
fn nanos(clock: &HostMonotonicClock) -> i64 {
    i64::try_from(clock.now().since_origin().as_nanos()).unwrap_or(i64::MAX)
}

impl Shared {
    /// The state, also after a thread that held it panicked: each change of it is one step.
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits until the state changed, or for `longest`.
    fn wait<'a>(
        &self,
        state: MutexGuard<'a, State>,
        longest: Option<Duration>,
    ) -> MutexGuard<'a, State> {
        match longest {
            Some(longest) => match self.changed.wait_timeout(state, longest) {
                Ok((state, _)) => state,
                Err(poisoned) => poisoned.into_inner().0,
            },
            None => self
                .changed
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner),
        }
    }

    /// The worker's thread: it runs the operations of the library code that it has, each when it is
    /// due, until its resource is gone or a call of one did not return.
    fn run(&self) {
        let mut state = self.lock();
        while !state.closing && state.hung.is_none() {
            let State { lent, timeout, .. } = &mut *state;
            let Some(Lent { library, program }) = lent else {
                state = self.wait(state, None);
                continue;
            };
            let now = nanos(&program.clock);
            let Some(call) = library.next_operation(now) else {
                let until = |due: i64| u64::try_from(due.saturating_sub(now)).unwrap_or(0);
                let wait = library.next_operation_ns().map(until);
                state = self.wait(state, wait.map(Duration::from_nanos));
                continue;
            };
            let program = Arc::clone(program);
            let family = call.family();
            let running = Running {
                operation: HungOperation {
                    family,
                    name: program
                        .operations
                        .get(family as usize)
                        .cloned()
                        .unwrap_or_default(),
                },
                deadline: timeout.map(|timeout| Instant::now() + timeout),
            };
            state.running = Some(running);
            drop(state);
            let end = call.run(now);
            state = self.lock();
            state.call_ended(end);
            self.changed.notify_all();
        }
    }
}

impl State {
    /// Takes the end of the call that ran: into its library code, or for the scan that took that back
    /// meanwhile. The program gave a call up that was declared hung, so its late end changes nothing.
    fn call_ended(&mut self, end: OperationEnd) {
        if self.hung.is_some() {
            return;
        }
        let deadline = self.running.take().and_then(|running| running.deadline);
        let end = if deadline.is_some_and(|deadline| Instant::now() > deadline) {
            end.after_its_deadline()
        } else {
            end
        };
        match &mut self.lent {
            Some(lent) => lent.library.operation_ended(end),
            None => self.ended = Some(end),
        }
    }
}

impl CommunicationWorker {
    fn shared(&self) -> &Arc<Shared> {
        &self.owner.shared
    }

    /// Lets each call from now on take at most `timeout`, the watchdog's, or as long as it likes
    /// with the watchdog disabled. The call that runs has the timeout from now on when the watchdog
    /// was disabled, and none once it is.
    pub(crate) fn set_timeout(&self, timeout: Option<Duration>) {
        let mut state = self.shared().lock();
        state.timeout = timeout;
        if let Some(running) = &mut state.running {
            running.deadline = timeout.map(|timeout| {
                let from_now = Instant::now() + timeout;
                running.deadline.unwrap_or(from_now)
            });
        }
    }

    /// Whether the worker has a thread, as it does from the first program with library code on.
    pub(crate) fn runs(&self) -> bool {
        self.shared().lock().started
    }

    /// The operation whose call did not return, once the supervisor declared it.
    pub(crate) fn hung(&self) -> Option<HungOperation> {
        self.shared().lock().hung.clone()
    }

    /// Declares the call hung that still runs `interval`, the supervisor's, after its deadline, and
    /// says whether it did so now. `declared` gets the operation before anything goes on that waits
    /// for the call.
    pub(crate) fn declare_hung(
        &self,
        interval: Duration,
        declared: impl FnOnce(&HungOperation),
    ) -> bool {
        let mut state = self.shared().lock();
        let running = state.running.as_ref();
        let overdue = running.filter(|_| state.hung.is_none()).filter(|running| {
            running
                .deadline
                .is_some_and(|deadline| Instant::now() > deadline + interval)
        });
        let Some(operation) = overdue.map(|running| running.operation.clone()) else {
            return false;
        };
        declared(&operation);
        state.hung = Some(operation);
        self.shared().changed.notify_all();
        true
    }

    /// The worker for the operations of the program of `image`, whose module's code is `code` and
    /// whose cycle runs on `clock`; none for a program without library code. It starts the worker's
    /// thread.
    ///
    /// # Errors
    ///
    /// [`RuntimeError::ThreadSpawn`] when the computer starts no further thread, and
    /// [`RuntimeError::InvalidBundle`] for a family table that does not read.
    pub(crate) fn for_program(
        &self,
        image: &Image<'_>,
        code: &HostCode,
        clock: HostMonotonicClock,
    ) -> Result<Option<Box<dyn OperationWorker>>, RuntimeError> {
        if !image.has_library_code() {
            return Ok(None);
        }
        let families = image
            .table::<FamilyRecord>()
            .map_err(|error| RuntimeError::InvalidBundle(error.to_string().into()))?;
        let name = |family: FamilyRecord| {
            let [family, library] =
                [family.name, family.library].map(|text| image.string(text).unwrap_or_default());
            SmolStr::from(format!(
                "operation of the family '{family}' of the library '{library}'"
            ))
        };
        self.serving(code.clone(), clock, families.iter().map(name).collect())
            .map(Some)
    }

    /// The worker for the operations named `operations` of a program with the module `code`.
    fn serving(
        &self,
        code: HostCode,
        clock: HostMonotonicClock,
        operations: Vec<SmolStr>,
    ) -> Result<Box<dyn OperationWorker>, RuntimeError> {
        self.start()?;
        Ok(Box::new(ProgramWorker {
            worker: self.clone(),
            program: Arc::new(Program {
                _code: code,
                clock,
                operations,
            }),
        }))
    }

    /// Starts the thread, unless it runs. Its stack is as large as the scan thread's (NX-27).
    fn start(&self) -> Result<(), RuntimeError> {
        let mut state = self.shared().lock();
        if !state.started {
            let shared = Arc::clone(self.shared());
            std::thread::Builder::new()
                .name("communication-worker".to_string())
                .stack_size(SCAN_THREAD_STACK_BYTES)
                .spawn(move || shared.run())
                .map_err(|error| RuntimeError::ThreadSpawn(error.to_string().into()))?;
            state.started = true;
        }
        Ok(())
    }
}

/// The worker as the cycle of one program uses it.
struct ProgramWorker {
    worker: CommunicationWorker,
    program: Arc<Program>,
}

impl OperationWorker for ProgramWorker {
    fn run(&mut self, library: LibraryCode) {
        let shared = self.worker.shared();
        shared.lock().lent = Some(Lent {
            library,
            program: Arc::clone(&self.program),
        });
        shared.changed.notify_all();
    }

    fn quiesce(&mut self) -> LibraryCode {
        let shared = self.worker.shared();
        let mut state = shared.lock();
        let mut library = state
            .lent
            .take()
            .map(|lent| lent.library)
            .unwrap_or_default();
        while state.running.is_some() && state.hung.is_none() {
            state = shared.wait(state, None);
        }
        if let Some(end) = state.ended.take() {
            library.operation_ended(end);
        }
        library
    }

    fn is_hung(&self) -> bool {
        self.worker.shared().lock().hung.is_some()
    }
}

#[cfg(test)]
pub(crate) mod stand_ins;
#[cfg(test)]
mod tests;
