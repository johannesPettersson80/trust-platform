//! The supervisor's side of the resource loop: the program's boundaries, its restarts, the scan,
//! its faults and the stop, at the points and by the shared decisions that trust-runtime's
//! scheduler follows (`scheduler/runner_loop.rs`, `scheduler/faulted.rs` and the fault handling of
//! `runtime/installed_cycle.rs`).

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use smol_str::SmolStr;
use trust_runtime_core::deployment::HangAction;
use trust_runtime_core::error::RuntimeError;
use trust_runtime_core::fault::FaultSite;
use trust_runtime_core::io_address::IoAddress;
use trust_runtime_core::native::change::CarriedValueEvent;
use trust_runtime_core::native::fault_place::fault_site;
use trust_runtime_core::ports::{
    ControlLink, MonotonicClock, MonotonicInstant, RunnerWait, TimeSpan,
};
use trust_runtime_core::retain::RestartMode;
use trust_runtime_core::retain::RetainApplyEvent;
use trust_runtime_core::scheduler::ResourceState;
use trust_runtime_core::trace::TraceEnd;
use trust_runtime_core::value::{self, Duration, Value};
use trust_runtime_core::watchdog::{FaultAction, FaultDecision, FaultPolicy, WatchdogPolicy};

use super::live::LiveValuesHooks;
use super::observer::ScanObserver;
use super::program::Program;
use super::{span, NextScan, ResourceCycle, RetainSource, Runner, RunnerPlatform};
use crate::capabilities::{LastReset, ResetCauseName};
use crate::events::{retain_apply_event, RuntimeEvent};
use crate::loading::reload::ReloadOutcome;
use crate::metrics::RuntimeMetrics;
use crate::resource::commands::RunningCommandEffect;
use crate::resource::supervisor::{
    automatic_restart_backoff, judge_fault, stop_outcome, watchdog_overrun, FAULTED_WAIT_POLL,
};

