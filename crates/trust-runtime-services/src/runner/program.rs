//! The program of the resource loop: the installed one, or why a device has none
//! (specification 34, STATE-08).

use alloc::format;
use alloc::string::ToString;
use alloc::vec::Vec;

use smol_str::SmolStr;
use trust_runtime_core::cycle::CycleHooks;
use trust_runtime_core::error::RuntimeError;
use trust_runtime_core::io_address::IoAddress;
use trust_runtime_core::io_image::FlatImages;
use trust_runtime_core::memory::Generation;
use trust_runtime_core::native::fault_place::RaisedFault;
use trust_runtime_core::native::tool::MethodCallError;
use trust_runtime_core::ports::{MonotonicInstant, TimeSpan};
use trust_runtime_core::retain::RestartMode;
use trust_runtime_core::retain::RetainApplyEvent;
use trust_runtime_core::value::{Duration, Value};
use trust_runtime_core::watchdog::{FaultPolicy, WatchdogPolicy};

use super::cycle::{ResourceCycle, RetainSource, TaskDescriptor};
use super::hold::HoldHandle;
use super::operations::Operations;
use crate::cycle_step::{StepOutcome, StepRefusal, StepRequest};
use crate::method_call::MethodCall;
use crate::metrics::ProgramMemory;
use crate::status::IoDriverStatus;

/// The program the loop runs, or the reason a device has none: its application region holds no
/// program, or one that the device refused.
///
/// Without a program the resource stays Stopped and has no boundary, so the loop asks for no
/// scan, fault, stop or restart; the dispatcher refuses `restart` with the reason before one
/// could be asked. A missing program answers as a program with nothing to run, and the scan and
/// the restart, which would run one, fail with the reason.
pub(super) enum Program<Y> {
    /// The installed program.
    Installed(Y),
    /// No program is installed, for this reason.
    Missing(SmolStr),
}

impl<Y> Program<Y> {
    /// Why no program is installed, as the program holds it: a copy that allocates nothing.
    pub(super) fn missing_reason(&self) -> Option<SmolStr> {
        match self {
            Self::Installed(_) => None,
            Self::Missing(reason) => Some(reason.clone()),
        }
    }
}

/// The failure of a scan or a restart that would need the missing program, and of a program that
/// cannot be loaded in place (specification 34 STATE-08).
pub(super) fn no_program(reason: &str) -> RuntimeError {
    RuntimeError::ControlError(SmolStr::new(format!("no installed program: {reason}")))
}

impl<Y: ResourceCycle> ResourceCycle for Program<Y> {
    fn leave(&mut self) -> Result<(), RuntimeError> {
        match self {
            Self::Installed(cycle) => cycle.leave(),
            Self::Missing(_) => Ok(()),
        }
    }

    fn tasks(&self) -> Vec<TaskDescriptor> {
        match self {
            Self::Installed(cycle) => cycle.tasks(),
            Self::Missing(_) => Vec::new(),
        }
    }

    fn programs(&self) -> Vec<SmolStr> {
        match self {
            Self::Installed(cycle) => cycle.programs(),
            Self::Missing(_) => Vec::new(),
        }
    }

    fn cycle_interval(&self) -> Duration {
        match self {
            Self::Installed(cycle) => cycle.cycle_interval(),
            Self::Missing(_) => Duration::ZERO,
        }
    }

    fn watchdog(&self) -> WatchdogPolicy {
        match self {
            Self::Installed(cycle) => cycle.watchdog(),
            Self::Missing(_) => WatchdogPolicy::default(),
        }
    }

    fn fault_policy(&self) -> FaultPolicy {
        match self {
            Self::Installed(cycle) => cycle.fault_policy(),
            Self::Missing(_) => FaultPolicy::Halt,
        }
    }

    fn hang_action(&self) -> trust_runtime_core::deployment::HangAction {
        match self {
            Self::Installed(cycle) => cycle.hang_action(),
            Self::Missing(_) => trust_runtime_core::deployment::HangAction::Fault,
        }
    }

    fn apply_policies(&mut self, policies: crate::resource::commands::SchedulerPolicies) {
        if let Self::Installed(cycle) = self {
            cycle.apply_policies(policies);
        }
    }

    fn held_time(&self) -> TimeSpan {
        match self {
            Self::Installed(cycle) => cycle.held_time(),
            // A missing program runs no scan, so no scan is held.
            Self::Missing(_) => TimeSpan::ZERO,
        }
    }

    fn run_scan(
        &mut self,
        now: Duration,
        deadline: Option<MonotonicInstant>,
        observer: &mut dyn CycleHooks,
    ) -> Result<(), RuntimeError> {
        match self {
            Self::Installed(cycle) => cycle.run_scan(now, deadline, observer),
            Self::Missing(reason) => Err(no_program(reason)),
        }
    }

