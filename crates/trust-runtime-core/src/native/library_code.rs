//! Library code in the kernel (specification 44 §8.11): the memory of a program's block families
//! ([`FamilyMemory`], NX-23), a call of a part of a family ([`Family::call`], NX-25) with the
//! kernel's functions that the part may call while it runs, and an installed program's families
//! ([`LibraryCode`]): their exchange with the program (NX-26), their operations (NX-27), the end of a
//! run and an online change (NX-29).

use alloc::vec::Vec;

use trust_plc_abi::kernel::LibEntry;
use trust_plc_abi::library::exchange::FIRST_SINCE_START;
use trust_plc_abi::library::{ConstArea, LibCx, NO_INSTANCE};
use trust_plc_abi::Area;

use super::image::{EntryKind, FamilyRecord, Image, ImageError, SectionId};
use super::memory::ProgramMemory;
use super::program::{fault_error, ModuleCode, Refusal};
use crate::cycle::CycleHooks;
use crate::error::RuntimeError;

mod area;
mod calls;
mod change;
mod exchange;
mod lifecycle;
mod names;
mod operation;

pub use area::{Family, FamilyMemory, Staged};
use calls::Calls;
pub use exchange::{FamilyFault, Nowhere, Publication};
pub use lifecycle::{CallWatch, Unwatched};
pub use names::Names;
#[cfg(any(test, feature = "test-support"))]
pub use operation::Idle;
pub use operation::{OperationCall, OperationEnd};

/// The library code of an installed program: its families, each with its entries and its memory.
#[derive(Default)]
pub struct LibraryCode {
    /// In the order of `FAMILIES`.
    families: Vec<FamilyCode>,
    names: Names,
    /// Whether the next exchange point is the first since the start or since an online change: the
    /// exchange's bits 0 and 1 ([`exchange`](trust_plc_abi::library::exchange)).
    first: u32,
    /// The family whose operation the kernel looks at first (NX-27).
    turn: usize,
    /// The faults of operations that the next quiescing decides, in the order they came (NX-32).
    held: Vec<FamilyFault>,
    /// The faults that came after the program's, for the runtime's events, in the order they came.
    later: Vec<FamilyFault>,
    /// Whether an exchange point has reached the families since the program started, which is what a
    /// stop or a restart then ends (NX-29).
    running: bool,
}

/// One family of an installed program.
struct FamilyCode {
    /// Its memory: `None` while its operation runs with it.
    memory: Option<FamilyMemory>,
    exchange: LibEntry,
    operation: LibEntry,
    lifecycle: LibEntry,
    /// Why its operation is to run, one bit each ([`reason`](trust_plc_abi::library::reason)): it
    /// stays until the kernel calls the operation (NX-27).
    reasons: u32,
    /// The deadline that its operation wrote last.
    deadline_ns: Option<i64>,
    /// Whether the kernel calls its operation no more: a fault ended it (NX-32), a call of it did not
    /// return and that is decided (NX-33), or the program's run has ended (NX-29).
    ended: bool,
}

impl LibraryCode {
    /// The library code of `image`, an admitted one, with its module at `code`, as it is before the
    /// program's first cycle; without a family for a program that uses none.
    ///
    /// # Errors
    ///
    /// [`Refusal::Entry`] for an entry that the platform cannot reach; [`Refusal::Image`] for a
    /// table that does not read.
    pub fn new(image: &Image<'_>, code: &impl ModuleCode) -> Result<Self, Refusal> {
        if !image.has_library_code() {
            return Ok(Self {
                first: FIRST_SINCE_START,
                ..Self::default()
            });
        }
        let unread = |_| Refusal::Image(ImageError::Table(SectionId::Families));
        let count = image.table::<FamilyRecord>().map_err(Refusal::Image)?.len();
        let family = |index| {
            let entry = |kind| {
                let offset = image.library_entry(index, kind).map_err(Refusal::Image)?;
                code.library_entry(offset).ok_or(Refusal::Entry(offset))
            };
            Ok(FamilyCode {
                memory: Some(FamilyMemory::new(image, index).map_err(unread)?),
                exchange: entry(EntryKind::LibraryExchange)?,
                operation: entry(EntryKind::LibraryOperation)?,
                lifecycle: entry(EntryKind::LibraryLifecycle)?,
                reasons: 0,
                deadline_ns: None,
                ended: false,
            })
        };
        let families = (0..count).map(family).collect::<Result<Vec<_>, _>>()?;
        Ok(Self {
            // Each family's operation can fault once in a run, so a scan's exchange point allocates
            // nothing for them.
            held: Vec::with_capacity(families.len()),
            later: Vec::with_capacity(families.len()),
            families,
            names: Names::new(image).map_err(unread)?,
            first: FIRST_SINCE_START,
            turn: 0,
            running: false,
        })
    }

