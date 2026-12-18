//! The program area of a runtime (specification 34 MEM-15, stage 1): one span of memory, fixed when
//! the runtime starts, that holds the runs of the program's generations, at most two at once, one
//! at the area's low end and the other at its high end, so that the area has no holes and its free
//! bytes are all that an admission checks.
//!
//! A run is one contiguous span whose length is its generation's figure. Within it the generation
//! takes its blocks one after another, each a whole number of [`BLOCK`]s on a [`BLOCK`] boundary,
//! so that a run's length is the sum of its blocks' lengths in any order. The area gives the engine
//! explicit handles, never a global allocation scope: a [`RunAlloc`] allocates only inside its run,
//! never moves or reuses a block, and keeps its run alive. A run is free again when its owner, the
//! [`Run`], every handle and every block taken from it are gone.

use alloc::{boxed::Box, sync::Arc, vec::Vec};
use core::{alloc::Layout, cell::RefCell, fmt, mem::MaybeUninit, ptr::NonNull};

use allocator_api2::alloc::{AllocError, Allocator};
use critical_section::{CriticalSection, Mutex};

/// The granule of a run: every block's length is a multiple of it, every block starts on it, and no
/// type kept in a run is aligned more strictly.
pub const BLOCK: usize = 8;

// The area is a span of `u64`s, so its base lies on a `BLOCK` boundary; each target's build asserts
// it.
const _: () = assert!(core::mem::align_of::<u64>() == BLOCK);

/// Runs `f` in a critical section, which the area's bookkeeping takes: the platform's (the
/// `critical-section` crate's) on a chip, a computer and any other WebAssembly target.
/// `wasm32-unknown-unknown`, the target of the WebAssembly runtime's module, runs one thread and
/// takes no interrupts, so every call there is already one, and the module needs no critical
/// section of its own, whose functions would join its host interface (specification 44 NX-19).
/// Stable Rust builds that target only without threads; a build with the atomics feature, which
/// threads need, takes the platform's section.
fn section<R>(f: impl FnOnce(CriticalSection<'_>) -> R) -> R {
    #[cfg(all(
        target_arch = "wasm32",
        target_os = "unknown",
        not(target_feature = "atomics")
    ))]
    {
        // SAFETY: `wasm32-unknown-unknown` without the atomics feature runs a single thread and has
        // no interrupts, so no other code runs until `f` returns: the whole call is a critical
        // section.
        f(unsafe { CriticalSection::new() })
    }
    #[cfg(not(all(
        target_arch = "wasm32",
        target_os = "unknown",
        not(target_feature = "atomics")
    )))]
    {
        critical_section::with(f)
    }
}

/// The end of the area that a run lies at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// The run starts at the area's first byte.
    Low,
    /// The run ends at the area's last byte.
    High,
}

impl End {
    fn index(self) -> usize {
        match self {
            End::Low => 0,
            End::High => 1,
        }
    }
}

/// Why the area gives no run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The run needs more bytes than the area has free.
    TooLarge {
        /// The run's length, rounded up to whole blocks; `usize::MAX` when that does not fit
        /// `usize`.
        needed: usize,
        /// The bytes that the area has free.
        available: usize,
    },
    /// Both ends hold a run, the running generation's and a candidate's or a retired generation's:
    /// a third waits until one of them is free.
    Occupied,
}

/// A claim on a run, which keeps it from being freed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Claim {
    /// The run's owner, its [`Run`].
    Owner,
    /// A [`RunAlloc`].
    Handle,
    /// A block taken from the run.
    Block,
}

/// One end's run: its length, the offset of its next block, and its claims. A run without claims is
/// free.
#[derive(Clone, Copy, Debug, Default)]
struct Slot {
    len: usize,
    next: usize,
    owned: bool,
    handles: usize,
    blocks: usize,
}

impl Slot {
    fn is_free(&self) -> bool {
        !self.owned && self.handles == 0 && self.blocks == 0
    }
}

/// A runtime's program area: a span of whole blocks and the two runs that it can hold.
pub struct ProgramArea {
    /// The span's first byte, on a [`BLOCK`] boundary.
    base: NonNull<MaybeUninit<u64>>,
    /// The span's length in blocks.
    words: usize,
    /// Whether the area took its span from the heap and gives it back when it is dropped.
    owned: bool,
    /// The low end's run and the high end's, reached only inside a critical section.
    slots: Mutex<RefCell<[Slot; 2]>>,
}

// SAFETY: the area's own fields are plain values; the span behind `base` is the area's alone
// (`over` takes it as an exclusive `'static` borrow, `with_capacity` leaks a fresh allocation), and
// the area only computes addresses in it: each block is handed out once and written only through
// the container that took it.
unsafe impl Send for ProgramArea {}
// SAFETY: as for `Send`; every shared access to the runs goes through the critical section.
unsafe impl Sync for ProgramArea {}

