//! The hold pass: what a device does while the debugger holds a scan (specification 13, "Pause",
//! "Continue", "Stepping Semantics" and "Safe Points"; specification 11 §6.9; specification 34,
//! STATE-07, STATE-08, PORT-05 and TIME-04).
//!
//! A compiled program's statement hook calls the loop at each statement start through a
//! [`HoldHandle`] (specification 44 §13.2). The loop decides there whether the scan stops, and if it
//! does, holds the scan inside the hook. A hold repeats one pass until it is released:
//!
//! 1. it reads a wake token;
//! 2. it serves up to [`FRAMES_PER_PASS`](crate::runner::FRAMES_PER_PASS) requests through the
//!    loop's own path, so `status`, `health`, `pause`, `resume` and `shutdown` answer as between
//!    scans (the halted state is lent to the pass as a [`CompiledHeld`], for the debug reads and
//!    for a debugger's write, `debug.set`, which goes into the held scan at once);
//! 3. it runs the platform's idle work and the operations of the program's library code that are due
//!    (specification 44 NX-27), so communication keeps running as it does on trust-runtime;
//! 4. it feeds the hardware watchdog;
//! 5. it ends when the debugger no longer holds the scan, and otherwise waits until the earlier of
//!    one feed interval and, while the link still holds reply bytes, one millisecond.
//!
//! Step 2 also withdraws an online change that has waited five seconds for a boundary (specification 34
//! §11.3): a held scan reaches none, and the loop reads no request while the change's reply is owed.
//!
//! It never takes a boundary: no scan starts, no output is committed (the hold sits before the output
//! phase), and no retained checkpoint advances, so it runs neither the supervisor nor the persister
//! step. A hold lasts until a `resume`, a step or a stop request. Nothing else releases it: neither
//! time, nor the cycle watchdog, nor a new host session of the link (PORT-05 drops only the reply
//! being sent).
//!
//! The pass borrows what the loop shares through [`Shell`](super::shell::Shell) one leaf operation at
//! a time; see the borrow rules there.

use alloc::rc::Rc;
use alloc::vec::Vec;
use core::cell::Cell;

use smol_str::SmolStr;
use trust_runtime_core::error::RuntimeError;
use trust_runtime_core::native::reflect::Located;
use trust_runtime_core::native::stop::Stop;
use trust_runtime_core::native::variables::CompiledVariables;
use trust_runtime_core::ports::{ControlLink, MonotonicClock, RunnerWait};
use trust_runtime_core::scheduler::ResourceState;
use trust_runtime_core::value::Value;

use super::debugger::{Boundary, StatementStart};
use super::host::ProgramView;
use super::operations::Operations;
use super::shell::Shell;
use super::{RunnerPlatform, FRAMES_PER_PASS, REPLY_SERVICE_INTERVAL};
use crate::cycle_step::{StepOutcome, StepRefusal, StepRequest};
use crate::debug::expression::Names;
use crate::debug::LineSources;
use crate::status::IoDriverStatus;

/// What the device services ask of the resource loop at a scan and at a statement start. The
/// loop's shell implements it.
pub(super) trait HoldPass {
    /// A scan begins: the ordinary stops of the last one are forgotten. Returns whether the platform
    /// enables debugging for this scan.
    fn scan_begins(&self) -> bool;

    /// The decision at the statement start `at` (specification 13, "Runtime Debug-Control
    /// Execution"), a condition and a logpoint evaluated with `names`, the names of the frame that
    /// runs the statement.
    ///
    /// # Errors
    ///
    /// The [`RuntimeError`] that fails the scan when the loop's state was in use.
    fn at_statement(
        &self,
        at: &StatementStart<'_>,
        names: Option<&dyn Names>,
    ) -> Result<Boundary, RuntimeError>;

    /// Holds a compiled program's scan before the statement `at` until the debugger releases it,
    /// with the held scan's memory and frames for the debug reads (specification 44 §13.2).
    ///
    /// # Errors
    ///
    /// The [`RuntimeError`] that fails the scan when the hold cannot go on: a wait that failed, or
    /// state of the loop that was in use.
    fn hold_compiled(
        &self,
        at: &StatementStart<'_>,
        view: &CompiledHeld<'_>,
    ) -> Result<(), RuntimeError>;

