//! The interface of library code (specification 44 §8.11): the context the kernel fills before it
//! calls an entry of a block family ([`LibCx`]), the kernel's functions for library code
//! ([`LibApi`]) and the numbers both sides agree on.
//!
//! A library's crate never reaches these directly: the SDK of specification 48 §4.5 lends it what
//! each call may use, as borrows of the call, so library code holds no `unsafe` (specification 52
//! RC-22).

use core::ffi::c_void;

use crate::{Area, FaultRecord};

/// An entry of library code: the exchange, the operation or the lifecycle of one block family
/// (specification 44 NX-25). It returns 0, or the code of the fault that ended it.
pub type LibEntryFn = abi_fn!(*mut LibCx => u32);

/// The part of library code that the kernel calls, [`LibCx::part`] (specification 44 NX-25).
pub mod part {
    /// The exchange, at the cycle's exchange point (NX-26).
    pub const EXCHANGE: u32 = 1;
    /// The operation, on the communication worker (NX-27).
    pub const OPERATION: u32 = 2;
    /// The lifecycle: Stop, Retire and Convert (NX-29).
    pub const LIFECYCLE: u32 = 3;
    /// Kept for the diagnosis of a family's links (NX-31): no kernel calls it yet.
    pub const DIAGNOSIS: u32 = 4;
}

/// The bits of [`LibCx::call`] for the exchange (specification 44 NX-26).
pub mod exchange {
    /// The first exchange since the program started.
    pub const FIRST_SINCE_START: u32 = 1 << 0;
    /// The first exchange since an online change.
    pub const FIRST_SINCE_CHANGE: u32 = 1 << 1;
    /// The call of its own that the preparation of an online change makes on the new program's
    /// state, which only renumbers that state (NX-29).
    pub const RENUMBER: u32 = 1 << 2;
}

/// The reasons in [`LibCx::call`] for the operation, one bit each (specification 44 NX-27).
pub mod reason {
    /// A handle of the family became ready (NX-30).
    pub const READY: u32 = 1 << 0;
    /// The deadline that the operation wrote last has passed.
    pub const DEADLINE: u32 = 1 << 1;
    /// The family's exchange set [`LibCx::wake`](super::LibCx::wake).
    pub const WAKE: u32 = 1 << 2;
    /// Its first call since the program started, or since an online change gave it its instances.
    pub const FIRST: u32 = 1 << 3;
    /// The policy that a handle of the family was opened under changed (specification 52 RC-13).
    pub const POLICY: u32 = 1 << 4;
    /// Its last call wrote [`LibCx::more`](super::LibCx::more).
    pub const MORE: u32 = 1 << 5;
}

/// The transition in [`LibCx::call`] for the lifecycle, by its number (specification 44 NX-29).
pub mod lifecycle {
    /// The resource stops, restarts or removes the program, or an online change ends a family that
    /// the new program does not have.
    pub const STOP: u32 = 1;
    /// An online change removes an instance that nothing continues.
    pub const RETIRE: u32 = 2;
    /// An online change gives a family of another state version its instances.
    pub const CONVERT: u32 = 3;
}

/// The forms of a staged record, the `form` argument of [`LibApi::stage`] (specification 44 NX-28).
pub mod form {
    /// A link's state, for the link registry.
    pub const LINK_STATE: u32 = 1;
    /// An event, for the event store.
    pub const EVENT: u32 = 2;
    /// The removal of a link.
    pub const LINK_REMOVAL: u32 = 3;
    /// A handle of the family's own that the kernel closes at an online change's swap, staged only
    /// by the renumbering call: its number, 4 bytes (NX-26, NX-29).
    pub const CLOSE_HANDLE: u32 = 4;
}

/// What a function of [`LibApi`] or of a system family answers (specification 44 NX-25).
pub mod result {
    /// Done.
    pub const DONE: u32 = 0;
    /// Not yet: a system family's work is under way, and the operation asks again when the kernel
    /// calls it with the reason that its handle is ready.
    pub const NOT_YET: u32 = 1;
    /// None: an instance that continues none.
    pub const NONE: u32 = 2;
    /// The buffer's reference is `NULL` (NX-26).
    pub const BUFFER_NULL: u32 = 8;
    /// The buffer's reference names no variable.
    pub const BUFFER_NO_VARIABLE: u32 = 9;
    /// The buffer's reference carries another generation than this program's references.
    pub const BUFFER_GENERATION: u32 = 10;
    /// The buffer's variable lies in an area whose variables keep no value between the scans: any
    /// but `M`, `G`, `R` and `P`.
    pub const BUFFER_NOT_KEPT: u32 = 11;
    /// The buffer's extent does not lie inside its area.
    pub const BUFFER_OUTSIDE: u32 = 12;
    /// The first cause of a system family; the step that brings the family lists its causes.
    pub const FIRST_CAUSE: u32 = 256;
    /// Misuse, which only faulty library code makes: the kernel ends the call with the fault
    /// `LibraryMisuse`, whatever the entry returns (NX-32).
    pub const MISUSE: u32 = 0xFFFF_FFFF;
}

/// No instance: [`LibCx::instance`] outside Retire, the family in [`LibApi::stage`], and the `stmt`
/// of [`LibCx::fault`] for a fault that concerns no instance.
pub const NO_INSTANCE: u32 = 0xFFFF_FFFF;

/// A memory area that library code only reads: its first byte and its length (specification 44
/// NX-25).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct ConstArea {
    /// The first byte; may be null when the length is 0.
    pub base: *const u8,
    /// The bytes of the area.
    pub len: u32,
}

