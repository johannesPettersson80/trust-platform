//! The resource loop of a device without an operating system (specification 34, STATE-08 and
//! ARCH-11).
//!
//! One loop serves the control link between scans and while stopped, runs the installed
//! program's scan when it is due, does the platform's idle work, feeds the hardware watchdog and
//! then waits until the program's next boundary or a wake. It owns the resource state machine of
//! trust-runtime's scheduler — Running, Paused, Stopped and Faulted — and follows the shared rules
//! at the same points: the operations of [`crate::resource::operations`], the supervisor's
//! decisions of [`crate::resource::supervisor`] and the command rules of
//! [`crate::resource::commands`]. The platform adapter supplies the link, the wait and wake, the
//! clock, the installed program ([`ResourceCycle`]; [`compiled`] runs a compiled program image over
//! the adapter's process I/O, specification 44) and its own values and watchdog ([`RunnerPlatform`]).
//!
//! A device without an installed program runs the same loop without one ([`Runner::stopped`]):
//! the resource is Stopped, the loop serves the link and feeds the hardware watchdog, and
//! `restart` is refused with the reason until a program is installed.
//!
//! The debugger can hold a scan inside the program, at the start of a statement
//! (specification 13, "Safe Points"). The loop is then not running, so the hold runs a pass of its
//! own that does what the loop does while it waits: it serves the link, does the platform's idle
//! work, feeds the hardware watchdog and waits (specification 34, STATE-07 and TIME-04). The link,
//! wait, platform, resource state and records that both passes use are shared through one shell;
//! `shell.rs` states how it is borrowed, and `hold.rs` the hold pass.
//!
//! Requests take effect where trust-runtime's scan thread takes them. The loop answers each
//! request at once, unless the program's next boundary is due: then it takes that boundary first,
//! so a due cycle waits at most for the request already being answered (STATE-08). A `pause`,
//! `resume`, `restart` or `shutdown` then waits for the program's next boundary, as
//! trust-runtime's scan thread takes it at its next pass: while running, when the next scan is
//! due; while paused, one cycle interval after the last boundary; while faulted, at
//! the end of each poll period of the faulted wait. At a boundary the stop comes first, then the
//! queued pause and resume, then a pending restart, and then the scan; at a poll of the faulted
//! wait a restart comes before the stop. `shutdown` stops the program as trust-runtime stops it,
//! and the device stays reachable and keeps serving the link; a `restart` of a program that has
//! ended takes effect at once and starts it as a new trust-runtime process would.
//!
//! A device that stores its program in flash gives the loop a transfer session and a program store
//! ([`Runner::with_transfers`], [`Runner::with_program_store`]). A `program.install` then commits in
//! steps, one in each pass while the resource is Stopped, and its `installed` reply is the one reply
//! in flight until the last step is done: the loop reads no request from its link meanwhile
//! (specification 34 §11.2 and PORT-05; the install state is in `install.rs`).
//!
//! A device that can build a program from an admitted container also gives the loop a
//! [`ProgramLoader`] ([`Runner::with_program_loader`]). A `restart` of the Stopped resource then loads
//! the newest committed container in place when it is newer than the one the program came from: the
//! loop drops the program, reads and admits the container, and has the loader build and start it,
//! without a reset (specification 34 STATE-08; the order is in `reload.rs`). With a program store the
//! loop also answers `program.active` from the store, in bounded reads.
//!
//! The same loader lets the loop change its program online (`bytecode.reload`, specification 34
//! §11.3): the admitted change waits for the program's next boundary, where the loop prepares the
//! candidate while the running program stays installed, hands it the running program's lines and
//! drops the running program. The reply is the one reply in flight until the change ends (the order is
//! in `online_change.rs`).

pub mod compiled;
mod config;
mod cycle;
mod debug_port;
mod debugger;
mod held_time;
mod hold;
mod host;
mod install;
mod lifecycle;
mod live;
mod observer;
mod online_change;
mod operations;
mod process_io;
mod program;
mod reload;
mod retain;
mod rust_report;
mod shell;
mod simulation;
mod stack;
mod state;
mod stepping;
mod supervision;
mod threads;
mod trace;

use alloc::boxed::Box;
use alloc::rc::Rc;
use alloc::vec::Vec;
use core::alloc::Layout;
use core::cell::Cell;
use core::ptr::NonNull;

