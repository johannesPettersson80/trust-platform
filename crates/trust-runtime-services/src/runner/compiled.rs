//! A compiled program as the resource loop drives it (specification 44 §8.7): the
//! [`ResourceCycle`] of a device that runs program images, over the kernel's [`NativeProgram`] with
//! the platform's process I/O.
//!
//! A scan keeps the engine cycle's order and output rules (specification 34 §8, CYCLE-01 to
//! CYCLE-06): the drivers read the inputs, the program samples them, runs its due tasks by priority
//! and then its programs without a task, and stages its outputs; the scan's deadline is checked; the
//! snapshot is published after the output sample; then the drivers drive the outputs. A fault of the
//! module ends the scan before any output is driven, and a latched fault refuses every scan until a
//! restart (STATE-04). The loop's observers see the cycle's start, the input sample, each task's
//! overruns, start and end, the output sample and the cycle's end, in an engine scan's order,
//! through [`CycleHooks::on_compiled_phase`].
//!
//! A stepped scan (`cycle.step`, specification 11 §6.8.1) runs the same scan without the drivers,
//! the observers and the capture of the retained values, the names found in the image's symbol
//! table as the test harness finds them.
//!
//! A cycle built with [`CompiledCycle::with_retain`] also holds the chip's checkpoint store, as an
//! engine cycle does (specification 34 §10; specification 44 §11): the retained values are captured
//! through the image's retain map after the observers saw the output sample, a pending checkpoint
//! advances between scans, a stop completes it, and a warm restart from the checkpoint restores it
//! by name. Without one, a stop saves nothing and a warm restart keeps the retained values the
//! program holds in its memory.

use alloc::boxed::Box;
use alloc::string::ToString;
use alloc::vec::Vec;

use smol_str::SmolStr;
use trust_runtime_core::cycle::{CycleHooks, CyclePhase};
use trust_runtime_core::error::RuntimeError;
use trust_runtime_core::io_address::IoAddress;
use trust_runtime_core::io_image::{write_flat_image, FlatImages};
use trust_runtime_core::memory::Generation;
use trust_runtime_core::native::fault_place::RaisedFault;
use trust_runtime_core::native::image::BACKGROUND_PRIORITY;
use trust_runtime_core::native::library_code::FamilyFault;
use trust_runtime_core::native::program::{ModuleCode, NativeProgram, NoHooks, ScanHooks};
use trust_runtime_core::native::stop::Stop;
use trust_runtime_core::native::tool::MethodCallError;
use trust_runtime_core::native::variables::{CompiledAccessPoint, CompiledVariables};
use trust_runtime_core::ports::{MonotonicClock, MonotonicInstant, TimeSpan};
use trust_runtime_core::retain::RetainApplyEvent;
use trust_runtime_core::retain::{RestartMode, RetainSnapshot};
use trust_runtime_core::trace::replay::ReplayedFault;
use trust_runtime_core::value::{Duration, Value};
use trust_runtime_core::watchdog::{FaultPolicy, WatchdogPolicy};

use super::cycle::{CompiledView, CycleSettings, ResourceCycle, RetainSource, TaskDescriptor};
use super::hold::{CompiledHold, HoldHandle};
use super::operations::{nanos, OperationWorker, Operations};
use super::process_io::ProcessIo;
use super::retain::{CycleRetain, RetainConfig, RetainStore};
use crate::cycle_step::{StepOutcome, StepRefusal, StepRequest};
use crate::debug::sources::fault_at;
use crate::method_call::{MethodCall, ALLOWANCE};
use crate::metrics::{MemoryFigure, ProgramMemory, RustPouStats};
use crate::status::IoDriverStatus;

