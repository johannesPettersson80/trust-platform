//! Platform ports for the resource loop's contract tests: a control link, a wait and a clock that
//! the test drives, a process I/O that the test reads and fails, and the board probe compiled
//! (specification 44): its image written here by hand and a stand-in module written against the
//! kernel interface, on the compiled cycle ([`crate::runner::CompiledCycle`]) behind the cycle port
//! with the failures a test injects; the platform is in [`super::runner_platform`].
//!
//! The board probe is this program; the stand-in module runs its body:
//!
//! ```text
//! VAR_GLOBAL
//!     probe_depth : INT := INT#1;
//! END_VAR
//!
//! PROGRAM Gpio
//! VAR
//!     button AT %IX0.0 : BOOL;
//!     led AT %QX0.0 : BOOL;
//!     depth_result : INT;
//! END_VAR
//! led := button;
//! CASE probe_depth OF
//!     2: depth_result := INT#2;
//!     3: depth_result := INT#3;
//!     4: depth_result := INT#4;
//! ELSE
//!     depth_result := INT#1;
//! END_CASE;
//! END_PROGRAM
//!
//! CONFIGURATION BoardProbe
//! RESOURCE Controller ON PLC
//! TASK Scan (INTERVAL := T#10ms, PRIORITY := 0);
//! PROGRAM Plant WITH Scan : Gpio;
//! END_RESOURCE
//! END_CONFIGURATION
//! ```

use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::cell::{Cell, RefCell};
use core::time::Duration;

use smol_str::SmolStr;
use trust_plc_abi::kernel::Entry;
use trust_plc_abi::module::run;
use trust_plc_abi::{Cx, AREA_GLOBALS, AREA_INSTANCES};
use trust_runtime_core::cycle::CycleHooks;
use trust_runtime_core::error::RuntimeError;
use trust_runtime_core::io_address::IoAddress;
use trust_runtime_core::memory::Generation;
use trust_runtime_core::native::fault_place::RaisedFault;
use trust_runtime_core::native::image::{
    type_kind, AreaRecord, CodeImage, EntryKind, EntryRecord, FileRecord, ImageWriter,
    IoBindRecord, MemoryFigure, RetainRecord, SectionId, StmtRecord, StringPool, SymbolRecord,
    Target, TaskRecord, TypeRecord, AREA_HAS_INIT, BIND_HIERARCHICAL, NONE, SYMBOL_DIRECT,
    SYMBOL_PROGRAM,
};
use trust_runtime_core::native::live::io_bindings;
use trust_runtime_core::native::program::{admit, Device, ModuleCode, NativeProgram};
use trust_runtime_core::native::tool::MethodCallError;
use trust_runtime_core::native::KERNEL_FUNCTIONS;
use trust_runtime_core::ports::{
    ControlLink, LinkFrame, MonotonicClock, MonotonicInstant, PeerClass, PortError, RunnerWait,
    TimeSpan, WakeReason, WakeToken,
};
use trust_runtime_core::retain::{RestartMode, RetainApplyEvent};
use trust_runtime_core::value::{self, Value};
use trust_runtime_core::watchdog::{FaultPolicy, WatchdogPolicy};

pub(crate) use super::runner_platform::TestPlatform;
use crate::cycle_step::{StepOutcome, StepRefusal, StepRequest};
use crate::events::EVENT_STORE_CAPACITY;
use crate::method_call::MethodCall;
use crate::runner::{
    CompiledCycle, CompiledView, CycleSettings, DeviceLiveValues, HoldHandle, InTime, ProcessIo,
    ResourceCycle, RetainSource, Runner, TaskDescriptor,
};
use crate::status::IoDriverStatus;

/// The code offset of the board probe's body in its stand-in module.
const BODY: u32 = 0;
/// The code offset of the board probe's cold initialization, which does nothing.
const COLD_INIT: u32 = 16;
/// The code offset of the body that takes its button.
const TAKING_BODY: u32 = 32;

macro_rules! entry {
    ($name:ident, $body:expr) => {
        #[cfg(target_arch = "x86_64")]
        extern "sysv64" fn $name(cx: *mut Cx) -> u32 {
            run(cx, $body)
        }
        #[cfg(not(target_arch = "x86_64"))]
        extern "C" fn $name(cx: *mut Cx) -> u32 {
            run(cx, $body)
        }
    };
}

// The body of `Gpio`: `led := button`, then `depth_result` from `probe_depth`. `probe_depth` is
// bytes 0 and 1 of the globals; `button`, `led` and `depth_result` are bytes 0, 1 and 2 to 3 of the
// instance `Plant`.
entry!(probe_body, |cx, areas| {
    let globals: &[Cell<u8>; 8] = areas.view(cx, AREA_GLOBALS)?;
    let plant: &[Cell<u8>; 8] = areas.view(cx, AREA_INSTANCES)?;
    plant[1].set(plant[0].get());
    let depth = i16::from_le_bytes([globals[0].get(), globals[1].get()]);
    let result = if (2..=4).contains(&depth) { depth } else { 1 };
    let [low, high] = result.to_le_bytes();
    plant[2].set(low);
    plant[3].set(high);
    Ok(())
});

// `led := button; button := FALSE`, as a program takes a request once.
entry!(taking_body, |cx, areas| {
    let plant: &[Cell<u8>; 8] = areas.view(cx, AREA_INSTANCES)?;
    plant[1].set(plant[0].replace(0));
    Ok(())
});

entry!(nothing, |_, _| Ok(()));

/// The board probe's stand-in module: its body at [`BODY`] or [`TAKING_BODY`] and its cold
/// initialization at [`COLD_INIT`].
pub(crate) struct ProbeCode;

