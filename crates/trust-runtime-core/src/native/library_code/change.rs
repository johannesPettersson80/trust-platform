//! An online change of a program with library code (specification 44 NX-29): which instance of the
//! changed program continues which of the running one, the state that goes on, and what the running
//! program's library code stages for the end of what nothing continues. Library code runs only while the
//! change is prepared, so that it can refuse the change and never fail the swap.

use alloc::format;
use alloc::vec::Vec;
use core::fmt::Display;
use core::ops::Range;

use trust_plc_abi::kernel::LibEntry;
use trust_plc_abi::library::{exchange, lifecycle, part, reason};

use super::lifecycle::{watched, CallWatch};
use super::{Family, FamilyCode, FamilyMemory, Invocation, LibraryCode, LibraryFault, Publication};
use crate::error::RuntimeError;
use crate::native::change::reserve;
use crate::native::image::{FamilyRecord, Image, InstanceRecord, KindRecord, Table, NONE};
use crate::native::values::{damaged, Types};
use crate::value::Duration;

impl LibraryCode {
    /// Prepares an online change to this library code, of the program of the image `to`, from `running`,
    /// of the running program of the image `from`, at `now_ns` on the runtime's monotonic clock, while
    /// the operations are quiesced (NX-29). Each instance that goes on gets the running one's state,
    /// converted for a new version of it, and this program's families number their instances anew. Then
    /// the running program's families stage how the instances that nothing continues end, and those that
    /// this program does not have stop. `watch` times each call.
    ///
    /// # Errors
    ///
    /// The refusal of the change, with the family and the reason: a fault of an operation that `running`
    /// holds, records of another layout, a missing conversion, or a fault of one of these calls. The
    /// caller drops this library code then, and `running` is as it was after [`Self::change_refused`].
    pub fn prepare_change(
        &mut self,
        to: &Image<'_>,
        running: &mut Self,
        from: &Image<'_>,
        now_ns: i64,
        watch: &dyn CallWatch,
    ) -> Result<(), RuntimeError> {
        running.queues(|family| family.queue.mark());
        let change = Change {
            to: Tables::of(to)?,
            from: Tables::of(from)?,
            now_ns,
            watch,
        };
        change.prepare(self, running)
    }

    /// Drops what this library code, the running program's, staged for the online change that
    /// [`Self::prepare_change`] refused, or prepared and that was refused after it.
    pub fn change_refused(&mut self) {
        self.queues(|family| family.queue.back_to_mark());
    }

    /// The swap of an online change that [`Self::prepare_change`] prepared (NX-29): this library code
    /// takes the place of `running`, whose staged records are published at `time`, the logical time of the
    /// program's last scan. This program's operations are to run at once, and its next exchange point is
    /// the first since the change; `running` runs nothing more.
    pub fn take_over(
        &mut self,
        running: &mut Self,
        time: Duration,
        publication: &mut dyn Publication,
    ) {
        running.publish(false, time, publication);
        self.first = running.first | exchange::FIRST_SINCE_CHANGE;
        self.running = core::mem::take(&mut running.running);
        // The operations of a program that no exchange point has reached yet wait for the first.
        let reasons = if self.running { reason::FIRST } else { 0 };
        for family in &mut self.families {
            family.reasons = reasons;
        }
        // What the renumbering staged: handles to close, of which no system family gives any yet (NX-30).
        self.queues(|family| family.empty_queue());
    }

    /// Does `with` to each family, but for one whose operation has not returned.
    fn queues(&mut self, with: impl Fn(&mut Family<'_>)) {
        for memory in self.families.iter_mut().flat_map(|one| &mut one.memory) {
            with(&mut memory.family());
        }
    }
}

/// The preparation of one change.
struct Change<'i, 'w> {
    to: Tables<'i>,
    from: Tables<'i>,
    now_ns: i64,
    watch: &'w dyn CallWatch,
}

impl Change<'_, '_> {
    fn prepare(&self, new: &mut LibraryCode, old: &mut LibraryCode) -> Result<(), RuntimeError> {
        if let Some(held) = old.held.first() {
            let why = Ended("its operation", &held.fault);
            return Err(self.from.refusal(held.family, &why));
        }
        let instances = self.to.instances()?;
        let mut held = Held::of(self.from.instances()?)?;
        let mut carried = Vec::new();
        reserve(&mut carried, new.families.len())?;
        for (index, family) in (0..).zip(&mut new.families) {
            if let Some(origin) = self.from.find(self.to.names(index)?)? {
                let instances = instances.iter().filter(|one| one.family == index);
                continue_instances(family, instances, origin, &mut held);
                carried.push((index, origin));
            }
        }
        for &(index, origin) in &carried {
            let family = &mut new.families[index as usize];
            self.carry_state(index, family, origin, &mut old.families[origin as usize])?;
        }
        for (index, _) in carried {
            let family = &mut new.families[index as usize];
            let renumber = self.invocation(part::EXCHANGE, exchange::RENUMBER, None);
            self.call(&mut family.memory, family.exchange, renumber)
                .map_err(|fault| self.to.refusal(index, &Ended("its renumbering", &fault)))?;
        }
        // The run of a program that no exchange point has reached yet has nothing to end.
        if old.running {
            self.end_what_goes(old, &instances, held)?;
        }
        Ok(())
    }