    fn allocator_operations(&self) -> Option<u32> {
        match self {
            Self::Installed(cycle) => cycle.allocator_operations(),
            Self::Missing(_) => None,
        }
    }

    fn last_scan_allocations(&self) -> Option<u64> {
        match self {
            Self::Installed(cycle) => cycle.last_scan_allocations(),
            Self::Missing(_) => None,
        }
    }

    fn program_memory(&self) -> Option<ProgramMemory> {
        match self {
            Self::Installed(cycle) => cycle.program_memory(),
            Self::Missing(_) => None,
        }
    }

    fn latch_fault(&mut self, fault: RuntimeError) {
        if let Self::Installed(cycle) = self {
            cycle.latch_fault(fault);
        }
    }

    fn apply_safe_outputs(&mut self) -> Result<Vec<(IoAddress, Value)>, RuntimeError> {
        match self {
            Self::Installed(cycle) => cycle.apply_safe_outputs(),
            Self::Missing(_) => Ok(Vec::new()),
        }
    }

    fn scan_images(&self) -> Option<&FlatImages> {
        match self {
            Self::Installed(cycle) => cycle.scan_images(),
            Self::Missing(_) => None,
        }
    }

    fn save_retain(&mut self) -> Result<(), RuntimeError> {
        match self {
            Self::Installed(cycle) => cycle.save_retain(),
            Self::Missing(_) => Ok(()),
        }
    }

    fn restart(
        &mut self,
        mode: RestartMode,
        source: RetainSource,
        at: Duration,
    ) -> Result<Vec<RetainApplyEvent>, RuntimeError> {
        match self {
            Self::Installed(cycle) => cycle.restart(mode, source, at),
            Self::Missing(reason) => Err(no_program(reason)),
        }
    }

    fn reset_task_timing(&mut self, now: Duration) {
        if let Self::Installed(cycle) = self {
            cycle.reset_task_timing(now);
        }
    }

    fn generation(&self) -> Generation {
        match self {
            Self::Installed(cycle) => cycle.generation(),
            // A missing program has no state to be in a generation; none follows it.
            Self::Missing(_) => Generation::FIRST,
        }
    }

    fn io_drivers(&self) -> Vec<IoDriverStatus> {
        match self {
            Self::Installed(cycle) => cycle.io_drivers(),
            Self::Missing(_) => Vec::new(),
        }
    }

    fn step(
        &mut self,
        request: &StepRequest,
        restart_at: Duration,
        deadline: Option<MonotonicInstant>,
    ) -> Result<StepOutcome, StepRefusal> {
        match self {
            Self::Installed(cycle) => cycle.step(request, restart_at, deadline),
            Self::Missing(reason) => Err(StepRefusal::NoProgram(reason.to_string())),
        }
    }

    fn call_method(&mut self, call: &MethodCall, now: Duration) -> Result<Value, MethodCallError> {
        match self {
            Self::Installed(cycle) => cycle.call_method(call, now),
            Self::Missing(reason) => Err(MethodCallError::Refused(no_program(reason))),
        }
    }

    fn attach_hold(&mut self, hold: HoldHandle) {
        if let Self::Installed(cycle) = self {
            cycle.attach_hold(hold);
        }
    }

    fn compiled_view(&self) -> Option<super::cycle::CompiledView<'_>> {
        match self {
            Self::Installed(cycle) => cycle.compiled_view(),
            Self::Missing(_) => None,
        }
    }

    fn variables_memory(&self) -> Option<&dyn trust_runtime_core::native::memory::ProgramMemory> {
        match self {
            Self::Installed(cycle) => cycle.variables_memory(),
            Self::Missing(_) => None,
        }
    }

    fn display_path(&self, path: &str) -> Option<alloc::string::String> {
        match self {
            Self::Installed(cycle) => cycle.display_path(path),
            Self::Missing(_) => None,
        }
    }

    fn faulted(&self) -> bool {
        match self {
            Self::Installed(cycle) => cycle.faulted(),
            Self::Missing(_) => false,
        }
    }

    fn operations(&self) -> Option<&Operations> {
        match self {
            Self::Installed(cycle) => cycle.operations(),
            Self::Missing(_) => None,
        }
    }

    fn operations_mut(&mut self) -> Option<&mut Operations> {
        match self {
            Self::Installed(cycle) => cycle.operations_mut(),
            Self::Missing(_) => None,
        }
    }

    fn raised_fault(&self) -> RaisedFault {
        match self {
            Self::Installed(cycle) => cycle.raised_fault(),
            Self::Missing(_) => RaisedFault::None,
        }
    }
}
