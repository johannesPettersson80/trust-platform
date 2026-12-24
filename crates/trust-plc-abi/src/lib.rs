//! The kernel interface of truST's compiled programs (specification 44 §8.2).
//!
//! A program is compiled on the engineering computer into a native module, which the kernel of
//! every device runs. This crate is what the two share: the context the kernel fills before it calls
//! an entry point ([`Cx`]), the memory areas a program reads and writes ([`Area`]), the faults a
//! program ends a scan with ([`FaultCode`]), the layout of a reference ([`RefValue`]) and of a
//! string ([`Str`], [`WStr`]), and the functions a scan may call in the kernel ([`KernelApi`]). Its
//! [`library`] module is the interface of library code, the code of the block families that a
//! program instantiates (specification 44 §8.11).
//!
//! The crate is compiled into every module (the [`module`] side) and into every kernel (the
//! [`kernel`] side). It is the only crate of a module with `unsafe` code: the casts between the
//! kernel's raw areas and a program's typed views, the read of the breakpoint bits and the call of a
//! kernel function. A program's own code is safe Rust (specification 44 §6.1).
//!
//! A program's variables lie in its areas as cells ([`core::cell::Cell`]): every variable is read
//! with `get` and written with `set`, through shared references, so that a program may hold a
//! reference to a variable while it writes it through another path, as Structured Text allows
//! (`VAR_IN_OUT`, `REF_TO`), and still compiles to one load or store at a fixed offset.

#![cfg_attr(not(feature = "host"), no_std)]
#![warn(missing_docs)]

mod any_place;
mod fault;
pub mod kernel;
pub mod module;
mod open;
mod plain;
mod reference;
mod st_call;
mod state;
mod strings;

/// The core library for the macros, by a name that no crate that uses them can give another.
#[doc(hidden)]
pub use ::core as __core;
pub use any_place::{Access, AnyPlace, Reach, REACH};
pub use fault::{exception_code, Fault, FaultCode, FaultRecord};
pub use open::{Open, OpenRef};
pub use plain::Plain;
pub use reference::RefValue;
pub use st_call::StructuredTextCall;
pub use state::State;
pub use strings::{Str, StrView, WStr, WStrView};

/// The version of this interface. A module carries the version it was built against in its image's
/// header, and a kernel runs only a module of its own version (specification 44 §8.2, §10.2).
/// Version 6 has the fault code `RustFault` (specification 48 RU-14); version 7 the running task's
/// interval, [`Cx::interval_ns`] (specification 48 RU-16); version 8 the kernel's monotonic clock,
/// [`KernelApi::clock`], and the records of a debug image's Rust POU calls, [`Cx::rust_times`]
/// (specification 48 RU-49); version 9 the layout of a reference, whose position says where a
/// pointer's target lies in its object ([`RefValue::position`], specification 44 §7.3); version 10
/// the numbers of a call's own variables, by which a reference names one ([`Cx::next_number`],
/// [`AREA_CALL`], specification 44 §7.3); version 11 library code: its entries, their context
/// [`library::LibCx`] and the kernel's functions for them, [`library::LibApi`] (specification 44 §8.11);
/// version 12 variables at overlapping addresses, [`KernelApi::share`] (specification 44 §7.7).
pub const INTERFACE_VERSION: u32 = 12;

/// The id of the input area, `%I` (specification 44 §7.1).
pub const AREA_INPUTS: u8 = 1;
/// The id of the output area, `%Q`.
pub const AREA_OUTPUTS: u8 = 2;
/// The id of the marker area, `%M`.
pub const AREA_MARKERS: u8 = 3;
/// The id of the area of the non-retained globals.
pub const AREA_GLOBALS: u8 = 4;
/// The id of the area of the retained variables, globals and program variables.
pub const AREA_RETAIN: u8 = 5;
/// The id of the area of the program instances.
pub const AREA_INSTANCES: u8 = 6;
/// The id of the task stack, which holds the frames of functions and methods.
pub const AREA_STACK: u8 = 7;
/// The number of areas.
pub const AREA_COUNT: usize = 7;
/// What a reference to a call's own variable holds in place of an area's id (specification 44
/// §7.1, §7.3): the id of no area, as the variable lies on the task's stack.
pub const AREA_CALL: u8 = 8;

/// One area of a program's memory: its first byte and its length (specification 44 §7.1).
///
/// The kernel owns the memory. A base is never null and is aligned to 8 bytes, also for an area of
/// no bytes, so that a typed view of an empty area is valid.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Area {
    /// The first byte of the area.
    pub base: *mut u8,
    /// The bytes of the area.
    pub len: u32,
}