use smol_str::SmolStr;
use trust_runtime_core::error::RuntimeError;
use trust_runtime_core::memory::Generation;
use trust_runtime_core::native::signature::TrustedKey;
use trust_runtime_core::ports::{
    ControlLink, MonotonicClock, MonotonicInstant, PortError, ProgramStore, RunnerWait, TimeSpan,
    WakeReason,
};
use trust_runtime_core::retain::RetainApplyEvent;
use trust_runtime_core::scheduler::ResourceState;
use trust_runtime_core::value;

pub use compiled::CompiledCycle;
pub use cycle::{CompiledView, CycleSettings, ResourceCycle, RetainSource, TaskDescriptor};
pub use debugger::{debug_reserve_bytes, stop_buffer_bytes, ChipDebug};
pub use debugger::{Boundary, Position, StatementStart, StopPoints};
pub use hold::HoldHandle;
pub use hold::{CompiledHeld, CompiledHold};
pub use host::RunnerPlatform;
pub use install::{check_image_retained_values, newest_checkpoint, newest_checkpoint_payload_len};
pub use live::DeviceLiveValues;
pub use online_change::{unwired_binding, Candidate, ChangeMemory};
pub use operations::{OperationWorker, Operations};
pub use process_io::{InTime, ProcessIo};
pub use reload::{Loaded, ProgramLoader};
pub use retain::CycleRetain;
pub use retain::{CheckpointBuffer, RetainConfig, RetainStore};
pub use stack::DeviceStack;
pub use state::event_store_bytes;
pub use supervision::unfinished_load_reason;

use crate::firmware::FirmwareStore;
use crate::installation::Admitted;
use crate::protocol::ControlAfterResponse;
use crate::resource::supervisor::AutomaticRestartLimiter;
use crate::transfer::TransferSession;
use program::Program;
use shell::Shell;
use state::{Records, ResourceCell};
use stepping::LentProgram;

/// Requests the loop answers in one pass before it does the pass's other work (the retained
/// checkpoint step, the platform's idle work and the watchdog feed), so that a busy link cannot
/// hold that work back. A pass that reaches the bound does not wait, and the next pass serves the
/// rest. A due boundary ends the serving sooner, so a busy link cannot hold back a due scan either.
pub const FRAMES_PER_PASS: usize = 8;

/// The longest the loop waits while its control link still holds reply bytes it has not handed to
/// its hardware, so a reply in flight is driven to its end within a millisecond per packet without
/// depending on the link's interrupts (specification 34, PORT-05).
pub const REPLY_SERVICE_INTERVAL: TimeSpan = TimeSpan::new(core::time::Duration::from_millis(1));

/// The leaf of a standard B-tree of thread numbers and call depths, which the debugger's table of
/// threads takes when the loop is built ([`Runner::heap_bytes`]). The standard library lays a leaf
/// out in C order: the link to its parent, its index in the parent and its length, then room for
/// eleven keys and eleven values. Only its size is read.
#[allow(dead_code, reason = "only the size of the layout is read")]
#[repr(C)]
struct ThreadTableLeaf {
    parent: Option<NonNull<u8>>,
    parent_index: u16,
    len: u16,
    keys: [u32; 11],
    values: [u32; 11],
}

