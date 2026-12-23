//! The task phases of a compiled program's scan on their way to the loop's observer, and its stops on
//! their way to the debugger (specification 44 §13.2 and §13.3).

use trust_runtime_core::cycle::{CycleHooks, CyclePhase};
use trust_runtime_core::error::RuntimeError;
use trust_runtime_core::io_image::FlatImages;
use trust_runtime_core::native::program::ScanHooks;
use trust_runtime_core::native::stop::Stop;
use trust_runtime_core::native::variables::{CompiledAccessPoint, CompiledVariables};
use trust_runtime_core::ports::MonotonicClock;
use trust_runtime_core::value::Duration;

use super::debug::CompiledDebug;
use crate::runner::hold::CompiledHold;
use crate::runner::operations::Operations;

/// The task phases of one scan, forwarded to the loop's observer with the image's task numbered as
/// the cycle's [`ResourceCycle::tasks`] number it. The first error the observer returns ends the
/// forwarding and fails the scan once the program returns. With the platform's allocator count,
/// it counts the observer's own operations, which are not the program's.
pub(super) struct TaskPhases<'h, 'o, H> {
    pub(super) observer: &'h mut (dyn CycleHooks + 'o),
    pub(super) now: Duration,
    pub(super) images: &'h FlatImages,
    pub(super) task_index: &'h [Option<usize>],
    pub(super) error: Option<RuntimeError>,
    pub(super) operations: Option<fn() -> u32>,
    pub(super) observer_operations: u32,
    pub(super) debug: &'h CompiledDebug<H>,
    /// The library code, whose operations run on while a debugger holds the scan.
    pub(super) library: &'h Operations,
    pub(super) clock: &'h dyn MonotonicClock,
}

impl<H> TaskPhases<'_, '_, H> {
    /// Forwards the phase of image task `task`: `phase` of its index among the cycle's tasks, or
    /// `background` for the image's background task, which runs the programs outside every task.
    fn forward(
        &mut self,
        task: usize,
        phase: impl FnOnce(usize) -> CyclePhase,
        background: Option<CyclePhase>,
    ) {
        let phase = match self.task_index.get(task) {
            Some(Some(index)) => phase(*index),
            Some(None) => match background {
                Some(phase) => phase,
                None => return,
            },
            None => return,
        };
        self.report(phase);
    }

    /// Reports `phase` to the observer, unless an earlier phase failed the scan; the observer's
    /// allocations are counted apart from the program's.
    fn report(&mut self, phase: CyclePhase) {
        if self.error.is_some() {
            return;
        }
        let before = self.operations.map(|operations| operations());
        let result = self
            .observer
            .on_compiled_phase(phase, self.now, self.images);
        if let Some((before, after)) = before.zip(self.operations.map(|operations| operations())) {
            self.observer_operations = self
                .observer_operations
                .wrapping_add(after.wrapping_sub(before));
        }
        if let Err(error) = result {
            self.error = Some(error);
        }
    }
}

impl<H: CompiledHold> ScanHooks for TaskPhases<'_, '_, H> {
    fn task_overrun(&mut self, task: usize, missed: u64) {
        self.forward(
            task,
            |index| CyclePhase::TaskOverrun { index, missed },
            None,
        );
    }

    fn task_started(&mut self, task: usize) {
        self.forward(
            task,
            CyclePhase::TaskStart,
            Some(CyclePhase::BackgroundStart(task)),
        );
    }

    fn task_finished(&mut self, task: usize) {
        self.forward(task, CyclePhase::TaskEnd, Some(CyclePhase::BackgroundEnd));
    }

    fn program_started(&mut self, entry: usize) {
        self.report(CyclePhase::ProgramStart(entry));
    }

    fn program_finished(&mut self, entry: usize) {
        self.report(CyclePhase::ProgramEnd(entry));
    }

    /// A task's boundary reaches the observer as the access point `TaskStart` or `TaskEnd` of the
    /// task's number among the cycle's tasks, `None` for the image's background task (specification
    /// 44 §13.3), unless an earlier phase failed the scan; the observer's allocations are counted
    /// apart from the program's.
    fn task_boundary(
        &mut self,
        task: usize,
        start: bool,
        variables: &mut dyn CompiledVariables,
    ) -> Result<(), RuntimeError> {
        if self.error.is_some() {
            return Ok(());
        }
        let Some(index) = self.task_index.get(task).copied() else {
            return Ok(());
        };
        let point = if start {
            CompiledAccessPoint::TaskStart(index)
        } else {
            CompiledAccessPoint::TaskEnd(index)
        };
        let before = self.operations.map(|operations| operations());
        let result = self.observer.on_compiled_access(point, self.now, variables);
        if let Some((before, after)) = before.zip(self.operations.map(|operations| operations())) {
            self.observer_operations = self
                .observer_operations
                .wrapping_add(after.wrapping_sub(before));
        }
        result
    }

    /// A statement whose bit is set stops (specification 44 §13.2): the debugger decides there,
    /// and holds the scan while the loop serves the link. The Live Values queued during a hold
    /// reach the program when it ends, before the statement runs, as at a cycle start; the
    /// statements are then armed as the debugger gives them for the rest of the scan.
    fn on_stop(&mut self, stop: &mut Stop<'_>) -> Result<(), RuntimeError> {
        if self.debug.at_stop(stop, self.library, self.clock)? {
            self.observer
                .on_compiled_access(CompiledAccessPoint::HoldEnd, self.now, stop)?;
        }
        self.debug.arm_stop(stop);
        Ok(())
    }
}