/// The calling convention of an entry point and of a kernel function, `extern "sysv64"` on x86-64
/// and `extern "C"` elsewhere: the module of an x86-64 computer is one freestanding module for
/// Linux, Windows and macOS alike (specification 44 §4.4), so its convention is named, not the
/// convention of the computer's operating system.
#[cfg(target_arch = "x86_64")]
macro_rules! abi_fn {
    ($($arg:ty),* => $ret:ty) => { extern "sysv64" fn($($arg),*) -> $ret };
}
#[cfg(not(target_arch = "x86_64"))]
macro_rules! abi_fn {
    ($($arg:ty),* => $ret:ty) => { extern "C" fn($($arg),*) -> $ret };
}

/// An entry point of a module: a task body, the cold-start or the warm-start initialization
/// (specification 44 §5.4). It returns 0, or the code of the fault that ended it.
pub type EntryFn = abi_fn!(*mut Cx => u32);

/// The kernel's function that a statement calls when its breakpoint bit is set: a breakpoint, a
/// pause or a step (specification 44 §13.2). It returns 0 to continue, else the code of a fault that
/// ends the scan.
pub type StopFn = abi_fn!(*mut Cx, u32 => u32);

/// The kernel's function that applies the queued writes of Live Values to one variable, named by its
/// symbol index, at a safe point (specification 44 §13.3). It returns 0, else a fault code.
pub type DebugWriteFn = abi_fn!(*mut Cx, u32 => u32);

/// The kernel's function that reads the real a text spells, as the runtime reads it (specification
/// 44 §8.2; specification 07 §2.8): the text is `len` bytes at `text`, white space trimmed and
/// separators taken out, and the real goes to `out`. It returns 0, else the code of a fault:
/// `TypeMismatch` for a text that spells no real.
pub type ReadRealFn = abi_fn!(*mut Cx, *const u8, u32, *mut f64 => u32);

/// The kernel's function that reads the platform's wall clock, which `CURRENT_DT` returns
/// (specification 44 §8.2; specification 07, "Runtime Clock Sources"): the UTC Unix time in whole
/// milliseconds goes to `out`. It returns 0, else the code of a fault: `Overflow` for a time before
/// the epoch or past `i64::MAX` milliseconds, `ModuleInternal` on a device without a wall clock,
/// whose admission refuses a program that reads it (specification 34 §5.2).
pub type WallClockFn = abi_fn!(*mut Cx, *mut i64 => u32);

/// The kernel's function that reads its monotonic clock, which a debug image reads around each call
/// of a Rust POU (specification 44 §8.2; specification 48 RU-49): nanoseconds from an origin the
/// kernel chooses, which no change of the wall clock moves, go to `out`. It returns 0.
pub type ClockFn = abi_fn!(*mut Cx, *mut i64 => u32);

/// The kernel's function that gives what a statement wrote to the variables whose addresses overlap
/// the written one's (specification 44 §7.7, §8.2): the written bytes are `length` from `offset` of
/// the area of id `area`. It gives no fault, as nothing that it does can fail.
pub type ShareFn = abi_fn!(*mut Cx, u32, u32, u32 => ());

// After `abi_fn!`, which its function types use.
pub mod library;

/// The functions a scan may call in the kernel (specification 44 §8.2). Everything else a program
/// needs, its time, inputs, outputs and variables, is memory that the kernel prepared before the
/// call.
#[repr(C)]
pub struct KernelApi {
    /// A statement whose breakpoint bit is set stops here.
    pub stop: StopFn,
    /// Applies queued writes to one variable.
    pub debug_write: DebugWriteFn,
    /// Reads the real a text spells.
    pub read_real: ReadRealFn,
    /// Reads the platform's wall clock.
    pub wall_clock: WallClockFn,
    /// Reads the kernel's monotonic clock.
    pub clock: ClockFn,
    /// Gives the variables at the written one's address its value.
    pub share: ShareFn,
}

