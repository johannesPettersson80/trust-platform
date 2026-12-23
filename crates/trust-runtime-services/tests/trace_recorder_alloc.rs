//! A cycle trace's recording allocates nothing in a scan (specification 48 RU-59, "Memory";
//! specification 34 MEM-09): it reserves its memory when it is armed, and every cycle's start state,
//! changes, activations, readings and images go into that memory.
#![allow(
    unsafe_code,
    reason = "the counting allocator is this test's meter, which must implement the unsafe GlobalAlloc trait"
)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use smol_str::SmolStr;
use trust_runtime_core::error::RuntimeError;
use trust_runtime_core::io_address::IoAddress;
use trust_runtime_core::native::image::Image;
use trust_runtime_core::native::reflect::Located;
use trust_runtime_core::native::variables::CompiledVariables;
use trust_runtime_core::trace::{ChangeRef, ChangeSource, IoArea};
use trust_runtime_core::value::{Duration, Value};
use trust_runtime_services::trace::{Budget, FlightCycle, FlightRecorder, Goal, Recorder, Sizes};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Calls {
    alloc: u32,
    realloc: u32,
    dealloc: u32,
}

impl Calls {
    const ZERO: Self = Self {
        alloc: 0,
        realloc: 0,
        dealloc: 0,
    };
}

thread_local! {
    static ARMED: Cell<bool> = const { Cell::new(false) };
    static COUNTED: Cell<Calls> = const { Cell::new(Calls::ZERO) };
}

/// Count one call on this thread while it is armed. Only const-initialized `Cell`s are touched,
/// so counting never allocates, blocks or unwinds.
fn record(call: fn(&mut Calls)) {
    let _ = ARMED.try_with(|armed| {
        if armed.get() {
            let _ = COUNTED.try_with(|counted| {
                let mut calls = counted.get();
                call(&mut calls);
                counted.set(calls);
            });
        }
    });
}

struct CountingAllocator;