impl<L, W, Y, P, C> Runner<L, W, Y, P, C>
where
    L: ControlLink,
    W: RunnerWait,
    Y: ResourceCycle,
    P: RunnerPlatform,
    C: MonotonicClock + Clone,
{
    /// Takes the program's boundary when it is due: a poll of the faulted wait while faulted,
    /// otherwise the boundary of a running or paused program. A program that has ended has none.
    pub(super) fn supervise(&mut self) {
        let Some(boundary) = self.next_boundary else {
            return;
        };
        let now = self.clock.now();
        if now < boundary {
            return;
        }
        if self.shell.resource.state() == ResourceState::Faulted {
            self.faulted_poll(now);
        } else {
            self.take_boundary();
        }
        // A boundary that is due again as soon as it is taken, as after a scan that overran its
        // interval, lets the link answer one request before the next boundary (see `serve_link`).
        self.request_grant = self.boundary_due();
        // Each boundary lets the loop take one step of the work on an upload's signature that the
        // time before the next one leaves no room for (see `step_hash`).
        self.hash_grant = true;
    }

    /// Faults the resource when the shell reports that a cell it shares was in use, which the call
    /// structure rules out (see `shell.rs`). The operation that found it did nothing, and the
    /// resource must not go on as if it had. A hold that finds it fails its scan the same way.
    pub(super) fn fault_on_shell_defect(&mut self) {
        if self.shell.take_fault() {
            self.halt_for_good(RuntimeError::InvalidExecutionState, false);
        }
    }

    /// The boundary of a running or paused program, as trust-runtime's scan thread begins each
    /// pass: a requested stop first, then the queued pause and resume in order and the scheduler's
    /// copies a `config.set` changed, then a queued online change (specification 34 §11.3), then a
    /// pending restart, which keeps a pause and acts on the program the change gave; then the scan,
    /// or while paused the wait for the next cycle interval.
    fn take_boundary(&mut self) {
        let mut boundary = self.next_boundary;
        if self.shell.stop_requested() {
            self.stop();
            return;
        }
        match self.shell.resource.take_commands() {
            // A pause and a resume restart the simulation's schedule (specification 46 §6.1 item 4).
            Some(RunningCommandEffect::Pause) => {
                self.restart_simulation();
                self.shell.resource.set_state(ResourceState::Paused);
                self.end_trace(TraceEnd::Paused);
            }
            Some(RunningCommandEffect::Resume) => {
                self.restart_simulation();
                self.shell.resource.set_state(ResourceState::Running);
            }
            Some(RunningCommandEffect::Apply) | None => {}
        }
        self.take_policies();
        self.apply_online_change();
        if let Some(mode) = self.shell.resource.take_pending_restart() {
            if let Err(error) = self.restart_in_place(mode) {
                self.halt_for_good(error, false);
                return;
            }
            self.restarts.reset();
            // The program's time starts again with the restart, and its cycle grid with it.
            boundary = None;
        }
        let now = self.clock.now();
        let interval = self.interval();
        // The last boundary of the grid at or before now: a pause keeps the grid, as the tasks keep
        // their deadlines through it; a restart begins it again at its first boundary.
        let on_grid = boundary.map_or(now, |boundary| last_boundary(boundary, interval, now));
        if self.shell.resource.state() == ResourceState::Paused {
            // On simulation time a paused program waits one cycle interval divided by the speed,
            // as trust-runtime's paused resource waits.
            self.next_boundary = Some(match self.paused_simulation_wait() {
                Some(wait) => now.saturating_add(wait),
                None => on_grid.saturating_add(interval),
            });
            return;
        }
        // The program's time and its cycle grid begin with its first scan, which can come long after
        // the start, as after the `resume` of a program started paused (specification 10 §4.3).
        if self.next_scan == NextScan::First {
            self.program_start = now;
        }
        // The scan's nominal start on the grid (specification 10 §4.3): the boundary it was due at,
        // or the last boundary at or before its start when it starts a whole interval or more after
        // it, as after a delayed wake or a scan that overran, so that the grid keeps the tasks'
        // deadlines and no scan finds them not yet due. The first scan after a start or a restart
        // begins the grid, with the tasks' timing.
        self.scan(
            now,
            if self.next_scan == NextScan::GoesOn {
                on_grid
            } else {
                now
            },
        );
    }

    /// One poll of the faulted wait, as trust-runtime's faulted wait ends each poll period: the
    /// queued commands are dropped but the scheduler's copies a `config.set` changed are taken, an
    /// online change that succeeds recovers the program (specification 11 §6.6), a pending restart
    /// recovers the program, which then takes its boundary at once, and a
    /// requested stop stops the program as a stop of a running one does (specification 34 STATE-08):
    /// the safe outputs again and the retain save, and the resource is Stopped, or Faulted with the
    /// stop's error. The root fault stays in `last_error` until the next start.
    fn faulted_poll(&mut self, now: MonotonicInstant) {
        let _ = self.shell.resource.take_commands();
        self.take_policies();
        if self.apply_online_change() {
            // The program the change gave the resource has no fault; the old program's is gone.
            self.restarts.reset();
            self.shell.resource.set_last_error(None);
            self.shell.resource.set_state(ResourceState::Running);
            self.take_boundary();
            return;
        }
        if let Some(mode) = self.shell.resource.take_pending_restart() {
            match self.restart_in_place(mode) {
                Ok(()) => {
                    self.restarts.reset();
                    self.shell.resource.set_state(ResourceState::Running);
                    // The restart began the task timing now, and the cycle grid begins with it, not
                    // at the poll's boundary (specification 10 §4.3).
                    self.next_boundary = None;
                    self.take_boundary();
                    return;
                }
                // The resource stays faulted, and the new fault is recorded and replaces the root fault.
                Err(error) => self.halt_for_good(error, false),
            }
        }
        if self.shell.stop_requested() {
            self.stop();
            return;
        }
        self.next_boundary = Some(now.saturating_add(TimeSpan::new(FAULTED_WAIT_POLL)));
    }

    /// Restarts the program in place, as trust-runtime's scan thread does: cold, or warm with the
    /// values its retained variables hold, the values they had when the restart stopped the program
    /// (IEC 61131-3 §6.5.6.1). A warm restart in place reads no checkpoint, which holds the values of
    /// the last save; the checkpoint is the source of a start after a stop or a power loss
    /// (specification 11 §6.7), so it drops or migrates no retained value; the retain events the
    /// cycle reports are recorded at the program's current time. The tasks' timing begins again when
    /// the next scan starts, the scan count starts again and the fault is cleared. The state stays as it
    /// is.
    fn restart_in_place(&mut self, mode: RestartMode) -> Result<(), RuntimeError> {
        // A recording ends at a restart (specification 48 RU-59).
        self.end_trace(TraceEnd::Restarted);
        // A fault that its library code holds is the program's that ran, so it comes first
        // (specification 44 NX-29).
        let _ = self.settle_library(None);
        let now = self.logical(self.clock.now());
        let events = self.cycle.restart(mode, RetainSource::Memory, now)?;
        self.restart_library();
        // A committed restart clears the previous lifecycle's queued writes and forces, as
        // trust-runtime's `begin_lifecycle` does (specification 11 §6.9.2), and its published debug
        // state (specification 11 §6.13.1); a failed one keeps them, as a failed host restart
        // keeps them.
        self.live.clear();
        self.follow_generation();
        self.shell.debug.restarted();
        self.record_retain_events(events);
        // Simulation time continues from its last value, and its schedule starts again
        // (specification 46 §6.1 item 4).
        self.restart_simulation();
        self.program_time = self.logical(self.clock.now());
        if self.next_scan == NextScan::GoesOn {
            self.next_scan = NextScan::AfterRestart;
        }
        self.cycle_count = 0;
        self.shell.resource.set_last_error(None);
        // The flight recorder starts again with the program (specification 48 RU-59).
        self.arm_flight();
        Ok(())
    }

    /// Gives the metrics the memory figure of the program the loop runs now, which `status` reports
    /// (specification 34 MEM-12).
    pub(super) fn record_program_memory(&self) {
        let memory = self.cycle.program_memory();
        self.shell
            .records
            .record(|metrics| metrics.set_program_memory(memory));
    }

    /// Gives the Live Values the installation generation of the program's state (specification 34
    /// STATE-08 and UPDATE-04). A restart that commits installs the next generation, and a request that
    /// names an instance by a bare identity belongs to the generation the Live Values carry when it is
    /// accepted, so they follow the program before the loop answers another request: a force that
    /// arrives after the restart is applied at the next boundary and not refused as stale.
    fn follow_generation(&self) {
        self.live.set_generation(self.cycle.generation());
    }

    /// A restart of a program that has ended starts it as a new trust-runtime process would,
    /// cold or warm from the retain checkpoint: its logical time and uptime start again from
    /// zero, the events, metrics and task statistics start empty, and its first scan is due at
    /// once. When the program store holds a committed container newer than the one the program came
    /// from, the loop loads that container in place first ([`Self::load_or_restart`]). A program that
    /// cannot start stays ended and faulted with the reason, and the next restart tries again. An
    /// upload written into the program store ends here, so that no part of it is written while the
    /// program runs (specification 34, PORT-05).
    pub(super) fn start(&mut self, mode: RestartMode) {
        self.shell.install.end_store_upload();
        match self.load_or_restart(mode) {
            Ok(events) => self.begin_program(events),
            Err(error) => {
                self.shell.resource.set_last_error(Some(error));
                self.shell.resource.set_state(ResourceState::Faulted);
            }
        }
    }

    /// Runs the program that a restart or a boot started, as a new trust-runtime process: the
    /// resource is Running, its uptime starts now, its events, metrics and task statistics start
    /// empty with `events`, the retained values the start dropped or migrated, recorded at time
    /// zero, and its first scan, with which its logical time starts, is due at once.
    pub(super) fn begin_program(&mut self, events: Vec<RetainApplyEvent>) {
        self.live.clear();
        // Its reads have no scan yet, as those of a new process.
        self.live.forget_snapshot();
        // The published debug state of the last run is gone (specification 11 §6.13.1).
        self.shell.debug.restarted();
        // A restart in place installed the next generation. A program loaded in place has Live
        // Values of its own, in the first generation, over a state that its warm start may have
        // restarted.
        self.follow_generation();
        let start = self.clock.now();
        self.program_start = start;
        self.next_scan = NextScan::First;
        self.shell.records.restart(self.clock.clone(), start);
        // Simulation time starts at zero, at the configured speed (specification 46 §6.1 item 4).
        self.begin_simulation();
        self.record_program_memory();
        // A program that starts again is a new resource thread: the debugger may hold it, though a
        // stop ended the holds of the last one (specification 11 §6.9).
        self.shell.debug.rearm();
        self.cycle.reset_task_timing(value::Duration::ZERO);
        self.program_time = value::Duration::ZERO;
        self.record_left_fault();
        self.record_retain_events(events);
        self.cycle_count = 0;
        self.restarts.reset();
        self.shell.resource.begin();
        self.next_boundary = Some(start);
    }

    /// Runs one scan of the boundary `boundary` that started at `started` on the monotonic clock,
    /// and follows the shared decisions for its error or its overrun.
    fn scan(&mut self, started: MonotonicInstant, boundary: MonotonicInstant) {
        let watchdog = self.cycle.watchdog().normalized_for_runtime();
        let fault_policy = self.cycle.fault_policy();
        // On simulation time the scan's time is the schedule's (specification 46 §6.1 item 1).
        let now = match self.begin_simulated_scan(started) {
            Some(time) => time,
            None => self.logical(started),
        };
        self.program_time = now;
        // The start began the tasks' timing at zero, the time of the program's first scan.
        if core::mem::replace(&mut self.next_scan, NextScan::GoesOn) == NextScan::AfterRestart {
            self.cycle.reset_task_timing(now);
        }
        // An enabled watchdog bounds the scan from its start; a paused resource runs no scan, so
        // a pause never counts against it (spec 34 STATE-07).
        let deadline = watchdog
            .enabled
            .then(|| started.saturating_add(span(watchdog.timeout)));
        // The holds that run inside the scan are no active time (spec 11 §6.6), so the loop reads
        // them before and after the scan.
        let held_before = self.cycle.held_time();
        // The scan's allocator operations are read around the cycle's work; the program's own are
        // the engine's, the rest the services' (specification 34, "The allocation count").
        let operations_before = self.cycle.allocator_operations();
        let result = {
            let mut observer = ScanObserver::new(
                &self.tasks,
                &self.programs,
                &self.shell.records,
                &self.clock,
                &self.shell.debug,
            );
            let mut hooks = LiveValuesHooks::new(
                &self.live,
                &self.shell.records,
                self.shell.traces(),
                self.cycle_count,
                &mut observer,
            );
            // What outlives this call is the cycle's `&mut` and plain `&` borrows of the loop's own
            // fields and of the shell's records. No `RefCell` guard is alive: the shell's cells are
            // borrowed only inside its own operations, so the hold that the cycle may enter here
            // finds them free (see `shell.rs`).
            self.cycle.run_scan(now, deadline, &mut hooks)
        };
        if let (Some(before), Some(after), Some(engine)) = (
            operations_before,
            self.cycle.allocator_operations(),
            self.cycle.last_scan_allocations(),
        ) {
            // The count is kept in 32 bits that wrap: the operations between two readings are their
            // wrapping difference.
            let services = u64::from(after.wrapping_sub(before)).saturating_sub(engine);
            self.shell
                .records
                .record(|metrics| metrics.record_scan_allocations(engine, services));
        }
        // A scan that ended, completed or faulted, is the state that a debug read between scans
        // answers from (specification 11 §6.13.1).
        self.shell.debug.scan_ended();
        // A recording's part of the scan's end, while one runs (specification 48 RU-59).
        if self.shell.traces().records() {
            self.trace_scan_end(result.is_err());
        }
        if let Err(error) = result {
            self.fail_scan(error, watchdog, fault_policy);
            return;
        }
        let held = self.cycle.held_time().saturating_sub(held_before);
        // The cycle metric and the overrun check see the active time: the wall time less the holds.
        let wall = self.clock.now().saturating_since(started);
        let active = wall.saturating_sub(held).as_duration();
        self.shell
            .records
            .record(|metrics| metrics.record_cycle(active));
        self.cycle_count = self.cycle_count.saturating_add(1);
        if watchdog_overrun(watchdog, active) {
            let error = RuntimeError::WatchdogTimeout;
            self.follow_fault(error, FaultSite::None, watchdog, fault_policy);
            return;
        }
        self.restarts.reset();
        // The next boundary of the grid, which has passed after a scan that overran its interval:
        // the next scan is then due at once, on the grid (see `last_boundary`). On simulation time,
        // the schedule's (specification 46 §6.1 item 2).
        self.next_boundary = Some(match self.next_simulated_boundary() {
            Some(next) => next,
            None => boundary.saturating_add(self.interval()),
        });
    }

    /// Follows the error a scan ended with, which the program raised where it says.
    fn fail_scan(
        &mut self,
        error: RuntimeError,
        watchdog: WatchdogPolicy,
        fault_policy: FaultPolicy,
    ) {
        let site = self.program_fault_site();
        self.follow_fault(error, site, watchdog, fault_policy);
    }

    /// Follows the shared rules for the fault `error`, raised at `site` ([`judge_fault`]): it is latched
    /// once, with the outputs that its decision asks for, and an automatic restart or a halt follows.
    fn follow_fault(
        &mut self,
        error: RuntimeError,
        site: FaultSite,
        watchdog: WatchdogPolicy,
        fault_policy: FaultPolicy,
    ) {
        // A recording ends at a fault, with the cycles before (specification 48 RU-59).
        self.end_trace(TraceEnd::Faulted);
        let fault = judge_fault(watchdog, fault_policy, error);
        let restarts = fault.restarts();
        let reported = self.apply_fault_at(fault.error, site, fault.decision);
        self.record_later_library_faults();
        if restarts {
            self.automatic_restart(&reported);
        } else {
            self.halt(reported);
        }
    }

    /// Faults the resource with the fault of a method that a tool called between scans, as at a
    /// faulted scan (specification 44 §13.3): the fault latched and reported, and the fault
    /// policy acts.
    pub(super) fn fault_method(&mut self, error: RuntimeError) {
        let watchdog = self.cycle.watchdog().normalized_for_runtime();
        let fault_policy = self.cycle.fault_policy();
        self.fail_scan(error, watchdog, fault_policy);
    }

    /// Records a fault as trust-runtime's fault owner does: the engine latches it, the safe
    /// outputs follow when `decision` asks for them, the fault counts in the metrics and the
    /// events, and the fault to report comes back, the safe-output failure included.
    fn apply_fault(&mut self, error: RuntimeError, decision: FaultDecision) -> RuntimeError {
        self.apply_fault_at(error, FaultSite::None, decision)
    }

    /// Where the program raised the fault that ended its last scan (specification 34 MEM-05).
    fn program_fault_site(&self) -> FaultSite {
        self.cycle
            .variables_memory()
            .map_or(FaultSite::None, |memory| {
                let raised = self.cycle.raised_fault();
                fault_site(&memory.image(), raised, self.cycle.generation())
            })
    }

    /// [`Self::apply_fault`] for a fault that the program raised at `site`, which the fault's
    /// event keeps (specification 11, the fault entry).
    pub(super) fn apply_fault_at(
        &mut self,
        error: RuntimeError,
        site: FaultSite,
        decision: FaultDecision,
    ) -> RuntimeError {
        // A fault clears the queued writes and active forces, as trust-runtime's `apply_fault`
        // does (specification 11 §6.9.2).
        self.live.clear();
        let time = self.program_time;
        // The fixed record and the hosted message the fault log renders, built while the error
        // is still here (specification 34 MEM-05): recording the event allocates nothing.
        let event = RuntimeEvent::program_fault(&error, site, time);
        let mut reported = error.clone();
        self.cycle.latch_fault(error);
        if decision.apply_safe_state {
            reported = self.safe_state_for(reported);
        }
        self.shell.records.record(RuntimeMetrics::record_fault);
        self.shell.records.push_event(event);
        reported
    }

    /// Drives the safe outputs for the fault `error`, and gives the error to report: `error`, or that and
    /// the failure of the safe outputs.
    fn safe_state_for(&mut self, error: RuntimeError) -> RuntimeError {
        let time = self.program_time;
        let safe_error = match self.cycle.apply_safe_outputs() {
            Ok(outputs) => {
                self.note_safe_state(outputs, time);
                return error;
            }
            Err(safe_error) => safe_error.to_string(),
        };
        let root = error.to_string();
        let reported = RuntimeError::SafeStateFailed {
            root: SmolStr::new(&root),
            error: SmolStr::new(&safe_error),
        };
        self.shell
            .records
            .push_event(RuntimeEvent::SafeStateFailed {
                root,
                error: safe_error,
                time,
            });
        reported
    }

    /// A stop's or a fault's safe state that drove `outputs` at `time`: the reads between scans
    /// answer with the outputs as driven, marked as the safe state, and the event records them
    /// (specification 11, "Safe state in the reads"). A safe state without outputs drove nothing.
    fn note_safe_state(&mut self, outputs: Vec<(IoAddress, Value)>, time: Duration) {
        if outputs.is_empty() {
            return;
        }
        if let Some(images) = self.cycle.scan_images() {
            // The outputs were driven; a binding that does not decode shows its error in the
            // snapshot's next scan, as on every scan.
            let _ = self.live.publish_safe_state(images);
        }
        let outputs = outputs
            .into_iter()
            .map(|(address, value)| (address, smol_str::format_smolstr!("{value:?}")))
            .collect();
        self.shell
            .records
            .push_event(RuntimeEvent::SafeStateApplied { outputs, time });
    }

    /// An automatic warm restart in place for `reason`, within the shared restart budget and with
    /// its backoff; a spent budget or a failed restart leaves the resource faulted, with its outputs
    /// safe (specification 11 §6.6).
    fn automatic_restart(&mut self, reason: &RuntimeError) {
        let attempt = match self.restarts.next_attempt(reason) {
            Ok(attempt) => attempt,
            Err(limit) => {
                let reported = self.safe_state_for(limit);
                self.halt(reported);
                return;
            }
        };
        if let Err(error) = self.restart_in_place(RestartMode::Warm) {
            self.halt_for_good(error, true);
            return;
        }
        self.shell.resource.set_state(ResourceState::Running);
        let backoff = automatic_restart_backoff(self.cycle.cycle_interval(), attempt);
        self.next_boundary = Some(self.clock.now().saturating_add(span(backoff)));
    }

    /// Leaves the program that a boot started faulted when the reset that ended the last boot ended
    /// its program (specification 34 TARGET-08; specification 11, hosted hang supervision), as
    /// trust-runtime's resource stays faulted after a scan that did not return or panicked: after the
    /// hardware watchdog's reset with `WatchdogTimeout` when `runtime.watchdog.hang_action` is
    /// `fault`, the safe outputs following the watchdog's action, and after a panic with
    /// `ResourcePanic` and the panic's location, the safe outputs following the fault policy. The
    /// fault is logged and a `restart` starts the program. With `abort`, and after any other reset,
    /// the program runs. A device calls it once, after it starts the program at its boot and before
    /// the first scan.
    pub fn fault_after_reset(&mut self) {
        let Some(Some(reset)) = self.shell.with_platform(|platform| platform.last_reset()) else {
            return;
        };
        let (error, decision) = match reset.cause {
            ResetCauseName::Watchdog if self.cycle.hang_action() == HangAction::Fault => (
                RuntimeError::WatchdogTimeout,
                FaultDecision::from_watchdog(self.cycle.watchdog().action),
            ),
            // A panic is never restarted automatically (`judge_fault`).
            ResetCauseName::Panic => (
                RuntimeError::ResourcePanic(reset.text),
                FaultDecision::from_fault_policy(self.cycle.fault_policy()),
            ),
            _ => return,
        };
        // Nothing restarts the program by itself (specification 11 §6.6).
        let reported = self.apply_fault(error, decision.without_restart());
        self.halt(reported);
    }

    /// Pauses the program at the device's boot, before its first scan, when its record sets
    /// `runtime.control.start_paused`, as `trust-runtime play` starts a project that sets it
    /// (specification 11 §6.8): no scan runs until `resume`. A program that the boot left faulted
    /// stays faulted. A device calls it once, after [`Self::fault_after_reset`].
    pub fn pause_at_boot(&mut self) {
        let start_paused = self
            .shell
            .with_platform(|platform| platform.runtime_settings())
            .flatten()
            .is_some_and(|settings| settings.start_paused);
        if start_paused && self.shell.resource.state() == ResourceState::Running {
            self.shell.resource.set_state(ResourceState::Paused);
        }
    }

    /// Leaves the installed program unloaded at the device's boot, with `reason`, because the reset
    /// that ended the last boot came while that boot loaded it (specification 34 TARGET-08): loading
    /// it again would end this boot the same way, at every boot. The reset ended the program as a
    /// scan's panic or a hang ends it ([`Self::fault_after_reset`]): after a panic the resource is
    /// faulted with `ResourcePanic` and the panic's location, after the hardware watchdog's reset
    /// with `WatchdogTimeout`, the fault logged and reported by `status`; no output is driven, since
    /// no program drove one. After any other reset it is Stopped. As after a start that failed, the
    /// program has no boundary: a `shutdown` leaves the resource Stopped at once, keeping the fault
    /// in `last_error`, and a `restart` loads the program again.
    pub fn boot_unloaded(&mut self, reason: &str) {
        self.cycle = Program::Missing(SmolStr::new(reason));
        self.shell.install.set_loaded(None);
        let error = self
            .shell
            .with_platform(|platform| platform.last_reset())
            .flatten()
            .and_then(|reset| match reset.cause {
                ResetCauseName::Panic => Some(RuntimeError::ResourcePanic(reset.text)),
                ResetCauseName::Watchdog => Some(RuntimeError::WatchdogTimeout),
                _ => None,
            });
        match error {
            Some(error) => {
                let decision = FaultDecision {
                    action: FaultAction::Halt,
                    apply_safe_state: false,
                };
                let reported = self.apply_fault(error, decision);
                self.shell.resource.set_last_error(Some(reported));
                self.shell.resource.set_state(ResourceState::Faulted);
            }
            None => self.shell.resource.set_state(ResourceState::Stopped),
        }
    }

    /// Halts the program with the fault `error` that nothing recovers from by itself, such as that of a
    /// restart that failed: the fault is recorded, and the outputs follow the shared rules for it
    /// ([`judge_fault`]), whose `restart` makes them safe, as every `automatic` restart that failed does
    /// (specification 11 §6.6).
    fn halt_for_good(&mut self, error: RuntimeError, automatic: bool) {
        let policy = if automatic {
            FaultPolicy::Restart
        } else {
            self.cycle.fault_policy()
        };
        let watchdog = self.cycle.watchdog().normalized_for_runtime();
        let fault = judge_fault(watchdog, policy, error);
        let site = self.program_fault_site();
        let reported = self.apply_fault_at(fault.error, site, fault.decision.without_restart());
        self.halt(reported);
    }

    /// The resource faults with `error` and runs no scan until a restart; the faulted wait polls
    /// for a restart or a stop from now on.
    fn halt(&mut self, error: RuntimeError) {
        self.shell.resource.set_last_error(Some(error));
        self.shell.resource.set_state(ResourceState::Faulted);
        self.next_boundary = Some(
            self.clock
                .now()
                .saturating_add(TimeSpan::new(FAULTED_WAIT_POLL)),
        );
    }

    /// A requested stop of a running, paused or faulted program, as trust-runtime stops it: the
    /// safe outputs, the end of its library code and then the retain save, and the resource is Stopped,
    /// or Faulted with the first failure; the program has then ended. A stop that succeeds keeps the
    /// root fault of a faulted program in `last_error` until the next start (specification 34
    /// STATE-08), also one that its library code held until the stop (specification 44 NX-32).
    fn stop(&mut self) {
        // A recording ends when the resource stops (specification 48 RU-59).
        self.end_trace(TraceEnd::ResourceStopped);
        // A stop's safe state clears the queued writes and active forces, as trust-runtime's
        // `apply_io_safe_state` does (specification 11 §6.9.2).
        self.live.clear();
        let time = self.program_time;
        let safe_state = self
            .cycle
            .apply_safe_outputs()
            .map(|outputs| self.note_safe_state(outputs, time));
        let held = self.settle_library(Some(FaultDecision {
            action: FaultAction::Halt,
            apply_safe_state: false,
        }));
        if held.is_some() {
            self.shell.resource.set_last_error(held);
        }
        let run_end = safe_state.and(self.end_library_run());
        let retain_save = self.cycle.save_retain();
        let (next, error) = stop_outcome(run_end, retain_save);
        if let Some(error) = error {
            self.shell.resource.set_last_error(Some(error));
        }
        self.shell.resource.set_state(next);
        self.end();
    }

    /// The program has ended, as a `shutdown` ends it on every runtime, a computer's trust-runtime
    /// included: the runtime stays reachable in the Stopped state (specification 34, STATE-08), the
    /// program has no boundary, and the queued commands and a pending restart are dropped.
    fn end(&mut self) {
        self.shell.set_stop_requested(false);
        self.next_boundary = None;
        // An online change that waited for a boundary is dropped with the program, never applied, as
        // it is when a computer's scan thread ends (specification 11 §6.7.1).
        self.shell.finish_change(ReloadOutcome::Stopped);
        // The scheduler's copies a `config.set` left go with the program, as with a computer's
        // scan thread that ends.
        let _ = self.shell.config.take_policies();
        self.shell.resource.end();
        // A program that has ended holds nothing: a pause that arrived between the stop request
        // and the stop is gone, and the debugger holds no scan until the program starts again.
        self.shell.debug.release_for_stop();
    }

    /// Records the fault of the exit of the program a load replaced, when it faulted: the first
    /// event of the program loaded in its place (specification 44 §6.7).
    pub(super) fn record_left_fault(&mut self) {
        if let Some(error) = self.left_fault.take() {
            self.shell
                .records
                .push_event(RuntimeEvent::fault(&error, self.program_time));
        }
    }

    /// Records the retained values a restart dropped or migrated, at the program's current time.
    pub(super) fn record_retain_events(&self, events: Vec<RetainApplyEvent>) {
        for event in events {
            self.shell
                .records
                .push_event(retain_apply_event(event, self.program_time));
        }
    }

    /// Records the variables an online change did not give the running program's values as they
    /// were, at the program's current time (specification 34 §11.3).
    pub(super) fn record_carried_events(&self, events: Vec<CarriedValueEvent>) {
        for event in events {
            self.shell
                .records
                .push_event(RuntimeEvent::OnlineChangeValue {
                    event,
                    time: self.program_time,
                });
        }
    }
}