impl ModuleCode for ProbeCode {
    fn entry(&self, offset: u32) -> Option<Entry> {
        match offset {
            BODY => Some(Entry::from_fn(probe_body)),
            TAKING_BODY => Some(Entry::from_fn(taking_body)),
            COLD_INIT => Some(Entry::from_fn(nothing)),
            _ => None,
        }
    }
}

/// The type indices of the board probe's image.
const BOOL_TYPE: u32 = 0;
const INT_TYPE: u32 = 1;
const PROGRAM_TYPE: u32 = 2;

/// The board probe's image for this computer's CPU: the instance `Plant` of `Gpio` in the task
/// `Scan` of 10 ms at priority 0; the globals of 8 bytes, `probe_depth` starting at 1; the instance
/// area of 8 bytes; one byte of `%I` and one of `%Q`, with `Plant.button` bound to `%IX0.0` and
/// `Plant.led` to `%QX0.0`; the file `gpio.st` and no statement table.
pub(crate) fn board_probe_image() -> Vec<u8> {
    board_probe_with(BODY, None, None)
}

/// [`board_probe_image`] with the body at `body`, and with `Plant.button` and `Plant.led` at the
/// hierarchical addresses `button` and `led` when there are any.
fn board_probe_with(body: u32, button: Option<&str>, led: Option<&str>) -> Vec<u8> {
    let mut strings = StringPool::new();
    let scan = strings.add("Scan");
    let gpio = strings.add("Gpio");
    let label = strings.add("gpio.st");
    let mut writer = ImageWriter::new(
        Target::this_cpu().unwrap_or(Target::X86_64),
        u16::try_from(trust_plc_abi::INTERFACE_VERSION).expect("the interface version is a u16"),
    );
    board_probe_layout(&mut writer, body, scan, gpio);
    board_probe_symbols(&mut writer, &mut strings);
    // `Plant.button` (symbol 1) at `%IX0.0` and `Plant.led` (symbol 3) at `%QX0.0`.
    let mut bit = |symbol, area, hierarchical: Option<&str>| IoBindRecord {
        symbol,
        area,
        size: 0,
        byte: hierarchical.map_or(0, |address| strings.add(address)),
        bit: 0,
        kind: hierarchical.map_or(0, |_| BIND_HIERARCHICAL),
        flags: 0,
    };
    let bindings = [bit(1, 1, button), bit(3, 2, led)];
    writer.table(&bindings, &[]);
    writer.table::<StmtRecord>(&[], &[]);
    writer.table::<RetainRecord>(&[], &[]);
    writer.table(
        &[FileRecord {
            label,
            source_offset: NONE,
            source_length: 0,
        }],
        &[],
    );
    writer.section(
        SectionId::MemFig,
        MemoryFigure {
            areas: 18,
            stack: 64,
            bookkeeping: 24,
            total: 106,
            ..MemoryFigure::default()
        }
        .bytes()
        .to_vec(),
    );
    writer.section(SectionId::Strings, strings.into_bytes());
    writer.finish().expect("the board probe's image builds")
}

/// Writes the module of [`board_probe_image`] and its entry, area, task and type tables, with the
/// globals' starting memory: the task `scan` and the program type `gpio`.
fn board_probe_layout(writer: &mut ImageWriter, body: u32, scan: u32, gpio: u32) {
    writer.module(CodeImage {
        code: vec![0; 64],
        rodata: Vec::new(),
        rodata_distance: 64,
    });
    writer.table(
        &[
            EntryRecord {
                kind: EntryKind::ProgramBody as u32,
                index: 0,
                code_offset: body,
            },
            EntryRecord {
                kind: EntryKind::ColdInit as u32,
                index: 0,
                code_offset: COLD_INIT,
            },
        ],
        &[],
    );
    let area = |id: u8, length: u64, flags: u32| AreaRecord {
        id: u32::from(id),
        length,
        alignment: 8,
        flags,
        init_offset: 0,
    };
    writer.table(
        &[
            area(1, 1, 0),
            area(2, 1, 0),
            area(3, 0, 0),
            area(AREA_GLOBALS, 8, AREA_HAS_INIT),
            area(5, 0, 0),
            area(AREA_INSTANCES, 8, 0),
        ],
        &[],
    );
    // The globals' starting memory: `probe_depth` is INT#1.
    writer.section(SectionId::Init, vec![1, 0, 0, 0, 0, 0, 0, 0]);
    writer.table(
        &[TaskRecord {
            name: scan,
            interval_ns: 10_000_000,
            priority: 0,
            single: NONE,
            program_count: 1,
            program_first: 0,
            flags: 0,
        }],
        &0u32.to_le_bytes(),
    );
    writer.table(
        &[
            TypeRecord {
                kind: type_kind::BOOL,
                name: 0,
                size: 1,
                alignment: 1,
                detail: 0,
                count: 0,
            },
            TypeRecord {
                kind: type_kind::INT,
                name: 0,
                size: 2,
                alignment: 2,
                detail: 0,
                count: 0,
            },
            TypeRecord {
                kind: type_kind::PROGRAM,
                name: gpio,
                size: 8,
                alignment: 8,
                detail: 0,
                count: 0,
            },
        ],
        &[],
    );
}