    /// What the statements of a compiled program stop for from here (specification 44 §13.2).
    fn stop_points(&self) -> super::debugger::StopPoints;

    /// Whether no cell of the loop is borrowed.
    #[cfg(test)]
    fn cells_free(&self) -> bool;
}

/// A compiled program's held scan, lent to the hold for the length of one stop: the program's
/// memory with the frames of its call stack, the same memory for a debugger's writes, the sources
/// of its statement table, and the health of the process I/O the cycle published before the
/// program ran (specification 44 §13.2).
pub struct CompiledHeld<'a> {
    /// The held scan's memory.
    pub memory: &'a dyn trust_runtime_core::native::memory::ProgramMemory,
    /// The held scan's memory, through which a debugger's write goes into the scan at once.
    pub writes: &'a dyn HeldWrites,
    /// The program's statement table and file labels.
    pub sources: Option<&'a LineSources>,
    /// The health of the process I/O.
    pub drivers: &'a Cell<Vec<IoDriverStatus>>,
    /// The operations of the program's library code, which run on while the scan is held
    /// (specification 44 NX-27).
    pub operations: &'a Operations,
}

/// A held scan's memory as a debugger writes it (specification 44 §13.2, `debug.set`): on the
/// scan's own thread, while the module waits in its stop.
pub trait HeldWrites {
    /// Writes `value` at `at`, a variable, a member or an element of an area or of a frame on the
    /// held call stack, converted as a Live Values write converts it; the place keeps its value
    /// when the write is refused.
    ///
    /// # Errors
    ///
    /// The error of a value the place's type refuses, or of a place the held scan does not have.
    fn write_held(&self, at: &Located, value: &Value) -> Result<(), RuntimeError>;
}

/// A stop writes through the shared reference it lends to the reads: the kernel's areas and frames
/// are cells.
impl HeldWrites for Stop<'_> {
    fn write_held(&self, at: &Located, value: &Value) -> Result<(), RuntimeError> {
        let mut memory: &Stop<'_> = self;
        CompiledVariables::write_located(&mut memory, at, value)
    }
}

/// How a compiled program's cycle holds its scan for the debugger (specification 44 §13.2, §8.8):
/// a device's loop serves its link while it holds the scan ([`HoldHandle`]); a computer's debugger
/// waits on the scan thread while the computer's other threads serve the control link.
pub trait CompiledHold {
    /// The hold of a device's loop as this kind of hold, when it is one: the loop attaches its
    /// hold to the installed cycle ([`ResourceCycle::attach_hold`]), and a hold of another kind
    /// takes none.
    ///
    /// [`ResourceCycle::attach_hold`]: crate::runner::ResourceCycle::attach_hold
    fn from_loop(hold: HoldHandle) -> Option<Self>
    where
        Self: Sized;

    /// A scan begins: the ordinary stops of the last one are forgotten. Returns whether the
    /// platform enables debugging for this scan.
    fn scan_begins(&self) -> bool;

    /// What the program's statements stop for from here.
    fn stop_points(&self) -> super::debugger::StopPoints;

    /// The decision at the statement start `at` (specification 13, "Runtime Debug-Control
    /// Execution"). `held` is the scan's memory and frames at `at`: a debugger that other threads
    /// read while the scan runs on shows them with the stop of a hold it decides, so that no read
    /// finds the stop without the halted state (specification 11 §6.13.1).
    ///
    /// # Errors
    ///
    /// The [`RuntimeError`] that fails the scan when the debugger's state cannot be read.
    fn at_statement(
        &self,
        at: &StatementStart<'_>,
        names: Option<&dyn Names>,
        held: &CompiledHeld<'_>,
    ) -> Result<Boundary, RuntimeError>;

