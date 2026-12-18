//! A generation's tables in its run (specification 34 MEM-15, stage 1, "Construction"): each table
//! is one block of fixed length, filled once when the program is built, so that no scan allocates
//! and the run's length is exactly the generation's figure ([`super::layout`]).

use alloc::sync::Arc;

use allocator_api2::vec::Vec;
use trust_platform_memory::run::{self, ProgramArea, Run, RunAlloc};

use super::admission::Refusal;

/// A table of a generation, in its run.
pub(super) type RunVec<T> = Vec<T, RunAlloc>;

/// The refusal of a table that the run has no room for: the layout and the construction disagree,
/// which a debug build's [`Tables::finish`] reports.
const SHORT: Refusal = Refusal::Fault("the program's tables take more than its figure");

/// The refusal of a record past the count that its table was reserved for: the table's block may
/// have room for it, but the figure did not count it.
const FULL: Refusal =
    Refusal::Fault("a table of the program holds more records than its figure counted");

/// The run that construction builds a generation's tables in.
pub(super) struct Tables {
    run: Run,
    alloc: RunAlloc,
}

impl Tables {
    /// A run of exactly `figure` bytes in an area of its own, taken from the heap: every target
    /// keeps a generation so until stage 1's placement gives a chip its program area, and a computer
    /// and the WebAssembly runtime until stage 5.
    ///
    /// # Errors
    ///
    /// [`Refusal::Heap`] when no free block of the heap holds the run.
    pub(super) fn new(figure: u64) -> Result<Self, Refusal> {
        let no_block = Refusal::Heap { needs: figure };
        let bytes = usize::try_from(figure).map_err(|_| no_block)?;
        let area = ProgramArea::with_capacity(bytes).map_err(|_| no_block)?;
        // The area's shared owner is a small allocation that stable Rust cannot refuse; a chip's
        // program area, made once at boot before any program is read, takes it with the area
        // (stage 1's placement).
        let run = Arc::new(area)
            .reserve(bytes)
            .map_err(|refusal| match refusal {
                run::Refusal::TooLarge { needed, available } => Refusal::Memory {
                    needs: wide(needed),
                    has: wide(available),
                },
                run::Refusal::Occupied => Refusal::Fault("a new program area is occupied"),
            })?;
        let alloc = run.alloc();
        Ok(Self { run, alloc })
    }

    /// An empty table with room for exactly `len` values, one block of the run.
    ///
    /// # Errors
    ///
    /// The refusal of a run too short for the table ([`SHORT`]).
    pub(super) fn table<T>(&self, len: usize) -> Result<RunVec<T>, Refusal> {
        let mut table = Vec::new_in(self.alloc.clone());
        table.try_reserve_exact(len).map_err(|_| SHORT)?;
        Ok(table)
    }

    /// A table of exactly `len` values, each `value`.
    ///
    /// # Errors
    ///
    /// As [`Self::table`].
    pub(super) fn filled<T: Clone>(&self, len: usize, value: T) -> Result<RunVec<T>, Refusal> {
        let mut table = self.table(len)?;
        // Within the room just reserved: no block is taken.
        table.resize(len, value);
        Ok(table)
    }

    /// Adds `value` to `table` within the room that construction reserved for it.
    ///
    /// # Errors
    ///
    /// [`FULL`] when the table already holds the records that it was reserved for.
    pub(super) fn push<T>(table: &mut RunVec<T>, value: T) -> Result<(), Refusal> {
        if table.len() == table.capacity() {
            return Err(FULL);
        }
        table.push(value);
        Ok(())
    }

    /// Asserts in a debug build that construction filled `table` with exactly the `count` records
    /// that the figure counted, so that no table keeps room the figure need not have given.
    pub(super) fn holds<T>(table: &RunVec<T>, count: usize) {
        debug_assert_eq!(
            table.len(),
            count,
            "a generation's table holds exactly what its figure counted (specification 34 MEM-15)"
        );
    }

    /// Ends construction: its tables took exactly the run's bytes, which a debug build asserts, and
    /// no block is taken from the run after it.
    pub(super) fn finish(self) {
        debug_assert_eq!(
            self.run.used(),
            self.run.len(),
            "a generation's tables take exactly its figure (specification 34 MEM-15)"
        );
    }
}

/// `bytes` as a refusal names them.
fn wide(bytes: usize) -> u64 {
    u64::try_from(bytes).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests;