/// Writes the symbol table of [`board_probe_image`].
fn board_probe_symbols(writer: &mut ImageWriter, strings: &mut StringPool) {
    // The symbols sorted by canonical name: the program root first, then its variables, then the
    // global. A variable's parent is the program root, symbol 0.
    let mut variable =
        |canonical: &str, display: &str, ty, area, flags, offset, size, parent| SymbolRecord {
            canonical: strings.add(canonical),
            display: strings.add(display),
            type_index: ty,
            area,
            flags,
            noinit: false,
            hidden: false,
            owner: 0,
            offset,
            size,
            parent,
            pou: NONE,
        };
    let symbols = [
        // The program root carries the instance's number, 0 (specification 44 §5.7).
        SymbolRecord {
            pou: 0,
            ..variable(
                "PLANT",
                "Plant",
                PROGRAM_TYPE,
                AREA_INSTANCES,
                SYMBOL_PROGRAM,
                0,
                8,
                NONE,
            )
        },
        variable(
            "PLANT.BUTTON",
            "Plant.button",
            BOOL_TYPE,
            AREA_INSTANCES,
            SYMBOL_DIRECT,
            0,
            1,
            0,
        ),
        variable(
            "PLANT.DEPTH_RESULT",
            "Plant.depth_result",
            INT_TYPE,
            AREA_INSTANCES,
            0,
            2,
            2,
            0,
        ),
        variable(
            "PLANT.LED",
            "Plant.led",
            BOOL_TYPE,
            AREA_INSTANCES,
            SYMBOL_DIRECT,
            1,
            1,
            0,
        ),
        variable(
            "PROBE_DEPTH",
            "probe_depth",
            INT_TYPE,
            AREA_GLOBALS,
            0,
            0,
            2,
            NONE,
        ),
    ];
    writer.table(&symbols, &[]);
}

/// The device the board probe is admitted on: this computer's CPU, room enough for its memory and
/// its stack, and the default statement budget (specification 44 NX-10).
fn probe_device() -> Device {
    Device {
        target: Target::this_cpu().unwrap_or(Target::X86_64),
        program_memory: 1 << 20,
        task_stack: 1 << 20,
        max_statements: 1_000_000,
        trusted_keys: &[],
        components: &trust_runtime_core::components::Component::ALL,
        wall_clock: true,
    }
}

/// A span of `value` milliseconds.
pub(crate) fn ms(value: u64) -> Duration {
    Duration::from_millis(value)
}

/// The monotonic clock. Only the test moves it, and a scan that the test makes take time.
#[derive(Clone, Default)]
pub(crate) struct TestClock(Rc<Cell<Duration>>);

impl TestClock {
    pub(crate) fn set(&self, now: Duration) {
        self.0.set(now);
    }

    pub(crate) fn advance(&self, by: Duration) {
        self.0.set(self.0.get().saturating_add(by));
    }
}

impl MonotonicClock for TestClock {
    fn now(&self) -> MonotonicInstant {
        MonotonicInstant::from_origin(self.0.get())
    }
}

/// One wait the loop asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct WaitCall {
    /// The deadline, as the time since the clock's origin.
    pub(crate) deadline: Duration,
    /// Whether a real wait would sleep: no wake since the token was read and the deadline still
    /// ahead.
    pub(crate) sleeps: bool,
}

/// The sleeps after which an advancing wait stops a loop that never ends a hold: no test sleeps so
/// often, so a loop that does waits for a release that never comes.
const MAX_SLEEPS: usize = 10_000;

#[derive(Default)]
struct WaitState {
    wakes: u32,
    calls: Vec<WaitCall>,
    failure: Option<PortError>,
    /// Whether a sleep lets time pass on the test clock, as a real wait does.
    advancing: bool,
    /// The sleeps of an advancing wait.
    sleeps: usize,
    /// What happens at a time on the clock, in the order given.
    scheduled: Vec<(Duration, Box<dyn FnOnce()>)>,
}

/// The loop's wait. By default it never blocks: it records the wait and whether a real one would
/// sleep. An advancing wait ([`TestWait::advance_time`]) lets the time of its sleep pass on the
/// clock and runs what the test scheduled for that time ([`TestWait::at`]), as a real wait would
/// sleep through it; a loop that holds a scan runs inside one call of `run_pass`, so the test
/// cannot move the clock between its passes.
#[derive(Clone)]
pub(crate) struct TestWait {
    state: Rc<RefCell<WaitState>>,
    clock: TestClock,
}

impl TestWait {
    pub(crate) fn new(clock: TestClock) -> Self {
        Self {
            state: Rc::new(RefCell::new(WaitState::default())),
            clock,
        }
    }

    /// A wake, as a link interrupt sends it.
    pub(crate) fn wake(&self) {
        let mut state = self.state.borrow_mut();
        state.wakes = state.wakes.wrapping_add(1);
    }

    /// The waits since the last call.
    pub(crate) fn take_calls(&self) -> Vec<WaitCall> {
        core::mem::take(&mut self.state.borrow_mut().calls)
    }

    /// The deadlines of the waits since the last call.
    pub(crate) fn take_deadlines(&self) -> Vec<Duration> {
        self.take_calls().iter().map(|call| call.deadline).collect()
    }

    /// The next wait fails with `error`.
    pub(crate) fn fail_next(&self, error: PortError) {
        self.state.borrow_mut().failure = Some(error);
    }

    /// From now on a sleep lets its time pass on the clock.
    pub(crate) fn advance_time(&self) {
        self.state.borrow_mut().advancing = true;
    }

    /// Runs `action` and wakes the wait when an advancing wait sleeps through `when` on the clock,
    /// as an interrupt that a host's request or a button raises would.
    pub(crate) fn at(&self, when: Duration, action: impl FnOnce() + 'static) {
        self.state
            .borrow_mut()
            .scheduled
            .push((when, Box::new(action)));
    }

    /// Lets time pass on the clock until the earlier of `deadline` and the next scheduled time that
    /// is not after it, runs what was scheduled up to then, and wakes the wait if anything ran.
    fn sleep_until(&self, deadline: Duration) {
        let (until, due) = {
            let mut state = self.state.borrow_mut();
            state.sleeps += 1;
            assert!(
                state.sleeps <= MAX_SLEEPS,
                "the loop slept {MAX_SLEEPS} times: it waits for a wake that never comes"
            );
            let next = state
                .scheduled
                .iter()
                .map(|(when, _)| *when)
                .filter(|when| *when <= deadline)
                .min();
            // Time never goes back: what was scheduled for a time that has passed runs now.
            let until = next
                .unwrap_or(deadline)
                .max(self.clock.now().since_origin());
            let (due, later): (Vec<_>, Vec<_>) = core::mem::take(&mut state.scheduled)
                .into_iter()
                .partition(|(when, _)| *when <= until);
            state.scheduled = later;
            (until, due)
        };
        self.clock.set(until);
        let ran = !due.is_empty();
        for (_, action) in due {
            action();
        }
        if ran {
            self.wake();
        }
    }
}