/// The installed compiled program of a device: the kernel's program of an admitted image, with the
/// platform's process I/O and clock.
///
/// `'i` is the life of the image, which a chip maps for as long as the program runs. `C` is the
/// platform's monotonic clock, `I` its process I/O, `K` where the module's code is, `H` the hold of
/// its debugger and `R` where it keeps the retained values: on a chip the loop's [`HoldHandle`] and
/// the checkpoint log [`RetainStore`]; a computer gives its own (specification 44 §8.8).
pub struct CompiledCycle<'i, C, I, K, H = HoldHandle, R = RetainStore> {
    program: NativeProgram<'i, K>,
    /// The program's library code, and who runs its operations (specification 44 §8.11).
    library: Operations,
    io: I,
    settings: CycleSettings,
    clock: C,
    /// The configured tasks, in the image's order without the programs that have no task.
    tasks: Vec<TaskDescriptor>,
    /// For each task of the image, its index in `tasks`; `None` for the programs without a task.
    task_index: Vec<Option<usize>>,
    /// The process images as the last completed scan left them.
    images: FlatImages,
    generation: Generation,
    /// The fault of library code that ended the last cycle (specification 44 NX-32).
    library_fault: Option<RaisedFault>,
    /// The fault latched since the last restart.
    fault: Option<RuntimeError>,
    /// The platform's count of its allocator operations, when it counts them.
    operations: Option<fn() -> u32>,
    /// The allocator operations the last scan's program made.
    last_allocations: Option<u64>,
    /// The checkpoint store of the retained values, when the program keeps them.
    retain: Option<R>,
    /// The logical time of the last scan, which a stop's checkpoint carries.
    now: Duration,
    /// The debugger: the loop's hold, the statement table's sources and the armed statements
    /// (specification 44 §13.2).
    debug: debug::CompiledDebug<H>,
    /// The output image the drivers last took, which a commit that fails restores, so that a safe
    /// state starts from it (specification 10 §4.7).
    committed: Vec<u8>,
}

impl<'i, C: MonotonicClock, I: ProcessIo, K: ModuleCode> CompiledCycle<'i, C, I, K> {
    /// Starts `program` as power-on starts it, with a cold restart (specification 44 §6.7), over the
    /// process I/O `io` with `settings`. The resource loop then starts its task timing.
    ///
    /// # Errors
    ///
    /// The fault of the program's cold-start initialization.
    pub fn start(
        mut program: NativeProgram<'i, K>,
        io: I,
        settings: CycleSettings,
        clock: C,
    ) -> Result<Self, RuntimeError> {
        program.cold_start(Duration::ZERO)?;
        Ok(Self::built(program, io, settings, clock))
    }

    /// This cycle with the checkpoint store of `retain` (specification 34 §10; specification 44
    /// §11): the persister opens the log over the platform's flash, and the capture reserves the
    /// program's largest retained payload, so that no capture grows it (specification 34 MEM-09).
    ///
    /// # Errors
    ///
    /// The [`RuntimeError`] of a checkpoint log that cannot be opened, of a retain map that does not
    /// read, or of a heap without room for the capture.
    pub fn with_retain(self, retain: RetainConfig) -> Result<Self, RuntimeError> {
        self.with_retain_store(RetainStore::open(retain)?)
    }
}

/// The recorded cycle that a replay's scan runs (specification 48 RU-60): its task activations,
/// each a task's index and logical time, its input image, and the fault of library code that ended it.
#[derive(Clone, Copy)]
struct Replayed<'r> {
    activations: &'r [(usize, Duration)],
    inputs: &'r [u8],
    fault: Option<&'r ReplayedFault>,
}