    /// Gives the family `index` of the changed program the state of the running program's family
    /// `origin`, which it continues: the shared record and the record of each instance that goes on,
    /// copied, or converted from a version that the family converts from (NX-23).
    fn carry_state(
        &self,
        index: u32,
        family: &mut FamilyCode,
        origin: u32,
        running: &mut FamilyCode,
    ) -> Result<(), RuntimeError> {
        let refused = |why: &dyn Display| Err(self.to.refusal(index, why));
        let (to, from) = (self.to.family(index)?, self.from.family(origin)?);
        let (Some(memory), Some(running)) = (&mut family.memory, &mut running.memory) else {
            return refused(&NOT_RETURNED);
        };
        if to.version == from.version {
            let layout = |one: &FamilyRecord| (one.shared_bytes, one.instance_bytes, one.alignment);
            if layout(&to) != layout(&from) {
                let version = to.version;
                return refused(&format!(
                    "the records of its state have another layout, though their version is still {version}"
                ));
            }
            memory.copy_state(running);
            return Ok(());
        }
        let converts = to.converts_from != NONE && from.version >= to.converts_from;
        if !converts || from.version > to.version {
            return refused(&format!(
                "it does not convert its state from the version {} to the version {}",
                from.version, to.version
            ));
        }
        let convert = self.invocation(part::LIFECYCLE, lifecycle::CONVERT, None);
        let previous = (&*running.family().state, from.version);
        let converted = watched(self.watch, || {
            let converting = memory.family().converting(previous);
            converting.call(family.lifecycle, convert, None)
        });
        converted.or_else(|fault| refused(&Ended("the conversion of its state", &fault)))
    }

    /// Has the running program's families stage how each instance in `held` that nothing continues ends:
    /// first those whose path the changed program's `instances` hold too, in the order of those, and then
    /// the others, in the order of their paths. The families that the changed program does not have then
    /// stop, in the order of `FAMILIES`.
    fn end_what_goes(
        &self,
        old: &mut LibraryCode,
        instances: &[Instance<'_>],
        mut held: Held<'_>,
    ) -> Result<(), RuntimeError> {
        for instance in instances {
            while let Some(gone) = held.take(instance.path, |_| true) {
                self.retire(old, &gone)?;
            }
        }
        for gone in held.rest() {
            self.retire(old, gone)?;
        }
        for (index, family) in (0..).zip(&mut old.families) {
            if self.to.find(self.from.names(index)?)?.is_none() {
                let stop = self.invocation(part::LIFECYCLE, lifecycle::STOP, None);
                self.call(&mut family.memory, family.lifecycle, stop)
                    .map_err(|fault| self.from.refusal(index, &Ended("its Stop", &fault)))?;
            }
        }
        Ok(())
    }

    /// Has its family stage how `instance` of the running program ends.
    fn retire(&self, old: &mut LibraryCode, instance: &Instance<'_>) -> Result<(), RuntimeError> {
        let family = &mut old.families[instance.family as usize];
        let retire = self.invocation(part::LIFECYCLE, lifecycle::RETIRE, Some(instance.number));
        self.call(&mut family.memory, family.lifecycle, retire)
            .map_err(|fault| {
                let what = format!("the end of the instance '{}'", instance.path);
                self.from.refusal(instance.family, &Ended(&what, &fault))
            })
    }

    fn invocation(&self, part: u32, call: u32, instance: Option<u32>) -> Invocation {
        Invocation {
            part,
            call,
            instance,
            now_ns: self.now_ns,
            logical_ns: 0,
        }
    }

    /// Calls `entry` of the family of `memory` under the watch, without the program.
    fn call(
        &self,
        memory: &mut Option<FamilyMemory>,
        entry: LibEntry,
        invocation: Invocation,
    ) -> Result<(), LibraryFault> {
        let memory = memory.as_mut().ok_or_else(LibraryFault::overdue)?;
        watched(self.watch, || memory.family().call(entry, invocation, None))
    }
}

/// Notes for each of `instances`, those of the changed program's `family`, which of the running
/// program's family `origin` it continues: the one of the same path and kind, and of several with one
/// path (NX-24) the first that none before it continues.
fn continue_instances<'n>(
    family: &mut FamilyCode,
    instances: impl Iterator<Item = &'n Instance<'n>>,
    origin: u32,
    held: &mut Held<'_>,
) {
    let Some(memory) = &mut family.memory else {
        return;
    };
    let continues = memory.family().continues;
    for one in instances {
        let same = |other: &Instance<'_>| other.family == origin && other.kind == one.kind;
        if let Some(running) = held.take(one.path, same) {
            continues[one.number as usize] = running.number.to_ne_bytes();
        }
    }
}

/// Why a family whose operation the supervisor has declared hung refuses a change (NX-33).
const NOT_RETURNED: &str = "a call of its operation has not returned";

/// Why a call of library code refuses a change: what ended, and its fault.
struct Ended<'a>(&'a str, &'a LibraryFault);

impl Display for Ended<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{} ended with '{}'", self.0, self.1.error)
    }
}

