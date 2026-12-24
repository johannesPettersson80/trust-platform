//! The program of an online change takes over from the running one (specification 44 §12.3, steps
//! 4 and 5). It lives here, outside `native::program`, so that this code, which runs once at a
//! boundary, is no part of the scan path that the C6 keeps in RAM (`ld/rwtext_hook.x`).

use alloc::vec::Vec;

use smol_str::SmolStr;

use super::{lifecycle, ChangeReport, Tables};
use crate::error::RuntimeError;
use crate::io_image::HIERARCHICAL_SLOT;
use crate::native::image::BIND_TIME_MILLIS;
use crate::native::program::{process_image, ModuleCode, NativeProgram};
use crate::task::TaskState;
use crate::value::Duration;

impl<C: ModuleCode> NativeProgram<'_, C> {
    /// Makes this program, built from its image with its module where the CPU runs it, the
    /// replacement of `old` at the logical time `now`. Under the CODESYS profiles, whose images
    /// have change entries, `old`'s change-exit entries of the variables the change copies or drops
    /// run first; then this program's areas take their starting memory and its change-start and
    /// change-init entries of the copied and the added variables run; an image without change
    /// entries runs its cold-init entry instead (§6.7). Then the running program's values are
    /// carried into its areas (§12.2), its change-reinit entries of the copied variables run, the
    /// images the drivers fill and drive keep the bytes both programs have, each task takes the
    /// schedule of the running program's task of the same name, and the variables located at `%M`
    /// are published (§12.3, step 4). Returns the events of the variables that did not go on with
    /// the running value as it was, and the faults of the change entries, which do not stop the
    /// change (specification 10 §4.8).
    ///
    /// # Errors
    ///
    /// The refusal of a program built with other conversion rules than `old`, which a running
    /// runtime keeps (specification 07 §2.10), the fault of the cold-init entry, the error of a
    /// table that does not read, or a marker publication error. `old` then has the variables and the
    /// process images from before the change; a change that can be refused after `old`'s change-exit
    /// entries ran is refused before the first of them when no memory is left to undo them. The caller
    /// drops this program.
    pub fn change_from<D: ModuleCode>(
        &mut self,
        old: &mut NativeProgram<'_, D>,
        now: Duration,
    ) -> Result<ChangeReport, RuntimeError> {
        crate::native::image::same_conversion_rules(old.image().header(), self.image().header())?;
        let calls = lifecycle::calls(&Tables::of(old.image())?, &Tables::of(self.image())?)?;
        // Only the exits write the running program. What follows them can refuse the change in two
        // cases: the cold-init entry faults, or a TIME does not fit its marker address. Another change
        // needs no copy, for which a chip may have no memory.
        let refusable = calls.start.is_none()
            || self
                .bindings
                .iter()
                .any(|binding| binding.image == 3 && binding.codec == BIND_TIME_MILLIS);
        let before = if calls.exits.is_empty() || !refusable {
            None
        } else {
            let areas = old.copied_areas().ok_or_else(|| {
                RuntimeError::InvalidConfig(SmolStr::new_static(
                    "the device has no memory left to undo the FB_exit calls if the online change is \
                     refused; download the program instead",
                ))
            })?;
            Some((areas, old.cx.fault))
        };
        self.apply_change(old, now, calls).inspect_err(|_| {
            if let Some((areas, fault)) = before {
                for (area, saved) in old.areas.iter_mut().zip(areas) {
                    *area = saved;
                }
                old.cx.fault = fault;
            }
        })
    }

    fn apply_change<D: ModuleCode>(
        &mut self,
        old: &mut NativeProgram<'_, D>,
        now: Duration,
        calls: lifecycle::Calls,
    ) -> Result<ChangeReport, RuntimeError> {
        let mut faults = Vec::new();
        let mut record = |result: Result<(), RuntimeError>| {
            if let Err(fault) = result {
                faults.push(fault);
            }
        };
        for entry in calls.exits {
            record(old.call(entry, u32::MAX, now, None));
        }
        // Before this program's first call: a pointer kept from a call that has ended then names no
        // variable of a later call, whichever program made either (§7.3).
        self.cx.next_number = old.cx.next_number;
        match calls.start {
            Some(start) => {
                self.start_replacement_memory()?;
                record(self.call(start, u32::MAX, now, None));
                for entry in calls.inits {
                    record(self.call(entry, u32::MAX, now, None));
                }
            }
            None => self.start_as_replacement(now)?,
        }
        let events = self.carry_from(old)?;
        for entry in calls.reinits {
            record(self.call(entry, u32::MAX, now, None));
        }
        self.take_over(old, now)?;
        Ok(ChangeReport { events, faults })
    }

    /// The program's own areas take their starting memory and its cold-init entry runs at `now`,
    /// as at a cold restart (§6.7); its process images keep what they hold.
    ///
    /// # Errors
    ///
    /// The fault of the cold-init entry, or the error of an area table that does not read.
    fn start_as_replacement(&mut self, now: Duration) -> Result<(), RuntimeError> {
        self.start_replacement_memory()?;
        if let Some(entry) = self.cold {
            self.call(entry, u32::MAX, now, None)?;
        }
        Ok(())
    }

    /// The program's own areas take their starting memory, in which the variables whose addresses
    /// overlap hold one value (§7.7); its process images keep what they hold (§12.3, step 4).
    ///
    /// # Errors
    ///
    /// The error of an area table that does not read.
    fn start_replacement_memory(&mut self) -> Result<(), RuntimeError> {
        self.start_memory(|id| !process_image(id), &[])?;
        self.settle_start(&[]);
        Ok(())
    }

    /// Takes over from `old` at the logical time `now`: the images the drivers fill and drive keep
    /// the bytes both programs have, each task takes the schedule of `old`'s task of the same name,
    /// compared without regard to case, while a new task counts its first activation from `now`
    /// (decision OC-2), the tasks are live when `old`'s were, and the variables located at `%M` are
    /// published into the marker image, as a cold start publishes them.
    ///
    /// # Errors
    ///
    /// The error of a marker that cannot hold its variable's value.
    fn take_over<D: ModuleCode>(
        &mut self,
        old: &NativeProgram<'_, D>,
        now: Duration,
    ) -> Result<(), RuntimeError> {
        // The values at the hierarchical addresses both programs bind.
        for (key, slot) in self.hierarchical_keys.iter() {
            if let Some((_, held)) = old
                .hierarchical_keys
                .iter()
                .find(|(running, _)| running == key)
            {
                self.hierarchical[*slot..*slot + HIERARCHICAL_SLOT]
                    .copy_from_slice(&old.hierarchical[*held..*held + HIERARCHICAL_SLOT]);
            }
        }
        self.publish_markers()?;
        keep_shared(&mut self.inputs, &old.inputs);
        keep_shared(&mut self.outputs, &old.outputs);
        for task in &mut self.tasks {
            task.state = old
                .tasks
                .iter()
                .find(|running| running.name.eq_ignore_ascii_case(&task.name))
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
        Ok(())
    }
}

/// Copies the bytes `old` and `new` both have into `new`.
fn keep_shared(new: &mut [u8], old: &[u8]) {
    let shared = new.len().min(old.len());
    new[..shared].copy_from_slice(&old[..shared]);
}