/// The single-thread resource loop of one installed program, or of a device without one.
///
/// `L` is the control link, `W` the wait, `Y` the installed program, `P` the platform's values
/// and watchdog, and `C` the monotonic clock, the one `W` waits on.
///
/// Stop response (PORT-03): a `shutdown` takes effect at the program's next boundary — within one
/// cycle interval while running or paused, within the automatic restart's backoff of at most one
/// second after an automatic restart, and within the faulted wait's poll period
/// ([`crate::resource::supervisor::FAULTED_WAIT_POLL`]) while faulted — and then within the pass
/// that takes it, after at most the request being answered, with the stop's outputs and retain
/// save. A scan or callback that never returns is not ended by a stop but by the hardware watchdog
/// (TIME-04), which the loop then no longer feeds. A scan that a debugger holds is not such a
/// scan: its hold feeds the watchdog, and a stop ends the hold.
pub struct Runner<L, W, Y, P, C> {
    /// The link, wait, platform, resource state, records and debugger, which the loop shares with
    /// the pass that serves them while the debugger holds a scan.
    shell: Rc<Shell<L, W, P, C>>,
    cycle: Program<Y>,
    clock: C,
    /// The Live Values the platform answers the control requests from, which the scan applies. The
    /// loop holds its own handle so that a scan does not borrow the platform.
    live: DeviceLiveValues,
    /// The loop's pass for a scan that a debugger holds, which every program of the loop gets when it
    /// is loaded in place ([`Runner::with_program_loader`]).
    hold: HoldHandle,
    /// What loads the installed program in place, when the device gave the loop one.
    loader: Option<Box<dyn ProgramLoader<P, Y>>>,
    tasks: Vec<TaskDescriptor>,
    /// The program instance of each entry of the program's image ([`ResourceCycle::programs`]).
    programs: Vec<SmolStr>,
    /// Where the program's logical time starts: the start of its first scan (specification 10
    /// §4.3).
    program_start: MonotonicInstant,
    /// What the program's next scan begins anew.
    next_scan: NextScan,
    /// The program's next boundary, where the loop takes the requests that wait for it: when the
    /// next scan is due while running, the next cycle interval while paused, the next poll of
    /// the faulted wait while faulted; none once the program has ended.
    next_boundary: Option<MonotonicInstant>,
    /// Scans since the program last started, as the cycle events count them.
    cycle_count: u64,
    /// The program's current time: the logical time of its last scan, or of its last restart.
    program_time: value::Duration,
    /// The fault of the exit of the program a load replaced, which the next program to begin
    /// records as its first event (specification 44 §6.7).
    left_fault: Option<RuntimeError>,
    restarts: AutomaticRestartLimiter,
    /// Whether one request may be answered although the next boundary is due. The boundary is
    /// due again as soon as it is taken after a scan that overran its interval, and without this
    /// grant such a program would never let the link be answered (specification 34, STATE-08).
    request_grant: bool,
    /// The installation generation and the logical time of the last stepped scan (`cycle.step`,
    /// specification 11 §6.8.1). A step of another generation is no step since the resource
    /// stopped: every start and every restart of the program installs the next generation.
    last_step: Cell<Option<(Generation, value::Duration)>>,
    /// How long the last step of the work on an upload's signature took ([`Runner::step_hash`]),
    /// which the loop keeps free before the next boundary for the next step.
    hash_block: TimeSpan,
    /// The simulation of a platform that runs the program on simulation time
    /// ([`Runner::enable_simulation`]); none on every other.
    simulation: Option<Box<simulation::Simulation>>,
    /// Whether a pass may take one step of the work on an upload's signature that the time before
    /// the next boundary leaves no room for: set at each boundary, and taken by the next pass with
    /// that work, which spends it only when no step fits in that pass and the work holds the
    /// requests back ([`HashBudget`]).
    hash_grant: bool,
}

/// What a program's next scan begins anew when it starts, not when the start or the restart before it
/// ended (specification 10 §4.3).
#[derive(Clone, Copy, PartialEq, Eq)]
enum NextScan {
    /// Its logical time, which stays at zero until then, with the tasks' timing and the cycle grid: the
    /// first scan since the program started.
    First,
    /// The tasks' timing and the cycle grid: the first scan since a restart, whose time goes on.
    AfterRestart,
    /// Nothing.
    GoesOn,
}

/// What the loop assumes a step of the work on an upload's signature takes until it has measured
/// one: the ESP32-C6 hashes a block in about 1.6 ms (specification 44 §5.11).
const FIRST_HASH_BLOCK: TimeSpan = TimeSpan::new(core::time::Duration::from_millis(2));

/// The longest the loop hashes in one pass when no boundary is due, a program that has ended: the
/// link is served again in between.
const HASH_PASS_WITHOUT_BOUNDARY: TimeSpan = TimeSpan::new(core::time::Duration::from_millis(5));

/// The time that one pass of the loop gives the work on an upload's signature
/// ([`Runner::step_hash`]).
struct HashBudget {
    /// The instant a step is to end by: the next boundary, or the end of a pass without one.
    limit: MonotonicInstant,
    /// Whether the pass may still take one step that does not end by `limit`.
    grant: bool,
}

