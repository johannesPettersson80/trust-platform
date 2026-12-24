//! The Live Values queues: the pending writes, the active forces and their rules
//! (specification 11, "Live Values"; specification 34 §4.3.1).
//!
//! The structure is plain: no lock, no clock and no operating-system dependency, so a chip
//! runtime can hold it too. The composing debugger owns the lock and reports a refusal; these
//! queues own the rules. A write or force to a target that is already queued replaces it in
//! place and is never refused; a new target past [`REQUEST_QUEUE_CAPACITY`] is refused with
//! [`RequestQueueFull`] and changes nothing.

use alloc::vec::Vec;

use smol_str::SmolStr;
use trust_runtime_core::io_address::IoAddress;
use trust_runtime_core::memory::{FrameId, Generation, InstanceId};
use trust_runtime_core::trace::ChangeSource;
use trust_runtime_core::value::Value;

/// Entries each bounded queue holds before it refuses a new request: pending one-shot I/O
/// writes, pending variable writes, pending lvalue writes, active I/O forces and active variable
/// forces (specification 34 §4.3.1, specification 11 "request queue full").
pub const REQUEST_QUEUE_CAPACITY: usize = 1_024;

/// A control request refused because its bounded queue is full. Its text is the stable control
/// error `request queue full`, and the refused request changes nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RequestQueueFull;

impl core::fmt::Display for RequestQueueFull {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("request queue full")
    }
}

/// The destination of a pending variable write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PendingVarTarget {
    /// A global variable by name.
    Global(SmolStr),
    /// A retained global variable by name.
    Retain(SmolStr),
    /// A field of the instance with this identity in this installation generation.
    Instance(Generation, InstanceId, SmolStr),
    /// A local of the frame with this identity and this name.
    Local(FrameId, SmolStr),
}

/// A pending variable write: the target and the value to apply at the next cycle boundary.
#[derive(Debug, Clone)]
pub struct PendingVarWrite {
    /// The write's target.
    pub target: PendingVarTarget,
    /// The value to write.
    pub value: Value,
    /// Where the write came from, which a cycle trace records (specification 48 Appendix C, C.6).
    pub source: ChangeSource,
}

/// The destination of an active variable force.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ForcedVarTarget {
    /// A global variable by name.
    Global(SmolStr),
    /// A retained variable by name.
    Retain(SmolStr),
    /// A field of the instance with this identity in this installation generation; the scan
    /// boundary rejects the force once another generation is installed (spec 34 §4.3.1).
    Instance(Generation, InstanceId, SmolStr),
}

/// An active variable force: the target and the value it is held at.
#[derive(Debug, Clone)]
pub struct ForcedVar {
    /// The forced target.
    pub target: ForcedVarTarget,
    /// The value the target is held at.
    pub value: Value,
}

/// An owned copy of the active forces at one moment.
#[derive(Debug, Clone)]
pub struct ForcedSnapshot {
    /// Active variable forces, in the order they were first forced.
    pub vars: Vec<ForcedVar>,
    /// Active I/O forces, in the order they were first forced.
    pub io: Vec<(IoAddress, Value)>,
}

