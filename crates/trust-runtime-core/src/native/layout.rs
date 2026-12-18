//! A generation's figure (specification 34 MEM-15, stage 1, "The figure"): the exact length of the
//! run that the native engine builds a generation's tables in.
//!
//! [`Counts::of`] reads what a generation keeps from its validated image, once, and refuses a
//! program whose tables its records cannot number. [`figure`] sums the blocks that construction
//! takes for those counts, each rounded up to whole 8-byte units, with the record sizes of the
//! target's [`Facts`]. Construction reserves its tables from the same counts, and a debug build
//! asserts at every construction that each table holds what was counted and the run is used
//! exactly.

use core::cell::Cell;
use core::mem::{align_of, size_of};

use trust_platform_memory::run::BLOCK;
use trust_plc_abi::kernel::Entry;
use trust_plc_abi::RustTime;

use super::image::{
    AreaRecord, EntryRecord, Image, ImageError, IoBindRecord, RustPouRecord, SectionId, StmtRecord,
    SymbolRecord, TaskRecord, BACKGROUND_PRIORITY,
};
use super::program::{slot, Binding, HierarchicalKey, NativeTask, HIERARCHICAL_SLOT};
use super::start::declared_enum;
use super::values::Types;
use crate::cycle::ReadyTask;

/// The size and alignment of a record that a generation keeps in its run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Record {
    /// Its bytes.
    pub size: usize,
    /// Its alignment, at most [`BLOCK`].
    pub align: usize,
}

/// A target's layout facts: the size and alignment of each record whose layout the figure takes
/// from the target (specification 34 MEM-15, stage 1). Each target's build asserts its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Facts {
    /// An entry point.
    pub entry: Record,
    /// A binding of a variable to a process image address.
    pub binding: Record,
    /// A task.
    pub task: Record,
    /// A hierarchical address that a variable binds.
    pub hierarchical_key: Record,
    /// A Rust POU's timing record.
    pub rust_time: Record,
    /// A task a scan found due.
    pub ready: Record,
}

/// The facts of a target whose pointers are 32 bits wide: the ESP32-C6, the STM32 boards and
/// WebAssembly.
pub const FACTS_32: Facts = Facts {
    entry: Record { size: 4, align: 4 },
    binding: Record { size: 40, align: 4 },
    task: Record { size: 64, align: 8 },
    hierarchical_key: Record { size: 20, align: 4 },
    rust_time: Record { size: 24, align: 8 },
    ready: Record { size: 16, align: 8 },
};

/// The facts of a target whose pointers are 64 bits wide: a computer. Only the entry point, a
/// pointer, differs.
pub const FACTS_64: Facts = Facts {
    entry: Record { size: 8, align: 8 },
    ..FACTS_32
};

/// The facts of the target this build runs on.
#[cfg(target_pointer_width = "32")]
pub const NATIVE: Facts = FACTS_32;
/// The facts of the target this build runs on.
#[cfg(target_pointer_width = "64")]
pub const NATIVE: Facts = FACTS_64;

/// Whether `T` has the size and alignment of `record`, an alignment of at most [`BLOCK`].
const fn laid_out_as<T>(record: Record) -> bool {
    size_of::<T>() == record.size && align_of::<T>() == record.align && record.align <= BLOCK
}

// Each target's build checks its facts, and that every other type kept in a run is aligned to at
// most 8 bytes (specification 34 MEM-15, stage 1, "Runs and blocks").
const _: () = {
    assert!(laid_out_as::<Entry>(NATIVE.entry));
    assert!(laid_out_as::<Binding>(NATIVE.binding));
    assert!(laid_out_as::<NativeTask>(NATIVE.task));
    assert!(laid_out_as::<HierarchicalKey>(NATIVE.hierarchical_key));
    assert!(laid_out_as::<RustTime>(NATIVE.rust_time));
    assert!(laid_out_as::<ReadyTask>(NATIVE.ready));
    assert!(size_of::<u64>() == 8 && align_of::<u64>() <= BLOCK);
    assert!(size_of::<i64>() == 8 && align_of::<i64>() <= BLOCK);
    assert!(size_of::<u32>() == 4 && size_of::<Cell<u8>>() == 1);
};

