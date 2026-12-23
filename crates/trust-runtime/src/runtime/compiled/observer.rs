//! What a computer records of a compiled program's scan, at the phases the compiled cycle reports
//! (specification 44 §8.7, §8.8), as the bytecode engine's hosted cycle records them
//! (`installed_cycle.rs`): the cycle's and each task's events, the task, program and overrun
//! metrics, the debugger's thread, the Live Values, the MQTT tags and the ADS and OPC UA clients at
//! their access points (specification 44 §13.3) and the I/O snapshot after the output sample.

use std::sync::Mutex;
use std::time::Instant;

use smol_str::SmolStr;
use trust_runtime_core::cycle::{CycleHooks, CyclePhase};
use trust_runtime_core::io_image::{FlatImages, PreparedIoBinding};
use trust_runtime_core::memory::Generation;
use trust_runtime_core::native::program::RustPouReport;
use trust_runtime_core::native::variables::{CompiledAccessPoint, CompiledVariables};
use trust_runtime_services::live_values::io_snapshot::value_type_name;
use trust_runtime_services::runner::TaskDescriptor;

use super::super::ads_subsystem::AdsSubsystem;
use super::super::enip_message_subsystem::EnipMessageSubsystem;
use super::super::enip_subsystem::EnipSubsystem;
use super::super::io_subsystem::{ImageLen, IoDriverEntry};
use super::super::link_subsystem::{LinkSources, LinkSubsystem};
use super::super::metrics_subsystem::MetricsSubsystem;
use super::super::opcua_client_subsystem::OpcUaClientSubsystem;
use super::super::s7_subsystem::S7Subsystem;
use super::super::socket_subsystem::{SocketSubsystem, Written};
use super::process_io::lock_drivers;
use super::tags::{apply_input_tags, capture_output_tags, hold_input_tags, ExtraImages, TagLink};
use super::CompiledDebugger;
use crate::debug::{DebugControl, RuntimeEvent};
use crate::error::RuntimeError;
use crate::io::{IoSnapshot, IoSnapshotEntry, IoSnapshotValue};
use crate::runtime::program_access::Access;
use crate::value::Duration;
use trust_runtime_core::trace::readings;
use trust_runtime_core::trace::{ChangeRef, ChangeSource, TraceEnd};
use trust_runtime_services::trace::{Begin, FlightCycle, Recorder, Recordings};

use super::flight::FlightSession;
use super::trace::TraceSession;

