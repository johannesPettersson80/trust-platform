//! The program of a resource that holds none (specification 11 §6.8, the first bullet;
//! specification 34 STATE-08): an image with no task, no entry point and no variable, which the
//! resource stands on while it waits Stopped for its first installed program. This computer admits
//! it as it admits any image, so the scheduler, the control surfaces and the waits of a stopped
//! resource need no case for a resource without a program: it scans nothing, and it holds no
//! source for the debugger.

use smol_str::SmolStr;
use trust_runtime_core::native::image::{
    AreaRecord, CodeImage, EntryRecord, FileRecord, ImageWriter, IoBindRecord, MemoryFigure,
    RetainRecord, SectionId, StmtRecord, StringPool, SymbolRecord, Target, TaskRecord, TypeRecord,
};

use super::CompiledRuntime;
use crate::debug::DebugControl;
use crate::error::RuntimeError;

/// The areas of every image (specification 44 §5.4), each of no byte here.
const AREAS: [u8; 7] = [
    trust_plc_abi::AREA_INPUTS,
    trust_plc_abi::AREA_OUTPUTS,
    trust_plc_abi::AREA_MARKERS,
    trust_plc_abi::AREA_GLOBALS,
    trust_plc_abi::AREA_RETAIN,
    trust_plc_abi::AREA_INSTANCES,
    trust_plc_abi::AREA_STACK,
];

/// The image of the program that does nothing, for this computer's CPU: the table of every section
/// an image holds, each empty, and a module with no entry point.
fn image() -> Result<Vec<u8>, RuntimeError> {
    let refused = |reason: String| RuntimeError::InvalidBundle(reason.into());
    let target = Target::this_cpu()
        .ok_or_else(|| refused(String::from("this computer's CPU runs no program image")))?;
    let mut writer = ImageWriter::new(
        target,
        u16::try_from(trust_plc_abi::INTERFACE_VERSION).unwrap_or(u16::MAX),
    );
    // Eight bytes that no entry point names: nothing runs, and the module maps all the same.
    writer.module(CodeImage {
        code: vec![0; 8],
        rodata: Vec::new(),
        rodata_distance: 8,
    });
    writer.table::<EntryRecord>(&[], &[]);
    let areas = AREAS.map(|id| AreaRecord {
        id: u32::from(id),
        length: 0,
        alignment: 8,
        flags: 0,
        init_offset: 0,
    });
    writer.table(&areas, &[]);
    writer.section(SectionId::Init, Vec::new());
    writer.table::<TaskRecord>(&[], &[]);
    writer.table::<IoBindRecord>(&[], &[]);
    writer.table::<SymbolRecord>(&[], &[]);
    writer.table::<TypeRecord>(&[], &[]);
    writer.table::<StmtRecord>(&[], &[]);
    writer.table::<RetainRecord>(&[], &[]);
    writer.table::<FileRecord>(&[], &[]);
    writer.section(SectionId::MemFig, MemoryFigure::default().bytes().to_vec());
    writer.section(SectionId::Strings, StringPool::new().into_bytes());
    writer.finish().map_err(|error| {
        refused(format!(
            "the program of a resource without one cannot be written: {error:?}"
        ))
    })
}

impl CompiledRuntime {
    /// The runtime of a resource that holds no program yet: the program that does nothing, loaded as
    /// [`Self::load`] loads an image, with no trusted key, so that the keys of the computer's
    /// `device.toml`, which judge the programs it is given, do not refuse what is none. It runs no
    /// task, has no I/O driver and keeps no retain file until the program that replaces it
    /// brings them.
    ///
    /// # Errors
    ///
    /// [`RuntimeError::InvalidBundle`] when this computer's CPU runs no program image.
    pub fn without_program(resource_name: impl Into<SmolStr>) -> Result<Self, RuntimeError> {
        Self::load(image()?, resource_name)
    }

    /// Keeps `debug` as the debugger's control of this runtime without giving the debugger a program:
    /// `program.sources` and the Live Values still answer that the runtime holds none, and the
    /// resource's thread releases the control at a stop, so that a program loaded in place of this
    /// one, which takes the same control with [`Self::set_debug_control`], is not held by a debugger
    /// that the stop cannot reach.
    pub fn share_debug_control(&mut self, debug: DebugControl) {
        self.debug = Some(debug);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Specification 11 §6.8, first bullet: the runtime of a project without a program is a program
    /// that this computer admits and that runs no task. Catches an image that the admission refuses,
    /// which would keep the runtime from starting at all, and an image with a task, which would scan
    /// something that is no program.
    #[test]
    fn the_program_that_does_nothing_is_admitted_here_and_runs_no_task() {
        let runtime = CompiledRuntime::without_program("RESOURCE")
            .expect("this computer admits the program that does nothing");
        assert_eq!(runtime.resource_name().as_str(), "RESOURCE");
        assert!(runtime.tasks().is_empty());
        assert!(!runtime.faulted());
    }

    /// Specification 44 §6.7: a `restart` that loads the installed program leaves the program that
    /// stopped first, and the new program's records begin with the fault of that exit. The program
    /// that does nothing never ran, so it leaves without one. Catches a placeholder whose exit
    /// faults, which would start the first installed program's records with a fault.
    #[test]
    fn leaving_the_program_that_does_nothing_records_no_fault() {
        let mut runtime = CompiledRuntime::without_program("RESOURCE").expect("loads");
        assert!(runtime.leave_program().is_ok());
        assert!(runtime.last_fault().is_none());
    }

    /// Specification 11, `program.sources`: the answer is `null` while the runtime holds no program,
    /// so the program that does nothing must not reach the debugger as one. The shared control is
    /// the runtime's own, which the resource's thread releases at a stop. Catches
    /// `set_debug_control` for this runtime, which hands its image to the debugger, and a runtime
    /// that keeps no control, which a stop could not release.
    #[test]
    fn sharing_the_debug_control_gives_the_debugger_no_program() {
        let debug = DebugControl::new();
        let mut runtime = CompiledRuntime::without_program("RESOURCE").expect("loads");
        assert!(runtime.debug_control().is_none());
        runtime.share_debug_control(debug.clone());
        assert!(runtime.debug_control().is_some());
        assert!(debug.program_image().is_none());
    }
}