    /// The number of the program's families; 0 for one that uses no library code.
    #[must_use]
    pub fn families(&self) -> usize {
        self.families.len()
    }
}

/// A call of a part of a family: which part, why and when (NX-25).
#[derive(Clone, Copy, Debug)]
pub struct Invocation {
    /// The part, one of [`part`](trust_plc_abi::library::part).
    pub part: u32,
    /// Why the kernel calls: the exchange's bits, the operation's reasons or the lifecycle's
    /// transition.
    pub call: u32,
    /// The instance that the lifecycle's Retire retires; `None` otherwise.
    pub instance: Option<u32>,
    /// The runtime's monotonic clock of real time, in nanoseconds.
    pub now_ns: i64,
    /// The logical time of the exchange's cycle, in nanoseconds; 0 for the other parts.
    pub logical_ns: i64,
}

/// The program that an exchange works on.
pub struct Program<'a> {
    /// Its memory, between two scans.
    pub memory: &'a mut dyn ProgramMemory,
    /// Room for the names of what the exchange changes there.
    pub names: &'a mut Names,
    /// The cycle's observer, which gets each change while a cycle trace records.
    pub hooks: &'a mut dyn CycleHooks,
}

/// What a part gave back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Returned {
    /// When the operation must run next, on the clock of [`Invocation::now_ns`]; `None` for no
    /// deadline.
    pub deadline_ns: Option<i64>,
    /// Whether the operation has work left that it can do at once.
    pub more: bool,
    /// Whether the exchange gave the operation work.
    pub wake: bool,
}

/// The fault that ended a part's call (NX-32).
#[derive(Clone, Debug, PartialEq)]
pub struct LibraryFault {
    /// The number in its family of the instance that the fault concerns; `None` for the family.
    pub instance: Option<u32>,
    /// Its code (specification 44 §8.6): `ModuleInternal` for a misuse.
    pub code: u32,
    /// What happened: [`RuntimeError::LibraryMisuse`] for a misuse of the kernel's functions.
    pub error: RuntimeError,
}

impl Family<'_> {
    /// Calls `entry`, the family's entry of `invocation`'s part, with what that part receives
    /// (NX-25). An exchange works on `program`; the call that only renumbers, and the other parts,
    /// are given none.
    ///
    /// # Errors
    ///
    /// The first misuse of the kernel's functions, whatever the entry returned, or else the fault that
    /// it returned.
    pub fn call(
        mut self,
        entry: LibEntry,
        invocation: Invocation,
        program: Option<Program<'_>>,
    ) -> Result<Returned, LibraryFault> {
        let instances = self.record.instances;
        let mut cx = self.context(&invocation);
        let mut calls = Calls::new(invocation, self.record, program, self.queue, self.continues);
        let code = entry.call(&mut cx, &mut calls);
        match calls.misuse {
            Some(misuse) => Err(misuse),
            None => returned(&cx, code, instances),
        }
    }

    /// The context of the call `invocation`.
    fn context(&mut self, invocation: &Invocation) -> LibCx {
        let mut cx = LibCx::new(self.index, invocation.part, invocation.call);
        cx.instance = invocation.instance.unwrap_or(NO_INSTANCE);
        cx.instances = self.record.instances;
        cx.kinds = self.kinds.as_ptr().cast();
        cx.now_ns = invocation.now_ns;
        cx.logical_ns = invocation.logical_ns;
        cx.state = Area {
            base: self.state.as_mut_ptr(),
            len: self.state.len() as u32,
        };
        if let Some((state, version)) = self.previous {
            cx.previous = ConstArea {
                base: state.as_ptr(),
                len: state.len() as u32,
            };
            cx.previous_version = version;
        }
        cx
    }
}

/// What an entry of a family of `instances` instances wrote into `cx` before it returned `code`: the
/// fault, when `code` is not 0.
fn returned(cx: &LibCx, code: u32, instances: u32) -> Result<Returned, LibraryFault> {
    if code != 0 {
        return Err(LibraryFault {
            instance: Some(cx.fault.stmt).filter(|&number| number < instances),
            code,
            error: fault_error(&cx.fault, code, 0),
        });
    }
    Ok(Returned {
        deadline_ns: Some(cx.deadline_ns).filter(|&time| time != i64::MAX),
        more: cx.more != 0,
        wake: cx.wake != 0,
    })
}

#[cfg(test)]
mod misuse_tests;
#[cfg(test)]
mod tests;