/// The computer's [`CycleHooks`] for one scan of a compiled program.
pub(super) struct HostedCompiledScan<'a> {
    pub(super) metrics: &'a MetricsSubsystem,
    pub(super) debug: Option<DebugControl>,
    /// The program's debugger, which takes the thread of each task that starts.
    pub(super) debugger: Option<&'a CompiledDebugger>,
    /// The ADS and OPC UA clients, whose samples reach the program after its inputs and whose
    /// outputs leave it after its scan.
    pub(super) ads: &'a mut AdsSubsystem,
    pub(super) opcua: &'a mut OpcUaClientSubsystem,
    /// The EtherNet/IP connections and the program's `Comm.EnipMessage` blocks (specification 50);
    /// none in a replay, which has no network.
    pub(super) enip: Option<&'a mut EnipSubsystem>,
    pub(super) enip_messages: Option<&'a mut EnipMessageSubsystem>,
    /// The MQTT tags and the extra image bytes they lie in.
    pub(super) tags: &'a [TagLink],
    pub(super) extra: &'a Mutex<ExtraImages>,
    pub(super) tasks: &'a [TaskDescriptor],
    /// The program instance of each entry of the image, by which a program call is recorded.
    pub(super) programs: &'a [SmolStr],
    pub(super) cycle: u64,
    pub(super) generation: Generation,
    pub(super) task_timer: Option<Instant>,
    pub(super) program_timer: Option<Instant>,
    /// The deadline of the scan's output commit, which the watchdog arms; past it the drivers are
    /// not written (specification 10 §4.7, step 6). A debugger's hold during the scan moves it on
    /// by the hold's time, which no watchdog counts.
    pub(super) output_deadline: Option<Instant>,
    /// The debugger's total hold time when the scan started.
    pub(super) held_at_start: std::time::Duration,
    /// The tasks that ran in this scan, by name, each with the activations it missed before it
    /// (Control Studio's recordings and runtime facts, specification 35 A2.4, A4.1).
    pub(super) task_runs: Vec<(SmolStr, u64)>,
    /// The activations each task missed before its activation in this scan, by the task's index.
    pub(super) missed: Vec<u64>,
    /// Whether the program drives physical I/O, so that a Control Studio commit needs the approval
    /// its request carries (specification 35 A2.4).
    pub(super) physical_target: bool,
    /// The program's `Comm.Link` blocks and the drivers whose links they switch and show
    /// (specification 42); none in a replay, which writes back what the blocks showed (specification
    /// 42 §4 item 10).
    pub(super) links: Option<&'a mut LinkSubsystem>,
    /// The program's socket blocks (specification 49); none in a replay, which has no
    /// network (specification 49 §11).
    pub(super) sockets: Option<&'a mut SocketSubsystem>,
    /// The program's S7 connections (specification 51), whose values reach the program after its
    /// inputs and leave it after its scan; none in a replay, which has no network.
    pub(super) s7: Option<&'a mut S7Subsystem>,
    pub(super) drivers: &'a Mutex<Vec<IoDriverEntry>>,
    /// The lengths of the input image, which a link's test reads into.
    pub(super) input_len: ImageLen,
    /// The cycle trace being recorded, which the scan's phases and the writes at its start fill
    /// (specification 48 RU-59).
    pub(super) trace: Option<&'a mut TraceSession>,
    /// The flight recorder, fed beside a recording on demand (specification 48 RU-59).
    pub(super) flight: Option<&'a mut FlightSession>,
}

/// The name of the task at a task boundary, `$background` for the programs outside every task, as
/// Control Studio binds a loop to its task (control-studio-runtime-protocol E6.2).
fn boundary_task(tasks: &[TaskDescriptor], task: Option<usize>) -> Result<SmolStr, RuntimeError> {
    match task {
        Some(index) => Ok(self::task(tasks, index)?.name.clone()),
        None => Ok(SmolStr::new_static("$background")),
    }
}

/// Task `index` of `tasks`.
fn task(tasks: &[TaskDescriptor], index: usize) -> Result<&TaskDescriptor, RuntimeError> {
    tasks.get(index).ok_or(RuntimeError::InvalidExecutionState)
}

impl HostedCompiledScan<'_> {
    /// The debugger thread of task `index`, as the tasks are numbered in their order and a repeated
    /// name keeps its first task's (specification 13, "Multi-Task Thread Model").
    fn task_thread(&self, index: usize) -> Option<u32> {
        let name = &self.tasks.get(index)?.name;
        let mut thread = 0_u32;
        for (position, task) in self.tasks.iter().enumerate() {
            if self.tasks[..position]
                .iter()
                .any(|earlier| earlier.name == task.name)
            {
                continue;
            }
            thread = thread.checked_add(1)?;
            if task.name == *name {
                return Some(thread);
            }
        }
        None
    }

    /// The thread of the programs that run outside any task, after the last task's.
    fn background_thread(&self) -> Option<u32> {
        let mut threads = 0_u32;
        for (position, task) in self.tasks.iter().enumerate() {
            if !self.tasks[..position]
                .iter()
                .any(|earlier| earlier.name == task.name)
            {
                threads = threads.checked_add(1)?;
            }
        }
        threads.checked_add(1)
    }
}