    /// Holds the scan before the statement `at`, which [`Self::at_statement`] decided to hold,
    /// until the debugger releases it, with the held scan's memory and frames for the debug reads.
    ///
    /// # Errors
    ///
    /// The [`RuntimeError`] that fails the scan when the hold cannot go on.
    fn hold_compiled(
        &self,
        at: &StatementStart<'_>,
        view: &CompiledHeld<'_>,
    ) -> Result<(), RuntimeError>;
}

impl CompiledHold for HoldHandle {
    fn from_loop(hold: HoldHandle) -> Option<Self> {
        Some(hold)
    }

    fn scan_begins(&self) -> bool {
        self.0.scan_begins()
    }

    fn stop_points(&self) -> super::debugger::StopPoints {
        self.0.stop_points()
    }

    /// The loop serves its link only while it holds the scan, so no read comes before the hold
    /// shows the held scan.
    fn at_statement(
        &self,
        at: &StatementStart<'_>,
        names: Option<&dyn Names>,
        _held: &CompiledHeld<'_>,
    ) -> Result<Boundary, RuntimeError> {
        self.0.at_statement(at, names)
    }

    fn hold_compiled(
        &self,
        at: &StatementStart<'_>,
        view: &CompiledHeld<'_>,
    ) -> Result<(), RuntimeError> {
        self.0.hold_compiled(at, view)
    }
}

/// The resource loop as the device services hold it, to hold a scan at a statement start. The loop
/// hands one to the installed program's cycle when it starts ([`ResourceCycle::attach_hold`]).
///
/// [`ResourceCycle::attach_hold`]: crate::runner::ResourceCycle::attach_hold
#[derive(Clone)]
pub struct HoldHandle(pub(super) Rc<dyn HoldPass>);

impl HoldHandle {
    /// A handle on `shell`, which the loop keeps for the rest of the boot: its link, wait,
    /// platform and clock are `'static`, as a firmware keeps them.
    pub(super) fn new<L, W, P, C>(shell: &Rc<Shell<L, W, P, C>>) -> Self
    where
        L: ControlLink + 'static,
        W: RunnerWait + 'static,
        P: RunnerPlatform + 'static,
        C: MonotonicClock + 'static,
    {
        // Clone with the concrete type, then coerce: a target type on the clone itself would make
        // the compiler look for a clone of the trait object.
        let shell: Rc<Shell<L, W, P, C>> = Rc::clone(shell);
        Self(shell)
    }

    /// Whether no cell of the loop is borrowed, for the tests that prove no borrow outlives an
    /// operation.
    #[cfg(test)]
    pub(crate) fn cells_free(&self) -> bool {
        self.0.cells_free()
    }
}

/// A compiled program as its held scan shows it (specification 44 §13.2).
struct HeldCompiled<'a> {
    view: &'a CompiledHeld<'a>,
}

impl ProgramView for HeldCompiled<'_> {
    /// A program that is held has run its scan, so it is installed.
    fn missing_program(&self) -> Option<&str> {
        None
    }

    fn driver_health(&self) -> Vec<IoDriverStatus> {
        let drivers = self.view.drivers.take();
        let health = drivers.clone();
        self.view.drivers.set(drivers);
        health
    }

    /// A held scan is a running program's, which no step runs (specification 11 §6.8.1).
    fn step(&self, _request: &StepRequest) -> Result<StepOutcome, StepRefusal> {
        Err(StepRefusal::NotStopped(ResourceState::Running))
    }

    fn compiled_state(&self) -> Option<super::cycle::CompiledView<'_>> {
        Some(super::cycle::CompiledView {
            memory: self.view.memory,
            sources: self.view.sources,
            release: false,
        })
    }

    /// A debugger's write goes into the held scan at once, on the loop's own thread, which holds
    /// the scan (specification 44 §13.2).
    fn write_held(&self, at: &Located, value: &Value) -> Option<Result<(), RuntimeError>> {
        Some(self.view.writes.write_held(at, value))
    }
}

