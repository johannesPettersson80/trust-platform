//! The end of the stack that a platform runs a program's entry points on, and what a call that reached it
//! ends with (specification 44 §8.5).
//!
//! A platform paints [`MARK_BYTES`] past the stack that a program may take. The kernel reads them after
//! each call of an entry point: a word that changed says that the call used more than the stack that the
//! build worked out and the kernel admitted, and the call ends with [`FaultCode::StackOverflow`] in place
//! of its own result. What the platform itself ran there between two calls is no program's: the mark is
//! painted anew before the next call. A call inside another one, as a library's operation while a debugger
//! holds the program, is judged with the outer one.

use crate::FaultCode;

/// The bytes that are painted and read: more than most functions take of the stack.
pub const MARK_BYTES: usize = 256;

/// The pattern of a painted word, as `trust-platform-memory` paints a chip's whole stack.
const PAINTED: u32 = 0xcccc_cccc;

/// The painted bytes, by the address of their first word.
#[derive(Clone, Copy)]
struct Mark(usize);

impl Mark {
    /// The addresses of the words.
    fn words(self) -> impl Iterator<Item = usize> {
        (self.0..self.0 + MARK_BYTES).step_by(4)
    }

    /// Paints the words.
    #[allow(unsafe_code)]
    fn paint(self) {
        for word in self.words() {
            // SAFETY: `mark_end` was promised that these words lie in the stack below all that is in use
            // of it while no entry point runs, which is when this runs.
            unsafe { core::ptr::write_volatile(word as *mut u32, PAINTED) };
        }
    }

    /// Whether every word is as it was painted.
    #[allow(unsafe_code)]
    fn holds(self) -> bool {
        self.words().all(|word| {
            // SAFETY: as in `paint`; the read takes no reference and any bits are a `u32`.
            unsafe { core::ptr::read_volatile(word as *const u32) == PAINTED }
        })
    }
}

/// Where the mark lies for the thread that runs, 0 for none and while an entry point runs.
#[cfg(feature = "host")]
mod place {
    use std::cell::Cell;

    std::thread_local! {
        static MARK: Cell<usize> = const { Cell::new(0) };
    }

    pub(super) fn replace(mark: usize) -> usize {
        MARK.replace(mark)
    }

    /// Whether this thread has a mark and runs no entry point.
    pub(super) fn marked() -> bool {
        MARK.get() != 0
    }
}

/// Where the mark lies on a device with one stack, 0 for none and while an entry point runs.
#[cfg(not(feature = "host"))]
mod place {
    use core::sync::atomic::{AtomicUsize, Ordering};

    static MARK: AtomicUsize = AtomicUsize::new(0);

    /// The one loop that calls entry points is the only user, so a load and a store are enough, which
    /// every target has.
    pub(super) fn replace(mark: usize) -> usize {
        let before = MARK.load(Ordering::Relaxed);
        MARK.store(mark, Ordering::Relaxed);
        before
    }
}

/// Makes the [`MARK_BYTES`] from `address` the end of the stack that this thread, or this device, runs
/// entry points on: every call from now on is judged by them.
///
/// # Safety
///
/// The bytes, whose first address is a multiple of 4, lie in that stack, below everything that is in use of
/// it whenever no entry point runs, and nothing but the stack uses them, as long as entry points are called.
#[allow(unsafe_code)]
pub unsafe fn mark_end(address: usize) {
    Mark(address).paint();
    place::replace(address);
}

/// Calls the entry point `call` and answers its code, or `StackOverflow`'s when the call reached the end of
/// its stack.
pub(super) fn watched(call: impl FnOnce() -> u32) -> u32 {
    let place = place::replace(0);
    if place == 0 {
        return call();
    }
    let mark = Mark(place);
    if !mark.holds() {
        mark.paint();
    }
    let code = call();
    place::replace(place);
    if mark.holds() {
        code
    } else {
        FaultCode::StackOverflow as u32
    }
}

/// The bytes that stay free below the mark of a thread's stack: the guard page, whose size is a computer's
/// page, and what the system keeps on the stack for itself.
#[cfg(feature = "host")]
const THREAD_RESERVE_BYTES: usize = 128 * 1024;

/// Starts the thread `name` with a stack of `stack_bytes`, whose end is marked, for a program's entry points
/// or its library's operations.
///
/// # Errors
///
/// The system's, when it starts no thread.
#[cfg(feature = "host")]
pub fn spawn_marked<T: Send + 'static>(
    name: std::string::String,
    stack_bytes: usize,
    body: impl FnOnce() -> T + Send + 'static,
) -> std::io::Result<std::thread::JoinHandle<T>> {
    std::thread::Builder::new()
        .name(name)
        .stack_size(stack_bytes)
        .spawn(move || {
            mark_thread_end(stack_bytes);
            body()
        })
}

/// Runs `body`, which calls entry points, where the end of the stack is marked: on this thread when it has
/// a mark, and otherwise on one with a stack of `stack_bytes`, for which this one waits. A panic of `body` is
/// this thread's.
///
/// # Errors
///
/// The system's, when it starts no thread.
#[cfg(feature = "host")]
pub fn with_marked_stack<T: Send>(
    stack_bytes: usize,
    body: impl FnOnce() -> T + Send,
) -> std::io::Result<T> {
    if place::marked() {
        return Ok(body());
    }
    std::thread::scope(|threads| {
        let thread = std::thread::Builder::new()
            .name("program".into())
            .stack_size(stack_bytes)
            .spawn_scoped(threads, || {
                mark_thread_end(stack_bytes);
                body()
            })?;
        Ok(thread
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic)))
    })
}

/// Marks the end of this thread's stack, at the thread's start; `stack_bytes` is its size.
#[cfg(feature = "host")]
#[allow(unsafe_code)]
fn mark_thread_end(stack_bytes: usize) {
    /// No computer's page is smaller.
    const PAGE_BYTES: usize = 4096;
    let here = 0_u8;
    let top = (&raw const here).addr();
    let Some(depth) = stack_bytes.checked_sub(THREAD_RESERVE_BYTES) else {
        return;
    };
    let mark = (top - depth) & !7;
    // Windows gives a thread its stack page by page, each when the page above it is in use, so every page
    // down to the mark is touched in its order, as a function with a large frame does.
    for page in (mark..top).step_by(PAGE_BYTES).rev() {
        // SAFETY: the page lies in this thread's stack, which the thread was started with, above its guard
        // page; a read changes nothing of it.
        let _ = unsafe { core::ptr::read_volatile(page as *const u8) };
    }
    // SAFETY: the mark lies in this thread's stack, a whole reserve above its end, and the thread has just
    // begun, so that all it uses until an entry point runs lies far above.
    unsafe { mark_end(mark) };
}

#[cfg(all(test, feature = "host"))]
#[path = "stack_tests.rs"]
mod tests;
