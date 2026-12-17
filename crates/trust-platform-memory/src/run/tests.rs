//! The program area's runs (specification 34 MEM-15, stage 1). Every expected number is worked out
//! by hand from the specification's rules: runs at the two ends of the area, blocks of whole 8-byte
//! units one after another, admission exact against the free bytes, and a run held while its owner,
//! a handle or a block lives.

extern crate std;

use alloc::sync::Arc;
use core::alloc::Layout;
use core::mem::MaybeUninit;

use allocator_api2::{alloc::Allocator, boxed::Box, vec::Vec};

use super::{End, ProgramArea, Refusal, RunAlloc};

fn area(bytes: usize) -> Arc<ProgramArea> {
    Arc::new(ProgramArea::with_capacity(bytes).expect("the test heap has room"))
}

fn base(area: &ProgramArea) -> usize {
    area.base.as_ptr().addr()
}

#[test]
fn the_first_run_lies_at_the_low_end_and_the_second_at_the_high_end() {
    // Worked by hand: in an area of 1,024 bytes a run of 100 bytes rounds up to 104 and starts at
    // the area's first byte; a run of 200 bytes ends at its last byte, so it starts at 1,024 - 200
    // = 824; 1,024 - 104 - 200 = 720 bytes stay free. Catches a second run placed after the first,
    // which would split the free bytes, and a run's length not rounded to whole blocks.
    let area = area(1_024);
    let low = area.reserve(100).expect("the first run fits");
    let high = area.reserve(200).expect("the second run fits");
    assert_eq!((low.end(), low.len()), (End::Low, 104));
    assert_eq!((high.end(), high.len()), (End::High, 200));
    assert_eq!(area.runs(), [104, 200]);
    assert_eq!(area.available(), 720);
    let first_low = Vec::<u8, _>::with_capacity_in(1, low.alloc());
    let first_high = Vec::<u8, _>::with_capacity_in(1, high.alloc());
    assert_eq!(first_low.as_ptr().addr(), base(&area));
    assert_eq!(first_high.as_ptr().addr(), base(&area) + 824);
}

#[test]
fn an_area_over_a_span_set_aside_places_its_runs_in_that_span() {
    // A chip's area lies over memory set aside at boot, which nothing has written. Worked by hand:
    // a span of 32 words is 256 bytes; a high run of 24 bytes starts at byte 232 of the span.
    // Catches runs placed relative to anything but the span given.
    let span: &'static mut [MaybeUninit<u64>] =
        alloc::boxed::Box::leak(alloc::vec![MaybeUninit::uninit(); 32].into_boxed_slice());
    let start = span.as_ptr().addr();
    let area = Arc::new(ProgramArea::over(span));
    assert_eq!(area.capacity(), 256);
    let _low = area.reserve(8).expect("the low run fits");
    let high = area.reserve(24).expect("the high run fits");
    let block = Vec::<u8, _>::with_capacity_in(24, high.alloc());
    assert_eq!(block.as_ptr().addr(), start + 232);
}

#[test]
fn a_third_run_waits_until_an_end_is_free() {
    // Specification 34 MEM-15 item 2: at most two runs, and a new candidate is deferred or refused
    // while the other end is occupied. Worked by hand: two runs of 8 bytes in an area of 1,024
    // leave 1,008 bytes free, yet a third run of 8 is refused as occupied; once the high run's
    // owner is gone, the same request gets the high end. Catches a third run placed between the
    // two, which would leave holes.
    let area = area(1_024);
    let _low = area.reserve(8).expect("the first run fits");
    let high = area.reserve(8).expect("the second run fits");
    assert_eq!(area.available(), 1_008);
    assert_eq!(area.reserve(8).err(), Some(Refusal::Occupied));
    drop(high);
    let again = area.reserve(8).expect("the high end is free again");
    assert_eq!(again.end(), End::High);
}

