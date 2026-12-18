//! The figure of a generation (specification 34 MEM-15, stage 1, "The figure"). Every expected
//! figure is worked out by hand from the specification's rules: each block a whole number of 8-byte
//! units, each area at least one word, and the record sizes of the target's facts.

use super::{
    figure, within, Counts, FACTS_32, FACTS_64, PAST_PATHS, PAST_PROGRAMS, PAST_SLOTS, PAST_VALUES,
};
use crate::native::admission::{admit, Device};
use crate::native::image::{ImageError, SectionId, Target};
use crate::native::program::tests::image;

#[test]
fn an_empty_program_takes_one_word_for_each_area() {
    // Worked by hand: seven areas of no bytes keep one 8-byte word each, 56 bytes on either width;
    // no table holds a record. Catches an area of no bytes given no word, which the module's views
    // of it could not address.
    for facts in [FACTS_32, FACTS_64] {
        assert_eq!(figure(&Counts::default(), &facts), Some(56));
    }
}

#[test]
fn each_block_rounds_up_to_whole_eight_byte_units() {
    // Worked by hand: 3 entry points take 12 bytes on a 32-bit target, rounded up to 16, and 24 on
    // a 64-bit one; areas of 3, 0, 9, 0, 0, 0 and 16 bytes take 8, 8, 16, 8, 8, 8 and 16, 72 in
    // all; 65 statements' breakpoint bits take 9 bytes, rounded up to 16; 3 task programs take 12,
    // rounded up to 16. 16 + 72 + 16 + 16 = 120 on a 32-bit target, 24 + 72 + 16 + 16 = 128 on a
    // 64-bit one. Catches blocks summed without rounding (105 bytes on a 32-bit target), the
    // breakpoint bits counted down to whole bytes (8 bytes, 112), and an entry point of the wrong
    // width.
    let counts = Counts {
        areas: [3, 0, 9, 0, 0, 0, 16],
        entries: 3,
        statements: 65,
        task_programs: 3,
        ..Counts::default()
    };
    assert_eq!(figure(&counts, &FACTS_32), Some(120));
    assert_eq!(figure(&counts, &FACTS_64), Some(128));
}

#[test]
fn every_table_a_generation_keeps_is_counted() {
    // Worked by hand, on a 32-bit target: 5 entry points take 20 bytes, rounded up to 24; areas of
    // 1, 2, 0, 0, 40, 0 and 0 bytes 8 + 8 + 8 + 8 + 40 + 8 + 8 = 88; 3 bindings of 40 bytes 120; 3
    // declared values of 8 bytes 24; 3 hierarchical keys of 20 bytes 60, rounded up to 64, their 5
    // path components of 4 bytes 20, rounded up to 24, and their 3 slots of 8 bytes 24; 3 tasks of
    // 64 bytes 192 and their 4 programs of 4 bytes 16; 9 statements' bits 2, rounded up to 8; 1 Rust
    // POU's record of 24 bytes and its last report, 48; 2 tasks that can be due, of 16 bytes, 32. In
    // all 664; on a 64-bit target the entry points take 40, so 680. Catches a table that the figure
    // leaves out (without the last report, 640), a record of the wrong size, and one count taken
    // for another (the slots counted by the tasks that can be due, 656).
    let counts = Counts {
        areas: [1, 2, 0, 0, 40, 0, 0],
        entries: 5,
        bindings: 3,
        enum_values: 3,
        hierarchical: 3,
        hierarchical_path: 5,
        tasks: 3,
        timed_tasks: 2,
        task_programs: 4,
        statements: 9,
        rust_pous: 1,
    };
    assert_eq!(figure(&counts, &FACTS_32), Some(664));
    assert_eq!(figure(&counts, &FACTS_64), Some(680));
}

#[test]
fn a_figure_past_32_bits_is_exact() {
    // Worked by hand: 4,294,967,295 entry points of 4 bytes on a 32-bit target take 17,179,869,180
    // bytes, rounded up to 17,179,869,184, and the seven areas' 56 bytes more make 17,179,869,240,
    // which a 32-bit target refuses with that number. Catches a figure that wraps at 32 bits and
    // admits a program that cannot fit.
    let counts = Counts {
        entries: usize::try_from(u32::MAX).expect("a u32 fits a usize"),
        ..Counts::default()
    };
    assert_eq!(figure(&counts, &FACTS_32), Some(17_179_869_240));
}

// Only counts of 64 bits reach past a 64-bit figure.
#[cfg(target_pointer_width = "64")]
#[test]
fn a_figure_past_64_bits_is_none() {
    // Worked by hand: usize::MAX entry points overflow their multiplication; an area of usize::MAX
    // bytes overflows its whole words; usize::MAX / 8 declared values take usize::MAX - 7 bytes, a
    // multiple of 8, and the seven areas' 56 bytes more overflow the sum. Catches a figure that
    // wraps to a small number and admits a program that cannot fit.
    let entries = Counts {
        entries: usize::MAX,
        ..Counts::default()
    };
    let area = Counts {
        areas: [usize::MAX, 0, 0, 0, 0, 0, 0],
        ..Counts::default()
    };
    let sum = Counts {
        enum_values: usize::MAX / 8,
        ..Counts::default()
    };
    for counts in [entries, area, sum] {
        assert_eq!(figure(&counts, &FACTS_32), None);
    }
}

