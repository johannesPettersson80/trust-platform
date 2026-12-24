//! A program's library code (specification 44 §8.11), which works beside the program, and the fault
//! of the program's own code.

use super::{ModuleCode, NativeProgram};
use crate::native::fault_place::RaisedFault;
use crate::native::library_code::LibraryCode;

impl<C: ModuleCode> NativeProgram<'_, C> {
    /// Takes the program's library code, which exchanges with the program at its cycles and works
    /// between them, on a thread of its own on a computer; the program then has none.
    pub fn take_library(&mut self) -> LibraryCode {
        core::mem::take(&mut self.library)
    }

    /// The fault that the program's last call raised.
    #[must_use]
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
}