#[test]
fn admission_takes_exactly_the_free_bytes_and_names_both_numbers() {
    // Specification 34 MEM-15 item 3 and the stage 1 tests ("the two ends admitting exactly the
    // bytes that remain"), with the running run at either end. Worked by hand: a running run of
    // 1,000 bytes in an area of 1,024 leaves 24; a candidate of 25 bytes rounds up to 32 and is
    // refused, naming 32 and 24, while one of 24 fits exactly and leaves nothing. Catches an
    // off-by-one in the check, a refusal that forgets the rounding, and a check that holds at one
    // end only.
    for running_high in [false, true] {
        let area = area(1_024);
        let placeholder = running_high.then(|| area.reserve(8).expect("an 8-byte run fits"));
        let running = area.reserve(1_000).expect("the running run fits");
        drop(placeholder);
        let expected = if running_high { End::High } else { End::Low };
        assert_eq!(running.end(), expected);
        assert_eq!(
            area.reserve(25).err(),
            Some(Refusal::TooLarge {
                needed: 32,
                available: 24
            })
        );
        let candidate = area.reserve(24).expect("24 bytes remain");
        assert_eq!(candidate.len(), 24);
        assert_eq!(area.available(), 0);
    }
}

#[test]
fn a_figure_whose_rounding_overflows_is_refused() {
    // Worked by hand: usize::MAX - 2 rounded up to whole blocks of 8 does not fit usize. Catches a
    // rounding that wraps to 0 and admits the run as empty.
    let area = area(64);
    assert_eq!(
        area.reserve(usize::MAX - 2).err(),
        Some(Refusal::TooLarge {
            needed: usize::MAX,
            available: 64
        })
    );
    assert_eq!(area.runs(), [0, 0]);
    let low = area.reserve(8).expect("the low end is free");
    let high = area.reserve(56).expect("the high end is free");
    assert_eq!((low.end(), high.end()), (End::Low, End::High));
}

#[test]
fn blocks_are_whole_eight_byte_units_one_after_another() {
    // Specification 34 MEM-15 stage 1, runs and blocks. Worked by hand: blocks of 1, 12, 8 and 3
    // bytes take 8, 16, 8 and 8 bytes, at offsets 0, 8, 24 and 32 of the run, 40 bytes in all; in
    // the reverse order, 3, 8, 12 and 1, they lie at offsets 0, 8, 16 and 32 and take the same 40.
    // Catches a block that is not rounded or not on an 8-byte boundary, which would make a run's
    // length depend on the order of its blocks.
    for (sizes, offsets) in [
        ([1, 12, 8, 3], [0, 8, 24, 32]),
        ([3, 8, 12, 1], [0, 8, 16, 32]),
    ] {
        let area = area(64);
        let run = area.reserve(64).expect("the run fits");
        let blocks: alloc::vec::Vec<Vec<u8, _>> = sizes
            .iter()
            .map(|&size| Vec::with_capacity_in(size, run.alloc()))
            .collect();
        let placed: alloc::vec::Vec<usize> = blocks
            .iter()
            .map(|block| block.as_ptr().addr() - base(&area))
            .collect();
        assert_eq!(placed, offsets);
        assert_eq!(run.used(), 40);
    }
}

#[test]
fn a_block_beyond_its_run_is_refused_and_takes_nothing() {
    // Specification 34 MEM-15 stage 1: a block beyond the run's length fails construction with a
    // refusal, never a reset. Worked by hand: a run of 16 bytes refuses a block of 17, which rounds
    // up to 24, takes one of 16, then refuses even 1 more byte; the high run of 48 beside it keeps
    // its bytes while the low run writes all of its own, and the 16 bytes are free again once the
    // low run is gone. Catches a block that spills into the other run or out of the area.
    let area = area(64);
    let run = area.reserve(16).expect("the low run fits");
    let high = area.reserve(48).expect("the high run fits");
    let mut held = Vec::<u8, _>::with_capacity_in(48, high.alloc());
    held.extend_from_slice(&[0xA5; 48]);
    let mut table = Vec::<u8, _>::new_in(run.alloc());
    assert!(table.try_reserve_exact(17).is_err());
    assert_eq!(run.used(), 0);
    table.try_reserve_exact(16).expect("16 bytes fit");
    table.extend_from_slice(&[0x5A; 16]);
    let mut more = Vec::<u8, _>::new_in(run.alloc());
    assert!(more.try_reserve_exact(1).is_err());
    assert_eq!(run.used(), 16);
    assert_eq!(held.as_slice(), &[0xA5; 48]);
    drop((table, more, run));
    assert_eq!(area.available(), 16);
}

