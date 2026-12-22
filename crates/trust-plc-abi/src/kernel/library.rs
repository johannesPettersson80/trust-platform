//! What a kernel does when library code calls it (specification 44 §8.11, NX-25): each function of
//! [`LibApi`] hands its call to the sink that the kernel put behind the context.
//!
//! The kernel itself has no `unsafe` code. The pointers that library code passes are turned into
//! borrows here, for the length of the call. A null pointer reaches the sink as `None`, unless its
//! length is 0: the sink names it as the wrong argument in its turn.

use core::ffi::c_void;
use core::ptr::NonNull;

use super::empty_base;
use crate::library::{result, Buffer, ConstArea, LibApi, LibCx, LibEntryFn, NO_INSTANCE};
use crate::{Area, FaultRecord, INTERFACE_VERSION};

/// The kernel's side of [`LibApi`]: each method is the function of its name, and gives its
/// [`result`]. `None` stands for a null pointer that the call may not pass.
pub trait LibrarySink {
    /// Finds the member `name` of an instance's own type and writes its number to `out`.
    fn member(&mut self, instance: u32, name: Option<&[u8]>, out: Option<&mut u32>) -> u32;
    /// Copies a member's bytes into `out`.
    fn read(&mut self, instance: u32, member: u32, out: Option<&mut [u8]>) -> u32;
    /// Writes a member's bytes.
    fn write(&mut self, instance: u32, member: u32, bytes: Option<&[u8]>) -> u32;
    /// Checks the variable that an in-out member names and writes its [`Buffer`] to `out`.
    fn buffer(&mut self, instance: u32, member: u32, out: Option<&mut Buffer>) -> u32;
    /// Copies the bytes from `offset` of a buffer into `out`.
    fn buffer_read(&mut self, buffer: Option<Buffer>, offset: u32, out: Option<&mut [u8]>) -> u32;
    /// Writes bytes from `offset` of a buffer.
    fn buffer_write(&mut self, buffer: Option<Buffer>, offset: u32, bytes: Option<&[u8]>) -> u32;
    /// Stages a record of an instance, or of the family for [`NO_INSTANCE`].
    fn stage(&mut self, instance: u32, form: u32, record: Option<&[u8]>) -> u32;
    /// Writes to `out` the number of the instance that `instance` continues.
    fn continues(&mut self, instance: u32, out: Option<&mut u32>) -> u32;
    /// Kept for the diagnosis (NX-31).
    fn answer(&mut self, answer: Option<&[u8]>) -> u32;
}

/// An entry of library code of an admitted module (specification 44 §5.4, kinds 10 to 12).
#[derive(Clone, Copy)]
pub struct LibEntry(LibEntryFn);

impl LibEntry {
    /// The entry whose first instruction is at `address`.
    ///
    /// # Safety
    ///
    /// As for [`Entry::from_address`](super::Entry::from_address), for an entry of library code.
    #[must_use]
    #[allow(unsafe_code)]
    pub unsafe fn from_address(address: *const u8) -> Self {
        // SAFETY: as the caller promises, `address` is a function of the module with the signature
        // of `LibEntryFn`, which every entry of library code has (specification 44 NX-25).
        Self(unsafe { core::mem::transmute::<*const u8, LibEntryFn>(address) })
    }

    /// The entry `function`, a function of this process: a kernel's own stand-in for library code
    /// in its tests.
    #[must_use]
    pub fn from_fn(function: LibEntryFn) -> Self {
        Self(function)
    }

    /// The entry of `S`, a kernel's own stand-in for library code in its tests, as safe code.
    #[must_use]
    pub fn standing_in<S: StandIn>() -> Self {
        Self(standing_in::<S>)
    }

    /// Calls the entry with `sink` behind `cx.kernel` for the length of the call, where the
    /// functions of [`LIBRARY_API`] find it, and returns 0 or the code of the fault it ended with.
    pub fn call(self, cx: &mut LibCx, sink: &mut dyn LibrarySink) -> u32 {
        let mut sink: &mut dyn LibrarySink = sink;
        cx.kernel = (&raw mut sink).cast::<c_void>();
        let code = (self.0)(cx);
        cx.kernel = core::ptr::null_mut();
        code
    }
}

/// Library code that a kernel stands in with in its tests ([`LibEntry::standing_in`]).
pub trait StandIn {
    /// One call: what the entry does with its context, and the code that it returns.
    fn call(cx: &mut LibCx) -> u32;
}

/// The entry of `S`, in the calling convention of [`LibEntryFn`].
#[cfg(target_arch = "x86_64")]
#[allow(unsafe_code)]
extern "sysv64" fn standing_in<S: StandIn>(cx: *mut LibCx) -> u32 {
    // SAFETY: only `LibEntry::call` calls an entry, with its own context, which nothing else uses
    // before the entry returns.
    S::call(unsafe { &mut *cx })
}

/// The entry of `S`, in the calling convention of [`LibEntryFn`].
#[cfg(not(target_arch = "x86_64"))]
#[allow(unsafe_code)]
extern "C" fn standing_in<S: StandIn>(cx: *mut LibCx) -> u32 {
    // SAFETY: only `LibEntry::call` calls an entry, with its own context, which nothing else uses
    // before the entry returns.
    S::call(unsafe { &mut *cx })
}