impl HashBudget {
    /// The budget of a pass that starts at `start`: up to `next_boundary`, where one step that does
    /// not fit is granted after each boundary, which `boundary_grant` holds until the next pass with
    /// the work takes it; or, when no boundary is due, for [`HASH_PASS_WITHOUT_BOUNDARY`], with that
    /// step granted in every pass.
    fn new(
        start: MonotonicInstant,
        next_boundary: Option<MonotonicInstant>,
        boundary_grant: &mut bool,
    ) -> Self {
        match next_boundary {
            Some(boundary) => Self {
                limit: boundary,
                grant: core::mem::take(boundary_grant),
            },
            None => Self {
                limit: start.saturating_add(HASH_PASS_WITHOUT_BOUNDARY),
                grant: true,
            },
        }
    }

    /// Whether a step that starts at `before` runs, taken to last `block`, as long as the last step
    /// took. One that ends before the limit runs and spends the grant; one that does not runs on the
    /// grant alone, and only while the work holds the requests back (`owed`). So a pass takes a step
    /// that does not fit only when no step fits in it, and a scan is late by one step at most.
    fn admits(&mut self, before: MonotonicInstant, block: TimeSpan, owed: bool) -> bool {
        if before.saturating_add(block) < self.limit {
            self.grant = false;
            return true;
        }
        owed && core::mem::take(&mut self.grant)
    }
}

impl<L, W, Y, P, C> Runner<L, W, Y, P, C>
where
    L: ControlLink + 'static,
    W: RunnerWait + 'static,
    Y: ResourceCycle,
    P: RunnerPlatform + 'static,
    C: MonotonicClock + Clone + 'static,
{
    /// A loop for the started program of `cycle`: the resource is Running, its logical time
    /// starts now, its task timing starts again at that time, and its first scan is due at
    /// once, as trust-runtime's scheduler starts its clock and its first pass.
    ///
    /// The composition starts the installed program before, as trust-runtime does before it
    /// starts its scheduler: cold, or warm with the retain checkpoint ([`ResourceCycle::restart`]).
    /// The loop gives the Live Values the generation the program's state is in
    /// ([`ResourceCycle::generation`]), which a warm start has advanced.
    /// The loop keeps a receive buffer of [`ControlLink::max_frame_len`] bytes, and its records,
    /// among them the 512 durations of the latest scans, in place: a firmware keeps it in static
    /// memory or on the main stack. Its event store keeps the newest `event_capacity` events
    /// (specification 11, the event store): a device without an operating system passes its
    /// descriptor's default, or the capacity its deployment record requests.
    ///
    /// The loop hands the cycle its pass for a scan that a debugger holds
    /// ([`ResourceCycle::attach_hold`]); the link, wait, platform and clock live as long as the
    /// pass does, which a firmware keeps for the rest of the boot (`'static`). The loop takes its
    /// own handle on the platform's Live Values ([`RunnerPlatform::live_values`]).
    #[must_use]
    pub fn new(
        link: L,
        wait: W,
        mut cycle: Y,
        platform: P,
        clock: C,
        event_capacity: usize,
    ) -> Self {
        let tasks = cycle.tasks();
        let programs = cycle.programs();
        let start = clock.now();
        cycle.reset_task_timing(value::Duration::ZERO);
        let live = platform.live_values().clone();
        // The composition may have restarted the program warm, which installs the next generation,
        // before it built the loop: the Live Values carry the generation the program is in.
        live.set_generation(cycle.generation());
        let records = Records::new(clock.clone(), start, event_capacity);
        // `status` reports the memory figure of the program the loop runs (specification 34 MEM-12).
        let memory = cycle.program_memory();
        records.record(|metrics| metrics.set_program_memory(memory));
        // A platform that enables debugging keeps as many stops as the event store keeps events,
        // so the bound comes from the device's descriptor or the record's capacity, as the event
        // store's does (specification 11 §6.13.3); one that does not reserves nothing.
        let stop_capacity = if platform.debug_enabled() {
            event_capacity
        } else {
            0
        };
        let shell = Rc::new(Shell::new(
            link,
            wait,
            platform,
            clock.clone(),
            ResourceCell::running(),
            records,
            stop_capacity,
        ));
        let mut cycle = Program::Installed(cycle);
        let hold = HoldHandle::new(&shell);
        cycle.attach_hold(hold.clone());
        Self {
            shell,
            cycle,
            clock,
            live,
            hold,
            loader: None,
            tasks,
            programs,
            program_start: start,
            next_scan: NextScan::First,
            next_boundary: Some(start),
            cycle_count: 0,
            program_time: value::Duration::ZERO,
            left_fault: None,
            restarts: AutomaticRestartLimiter::default(),
            request_grant: false,
            hash_block: FIRST_HASH_BLOCK,
            hash_grant: false,
            last_step: Cell::new(None),
            simulation: None,
        }
    }

    /// A loop for a device without an installed program (specification 34, STATE-08): its
    /// application region holds none, or one that the device refused, for `reason`. The
    /// resource is Stopped without a fault and has no boundary; the loop serves the link and
    /// feeds the hardware watchdog, every request answers as while Stopped, and `restart` is
    /// refused with `no installed program: <reason>` until a program is installed.
    ///
    /// The loop keeps its receive buffer and its records as [`Self::new`] does, its event store
    /// the newest `event_capacity` events.
    #[must_use]
    pub fn stopped(
        link: L,
        wait: W,
        platform: P,
        clock: C,
        reason: SmolStr,
        event_capacity: usize,
    ) -> Self {
        let start = clock.now();
        let live = platform.live_values().clone();
        let records = Records::new(clock.clone(), start, event_capacity);
        let shell = Rc::new(Shell::new(
            link,
            wait,
            platform,
            clock.clone(),
            ResourceCell::stopped(),
            records,
            0,
        ));
        let hold = HoldHandle::new(&shell);
        Self {
            shell,
            cycle: Program::Missing(reason),
            clock,
            live,
            hold,
            loader: None,
            tasks: Vec::new(),
            programs: Vec::new(),
            program_start: start,
            next_scan: NextScan::First,
            next_boundary: None,
            cycle_count: 0,
            program_time: value::Duration::ZERO,
            left_fault: None,
            restarts: AutomaticRestartLimiter::default(),
            request_grant: false,
            hash_block: FIRST_HASH_BLOCK,
            hash_grant: false,
            last_step: Cell::new(None),
            simulation: None,
        }
    }

    /// Runs `operation` on the loop's platform, for the steps of a device's boot that follow the
    /// building of its loop (specification 34 STATE-08): the firmware sets the memory the device
    /// has for programs, which it measures once the loop holds its own, and starts the hardware
    /// watchdog after the boot's load ([`Self::boot`]). `None` when the platform is in use, which
    /// it never is between the loop's passes.
    pub fn with_platform<R>(&self, operation: impl FnOnce(&mut P) -> R) -> Option<R> {
        self.shell.with_platform(operation)
    }
}

