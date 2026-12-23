//! Library code in the kernel (specification 44 §8.11): the memory of a program's block families
//! ([`LibraryArea`], NX-23), a call of a part of a family ([`Family::call`], NX-25) and the kernel's
//! functions that the part may call while it runs.

use alloc::vec::Vec;

use smol_str::SmolStr;
use trust_plc_abi::kernel::LibEntry;
use trust_plc_abi::library::{LibCx, NO_INSTANCE};
use trust_plc_abi::Area;

use super::memory::ProgramMemory;
use super::program::fault_error;
use crate::error::RuntimeError;

mod area;
mod calls;

pub use area::{Family, LibraryArea, Staged};
use calls::Calls;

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
    /// The changes that the exchange makes there, in their order, while a cycle trace records.
    pub changes: Option<&'a mut Vec<Change>>,
}

/// A change that an exchange made in the program (NX-26), for the cycle trace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    /// The path of the member written, or of the variable that a buffer's reference names.
    pub path: SmolStr,
    /// Its type's name.
    pub type_name: SmolStr,
    /// The offset in a buffer of the first byte written: a change of kind 8. `None` for a member, a
    /// change of kind 1.
    pub offset: Option<u32>,
    /// The bytes written.
    pub bytes: Vec<u8>,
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
        cx
    }
}

/// What an entry of a family of `instances` instances wrote into `cx` before it returned `code`: the
/// fault, when `code` is not 0.
fn returned(cx: &LibCx, code: u32, instances: u32) -> Result<Returned, LibraryFault> {
    if code != 0 {
        return Err(LibraryFault {
            instance: Some(cx.fault.stmt).filter(|&number| number < instances),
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
mod tests;