/// A system family that the runtime implements, as the operation and a stop's Stop receive it
/// (specification 44 NX-25; specification 52 RC-12).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct System {
    /// The family's identifier.
    pub id: u32,
    /// The version that the runtime implements.
    pub version: u32,
    /// The family's table of functions.
    pub table: *const c_void,
}

/// Something that a system family opened for library code, such as a socket (specification 44 NX-30):
/// a number that no other open handle of the runtime has. 0 is no handle, so that a zeroed record
/// holds none.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Handle(pub u32);

impl Handle {
    /// No handle.
    pub const NONE: Self = Self(0);
}

/// A buffer that [`LibApi::buffer`] checked, valid during the call that received it only
/// (specification 44 NX-26).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Buffer {
    /// The instance whose in-out member names the buffer.
    pub instance: u32,
    /// The in-out member.
    pub member: u32,
    /// The bytes of the buffer.
    pub len: u32,
}

/// The kernel's functions for library code (specification 44 NX-25). Each takes the call's context
/// first and returns at once with a [`result`] code; who may call which is NX-25's table, and
/// any other call is misuse. A member is named by its number, which the build finds.
#[repr(C)]
pub struct LibApi {
    /// Copies a member's bytes: the instance, the member, where to write them and the length,
    /// which is the member's size. The exchange's.
    pub read: abi_fn!(*mut LibCx, u32, u32, *mut u8, u32 => u32),
    /// Writes a member that is neither an input, an in-out member nor a constant: the instance, the
    /// member, the bytes and their length. The exchange's.
    pub write: abi_fn!(*mut LibCx, u32, u32, *const u8, u32 => u32),
    /// Checks the variable that an in-out member's reference names: the instance, the member and
    /// where to write the [`Buffer`]; 8 to 12 when a check fails. The exchange's.
    pub buffer: abi_fn!(*mut LibCx, u32, u32, *mut Buffer => u32),
    /// Reads bytes of a buffer: the [`Buffer`] of this call, the offset in it, where to write the
    /// bytes and their length. The exchange's.
    pub buffer_read: abi_fn!(*mut LibCx, *const Buffer, u32, *mut u8, u32 => u32),
    /// Writes bytes of a buffer: the [`Buffer`] of this call, the offset in it, the bytes and their
    /// length. The exchange's.
    pub buffer_write: abi_fn!(*mut LibCx, *const Buffer, u32, *const u8, u32 => u32),
    /// Stages a record: the instance, or [`NO_INSTANCE`] for the family, the [`form`], the record
    /// and its length. The exchange's, and the lifecycle's Stop and Retire.
    pub stage: abi_fn!(*mut LibCx, u32, u32, *const u8, u32 => u32),
    /// Writes the number of the running program's instance that an instance continues after an
    /// online change: the instance and where to write; [`result::NONE`] for an instance that
    /// continues none. The exchange's, and the lifecycle's Convert.
    pub continues: abi_fn!(*mut LibCx, u32, *mut u32 => u32),
    /// Kept for the diagnosis (NX-31): the answer and its length. No part calls it.
    pub answer: abi_fn!(*mut LibCx, *const u8, u32 => u32),
}

/// What the kernel gives an entry of library code, and what the entry gives back (specification 44
/// NX-25). The kernel fills it before each call, with [`LibCx::deadline_ns`] at `i64::MAX`,
/// [`LibCx::more`] and [`LibCx::wake`] at 0 and [`LibCx::fault`] at zero. Library code writes only
/// the bytes of [`LibCx::state`], `deadline_ns`, `more`, `wake` and `fault`.
#[repr(C)]
pub struct LibCx {
    /// The interface version the kernel implements, [`INTERFACE_VERSION`](crate::INTERFACE_VERSION).
    pub version: u32,
    /// The family's index in the image's family table.
    pub family: u32,
    /// The part that the kernel calls ([`part`]).
    pub part: u32,
    /// Why the kernel calls: the exchange's bits ([`exchange`]), the operation's reasons
    /// ([`reason`]) or the lifecycle's transition ([`lifecycle`]).
    pub call: u32,
    /// The lifecycle's Retire: the instance it retires; [`NO_INSTANCE`] otherwise.
    pub instance: u32,
    /// The family's number of instances.
    pub instances: u32,
    /// Each instance's kind, by its number: [`LibCx::instances`] of them.
    pub kinds: *const u32,
    /// The runtime's monotonic clock of real time when the call began, in nanoseconds.
    pub now_ns: i64,
    /// The exchange: the logical time of its cycle, in nanoseconds; 0 otherwise.
    pub logical_ns: i64,
    /// The family's state block.
    pub state: Area,
    /// Convert: the running program's state block of the family; empty otherwise.
    pub previous: ConstArea,
    /// Convert: that block's version; 0 otherwise.
    pub previous_version: u32,
    /// Kept for the diagnosis (NX-31): empty.
    pub request: ConstArea,
    /// The operation writes when it must run next; `i64::MAX` for none.
    pub deadline_ns: i64,
    /// The operation writes not 0 when it has work left that it can do at once.
    pub more: u32,
    /// The exchange writes not 0 when it gave the operation work.
    pub wake: u32,
    /// The kernel's functions for library code.
    pub api: *const LibApi,
    /// The system families: for the operation and a stop's Stop; null otherwise.
    pub systems: *const System,
    /// The records at [`LibCx::systems`].
    pub system_count: u32,
    /// The kernel's own pointer, which only its functions read.
    pub kernel: *mut c_void,
    /// The fault that ended the call, which library code writes (NX-32): its code, in `stmt` the
    /// number of the instance that the fault concerns, or [`NO_INSTANCE`] for none, not a
    /// statement's id as in a scan's record, and up to three numbers of detail.
    pub fault: FaultRecord,
}
