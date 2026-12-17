//! The program area of a runtime (specification 34 MEM-15, stage 1): one span of memory, fixed when
//! the runtime starts, that holds the runs of the program's generations, at most two at once, one
//! at the area's low end and the other at its high end, so that the area has no holes and its free
//! bytes are all that an admission checks.
//!
//! A run is one contiguous span whose length is its generation's figure. Within it the generation
//! takes its blocks one after another, each a whole number of [`BLOCK`]s on a [`BLOCK`] boundary,
//! so that a run's length is the sum of its blocks' lengths in any order. The area gives the engine
//! explicit handles, never a global allocation scope: a [`RunAlloc`] allocates only inside its run,
//! never moves or reuses a block, and keeps the area alive. A run is free again when its owner, the
//! [`Run`], and every block taken from it have been dropped.

use alloc::{boxed::Box, sync::Arc, vec};
use core::{alloc::Layout, cell::RefCell, fmt, ptr::NonNull};

use allocator_api2::alloc::{AllocError, Allocator};
use critical_section::Mutex;

/// The granule of a run: every block's length is a multiple of it, every block starts on it, and no
/// type kept in a run is aligned more strictly.
pub const BLOCK: usize = 8;

// The area is a span of `u64`s, so its base lies on a `BLOCK` boundary; each target's build asserts
// it.
const _: () = assert!(core::mem::align_of::<u64>() == BLOCK);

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

/// One end's run. A run whose owner is gone and that has no live block is free.
#[derive(Clone, Copy, Debug, Default)]
struct Slot {
    /// Tells the run from earlier runs at the same end; 0 while the end is free.
    stamp: u32,
    /// The run's length.
    len: usize,
    /// The offset in the run of its next block.
    next: usize,
    /// Whether the run's owner still holds it.
    owned: bool,
    /// The run's live blocks.
    blocks: usize,
}

impl Slot {
    fn is_free(&self) -> bool {
        !self.owned && self.blocks == 0
    }
}

/// The two ends' runs and the last stamp given.
#[derive(Debug)]
struct State {
    slots: [Slot; 2],
    stamp: u32,
}

/// A runtime's program area: a span of whole blocks and the two runs that it can hold.
pub struct ProgramArea {
    /// The span's first byte, on a [`BLOCK`] boundary.
    base: NonNull<u64>,
    /// The span's length in blocks.
    words: usize,
    /// Whether the area took its span from the heap and gives it back when it is dropped.
    owned: bool,
    /// The runs, reached only inside a critical section.
    state: Mutex<RefCell<State>>,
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
    pub fn over(span: &'static mut [u64]) -> Self {
        Self::new(span, false)
    }

    /// An area of `bytes`, rounded down to whole blocks, taken from the heap.
    pub fn with_capacity(bytes: usize) -> Self {
        Self::new(
            Box::leak(vec![0u64; bytes / BLOCK].into_boxed_slice()),
            true,
        )
    }

    fn new(span: &'static mut [u64], owned: bool) -> Self {
        Self {
            words: span.len(),
            base: NonNull::from(span).cast(),
            owned,
            state: Mutex::new(RefCell::new(State {
                slots: [Slot::default(); 2],
                stamp: 0,
            })),
        }
    }

    /// The area's bytes.
    pub fn capacity(&self) -> usize {
        self.words * BLOCK
    }

    /// The bytes that no run holds.
    pub fn available(&self) -> usize {
        critical_section::with(|cs| self.capacity() - held(&self.state.borrow_ref(cs).slots))
    }