impl RunnerWait for TestWait {
    fn wake_token(&self) -> WakeToken {
        WakeToken::new(self.state.borrow().wakes)
    }

    fn wait_until(
        &mut self,
        deadline: MonotonicInstant,
        observed: WakeToken,
    ) -> Result<WakeReason, PortError> {
        let advancing = {
            let mut state = self.state.borrow_mut();
            if let Some(error) = state.failure.take() {
                return Err(error);
            }
            let woken = observed != WakeToken::new(state.wakes);
            let due = deadline <= self.clock.now();
            state.calls.push(WaitCall {
                deadline: deadline.since_origin(),
                sleeps: !woken && !due,
            });
            state.advancing && !woken && !due
        };
        if advancing {
            self.sleep_until(deadline.since_origin());
        }
        let woken = observed != WakeToken::new(self.state.borrow().wakes);
        Ok(if woken {
            WakeReason::Event
        } else {
            WakeReason::Deadline
        })
    }
}

#[derive(Default)]
struct LinkState {
    /// The frames the link has received or will receive, each with the time on the clock at which
    /// it reaches the loop, in the order they arrive.
    incoming: VecDeque<(Vec<u8>, PeerClass, Duration)>,
    replies: Vec<String>,
    /// How many times the loop has polled the link for a request.
    polls: u32,
}

/// The control link: the test queues request frames and takes the replies.
#[derive(Clone)]
pub(crate) struct TestLink {
    state: Rc<RefCell<LinkState>>,
    max_frame_len: usize,
    clock: TestClock,
}

impl TestLink {
    pub(crate) fn new(max_frame_len: usize, clock: TestClock) -> Self {
        Self {
            state: Rc::new(RefCell::new(LinkState::default())),
            max_frame_len,
            clock,
        }
    }

    /// Queues `request` from a local client, such as one on USB.
    pub(crate) fn send(&self, request: &serde_json::Value) {
        self.send_bytes(request.to_string().as_bytes(), PeerClass::Local);
    }

    /// Queues raw frame bytes from `peer`.
    pub(crate) fn send_bytes(&self, frame: &[u8], peer: PeerClass) {
        self.state
            .borrow_mut()
            .incoming
            .push_back((frame.to_vec(), peer, Duration::ZERO));
    }

    /// The replies since the last call, as JSON.
    pub(crate) fn take_replies(&self) -> Vec<serde_json::Value> {
        core::mem::take(&mut self.state.borrow_mut().replies)
            .iter()
            .map(|reply| serde_json::from_str(reply).expect("every reply is one JSON object"))
            .collect()
    }

    /// How many times the loop has polled the link for a request since the link was built.
    pub(crate) fn polls(&self) -> u32 {
        self.state.borrow().polls
    }
}

impl ControlLink for TestLink {
    fn max_frame_len(&self) -> usize {
        self.max_frame_len
    }

    fn poll_frame(&mut self, buffer: &mut [u8]) -> Option<LinkFrame> {
        let mut state = self.state.borrow_mut();
        state.polls += 1;
        let now = self.clock.now().since_origin();
        if state.incoming.front().is_none_or(|(_, _, at)| *at > now) {
            return None;
        }
        let (frame, peer, _) = state.incoming.pop_front()?;
        let Some(target) = buffer.get_mut(..frame.len()) else {
            return Some(LinkFrame::Oversized { peer });
        };
        target.copy_from_slice(&frame);
        Some(LinkFrame::Frame {
            len: frame.len(),
            peer,
        })
    }

    fn send_frame(&mut self, frame: &[u8]) -> Result<(), PortError> {
        assert!(
            frame.len() <= self.max_frame_len,
            "the loop never sends a frame longer than the link moves"
        );
        let reply = String::from_utf8(frame.to_vec()).expect("every reply is UTF-8");
        self.state.borrow_mut().replies.push(reply);
        Ok(())
    }
}

/// What the compiled cycle asked of the process I/O, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum IoStep {
    /// The inputs were read.
    ReadInputs,
    /// The publication drove this output image.
    WriteOutputs(Vec<u8>),
    /// A stop or a fault drove this output image.
    WriteSafeOutputs(Vec<u8>),
}

/// What the process I/O delivers and reports; the test sets it.
#[derive(Default)]
pub(crate) struct IoState {
    steps: Vec<IoStep>,
    /// The input image the reads deliver, from its first byte; empty leaves the image as it is.
    pub(crate) inputs: Vec<u8>,
    /// The next read fails with this error.
    pub(crate) read_error: Option<RuntimeError>,
    /// The next output write fails with this error.
    pub(crate) write_error: Option<RuntimeError>,
    /// The next safe-output write fails with this error.
    pub(crate) safe_error: Option<RuntimeError>,
    /// Time that every read takes on the test clock.
    pub(crate) read_time: Duration,
    /// The health the drivers report.
    pub(crate) health: Vec<IoDriverStatus>,
}

/// The process I/O of the board probe's input and output.
#[derive(Clone)]
pub(crate) struct TestIo {
    pub(crate) state: Rc<RefCell<IoState>>,
    clock: TestClock,
}

impl TestIo {
    pub(crate) fn new(clock: TestClock) -> Self {
        Self {
            state: Rc::new(RefCell::new(IoState::default())),
            clock,
        }
    }

    /// The steps since the last call.
    pub(crate) fn take_steps(&self) -> Vec<IoStep> {
        core::mem::take(&mut self.state.borrow_mut().steps)
    }
}