impl<L, W, P, C> HoldPass for Shell<L, W, P, C>
where
    L: ControlLink,
    W: RunnerWait,
    P: RunnerPlatform,
    C: MonotonicClock,
{
    /// The ordinary stops of the last scan are forgotten when the scan can take stops, as no scan
    /// with debugging disabled takes one, so such a scan touches no debugger state (checklist P1-6).
    fn scan_begins(&self) -> bool {
        let enabled = self.debug_enabled();
        if enabled {
            self.debug.begin_cycle();
        }
        enabled
    }

    fn at_statement(
        &self,
        at: &StatementStart<'_>,
        names: Option<&dyn Names>,
    ) -> Result<Boundary, RuntimeError> {
        #[cfg(test)]
        assert!(
            self.cells_free(),
            "a cell of the loop is borrowed when the statement hook is called"
        );
        self.debug.at_statement(at, names)
    }

    fn hold_compiled(
        &self,
        at: &StatementStart<'_>,
        view: &CompiledHeld<'_>,
    ) -> Result<(), RuntimeError> {
        self.hold_with(at, &HeldCompiled { view }, view.operations)
    }

    fn stop_points(&self) -> super::debugger::StopPoints {
        self.debug.stop_points()
    }

    #[cfg(test)]
    fn cells_free(&self) -> bool {
        Shell::cells_free(self)
    }
}

impl<L, W, P, C> Shell<L, W, P, C>
where
    L: ControlLink,
    W: RunnerWait,
    P: RunnerPlatform,
    C: MonotonicClock,
{
    /// Holds the scan before the statement `at` until the debugger releases it, serving the link
    /// with `program` as the installed program and running its `operations`.
    fn hold_with(
        &self,
        at: &StatementStart<'_>,
        program: &dyn ProgramView,
        operations: &Operations,
    ) -> Result<(), RuntimeError> {
        #[cfg(test)]
        assert!(
            self.cells_free(),
            "a cell of the loop is borrowed when a hold begins"
        );
        // A recording tells a held scan, which no replay could run, by this count (specification
        // 48 RU-59).
        self.holds.set(self.holds.get().saturating_add(1));
        loop {
            let token = self.wake_token();
            // A scan that the debugger holds reaches no boundary, so the change that waits for one is
            // withdrawn here after five seconds, and the requests behind its reply are served again.
            self.expire_change();
            let more_frames = self.serve_held(program);
            self.idle();
            operations.run_due(&self.clock);
            self.feed();
            if self.take_fault() {
                return Err(RuntimeError::InvalidExecutionState);
            }
            if !self.debug.holds(at)? {
                return Ok(());
            }
            if more_frames {
                continue;
            }
            let now = self.clock.now();
            let mut deadline = now.saturating_add(self.feed_interval());
            if self.link_sending() {
                // A reply in flight is driven to its end within a millisecond, as between scans
                // (specification 34, PORT-05).
                deadline = deadline.min(now.saturating_add(REPLY_SERVICE_INTERVAL));
            }
            if let Some(expiry) = self.change.expiry() {
                deadline = deadline.min(expiry);
            }
            if let Some(due) = self.idle_due(now) {
                deadline = deadline.min(due);
            }
            if let Some(due) = operations.next_due() {
                deadline = deadline.min(due);
            }
            if let Err(failure) = self.wait_until(deadline, token) {
                // The run ends with this failure at its next pass, as it ends when the wait fails
                // between scans; the scan fails now, because it cannot be held without a wait.
                self.set_port_failure(failure);
                return Err(RuntimeError::ControlError(SmolStr::new_static(
                    "the wait failed while the debugger held the scan",
                )));
            }
        }
    }

    /// Serves up to [`FRAMES_PER_PASS`] requests of a hold, in the order the link received them,
    /// and returns true when it stops with the link not yet dry. A hold has no boundary that a
    /// request could delay, so it starts every request it finds.
    fn serve_held(&self, program: &dyn ProgramView) -> bool {
        for _ in 0..FRAMES_PER_PASS {
            let Some(received) = self.next_frame() else {
                return false;
            };
            let after_response = self.serve(received, program);
            self.note_reply(after_response);
        }
        true
    }
}