/// The I/O snapshot after a safe state drove the outputs of `images` (specification 11, "Safe state
/// in the reads"): these outputs, with the number, the inputs, the memory and the outputs that no driver
/// takes of `last`, the snapshot of the last scan that completed.
pub(super) fn safe_state_snapshot(
    last: IoSnapshot,
    bindings: &[PreparedIoBinding],
    binding_names: &[Option<SmolStr>],
    images: &FlatImages,
    debug: &DebugControl,
) -> IoSnapshot {
    let now = io_snapshot(bindings, binding_names, 0, images, debug);
    // No driver takes the output at a hierarchical address (specification 44 §5.6), so the safe state
    // changes none, and `images` can hold what a scan that failed gave it.
    let shown = |entry: IoSnapshotEntry| {
        if entry.address.path.len() <= 1 {
            return entry;
        }
        let same = |old: &&IoSnapshotEntry| old.address == entry.address && old.name == entry.name;
        last.outputs.iter().find(same).cloned().unwrap_or(entry)
    };
    IoSnapshot {
        outputs: now.outputs.into_iter().map(shown).collect(),
        forced: now.forced,
        safe_state: true,
        ..last
    }
}

/// The I/O snapshot of the scan `cycle` that ended: each binding's value read from the process
/// images the scan left, with the addresses whose forces held in the scan.
pub(super) fn io_snapshot(
    bindings: &[PreparedIoBinding],
    binding_names: &[Option<SmolStr>],
    cycle: u64,
    images: &FlatImages,
    debug: &DebugControl,
) -> IoSnapshot {
    let mut snapshot = IoSnapshot {
        scan: Some(cycle),
        ..IoSnapshot::default()
    };
    debug.with_forces(&mut |_, io| {
        let forced = io.iter().map(|(address, _)| address.clone());
        snapshot.forced = forced.collect();
    });
    for (binding, name) in bindings.iter().zip(binding_names) {
        // The image holds the bits; the binding's codec gives them the variable's type, as the
        // snapshot of a chip decodes them.
        let value = match images
            .read(&binding.address)
            .and_then(|raw| binding.codec.decode(raw))
        {
            Ok(value) => IoSnapshotValue::Value(value),
            Err(error) => IoSnapshotValue::Error(error.to_string()),
        };
        let entry = IoSnapshotEntry {
            name: name.clone(),
            address: binding.address.clone(),
            value_type: None,
            value_type_name: binding
                .codec
                .wire_type
                .and_then(value_type_name)
                .map(SmolStr::new),
            value,
            source: None,
        };
        match binding.address.area {
            crate::memory::IoArea::Input => snapshot.inputs.push(entry),
            crate::memory::IoArea::Output => snapshot.outputs.push(entry),
            crate::memory::IoArea::Memory => snapshot.memory.push(entry),
        }
    }
    snapshot
}