impl ProcessIo for TestIo {
    fn read_inputs(&mut self, image: &mut [u8]) -> Result<(), RuntimeError> {
        let mut state = self.state.borrow_mut();
        state.steps.push(IoStep::ReadInputs);
        self.clock.advance(state.read_time);
        if let Some(error) = state.read_error.take() {
            return Err(error);
        }
        for (byte, value) in image.iter_mut().zip(&state.inputs) {
            *byte = *value;
        }
        Ok(())
    }

    fn write_outputs(&mut self, image: &[u8], _: &InTime<'_>) -> Result<(), RuntimeError> {
        let mut state = self.state.borrow_mut();
        state.steps.push(IoStep::WriteOutputs(image.to_vec()));
        state.write_error.take().map_or(Ok(()), Err)
    }

    fn write_safe_outputs(&mut self, image: &[u8]) -> Result<(), RuntimeError> {
        let mut state = self.state.borrow_mut();
        state.steps.push(IoStep::WriteSafeOutputs(image.to_vec()));
        state.safe_error.take().map_or(Ok(()), Err)
    }

    fn driver_health(&self) -> Vec<IoDriverStatus> {
        self.state.borrow().health.clone()
    }
}

/// What the loop asked of the installed program, in order. Times are logical times.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CycleCall {
    Scan {
        now: Duration,
        /// The deadline, as the time since the monotonic clock's origin.
        deadline: Option<Duration>,
    },
    Latch(String),
    SafeOutputs,
    SaveRetain,
    Restart {
        mode: RestartMode,
        source: RetainSource,
    },
    TaskTiming(Duration),
    /// The scheduler's copies a `config.set` changed, taken at a boundary.
    Policies(crate::resource::commands::SchedulerPolicies),
    /// The exit before another program replaces this one (specification 44 §6.7).
    Leave,
    /// A tool's method call between scans (`method.call`), at its logical time.
    Method {
        instance: String,
        interface: String,
        method: String,
        now: Duration,
    },
}

/// The settings and failures a test gives the program, and what the loop asked of it. The
/// settings are those of the program's start.
pub(crate) struct CycleScript {
    pub(crate) calls: Vec<CycleCall>,
    pub(crate) cycle_interval: value::Duration,
    /// The next scans fail with these errors without running.
    pub(crate) failing_scans: VecDeque<RuntimeError>,
    /// Time that passes before a scan's work starts, so the program can miss its deadline.
    pub(crate) stall: Duration,
    /// Time that beginning the tasks' timing takes, as a part of a start.
    pub(crate) timing_reset_time: Duration,
    /// Time a debugger hold takes after a scan's work, inside the scan: it passes on the clock
    /// and is held time, which is no active time (specification 11 §6.6).
    pub(crate) held: Duration,
    /// Time that passes after a scan's work and its hold, inside the scan.
    pub(crate) scan_time: Duration,
    /// The next restarts fail with these errors and change nothing.
    pub(crate) failing_restarts: VecDeque<RuntimeError>,
    /// The logical time that each restart was given.
    pub(crate) restarted_at: Vec<Duration>,
    /// The next exit fails with this error.
    pub(crate) failing_leave: Option<RuntimeError>,
    pub(crate) safe_outputs_error: Option<RuntimeError>,
    pub(crate) retain_error: Option<RuntimeError>,
    /// Retained-value events the next successful restart reports.
    pub(crate) restart_events: Vec<RetainApplyEvent>,
    pub(crate) watchdog: WatchdogPolicy,
    /// `runtime.watchdog.hang_action` of the program.
    pub(crate) hang_action: trust_runtime_core::deployment::HangAction,
    pub(crate) fault_policy: FaultPolicy,
    /// The safe value of each output, as `[[io.safe_state]]` gives it.
    pub(crate) safe_outputs: Vec<(IoAddress, Value)>,
    /// The answers of the next method calls, in place of the program's own; a call without one is
    /// the kernel's.
    pub(crate) method_answers: VecDeque<Result<Value, MethodCallError>>,
    /// The wall clock's readings each of the next method calls makes, reported to the store of a
    /// cycle trace's readings as the C6's calendar reports each one (specification 48 RU-59).
    pub(crate) method_readings: VecDeque<Vec<i64>>,
    /// The memory figure the cycle reports (specification 44 §10.4), none unless a test gives one.
    pub(crate) program_memory: Option<crate::metrics::ProgramMemory>,
}

impl Default for CycleScript {
    fn default() -> Self {
        Self {
            calls: Vec::new(),
            cycle_interval: value::Duration::from_millis(10),
            failing_scans: VecDeque::new(),
            stall: Duration::ZERO,
            timing_reset_time: Duration::ZERO,
            held: Duration::ZERO,
            scan_time: Duration::ZERO,
            failing_restarts: VecDeque::new(),
            restarted_at: Vec::new(),
            failing_leave: None,
            safe_outputs_error: None,
            retain_error: None,
            restart_events: Vec::new(),
            watchdog: WatchdogPolicy::default(),
            hang_action: trust_runtime_core::deployment::HangAction::Fault,
            fault_policy: FaultPolicy::Halt,
            safe_outputs: Vec::new(),
            method_answers: VecDeque::new(),
            method_readings: VecDeque::new(),
            program_memory: None,
        }
    }
}

/// The board probe on the compiled cycle, behind the cycle port: it records what the loop asks and
/// injects the script's failures in front of the cycle.
pub(crate) struct ScriptedCycle<'a> {
    cycle: CompiledCycle<'a, TestClock, TestIo, ProbeCode>,
    clock: TestClock,
    script: Rc<RefCell<CycleScript>>,
    /// The loop's pass for a held scan, which the loop gave the cycle: kept to prove, at every
    /// scan, that the loop calls the cycle with no cell of its own borrowed.
    hold: Option<HoldHandle>,
    /// The holds the script made, beside the compiled cycle's own.
    held: TimeSpan,
}

