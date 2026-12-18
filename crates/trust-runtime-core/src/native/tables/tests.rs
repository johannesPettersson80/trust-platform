//! The run that construction builds a generation's tables in (specification 34 MEM-15, stage 1,
//! "Construction"). Every expected value is worked out by hand.

use alloc::string::ToString;

use super::{Tables, FULL, SHORT};
use crate::native::admission::Refusal;

#[test]
fn a_run_that_no_block_of_the_heap_holds_is_refused_with_its_figure() {
    // Worked by hand: a figure of 18,446,744,073,709,551,615 bytes is past any heap's largest block
    // (on a 64-bit target past the 2^63 - 1 bytes that one allocation can hold, on a 32-bit one past
    // its address space), so the run is refused, naming the figure. Catches a heap without room
    // that resets the device instead of refusing, and a refusal that names some other number.
    let refusal = Tables::new(u64::MAX).err();
    assert_eq!(refusal, Some(Refusal::Heap { needs: u64::MAX }));
    assert_eq!(
        refusal.map(|refusal| refusal.to_string()).as_deref(),
        Some(
            "insufficient memory: the heap has no free block of 18446744073709551615 bytes for \
             the program"
        )
    );
}

#[test]
fn a_table_past_the_figure_is_refused_as_a_fault() {
    // Worked by hand: a run of 16 bytes holds a table of two 8-byte values and nothing more, so a
    // table of one more value is past the figure, and the table of two keeps its room: two values
    // fit it, a third is past its count. Catches a table that takes bytes that the figure did not
    // count, a refused table that takes another's room, and a push that grows its table.
    let run = Tables::new(16).expect("the heap holds 16 bytes");
    let mut table = run.table::<u64>(2).expect("two values fit the run");
    assert_eq!(run.table::<u64>(1).err(), Some(SHORT));
    Tables::push(&mut table, 1).expect("the first value fits its table");
    Tables::push(&mut table, 2).expect("the second value fits its table");
    assert_eq!(Tables::push(&mut table, 3), Err(FULL));
    assert_eq!(table.as_slice(), &[1, 2]);
    assert_eq!(
        SHORT.to_string(),
        "a fault of the runtime: the program's tables take more than its figure"
    );
    run.finish();
}

#[test]
fn a_record_past_its_table_s_count_is_refused_as_a_fault() {
    // Worked by hand: a table counted for one 4-byte value takes a whole 8-byte block, which would
    // have room for a second value, but the table holds the one value counted: a second is refused,
    // and the table keeps its one value. Catches a push that grows its table or fills the rest of
    // its block, past what the figure counted.
    let run = Tables::new(8).expect("the heap holds 8 bytes");
    let mut table = run.table::<u32>(1).expect("one value fits the run");
    Tables::push(&mut table, 1).expect("the value counted fits its table");
    assert_eq!(Tables::push(&mut table, 2), Err(FULL));
    assert_eq!(table.as_slice(), &[1]);
    assert_eq!(
        FULL.to_string(),
        "a fault of the runtime: a table of the program holds more records than its figure counted"
    );
    run.finish();
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "a generation's tables take exactly its figure")]
fn a_run_that_its_tables_do_not_fill_fails_the_debug_check() {
    // Specification 34 MEM-15, "Exact admission": a native test compares the figure with the run
    // that construction used, which a debug build does at every construction. Worked by hand: a
    // table of one 8-byte value in a run of 16 bytes leaves 8 unused. Catches a figure larger than
    // construction's tables that passes unseen.
    let run = Tables::new(16).expect("the heap holds 16 bytes");
    let _table = run.table::<u64>(1).expect("one value fits the run");
    run.finish();
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "a generation's table holds exactly what its figure counted")]
fn a_table_filled_short_of_its_count_fails_the_debug_check() {
    // Worked by hand: a table with room for 2 values that construction filled with 1 keeps 8 bytes
    // that the figure need not have given. Catches a count larger than what construction fills,
    // which the run's total cannot show, since the figure counted the bytes that the table reserved.
    let run = Tables::new(16).expect("the heap holds 16 bytes");
    let mut table = run.table::<u64>(2).expect("two values fit the run");
    Tables::push(&mut table, 1).expect("the value fits its table");
    Tables::holds(&table, 2);
}