impl<'i, C: MonotonicClock, I: ProcessIo, K: ModuleCode, H: CompiledHold, R: CycleRetain>
    CompiledCycle<'i, C, I, K, H, R>
{
    /// The cycle of `program`, not started, over the process I/O `io` with `settings`, as a
    /// computer composes it (specification 44 §8.8): the platform restarts it, cold or warm from its
    /// retained values ([`ResourceCycle::restart`]), and then starts its task timing.
    #[must_use]
    pub fn unstarted(
        program: NativeProgram<'i, K>,
        io: I,
        settings: CycleSettings,
        clock: C,
    ) -> Self {
        Self::built(program, io, settings, clock)
    }

    /// The cycle of `program` as its memory is, in the first generation: its tasks, its snapshot
    /// and its debugger. Its programs without a task run at the settings' cycle interval, which
    /// their activations read as the task's interval (specification 44 §8.2); a computer, whose
    /// scheduler paces the cycle, gives the program its own ([`NativeProgram::set_cycle_interval`]).
    fn built(mut program: NativeProgram<'i, K>, io: I, settings: CycleSettings, clock: C) -> Self {
        program.set_cycle_interval(settings.cycle_interval);
        let debug = debug::CompiledDebug::new(&program.image());
        let mut tasks = Vec::new();
        let task_index = program
            .tasks()
            .map(|(name, priority)| {
                (priority != BACKGROUND_PRIORITY).then(|| {
                    tasks.push(TaskDescriptor {
                        name: SmolStr::new(name),
                        priority,
                    });
                    tasks.len() - 1
                })
            })
            .collect();
        let mut images = FlatImages::default();
        program.copy_images(&mut images);
        let committed = program.outputs.clone();
        Self {
            library: Operations::new(program.take_library()),
            program,
            io,
            settings,
            clock,
            tasks,
            task_index,
            images,
            generation: Generation::FIRST,
            library_fault: None,
            fault: None,
            operations: None,
            last_allocations: None,
            retain: None,
            now: Duration::ZERO,
            debug,
            committed,
        }
    }

    /// This cycle with `store` keeping its retained values (specification 34 §10; specification 44
    /// §11): the capture reserves the program's largest retained payload, so that no capture grows
    /// it (specification 34 MEM-09).
    ///
    /// # Errors
    ///
    /// The [`RuntimeError`] of a retain map that does not read, or of a memory without room for the
    /// capture.
    pub fn with_retain_store(mut self, store: R) -> Result<Self, RuntimeError> {
        self.set_retain_store(store)?;
        Ok(self)
    }

    /// Keeps the retained values in `store` from now on, as [`Self::with_retain_store`] does: a
    /// computer sets its retain file when its configuration names one.
    ///
    /// # Errors
    ///
    /// As [`Self::with_retain_store`]; the cycle keeps the store it had.
    pub fn set_retain_store(&mut self, mut store: R) -> Result<(), RuntimeError> {
        store.reserve(self.program.retain_payload_bound()?)?;
        self.retain = Some(store);
        Ok(())
    }

    /// Where the cycle keeps the retained values, when it keeps them.
    pub fn retain_store(&self) -> Option<&R> {
        self.retain.as_ref()
    }

    /// Where the cycle keeps the retained values, when it keeps them.
    pub fn retain_store_mut(&mut self) -> Option<&mut R> {
        self.retain.as_mut()
    }

    /// The fault the cycle latched since its last restart (STATE-04).
    pub fn fault(&self) -> Option<&RuntimeError> {
        self.fault.as_ref()
    }

    /// Attaches the platform's hold, which the stops of a debug image's scans go to (specification
    /// 44 §13.2): a computer attaches its debugger's; a chip's loop attaches its own through
    /// [`ResourceCycle::attach_hold`].
    pub fn attach_compiled_hold(&mut self, hold: H) {
        self.debug.hold = Some(hold);
    }

    /// Has `worker` run the operations of the program's library code from its next exchange point on
    /// (specification 44 NX-27): a computer's communication worker. Without one the resource loop
    /// runs them ([`ResourceCycle::operations`]).
    pub fn set_operation_worker(&mut self, worker: Box<dyn OperationWorker>) {
        self.library.set_worker(worker);
    }

    /// This cycle, which counts the allocator operations of each scan's program with
    /// `operations`, the platform's count in 32 bits that wrap, which must allocate nothing
    /// (specification 34, "The allocation count").
    #[must_use]
    pub fn with_allocator_operations(mut self, operations: fn() -> u32) -> Self {
        self.operations = Some(operations);
        self
    }

    /// The program the cycle runs.
    pub fn program(&self) -> &NativeProgram<'i, K> {
        &self.program
    }

    /// The program the cycle runs, which a computer's simulation and mesh write between scans, as
    /// they write an interpreted program's (specification 44 §8.8).
    pub fn program_mut(&mut self) -> &mut NativeProgram<'i, K> {
        &mut self.program
    }

    /// The output image that the drivers last took.
    pub fn committed_outputs(&self) -> &[u8] {
        &self.committed
    }

    /// The settings the cycle runs with: the safe outputs a stop and a fault drive.
    pub fn settings(&self) -> &CycleSettings {
        &self.settings
    }

    /// The settings the cycle runs with, which a computer changes when its configuration does
    /// (specification 44 §8.8): the safe outputs a stop and a fault drive.
    pub fn settings_mut(&mut self) -> &mut CycleSettings {
        &mut self.settings
    }

    /// The process I/O the cycle drives, for reading its drivers' facts.
    pub fn process_io(&self) -> &I {
        &self.io
    }

    /// The process I/O, whose drivers a computer adds as its configuration names them.
    pub fn process_io_mut(&mut self) -> &mut I {
        &mut self.io
    }

    /// The process images as the last completed scan left them.
    pub fn images(&self) -> &FlatImages {
        &self.images
    }

    /// Arms the program's statements for the scan that begins, as the debugger gives them while
    /// the platform enables debugging, and publishes the I/O health a hold reports
    /// (specification 44 §13.2). A scan that no debugger can hold arms nothing.
    fn arm(&mut self) {
        let debugging = self.debug.hold.as_ref().is_some_and(H::scan_begins);
        if debugging {
            self.debug.drivers.set(self.io.driver_health());
        }
        let points = self.debug.stop_points(debugging);
        if self.debug.rearms(&points) {
            let wanted = debug::wanted(&self.program.image(), &points);
            self.program.arm(points.every, &|id| {
                usize::try_from(id)
                    .ok()
                    .and_then(|id| wanted.get(id))
                    .copied()
                    .unwrap_or(false)
            });
        }
    }

    /// The commit of a scan's outputs: the deadline, the output Live Values, the retained values'
    /// capture and the drivers, in that order (specification 10 §4.7, steps 5 and 6).
    fn commit(
        &mut self,
        now: Duration,
        deadline: Option<MonotonicInstant>,
        held_before: TimeSpan,
        observer: &mut dyn CycleHooks,
    ) -> Result<(), RuntimeError> {
        // The scan's deadline is checked before anything is published, as the engine checks it
        // before it publishes its outputs (specification 34 TIME-04); the debugger's holds in the
        // scan are no active time and move it (specification 11 §6.6).
        let held = self
            .debug
            .holds
            .held_at(|| self.clock.now())
            .saturating_sub(held_before);
        if deadline.is_some_and(|deadline| self.clock.now() > deadline.saturating_add(held)) {
            return Err(RuntimeError::ExecutionTimeout);
        }
        self.refuse_beside_a_hang()?;
        observer.on_compiled_access(CompiledAccessPoint::BeforeOutputs, now, &mut self.program)?;
        self.program.copy_images(&mut self.images);
        observer.on_compiled_phase(CyclePhase::BeforeOutputSample, now, &self.images)?;
        // The retained values are captured and offered where an engine cycle captures them; a
        // retain failure fails the scan before its outputs are driven (specification 11 §6.7).
        if let Some(retain) = self.retain.as_mut() {
            let program = &self.program;
            retain.capture_with(now, &mut |capture| program.capture_retain(capture))?;
        }
        observer.on_compiled_phase(CyclePhase::AfterOutputSample, now, &self.images)?;
        // The supervisor can declare a hang at any moment, so nothing comes between this and the drivers.
        self.refuse_beside_a_hang()?;
        self.io.write_outputs(&self.program.outputs)
    }

    /// Ends the scan once a call of an operation is hung: no output image is committed then
    /// (specification 44 NX-33).
    fn refuse_beside_a_hang(&self) -> Result<(), RuntimeError> {
        if self.library.is_hung() {
            return Err(RuntimeError::WatchdogTimeout);
        }
        Ok(())
    }

    /// The exchange point of the program's library code in the cycle at `now` (specification 44
    /// NX-26). A fault ends the cycle before its tasks run (NX-32); the operations run on through it
    /// (NX-27).
    fn exchange(
        &mut self,
        now: Duration,
        observer: &mut dyn CycleHooks,
    ) -> Result<(), RuntimeError> {
        let library = self.library.quiesced();
        let clock = nanos(self.clock.now());
        let result = library.exchange_point(&mut self.program, clock, now, observer);
        self.library.go_on();
        self.library_fault = result.as_ref().err().map(FamilyFault::raised);
        result.map_err(|fault| fault.fault.error)
    }

    /// The scan of [`ResourceCycle::run_scan`] and, with `replay`, of [`ResourceCycle::replay_scan`]:
    /// the trace's activations and input image (specification 48 RU-60) in place of the tasks due
    /// and the drivers' read.
    fn scan_with(
        &mut self,
        now: Duration,
        deadline: Option<MonotonicInstant>,
        observer: &mut dyn CycleHooks,
        replay: Option<Replayed<'_>>,
    ) -> Result<(), RuntimeError> {
        if let Some(fault) = &self.fault {
            return Err(fault.clone());
        }
        self.now = now;
        self.library_fault = None;
        self.arm();
        let held_before = self.debug.holds.held_at(|| self.clock.now());
        observer.on_compiled_phase(CyclePhase::CycleStart, now, &self.images)?;
        observer.on_compiled_access(CompiledAccessPoint::CycleStart, now, &mut self.program)?;
        observer.on_compiled_phase(CyclePhase::BeforeInputSample, now, &self.images)?;
        match replay {
            // A replay's scan takes the trace's input image, the bytes both images have
            // (specification 48 RU-60).
            Some(Replayed { inputs, .. }) => {
                let shared = inputs.len().min(self.program.inputs.len());
                self.program.inputs[..shared].copy_from_slice(&inputs[..shared]);
            }
            None => self.io.read_inputs(&mut self.program.inputs)?,
        }
        observer.on_compiled_access(CompiledAccessPoint::AfterInputs, now, &mut self.program)?;
        match replay {
            // A replay runs no library code: what the exchanges wrote is among its trace's changes,
            // and the fault that one of them raised ends the scan here again (specification 48
            // RU-60).
            Some(replayed) => {
                if let Some(fault) = replayed.fault {
                    self.library_fault = Some(fault.raised);
                    return Err(fault.error.clone());
                }
            }
            None if self.library.exchanges() => self.exchange(now, observer)?,
            None => {}
        }
        observer.on_compiled_access(CompiledAccessPoint::AfterExchange, now, &mut self.program)?;
        let mut phases = TaskPhases {
            observer: &mut *observer,
            now,
            images: &self.images,
            task_index: &self.task_index,
            error: None,
            operations: self.operations,
            observer_operations: 0,
            debug: &self.debug,
            library: &self.library,
            clock: &self.clock,
        };
        let before = self.operations.map(|operations| operations());
        let result = match replay {
            Some(Replayed { activations, .. }) => {
                self.program.replay_scan(activations, &mut phases)
            }
            None => self.program.scan(now, &mut phases),
        };
        // The observer's own operations inside the scan are the services', not the program's.
        let observer_operations = phases.observer_operations;
        self.last_allocations = before
            .zip(self.operations.map(|operations| operations()))
            .map(|(before, after)| {
                u64::from(after.wrapping_sub(before).wrapping_sub(observer_operations))
            });
        // The program's outputs are published, not yet committed: the fault of a failure from here on
        // restores the image that the drivers last took (specification 10 §4.7).
        let outcome = phases
            .error
            .map_or(result, Err)
            .and_then(|()| self.commit(now, deadline, held_before, observer));
        // What the scan's calls changed in a debug image's Rust POU records, a faulted scan's too
        // (specification 48 RU-49).
        self.program.report_rust_times(now, observer);
        outcome?;
        self.committed.clone_from(&self.program.outputs);
        observer.on_compiled_phase(CyclePhase::CycleEnd, now, &self.images)
    }

    /// Takes the program's outputs back to the image that the drivers last took: what was written
    /// since and not committed goes, so that a safe state changes only the outputs that it names
    /// (specification 11 §6.6) and a restart goes on from what the drivers hold (§6.7).
    fn restore_outputs(&mut self) {
        self.program.take_outputs(&self.committed);
    }
}