/// An instance of a program's library code, by what it keeps in every image of the program.
#[derive(Clone, Copy)]
struct Instance<'i> {
    path: &'i str,
    /// Its family's index in `FAMILIES`, and its number there.
    family: u32,
    number: u32,
    /// The name of its kind's type, by which two images' kinds are the same (NX-24).
    kind: &'i str,
}

/// The running program's instances, in the order of their paths compared byte by byte and of one path in
/// the order of `INSTANCES`: those that the change has not decided on yet are open.
struct Held<'i> {
    instances: Vec<Instance<'i>>,
    open: Vec<bool>,
}

impl<'i> Held<'i> {
    fn of(mut instances: Vec<Instance<'i>>) -> Result<Self, RuntimeError> {
        instances.sort_unstable_by_key(|one| (one.path, one.family, one.number));
        let mut open = Vec::new();
        reserve(&mut open, instances.len())?;
        open.resize(instances.len(), true);
        Ok(Self { instances, open })
    }

    /// Takes the first open instance at `path` that is `wanted`.
    fn take(&mut self, path: &str, wanted: impl Fn(&Instance<'i>) -> bool) -> Option<Instance<'i>> {
        let first = self.instances.partition_point(|one| one.path < path);
        let at_path = self.instances[first..]
            .iter()
            .take_while(|one| one.path == path);
        let (place, found) = (first..)
            .zip(at_path)
            .find(|&(place, one)| self.open[place] && wanted(one))?;
        let found = *found;
        self.open[place] = false;
        Some(found)
    }

    /// The open instances.
    fn rest(&self) -> impl Iterator<Item = &Instance<'i>> {
        let open = self.instances.iter().zip(&self.open);
        open.filter_map(|(instance, open)| open.then_some(instance))
    }
}

/// The tables of one program's library code.
struct Tables<'i> {
    image: Image<'i>,
    /// `None` for a program that uses no library code.
    families: Option<Table<'i, FamilyRecord>>,
}

impl<'i> Tables<'i> {
    fn of(image: &Image<'i>) -> Result<Self, RuntimeError> {
        let families = image.has_library_code().then(|| image.table()).transpose();
        Ok(Self {
            image: *image,
            families: families.map_err(|_| damaged("family table"))?,
        })
    }

    fn families(&self) -> Range<u32> {
        0..self.families.as_ref().map_or(0, Table::len)
    }

    fn family(&self, index: u32) -> Result<FamilyRecord, RuntimeError> {
        let families = self.families.as_ref();
        families
            .and_then(|families| families.get(index))
            .ok_or_else(|| damaged("family table"))
    }

    fn string(&self, offset: u32) -> Result<&'i str, RuntimeError> {
        let string = self.image.string(offset);
        string.ok_or_else(|| damaged("string pool"))
    }

    /// The library and the name of the family `index`.
    fn names(&self, index: u32) -> Result<[&'i str; 2], RuntimeError> {
        let family = self.family(index)?;
        Ok([self.string(family.library)?, self.string(family.name)?])
    }

    /// The index of the family with the library and the name `names`.
    fn find(&self, names: [&str; 2]) -> Result<Option<u32>, RuntimeError> {
        for index in self.families() {
            if self.names(index)? == names {
                return Ok(Some(index));
            }
        }
        Ok(None)
    }

    /// Every instance, in the order of `INSTANCES`.
    fn instances(&self) -> Result<Vec<Instance<'i>>, RuntimeError> {
        let mut instances = Vec::new();
        if self.families().is_empty() {
            return Ok(instances);
        }
        let unread = |_| damaged("instance table");
        let records = self.image.table::<InstanceRecord>().map_err(unread)?;
        let kinds = self.image.table::<KindRecord>().map_err(unread)?;
        let types = Types::of(&self.image)?;
        reserve(&mut instances, records.len() as usize)?;
        for (index, record) in (0..).zip(records.iter()) {
            let family = self.family(record.family)?;
            let kind = kinds
                .get(family.first_kind.wrapping_add(record.kind))
                .ok_or_else(|| damaged("kind table"))?;
            instances.push(Instance {
                path: self.string(record.path)?,
                family: record.family,
                number: family.number_of(index),
                kind: self.string(types.get(kind.type_index)?.name)?,
            });
        }
        Ok(instances)
    }

    /// The refusal of the change by the family `index`, for the reason `why`.
    fn refusal(&self, index: u32, why: &dyn Display) -> RuntimeError {
        match self.names(index) {
            Ok([library, name]) => RuntimeError::InvalidConfig(
                format!("the family '{name}' of the library '{library}' refuses the change: {why}")
                    .into(),
            ),
            Err(unread) => unread,
        }
    }
}

#[cfg(test)]
#[path = "change_tests.rs"]
mod tests;