/// The span of a logical time, for the calls the test compares.
fn since_start(time: value::Duration) -> Duration {
    Duration::from_nanos(u64::try_from(time.as_nanos()).expect("test times are not negative"))
}

impl ResourceCycle for ScriptedCycle<'_> {
    fn tasks(&self) -> Vec<TaskDescriptor> {
        self.cycle.tasks()
    }

    fn program_memory(&self) -> Option<crate::metrics::ProgramMemory> {
        self.script.borrow().program_memory
    }

    fn programs(&self) -> Vec<SmolStr> {
        self.cycle.programs()
    }

    fn cycle_interval(&self) -> value::Duration {
        self.cycle.cycle_interval()
    }

    fn watchdog(&self) -> WatchdogPolicy {
        self.cycle.watchdog()
    }

    fn fault_policy(&self) -> FaultPolicy {
        self.cycle.fault_policy()
    }

    fn hang_action(&self) -> trust_runtime_core::deployment::HangAction {
        self.cycle.hang_action()
    }

    fn apply_policies(&mut self, policies: crate::resource::commands::SchedulerPolicies) {
        self.script
            .borrow_mut()
            .calls
            .push(CycleCall::Policies(policies));
        self.cycle.apply_policies(policies);
    }

    fn held_time(&self) -> TimeSpan {
        self.cycle.held_time().saturating_add(self.held)
    }

    fn allocator_operations(&self) -> Option<u32> {
        self.cycle.allocator_operations()
    }

    fn last_scan_allocations(&self) -> Option<u64> {
        self.cycle.last_scan_allocations()
    }

    fn run_scan(
        &mut self,
        now: value::Duration,
        deadline: Option<MonotonicInstant>,
        observer: &mut dyn CycleHooks,
    ) -> Result<(), RuntimeError> {
        if let Some(hold) = &self.hold {
            assert!(
                hold.cells_free(),
                "a cell of the loop is borrowed when the loop runs a scan"
            );
        }
        let (stall, held, scan_time) = {
            let mut script = self.script.borrow_mut();
            script.calls.push(CycleCall::Scan {
                now: since_start(now),
                deadline: deadline.map(MonotonicInstant::since_origin),
            });
            if let Some(error) = script.failing_scans.pop_front() {
                return Err(error);
            }
            (script.stall, script.held, script.scan_time)
        };
        self.clock.advance(stall);
        let result = self.cycle.run_scan(now, deadline, observer);
        self.clock.advance(held);
        self.held = self.held.saturating_add(TimeSpan::new(held));
        self.clock.advance(scan_time);
        if let Some(hold) = &self.hold {
            assert!(
                hold.cells_free(),
                "a cell of the loop is borrowed when a scan returns to the loop"
            );
        }
        result
    }

    fn latch_fault(&mut self, fault: RuntimeError) {
        self.script
            .borrow_mut()
            .calls
            .push(CycleCall::Latch(fault.to_string()));
        self.cycle.latch_fault(fault);
    }

    fn apply_safe_outputs(
        &mut self,
    ) -> Result<
        Vec<(
            trust_runtime_core::io_address::IoAddress,
            trust_runtime_core::value::Value,
        )>,
        RuntimeError,
    > {
        let injected = {
            let mut script = self.script.borrow_mut();
            script.calls.push(CycleCall::SafeOutputs);
            script.safe_outputs_error.clone()
        };
        match injected {
            Some(error) => Err(error),
            None => self.cycle.apply_safe_outputs(),
        }
    }

    fn scan_images(&self) -> Option<&trust_runtime_core::io_image::FlatImages> {
        self.cycle.scan_images()
    }

    fn save_retain(&mut self) -> Result<(), RuntimeError> {
        let injected = {
            let mut script = self.script.borrow_mut();
            script.calls.push(CycleCall::SaveRetain);
            script.retain_error.clone()
        };
        match injected {
            Some(error) => Err(error),
            None => self.cycle.save_retain(),
        }
    }

    fn leave(&mut self) -> Result<(), RuntimeError> {
        let mut script = self.script.borrow_mut();
        script.calls.push(CycleCall::Leave);
        if let Some(error) = script.failing_leave.take() {
            return Err(error);
        }
        self.cycle.leave()
    }

    fn restart(
        &mut self,
        mode: RestartMode,
        source: RetainSource,
        at: value::Duration,
    ) -> Result<Vec<RetainApplyEvent>, RuntimeError> {
        let mut script = self.script.borrow_mut();
        script.calls.push(CycleCall::Restart { mode, source });
        script.restarted_at.push(since_start(at));
        if let Some(error) = script.failing_restarts.pop_front() {
            return Err(error);
        }
        let mut events = self.cycle.restart(mode, source, at)?;
        events.append(&mut script.restart_events);
        Ok(events)
    }

    fn reset_task_timing(&mut self, now: value::Duration) {
        let mut script = self.script.borrow_mut();
        script.calls.push(CycleCall::TaskTiming(since_start(now)));
        self.clock.advance(script.timing_reset_time);
        self.cycle.reset_task_timing(now);
    }

    fn step(
        &mut self,
        request: &StepRequest,
        restart_at: value::Duration,
        deadline: Option<MonotonicInstant>,
    ) -> Result<StepOutcome, StepRefusal> {
        self.cycle.step(request, restart_at, deadline)
    }

    fn call_method(
        &mut self,
        call: &MethodCall,
        now: value::Duration,
    ) -> Result<Value, MethodCallError> {
        let (answer, readings) = {
            let mut script = self.script.borrow_mut();
            script.calls.push(CycleCall::Method {
                instance: call.instance.to_string(),
                interface: call.interface.to_string(),
                method: call.method.to_string(),
                now: since_start(now),
            });
            (
                script.method_answers.pop_front(),
                script.method_readings.pop_front(),
            )
        };
        for reading in readings.into_iter().flatten() {
            trust_runtime_core::trace::readings::record(reading);
        }
        answer.unwrap_or_else(|| self.cycle.call_method(call, now))
    }

    fn generation(&self) -> Generation {
        self.cycle.generation()
    }

    fn io_drivers(&self) -> Vec<IoDriverStatus> {
        self.cycle.io_drivers()
    }

    fn attach_hold(&mut self, hold: HoldHandle) {
        self.hold = Some(hold.clone());
        self.cycle.attach_hold(hold);
    }

    fn compiled_view(&self) -> Option<CompiledView<'_>> {
        self.cycle.compiled_view()
    }

    fn variables_memory(&self) -> Option<&dyn trust_runtime_core::native::memory::ProgramMemory> {
        self.cycle.variables_memory()
    }

    fn display_path(&self, path: &str) -> Option<alloc::string::String> {
        self.cycle.display_path(path)
    }

    fn raised_fault(&self) -> RaisedFault {
        self.cycle.raised_fault()
    }
}

