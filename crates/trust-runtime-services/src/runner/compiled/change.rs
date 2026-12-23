//! A compiled program's cycle in an online change (specification 44 §12.3; specification 34
//! §11.3): the candidate is the new program over a process I/O that claims no line, with the
//! running cycle's settings, since a change brings no record. Once its module is where the CPU runs
//! it, it takes the state of the running program's library code, its values and its task schedule, and
//! at the commit the running cycle's lines and checkpoint store.

use alloc::collections::TryReserveError;
use alloc::vec::Vec;

use trust_runtime_core::error::RuntimeError;
use trust_runtime_core::io_image::{flat_image_len, write_flat_image};
use trust_runtime_core::native::change::ChangeReport;
use trust_runtime_core::native::library_code::CallWatch;
use trust_runtime_core::native::program::{ModuleCode, NativeProgram};
use trust_runtime_core::ports::MonotonicClock;

use super::CompiledCycle;
use crate::runner::hold::CompiledHold;
use crate::runner::operations::nanos;
use crate::runner::retain::CycleRetain;
use crate::runner::ProcessIo;

impl<C, I, K, H, R> CompiledCycle<'_, C, I, K, H, R>
where
    C: MonotonicClock,
    I: ProcessIo,
    K: ModuleCode,
    H: CompiledHold,
    R: CycleRetain,
{
    /// Checks that the safe state is a valid write of the program's output image, as a stop or a
    /// fault writes it, and gives the output images room for it, so that the write needs no memory
    /// when it is due (specification 34 STATE-02 and §11.3, the lines, check 2). The images keep
    /// their length: a driver that sends the whole image sends what it sent. Returns how many bytes
    /// the output image has with the safe state.
    ///
    /// # Errors
    ///
    /// The error of the first entry that the output image does not take, and
    /// [`RuntimeError::InvalidConfig`] when the device has no memory for the image.
    pub fn reserve_safe_outputs(&mut self) -> Result<usize, RuntimeError> {
        let mut length = self.program.outputs.len();
        for (address, _) in &self.settings.safe_outputs {
            length = length.max(flat_image_len(address)?);
        }
        self.reserve_outputs(length).map_err(|_| {
            RuntimeError::InvalidConfig(smol_str::format_smolstr!(
                "the safe state needs {length} bytes of outputs, for which the device has no memory \
                 left"
            ))
        })?;
        // The reads' image takes the trial: nothing reads it before the program's first scan.
        let trial = &mut self.images.outputs;
        let written = self
            .settings
            .safe_outputs
            .iter()
            .try_for_each(|(address, value)| write_flat_image(trial, address, value.clone()));
        self.images.outputs.clone_from(&self.program.outputs);
        written.map(|()| length)
    }

    /// Gives the output images room for `length` bytes, their own length unchanged.
    fn reserve_outputs(&mut self, length: usize) -> Result<(), TryReserveError> {
        [
            &mut self.program.outputs,
            &mut self.committed,
            &mut self.images.outputs,
        ]
        .into_iter()
        .try_for_each(|image| reserve(image, length))
    }
}

/// Gives `image` room for `length` bytes, its own length unchanged.
fn reserve(image: &mut Vec<u8>, length: usize) -> Result<(), TryReserveError> {
    image.try_reserve_exact(length.saturating_sub(image.len()))
}

