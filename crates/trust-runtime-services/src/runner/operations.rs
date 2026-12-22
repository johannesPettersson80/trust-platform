//! A program's library code beside the program (specification 44 NX-26 to NX-29). Between the
//! program's exchange points the operations of its block families run: on a runtime with one thread,
//! a chip's or a WebAssembly host's, in the resource loop where it polls its network, also while the
//! debugger holds a scan; on a computer, on its communication worker. A stop and a restart end the
//! program's run.

use alloc::boxed::Box;
use alloc::vec::Vec;
use core::cell::RefCell;
use core::time::Duration;

use trust_runtime_core::native::library_code::{
    CallWatch, FamilyFault, LibraryCode, Nowhere, Publication,
};
use trust_runtime_core::ports::{MonotonicClock, MonotonicInstant};
use trust_runtime_core::value;

/// A thread that runs the operations of a program's block families while the program's scans run: a
/// computer's communication worker.
pub trait OperationWorker: Send {
    /// Runs the operations of `library` from now on.
    fn run(&mut self, library: LibraryCode);

    /// Quiesces the operations (NX-27) and gives back their library code: no further call starts,
    /// and the wait for the one that runs ends when it has returned or when the supervisor has
    /// declared it hung (NX-33). A hung call keeps its family's memory.
    fn quiesce(&mut self) -> LibraryCode;

    /// Whether the supervisor has declared a call hung, after which no output is committed (NX-33).
    fn is_hung(&self) -> bool;
}

/// The library code of a cycle's program between the program's exchange points.
pub struct Operations {
    /// The library code while no worker has it.
    library: RefCell<LibraryCode>,
    worker: Option<Box<dyn OperationWorker>>,
    /// Whether the worker has the library code.
    lent: bool,
    /// The faults for [`Self::later_fault`] that the library code had when the worker took it.
    later: Vec<FamilyFault>,
}

/// A cycle that goes takes its library code back: no call of it starts any more.
impl Drop for Operations {
    fn drop(&mut self) {
        self.quiesced();
    }
}

/// The reading `at` of the runtime's monotonic clock, in the nanoseconds that library code gets.
pub(super) fn nanos(at: MonotonicInstant) -> i64 {
    i64::try_from(at.since_origin().as_nanos()).unwrap_or(i64::MAX)
}

impl Operations {
    /// The operations of `library`, which the loop runs.
    pub(super) fn new(library: LibraryCode) -> Self {
        Self {
            library: RefCell::new(library),
            worker: None,
            lent: false,
            later: Vec::new(),
        }
    }

    /// Has `worker` run the operations from the next exchange point on.
    pub(super) fn set_worker(&mut self, worker: Box<dyn OperationWorker>) {
        self.quiesced();
        self.worker = Some(worker);
    }

    /// Whether the program's next exchange point has anything to do.
    pub(super) fn exchanges(&mut self) -> bool {
        self.lent || self.library.get_mut().exchanges()
    }

    /// Whether the supervisor has declared a call of an operation hung.
    pub(super) fn is_hung(&self) -> bool {
        self.worker.as_ref().is_some_and(|worker| worker.is_hung())
    }

    /// The library code, with its operations quiesced until [`Self::go_on`].
    pub(super) fn quiesced(&mut self) -> &mut LibraryCode {
        let library = self.library.get_mut();
        if let Some(worker) = &mut self.worker
            && core::mem::take(&mut self.lent)
        {
            *library = worker.quiesce();
        }
        library
    }

    /// Drops what this library code, the running program's, staged for an online change that is refused,
    /// and lets its operations run on (NX-29).
    pub fn refuse_change(&mut self) {
        self.quiesced().change_refused();
        self.go_on();
    }

    /// The swap of an online change (NX-29): this library code takes the place of `running`, whose last
    /// records are published at `time`, the logical time of the program's last scan, and its operations
    /// run at once.
    pub(super) fn take_over(&mut self, running: &mut Self, time: value::Duration) {
        let library = running.quiesced();
        self.quiesced().take_over(library, time, &mut Nowhere);
        self.go_on();
    }

    /// Lets the operations run on after a quiescing.
    pub(super) fn go_on(&mut self) {
        let library = self.library.get_mut();
        if let Some(worker) = &mut self.worker
            && library.families() > 0
        {
            self.later
                .extend(core::iter::from_fn(|| library.later_fault()));
            worker.run(core::mem::take(library));
            self.lent = true;
        }
    }

    /// Quiesces the operations for a stop, or before a restart changes the program, and decides the
    /// faults that ended them (NX-29, NX-32). They run on only after a restart that failed.
    ///
    /// # Errors
    ///
    /// The program's fault, unless the program has `faulted` already.
    pub fn settle(&mut self, faulted: bool) -> Result<(), FamilyFault> {
        self.quiesced().decide_operations(faulted)
    }

    /// Ends the program's run at the logical time `time`, as [`LibraryCode::end_run`] does, at the
    /// reading of `clock`, the cycle's.
    ///
    /// # Errors
    ///
    /// The first fault of a family's Stop, unless the program has `faulted` already.
    pub fn end_run(
        &mut self,
        clock: &dyn MonotonicClock,
        time: value::Duration,
        faulted: bool,
        watch: &dyn CallWatch,
        publication: &mut dyn Publication,
    ) -> Result<(), FamilyFault> {
        let now = nanos(clock.now());
        self.quiesced()
            .end_run(now, time, faulted, watch, publication)
    }

    /// Makes the library code ready for the run that a restart in place begins, once the last one has
    /// ended.
    pub fn start_again(&mut self) {
        self.quiesced().start_again();
    }

    /// The next fault of library code that came after the one that ended a cycle, or that
    /// [`Self::settle`] or [`Self::end_run`] returned: it is recorded as an event (NX-32).
    pub fn later_fault(&mut self) -> Option<FamilyFault> {
        if self.later.is_empty() {
            return self.library.get_mut().later_fault();
        }
        Some(self.later.remove(0))
    }

    /// Runs the operations that are due, in one pass of a loop that polls its network: at most as
    /// many calls as the program has families, so that the loop's other work goes on beside an
    /// operation that always has work left. A worker's operations are none of the loop's.
    pub fn run_due(&self, clock: &dyn MonotonicClock) {
        let Ok(mut library) = self.library.try_borrow_mut() else {
            return;
        };
        for _ in 0..library.families() {
            let now = nanos(clock.now());
            let Some(call) = library.next_operation(now) else {
                return;
            };
            library.operation_ended(call.run(now));
        }
    }

    /// When the loop's next operation is due, for the end of its wait.
    #[must_use]
    pub fn next_due(&self) -> Option<MonotonicInstant> {
        let due = self.library.try_borrow().ok()?.next_operation_ns()?;
        let since_origin = Duration::from_nanos(u64::try_from(due).unwrap_or(0));
        Some(MonotonicInstant::from_origin(since_origin))
    }
}