/// The loop under test.
pub(crate) type TestRunner<'a> =
    Runner<TestLink, TestWait, ScriptedCycle<'a>, TestPlatform, TestClock>;

/// One loop's ports: the test drives the clock, the link, the wait and the process I/O, and
/// scripts the program.
pub(crate) struct Fixture {
    pub(crate) clock: TestClock,
    pub(crate) wait: TestWait,
    pub(crate) link: TestLink,
    pub(crate) io: TestIo,
    pub(crate) script: Rc<RefCell<CycleScript>>,
    /// The Live Values the runner applies and the platform answers from.
    pub(crate) live: DeviceLiveValues,
    /// The board probe's image, which lives for the rest of the test run, as a chip keeps its
    /// program where it lies.
    image: &'static [u8],
}

impl Fixture {
    /// The board probe, admitted as a chip admits it, at time zero; the link moves frames of up
    /// to 4,096 bytes.
    pub(crate) fn board_probe() -> Self {
        Self::with_frames_of(4_096)
    }

    /// The board probe with `Plant.led` at the hierarchical address `address`.
    pub(crate) fn with_the_led_at(address: &str) -> Self {
        Self::of(board_probe_with(BODY, None, Some(address)), 4_096)
    }

    /// The board probe with `Plant.button` at the hierarchical address `address`, whose program clears the
    /// button once it has read it.
    pub(crate) fn with_a_taken_button_at(address: &str) -> Self {
        Self::of(board_probe_with(TAKING_BODY, Some(address), None), 4_096)
    }

    /// The board probe on a link that moves frames of up to `max_frame_len` bytes.
    pub(crate) fn with_frames_of(max_frame_len: usize) -> Self {
        Self::of(board_probe_image(), max_frame_len)
    }

    fn of(image: Vec<u8>, max_frame_len: usize) -> Self {
        let clock = TestClock::default();
        let image: &'static [u8] = Box::leak(image.into_boxed_slice());
        let admitted = admit(image, &probe_device()).expect("the board probe is admitted");
        let (bindings, names) = io_bindings(&admitted).expect("the board probe's bindings read");
        let live = DeviceLiveValues::for_compiled(bindings, names)
            .expect("the board probe's Live Values bind");
        Self {
            wait: TestWait::new(clock.clone()),
            link: TestLink::new(max_frame_len, clock.clone()),
            io: TestIo::new(clock.clone()),
            script: Rc::new(RefCell::new(CycleScript::default())),
            live,
            image,
            clock,
        }
    }

