//! The exchange point of a cycle (specification 44 NX-26): the exchange of each family, in the order
//! of `FAMILIES`, and then the publication of what they staged (NX-28).

use alloc::vec::Vec;

use trust_plc_abi::kernel::LibEntry;
use trust_plc_abi::library::{exchange, part, reason};
use trust_plc_abi::FaultCode;

use super::{Family, Invocation, LibraryArea, LibraryFault, Names, Program, Staged};
use crate::cycle::CycleHooks;
use crate::error::RuntimeError;
use crate::fault::LibraryPart;
use crate::native::fault_place::RaisedFault;
use crate::native::image::{EntryKind, FamilyRecord, Image, ImageError, SectionId};
use crate::native::memory::ProgramMemory;
use crate::native::program::{ModuleCode, Refusal};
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

/// The library code of an installed program: its memory and its families' entries.
#[derive(Default)]
pub struct LibraryCode {
    area: LibraryArea,
    families: Vec<FamilyCode>,
    names: Names,
    /// Whether the next exchange point is the first since the start or since an online change: the
    /// exchange's bits 0 and 1 ([`exchange`]).
    first: u32,
}

/// The entries of one family, and what the kernel keeps for their calls.
struct FamilyCode {
    exchange: LibEntry,
    /// Why the operation is to run, one bit each ([`reason`]): it stays until the kernel calls the
    /// operation (NX-27).
    reasons: u32,
}

impl LibraryCode {
    /// The library code of `image`, an admitted one, with its module at `code`, as it is before the
    /// program's first cycle; without a family for a program that uses none.
    ///
    /// # Errors
    ///
    /// [`Refusal::Entry`] for an entry that the platform cannot reach; [`Refusal::Image`] for a
    /// table that does not read.
    pub fn new(image: &Image<'_>, code: &impl ModuleCode) -> Result<Self, Refusal> {
        if !image.has_library_code() {
            return Ok(Self {
                first: exchange::FIRST_SINCE_START,
                ..Self::default()
            });
        }
        let unread = |_| Refusal::Image(ImageError::Table(SectionId::Families));
        let count = image.table::<FamilyRecord>().map_err(Refusal::Image)?.len();
        let family = |index| {
            let offset = image
                .library_entry(index, EntryKind::LibraryExchange)
                .map_err(Refusal::Image)?;
            Ok(FamilyCode {
                exchange: code.library_entry(offset).ok_or(Refusal::Entry(offset))?,
                reasons: 0,
            })
        };
        Ok(Self {
            area: LibraryArea::new(image).map_err(unread)?,
            families: (0..count).map(family).collect::<Result<_, _>>()?,
            names: Names::new(image).map_err(unread)?,
            first: exchange::FIRST_SINCE_START,
        })
    }

    /// Whether the next exchange point has anything to do: a program without a family has only its
    /// first, which lets the links of the program before it go.
    #[must_use]
    pub fn exchanges(&self) -> bool {
        !self.families.is_empty() || self.first != 0
    }

    /// Why the operation of the family `family` is to run, one bit each ([`reason`], NX-27).
    #[must_use]
    pub fn reasons(&self, family: u32) -> u32 {
        usize::try_from(family)
            .ok()
            .and_then(|index| self.families.get(index))
            .map_or(0, |family| family.reasons)
    }

    /// The exchange point of the cycle with the logical time `time`, at `now_ns` on the runtime's
    /// monotonic clock (NX-26): every family's exchange on the program of `memory`, and then the
    /// publication of what the families staged. `hooks` get each change that an exchange makes in the
    /// program, while a cycle trace records, and give the publication its place.
    ///
    /// # Errors
    ///
    /// The fault of the first exchange that ends with one. No later family exchanges then, and what
    /// was staged waits for the drain.
    pub fn exchange_point(
        &mut self,
        memory: &mut dyn ProgramMemory,
        now_ns: i64,
        time: Duration,
        hooks: &mut dyn CycleHooks,
    ) -> Result<(), FamilyFault> {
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
            let returned = opened(&mut self.area, &program.memory.image(), index)?
                .call(family.exchange, invocation, Some(program))
                .map_err(|fault| in_family(index, fault))?;
            if returned.wake {
                family.reasons |= reason::WAKE;
            }
        }
        let mut nowhere = Nowhere;
        let publication = hooks.publication().unwrap_or(&mut nowhere);
        self.publish(&memory.image(), self.first != 0, time, publication)?;
        self.first = 0;
        Ok(())
    }

    /// The drain of a stop, a restart or a removal of the program of `image`, at the resource's
    /// logical time `time` then (NX-28): the publication of everything that the families still hold.
    ///
    /// # Errors
    ///
    /// The fault of a family table that does not read, which an admitted image's does.
    pub fn drain(
        &mut self,
        image: &Image<'_>,
        time: Duration,
        publication: &mut dyn Publication,
    ) -> Result<(), FamilyFault> {
        self.publish(image, false, time, publication)
    }

    /// Makes the records of every queue visible, the families in the order of `FAMILIES` and each
    /// one's records in the order they were staged, and empties the queues.
    fn publish(
        &mut self,
        image: &Image<'_>,
        first: bool,
        time: Duration,
        publication: &mut dyn Publication,
    ) -> Result<(), FamilyFault> {
        publication.begin(first, time);
        for (index, _) in (0..).zip(&self.families) {
            let mut family = opened(&mut self.area, image, index)?;
            for record in family.staged() {
                publication.record(index, record);
            }
            family.empty_queue();
        }
        publication.end();
        Ok(())
    }
}

/// The family `index` with its memory in `area`.
fn opened<'a>(
    area: &'a mut LibraryArea,
    image: &Image<'_>,
    index: u32,
) -> Result<Family<'a>, FamilyFault> {
    area.family(image, index).map_err(|error: RuntimeError| {
        in_family(
            index,
            LibraryFault {
                instance: None,
                code: FaultCode::ModuleInternal as u32,
                error,
            },
        )
    })
}

/// `fault` of the exchange of the family `family`.
fn in_family(family: u32, fault: LibraryFault) -> FamilyFault {
    FamilyFault {
        family,
        part: LibraryPart::Exchange,
        fault,
    }
}

#[cfg(test)]
#[path = "exchange_tests.rs"]
mod tests;