impl CycleHooks for HostedCompiledScan<'_> {
    fn on_compiled_phase(
        &mut self,
        phase: CyclePhase,
        now: Duration,
        images: &FlatImages,
    ) -> Result<(), RuntimeError> {
        self.record_phase(phase, now, images);
        match phase {
            CyclePhase::CycleStart => {
                if let Some(debug) = &self.debug {
                    debug.push_runtime_event(RuntimeEvent::CycleStart {
                        cycle: self.cycle,
                        time: now,
                    });
                }
            }
            CyclePhase::TaskOverrun { index, missed } => {
                let task = task(self.tasks, index)?;
                if let Some(slot) = self.missed.get_mut(index) {
                    *slot = missed;
                }
                self.metrics.record_overrun(&task.name, missed);
                if let Some(debug) = &self.debug {
                    debug.push_runtime_event(RuntimeEvent::TaskOverrun {
                        name: task.name.clone(),
                        missed,
                        time: now,
                    });
                }
            }
            CyclePhase::TaskStart(index) => {
                let task = task(self.tasks, index)?;
                self.task_runs.push((
                    task.name.clone(),
                    self.missed.get(index).copied().unwrap_or(0),
                ));
                self.task_timer = self.metrics.start_timer();
                if let Some(debugger) = self.debugger {
                    debugger.set_thread(self.task_thread(index));
                }
                if let Some(debug) = &self.debug {
                    debug.push_runtime_event(RuntimeEvent::TaskStart {
                        name: task.name.clone(),
                        priority: task.priority,
                        time: now,
                    });
                }
            }
            CyclePhase::TaskEnd(index) => {
                let task = task(self.tasks, index)?;
                if let Some(start) = self.task_timer.take() {
                    self.metrics.record_task(&task.name, start.elapsed());
                }
                if let Some(debug) = &self.debug {
                    debug.push_runtime_event(RuntimeEvent::TaskEnd {
                        name: task.name.clone(),
                        priority: task.priority,
                        time: now,
                    });
                }
            }
            CyclePhase::BackgroundStart(_) => {
                if let Some(debugger) = self.debugger {
                    debugger.set_thread(self.background_thread());
                }
            }
            CyclePhase::ProgramStart(_) => self.program_timer = self.metrics.start_timer(),
            // Each invoked program is a call of its instance, a faulted one too (specification 11,
            // runtime metrics).
            CyclePhase::ProgramEnd(entry) => {
                if let Some(start) = self.program_timer.take()
                    && let Some(name) = self.programs.get(entry).filter(|name| !name.is_empty())
                {
                    self.metrics.record_call("program", name, start.elapsed());
                }
            }
            // The scan's I/O snapshot reaches Live Values, the recordings and the experiments once, at the
            // scan's end (`CompiledRuntime::execute_cycle`).
            CyclePhase::BeforeInputSample
            | CyclePhase::BackgroundEnd
            | CyclePhase::BeforeOutputSample
            | CyclePhase::AfterOutputSample
            | CyclePhase::CycleEnd => {}
        }
        Ok(())
    }

    /// The Live Values reach the program through its symbol table (specification 44 §13.3), and
    /// after them the MQTT tags' and the clients' samples after the inputs, over which the forces
    /// then hold, and their outputs once the scan's retained values are staged, the clients at the
    /// logical time in milliseconds.
    fn on_compiled_access(
        &mut self,
        point: CompiledAccessPoint,
        now: Duration,
        variables: &mut dyn CompiledVariables,
    ) -> Result<(), RuntimeError> {
        // A recording's start state is the program's memory before the cycle's writes
        // (specification 48 RU-59).
        if point == CompiledAccessPoint::CycleStart {
            if let Some(session) = self.trace.as_deref_mut() {
                let (recorder, pending) = session.shared.recorder_and_start();
                take_start(recorder, *pending, variables);
            }
            if let Some(session) = self.flight.as_deref_mut() {
                take_start(
                    session.recorder.recorder(),
                    session.start_pending,
                    variables,
                );
            }
        }
        if let Some(debug) = &self.debug {
            // Control Studio's experiment writes of this scan, before the Live Values, which a
            // force then holds over them (specification 35 A3.5).
            if point == CompiledAccessPoint::CycleStart {
                let recordings = recordings(&mut self.trace, &mut self.flight);
                debug.apply_control_writes(variables, self.generation, now, recordings);
            }
            let recordings = recordings(&mut self.trace, &mut self.flight);
            debug.apply_compiled_live_values(point, self.generation, variables, now, recordings)?;
        }
        let now_ms = u64::try_from(now.as_millis()).unwrap_or(0);
        if point == CompiledAccessPoint::CycleStart {
            // What the program's `Comm.Link` blocks switched in the last scan counts before the
            // drivers read their inputs (specification 42, §4 item 6).
            if let Some(links) = self.links.as_deref_mut() {
                let now_ms = i64::try_from(now_ms).unwrap_or(i64::MAX);
                let mut drivers = lock_drivers(self.drivers);
                links.switch_links(&Access(&mut *variables), &mut drivers, now_ms);
            }
            if let Some(session) = self.trace.as_deref_mut() {
                let (recorder, pending) = session.shared.recorder_and_start();
                take_forces(recorder, pending, self.debug.as_ref(), variables);
            }
            if let Some(session) = self.flight.as_deref_mut() {
                let pending = &mut session.start_pending;
                take_forces(
                    session.recorder.recorder(),
                    pending,
                    self.debug.as_ref(),
                    variables,
                );
            }
        }
        match point {
            // Control Studio commits a pending parameter set or controller transfer at the start of
            // the task that runs its controller, and confirms or reverts it once the task has run,
            // before any output is written (specification 35 A6.3, A6.8; specification 44 §13.3).
            CompiledAccessPoint::TaskStart(task) => {
                if let Some(debug) = &self.debug
                    && (debug.has_parameter_transaction() || debug.has_transfer_transaction())
                {
                    let name = boundary_task(self.tasks, task)?;
                    debug.commit_parameters(&name, &mut Access(variables), self.physical_target);
                    debug.commit_transfer(&name, &mut Access(variables), self.physical_target);
                }
                Ok(())
            }
            CompiledAccessPoint::TaskEnd(task) => {
                if let Some(debug) = &self.debug {
                    let name = boundary_task(self.tasks, task)?;
                    debug.confirm_parameters(&name, &mut Access(variables));
                    debug.confirm_transfer_task(&name, &mut Access(variables));
                }
                Ok(())
            }
            CompiledAccessPoint::AfterInputs => self.take_from_links(variables, now, now_ms),
            CompiledAccessPoint::AfterExchange => self.end_the_exchange(variables, now, now_ms),
            CompiledAccessPoint::LinkOutputs => {
                self.outputs_in_time()?;
                capture_output_tags(self.tags, self.extra, &*variables)?;
                if let Some(s7) = self.s7.as_deref_mut() {
                    s7.capture_outputs(&*variables);
                }
                self.outputs_in_time()?;
                self.ads.capture_outputs_compiled(variables, now_ms)?;
                self.outputs_in_time()?;
                if let Some(enip) = self.enip.as_deref_mut() {
                    enip.capture_outputs_compiled(variables)?;
                }
                self.outputs_in_time()?;
                self.opcua.capture_outputs_compiled(variables, now_ms)
            }
            // A variable that an MQTT tag fills keeps its own value while no message came
            // (specification 32 §5), the one that the tools and the forces gave it included.
            CompiledAccessPoint::CycleStart => {
                hold_input_tags(self.tags, self.extra, &*variables);
                Ok(())
            }
            CompiledAccessPoint::BeforeOutputs | CompiledAccessPoint::HoldEnd => Ok(()),
        }
    }

    /// The deadline is moved by the time that the debugger held the scan.
    fn outputs_in_time(&self) -> Result<(), RuntimeError> {
        let held = self
            .debug
            .as_ref()
            .map_or(
                std::time::Duration::ZERO,
                DebugControl::watchdog_pause_elapsed,
            )
            .saturating_sub(self.held_at_start);
        let expired = self
            .output_deadline
            .map(|deadline| deadline.checked_add(held).unwrap_or(deadline))
            .is_some_and(|deadline| Instant::now() >= deadline);
        if expired {
            return Err(RuntimeError::WatchdogTimeout);
        }
        Ok(())
    }

    fn records_changes(&self) -> bool {
        self.trace.is_some() || self.flight.is_some()
    }

    /// What the program's library code wrote is a link's change of this cycle (specification 44
    /// NX-26).
    fn on_library_change(&mut self, change: &ChangeRef<'_>) {
        recordings(&mut self.trace, &mut self.flight)
            .each(|recorder| recorder.change(ChangeSource::Link, change));
    }

    fn on_rust_times_fresh(&mut self) {
        self.metrics.clear_rust_pous();
    }

    fn on_rust_pou(&mut self, report: &RustPouReport<'_>, now: Duration) {
        self.metrics.record_rust_pou(report);
        if report.exceeded
            && let Some(debug) = &self.debug
        {
            debug.push_runtime_event(RuntimeEvent::RustBudgetExceeded {
                name: SmolStr::new(report.name),
                call_ns: report.record.longest_ns,
                budget_ns: report.record.budget_ns,
                time: now,
            });
        }
    }
}

