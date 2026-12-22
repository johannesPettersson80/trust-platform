//! The exchange point of a cycle (specification 44 NX-26): the exchange of each family, in the order
//! of `FAMILIES`, and then the publication of what they staged (NX-28).

use trust_plc_abi::library::{exchange, part, reason};

use super::{Invocation, LibraryCode, LibraryFault, Program, Staged};
use crate::cycle::CycleHooks;
use crate::fault::LibraryPart;
use crate::native::fault_place::RaisedFault;
use crate::native::memory::ProgramMemory;
use crate::value::Duration;

/// Where the kernel makes visible what the families staged (NX-28): the link registry and the event
/// store.
pub trait Publication {
    /// Begins a publication, whose events carry the logical time `time`. `first` is that of a
    /// program's first exchange point since it started or since an online change, where the families
    /// stage the state of every link they serve: its end removes the links that families staged
    /// before it and that none staged again, with their traffic.
    fn begin(&mut self, first: bool, time: Duration);

    /// Makes `record` visible, of the family with the index `family` in `FAMILIES`.
    fn record(&mut self, family: u32, record: Staged<'_>);

    /// Ends the publication.
    fn end(&mut self);
}

/// The publication of a runtime without a link registry and an event store.
pub struct Nowhere;

impl Publication for Nowhere {
    fn begin(&mut self, _first: bool, _time: Duration) {}
    fn record(&mut self, _family: u32, _record: Staged<'_>) {}
    fn end(&mut self) {}
}

/// A fault of library code in the program (NX-32).
#[derive(Clone, Debug, PartialEq)]
pub struct FamilyFault {
    /// The index of its family in `FAMILIES`.
    pub family: u32,
    /// The part that ended with it.
    pub part: LibraryPart,
    /// The instance that it concerns, and what happened.
    pub fault: LibraryFault,
}

impl FamilyFault {
    /// The fault as the kernel records it, for a runtime's fault record and a cycle trace.
    #[must_use]
    pub const fn raised(&self) -> RaisedFault {
        RaisedFault::Library {
            code: self.fault.code,
            part: self.part,
            family: self.family,
            instance: self.fault.instance,
        }
    }
}

impl LibraryCode {
    /// Whether the next exchange point has anything to do: a program without a family has only its
    /// first, which lets the links of the program before it go.
    #[must_use]
    pub fn exchanges(&self) -> bool {
        self.families() > 0 || self.first != 0
    }

    /// The exchange point of the cycle with the logical time `time`, at `now_ns` on the runtime's
    /// monotonic clock (NX-26), while the operations are quiesced: the faults that ended operations
    /// take effect, then every family exchanges with the program of `memory`, and what the families
    /// staged is published. `hooks` get each change that an exchange makes in the program, while a
    /// cycle trace records, and give the publication its place.
    ///
    /// # Errors
    ///
    /// The watchdog's fault of an operation whose call did not return (NX-33) or the first fault of
    /// an operation since the last quiescing, with which no family exchanges, or else the fault of
    /// the first exchange that ends with one, after which no other does. Nothing is published then,
    /// and what was staged waits for the drain.
    pub fn exchange_point(
        &mut self,
        memory: &mut dyn ProgramMemory,
        now_ns: i64,
        time: Duration,
        hooks: &mut dyn CycleHooks,
    ) -> Result<(), FamilyFault> {
        self.decide_operations(hooks)?;
        if !self.exchanges() {
            return Ok(());
        }
        for (index, family) in (0..).zip(&mut self.families) {
            let invocation = Invocation {
                part: part::EXCHANGE,
                call: self.first,
                instance: None,
                now_ns,
                logical_ns: time.as_nanos(),
            };
            let program = Program {
                memory: &mut *memory,
                names: &mut self.names,
                hooks: &mut *hooks,
            };
            let Some(own) = &mut family.memory else {
                continue;
            };
            let returned = own
                .family()
                .call(family.exchange, invocation, Some(program))
                .map_err(|fault| FamilyFault {
                    family: index,
                    part: LibraryPart::Exchange,
                    fault,
                })?;
            if returned.wake {
                family.reasons |= reason::WAKE;
            }
            if self.first & exchange::FIRST_SINCE_START != 0 {
                family.reasons |= reason::FIRST;
            }
        }
        let mut nowhere = Nowhere;
        let publication = hooks.publication().unwrap_or(&mut nowhere);
        self.publish(self.first != 0, time, publication);
        self.first = 0;
        Ok(())
    }

    /// The drain of a stop, a restart or a removal of the program, at the resource's logical time
    /// `time` then (NX-28): the publication of everything that the families still hold.
    pub fn drain(&mut self, time: Duration, publication: &mut dyn Publication) {
        self.publish(false, time, publication);
    }

    /// Makes the records of every queue visible, the families in the order of `FAMILIES` and each
    /// one's records in the order they were staged, and empties the queues.
    fn publish(&mut self, first: bool, time: Duration, publication: &mut dyn Publication) {
        publication.begin(first, time);
        for (index, family) in (0..).zip(&mut self.families) {
            let Some(memory) = &mut family.memory else {
                continue;
            };
            let mut family = memory.family();
            for record in family.staged() {
                publication.record(index, record);
            }
            family.empty_queue();
        }
        publication.end();
    }
}

#[cfg(test)]
#[path = "exchange_tests.rs"]
pub(super) mod tests;