/// What a generation keeps, counted from its validated image.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// The bytes of each of the seven data areas (specification 44 §7.1), by area number less 1.
    pub areas: [usize; 7],
    /// The entry points.
    pub entries: usize,
    /// The bindings of variables to process image addresses.
    pub bindings: usize,
    /// The declared values of the enumerations that bindings bind whole.
    pub enum_values: usize,
    /// The bindings at hierarchical addresses.
    pub hierarchical: usize,
    /// The components of the hierarchical addresses' paths, all together.
    pub hierarchical_path: usize,
    /// The tasks, the background task among them.
    pub tasks: usize,
    /// The tasks that are not the background task: those a scan can find due.
    pub timed_tasks: usize,
    /// The programs of all tasks together.
    pub task_programs: usize,
    /// The statements, one breakpoint bit each.
    pub statements: usize,
    /// A debug image's Rust POUs.
    pub rust_pous: usize,
}

impl Counts {
    /// What the generation of `image` keeps.
    ///
    /// # Errors
    ///
    /// The [`ImageError`] of a table that does not read, of a binding at a hierarchical address
    /// that is none, or [`ImageError::Record`] for the record that takes one of the tables whose
    /// places the generation's records keep as `u32` past `u32::MAX` records: the declared values,
    /// the hierarchical paths and image, and the tasks' programs.
    pub fn of(image: &Image<'_>) -> Result<Self, ImageError> {
        // The tables are read in construction's order, so that a damaged image fails with the error
        // construction gave before it was counted.
        let mut counts = Self {
            entries: count(image.table::<EntryRecord>()?.len()),
            ..Self::default()
        };
        for area in image.table::<AreaRecord>()?.iter() {
            if let Some(index) = u8::try_from(area.id).ok().and_then(slot) {
                counts.areas[index] = usize::try_from(area.length).unwrap_or(0);
            }
        }
        let symbols = image.table::<SymbolRecord>()?;
        let types = Types::of(image).map_err(|_| ImageError::Table(SectionId::Types))?;
        for (index, binding) in (0u32..).zip(image.table::<IoBindRecord>()?.iter()) {
            let Some(symbol) = symbols.get(binding.symbol) else {
                continue;
            };
            let values = declared_enum(&types, &symbol, &binding)
                .map_or(0, |ty| types.variants(&ty).map_or(0, Iterator::count));
            counts.binding(index, values)?;
            if binding.is_hierarchical() {
                let address = image
                    .binding_address(&binding)
                    .ok_or(ImageError::Table(SectionId::IoBind))?;
                counts.address(index, address.path.len())?;
            }
        }
        for (index, task) in (0u32..).zip(image.table::<TaskRecord>()?.iter()) {
            let timed = task.priority != BACKGROUND_PRIORITY;
            counts.task(index, timed, image.task_programs(&task).count())?;
        }
        counts.statements = count(image.table::<StmtRecord>()?.len());
        if image.section(SectionId::RustPous).is_some() {
            counts.rust_pous = count(image.table::<RustPouRecord>()?.len());
        }
        Ok(counts)
    }

    /// Counts the image's binding `index`, with its `values` declared values.
    ///
    /// # Errors
    ///
    /// [`ImageError::Record`] for the binding when it takes the declared values past the places
    /// that the generation's records keep as `u32`.
    fn binding(&mut self, index: u32, values: usize) -> Result<(), ImageError> {
        self.bindings += 1;
        self.enum_values = within(self.enum_values, values)
            .ok_or_else(|| past(SectionId::IoBind, index, PAST_VALUES))?;
        Ok(())
    }

    /// Counts the hierarchical address of the image's binding `index`: the `path` components of
    /// its path and its slot.
    ///
    /// # Errors
    ///
    /// [`ImageError::Record`] for the binding when it takes the hierarchical paths or the
    /// hierarchical image past the places that the generation's records keep as `u32`.
    fn address(&mut self, index: u32, path: usize) -> Result<(), ImageError> {
        self.hierarchical += 1;
        self.hierarchical_path = within(self.hierarchical_path, path)
            .ok_or_else(|| past(SectionId::IoBind, index, PAST_PATHS))?;
        // Each binding's slot is named by its first byte in the hierarchical image.
        self.hierarchical
            .checked_mul(HIERARCHICAL_SLOT)
            .and_then(|bytes| within(bytes, 0))
            .ok_or_else(|| past(SectionId::IoBind, index, PAST_SLOTS))?;
        Ok(())
    }