impl HostedCompiledScan<'_> {
    /// What the links give the program once the drivers have read the inputs, before its library
    /// code exchanges, at the logical time `now`, `now_ms` milliseconds: the values of the tags and
    /// points of MQTT, ADS, OPC UA and S7, and what the S7 and the socket blocks show. Everything
    /// the runtime writes into the program here and in [`Self::end_the_exchange`] is a change of
    /// this cycle for a recording (specification 48 RU-59).
    fn take_from_links(
        &mut self,
        variables: &mut dyn CompiledVariables,
        now: Duration,
        now_ms: u64,
    ) -> Result<(), RuntimeError> {
        // What the MQTT tags and the points of the ADS and OPC UA clients gave the program
        // is a change of this cycle for a recording, as the other links' values are.
        {
            let mut recordings = recordings(&mut self.trace, &mut self.flight);
            let record = !recordings.is_empty();
            let mut written = apply_input_tags(self.tags, self.extra, variables)?;
            written.extend(self.ads.apply_inputs_compiled(variables, now_ms, record)?);
            written.extend(
                self.opcua
                    .apply_inputs_compiled(variables, now_ms, record)?,
            );
            record_link_writes(&mut recordings, &written, &*variables);
        }
        // The S7 points' values and qualities reach the program, its `Comm.S7Get` and
        // `Comm.S7Put` blocks take their requests and show what ended, and what the
        // connections recorded goes into the event store (specification 51 §5 item 3, §6,
        // §8 item 2). A recording keeps what the runtime wrote into the globals and the
        // blocks as changes of this cycle (§12).
        if let Some(s7) = self.s7.as_deref_mut() {
            let mut recordings = recordings(&mut self.trace, &mut self.flight);
            let written = s7.apply_inputs(variables, !recordings.is_empty())?;
            record_link_writes(&mut recordings, &written, &*variables);
            s7.apply_blocks(&mut Access(variables), !recordings.is_empty());
            record_link_writes(&mut recordings, &s7.take_written(), &*variables);
            let records = s7.take_records();
            if let Some(debug) = &self.debug {
                for record in records {
                    debug.push_runtime_event(RuntimeEvent::S7 {
                        record: Box::new(record),
                        time: now,
                    });
                }
            }
        }
        // The program's socket blocks take what their connections did and the
        // bytes that arrived before the program runs (specification 49, §4 item 2), and
        // what their links recorded goes into the event store (§8 item 2). A recording
        // keeps what the runtime wrote into them as changes of this cycle (§11).
        if let Some(sockets) = self.sockets.as_deref_mut() {
            let mut recordings = recordings(&mut self.trace, &mut self.flight);
            sockets.apply(&mut Access(variables), !recordings.is_empty());
            record_link_writes(&mut recordings, &sockets.take_written(), &*variables);
            let records = sockets.take_records();
            if let Some(debug) = &self.debug {
                for record in records {
                    debug.push_runtime_event(RuntimeEvent::Socket {
                        record: Box::new(record),
                        time: now,
                    });
                }
            }
        }
        Ok(())
    }

    /// What the services write once the program's library code has exchanged (specification 44
    /// NX-26), before the program samples its inputs: the EtherNet/IP values and what its message
    /// blocks and the `Comm.Link` blocks show. The forces then hold over everything that the links
    /// and the library code wrote, and a recording keeps the input image.
    fn end_the_exchange(
        &mut self,
        variables: &mut dyn CompiledVariables,
        now: Duration,
        now_ms: u64,
    ) -> Result<(), RuntimeError> {
        // The EtherNet/IP connections give their values and qualities to the program's
        // globals, and its `Comm.EnipMessage` blocks start and finish their messages
        // (specification 50 §5 item 4, §6); what their links recorded goes into the event
        // store (§8 item 2). A recording keeps what the runtime wrote into the globals and
        // the blocks as changes of this cycle (§10).
        let mut enip_records = Vec::new();
        {
            let mut recordings = recordings(&mut self.trace, &mut self.flight);
            if let Some(enip) = self.enip.as_deref_mut() {
                let written = enip.apply_inputs_compiled(variables, !recordings.is_empty())?;
                record_link_writes(&mut recordings, &written, &*variables);
                enip_records.extend(enip.take_records());
            }
            if let Some(messages) = self.enip_messages.as_deref_mut() {
                messages.apply(&mut Access(variables), !recordings.is_empty());
                record_link_writes(&mut recordings, &messages.take_written(), &*variables);
                enip_records.extend(messages.take_records());
            }
        }
        if let Some(debug) = &self.debug {
            for record in enip_records {
                debug.push_runtime_event(RuntimeEvent::Enip {
                    record: Box::new(record),
                    time: now,
                });
            }
        }
        // The program's `Comm.Link` blocks show their links before the program runs
        // (specification 42, §4), and a recording keeps what the runtime wrote into them
        // as changes of this cycle (§4 item 10).
        if let Some(links) = self.links.as_deref_mut() {
            let mut recordings = recordings(&mut self.trace, &mut self.flight);
            links.apply_link_states(
                &mut Access(variables),
                LinkSources {
                    drivers: &mut lock_drivers(self.drivers),
                    ads: &*self.ads,
                    opcua: &*self.opcua,
                    sockets: self.sockets.as_deref(),
                    s7: self.s7.as_deref(),
                    enip: self.enip.as_deref(),
                    enip_messages: self.enip_messages.as_deref(),
                    input_len: self.input_len,
                },
                i64::try_from(now_ms).unwrap_or(i64::MAX),
                !recordings.is_empty(),
            );
            record_link_writes(&mut recordings, &links.take_written(), &*variables);
        }
        // A force holds over what the links and the library code wrote (specification 44 §13.3,
        // NX-26).
        if let Some(debug) = &self.debug {
            debug.hold_forces_over_links(self.generation, variables, now)?;
        }
        // A recording keeps the input image as the scan samples it, once everything that
        // writes it before the program has (specification 48 RU-59).
        recordings(&mut self.trace, &mut self.flight)
            .each(|recorder| recorder.inputs(variables.input_image()));
        Ok(())
    }

    /// The cycle trace's part of a phase (specification 48 RU-59): the cycle's start, each task's
    /// activation, the input image as the scan sampled it, the output image it wrote, and the
    /// cycle's end with the wall clock's readings.
    fn record_phase(&mut self, phase: CyclePhase, now: Duration, images: &FlatImages) {
        if self.trace.is_none() && self.flight.is_none() {
            return;
        }
        let cycle = self.cycle;
        match phase {
            CyclePhase::CycleStart => {
                if let Some(session) = self.trace.as_deref_mut()
                    && session.shared.recorder().begin_cycle(now, cycle) == Begin::First
                {
                    session.shared.start_pending = true;
                }
                if let Some(session) = self.flight.as_deref_mut()
                    && session.recorder.recorder().begin_cycle(now, cycle) == Begin::First
                {
                    session.start_pending = true;
                }
                readings::arm();
            }
            CyclePhase::TaskStart(index) | CyclePhase::BackgroundStart(index) => {
                let task = u32::try_from(index).unwrap_or(u32::MAX);
                recordings(&mut self.trace, &mut self.flight)
                    .each(|recorder| recorder.activation(task, now.as_nanos()));
            }
            // The output image is the scan's own here (`CycleHooks::on_compiled_phase`).
            CyclePhase::AfterOutputSample => recordings(&mut self.trace, &mut self.flight)
                .each(|recorder| recorder.outputs(&images.outputs)),
            CyclePhase::CycleEnd => self.end_recorded_cycle(None),
            _ => {}
        }
    }

    /// A replay cannot run a scan the debugger held, however it ended (RU-59).
    pub(super) fn end_recorded_cycle(
        &mut self,
        fault: Option<trust_runtime_core::trace::CycleFault>,
    ) {
        take_readings(recordings(&mut self.trace, &mut self.flight));
        let held = self.held_in_scan();
        if let Some(session) = self.trace.as_deref_mut() {
            if held {
                session.shared.recorder().finish(TraceEnd::Paused);
            } else {
                session.shared.recorder().end_cycle(fault);
            }
        }
        if let Some(session) = self.flight.as_deref_mut() {
            if held {
                session.rearm_pending = true;
            } else if session.recorder.end_cycle(fault) == FlightCycle::StartDue {
                session.handover_pending = true;
            }
        }
    }

    /// Whether the debugger held this scan at a breakpoint or a step: the time it held scans grew
    /// since the scan began.
    fn held_in_scan(&self) -> bool {
        self.debug
            .as_ref()
            .is_some_and(|debug| debug.watchdog_pause_elapsed() > self.held_at_start)
    }
}