impl<L, W, Y, P, C> Runner<L, W, Y, P, C> {
    /// The bytes of heap a loop of this type takes when it is built, beside any program
    /// (specification 34 MEM-12, Appendix D): its shell behind a shared pointer, the shell's receive
    /// buffer of `frame_len` bytes, the event store of `event_capacity` events, the debugger's table
    /// of threads, and the loop itself, which a firmware keeps in a box. A chip keeps these bytes
    /// beside the memory it has for programs; what the firmware gives the loop besides, such as a
    /// program loader or a retained-value check, it counts itself.
    #[must_use]
    pub fn heap_bytes(frame_len: usize, event_capacity: usize) -> usize {
        // A shared pointer keeps its two counts before the value, as `Rc` lays it out.
        let shell = Layout::new::<[usize; 2]>()
            .extend(Layout::new::<Shell<L, W, P, C>>())
            .map_or(usize::MAX, |(layout, _)| layout.pad_to_align().size());
        [
            shell,
            frame_len,
            event_store_bytes(event_capacity),
            core::mem::size_of::<ThreadTableLeaf>(),
            core::mem::size_of::<Self>(),
        ]
        .iter()
        .fold(0usize, |sum, bytes| sum.saturating_add(*bytes))
    }

    /// Gives the loop the transfer session of this boot, which the transfer operations use (specification
    /// 34, PORT-05). A device builds it with the boot number it keeps across resets, so that a transfer
    /// id of an earlier boot never names a transfer of this one.
    ///
    /// Without a session of its own the loop uses the platform's ([`RunnerPlatform::with_transfers`]).
    #[must_use]
    pub fn with_transfers(self, session: TransferSession) -> Self
    where
        L: ControlLink,
        W: RunnerWait,
        P: RunnerPlatform,
        C: MonotonicClock,
    {
        // A device that trusts keys checks an online change's signature, so its session hashes an
        // image upload for it (specification 44 §5.11); one that trusts none hashes nothing, nor
        // does one whose list holds an entry it cannot read, which admits no image.
        let keys = self.shell.device_descriptor().is_some_and(|descriptor| {
            !descriptor.trusted_keys.is_empty()
                && descriptor
                    .trusted_keys
                    .iter()
                    .all(|key| matches!(key, TrustedKey::Signer { .. }))
        });
        self.shell.install.set_transfers(session.with_prehash(keys));
        self
    }