/// The pending writes and active forces of one control surface.
///
/// A write or force to a target that is already queued replaces it in place; a `Vec` keeps the
/// position of the first request, so the drain order of the other targets is unchanged. A new
/// target past [`REQUEST_QUEUE_CAPACITY`] is refused with [`RequestQueueFull`] and queues
/// nothing. The one-shot I/O and lvalue queues keep repeated entries in arrival order, because
/// each request is a separate write (specification 11, "Live Values"; specification 34 §4.3.1).
///
/// It carries no lock; the composing debugger holds it inside its locked state.
#[derive(Debug, Clone, Default)]
pub struct LiveValueQueues {
    /// One-shot I/O writes, in arrival order; a repeated address is kept as a separate write.
    pub io_writes: Vec<(IoAddress, Value)>,
    /// Where each write of `io_writes` came from, at the same index, which a cycle trace records
    /// (specification 48 Appendix C, C.6); a write without one is the control link's.
    pub io_write_sources: Vec<ChangeSource>,
    /// Pending variable writes; a write to a target already here replaces it in place.
    pub pending_var_writes: Vec<PendingVarWrite>,
    /// Active variable forces; a force to a target already here replaces it in place.
    pub forced_vars: Vec<ForcedVar>,
    /// Active I/O forces; a force to an address already here replaces it in place.
    pub forced_io: Vec<(IoAddress, Value)>,
    /// The forces that held before the changes in `force_changes` gave their targets another value.
    /// They come back when the program refuses that value (specification 11 §6.9.2). The first change
    /// after a cycle start frees them, outside a scan (specification 34 MEM-09).
    replaced_vars: Vec<ForcedVar>,
    replaced_io: Vec<(IoAddress, Value)>,
    /// The forces set or released since the last cycle start, in the order they were, which the
    /// cycle start reports once (specification 48 RU-59); at most [`FORCE_CHANGES_CAPACITY`].
    pub force_changes: Vec<ForceChange>,
    /// The force changes the last cycle start reported. A scan frees no memory (specification 34
    /// MEM-09), so the cycle start sets them aside here, and the next force change, which comes
    /// outside a scan, frees them.
    retired_force_changes: Vec<ForceChange>,
    /// Whether force changes past [`FORCE_CHANGES_CAPACITY`] were not kept since the last cycle
    /// start.
    pub force_changes_lost: bool,
    /// Whether a force can change while a cycle runs: [`Self::begin_cycle`] was called.
    changes_come_in_a_cycle: bool,
    /// The forces that the running cycle started with, once one of them changed since.
    cycle_forces: Option<ForcedSnapshot>,
    /// The forces of an earlier cycle, set aside as `retired_force_changes` are.
    retired_forces: Option<ForcedSnapshot>,
}

/// The most force changes kept between two cycle starts: as many as forces can be active.
pub const FORCE_CHANGES_CAPACITY: usize = 2 * REQUEST_QUEUE_CAPACITY;

/// A force set or released, which a cycle trace records once, before the cycle it takes effect in
/// (specification 48 RU-59).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ForceChange {
    /// A variable force set, or set to another value.
    VariableSet(ForcedVarTarget),
    /// A variable force released.
    VariableReleased(ForcedVarTarget),
    /// An address force set, or set to another value.
    AddressSet(IoAddress),
    /// An address force released.
    AddressReleased(IoAddress),
}

/// Keeps `change` in `changes`, or notes it lost past [`FORCE_CHANGES_CAPACITY`].
fn note_force_change(changes: &mut Vec<ForceChange>, lost: &mut bool, change: ForceChange) {
    if changes.len() < FORCE_CHANGES_CAPACITY {
        changes.push(change);
    } else {
        *lost = true;
    }
}

impl LiveValueQueues {
    /// Empty queues.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether no write is queued and no force is active, so applying the queues changes nothing
    /// (checklist P1-6).
    #[must_use]
    pub fn is_idle(&self) -> bool {
        self.io_writes.is_empty()
            && self.pending_var_writes.is_empty()
            && self.forced_vars.is_empty()
            && self.forced_io.is_empty()
            && self.force_changes.is_empty()
            && !self.force_changes_lost
    }

    /// Begins a cycle, or what follows a hold in one, for a runtime whose requests come while a cycle
    /// runs: the forces of now hold until the next call, whatever is asked for meanwhile. So a cycle
    /// has one set of forces from its start to its outputs, the one that a trace has for it
    /// (specification 10 §4.7; specification 48 RU-59). A chip takes its requests between two cycles,
    /// or in a hold, whose end takes them in, and needs no call.
    pub fn begin_cycle(&mut self) {
        self.changes_come_in_a_cycle = true;
        // A scan frees no memory (specification 34 MEM-09). The change that kept these forces freed the
        // ones set aside before them.
        if let Some(forces) = self.cycle_forces.take() {
            self.retired_forces = Some(forces);
        }
    }

    /// The forces that hold in the running cycle: the variables' and the addresses'.
    #[must_use]
    pub fn cycle_forces(&self) -> (&[ForcedVar], &[(IoAddress, Value)]) {
        match &self.cycle_forces {
            Some(forces) => (&forces.vars, &forces.io),
            None => (&self.forced_vars, &self.forced_io),
        }
    }