#[test]
fn a_table_whose_places_are_past_32_bits_is_refused() {
    // Specification 34 MEM-15, "The figure": the generation's records keep the places of its
    // declared values, hierarchical paths and image and its tasks' programs as `u32`, so a program
    // whose tables reach past 4,294,967,295 records is refused before its run is reserved. Worked
    // by hand: 4,294,967,294 records and 1 more are 4,294,967,295, the last place a `u32` names; 1
    // more than that is past it; 65,536 bindings of one enumeration of 65,536 values are 2^32
    // values, which wrap to 0 on a 32-bit target. Catches a count that wraps to a small table, and a
    // place that is cut to `u32::MAX`.
    let last = usize::try_from(u32::MAX).expect("a u32 fits a usize");
    assert_eq!(within(last - 1, 1), Some(last));
    assert_eq!(within(last, 0), Some(last));
    assert_eq!(within(last, 1), None);
    assert_eq!(within(65_536 * 65_535, 65_536), None);
    assert_eq!(within(usize::MAX, 1), None);
}

#[test]
fn the_record_that_takes_a_table_past_32_bits_is_refused_by_name() {
    // Worked by hand, each table filled to near its last place, 4,294,967,295: with 4,294,967,294
    // declared values, binding 7 of 1 value reaches the last place and binding 8 of 1 more is
    // refused; with 4,294,967,293 path components, binding 3's path of 2 reaches it and binding 4's
    // of 1 is refused; with 536,870,910 hierarchical bindings, binding 5's slot starts at byte
    // 4,294,967,280 and ends the image at 4,294,967,288, while binding 6's would end it at
    // 4,294,967,296; with 4,294,967,292 programs, task 1's 3 reach the last place, the background
    // task 2's 0 keep it and count no task that can be due, and the background task 3's 1 is
    // refused. Each refusal names its record, its table's section and why. Catches a count that
    // wraps (4,294,967,296 values are 0 on a 32-bit target), a place cut to `u32::MAX`, a refusal
    // that names another record or table, a background task counted as one that can be due, and a
    // background task's programs left uncounted.
    let last = usize::try_from(u32::MAX).expect("a u32 fits a usize");
    let past = |section, index, reason| -> Result<(), ImageError> {
        Err(ImageError::Record {
            section,
            index,
            reason,
        })
    };
    let mut counts = Counts {
        enum_values: last - 1,
        ..Counts::default()
    };
    assert_eq!(counts.binding(7, 1), Ok(()));
    assert_eq!((counts.bindings, counts.enum_values), (1, last));
    assert_eq!(
        counts.binding(8, 1),
        past(SectionId::IoBind, 8, PAST_VALUES)
    );

    let mut counts = Counts {
        hierarchical_path: last - 2,
        ..Counts::default()
    };
    assert_eq!(counts.address(3, 2), Ok(()));
    assert_eq!((counts.hierarchical, counts.hierarchical_path), (1, last));
    assert_eq!(counts.address(4, 1), past(SectionId::IoBind, 4, PAST_PATHS));

    let mut counts = Counts {
        hierarchical: 536_870_910,
        ..Counts::default()
    };
    assert_eq!(counts.address(5, 1), Ok(()));
    assert_eq!(counts.hierarchical, 536_870_911);
    assert_eq!(counts.address(6, 1), past(SectionId::IoBind, 6, PAST_SLOTS));

    let mut counts = Counts {
        task_programs: last - 3,
        ..Counts::default()
    };
    assert_eq!(counts.task(1, true, 3), Ok(()));
    assert_eq!(counts.task(2, false, 0), Ok(()));
    assert_eq!(
        (counts.tasks, counts.timed_tasks, counts.task_programs),
        (2, 1, last)
    );
    assert_eq!(
        counts.task(3, false, 1),
        past(SectionId::Tasks, 3, PAST_PROGRAMS)
    );
}

#[test]
fn every_record_of_either_width_is_aligned_to_at_most_eight_bytes() {
    // Specification 34 MEM-15 stage 1, "Runs and blocks": every type kept in a run is aligned to at
    // most 8 bytes, which each target's build asserts for its own facts; this checks the other
    // width's too. Worked by hand: each record's alignment is 4 or 8 and divides its size. Catches
    // facts of the other width that its own build would refuse.
    for facts in [FACTS_32, FACTS_64] {
        let records = [
            facts.entry,
            facts.binding,
            facts.task,
            facts.hierarchical_key,
            facts.rust_time,
            facts.ready,
        ];
        assert!(records
            .iter()
            .all(|record| matches!(record.align, 4 | 8) && record.size % record.align == 0));
    }
}

#[test]
fn the_counts_of_an_image_are_its_tables() {
    // The program tests' image: `MAIN` in one 10 ms task, two entry points, `MAIN.OUT` bound to
    // `%QX0.1`, and areas 1 to 6 of 0, 1, 0, 0, 0 and 8 bytes. Worked by hand: its figure is 2
    // entry points of 8 bytes, 16, seven areas of one word each, 56, one binding, 40, one task, 64,
    // its one program, 4 rounded up to 8, and one task that can be due, 16: 200 bytes on a 64-bit
    // target, and 192 on a 32-bit one, whose entry points take 8. Catches a count read from the
    // wrong table.
    let device = Device {
        target: Target::this_cpu().unwrap_or(Target::X86_64),
        program_memory: 1_000,
        task_stack: 4_096,
        max_statements: 1_000,
        trusted_keys: &[],
    };
    let bytes = image(0, 100, 50, device.target);
    let image = admit(&bytes, &device).expect("the image is admitted");
    let counts = Counts::of(&image).expect("the image's tables read");
    let expected = Counts {
        areas: [0, 1, 0, 0, 0, 8, 0],
        entries: 2,
        bindings: 1,
        tasks: 1,
        timed_tasks: 1,
        task_programs: 1,
        ..Counts::default()
    };
    assert_eq!(counts, expected);
    assert_eq!(figure(&counts, &FACTS_64), Some(200));
    assert_eq!(figure(&counts, &FACTS_32), Some(192));
}