    /// A loop that has just started the program, with the test platform; what the loop asked of
    /// the program at power-on is taken already.
    pub(crate) fn runner(&self) -> TestRunner<'_> {
        self.runner_with(TestPlatform::default())
    }

    /// A loop that has just started the program, with `platform`; what the loop asked of the
    /// program at power-on is taken already.
    pub(crate) fn runner_with(&self, platform: TestPlatform) -> TestRunner<'_> {
        let runner = self.power_on(platform);
        let _ = self.take_calls();
        runner
    }

    /// A loop that has just started the program with `link` in place of the test link, with the
    /// test platform; what the loop asked of the program at power-on is taken already.
    ///
    /// A test that drives the link itself, for example one whose reply the loop must finish,
    /// builds its loop with this.
    pub(crate) fn runner_with_link<L>(
        &self,
        link: L,
    ) -> Runner<L, TestWait, ScriptedCycle<'_>, TestPlatform, TestClock>
    where
        L: ControlLink + 'static,
    {
        let runner =
            self.start_with_link(link, TestPlatform::default(), EVENT_STORE_CAPACITY, false);
        let _ = self.take_calls();
        runner
    }

    /// A loop that has just started the program with `link` and `platform`, for a test that drives the
    /// link and reads the platform's counters; what the loop asked of the program at power-on is taken
    /// already.
    pub(crate) fn runner_with_link_and_platform<L>(
        &self,
        link: L,
        platform: TestPlatform,
    ) -> Runner<L, TestWait, ScriptedCycle<'_>, TestPlatform, TestClock>
    where
        L: ControlLink + 'static,
    {
        let runner = self.start_with_link(link, platform, EVENT_STORE_CAPACITY, false);
        let _ = self.take_calls();
        runner
    }

    /// A loop that has just started the program with an event store of `event_capacity`, with the
    /// test platform; what the loop asked of the program at power-on is taken already.
    pub(crate) fn runner_with_capacity(&self, event_capacity: usize) -> TestRunner<'_> {
        let runner = self.power_on_with_capacity(TestPlatform::default(), event_capacity);
        let _ = self.take_calls();
        runner
    }

    /// The program started on the compiled cycle with the script's settings, as the composition
    /// starts it at power-on, and the loop built at the clock's current time, with the computer's
    /// default event store.
    pub(crate) fn power_on(&self, platform: TestPlatform) -> TestRunner<'_> {
        self.power_on_with_capacity(platform, EVENT_STORE_CAPACITY)
    }

    /// The program started on the compiled cycle with the script's settings, as the composition
    /// starts it at power-on, and the loop built at the clock's current time with an event store
    /// of `event_capacity`.
    pub(crate) fn power_on_with_capacity(
        &self,
        platform: TestPlatform,
        event_capacity: usize,
    ) -> TestRunner<'_> {
        self.start_with_link(self.link.clone(), platform, event_capacity, false)
    }

    /// The program started on the compiled cycle and then restarted warm, as the composition
    /// starts a program that keeps retained values, and the loop built at the clock's current time
    /// with the test platform. The restart installed the next generation of the program's state
    /// before the loop was built; what the loop asked of the program at power-on is taken already.
    pub(crate) fn power_on_restarted_warm(&self) -> TestRunner<'_> {
        let runner = self.start_with_link(
            self.link.clone(),
            TestPlatform::default(),
            EVENT_STORE_CAPACITY,
            true,
        );
        let _ = self.take_calls();
        runner
    }

    /// The program started on the compiled cycle with the script's settings, as the composition
    /// starts it at power-on, and the loop built over `link` at the clock's current time with an
    /// event store of `event_capacity`. `restarted_warm` restarts the program warm
    /// before the loop is built, as the composition does for a program that keeps retained values.
    fn start_with_link<L>(
        &self,
        link: L,
        mut platform: TestPlatform,
        event_capacity: usize,
        restarted_warm: bool,
    ) -> Runner<L, TestWait, ScriptedCycle<'_>, TestPlatform, TestClock>
    where
        L: ControlLink + 'static,
    {
        // The runner applies the Live Values of the program's bindings, so the platform answers the
        // control requests from the same queues and snapshot.
        platform.live_values = self.live.clone();
        platform.clock = Some(self.clock.clone());
        let settings = {
            let script = self.script.borrow();
            CycleSettings {
                cycle_interval: script.cycle_interval,
                watchdog: script.watchdog,
                hang_action: script.hang_action,
                fault_policy: script.fault_policy,
                safe_outputs: script.safe_outputs.clone(),
            }
        };
        let device = probe_device();
        let admitted = admit(self.image, &device).expect("the board probe is admitted");
        let program = NativeProgram::new(admitted, ProbeCode, &device, &KERNEL_FUNCTIONS)
            .expect("the board probe is built");
        let mut cycle =
            CompiledCycle::start(program, self.io.clone(), settings, self.clock.clone())
                .expect("the board probe starts");
        if restarted_warm {
            cycle
                .restart(
                    RestartMode::Warm,
                    RetainSource::Checkpoint,
                    value::Duration::ZERO,
                )
                .expect("the board probe restarts warm");
        }
        let cycle = ScriptedCycle {
            cycle,
            clock: self.clock.clone(),
            script: Rc::clone(&self.script),
            hold: None,
            held: TimeSpan::ZERO,
        };
        Runner::new(
            link,
            self.wait.clone(),
            cycle,
            platform,
            self.clock.clone(),
            event_capacity,
        )
    }

    /// A loop of a device without an installed program, for `reason`, with the test platform and
    /// the computer's default event store.
    pub(crate) fn without_program(&self, reason: &'static str) -> TestRunner<'_> {
        Runner::stopped(
            self.link.clone(),
            self.wait.clone(),
            TestPlatform::default(),
            self.clock.clone(),
            SmolStr::new_static(reason),
            EVENT_STORE_CAPACITY,
        )
    }

    /// A loop built Stopped on `platform` before its boot loads a program, as a device builds it, with
    /// `reason` until the boot.
    pub(crate) fn stopped_on(
        &self,
        platform: TestPlatform,
        reason: &'static str,
    ) -> TestRunner<'_> {
        Runner::stopped(
            self.link.clone(),
            self.wait.clone(),
            platform,
            self.clock.clone(),
            SmolStr::new_static(reason),
            EVENT_STORE_CAPACITY,
        )
    }

    /// Moves the clock to `at` milliseconds and runs one pass.
    pub(crate) fn pass_at(&self, runner: &mut TestRunner<'_>, at: u64) {
        self.clock.set(ms(at));
        runner.run_pass().expect("the test wait does not fail");
    }

    /// Sends `request` at the current time, runs one pass and returns the reply.
    pub(crate) fn call(
        &self,
        runner: &mut TestRunner<'_>,
        request: &serde_json::Value,
    ) -> serde_json::Value {
        self.link.send(request);
        runner.run_pass().expect("the test wait does not fail");
        let mut replies = self.link.take_replies();
        assert_eq!(replies.len(), 1, "one reply to {request}: {replies:?}");
        replies.remove(0)
    }

    /// Sends `request` at `at` milliseconds, runs one pass and returns the reply.
    pub(crate) fn call_at(
        &self,
        runner: &mut TestRunner<'_>,
        at: u64,
        request: &serde_json::Value,
    ) -> serde_json::Value {
        self.clock.set(ms(at));
        self.call(runner, request)
    }

    /// What the loop asked of the program since the last call.
    pub(crate) fn take_calls(&self) -> Vec<CycleCall> {
        core::mem::take(&mut self.script.borrow_mut().calls)
    }

    /// The logical times of the scans the loop ran since the last call, in milliseconds.
    pub(crate) fn take_scan_times(&self) -> Vec<u128> {
        self.take_calls()
            .into_iter()
            .filter_map(|call| match call {
                CycleCall::Scan { now, .. } => Some(now.as_millis()),
                _ => None,
            })
            .collect()
    }
}