#[test]
fn a_type_aligned_beyond_eight_bytes_is_refused_and_takes_nothing() {
    // Specification 34 MEM-15 stage 1: every type kept in a run has an alignment of at most 8
    // bytes. Worked by hand: a 16-byte value aligned to 16 is refused and takes nothing; 16 bytes
    // aligned to 8 are placed and take 16. Catches a record aligned to 16 placed on a mere 8-byte
    // boundary, and a refusal that still takes bytes.
    #[repr(align(16))]
    #[expect(dead_code, reason = "only the record's size and alignment matter")]
    struct Wide([u8; 16]);
    let area = area(64);
    let run = area.reserve(64).expect("the run fits");
    assert!(Box::try_new_in(Wide([0; 16]), run.alloc()).is_err());
    assert!(run
        .alloc()
        .allocate(Layout::from_size_align(8, 16).expect("a valid layout"))
        .is_err());
    assert_eq!(run.used(), 0);
    assert!(Box::try_new_in([0u64; 2], run.alloc()).is_ok());
    assert_eq!(run.used(), 16);
}

#[test]
fn a_run_is_free_only_when_its_owner_and_every_block_are_gone() {
    // Specification 34 MEM-15 stage 1: a run is free again when its generation and every block
    // taken from it have been dropped, so a retired generation's run stays held while a reader
    // keeps one of its blocks (UPDATE-05). Worked by hand: in an area of 256 bytes a run of 64
    // whose two blocks live on still holds 64, leaving 192, until the last of them and the owner
    // are gone, whichever goes first. Catches a run freed while a reader still holds a block, which
    // a new candidate would then overwrite.
    for owner_first in [true, false] {
        let area = area(256);
        let run = area.reserve(64).expect("the run fits");
        let first = Vec::<u64, _>::with_capacity_in(2, run.alloc());
        let second = Vec::<u64, _>::with_capacity_in(2, run.alloc());
        let run = (!owner_first).then_some(run);
        drop(first);
        assert_eq!(area.runs(), [64, 0]);
        assert_eq!(
            area.reserve(200).err(),
            Some(Refusal::TooLarge {
                needed: 200,
                available: 192
            })
        );
        drop(second);
        assert_eq!(area.runs(), [if owner_first { 0 } else { 64 }, 0]);
        drop(run);
        assert_eq!(area.runs(), [0, 0]);
        assert_eq!(area.available(), 256);
    }
}

#[test]
fn a_handle_keeps_its_run_alive() {
    // Specification 34 MEM-15 stage 1: "a handle keeps its run alive, cannot allocate outside it".
    // Worked by hand: after the owner of the low run of 64 bytes is gone, a clone of its handle
    // still holds the low end, so a new run of 64 goes to the high end; the clone allocates nothing
    // more; once it is gone the low end is free. Catches a handle that outlives its run and then
    // takes bytes from the next generation's.
    let area = area(256);
    let run = area.reserve(64).expect("the run fits");
    let handle = run.alloc();
    let copy = handle.clone();
    drop(run);
    drop(handle);
    assert_eq!(area.runs(), [64, 0]);
    let next = area.reserve(64).expect("the high end is free");
    assert_eq!(next.end(), End::High);
    assert!(copy.allocate(Layout::new::<u64>()).is_err());
    assert_eq!(next.used(), 0);
    drop(copy);
    assert_eq!(area.runs(), [0, 64]);
}