/// The last boundary of the program's cycle grid through `boundary` at or before `now`
/// (specification 10 §4.3, a fixed sampling grid; specification 34 CYCLE-03): `boundary` itself for
/// a scan that starts within one `interval` of it, which needs no division, a software one on a
/// 32-bit chip (checklist P1-6), and otherwise the boundaries the scan missed skipped, without a
/// burst of scans to catch up, so that a delayed wake or an overrun keeps the grid on the tasks'
/// deadlines; the tasks count the activations that passed as missed.
fn last_boundary(
    boundary: MonotonicInstant,
    interval: TimeSpan,
    now: MonotonicInstant,
) -> MonotonicInstant {
    let late = now.saturating_since(boundary);
    if interval == TimeSpan::ZERO || late < interval {
        return boundary;
    }
    let skipped = late.as_nanos() / interval.as_nanos() * interval.as_nanos();
    boundary.saturating_add(TimeSpan::new(core::time::Duration::from_nanos(skipped)))
}

/// Why a boot leaves the installed program unloaded after `last_reset` ended the last boot while it
/// loaded the program (specification 34 TARGET-08), which [`Runner::boot_unloaded`] keeps.
#[must_use]
pub fn unfinished_load_reason(last_reset: Option<&LastReset>) -> String {
    let reset = match last_reset {
        Some(reset) => {
            let cause = match reset.cause {
                ResetCauseName::Panic => "a panic",
                ResetCauseName::Watchdog => "a watchdog reset",
                ResetCauseName::Requested => "a requested reset",
                ResetCauseName::PowerOn => "a reset",
            };
            if reset.text.is_empty() {
                String::from(cause)
            } else {
                format!("{cause} at {}", reset.text)
            }
        }
        None => String::from("a reset"),
    };
    format!(
        "the installed application was not loaded: the last boot ended with {reset} while it \
         loaded it; `restart` loads it again"
    )
}