impl ProgramArea {
    /// An area over `span`, which nothing else uses while the runtime runs: a chip's program area,
    /// set aside at boot.
    pub fn over(span: &'static mut [MaybeUninit<u64>]) -> Self {
        Self::new(span, false)
    }

    /// An area of `bytes`, rounded down to whole blocks, taken from the heap.
    ///
    /// # Errors
    ///
    /// [`AllocError`] when the heap cannot give it.
    pub fn with_capacity(bytes: usize) -> Result<Self, AllocError> {
        let words = bytes / BLOCK;
        let mut span = Vec::new();
        span.try_reserve_exact(words).map_err(|_| AllocError)?;
        span.resize(words, MaybeUninit::uninit());
        Ok(Self::new(Box::leak(span.into_boxed_slice()), true))
    }

    fn new(span: &'static mut [MaybeUninit<u64>], owned: bool) -> Self {
        Self {
            words: span.len(),
            base: NonNull::from(span).cast(),
            owned,
            slots: Mutex::new(RefCell::new([Slot::default(); 2])),
        }
    }

    /// The area's bytes.
    pub fn capacity(&self) -> usize {
        self.words * BLOCK
    }

    /// The bytes that no run holds.
    pub fn available(&self) -> usize {
        section(|cs| self.capacity() - held(&self.slots.borrow_ref(cs)))
    }

    /// The lengths of the runs at the low and at the high end, 0 for an end that holds none.
    pub fn runs(&self) -> [usize; 2] {
        section(|cs| {
            self.slots
                .borrow_ref(cs)
                .map(|slot| if slot.is_free() { 0 } else { slot.len })
        })
    }

    /// A run of `bytes`, rounded up to whole blocks: at the low end when it is free, otherwise at
    /// the high end.
    ///
    /// # Errors
    ///
    /// [`Refusal::Occupied`] while both ends hold a run; [`Refusal::TooLarge`] when the run needs
    /// more bytes than the area has free.
    pub fn reserve(self: &Arc<Self>, bytes: usize) -> Result<Run, Refusal> {
        let needed = whole_blocks(bytes).unwrap_or(usize::MAX);
        section(|cs| {
            let mut slots = self.slots.borrow_ref_mut(cs);
            let end = if slots[0].is_free() {
                End::Low
            } else if slots[1].is_free() {
                End::High
            } else {
                return Err(Refusal::Occupied);
            };
            let available = self.capacity() - held(&slots);
            if needed > available {
                return Err(Refusal::TooLarge { needed, available });
            }
            slots[end.index()] = Slot {
                len: needed,
                owned: true,
                ..Slot::default()
            };
            Ok(Run {
                area: Arc::clone(self),
                end,
                len: needed,
            })
        })
    }

    /// The offset from the area's start of a new block of `len` bytes, a whole number of blocks, in
    /// the run at `end`; none when the run's owner is gone or the run has too few bytes left.
    fn take(&self, end: End, len: usize) -> Option<usize> {
        let capacity = self.capacity();
        section(|cs| {
            let mut slots = self.slots.borrow_ref_mut(cs);
            let slot = &mut slots[end.index()];
            if !slot.owned || len > slot.len - slot.next {
                return None;
            }
            let start = match end {
                End::Low => 0,
                End::High => capacity - slot.len,
            };
            let offset = start + slot.next;
            slot.next += len;
            slot.blocks += 1;
            Some(offset)
        })
    }

    /// Adds a handle's claim on the run at `end`, which a live handle or owner already holds.
    fn claim_handle(&self, end: End) {
        section(|cs| {
            let mut slots = self.slots.borrow_ref_mut(cs);
            let slot = &mut slots[end.index()];
            debug_assert!(!slot.is_free(), "a handle of a free run");
            slot.handles += 1;
        });
    }

    /// Ends one claim on the run at `end`; the run is free when none is left.
    fn release(&self, end: End, claim: Claim) {
        section(|cs| {
            let mut slots = self.slots.borrow_ref_mut(cs);
            let slot = &mut slots[end.index()];
            let held = match claim {
                Claim::Owner => core::mem::replace(&mut slot.owned, false),
                Claim::Handle => decrement(&mut slot.handles),
                Claim::Block => decrement(&mut slot.blocks),
            };
            debug_assert!(held, "a claim on a run that does not hold it");
            if slot.is_free() {
                *slot = Slot::default();
            }
        });
    }

    /// The bytes taken from the run at `end` so far.
    fn used(&self, end: End) -> usize {
        section(|cs| self.slots.borrow_ref(cs)[end.index()].next)
    }
}

impl Drop for ProgramArea {
    fn drop(&mut self) {
        if self.owned {
            let span = NonNull::slice_from_raw_parts(self.base, self.words);
            // SAFETY: `with_capacity` leaked this boxed slice of `MaybeUninit<u64>`, with this
            // pointer and length, and nothing else frees it; every container holding a block of it
            // holds the area too, so no block outlives it.
            drop(unsafe { Box::from_raw(span.as_ptr()) });
        }
    }
}