impl<'i, C, I, K, H, R> CompiledCycle<'i, C, I, K, H, R>
where
    C: MonotonicClock + Clone,
    I: ProcessIo,
    K: ModuleCode,
    H: CompiledHold,
    R: CycleRetain,
{
    /// The candidate of an online change: `program`, built from the new image and not started,
    /// over the process I/O `io`, with the settings, the clock, the allocator count, the logical
    /// time and the generation of `running`. It takes the running values with
    /// [`Self::take_values`].
    #[must_use]
    pub fn candidate(program: NativeProgram<'i, K>, io: I, running: &Self) -> Self {
        let mut cycle = Self::built(program, io, running.settings.clone(), running.clock.clone());
        cycle.operations = running.operations;
        cycle.now = running.now;
        cycle.generation = running.generation;
        cycle
    }

    /// The candidate takes the values of `running` (specification 44 §12.2, §12.3). First the library
    /// code of both prepares the change while `running`'s operations rest (NX-29); `watch` times its
    /// calls. Then the running program's change-exit entries run under the CODESYS profiles, the
    /// candidate starts, the
    /// running program's values are carried into its areas, its tasks continue the running
    /// program's schedule from the logical time of the last scan, and it installs the next
    /// generation (specification 34 UPDATE-04). Returns the events of the variables that did not go
    /// on with the running value as it was and the faults of the change entries, which the loop
    /// records.
    ///
    /// # Errors
    ///
    /// [`RuntimeError::Overflow`] when the generations are used up, [`RuntimeError::InvalidConfig`] when
    /// the device has no memory for images as long as the drivers get them, the refusal of the library
    /// code, the fault of the cold-init entry, or the error of a table that does not read. `running` is
    /// then as it was, and its operations run on.
    pub fn take_values<D: ModuleCode>(
        &mut self,
        running: &mut CompiledCycle<'_, C, I, D, H, R>,
        watch: &dyn CallWatch,
    ) -> Result<ChangeReport, RuntimeError> {
        let generation = running.generation.next().ok_or(RuntimeError::Overflow)?;
        let (inputs, outputs) = (running.program.inputs.len(), running.committed.len());
        reserve(&mut self.program.inputs, inputs)
            .and_then(|()| self.reserve_outputs(outputs))
            .map_err(|_| {
                RuntimeError::InvalidConfig(smol_str::format_smolstr!(
                    "the drivers exchange {inputs} bytes of inputs and {outputs} bytes of outputs, for \
                     which the device has no memory left"
                ))
            })?;
        let now = nanos(self.clock.now());
        let prepared = self.library.quiesced().prepare_change(
            &self.program.image(),
            running.library.quiesced(),
            &running.program.image(),
            now,
            watch,
        );
        let taken =
            prepared.and_then(|()| self.program.change_from(&mut running.program, running.now));
        if taken.is_err() {
            running.library.refuse_change();
        }
        let report = taken?;
        // The drivers hold what the running program committed last, which a fault before the
        // candidate's first commit goes back to (specification 11 §6.6). Their images get no
        // shorter: an output that only the running program has keeps its level (specification 44
        // §12.2).
        let shared = self.committed.len().min(outputs);
        let (common, past) = running.committed.split_at(shared);
        self.committed[..shared].copy_from_slice(common);
        self.committed.extend_from_slice(past);
        self.program.take_outputs(&self.committed);
        if let Some(past) = running.program.inputs.get(self.program.inputs.len()..) {
            self.program.inputs.extend_from_slice(past);
        }
        self.program.copy_images(&mut self.images);
        self.generation = generation;
        Ok(report)
    }

    /// Gives the running cycle's checkpoint store room for a capture of `bytes`, keeping the room
    /// it has, so that the candidate's first capture grows nothing (specification 34 MEM-09). A
    /// cycle without a checkpoint store needs none.
    ///
    /// # Errors
    ///
    /// The [`RuntimeError`] of a heap without that room.
    pub fn reserve_retain(&mut self, bytes: usize) -> Result<(), RuntimeError> {
        match self.retain.as_mut() {
            Some(retain) => retain.reserve(bytes),
            None => Ok(()),
        }
    }

    /// The commit of an online change (specification 34 §11.3): the running cycle's process I/O,
    /// which holds the claimed lines with the levels their outputs hold, and its checkpoint store
    /// change places with the candidate's, whose library code takes over. No line is released or claimed
    /// and nothing is written.
    pub fn hand_over_to(&mut self, candidate: &mut Self) {
        core::mem::swap(&mut self.io, &mut candidate.io);
        core::mem::swap(&mut self.retain, &mut candidate.retain);
        candidate.library.take_over(&mut self.library, self.now);
    }
}