    /// Whether a force was released since the running cycle started, and none is left: the cycle still
    /// holds it, and the next one has no force.
    #[must_use]
    pub fn last_force_ends_with_the_cycle(&self) -> bool {
        let (vars, io) = self.cycle_forces();
        self.forced_vars.is_empty()
            && self.forced_io.is_empty()
            && !(vars.is_empty() && io.is_empty())
    }

    /// Before a force changes, outside the scan: keeps the running cycle's forces for the rest of the
    /// cycle, unless an earlier change did.
    fn keep_cycle_forces(&mut self) {
        self.retired_forces = None;
        if self.changes_come_in_a_cycle && self.cycle_forces.is_none() {
            self.cycle_forces = Some(self.forced_snapshot());
        }
    }

    /// Withdraws the variable force at `index` of the running cycle's forces, which the program
    /// refused, so that it is not applied again. One that was set to another value since stays.
    pub(super) fn withdraw_forced_var(&mut self, index: usize) {
        match &mut self.cycle_forces {
            None => {
                self.forced_vars.remove(index);
            }
            Some(forces) => {
                let refused = forces.vars.remove(index);
                self.forced_vars
                    .retain(|force| force.target != refused.target || force.value != refused.value);
            }
        }
    }

    /// Withdraws the address force at `index` of the running cycle's forces, as
    /// [`Self::withdraw_forced_var`] does.
    pub(super) fn withdraw_forced_io(&mut self, index: usize) {
        match &mut self.cycle_forces {
            None => {
                self.forced_io.remove(index);
            }
            Some(forces) => {
                let refused = forces.io.remove(index);
                self.forced_io.retain(|force| *force != refused);
            }
        }
    }

    /// Whether the variable force at `index` replaced one that held and no cycle start has taken it yet;
    /// that force is then back in its place, and the change is forgotten.
    pub(super) fn put_back_var(&mut self, index: usize) -> bool {
        if self.cycle_forces.is_some() {
            return false;
        }
        let force = &mut self.forced_vars[index];
        let earlier = self
            .replaced_vars
            .iter()
            .position(|earlier| earlier.target == force.target);
        let sets = |change: &ForceChange| matches!(change, ForceChange::VariableSet(at) if *at == force.target);
        let earlier = earlier.filter(|_| self.force_changes.iter().any(sets));
        if let Some(earlier) = earlier {
            self.force_changes.retain(|change| !sets(change));
            force.value = self.replaced_vars.swap_remove(earlier).value;
        }
        earlier.is_some()
    }

    /// The same for the force of an address, when `refuses` its value. Without a refusal it takes and frees
    /// no memory, as the start of a cycle must not (specification 34 MEM-09).
    pub(super) fn put_back_io(
        &mut self,
        index: usize,
        refuses: impl FnOnce(&IoAddress, &Value) -> bool,
    ) {
        let (address, value) = &mut self.forced_io[index];
        let replaced = |(earlier, _): &(IoAddress, Value)| earlier == address;
        let Some(earlier) = self.replaced_io.iter().position(replaced) else {
            return;
        };
        let sets =
            |change: &ForceChange| matches!(change, ForceChange::AddressSet(at) if at == address);
        if self.force_changes.iter().any(sets) && refuses(address, value) {
            self.force_changes.retain(|change| !sets(change));
            *value = self.replaced_io.swap_remove(earlier).1;
        }
    }

    /// Keeps the force change `change` until the next cycle start reports it, and frees the changes
    /// the last cycle start reported, since a force is set or released outside a scan.
    fn note_force(&mut self, change: ForceChange) {
        self.retired_force_changes.clear();
        if self.force_changes.is_empty() {
            self.replaced_vars.clear();
            self.replaced_io.clear();
        }
        note_force_change(
            &mut self.force_changes,
            &mut self.force_changes_lost,
            change,
        );
    }

    /// Sets the force changes that the cycle start has reported aside, leaving none to report: a
    /// scan frees no memory (specification 34 MEM-09), and a change can hold memory, such as an
    /// address's path, so the next force change frees them, outside a scan.
    pub fn retire_force_changes(&mut self) {
        // The change that filled `force_changes` emptied `retired_force_changes`, so the swap leaves
        // no change to report, in the memory the reported ones had.
        if self.retired_force_changes.is_empty() {
            core::mem::swap(&mut self.force_changes, &mut self.retired_force_changes);
        } else {
            self.force_changes.clear();
        }
    }