/// Takes one from `count`; false when it was already 0.
fn decrement(count: &mut usize) -> bool {
    let held = *count > 0;
    *count = count.saturating_sub(1);
    held
}

/// The bytes of the runs that `slots` holds.
fn held(slots: &[Slot; 2]) -> usize {
    slots
        .iter()
        .filter(|slot| !slot.is_free())
        .map(|slot| slot.len)
        .sum()
}

/// `bytes` rounded up to whole blocks; none when that does not fit `usize`.
fn whole_blocks(bytes: usize) -> Option<usize> {
    bytes.checked_next_multiple_of(BLOCK)
}

/// The block of no bytes: aligned to [`BLOCK`], inside no run, and never counted.
fn empty_block() -> NonNull<[u8]> {
    NonNull::slice_from_raw_parts(NonNull::<u64>::dangling().cast(), 0)
}

/// A run, held by its generation: dropping it ends the owner's claim, and the run is free once its
/// handles and blocks are gone too.
pub struct Run {
    area: Arc<ProgramArea>,
    end: End,
    len: usize,
}

impl Run {
    /// A handle that the generation's containers allocate with; it keeps the run alive.
    pub fn alloc(&self) -> RunAlloc {
        self.area.claim_handle(self.end);
        RunAlloc {
            area: Arc::clone(&self.area),
            end: self.end,
        }
    }

    /// The end of the area that the run lies at.
    pub fn end(&self) -> End {
        self.end
    }

    /// The run's length.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether the run has no bytes.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The bytes taken from the run so far.
    pub fn used(&self) -> usize {
        self.area.used(self.end)
    }
}

impl fmt::Debug for Run {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Run")
            .field("end", &self.end)
            .field("len", &self.len)
            .finish_non_exhaustive()
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        self.area.release(self.end, Claim::Owner);
    }
}

/// The allocator of one run: each block is a whole number of [`BLOCK`]s taken after the last; a
/// block never moves, is never reused, and freeing it only ends its claim on the run. A handle, and
/// each of its clones, keeps the run alive.
///
/// A container that gives up its storage without its allocator (`Vec::into_raw_parts`), and a boxed
/// value whose destructor unwinds, never give their block back, so the run stays held: the engine
/// keeps its tables in vectors and does neither.
pub struct RunAlloc {
    area: Arc<ProgramArea>,
    end: End,
}

impl Clone for RunAlloc {
    fn clone(&self) -> Self {
        self.area.claim_handle(self.end);
        Self {
            area: Arc::clone(&self.area),
            end: self.end,
        }
    }
}

impl Drop for RunAlloc {
    fn drop(&mut self) {
        self.area.release(self.end, Claim::Handle);
    }
}

// SAFETY: each block of bytes lies inside this handle's run of the area's span, starts on a `BLOCK`
// boundary, which satisfies every alignment the handle accepts, is at least `layout.size()` long,
// and is never handed out again; a block of no bytes is the aligned empty block. The run, and so
// the span, stays valid while any clone of the handle lives, and every container holding a block
// keeps one. A block never moves: growing is refused and shrinking keeps the block where it is.
unsafe impl Allocator for RunAlloc {
    fn allocate(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError> {
        if layout.align() > BLOCK {
            return Err(AllocError);
        }
        if layout.size() == 0 {
            return Ok(empty_block());
        }
        let len = whole_blocks(layout.size()).ok_or(AllocError)?;
        let offset = self.area.take(self.end, len).ok_or(AllocError)?;
        // SAFETY: `take` gives the offset of a block that lies inside the area's span.
        let start = unsafe { self.area.base.cast::<u8>().add(offset) };
        Ok(NonNull::slice_from_raw_parts(start, layout.size()))
    }

    unsafe fn deallocate(&self, _block: NonNull<u8>, layout: Layout) {
        if layout.size() != 0 {
            self.area.release(self.end, Claim::Block);
        }
    }

    unsafe fn grow(
        &self,
        _block: NonNull<u8>,
        _old: Layout,
        _new: Layout,
    ) -> Result<NonNull<[u8]>, AllocError> {
        Err(AllocError)
    }

    unsafe fn grow_zeroed(
        &self,
        _block: NonNull<u8>,
        _old: Layout,
        _new: Layout,
    ) -> Result<NonNull<[u8]>, AllocError> {
        Err(AllocError)
    }

    unsafe fn shrink(
        &self,
        block: NonNull<u8>,
        old: Layout,
        new: Layout,
    ) -> Result<NonNull<[u8]>, AllocError> {
        if new.align() > BLOCK {
            return Err(AllocError);
        }
        if new.size() == 0 {
            // A container keeps no block of no bytes, so the old block's claim ends here.
            if old.size() != 0 {
                self.area.release(self.end, Claim::Block);
            }
            return Ok(empty_block());
        }
        Ok(NonNull::slice_from_raw_parts(block, new.size()))
    }
}

#[cfg(test)]
mod tests;
