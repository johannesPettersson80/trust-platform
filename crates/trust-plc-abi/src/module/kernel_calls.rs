//! The calls of the kernel's functions (specification 44 §8.2), each in a function of its own that
//! the compiler never inlines.
//!
//! They are calls through pointers that reach nothing of the module. The build knows them by this
//! module's name, which no other crate can take (specification 48 RU-20): it counts the kernel's
//! functions with the stack that it adds for them, and every other call through a pointer as a call
//! of the module's own functions (specification 44 §8.5). So this module makes no other call.

use crate::{Cx, KernelApi};

/// The kernel's function in the entry `entry` of its table.
///
/// The compiler gives two functions with the same code one body, and so one name. No function of a
/// project has the code of one of these, because safe Rust has no volatile read.
#[inline]
#[allow(unsafe_code)]
fn kernels<F: Copy>(entry: &F) -> F {
    // SAFETY: a reference names a valid value, which stays borrowed for the read.
    unsafe { core::ptr::read_volatile(entry) }
}

#[inline(never)]
pub(super) fn stop(api: &KernelApi, cx: &mut Cx, statement: u32) -> u32 {
    kernels(&api.stop)(cx, statement)
}

#[inline(never)]
pub(super) fn read_real(
    api: &KernelApi,
    cx: &mut Cx,
    text: *const u8,
    length: u32,
    value: &mut f64,
) -> u32 {
    kernels(&api.read_real)(cx, text, length, value)
}

#[inline(never)]
pub(super) fn wall_clock(api: &KernelApi, cx: &mut Cx, millis: &mut i64) -> u32 {
    kernels(&api.wall_clock)(cx, millis)
}

#[inline(never)]
pub(super) fn clock(api: &KernelApi, cx: &mut Cx, nanos: &mut i64) -> u32 {
    kernels(&api.clock)(cx, nanos)
}
