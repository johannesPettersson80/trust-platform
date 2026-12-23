//! A function that uses as much of its thread's stack as a test wants.

use std::hint::black_box;

/// Writes into `bytes` of the calling thread's stack, from the caller's frame downwards, as functions that
/// call each other do. The frames are small, so that no part of the stack is skipped.
pub fn use_stack(bytes: usize) {
    let here = 0_u8;
    let top = (&raw const here).addr();
    reach_down_to(top - bytes);
}

#[inline(never)]
fn reach_down_to(address: usize) {
    let mut frame = [1_u8; 128];
    if (&raw const frame).addr() > address {
        reach_down_to(address);
    }
    // The frame is in use until the deeper call has returned, so that each call has its own.
    black_box(&mut frame);
}