/// The start state of a recording's first cycle, while it is `pending`: each area before the
/// cycle's writes.
fn take_start(recorder: &mut Recorder, pending: bool, variables: &dyn CompiledVariables) {
    if pending {
        recorder.start_memory(variables);
    }
}

/// The forces in effect at a recording's first cycle, while its start is `pending`, once the
/// cycle's start applied them: each variable by its path, a member of an instance included, and
/// each address by the bytes it gives the process image, lent without a copy. The start state is
/// then whole.
fn take_forces(
    recorder: &mut Recorder,
    pending: &mut bool,
    debug: Option<&DebugControl>,
    variables: &dyn CompiledVariables,
) {
    if !*pending {
        return;
    }
    if let Some(debug) = debug {
        debug.with_forces(&mut |vars, io| {
            recorder.start_forces(ChangeSource::ControlLink, vars, io, variables);
        });
    }
    *pending = false;
}

/// Records each of `written`, what the runtime wrote into the program's `Comm` blocks before the
/// program runs, as a change from a link (specification 49 §11, specification 42 §4 item 10): an
/// output as the bytes the variable now holds, and a buffer's bytes as a write of part of the
/// variable it names.
fn record_link_writes(
    recordings: &mut Recordings<'_>,
    written: &[Written],
    variables: &dyn CompiledVariables,
) {
    if written.is_empty() {
        return;
    }
    recordings.each(|recorder| {
        for change in written {
            match change {
                Written::Output(path) => recorder.written(ChangeSource::Link, path, variables),
                Written::Bytes {
                    path,
                    type_name,
                    bytes,
                } => recorder.change(
                    ChangeSource::Link,
                    &ChangeRef::PartWrite {
                        path,
                        type_name,
                        offset: 0,
                        bytes,
                    },
                ),
            }
        }
    });
}