    /// The lengths of the runs at the low and at the high end, 0 for an end that holds none.
    pub fn runs(&self) -> [usize; 2] {
        critical_section::with(|cs| {
            self.state
                .borrow_ref(cs)
                .slots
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
        critical_section::with(|cs| {
            let mut state = self.state.borrow_ref_mut(cs);
            let end = if state.slots[0].is_free() {
                End::Low
            } else if state.slots[1].is_free() {
                End::High
            } else {
                return Err(Refusal::Occupied);
            };
            let available = self.capacity() - held(&state.slots);
            if needed > available {
                return Err(Refusal::TooLarge { needed, available });
            }
            state.stamp = state.stamp.wrapping_add(1).max(1);
            let stamp = state.stamp;
            state.slots[end.index()] = Slot {
                stamp,
                len: needed,
                next: 0,
                owned: true,
                blocks: 0,
            };
            Ok(Run {
                alloc: RunAlloc {
                    area: Arc::clone(self),
                    stamp,
                    end,
                },
                len: needed,
            })
        })
    }

    /// The offset from the area's start of a new block of `len` bytes, a whole number of blocks, in
    /// the run at `end` stamped `stamp`; none when that run's owner is gone, when the end holds
    /// another run, or when the run has too few bytes left.
    fn take(&self, end: End, stamp: u32, len: usize) -> Option<usize> {
        let capacity = self.capacity();
        critical_section::with(|cs| {
            let mut state = self.state.borrow_ref_mut(cs);
            let slot = &mut state.slots[end.index()];
            if !slot.owned || slot.stamp != stamp || len > slot.len - slot.next {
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

    /// Ends one claim on the run at `end` stamped `stamp`, its owner's or a block's; the run is
    /// free when none is left.
    fn release(&self, end: End, stamp: u32, owner: bool) {
        critical_section::with(|cs| {
            let mut state = self.state.borrow_ref_mut(cs);
            let slot = &mut state.slots[end.index()];
            debug_assert_eq!(slot.stamp, stamp, "a claim on a run that is gone");
            if slot.stamp != stamp {
                return;
            }
            if owner {
                slot.owned = false;
            } else {
                slot.blocks = slot.blocks.saturating_sub(1);
            }
            if slot.is_free() {
                *slot = Slot::default();
            }
        });
    }

    /// The bytes taken from the run at `end` so far.
    fn used(&self, end: End) -> usize {
        critical_section::with(|cs| self.state.borrow_ref(cs).slots[end.index()].next)
    }
}

impl Drop for ProgramArea {
    fn drop(&mut self) {
        if self.owned {
            let span = NonNull::slice_from_raw_parts(self.base, self.words);
            // SAFETY: `with_capacity` leaked this boxed slice and nothing else frees it; every
            // container holding a block of it holds the area too, so no block is left when the area
            // is dropped.
            drop(unsafe { Box::from_raw(span.as_ptr()) });
        }
    }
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

/// A run, held by its generation: dropping it ends the owner's claim, and the run is free once its
/// blocks are gone too.
pub struct Run {
    alloc: RunAlloc,
    len: usize,
}

impl Run {
    /// The handle that the generation's containers allocate with.
    pub fn alloc(&self) -> RunAlloc {
        self.alloc.clone()
    }

    /// The end of the area that the run lies at.
    pub fn end(&self) -> End {
        self.alloc.end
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
        self.alloc.area.used(self.alloc.end)
    }
}

impl fmt::Debug for Run {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Run")
            .field("end", &self.alloc.end)
            .field("len", &self.len)
            .finish_non_exhaustive()
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        self.alloc
            .area
            .release(self.alloc.end, self.alloc.stamp, true);
    }
}

/// The allocator of one run: each block is a whole number of [`BLOCK`]s taken after the last; a
/// block is never reused, and freeing it only ends its claim on the run.
#[derive(Clone)]
pub struct RunAlloc {
    area: Arc<ProgramArea>,
    stamp: u32,
    end: End,
}

// SAFETY: each block returned lies inside this run of the area's span, starts on a `BLOCK`
// boundary, which satisfies every alignment the handle accepts, is at least `layout.size()` long,
// and is never handed out again; the span stays valid while any clone of the handle, which every
// container holding a block keeps, holds the area.
unsafe impl Allocator for RunAlloc {
    fn allocate(&self, layout: Layout) -> Result<NonNull<[u8]>, AllocError> {
        if layout.align() > BLOCK {
            return Err(AllocError);
        }
        let len = whole_blocks(layout.size()).ok_or(AllocError)?;
        let offset = self
            .area
            .take(self.end, self.stamp, len)
            .ok_or(AllocError)?;
        // SAFETY: `take` gives the offset of a block that lies inside the area's span.
        let start = unsafe { self.area.base.cast::<u8>().add(offset) };
        Ok(NonNull::slice_from_raw_parts(start, layout.size()))
    }

    unsafe fn deallocate(&self, _block: NonNull<u8>, _layout: Layout) {
        self.area.release(self.end, self.stamp, false);
    }
}

#[cfg(test)]
mod tests;