    /// Queue a one-shot I/O write, in arrival order.
    ///
    /// # Errors
    ///
    /// [`RequestQueueFull`] when the queue already holds [`REQUEST_QUEUE_CAPACITY`] writes; the
    /// refused write is not queued.
    pub fn try_enqueue_io_write(
        &mut self,
        address: IoAddress,
        value: Value,
    ) -> Result<(), RequestQueueFull> {
        self.try_enqueue_io_write_from(address, value, ChangeSource::ControlLink)
    }

    /// Queue a one-shot I/O write that comes from `source` rather than the control link, such as
    /// Control Studio's, in arrival order: a cycle trace records it with its source (specification
    /// 48 Appendix C, C.6).
    ///
    /// # Errors
    ///
    /// [`RequestQueueFull`] when the queue already holds [`REQUEST_QUEUE_CAPACITY`] writes; the
    /// refused write is not queued.
    pub fn try_enqueue_io_write_from(
        &mut self,
        address: IoAddress,
        value: Value,
        source: ChangeSource,
    ) -> Result<(), RequestQueueFull> {
        if self.io_writes.len() >= REQUEST_QUEUE_CAPACITY {
            return Err(RequestQueueFull);
        }
        // The writes queued without a source, directly into `io_writes`, are the control link's.
        self.io_write_sources
            .resize(self.io_writes.len(), ChangeSource::ControlLink);
        self.io_writes.push((address, value));
        self.io_write_sources.push(source);
        Ok(())
    }

    /// Withdraw the most recently queued one-shot I/O write of `address` with `value`, when one
    /// is queued. A caller uses it when its own checked write failed after the request was
    /// queued; a write of the same address with another value is left alone.
    pub fn withdraw_io_write(&mut self, address: &IoAddress, value: &Value) {
        if let Some(index) = self
            .io_writes
            .iter()
            .rposition(|(queued, queued_value)| queued == address && queued_value == value)
        {
            self.io_writes.remove(index);
            if index < self.io_write_sources.len() {
                self.io_write_sources.remove(index);
            }
        }
    }

    /// Take the queued one-shot I/O writes, in arrival order, leaving the queue empty.
    #[must_use]
    pub fn drain_io_writes(&mut self) -> Vec<(IoAddress, Value)> {
        self.io_write_sources.clear();
        core::mem::take(&mut self.io_writes)
    }

    /// Queue a pending variable write, replacing the earlier write to the same target in place.
    ///
    /// # Errors
    ///
    /// [`RequestQueueFull`] when `target` is not queued yet and the queue already holds
    /// [`REQUEST_QUEUE_CAPACITY`] writes; replacing a queued target is never refused.
    pub fn try_upsert_var_write(
        &mut self,
        target: PendingVarTarget,
        value: Value,
    ) -> Result<(), RequestQueueFull> {
        self.try_upsert_var_write_from(target, value, ChangeSource::ControlLink)
    }

    /// [`Self::try_upsert_var_write`] for a write that comes from `source` rather than the control
    /// link: a protocol server's, a screen's or Control Studio's.
    ///
    /// # Errors
    ///
    /// As [`Self::try_upsert_var_write`].
    pub fn try_upsert_var_write_from(
        &mut self,
        target: PendingVarTarget,
        value: Value,
        source: ChangeSource,
    ) -> Result<(), RequestQueueFull> {
        let is_new = self
            .pending_var_writes
            .iter()
            .all(|entry| entry.target != target);
        if is_new && self.pending_var_writes.len() >= REQUEST_QUEUE_CAPACITY {
            return Err(RequestQueueFull);
        }
        self.upsert_var_write(target, value, source);
        Ok(())
    }