/// What the kernel gives an entry point: the areas, the task's logical time and interval, the
/// statement budget, the breakpoint bits and the kernel's functions; and what the module gives
/// back: the statement it is executing and, when it ends with a fault, the fault's record
/// (specification 44 §8.2, §8.3).
///
/// A Rust POU never holds it: the SDK gives each call of one its own context, made from a clone of
/// this one (specification 48 RU-11).
#[repr(C)]
#[derive(Clone)]
pub struct Cx {
    /// The interface version the kernel implements, [`INTERFACE_VERSION`].
    pub version: u32,
    /// The index of the running task in the image's task table, or `u32::MAX` for a program that
    /// runs in no task and for an initialization.
    pub task: u32,
    /// The areas, in the order of their ids: `areas[0]` is [`AREA_INPUTS`].
    pub areas: [Area; AREA_COUNT],
    /// The task's logical time in nanoseconds, `TIME()` (specification 11 §5.2.1).
    pub now_ns: i64,
    /// The interval of the running task in nanoseconds, its record's (0 for a task that only its
    /// `SINGLE` variable starts); the resource's cycle interval for the programs without a task; 0
    /// outside a task (specification 44 §8.2, specification 48 RU-16).
    pub interval_ns: i64,
    /// The statements this activation may still execute (specification 44 §8.4).
    pub budget: u32,
    /// The recursive calls this activation may still make (specification 44 §6.4, §8.5).
    pub depth: u32,
    /// The id of the statement being executed (specification 44 §13).
    pub stmt: u32,
    /// Not 0 while the kernel wants statements to look at their breakpoint bits: a breakpoint is
    /// set, or a pause or a step is pending.
    pub armed: u32,
    /// The bytes of the breakpoint bits.
    pub breakpoint_bytes: u32,
    /// The breakpoint bits, one per statement id.
    pub breakpoints: *const u8,
    /// The kernel's functions.
    pub api: *const KernelApi,
    /// The kernel's own pointer, which only its functions read.
    pub kernel: *mut core::ffi::c_void,
    /// The innermost linked call frame, which a call links as it starts and unlinks as it returns:
    /// every call of a POU in a debug image (specification 44 §13.2), in a release image only a
    /// call whose own variables something refers to (§7.3); null when none is linked. In a module
    /// only [`module::call`], [`module::call_with_own`] and [`module::lend`] write it.
    pub frame: *const Frame,
    /// The fault that ended the call, which the module writes before it returns the fault's code.
    pub fault: FaultRecord,
    /// A debug image's record of each of its Rust POUs' calls, at the POU's number in the image's
    /// Rust POU table, which the kernel keeps for the program's life; null in a release image
    /// (specification 44 §5.13, §8.2; specification 48 RU-49).
    pub rust_times: *mut RustTime,
    /// The records at [`Cx::rust_times`].
    pub rust_pous: u32,
    /// The number that the first byte of the next call's own variables takes, when something refers
    /// to them (specification 44 §7.3), of which a reference holds the lower 48 bits. The module
    /// counts it on and never back. The kernel starts it at 0 with the program and keeps it through
    /// every restart, and the program of an online change goes on from it, so that no reference that
    /// outlives its call meets its number again before all the others were given.
    pub next_number: u64,
}

/// The record of one Rust POU's calls in a debug image (specification 44 §8.2; specification 48
/// RU-49): its budget for the image's target, which the kernel writes from the image's Rust POU
/// table, and its longest call and its calls over the budget, which the module keeps.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RustTime {
    /// The POU's budget in nanoseconds.
    pub budget_ns: i64,
    /// The POU's longest call in nanoseconds, 0 before its first.
    pub longest_ns: i64,
    /// The POU's calls longer than its budget.
    pub over: u64,
}

impl RustTime {
    /// The record of a POU with the budget `budget_ns` that has made no call.
    #[must_use]
    pub const fn new(budget_ns: i64) -> Self {
        Self {
            budget_ns,
            longest_ns: 0,
            over: 0,
        }
    }

    /// Notes a call that took `time_ns`: the POU's longest call when it is longer, and a call over
    /// the budget when it is longer than the budget.
    pub fn note(&mut self, time_ns: i64) {
        if time_ns > self.longest_ns {
            self.longest_ns = time_ns;
        }
        if time_ns > self.budget_ns {
            self.over = self.over.saturating_add(1);
        }
    }
}

/// One call of a POU, linked into [`Cx::frame`] for the length of the call (specification 44 §8.2,
/// §13.2): in a debug image the kernel's `stop` reads the chain for the call depth of a step, the
/// call stack and where each frame's variables lie. The module links it at the start of a longer
/// record, whose rest only the module reads (§7.3).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct Frame {
    /// The frame of the POU that made the call; null for a body the kernel called.
    pub caller: *const Frame,
    /// The POU's id, which its POU symbol and its statements carry (specification 44 §5.7, §5.9).
    pub pou: u32,
    /// The caller's statement that made the call.
    pub call_stmt: u32,
    /// The POU's frame variables, at the offsets of their symbols; null for a POU without any.
    pub locals: *const u8,
    /// The instance the POU runs on; null for a function.
    pub instance: *const u8,
}

#[cfg(test)]
mod calls_tests;

#[cfg(test)]
mod library_tests;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod text_bytes_tests;

#[cfg(test)]
mod text_units_tests;