#[test]
fn a_value_of_no_bytes_neither_takes_nor_ends_a_claim() {
    // A value of no bytes takes no block, yet allocator-api2's `Box` gives it back through
    // `deallocate`. Worked by hand: a run whose one claim left is a block of 8 bytes, taken through
    // a handle since dropped, stays held after a boxed `()` comes and goes and its owner is gone;
    // it is free once that block is given back. Catches a value of no bytes that ends another
    // block's claim and frees a run still in use.
    let area = area(64);
    let run = area.reserve(64).expect("the run fits");
    let layout = Layout::new::<u64>();
    let block = run.alloc().allocate(layout).expect("8 bytes fit");
    drop(Box::new_in((), run.alloc()));
    drop(run);
    assert_eq!(area.runs(), [64, 0]);
    // A handle of the held run, only to give the block back.
    area.claim_handle(End::Low);
    let handle = RunAlloc {
        area: Arc::clone(&area),
        end: End::Low,
    };
    // SAFETY: `block` came from a handle of this run with `layout` and is given back once.
    unsafe { handle.deallocate(block.cast(), layout) };
    drop(handle);
    assert_eq!(area.runs(), [0, 0]);
}

#[test]
fn a_block_of_no_bytes_is_aligned_and_counted_nowhere() {
    // Worked by hand: a direct allocation of no bytes aligned to 8 gives an address that is a
    // multiple of 8 and a length of 0, and takes nothing from the run; giving it back ends no
    // claim, so the run is free once its owner and handle are gone. Catches a block of no bytes
    // counted as a claim, which would hold the run forever.
    let area = area(64);
    let run = area.reserve(64).expect("the run fits");
    let handle = run.alloc();
    let layout = Layout::from_size_align(0, 8).expect("a valid layout");
    let block = handle.allocate(layout).expect("a block of no bytes");
    assert_eq!(
        (block.cast::<u8>().as_ptr().addr() % 8, block.len()),
        (0, 0)
    );
    assert_eq!(run.used(), 0);
    // SAFETY: `block` came from `handle` with `layout` and is given back once.
    unsafe { handle.deallocate(block.cast(), layout) };
    drop((run, handle));
    assert_eq!(area.runs(), [0, 0]);
}

#[test]
fn a_block_neither_grows_nor_moves_and_shrinks_in_place() {
    // Worked by hand: a block of 16 bytes aligned to 1 at the run's start, holding 1 to 16, cannot
    // grow to 24 bytes, zeroed or not, and cannot shrink to an alignment of 16; it shrinks in place
    // to 8 bytes aligned to 8, as it starts on a multiple of 8, keeping 1 to 8, and the run's 16
    // used bytes stay as they were. Once the block is given back with its last layout and the owner
    // is gone, the run is free. Catches a resize that moves the block or takes more bytes, and a
    // block given a stricter alignment than it has.
    let area = area(64);
    let run = area.reserve(64).expect("the run fits");
    let handle = run.alloc();
    let old = Layout::from_size_align(16, 1).expect("a valid layout");
    let block = handle.allocate(old).expect("16 bytes fit").cast::<u8>();
    let values: [u8; 16] = core::array::from_fn(|index| index as u8 + 1);
    // SAFETY: the block's 16 bytes are this test's alone.
    unsafe { block.as_ptr().copy_from_nonoverlapping(values.as_ptr(), 16) };
    let wider = Layout::from_size_align(24, 1).expect("a valid layout");
    // SAFETY: `block` is live with layout `old`, and `wider` is no smaller.
    assert!(unsafe { handle.grow(block, old, wider) }.is_err());
    // SAFETY: as for `grow`.
    assert!(unsafe { handle.grow_zeroed(block, old, wider) }.is_err());
    let strict = Layout::from_size_align(8, 16).expect("a valid layout");
    // SAFETY: `block` is live with layout `old`, and `strict` is no larger.
    assert!(unsafe { handle.shrink(block, old, strict) }.is_err());
    let new = Layout::from_size_align(8, 8).expect("a valid layout");
    // SAFETY: as for the refused shrink; the block is still live with layout `old`.
    let shrunk = unsafe { handle.shrink(block, old, new) }.expect("the block shrinks in place");
    assert_eq!((shrunk.cast::<u8>(), shrunk.len()), (block, 8));
    // SAFETY: the shrunk block holds 8 bytes, written above.
    let kept = unsafe { core::slice::from_raw_parts(block.as_ptr(), 8) };
    assert_eq!(kept, &values[..8]);
    assert_eq!(run.used(), 16);
    // SAFETY: the block is live with layout `new` and is given back once.
    unsafe { handle.deallocate(block, new) };
    drop((run, handle));
    assert_eq!(area.runs(), [0, 0]);
}