    /// Queue the pending variable writes `writes` from `source` together, each replacing the earlier
    /// write to its target in place, or none of them (specification 11 §6.8.1, "Writing variables").
    ///
    /// # Errors
    ///
    /// [`RequestQueueFull`] when the targets that are not queued yet would take the queue past
    /// [`REQUEST_QUEUE_CAPACITY`] writes; nothing is queued then.
    pub fn try_upsert_var_writes(
        &mut self,
        writes: Vec<(PendingVarTarget, Value)>,
        source: ChangeSource,
    ) -> Result<(), RequestQueueFull> {
        let mut new: Vec<&PendingVarTarget> = Vec::new();
        for (target, _) in &writes {
            let queued = self
                .pending_var_writes
                .iter()
                .any(|entry| entry.target == *target);
            if !queued && !new.contains(&target) {
                new.push(target);
            }
        }
        if self.pending_var_writes.len() + new.len() > REQUEST_QUEUE_CAPACITY {
            return Err(RequestQueueFull);
        }
        for (target, value) in writes {
            self.upsert_var_write(target, value, source);
        }
        Ok(())
    }

    /// Take the pending variable writes, leaving the queue empty.
    #[must_use]
    pub fn drain_var_writes(&mut self) -> Vec<PendingVarWrite> {
        core::mem::take(&mut self.pending_var_writes)
    }

    /// Clear every queued write and active force, and the force changes not yet reported: a clear
    /// comes at a boundary where a recording has ended.
    pub fn clear(&mut self) {
        self.io_writes.clear();
        self.io_write_sources.clear();
        self.pending_var_writes.clear();
        self.forced_vars.clear();
        self.forced_io.clear();
        self.replaced_vars.clear();
        self.replaced_io.clear();
        self.force_changes.clear();
        self.retired_force_changes.clear();
        self.force_changes_lost = false;
        self.cycle_forces = None;
        self.retired_forces = None;
    }

    /// The value of the active variable force on `target`, when the target is forced.
    #[must_use]
    pub fn forced_var_value(&self, target: &ForcedVarTarget) -> Option<Value> {
        self.forced_vars
            .iter()
            .find(|entry| entry.target == *target)
            .map(|entry| entry.value.clone())
    }

    /// Put back the variable force that a failed checked write had replaced: `previous` is the
    /// value forced before the failed request, or `None` when the target was not forced.
    pub fn restore_var_force(&mut self, target: &ForcedVarTarget, previous: Option<Value>) {
        self.keep_cycle_forces();
        if let Some(value) = previous {
            self.upsert_forced_var(target.clone(), value);
        } else {
            self.forced_vars.retain(|entry| entry.target != *target);
            self.replaced_vars.retain(|entry| entry.target != *target);
            self.note_force(ForceChange::VariableReleased(target.clone()));
        }
    }

    /// The value of the active I/O force on `address`, when the address is forced.
    #[must_use]
    pub fn forced_io_value(&self, address: &IoAddress) -> Option<Value> {
        self.forced_io
            .iter()
            .find(|(current, _)| current == address)
            .map(|(_, value)| value.clone())
    }

    /// Put back the I/O force that a failed checked write had replaced: `previous` is the value
    /// forced before the failed request, or `None` when the address was not forced.
    pub fn restore_io_force(&mut self, address: &IoAddress, previous: Option<Value>) {
        self.keep_cycle_forces();
        if let Some(value) = previous {
            self.upsert_forced_io(address.clone(), value);
        } else {
            self.forced_io.retain(|(current, _)| current != address);
            self.replaced_io.retain(|(current, _)| current != address);
            self.note_force(ForceChange::AddressReleased(address.clone()));
        }
    }

    /// Release the active I/O force on `address`, when one is set.
    pub fn release_io(&mut self, address: &IoAddress) {
        self.keep_cycle_forces();
        let before = self.forced_io.len();
        self.forced_io.retain(|(current, _)| current != address);
        self.replaced_io.retain(|(current, _)| current != address);
        if self.forced_io.len() != before {
            self.note_force(ForceChange::AddressReleased(address.clone()));
        }
    }

    /// An owned copy of every active force, in the order the targets were first forced.
    #[must_use]
    pub fn forced_snapshot(&self) -> ForcedSnapshot {
        ForcedSnapshot {
            vars: self.forced_vars.clone(),
            io: self.forced_io.clone(),
        }
    }

