//! A program's library code at its cycles' exchange points and at its end (specification 44 §8.11).

use super::{ModuleCode, NativeProgram};
use crate::cycle::CycleHooks;
use crate::native::fault_place::RaisedFault;
use crate::native::library_code::{FamilyFault, Publication};
use crate::value::Duration;

impl<C: ModuleCode> NativeProgram<'_, C> {
    /// Whether the next cycle's exchange point has anything to do.
    #[must_use]
    pub fn exchanges(&self) -> bool {
        self.library.exchanges()
    }

    /// The exchange point of the cycle with the logical time `now`, at `clock_ns` on the runtime's
    /// monotonic clock (NX-26): each family's exchange, and the publication of what the families
    /// staged. The changes that the exchanges make in the program go to `hooks` while a cycle trace
    /// records.
    ///
    /// # Errors
    ///
    /// The fault of the first exchange that ends with one, which publishes nothing.
    pub fn exchange_point(
        &mut self,
        clock_ns: i64,
        now: Duration,
        hooks: &mut dyn CycleHooks,
    ) -> Result<(), FamilyFault> {
        // The library code works on the program's memory, so it stands beside it meanwhile.
        let mut library = core::mem::take(&mut self.library);
        let result = library.exchange_point(self, clock_ns, now, hooks);
        self.library = library;
        result
    }

    /// The fault that ended the program's last call.
    pub fn raised_fault(&self) -> RaisedFault {
        let fault = self.last_fault();
        match fault.code {
            0 => RaisedFault::None,
            code => RaisedFault::Statement {
                code,
                statement: fault.stmt,
            },
        }
    }

    /// The drain of the program's stop, restart or removal at the logical time `now` (NX-28): the
    /// publication of everything that its families still hold.
    ///
    /// # Errors
    ///
    /// As [`LibraryCode::drain`](crate::native::library_code::LibraryCode::drain).
    pub fn drain_library(
        &mut self,
        now: Duration,
        publication: &mut dyn Publication,
    ) -> Result<(), FamilyFault> {
        let mut library = core::mem::take(&mut self.library);
        let result = library.drain(&self.image(), now, publication);
        self.library = library;
        result
    }
}