impl LibCx {
    /// The context of a call of part `part` of family `family` for the reason `call`, with the
    /// kernel's functions, no instance, no time and empty areas, which the kernel fills before the
    /// call; what library code writes is at its start (NX-25).
    #[must_use]
    pub fn new(family: u32, part: u32, call: u32) -> Self {
        let empty = ConstArea {
            base: empty_base(),
            len: 0,
        };
        Self {
            version: INTERFACE_VERSION,
            family,
            part,
            call,
            instance: NO_INSTANCE,
            instances: 0,
            kinds: NonNull::<u32>::dangling().as_ptr().cast_const(),
            now_ns: 0,
            logical_ns: 0,
            state: Area {
                base: empty_base(),
                len: 0,
            },
            previous: empty,
            previous_version: 0,
            request: empty,
            deadline_ns: i64::MAX,
            more: 0,
            wake: 0,
            api: &raw const LIBRARY_API,
            systems: core::ptr::null(),
            system_count: 0,
            kernel: core::ptr::null_mut(),
            fault: FaultRecord::default(),
        }
    }
}

/// The kernel's functions for library code: each hands its call to the sink that
/// [`LibEntry::call`] put behind the context. A call without one is misuse.
pub static LIBRARY_API: LibApi = LibApi {
    member,
    read,
    write,
    buffer,
    buffer_read,
    buffer_write,
    stage,
    continues,
    answer,
};

/// The call of `function` with the sink behind `cx`.
#[allow(unsafe_code)]
fn with_sink(cx: *mut LibCx, function: impl FnOnce(&mut dyn LibrarySink) -> u32) -> u32 {
    if cx.is_null() {
        return result::MISUSE;
    }
    // SAFETY: library code calls with the context that the kernel gave its entry, which is valid
    // for the call. Only its `kernel` is read, which library code never writes.
    let sink = unsafe { (&raw const (*cx).kernel).read() }.cast::<&mut dyn LibrarySink>();
    if sink.is_null() {
        return result::MISUSE;
    }
    // SAFETY: `LibEntry::call` put a pointer to its own `&mut dyn LibrarySink` behind `cx.kernel`
    // for the length of the entry's call, which this call is inside, and nothing else reads it.
    function(unsafe { &mut **sink })
}

/// The `len` bytes at `bytes`; `None` for a null pointer with a length that is not 0.
#[allow(unsafe_code)]
fn bytes_at<'call>(bytes: *const u8, len: u32) -> Option<&'call [u8]> {
    if len == 0 {
        return Some(&[]);
    }
    if bytes.is_null() {
        return None;
    }
    // SAFETY: library code passes a borrow of its own `len` bytes for the length of the call
    // (NX-25), and no caller here keeps the slice past it.
    Some(unsafe { core::slice::from_raw_parts(bytes, usize::try_from(len).ok()?) })
}

/// The `len` bytes at `bytes`, to write; `None` for a null pointer with a length that is not 0.
#[allow(unsafe_code)]
fn bytes_to<'call>(bytes: *mut u8, len: u32) -> Option<&'call mut [u8]> {
    if len == 0 {
        return Some(&mut []);
    }
    if bytes.is_null() {
        return None;
    }
    // SAFETY: library code passes an exclusive borrow of its own `len` bytes for the length of the
    // call (NX-25), and no caller here keeps the slice past it.
    Some(unsafe { core::slice::from_raw_parts_mut(bytes, usize::try_from(len).ok()?) })
}

/// Where the kernel writes its answer; `None` for a null pointer.
#[allow(unsafe_code)]
fn answer_to<'call, T>(out: *mut T) -> Option<&'call mut T> {
    // SAFETY: library code passes null or an exclusive borrow of its own aligned `T` for the length
    // of the call (NX-25), and no caller here keeps the borrow past it.
    unsafe { out.as_mut() }
}

/// The buffer that library code names; `None` for a null pointer.
#[allow(unsafe_code)]
fn buffer_named(buffer: *const Buffer) -> Option<Buffer> {
    // SAFETY: library code passes null or a borrow of its own aligned `Buffer` for the length of
    // the call (NX-25), which is copied here.
    unsafe { buffer.as_ref() }.copied()
}

/// Defines a function of [`LibApi`] in the calling convention that `abi_fn!` gives it.
macro_rules! library_function {
    ($name:ident($($argument:ident: $ty:ty),*), $sink:ident => $call:expr) => {
        #[cfg(target_arch = "x86_64")]
        extern "sysv64" fn $name(cx: *mut LibCx, $($argument: $ty),*) -> u32 {
            with_sink(cx, |$sink| $call)
        }
        #[cfg(not(target_arch = "x86_64"))]
        extern "C" fn $name(cx: *mut LibCx, $($argument: $ty),*) -> u32 {
            with_sink(cx, |$sink| $call)
        }
    };
}

library_function!(member(instance: u32, name: *const u8, len: u32, out: *mut u32),
    sink => sink.member(instance, bytes_at(name, len), answer_to(out)));
library_function!(read(instance: u32, member: u32, out: *mut u8, len: u32),
    sink => sink.read(instance, member, bytes_to(out, len)));
library_function!(write(instance: u32, member: u32, bytes: *const u8, len: u32),
    sink => sink.write(instance, member, bytes_at(bytes, len)));
library_function!(buffer(instance: u32, member: u32, out: *mut Buffer),
    sink => sink.buffer(instance, member, answer_to(out)));
library_function!(buffer_read(from: *const Buffer, offset: u32, out: *mut u8, len: u32),
    sink => sink.buffer_read(buffer_named(from), offset, bytes_to(out, len)));
library_function!(buffer_write(to: *const Buffer, offset: u32, bytes: *const u8, len: u32),
    sink => sink.buffer_write(buffer_named(to), offset, bytes_at(bytes, len)));
library_function!(stage(instance: u32, form: u32, record: *const u8, len: u32),
    sink => sink.stage(instance, form, bytes_at(record, len)));
library_function!(continues(instance: u32, out: *mut u32),
    sink => sink.continues(instance, answer_to(out)));
library_function!(answer(answer: *const u8, len: u32),
    sink => sink.answer(bytes_at(answer, len)));

#[cfg(test)]
#[path = "library_tests.rs"]
mod tests;
