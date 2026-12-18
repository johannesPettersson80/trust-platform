//! What an online change asks of the program that replaces the running one (specification 44
//! §12.3): its own areas' starting memory, its cold-init entry, and the images and task schedule it
//! takes over. The change itself, which carries the running program's values, is
//! [`NativeProgram::change_from`] in `native::change`, outside the scan path that the C6 keeps in
//! RAM (`ld/rwtext_hook_native.x`), since it runs once, at a boundary.

use super::{ModuleCode, NativeProgram, HIERARCHICAL_SLOT};
use crate::error::RuntimeError;
use crate::native::image::Image;
use crate::task::TaskState;
use crate::value::Duration;

impl<C: ModuleCode> NativeProgram<'_, C> {
    /// The program's own areas take their starting memory and its cold-init entry runs at `now`,
    /// as at a cold restart (§6.7); its process images keep what they hold.
    ///
    /// # Errors
    ///
    /// The fault of the cold-init entry, or the error of an area table that does not read.
    pub(crate) fn start_as_replacement(&mut self, now: Duration) -> Result<(), RuntimeError> {
        self.start_replacement_memory()?;
        if let Some(entry) = self.cold {
            self.call(entry, u32::MAX, now, None)?;
        }
        Ok(())
    }

    /// The program's own areas take their starting memory; its process images keep what they hold
    /// (§12.3, step 4).
    ///
    /// # Errors
    ///
    /// The error of an area table that does not read.
    pub(crate) fn start_replacement_memory(&mut self) -> Result<(), RuntimeError> {
        self.start_memory(|id| !super::process_image(id))
    }

    /// Takes over from `old` at the logical time `now`: the images the drivers fill and drive keep
    /// the bytes both programs have, each task takes the schedule of `old`'s task of the same name,
    /// compared without regard to case, while a new task counts its first activation from `now`
    /// (decision OC-2), the tasks are live when `old`'s were, and the variables located at `%M` are
    /// published into the marker image, as a cold start publishes them.
    pub(crate) fn take_over<D: ModuleCode>(&mut self, old: &NativeProgram<'_, D>, now: Duration) {
        keep_shared(&mut self.inputs, &old.inputs);
        keep_shared(&mut self.outputs, &old.outputs);
        // The values at the hierarchical addresses both programs bind.
        for (position, key) in self.hierarchical_keys.iter().enumerate() {
            let address = key.address(&self.hierarchical_paths);
            if let Some(held) = old
                .hierarchical_keys
                .iter()
                .position(|running| running.address(&old.hierarchical_paths) == address)
            {
                let (slot, held) = (position * HIERARCHICAL_SLOT, held * HIERARCHICAL_SLOT);
                self.hierarchical[slot..slot + HIERARCHICAL_SLOT]
                    .copy_from_slice(&old.hierarchical[held..held + HIERARCHICAL_SLOT]);
            }
        }
        // Each program's task names lie in its own image.
        let image = Image::over(self.bytes.as_slice(), &self.shape);
        let running_image = old.image();
        for task in self.tasks.iter_mut() {
            let name = image.string(task.name).unwrap_or("");
            task.state = old
                .tasks
                .iter()
                .find(|running| {
                    running_image
                        .string(running.name)
                        .is_some_and(|running| running.eq_ignore_ascii_case(name))
                })
                .map_or_else(
                    || TaskState::new(now, task.interval),
                    |running| running.state.clone(),
                );
        }
        self.live = old.live;
        // The programs without a task run at the resource's cycle interval as before (§8.2).
        self.cycle_interval = old.cycle_interval;
        // The candidate holds the running program's values, so that its next restart gives the
        // variables marked `noinit` back what they hold (§6.7), and its instances, which have lived
        // when the running program's had, so that its next restart leaves them first.
        self.started = old.started;
        self.ran = old.ran;
        // The candidate's markers start where the running program left them; a `TIME` there that
        // the image cannot hold leaves its byte as it was, which the next scan's publication
        // refuses.
        let _ = self.publish_markers();
    }
}

/// Copies the bytes `old` and `new` both have into `new`.
fn keep_shared(new: &mut [u8], old: &[u8]) {
    let shared = new.len().min(old.len());
    new[..shared].copy_from_slice(&old[..shared]);
}