    /// Counts the image's task `index`, `timed` unless it is the background task, with its
    /// `programs`.
    ///
    /// # Errors
    ///
    /// [`ImageError::Record`] for the task when it takes the tasks' programs past the places that
    /// the generation's records keep as `u32`.
    fn task(&mut self, index: u32, timed: bool, programs: usize) -> Result<(), ImageError> {
        self.tasks += 1;
        self.timed_tasks += usize::from(timed);
        self.task_programs = within(self.task_programs, programs)
            .ok_or_else(|| past(SectionId::Tasks, index, PAST_PROGRAMS))?;
        Ok(())
    }
}

/// A table's number of records.
fn count(len: u32) -> usize {
    usize::try_from(len).unwrap_or(usize::MAX)
}

/// `total` records and `more` of one of the tables whose places the generation's records keep as
/// `u32`; none past `u32::MAX` records.
fn within(total: usize, more: usize) -> Option<usize> {
    total
        .checked_add(more)
        .filter(|sum| u32::try_from(*sum).is_ok())
}

/// The refusal of record `index` of `section`, which takes one of the generation's tables past the
/// places that its records keep as `u32`, for `reason`.
fn past(section: SectionId, index: u32, reason: &'static str) -> ImageError {
    ImageError::Record {
        section,
        index,
        reason,
    }
}

/// Why [`Counts::of`] refuses a program whose tables its records cannot number.
const PAST_VALUES: &str =
    "the program's bound enumerations hold more than 4294967295 values in all";
const PAST_PATHS: &str =
    "the program's hierarchical addresses hold more than 4294967295 path numbers in all";
const PAST_SLOTS: &str =
    "the program's hierarchical addresses take more than 4294967295 bytes of their image";
const PAST_PROGRAMS: &str = "the program's tasks call more than 4294967295 programs in all";

/// The figure of a generation with `counts` on a target with `facts`: the exact length of its run in
/// bytes, the sum of its blocks, each rounded up to whole 8-byte units, on any target that computes
/// it; none past 64 bits, which the counts of no image reach.
///
/// The blocks, in construction's order: the entry points, the seven areas (whole 8-byte words, at
/// least one each), the bindings, the declared enumeration values, the hierarchical keys, their
/// paths and their image, the tasks and their programs, the breakpoint bits, the Rust POU records
/// and their last report, and the ready list.
#[must_use]
pub fn figure(counts: &Counts, facts: &Facts) -> Option<u64> {
    let wide = |value: usize| u64::try_from(value).ok();
    let times = |count: usize, bytes: usize| wide(count)?.checked_mul(wide(bytes)?);
    let words = |bytes: usize| wide(bytes.div_ceil(8).max(1))?.checked_mul(8);
    let block = wide(BLOCK)?;
    let [a1, a2, a3, a4, a5, a6, a7] = counts.areas;
    [
        times(counts.entries, facts.entry.size),
        words(a1),
        words(a2),
        words(a3),
        words(a4),
        words(a5),
        words(a6),
        words(a7),
        times(counts.bindings, facts.binding.size),
        times(counts.enum_values, size_of::<i64>()),
        times(counts.hierarchical, facts.hierarchical_key.size),
        times(counts.hierarchical_path, size_of::<u32>()),
        times(counts.hierarchical, HIERARCHICAL_SLOT),
        times(counts.tasks, facts.task.size),
        times(counts.task_programs, size_of::<u32>()),
        wide(counts.statements.div_ceil(8)),
        times(counts.rust_pous, facts.rust_time.size),
        times(counts.rust_pous, facts.rust_time.size),
        times(counts.timed_tasks, facts.ready.size),
    ]
    .into_iter()
    .try_fold(0u64, |sum, bytes| {
        sum.checked_add(bytes?.checked_next_multiple_of(block)?)
    })
}

#[cfg(test)]
mod tests;
