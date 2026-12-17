//! The program area's runs (specification 34 MEM-15, stage 1). Every expected number is worked out
//! by hand from the specification's rules: runs at the two ends of the area, blocks of whole 8-byte
//! units one after another, and admission exact against the free bytes.

use alloc::sync::Arc;
use core::alloc::Layout;

use allocator_api2::{alloc::Allocator, boxed::Box, vec::Vec};

use super::{End, ProgramArea, Refusal};

fn area(bytes: usize) -> Arc<ProgramArea> {
    Arc::new(ProgramArea::with_capacity(bytes))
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
fn a_third_run_waits_until_an_end_is_free() {
    // Specification 34 MEM-15 item 2: at most two runs, and a new candidate is deferred or refused
    // while the other end is occupied. Worked by hand: two runs of 8 bytes in an area of 1,024
    // leave 1,008 bytes free, yet a third run of 8 is refused as occupied; once the low run's owner
    // is gone, the same request gets the low end. Catches a third run placed between the two, which
    // would leave holes.
    let area = area(1_024);
    let low = area.reserve(8).expect("the first run fits");
    let _high = area.reserve(8).expect("the second run fits");
    assert_eq!(area.reserve(8).err(), Some(Refusal::Occupied));
    drop(low);
    let again = area.reserve(8).expect("the low end is free again");
    assert_eq!(again.end(), End::Low);
}

#[test]
fn admission_takes_exactly_the_free_bytes_and_names_both_numbers() {
    // Specification 34 MEM-15 item 3 and the stage 1 tests ("the two ends admitting exactly the
    // bytes that remain"). Worked by hand: a running run of 1,000 bytes in an area of 1,024 leaves
    // 24; a candidate of 25 bytes rounds up to 32 and is refused, naming 32 and 24, while one of 24
    // fits exactly and leaves nothing. Catches an off-by-one in the check and a refusal that
    // forgets the rounding.
    let area = area(1_024);
    let _running = area.reserve(1_000).expect("the running run fits");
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
    // up to 24, takes one of 16, then refuses even 1 more byte; the high run beside it keeps all
    // its bytes. Catches a block that spills into the other run or out of the area.
    let area = area(64);
    let run = area.reserve(16).expect("the low run fits");
    let high = area.reserve(48).expect("the high run fits");
    let mut table = Vec::<u8, _>::new_in(run.alloc());
    assert!(table.try_reserve_exact(17).is_err());
    assert_eq!(run.used(), 0);
    table.try_reserve_exact(16).expect("16 bytes fit");
    let mut more = Vec::<u8, _>::new_in(run.alloc());
    assert!(more.try_reserve_exact(1).is_err());
    assert_eq!(run.used(), 16);
    assert_eq!(high.used(), 0);
}

#[test]
fn a_type_aligned_beyond_eight_bytes_is_refused() {
    // Specification 34 MEM-15 stage 1: every type kept in a run has an alignment of at most 8
    // bytes. Worked by hand: a 16-byte value aligned to 16 is refused; 16 bytes aligned to 8 are
    // placed. Catches a record aligned to 16 placed on a mere 8-byte boundary.
    #[repr(align(16))]
    #[expect(dead_code, reason = "only the record's size and alignment matter")]
    struct Wide([u8; 16]);
    let area = area(64);
    let run = area.reserve(64).expect("the run fits");
    assert!(Box::try_new_in(Wide([0; 16]), run.alloc()).is_err());
    assert!(Box::try_new_in([0u64; 2], run.alloc()).is_ok());
    assert!(run
        .alloc()
        .allocate(Layout::from_size_align(8, 16).expect("a valid layout"))
        .is_err());
}

#[test]
fn a_run_is_free_only_when_its_owner_and_every_block_are_gone() {
    // Specification 34 MEM-15 stage 1: a run is free again when its generation and every block
    // taken from it have been dropped, so a retired generation's run stays held while a reader
    // keeps one of its blocks (UPDATE-05). Worked by hand: in an area of 256 bytes a run of 64
    // whose owner is gone but whose block of 16 lives on still holds 64, leaving 192; once the
    // block is gone the area is empty. Catches a run freed while a reader still holds a block,
    // which a new candidate would then overwrite.
    let area = area(256);
    let run = area.reserve(64).expect("the run fits");
    let block = Vec::<u64, _>::with_capacity_in(2, run.alloc());
    drop(run);
    assert_eq!(area.runs(), [64, 0]);
    assert_eq!(
        area.reserve(200).err(),
        Some(Refusal::TooLarge {
            needed: 200,
            available: 192
        })
    );
    drop(block);
    assert_eq!(area.runs(), [0, 0]);
    assert_eq!(area.available(), 256);
}

#[test]
fn a_handle_of_a_freed_run_takes_nothing_from_a_later_run() {
    // Worked by hand: the handle of a run whose owner is gone allocates nothing, also after a new
    // run takes the same end. Catches a stale handle taking bytes from the next generation's run,
    // whose construction would then fail short of its figure.
    let area = area(256);
    let run = area.reserve(64).expect("the run fits");
    let stale = run.alloc();
    drop(run);
    let next = area.reserve(64).expect("the low end is free again");
    assert_eq!(next.end(), End::Low);
    assert!(stale.allocate(Layout::new::<u64>()).is_err());
    assert_eq!(next.used(), 0);
}