    /// Set the active variable force on `target`, replacing an earlier force in place.
    ///
    /// # Errors
    ///
    /// [`RequestQueueFull`] when `target` is not forced yet and the queue already holds
    /// [`REQUEST_QUEUE_CAPACITY`] forces; re-forcing an existing target is never refused.
    pub fn try_upsert_forced_var(
        &mut self,
        target: ForcedVarTarget,
        value: Value,
    ) -> Result<(), RequestQueueFull> {
        let is_new = self.forced_vars.iter().all(|entry| entry.target != target);
        if is_new && self.forced_vars.len() >= REQUEST_QUEUE_CAPACITY {
            return Err(RequestQueueFull);
        }
        self.keep_cycle_forces();
        self.upsert_forced_var(target, value);
        Ok(())
    }

    /// Set the active I/O force on `address`, replacing an earlier force in place.
    ///
    /// # Errors
    ///
    /// [`RequestQueueFull`] when `address` is not forced yet and the queue already holds
    /// [`REQUEST_QUEUE_CAPACITY`] forces; re-forcing an existing address is never refused.
    pub fn try_upsert_forced_io(
        &mut self,
        address: IoAddress,
        value: Value,
    ) -> Result<(), RequestQueueFull> {
        let is_new = self
            .forced_io
            .iter()
            .all(|(current, _)| *current != address);
        if is_new && self.forced_io.len() >= REQUEST_QUEUE_CAPACITY {
            return Err(RequestQueueFull);
        }
        self.keep_cycle_forces();
        self.upsert_forced_io(address, value);
        Ok(())
    }

    /// Release every active variable force whose target matches `predicate`.
    pub fn clear_forced_vars(&mut self, predicate: impl Fn(&ForcedVarTarget) -> bool) {
        self.keep_cycle_forces();
        self.retired_force_changes.clear();
        self.replaced_vars.retain(|entry| !predicate(&entry.target));
        let (changes, lost) = (&mut self.force_changes, &mut self.force_changes_lost);
        self.forced_vars.retain(|entry| {
            let released = predicate(&entry.target);
            if released {
                note_force_change(
                    changes,
                    lost,
                    ForceChange::VariableReleased(entry.target.clone()),
                );
            }
            !released
        });
    }

    /// Append the pending write to `target`, or replace the earlier write to it in place.
    fn upsert_var_write(&mut self, target: PendingVarTarget, value: Value, source: ChangeSource) {
        if let Some(entry) = self
            .pending_var_writes
            .iter_mut()
            .find(|entry| entry.target == target)
        {
            entry.value = value;
            entry.source = source;
        } else {
            self.pending_var_writes.push(PendingVarWrite {
                target,
                value,
                source,
            });
        }
    }

    /// Add the active force on `target`, or replace the earlier value in place. A value that held is kept
    /// until a cycle start has taken the new one; one that was only asked for since the last is not.
    fn upsert_forced_var(&mut self, target: ForcedVarTarget, value: Value) {
        let change = ForceChange::VariableSet(target.clone());
        let held = !self.force_changes.contains(&change);
        self.note_force(change);
        let entry = self
            .forced_vars
            .iter_mut()
            .find(|entry| entry.target == target);
        let Some(entry) = entry else {
            return self.forced_vars.push(ForcedVar { target, value });
        };
        let value = core::mem::replace(&mut entry.value, value);
        if held
            && self
                .replaced_vars
                .iter()
                .all(|entry| entry.target != target)
        {
            self.replaced_vars.push(ForcedVar { target, value });
        }
    }

    /// Add the active I/O force on `address`, or replace the earlier value in place, as
    /// [`Self::upsert_forced_var`] does.
    fn upsert_forced_io(&mut self, address: IoAddress, value: Value) {
        let change = ForceChange::AddressSet(address.clone());
        let held = !self.force_changes.contains(&change);
        self.note_force(change);
        let entry = self
            .forced_io
            .iter_mut()
            .find(|(current, _)| *current == address);
        let Some((_, current)) = entry else {
            return self.forced_io.push((address, value));
        };
        let value = core::mem::replace(current, value);
        if held
            && self
                .replaced_io
                .iter()
                .all(|(replaced, _)| *replaced != address)
        {
            self.replaced_io.push((address, value));
        }
    }
}

#[cfg(test)]
mod tests;