#[test]
fn shrinking_to_no_bytes_ends_the_block_s_claim() {
    // allocator-api2's vector gives back nothing of capacity 0, so a shrink to no bytes must end
    // the block's claim itself. Worked by hand: an empty vector of capacity 8 shrinks to 0; once it
    // and the owner are gone the run is free, its 8 bytes counted as used until then. Catches a run
    // held forever by a block that no container gives back.
    let area = area(64);
    let run = area.reserve(64).expect("the run fits");
    let mut table = Vec::<u8, _>::with_capacity_in(8, run.alloc());
    table.shrink_to_fit();
    assert_eq!(table.capacity(), 0);
    assert_eq!(run.used(), 8);
    drop(run);
    drop(table);
    assert_eq!(area.runs(), [0, 0]);
}

#[test]
fn a_block_never_moves() {
    // Specification 34 MEM-15 stage 1: a handle "never moves or invalidates a block". Worked by
    // hand: a vector of 8 bytes in a run of 64 cannot grow to 24, which would copy it to a new
    // block at offset 8 and take 32 bytes; it keeps its bytes, its place and the run's 8 used
    // bytes. A shrink from 16 to 3 bytes keeps its place too. Catches a resize that copies a block
    // and leaves the old bytes taken.
    let area = area(64);
    let run = area.reserve(64).expect("the run fits");
    let mut table = Vec::<u8, _>::with_capacity_in(8, run.alloc());
    table.extend_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
    let place = table.as_ptr();
    assert!(table.try_reserve_exact(16).is_err());
    assert_eq!(table.as_ptr(), place);
    assert_eq!(table.as_slice(), &[1, 2, 3, 4, 5, 6, 7, 8]);
    assert_eq!(run.used(), 8);
    let mut wide = Vec::<u8, _>::with_capacity_in(16, run.alloc());
    wide.extend_from_slice(&[9, 8, 7]);
    let place = wide.as_ptr();
    wide.shrink_to_fit();
    assert_eq!((wide.as_ptr(), wide.capacity()), (place, 3));
    assert_eq!(run.used(), 24);
}

#[test]
fn both_runs_keep_their_counts_when_two_tasks_take_blocks_from_each_at_once() {
    // Two tasks build at once, as an online change's candidate is built beside the running
    // generation, here both in both runs. Worked by hand: two threads, started together, each take
    // 32 blocks of 8 bytes from each of two runs of 512 bytes; the 128 blocks lie at 128 distinct
    // offsets, each run's 512 bytes are used, and both runs are free once their owners and blocks
    // are gone. Catches bookkeeping that loses or doubles an update outside the critical section.
    let area = area(1_024);
    let runs = [
        area.reserve(512).expect("the low run fits"),
        area.reserve(512).expect("the high run fits"),
    ];
    let start = std::sync::Barrier::new(2);
    let blocks: alloc::vec::Vec<alloc::vec::Vec<Vec<u64, RunAlloc>>> =
        std::thread::scope(|scope| {
            let workers: alloc::vec::Vec<_> = (0..2)
                .map(|_| {
                    let handles = runs.each_ref().map(|run| run.alloc());
                    let start = &start;
                    scope.spawn(move || {
                        start.wait();
                        let mut taken = alloc::vec::Vec::new();
                        for _ in 0..32 {
                            for handle in &handles {
                                taken.push(Vec::with_capacity_in(1, handle.clone()));
                            }
                        }
                        taken
                    })
                })
                .collect();
            workers
                .into_iter()
                .map(|worker| worker.join().expect("the worker ends"))
                .collect()
        });
    let mut offsets: alloc::vec::Vec<usize> = blocks
        .iter()
        .flatten()
        .map(|block| block.as_ptr().addr() - base(&area))
        .collect();
    offsets.sort_unstable();
    offsets.dedup();
    assert_eq!(offsets.len(), 128);
    assert_eq!(runs.each_ref().map(|run| run.used()), [512, 512]);
    drop(blocks);
    drop(runs);
    assert_eq!(area.runs(), [0, 0]);
}