// SAFETY: every operation forwards the caller's unchanged layout, pointer and new size to
// `System`; the counting touches only const-initialized thread-local `Cell`s.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record(|calls| calls.alloc = calls.alloc.saturating_add(1));
        // SAFETY: the caller supplies a valid allocation layout.
        unsafe { System.alloc(layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        record(|calls| calls.realloc = calls.realloc.saturating_add(1));
        // SAFETY: `System` returned `pointer` for `layout`; `size` is the caller's new size.
        unsafe { System.realloc(pointer, layout, size) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        record(|calls| calls.dealloc = calls.dealloc.saturating_add(1));
        // SAFETY: `pointer` and `layout` are the pair `System` returned.
        unsafe { System.dealloc(pointer, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

/// Counting on this thread from creation until drop, starting from zero.
struct Armed;

impl Armed {
    fn new() -> Self {
        COUNTED.with(|counted| counted.set(Calls::ZERO));
        ARMED.with(|armed| armed.set(true));
        Self
    }
}

impl Drop for Armed {
    fn drop(&mut self) {
        ARMED.with(|armed| armed.set(false));
    }
}

/// A program that gives, by name only, the bytes of the INT `Main.x`: 42.
struct Program;

impl CompiledVariables for Program {
    fn read_named(&self, name: &str) -> Result<Value, RuntimeError> {
        Err(RuntimeError::UndefinedVariable(name.into()))
    }

    fn read_named_bytes(
        &self,
        _name: &str,
        out: &mut [u8],
    ) -> Result<(usize, SmolStr), RuntimeError> {
        out[..2].copy_from_slice(&[0x2A, 0]);
        Ok((2, SmolStr::new_static("INT")))
    }

    fn write_named(&mut self, name: &str, _value: &Value) -> Result<(), RuntimeError> {
        Err(RuntimeError::UndefinedVariable(name.into()))
    }

    fn write_retained(&mut self, label: &str, _value: &Value) -> Result<(), RuntimeError> {
        Err(RuntimeError::UndefinedVariable(label.into()))
    }

    fn write_member(
        &mut self,
        _instance: u32,
        member: &str,
        _value: &Value,
    ) -> Result<(), RuntimeError> {
        Err(RuntimeError::UndefinedVariable(member.into()))
    }

    fn write_image(&mut self, _address: &IoAddress, _value: Value) -> Result<(), RuntimeError> {
        Err(RuntimeError::InvalidExecutionState)
    }

    fn program_image(&self) -> Image<'_> {
        unreachable!("the stand-in holds its variables by name, without a program image")
    }

    fn read_located(&self, _at: &Located) -> Result<Value, RuntimeError> {
        Err(RuntimeError::InvalidExecutionState)
    }

    fn write_located(&mut self, _at: &Located, _value: &Value) -> Result<(), RuntimeError> {
        Err(RuntimeError::InvalidExecutionState)
    }
}

#[test]
fn recording_cycles_allocates_nothing() {
    // Catches any growth of a reserved buffer in a scan: three cycles with the start state, a force,
    // variable and address writes, a write read back from the program, a method call,
    // activations, readings and both images.
    let sizes = Sizes {
        areas: [2, 4, 8, 16, 8, 32],
        tasks: 2,
        cycle_interval: Duration::from_millis(10),
        task_interval: None,
    };
    let mut recorder = Recorder::arm(Goal::Cycles(3), sizes, Budget::COMPUTER).expect("armed");
    let inputs = [1_u8, 0];
    let outputs = [0_u8, 0, 0x2A, 0];
    let meter = Armed::new();
    for cycle in 0..3_i64 {
        let now = Duration::from_millis(10 * cycle);
        if recorder.begin_cycle(now, 0) == trust_runtime_services::trace::Begin::First {
            for id in 1..=6 {
                if let Some(area) = recorder.start_area(id) {
                    area.fill(id);
                }
            }
            recorder.start_force(
                ChangeSource::ControlLink,
                &ChangeRef::VariableForce {
                    path: "Main.limit",
                    type_name: "REAL",
                    value: &[0, 0, 0xAC, 0x41],
                },
            );
        }
        recorder.change(
            ChangeSource::Screen,
            &ChangeRef::VariableWrite {
                path: "Main.x",
                type_name: "INT",
                value: &[0x2A, 0],
            },
        );
        recorder.change(
            ChangeSource::Mesh,
            &ChangeRef::AddressWrite {
                area: IoArea::Memory,
                bit: Some(3),
                offset: 1,
                further: &[],
                bytes: &[1],
            },
        );
        recorder.change(
            ChangeSource::ControlStudio,
            &ChangeRef::MethodCall {
                instance: "Main.Heating",
                interface: "Plant.ISequence",
                method: "Start",
                inputs: &[("Setpoint", "21.5")],
                readings: &[1_795_000_000_000],
            },
        );
        recorder.written(ChangeSource::ControlLink, "Main.x", &Program);
        recorder.activation(0, now.as_nanos());
        recorder.activation(1, now.as_nanos());
        recorder.wall_clock(1_795_000_000_000 + cycle);
        recorder.inputs(&inputs);
        recorder.outputs(&outputs);
        recorder.end_cycle(None);
    }
    let calls = COUNTED.with(Cell::get);
    drop(meter);
    assert_eq!(calls, Calls::ZERO);
    assert_eq!(recorder.cycles(), 3);
}

#[test]
fn the_flight_recorder_hands_over_between_its_recordings_allocating_nothing() {
    // RU-59, "The flight recorder"; MEM-09: the flight recorder reserves both recordings when it is
    // armed, and a hand-over empties the full one in place. Catches a hand-over that frees or grows
    // a buffer: seven cycles of a flight recorder of two, three hand-overs, each new recording's
    // start state given at once, a write between the cycles and one in each cycle.
    let sizes = Sizes {
        areas: [2, 4, 8, 16, 8, 32],
        tasks: 2,
        cycle_interval: Duration::from_millis(10),
        task_interval: None,
    };
    let mut flight = FlightRecorder::arm(2, sizes, Budget::COMPUTER).expect("armed");
    let write = ChangeRef::VariableWrite {
        path: "Main.x",
        type_name: "INT",
        value: &[0x2A, 0],
    };
    let meter = Armed::new();
    let mut hand_overs = 0;
    for cycle in 0..7_i64 {
        let now = Duration::from_millis(10 * cycle);
        let recorder = flight.recorder();
        if recorder.begin_cycle(now, 0) == trust_runtime_services::trace::Begin::First {
            for id in 1..=6 {
                if let Some(area) = recorder.start_area(id) {
                    area.fill(id);
                }
            }
        }
        recorder.change(ChangeSource::Screen, &write);
        recorder.activation(0, now.as_nanos());
        recorder.wall_clock(1_795_000_000_000 + cycle);
        recorder.inputs(&[1, 0]);
        recorder.outputs(&[0, 0, 0x2A, 0]);
        if flight.end_cycle(None) == FlightCycle::StartDue {
            hand_overs += 1;
            let next = flight.recorder();
            for id in 1..=6 {
                if let Some(area) = next.start_area(id) {
                    area.fill(id);
                }
            }
            next.start_force(
                ChangeSource::ControlLink,
                &ChangeRef::VariableForce {
                    path: "Main.limit",
                    type_name: "REAL",
                    value: &[0, 0, 0xAC, 0x41],
                },
            );
            next.change(ChangeSource::Mesh, &write);
        }
    }
    let calls = COUNTED.with(Cell::get);
    drop(meter);
    assert_eq!(calls, Calls::ZERO);
    assert_eq!(hand_overs, 3);
}

extern crate alloc;

/// The program with library code of the cycle's tests.
#[path = "../src/tests/library_program.rs"]
mod library_program;

/// The observer of a cycle that a trace records.
struct Recording(Recorder);

impl trust_runtime_core::cycle::CycleHooks for Recording {
    fn records_changes(&self) -> bool {
        true
    }

    fn on_library_change(&mut self, change: &ChangeRef<'_>) {
        self.0.change(ChangeSource::Link, change);
    }
}

/// Specification 48 RU-59, "Memory", with specification 44 NX-26: a recording's writes allocate nothing in
/// a scan, and the exchange of library code whose changes it records allocates nothing either
/// (specification 34 MEM-09). Two cycles' exchange points, each with a member written and part of the
/// array that a reference names, which are named by their paths. Catches a change or a name that is
/// built in new memory.
#[test]
fn a_recorded_exchange_of_library_code_allocates_nothing() {
    let bytes = library_program::image();
    let mut program = library_program::program(&bytes, &trust_plc_abi::kernel::WITHOUT_DEBUGGER);
    program
        .cold_start(Duration::ZERO)
        .expect("the program starts");
    let sizes = Sizes {
        areas: [1, 1, 0, 0, 0, 56],
        tasks: 1,
        cycle_interval: Duration::from_millis(10),
        task_interval: None,
    };
    let recorder = Recorder::arm(Goal::Cycles(2), sizes, Budget::COMPUTER).expect("armed");
    let mut recording = Recording(recorder);
    let mut library = program.take_library();

    let meter = Armed::new();
    let mut results = [Ok(()), Ok(())];
    for (cycle, result) in (0..).zip(&mut results) {
        let now = Duration::from_millis(10 * cycle);
        recording.0.begin_cycle(now, 0);
        *result = library.exchange_point(&mut program, now.as_nanos(), now, &mut recording);
        recording.0.end_cycle(None);
    }
    let calls = COUNTED.with(Cell::get);
    drop(meter);

    assert_eq!(calls, Calls::ZERO);
    assert_eq!(results, [Ok(()), Ok(())]);
    assert_eq!(recording.0.cycles(), 2);
    let received = program.read_named("Main.Client.Received");
    assert_eq!(received, Ok(Value::USInt(2)));
}