    /// Gives the loop the device's program store, which `program.install` commits to in steps
    /// (specification 34 §5.1 and §11.2), and the device's retained-value check of an install (decision
    /// G13): the restore of the newest checkpoint into the admitted image, which refuses the install
    /// before any byte is written. A device whose checkpoints are in a checkpoint flash builds the check
    /// with [`check_image_retained_values`], over a handle on the slots that it only reads. The loop answers
    /// `program.install` with `unsupported request` until it is given a store.
    #[must_use]
    pub fn with_program_store(
        self,
        store: ProgramStore,
        retained_check: impl FnMut(&Admitted<'_>) -> Result<(), RuntimeError> + 'static,
    ) -> Self {
        self.shell
            .install
            .set_store(store, Box::new(retained_check));
        self
    }

    /// Gives the loop the chip's two firmware slots (specification 34 TARGET-04), which a firmware
    /// upload is written into and `firmware.install` selects. The loop answers `firmware.install`
    /// with `unsupported request` until it is given them.
    #[must_use]
    pub fn with_firmware(self, firmware: FirmwareStore) -> Self {
        self.shell.install.set_firmware(firmware);
        self
    }
}

impl<L, W, Y, P, C> Runner<L, W, Y, P, C>
where
    L: ControlLink,
    W: RunnerWait,
    Y: ResourceCycle,
    P: RunnerPlatform,
    C: MonotonicClock + Clone,
{
    /// The resource state, for the composition's own indicators.
    #[must_use]
    pub fn resource_state(&self) -> ResourceState {
        self.shell.resource.state()
    }

    /// The fault that stopped the resource, if any.
    #[must_use]
    pub fn last_error(&self) -> Option<RuntimeError> {
        self.shell.resource.last_error()
    }

    /// Records the retained values that the boot's warm start dropped or migrated, at the program's
    /// time zero, as a restart in place records them (specification 34 STATE-08; specification 11
    /// §6.7). The composition restarts the program before it builds the loop and passes that
    /// restart's events here, so a boot's events reach the event store as a restart's do.
    pub fn record_boot_retain_events(&self, events: Vec<RetainApplyEvent>) {
        self.record_retain_events(events);
    }

    /// Runs passes until a port fails, and returns that failure.
    pub fn run(&mut self) -> PortError {
        loop {
            if let Err(error) = self.run_pass() {
                return error;
            }
        }
    }

    /// One pass of the loop: it reads the wake token, advances a pending install by one step, serves
    /// the requests that have arrived up to a due boundary, takes the program's boundary when it is
    /// due, advances a pending retained checkpoint by one step, does the platform's idle work and the
    /// operations of the program's library code that are due, feeds the hardware watchdog and waits
    /// until the next boundary or a wake (PORT-03).
    ///
    /// The wait never outlasts the watchdog's feed interval, so the loop feeds it in every state,
    /// also while the program is stopped, paused or faulted (TIME-04). A pass that served
    /// [`FRAMES_PER_PASS`] requests, or that held a request back for a due boundary, returns
    /// without waiting.
    ///
    /// While an install commits (specification 34 §11.2), its reply is the one reply in flight
    /// (PORT-05): the pass serves no request, takes its one step before it serves the link, and
    /// returns without waiting, so the next pass takes the next step. The pass that reads the
    /// install's request writes no byte of it; the passes after it take one step each.
    ///
    /// While an online change waits for the program's boundary (specification 34 §11.3), its reply
    /// is the one in flight too: the pass serves no request, but it takes the boundaries and runs the
    /// scans, and it waits no longer than the five seconds after which the change is withdrawn.
    ///
    /// # Errors
    ///
    /// The [`PortError`] of a wait that failed.
    pub fn run_pass(&mut self) -> Result<WakeReason, PortError> {
        // A wait that failed inside a hold ends the run, as one that fails here does.
        if let Some(failure) = self.shell.take_port_failure() {
            return Err(failure);
        }
        let token = self.shell.wake_token();
        self.shell.step_install();
        self.shell.reset_when_sent();
        self.shell.expire_change();
        let more_frames = self.serve_link();
        self.supervise();
        self.step_retain();
        self.step_hash();
        self.shell.idle();
        if let Some(operations) = self.cycle.operations() {
            operations.run_due(&self.clock);
        }
        self.shell.feed();
        self.fault_on_shell_defect();
        if more_frames || self.shell.install_pending() {
            return Ok(WakeReason::Event);
        }
        let liveness = self.clock.now().saturating_add(self.shell.feed_interval());
        let mut deadline = self
            .next_boundary
            .map_or(liveness, |boundary| boundary.min(liveness));
        if self.shell.link_sending() || self.shell.resetting() {
            // The link still holds reply bytes: service it soon again, so the reply reaches its
            // end without waiting for the next request to wake the loop (specification 34,
            // PORT-05), and so that a chip that resets into a new firmware does so as soon as the
            // reply is out (TARGET-04). An idle link keeps the loop's own waits.
            deadline = deadline.min(self.clock.now().saturating_add(REPLY_SERVICE_INTERVAL));
        }
        if let Some(expiry) = self.shell.change.expiry() {
            // An online change that waits for a boundary is withdrawn after five seconds, whether or
            // not a boundary comes (specification 34 §11.3).
            deadline = deadline.min(expiry);
        }
        if let Some(due) = self.shell.idle_due(self.clock.now()) {
            // The platform's idle work is due then, a network's timer (specification 34 ARCH-12).
            deadline = deadline.min(due);
        }
        if let Some(due) = self.cycle.operations().and_then(Operations::next_due) {
            // An operation of the program's library code is due then (specification 44 NX-27).
            deadline = deadline.min(due);
        }
        self.shell.wait_until(deadline, token)
    }

    /// Advances a pending retained checkpoint by one persister step, between scans and while the
    /// loop otherwise waits for the next release (specification 34 §10). The step never runs
    /// inside a scan, so an erase that outlasts the time before the next release only makes that
    /// scan late; a failed step latches a retain-store failure that the next scan fails with
    /// before physical outputs.
    fn step_retain(&mut self) {
        // The installed program steps its own checkpoint store. The wrapping `Program` forwards
        // the operations the loop asks of the cycle; the step is taken from the installed cycle
        // directly so no dispatch of the wrapper is needed for it.
        if let Program::Installed(cycle) = &mut self.cycle {
            cycle.step_retain();
        }
    }

    /// Does the work on an image upload's signature between scans (specification 44 §5.11): hashes
    /// its signed bytes a block at a time, then verifies its SLH-DSA signature a step at a time,
    /// while the next boundary leaves time for one more step as long as the last took, and for at
    /// most [`HASH_PASS_WITHOUT_BOUNDARY`] when there is no boundary. The first pass with the work
    /// after each boundary, and each pass when there is none, takes one step anyway when no step
    /// fits in it and the work holds the requests back ([`HashBudget`]), so that the work ends
    /// however little time the scans leave, each scan then late by one step at most. A device that
    /// trusts no key does no such work.
    fn step_hash(&mut self) {
        // The clock is read only while there is work (checklist P1-6).
        if !self.shell.hash_work() {
            return;
        }
        let mut budget =
            HashBudget::new(self.clock.now(), self.next_boundary, &mut self.hash_grant);
        loop {
            let before = self.clock.now();
            if !budget.admits(before, self.hash_block, self.shell.hash_owed())
                || !self.shell.hash_step()
            {
                return;
            }
            self.hash_block = self.clock.now().saturating_since(before);
        }
    }

    /// Serves up to [`FRAMES_PER_PASS`] requests, and returns true when it stops with the link not
    /// yet dry: at the bound, or at a request it holds back. It starts no request while the next
    /// boundary is due, so the boundary waits for at most the request being answered; the one
    /// exception is a boundary that is due again as soon as it is taken, which lets one request
    /// through (see `request_grant`).
    fn serve_link(&mut self) -> bool {
        for _ in 0..FRAMES_PER_PASS {
            let Some(received) = self.shell.next_frame() else {
                return false;
            };
            if self.boundary_due() && !core::mem::take(&mut self.request_grant) {
                self.shell.hold_back(received);
                return true;
            }
            // An image upload whose signature's work is still owed holds the requests back until
            // the loop has done it between scans, so the request that takes the upload never hashes
            // it or verifies its signature while the program runs (specification 44 §5.11).
            if self.shell.hash_owed() {
                self.shell.hold_back(received);
                return true;
            }
            let completed = self.completed_scan();
            let program =
                LentProgram::new(&mut self.cycle, &self.last_step, &self.clock, completed);
            let after_response = self.shell.serve(received, &program);
            // A method that a `method.call` called and that faulted faults the resource as a
            // faulted scan does, once its request is answered (specification 44 §13.3).
            if let Some(fault) = program.take_method_fault() {
                self.fault_method(fault);
            }
            if let Some((id, request)) = self.shell.step.take_held() {
                self.finish_loading_step(id, request);
            }
            self.after_reply(after_response);
        }
        true
    }

    /// What a served request leaves for the loop, in the order of the requests: a `shutdown`
    /// waits for the program's next boundary, and a restart of a program that has ended starts
    /// it at once.
    fn after_reply(&mut self, after_response: Option<ControlAfterResponse>) {
        self.shell.note_reply(after_response);
        if self.shell.resource.ended()
            && let Some(mode) = self.shell.resource.take_pending_restart()
        {
            self.start(mode);
        }
    }

    /// The logical time of monotonic reading `instant`: the time since the program's first scan
    /// started (spec 34 §7.1; specification 10 §4.3), zero before it, taken in whole nanoseconds,
    /// without a `Duration` between, whose seconds a 32-bit chip divides out in software (checklist
    /// P1-6). On simulation time it is the time the next scan sees, which the wall clock does not
    /// move (specification 46 §6.1).
    fn logical(&self, instant: MonotonicInstant) -> value::Duration {
        if let Some(time) = self.simulation_time() {
            return time;
        }
        if self.next_scan == NextScan::First {
            return value::Duration::ZERO;
        }
        let since_start = instant.saturating_since(self.program_start).as_nanos();
        value::Duration::from_nanos(i64::try_from(since_start).unwrap_or(i64::MAX))
    }

    /// The program's cycle interval as a span.
    fn interval(&self) -> TimeSpan {
        span(self.cycle.cycle_interval())
    }

    /// Whether the program's next boundary is due now; a program that has ended has none.
    fn boundary_due(&self) -> bool {
        self.next_boundary
            .is_some_and(|boundary| boundary <= self.clock.now())
    }
}

/// A configured span on the monotonic clock. A span that is not positive is none: what waits for
/// it is due at once, as trust-runtime's scheduler then does not sleep.
fn span(configured: value::Duration) -> TimeSpan {
    TimeSpan::from_time(configured).unwrap_or(TimeSpan::ZERO)
}

#[cfg(test)]
mod contract_tests;

#[cfg(test)]
mod disconnect_contract_tests;

#[cfg(test)]
mod device_contract_tests;

#[cfg(test)]
mod exit_contract_tests;

#[cfg(test)]
mod firmware_contract_tests;

#[cfg(test)]
mod install_contract_tests;

#[cfg(test)]
mod link_contract_tests;

#[cfg(test)]
mod live_values_contract_tests;

#[cfg(test)]
mod method_call_contract_tests;

#[cfg(test)]
mod reply_contract_tests;

#[cfg(test)]
mod reset_contract_tests;

#[cfg(test)]
mod scan_contract_tests;

#[cfg(test)]
mod simulation_contract_tests;

#[cfg(test)]
mod signature_work_contract_tests;

#[cfg(test)]
mod step_contract_tests;

#[cfg(test)]
mod store_upload_contract_tests;

#[cfg(test)]
mod stopped_contract_tests;

#[cfg(test)]
mod timing_contract_tests;

#[cfg(test)]
mod trace_contract_tests;
