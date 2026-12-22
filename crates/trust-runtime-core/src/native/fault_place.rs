//! Where a native program raised a fault (specification 44 §8.6 and NX-32; specification 34 MEM-05):
//! the site a runtime's fault record keeps, taken from the kernel's record, and what the image's
//! tables name there when the runtime reports the fault (specification 11, the fault entry).

use alloc::string::{String, ToString};

use trust_plc_abi::{FaultCode, FaultRecord as KernelFault};

use crate::error::RuntimeError;
use crate::fault::{FaultSite, LibraryPart, Misuse};
use crate::memory::Generation;
use crate::native::image::{
    FamilyRecord, FileRecord, Image, InstanceRecord, KindRecord, StmtRecord, TypeRecord,
};
use crate::native::memory::pou_symbol;
use crate::native::program::fault_error;

/// The fault that ended a program's last cycle or call, as its kernel recorded it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RaisedFault {
    /// None that the program raised: a deadline's, for example, comes from outside it.
    None,
    /// The module's code.
    Statement {
        /// The fault's code (specification 44 §8.6).
        code: u32,
        /// The statement, its index in the image's statement table.
        statement: u32,
    },
    /// The program's library code (specification 44 NX-32).
    Library {
        /// The fault's code.
        code: u32,
        /// The part that ended with it.
        part: LibraryPart,
        /// The family, its index in the image's family table.
        family: u32,
        /// The instance that the fault concerns, its number in its family.
        instance: Option<u32>,
    },
}

/// The site of the fault `raised` in the program of `image` and generation `generation`. A
/// statement's names the POU that holds it, from the statement table: an image without one, as a
/// release image is (specification 44 §13.2), gives [`FaultSite::None`].
#[must_use]
pub fn fault_site(image: &Image<'_>, raised: RaisedFault, generation: Generation) -> FaultSite {
    let site = match raised {
        RaisedFault::None => None,
        RaisedFault::Statement { statement, .. } => image
            .table::<StmtRecord>()
            .ok()
            .and_then(|statements| statements.get(statement))
            .map(|record| FaultSite::Statement {
                pou: record.pou,
                statement,
                generation,
            }),
        RaisedFault::Library {
            part,
            family,
            instance,
            ..
        } => u16::try_from(family).ok().map(|family| FaultSite::Library {
            part,
            family,
            instance: instance.unwrap_or(u32::MAX),
            generation,
        }),
    };
    site.unwrap_or(FaultSite::None)
}

/// The place of a fault as specification 11's fault entry names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FaultPlace<'a> {
    /// A statement of the program's sources.
    Statement {
        /// The display name of the POU that holds the statement, as the debugger names it.
        pou: &'a str,
        /// The statement's source file, as the image's file table names it: its path relative to the
        /// project.
        file: &'a str,
        /// The statement's first line, counted from 1.
        line: u32,
    },
    /// Library code (specification 44 NX-32).
    Library {
        /// The library's name.
        library: &'a str,
        /// The block family's name.
        family: &'a str,
        /// The part that ended with the fault.
        part: LibraryPart,
        /// The type of the kind and the path of the instance that the fault concerns.
        instance: Option<(&'a str, &'a str)>,
    },
}

/// The place of `site` in the program of `image`, which the caller has found to be the site's
/// generation. None for [`FaultSite::None`], or when a table of the image does not name the site.
#[must_use]
pub fn fault_place<'a>(image: &Image<'a>, site: FaultSite) -> Option<FaultPlace<'a>> {
    match site {
        FaultSite::None => None,
        FaultSite::Statement { statement, .. } => {
            let statement = image.table::<StmtRecord>().ok()?.get(statement)?;
            let file = image
                .table::<FileRecord>()
                .ok()?
                .get(u32::from(statement.file))?;
            let (_, symbol) = pou_symbol(image, u32::from(statement.pou))?;
            Some(FaultPlace::Statement {
                pou: image.string(symbol.display)?,
                file: image.string(file.label)?,
                line: statement.start_line,
            })
        }
        FaultSite::Library {
            part,
            family,
            instance,
            ..
        } => {
            let family = image.table::<FamilyRecord>().ok()?.get(u32::from(family))?;
            let instance = match instance {
                u32::MAX => None,
                number => Some(library_instance(image, &family, number)?),
            };
            Some(FaultPlace::Library {
                library: image.string(family.library)?,
                family: image.string(family.name)?,
                part,
                instance,
            })
        }
    }
}

/// The type of the kind, the library's block that the instance is or extends, and the path of the
/// instance `number` of `family`.
fn library_instance<'a>(
    image: &Image<'a>,
    family: &FamilyRecord,
    number: u32,
) -> Option<(&'a str, &'a str)> {
    if number >= family.instances {
        return None;
    }
    let index = family.first_instance.checked_add(number)?;
    let instance = image.table::<InstanceRecord>().ok()?.get(index)?;
    let kind = family.first_kind.checked_add(instance.kind)?;
    let kind = image.table::<KindRecord>().ok()?.get(kind)?;
    let block = image.table::<TypeRecord>().ok()?.get(kind.type_index)?;
    Some((image.string(block.name)?, image.string(instance.path)?))
}

/// The error of a fault of library code of which only the code `code` is known, as a cycle trace
/// keeps it, for the replay that raises it again (specification 48 RU-60 and Appendix C, C.6). Code
/// 0 is the watchdog's fault of an operation, and a misuse is one without a detail.
#[must_use]
pub fn recorded_library_fault(code: u32) -> RuntimeError {
    match FaultCode::from_raw(code) {
        _ if code == 0 => RuntimeError::WatchdogTimeout,
        Some(FaultCode::ModuleInternal) => RuntimeError::LibraryMisuse(Misuse::default()),
        _ => fault_error(&KernelFault::default(), code, 0),
    }
}

/// The runtime's text of a fault of which only the code `code` is known, as a cycle trace keeps it
/// (specification 48 Appendix C, C.6): [`fault_error`]'s text where it holds no number of the
/// fault's detail, and that text without the numbers where it does. Code 0, a fault from outside
/// the program, is named so.
#[must_use]
pub fn fault_code_text(code: u32) -> String {
    match FaultCode::from_raw(code) {
        _ if code == 0 => "a fault from outside the program".into(),
        Some(FaultCode::IndexOutOfBounds) => "array index out of bounds".into(),
        Some(FaultCode::SubrangeViolation) => "value outside declared subrange".into(),
        Some(FaultCode::InfiniteLoop) => "execution timed out".into(),
        Some(FaultCode::RustFault) => "Rust fault".into(),
        _ => fault_error(&KernelFault::default(), code, 0).to_string(),
    }
}

/// [`fault_code_text`] for a recorded fault of library code (specification 44 NX-32): a misuse of a
/// function of the kernel, without the numbers that its detail held, and with code 0 the watchdog's
/// fault of an operation.
#[must_use]
pub fn library_fault_text(code: u32) -> String {
    match recorded_library_fault(code) {
        error @ (RuntimeError::WatchdogTimeout | RuntimeError::LibraryMisuse(_)) => {
            error.to_string()
        }
        _ => fault_code_text(code),
    }
}

#[cfg(test)]
#[path = "fault_place_tests.rs"]
mod tests;