/// The recordings that a change made now feeds: the recording on demand of `trace` and the
/// flight recorder's current recording of `flight`, each when there is one.
fn recordings<'r>(
    trace: &'r mut Option<&mut TraceSession>,
    flight: &'r mut Option<&mut FlightSession>,
) -> Recordings<'r> {
    Recordings {
        on_demand: trace
            .as_deref_mut()
            .map(|session| session.shared.recorder()),
        flight: flight
            .as_deref_mut()
            .map(|session| session.recorder.recorder()),
    }
}

/// Hands the wall clock's readings of the scan to every recording of `recordings` and stops keeping
/// them: readings the room could not keep end a recording `memory_full`.
pub(super) fn take_readings(mut recordings: Recordings<'_>) {
    let mut handed = 0;
    let read = readings::take(&mut |reading| {
        recordings.each(|recorder| recorder.wall_clock(reading));
        handed += 1;
    });
    if read > handed {
        recordings.each(Recorder::readings_lost);
    }
    readings::disarm();
}

#[cfg(test)]
mod tests {
    use super::*;
    use trust_runtime_core::io_image::IoValueCodec;
    use trust_runtime_core::stdlib::conversions::ConversionType;
    use trust_runtime_core::value::Value;

    /// Specification 44 §13.3: `io.read` gives a binding's value the type of its variable, as a
    /// chip's snapshot does. The marker word `%MW0` of an `INT` holding the bits `0xFFFE` is the
    /// `INT` -2, not the `WORD` 65534. Catches a snapshot that reports the image's raw bits.
    #[test]
    fn the_io_snapshot_gives_a_binding_its_variables_type() {
        let bindings = [PreparedIoBinding {
            address: crate::io::IoAddress::parse("%MW0").expect("an address"),
            symbol: 0,
            codec: IoValueCodec {
                wire_type: Some(ConversionType::Int),
                ..IoValueCodec::default()
            },
        }];
        let names = [Some(SmolStr::new("Vat.RegState"))];
        let mut images = FlatImages::default();
        images.memory = vec![0xFE, 0xFF];
        let snapshot = io_snapshot(&bindings, &names, 7, &images, &DebugControl::new());
        assert_eq!(snapshot.scan, Some(7));
        assert!(matches!(
            snapshot.memory[0].value,
            IoSnapshotValue::Value(Value::Int(-2))
        ));
    }
}