impl<C: MonotonicClock, I: ProcessIo, K: ModuleCode, H: CompiledHold, R: CycleRetain> ResourceCycle
    for CompiledCycle<'_, C, I, K, H, R>
{
    fn tasks(&self) -> Vec<TaskDescriptor> {
        self.tasks.clone()
    }

    fn programs(&self) -> Vec<SmolStr> {
        self.program.program_names()
    }

    fn cycle_interval(&self) -> Duration {
        self.settings.cycle_interval
    }

    fn watchdog(&self) -> WatchdogPolicy {
        self.settings.watchdog
    }

    fn fault_policy(&self) -> FaultPolicy {
        self.settings.fault_policy
    }

    fn hang_action(&self) -> trust_runtime_core::deployment::HangAction {
        self.settings.hang_action
    }

    fn apply_policies(&mut self, policies: crate::resource::commands::SchedulerPolicies) {
        self.settings.watchdog = policies.watchdog;
        self.settings.fault_policy = policies.fault_policy;
        if let Some(retain) = self.retain.as_mut() {
            retain.set_save_interval(policies.retain_save_interval);
        }
    }

    /// The debugger's holds, which are no active time (specification 11 §6.6; specification 44
    /// §13.2).
    fn held_time(&self) -> TimeSpan {
        self.debug.holds.held_at(|| self.clock.now())
    }

    fn allocator_operations(&self) -> Option<u32> {
        self.operations.map(|operations| operations())
    }

    /// The allocator operations the program and the kernel made in the last scan, the drivers and
    /// the hooks not counted.
    fn last_scan_allocations(&self) -> Option<u64> {
        self.last_allocations
    }

    /// The image's memory figure (specification 44 §10.4) in the parts `status` reports: the areas
    /// as the persistent block, the stack bound as the activation stack and the kernel's bookkeeping
    /// as the engine; the module's code is not part of the figure (specification 44 §10.3). The
    /// capture of the retained values counts when the cycle has a store that persists them.
    fn program_memory(&self) -> Option<ProgramMemory> {
        let figure = self.program.image().memory_figure();
        let bytes = |value: u64| usize::try_from(value).unwrap_or(usize::MAX);
        Some(ProgramMemory {
            figure: MemoryFigure {
                program: 0,
                persistent_block: bytes(figure.areas),
                activation_stack: bytes(figure.stack),
                operand_stack: 0,
                engine: bytes(figure.bookkeeping),
                retain_capture: bytes(figure.retain_capture),
            },
            retains: self.retain.as_ref().is_some_and(R::persists),
        })
    }

    fn run_scan(
        &mut self,
        now: Duration,
        deadline: Option<MonotonicInstant>,
        observer: &mut dyn CycleHooks,
    ) -> Result<(), RuntimeError> {
        self.scan_with(now, deadline, observer, None)
    }

    fn replay_scan(
        &mut self,
        now: Duration,
        activations: &[(usize, Duration)],
        inputs: &[u8],
        fault: Option<&ReplayedFault>,
        observer: &mut dyn CycleHooks,
    ) -> Result<(), RuntimeError> {
        self.scan_with(
            now,
            None,
            observer,
            Some(Replayed {
                activations,
                inputs,
                fault,
            }),
        )
    }

    /// The fault may have ended a cycle at any place after a write to the outputs, also by a panic,
    /// which passes the scan's own code.
    fn latch_fault(&mut self, fault: RuntimeError) {
        self.restore_outputs();
        self.fault = Some(fault);
    }

    /// The kernel makes the call (`NativeProgram::call_method`) with a screen's command's
    /// allowance; a latched fault refuses it, as trust-runtime refuses it (specification 44 §13.3).
    fn call_method(&mut self, call: &MethodCall, now: Duration) -> Result<Value, MethodCallError> {
        if self.fault.is_some() {
            return Err(MethodCallError::Refused(RuntimeError::ResourceFaulted));
        }
        self.program
            .call_method(
                &call.instance,
                &call.interface,
                &call.method,
                &call.inputs,
                ALLOWANCE,
                now,
            )
            .map(|(value, _)| value)
    }

    /// As trust-runtime applies `[[io.safe_state]]`: each safe value is written into the output
    /// image that the drivers last took, and the drivers then drive that image. It is the committed
    /// output image from now on, which the reads between scans answer from (specification 11, "Safe
    /// state in the reads") and which a restart carries over; the inputs and the memory stay the last
    /// completed scan's.
    fn apply_safe_outputs(&mut self) -> Result<Vec<(IoAddress, Value)>, RuntimeError> {
        if self.settings.safe_outputs.is_empty() {
            return Ok(Vec::new());
        }
        for (address, value) in &self.settings.safe_outputs {
            write_flat_image(&mut self.committed, address, value.clone())?;
        }
        self.restore_outputs();
        self.images.outputs.clone_from(&self.committed);
        self.io.write_safe_outputs(&self.committed)?;
        Ok(self.settings.safe_outputs.clone())
    }

    fn scan_images(&self) -> Option<&FlatImages> {
        Some(&self.images)
    }

    /// Captures the values the program holds and completes the pending checkpoint and the newest
    /// image before the resource reports Stopped (specification 11 §6.7); a cycle without a
    /// checkpoint store saves nothing.
    fn save_retain(&mut self) -> Result<(), RuntimeError> {
        if let Some(retain) = self.retain.as_mut() {
            let program = &self.program;
            retain.save_with(self.now, &mut |capture| program.capture_retain(capture))?;
        }
        Ok(())
    }

    /// Advances a pending checkpoint by at most one persister step, between scans (specification
    /// 34 §10); a cycle without a checkpoint store does nothing.
    fn step_retain(&mut self) {
        if let Some(retain) = self.retain.as_mut() {
            retain.step();
        }
    }

    /// Leaves the program before another replaces it, a download, at logical time zero as a
    /// restart starts it (specification 44 §6.7).
    fn leave(&mut self) -> Result<(), RuntimeError> {
        self.program.exit(Duration::ZERO)
    }

    /// A cold restart gives every variable its starting memory. A warm restart from the checkpoint
    /// restores the newest committed checkpoint by name, each value checked before any variable
    /// changes (specification 44 §11); a cycle without a checkpoint store restores the empty
    /// checkpoint, as an engine cycle does, and so keeps the retained values the program holds, as
    /// a warm restart from memory does (IEC 61131-3 §6.5.6.1). A restart that completes clears the
    /// latched fault and installs the next generation. It goes on from the outputs that the drivers
    /// hold (specification 11 §6.7), without those that a stepped scan has written, which drives none.
    fn restart(
        &mut self,
        mode: RestartMode,
        source: RetainSource,
    ) -> Result<Vec<RetainApplyEvent>, RuntimeError> {
        let generation = self.generation.next().ok_or(RuntimeError::Overflow)?;
        self.restore_outputs();
        self.library_fault = None;
        let events = match (mode, source) {
            (RestartMode::Cold, _) => {
                self.program.cold_start(Duration::ZERO)?;
                Vec::new()
            }
            (RestartMode::Warm, RetainSource::Checkpoint) => {
                let snapshot = match self.retain.as_mut() {
                    Some(retain) => retain.recover()?,
                    None => RetainSnapshot::default(),
                };
                self.program.warm_start_from(Duration::ZERO, &snapshot)?
            }
            (RestartMode::Warm, RetainSource::Memory) => {
                self.program.warm_start(Duration::ZERO)?;
                Vec::new()
            }
        };
        self.program.copy_images(&mut self.images);
        self.generation = generation;
        self.fault = None;
        Ok(events)
    }

    fn reset_task_timing(&mut self, now: Duration) {
        self.program.reset_task_timing(now);
    }

    /// The names are found in the image's symbol table before anything changes. A restart restarts
    /// the program at `restart_at`, as the conformance runner's kernel restarts it, and installs the
    /// next generation. The scan runs without hooks, so no driver, observer or capture of the
    /// retained values takes part, and the outputs it publishes stay in the output image; a step
    /// that runs a program instance runs its body by the number its root symbol carries.
    fn step(
        &mut self,
        request: &StepRequest,
        restart_at: Duration,
        deadline: Option<MonotonicInstant>,
    ) -> Result<StepOutcome, StepRefusal> {
        let image = self.program.image();
        let find = |name: &SmolStr| {
            image
                .find_variable(name)
                .map_err(|error| StepRefusal::name(name, error.to_string()))
        };
        let inputs = request
            .inputs
            .iter()
            .map(|(name, value)| Ok((name, find(name)?, value)))
            .collect::<Result<Vec<_>, StepRefusal>>()?;
        let watch = request
            .watch
            .iter()
            .map(|name| Ok((name, find(name)?)))
            .collect::<Result<Vec<_>, StepRefusal>>()?;
        let run = request
            .run
            .as_ref()
            .map(|name| {
                image
                    .find_program_instance(name)
                    .ok_or_else(|| StepRefusal::name(name, "names no program instance"))
            })
            .transpose()?;
        if let Some(mode) = request.restart {
            let generation = self
                .generation
                .next()
                .ok_or(StepRefusal::Restart(RuntimeError::Overflow))?;
            match mode {
                RestartMode::Cold => self.program.cold_start(restart_at),
                RestartMode::Warm => self.program.warm_start(restart_at),
            }
            .map_err(StepRefusal::Restart)?;
            self.generation = generation;
            self.fault = None;
        }
        for (name, symbol, value) in inputs {
            self.program
                .write_symbol(symbol, value)
                .map_err(|error| StepRefusal::write(name, &error))?;
        }
        for (text, address, value) in &request.direct_inputs {
            self.program
                .write_address(address, value.clone())
                .map_err(|error| StepRefusal::write(text, &error))?;
        }
        self.now = request.time;
        let mut error = match run {
            Some(instance) if request.io => {
                self.program.run_instance_with_io(instance, request.time)
            }
            Some(instance) => self.program.run_instance(instance, request.time),
            None => self.program.scan(request.time, &mut NoHooks),
        }
        .err();
        if error.is_none() && deadline.is_some_and(|deadline| self.clock.now() > deadline) {
            error = Some(RuntimeError::ExecutionTimeout);
        }
        self.program.copy_images(&mut self.images);
        let program = &self.program;
        let values = watch
            .into_iter()
            .map(|(name, symbol)| {
                program
                    .read_symbol(symbol)
                    .map(|value| (name.clone(), value))
                    .map_err(|error| StepRefusal::read(name, &error))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let direct = request
            .watch_direct
            .iter()
            .map(|(text, address)| {
                program
                    .read_address(address)
                    .map(|value| (text.clone(), value))
                    .map_err(|error| StepRefusal::read(text, &error))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let error_at = error.as_ref().and_then(|_| fault_at(&self.program));
        let assertion = error.as_ref().and_then(|_| self.program.failed_assertion());
        // The Rust POU records the step's calls left, which a bench on a device reads from the
        // reply (specification 48 RU-48).
        let rust_pous = (0u32..)
            .zip(self.program.rust_times())
            .map(|(pou, time)| RustPouStats {
                name: SmolStr::new(self.program.rust_pou_name(pou).unwrap_or_default()),
                budget_ns: time.budget_ns,
                longest_ns: time.longest_ns,
                over_budget: time.over,
            })
            .collect();
        Ok(StepOutcome {
            values,
            direct,
            error,
            error_at,
            assertion,
            rust_pous,
        })
    }

    fn generation(&self) -> Generation {
        self.generation
    }

    fn io_drivers(&self) -> Vec<IoDriverStatus> {
        self.io.driver_health()
    }

    /// The loop's hold, which the stops of a debug image's scans go to (specification 44 §13.2), when
    /// the cycle's hold is the loop's kind.
    fn attach_hold(&mut self, hold: HoldHandle) {
        if let Some(hold) = H::from_loop(hold) {
            self.debug.hold = Some(hold);
        }
    }

    fn variables_memory(&self) -> Option<&dyn trust_runtime_core::native::memory::ProgramMemory> {
        Some(&self.program)
    }

    fn display_path(&self, path: &str) -> Option<alloc::string::String> {
        self.program.display_path(path)
    }

    fn raised_fault(&self) -> RaisedFault {
        self.library_fault
            .unwrap_or_else(|| self.program.raised_fault())
    }

    fn operations(&self) -> Option<&Operations> {
        Some(&self.library)
    }

    /// The program's memory between scans, with the sources of its statement table, once the loop
    /// attached its debugger.
    fn compiled_view(&self) -> Option<CompiledView<'_>> {
        self.debug.hold.as_ref()?;
        Some(CompiledView {
            memory: &self.program,
            sources: self.debug.sources.as_ref(),
            release: self.debug.release,
        })
    }
}

/// The task phases of one scan, forwarded to the loop's observer with the image's task numbered as
/// the cycle's [`ResourceCycle::tasks`] number it. The first error the observer returns ends the
/// forwarding and fails the scan once the program returns. With the platform's allocator count,
/// it counts the observer's own operations, which are not the program's.
struct TaskPhases<'h, 'o, H> {
    observer: &'h mut (dyn CycleHooks + 'o),
    now: Duration,
    images: &'h FlatImages,
    task_index: &'h [Option<usize>],
    error: Option<RuntimeError>,
    operations: Option<fn() -> u32>,
    observer_operations: u32,
    debug: &'h debug::CompiledDebug<H>,
    /// The library code, whose operations run on while a debugger holds the scan.
    library: &'h Operations,
    clock: &'h dyn MonotonicClock,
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
            Some(CyclePhase::BackgroundStart),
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

mod change;
mod debug;
#[cfg(test)]
mod library_tests;
#[cfg(test)]
mod loop_tests;
#[cfg(test)]
mod operation_tests;
#[cfg(test)]
mod retain_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod trace_tests;
