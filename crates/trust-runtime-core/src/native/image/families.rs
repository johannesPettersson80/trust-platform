//! The tables of library code (specification 44 §8.11): the family table `FAMILIES` (NX-23), and the
//! kinds `KINDS` and the instances `INSTANCES` of the block families (NX-24), with the checks of
//! step 5 that NX-34 adds for them, the entries of library code (kinds 10 to 12) and the size of the
//! library area included. Where an instance lies is checked in `places`.

use core::ops::Range;

use super::places::Place;
use super::records::u32_at;
use super::{
    record, type_kind, EntryKind, EntryRecord, Image, ImageError, Record, SectionId, Table, Target,
    NONE,
};
use crate::native::values::Types;

/// One block family: 64 bytes (specification 44 NX-23).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FamilyRecord {
    /// The library's name, a string offset (`Comm`).
    pub library: u32,
    /// The family's name, a string offset (`sockets`).
    pub name: u32,
    /// The version of the family's state (specification 52 RC-24).
    pub version: u32,
    /// The oldest version that its lifecycle converts from, below its own; [`NONE`] when it converts
    /// none.
    pub converts_from: u32,
    /// The bytes of its shared record.
    pub shared_bytes: u32,
    /// The bytes of the record of one instance.
    pub instance_bytes: u32,
    /// The alignment of both records: 1, 2, 4 or 8.
    pub alignment: u32,
    /// The bytes of its staging queue (NX-28).
    pub queue_bytes: u32,
    /// The bytes of the largest record that it stages (NX-28).
    pub largest_record: u32,
    /// Kept for the diagnosis (NX-31): 0.
    pub diagnosis: u32,
    /// The stack bound of its exchange and its lifecycle, in bytes (NX-33).
    pub exchange_stack: u32,
    /// The stack bound of its operation, in bytes (NX-33).
    pub operation_stack: u32,
    /// The index of its first kind in `KINDS`.
    pub first_kind: u32,
    /// Its number of kinds, at least 1.
    pub kinds: u32,
    /// The index of its first instance in `INSTANCES`.
    pub first_instance: u32,
    /// Its number of instances, at least 1.
    pub instances: u32,
}

/// Where the parts of one family lie in the library area (specification 44 NX-23), each at a
/// multiple of 8.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FamilyParts {
    /// Its state block: the shared record and the record of each instance.
    pub state: Range<u32>,
    /// Its staging queue (NX-28).
    pub queue: Range<u32>,
    /// The kernel's records of it: [`FAMILY_RECORD_BYTES`], and for each instance its kind and then
    /// the one that it continues, 4 bytes each.
    pub kernel: Range<u32>,
}

/// The most bytes of a staged record: a queue keeps its length in 28 bits, beside its form (NX-28).
pub const LARGEST_RECORD: u32 = 0x0FFF_FFFF;

/// The bytes of the kernel's records of a family before those of its instances (NX-23).
pub const FAMILY_RECORD_BYTES: u32 = 64;

impl FamilyRecord {
    /// The number in this family of its instance `index` in `INSTANCES`.
    pub(crate) const fn number_of(&self, index: u32) -> u32 {
        index.wrapping_sub(self.first_instance)
    }

    /// The parts of this family when the family before it ends at `end`; `None` when they pass
    /// `0xFFFF_FFFF` bytes. In the state block, the shared record and the record of each instance are
    /// each rounded up to the family's alignment.
    fn parts_after(&self, end: u32) -> Option<FamilyParts> {
        let rounded = |bytes: u32| bytes.checked_next_multiple_of(self.alignment.max(1));
        let state = rounded(self.instance_bytes)?
            .checked_mul(self.instances)?
            .checked_add(rounded(self.shared_bytes)?)?;
        let kernel = self
            .instances
            .checked_mul(8)?
            .checked_add(FAMILY_RECORD_BYTES)?;
        let after = |end: u32, bytes: u32| {
            let start = end.checked_next_multiple_of(8)?;
            Some(start..start.checked_add(bytes)?)
        };
        let state = after(end, state)?;
        let queue = after(state.end, self.queue_bytes)?;
        let kernel = after(queue.end, kernel)?;
        Some(FamilyParts {
            state,
            queue,
            kernel,
        })
    }

    fn fields(&self) -> [u32; 16] {
        [
            self.library,
            self.name,
            self.version,
            self.converts_from,
            self.shared_bytes,
            self.instance_bytes,
            self.alignment,
            self.queue_bytes,
            self.largest_record,
            self.diagnosis,
            self.exchange_stack,
            self.operation_stack,
            self.first_kind,
            self.kinds,
            self.first_instance,
            self.instances,
        ]
    }
}

impl Record for FamilyRecord {
    const SECTION: SectionId = SectionId::Families;
    const BYTES: usize = 64;
    fn read(bytes: &[u8]) -> Self {
        let field = |index: usize| u32_at(bytes, 4 * index);
        Self {
            library: field(0),
            name: field(1),
            version: field(2),
            converts_from: field(3),
            shared_bytes: field(4),
            instance_bytes: field(5),
            alignment: field(6),
            queue_bytes: field(7),
            largest_record: field(8),
            diagnosis: field(9),
            exchange_stack: field(10),
            operation_stack: field(11),
            first_kind: field(12),
            kinds: field(13),
            first_instance: field(14),
            instances: field(15),
        }
    }
    fn write(&self, out: &mut [u8]) {
        for (chunk, field) in out.as_chunks_mut::<4>().0.iter_mut().zip(self.fields()) {
            *chunk = field.to_le_bytes();
        }
    }
}

/// One kind of a block family: 16 bytes (specification 44 NX-24).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KindRecord {
    /// Its family's index in `FAMILIES`.
    pub family: u32,
    /// Its function block type's index in `TYPES`.
    pub type_index: u32,
    /// Reserved, 0.
    pub reserved: u64,
}

impl Record for KindRecord {
    const SECTION: SectionId = SectionId::Kinds;
    const BYTES: usize = 16;
    fn read(bytes: &[u8]) -> Self {
        Self {
            family: u32_at(bytes, 0),
            type_index: u32_at(bytes, 4),
            reserved: u64::from(u32_at(bytes, 8)) | u64::from(u32_at(bytes, 12)) << 32,
        }
    }
    fn write(&self, out: &mut [u8]) {
        out[0..4].copy_from_slice(&self.family.to_le_bytes());
        out[4..8].copy_from_slice(&self.type_index.to_le_bytes());
        out[8..16].copy_from_slice(&self.reserved.to_le_bytes());
    }
}

/// One instance of a block family: 32 bytes (specification 44 NX-24).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InstanceRecord {
    /// Its family's index in `FAMILIES`.
    pub family: u32,
    /// Its kind's number among its family's kinds.
    pub kind: u32,
    /// Its path, a string offset: the path the debugger names it by (`Main.Client`).
    pub path: u32,
    /// Its own type in `TYPES`: its kind's type, or a type derived from it.
    pub type_index: u32,
    /// The area that holds it: 4 `G`, 5 `R` or 6 `P`.
    pub area: u32,
    /// Its offset in that area.
    pub offset: u32,
    /// The variable that holds it, an index in `SYMBOLS`: a program instance's own or a global.
    pub variable: u32,
    /// Reserved, 0.
    pub reserved: u32,
}

impl Record for InstanceRecord {
    const SECTION: SectionId = SectionId::Instances;
    const BYTES: usize = 32;
    fn read(bytes: &[u8]) -> Self {
        Self {
            family: u32_at(bytes, 0),
            kind: u32_at(bytes, 4),
            path: u32_at(bytes, 8),
            type_index: u32_at(bytes, 12),
            area: u32_at(bytes, 16),
            offset: u32_at(bytes, 20),
            variable: u32_at(bytes, 24),
            reserved: u32_at(bytes, 28),
        }
    }
    fn write(&self, out: &mut [u8]) {
        out[0..4].copy_from_slice(&self.family.to_le_bytes());
        out[4..8].copy_from_slice(&self.kind.to_le_bytes());
        out[8..12].copy_from_slice(&self.path.to_le_bytes());
        out[12..16].copy_from_slice(&self.type_index.to_le_bytes());
        out[16..20].copy_from_slice(&self.area.to_le_bytes());
        out[20..24].copy_from_slice(&self.offset.to_le_bytes());
        out[24..28].copy_from_slice(&self.variable.to_le_bytes());
        out[28..32].copy_from_slice(&self.reserved.to_le_bytes());
    }
}

/// The refusal of the family `index` whose parts take the library area past 32 bits.
fn past_the_area(index: u32) -> ImageError {
    record(
        SectionId::Families,
        index,
        "library area past 0xFFFF_FFFF bytes",
    )
}

/// The kinds of the entries of library code, in the order of a family's parts (specification 44
/// §5.4): its exchange, its operation and its lifecycle.
const LIBRARY_ENTRIES: [EntryKind; 3] = [
    EntryKind::LibraryExchange,
    EntryKind::LibraryOperation,
    EntryKind::LibraryLifecycle,
];

impl EntryRecord {
    /// Whether the entry is one of library code, which is called with a context of its own.
    #[must_use]
    pub fn is_library_code(&self) -> bool {
        LIBRARY_ENTRIES.iter().any(|&kind| kind as u32 == self.kind)
    }
}

impl<'a> Image<'a> {
    /// Whether the image holds library code: its family table (specification 44 NX-22).
    #[must_use]
    pub fn has_library_code(&self) -> bool {
        self.section(SectionId::Families).is_some()
    }

    /// A string of the pool that is not empty.
    fn named(&self, offset: u32) -> Option<&'a str> {
        self.string(offset).filter(|text| !text.is_empty())
    }

    /// Specification 44 NX-34's checks of the tables, the families, their kinds and instances, the
    /// entries of library code and the sizes. They read the tables where they lie and allocate nothing
    /// (§10.2).
    pub(super) fn check_families(&self) -> Result<(), ImageError> {
        let tables = [SectionId::Families, SectionId::Kinds, SectionId::Instances];
        let present = tables.map(|id| self.section(id).is_some());
        if let Some(missing) = (0..3)
            .find(|&at| !present[at])
            .filter(|_| present.contains(&true))
        {
            return Err(ImageError::MissingSection(tables[missing]));
        }
        if !present[0] {
            return self.check_library_entries(0);
        }
        let families = self.table::<FamilyRecord>()?;
        self.check_library_entries(families.len())?;
        let kinds = self.table::<KindRecord>()?;
        let instances = self.table::<InstanceRecord>()?;
        let mut next = (0u32, 0u32);
        for (index, family) in (0u32..).zip(families.iter()) {
            self.check_family(index, &family, &families)?;
            let fail = |reason| record(SectionId::Families, index, reason);
            if (family.first_kind, family.first_instance) != next {
                return Err(fail("kinds or instances not after the previous family's"));
            }
            next = (
                next.0
                    .checked_add(family.kinds)
                    .ok_or(fail("too many kinds"))?,
                next.1
                    .checked_add(family.instances)
                    .ok_or(fail("too many instances"))?,
            );
        }
        if next.0 != kinds.len() {
            return Err(ImageError::Table(SectionId::Kinds));
        }
        if next.1 != instances.len() {
            return Err(ImageError::Table(SectionId::Instances));
        }
        let types = Types::of(self).map_err(|_| ImageError::Table(SectionId::Types))?;
        for (index, family) in (0u32..).zip(families.iter()) {
            for number in family.first_kind..family.first_kind.saturating_add(family.kinds) {
                check_kind(number, index, &kinds, &types)?;
            }
            let last = family.first_instance.saturating_add(family.instances);
            let mut before: Option<(Place, u32)> = None;
            for number in family.first_instance..last {
                let instance = instances
                    .get(number)
                    .ok_or(ImageError::Table(SectionId::Instances))?;
                let (place, size) = self
                    .check_instance(index, &family, &instance, &kinds, &types)
                    .map_err(|reason| record(SectionId::Instances, number, reason))?;
                if before.is_some_and(|(before, size)| !place.follows(&before, size)) {
                    return Err(record(
                        SectionId::Instances,
                        number,
                        "instance not after the one before it",
                    ));
                }
                before = Some((place, size));
            }
        }
        self.library_area().map(|_| ())
    }

    /// The bytes of the library area (NX-23): each family's parts, in the table's order. An area past
    /// `0xFFFF_FFFF` bytes is refused (NX-34). Zero without library code.
    ///
    /// # Errors
    ///
    /// [`ImageError::Record`] for the family whose parts take the area past `0xFFFF_FFFF` bytes, and
    /// the table's errors.
    pub fn library_area(&self) -> Result<u32, ImageError> {
        if !self.has_library_code() {
            return Ok(0);
        }
        let mut end = 0;
        for (index, family) in (0u32..).zip(self.table::<FamilyRecord>()?.iter()) {
            end = family
                .parts_after(end)
                .ok_or(past_the_area(index))?
                .kernel
                .end;
        }
        Ok(end)
    }

    /// The largest stack bound of the parts of the library code, in bytes (NX-33). Zero without library
    /// code.
    ///
    /// # Errors
    ///
    /// The table's.
    pub fn library_stack(&self) -> Result<u32, ImageError> {
        if !self.has_library_code() {
            return Ok(0);
        }
        let families = self.table::<FamilyRecord>()?;
        let bounds = families
            .iter()
            .map(|family| family.exchange_stack.max(family.operation_stack));
        Ok(bounds.max().unwrap_or(0))
    }

    /// The bytes that a debugger's hold takes on the program's stack beyond the stack bound (NX-27,
    /// NX-33): a chip and a WebAssembly host run the operations of the library code in their loop,
    /// which waits on the held program's stack, so the largest operation bound. Zero on a computer,
    /// whose communication worker has a stack of its own, for a release image, which no debugger
    /// holds, and without library code.
    ///
    /// # Errors
    ///
    /// The table's.
    pub fn held_stack(&self) -> Result<u32, ImageError> {
        let header = self.header();
        let own_stack = Target::from_raw(header.target).is_some_and(Target::is_computer);
        if own_stack || header.is_release() || !self.has_library_code() {
            return Ok(0);
        }
        let families = self.table::<FamilyRecord>()?;
        let bounds = families.iter().map(|family| family.operation_stack);
        Ok(bounds.max().unwrap_or(0))
    }

    /// The record of the family `index` and where its parts lie in the library area (NX-23).
    ///
    /// # Errors
    ///
    /// As [`Self::library_area`], and [`ImageError::Table`] for an index outside the table.
    pub fn family(&self, index: u32) -> Result<(FamilyRecord, FamilyParts), ImageError> {
        let mut end = 0;
        for (number, family) in (0u32..).zip(self.table::<FamilyRecord>()?.iter()) {
            let parts = family.parts_after(end).ok_or(past_the_area(number))?;
            if number == index {
                return Ok((family, parts));
            }
            end = parts.kernel.end;
        }
        Err(ImageError::Table(SectionId::Families))
    }

    /// A family's names, unique with those of the families before it, and its fields (NX-34).
    fn check_family(
        &self,
        index: u32,
        family: &FamilyRecord,
        families: &Table<'a, FamilyRecord>,
    ) -> Result<(), ImageError> {
        let fail = |reason| record(SectionId::Families, index, reason);
        let (Some(library), Some(name)) = (self.named(family.library), self.named(family.name))
        else {
            return Err(fail("library or family name not a string of STRINGS"));
        };
        let before = usize::try_from(index).unwrap_or(usize::MAX);
        if families.iter().take(before).any(|other| {
            self.string(other.library) == Some(library) && self.string(other.name) == Some(name)
        }) {
            return Err(fail("library and family name repeated"));
        }
        if !matches!(family.alignment, 1 | 2 | 4 | 8) {
            return Err(fail("alignment not 1, 2, 4 or 8"));
        }
        if family.diagnosis != 0 {
            return Err(fail("field kept for the diagnosis not 0"));
        }
        if family.converts_from != NONE && family.converts_from >= family.version {
            return Err(fail("converts from a version not below its own"));
        }
        let needs = u64::from(family.largest_record).next_multiple_of(8) + 8;
        if !(1..=LARGEST_RECORD).contains(&family.largest_record)
            || u64::from(family.queue_bytes) < needs
        {
            return Err(fail(
                "largest record not 1 to 0x0FFF_FFFF bytes, or a queue that cannot hold it",
            ));
        }
        if family.kinds == 0 || family.instances == 0 {
            return Err(fail("no kind or no instance"));
        }
        Ok(())
    }

    /// The offset in `CODE` of the entry of the kind `kind`, one of library code, of the family with
    /// the index `family`.
    ///
    /// # Errors
    ///
    /// [`ImageError::Record`] for a family without it, which an admitted image does not have.
    pub fn library_entry(&self, family: u32, kind: EntryKind) -> Result<u32, ImageError> {
        self.table::<EntryRecord>()?
            .iter()
            .find(|entry| entry.kind == kind as u32 && entry.index == family)
            .map(|entry| entry.code_offset)
            .ok_or_else(|| record(SectionId::Families, family, "family without its entry"))
    }

    /// Each family has exactly one entry of each of the kinds 10, 11 and 12 with its index, and no
    /// other entry has one of these kinds; without the tables none has one (NX-34). No task names
    /// one, as a task's programs are program bodies (step 5's check of the tasks). Kind 13 is not a
    /// kind of the entry table's, which step 5 refuses as an unknown kind.
    fn check_library_entries(&self, families: u32) -> Result<(), ImageError> {
        let entries = self.table::<EntryRecord>()?;
        if let Some((index, _)) = (0u32..)
            .zip(entries.iter())
            .find(|(_, entry)| entry.is_library_code() && entry.index >= families)
        {
            return Err(record(
                SectionId::Entry,
                index,
                "library entry of no family",
            ));
        }
        for family in 0..families {
            for kind in LIBRARY_ENTRIES {
                let mut found = (0u32..)
                    .zip(entries.iter())
                    .filter(|(_, entry)| entry.kind == kind as u32 && entry.index == family)
                    .map(|(index, _)| index);
                match (found.next(), found.next()) {
                    (Some(_), None) => {}
                    (None, _) => {
                        return Err(record(
                            SectionId::Families,
                            family,
                            "family without its exchange, operation and lifecycle entries",
                        ))
                    }
                    (Some(_), Some(second)) => {
                        return Err(record(
                            SectionId::Entry,
                            second,
                            "second library entry of its kind for its family",
                        ))
                    }
                }
            }
        }
        Ok(())
    }

    /// An instance: its family's, of one of its family's kinds, of its kind's type or one derived from
    /// it, its aliases resolved, inside area 4, 5 or 6, where its path leads from its variable, its
    /// reserved bytes 0 (NX-34). Returns its place and its type's bytes; the reason for one that is
    /// not so.
    fn check_instance(
        &self,
        family: u32,
        of: &FamilyRecord,
        instance: &InstanceRecord,
        kinds: &Table<'a, KindRecord>,
        types: &Types<'_>,
    ) -> Result<(Place, u32), &'static str> {
        if instance.family != family {
            return Err("family not the one whose range holds it");
        }
        if instance.reserved != 0 {
            return Err("reserved bytes not 0");
        }
        let kind = (instance.kind < of.kinds)
            .then(|| kinds.get(of.first_kind.saturating_add(instance.kind)))
            .flatten()
            .ok_or("kind not one of its family's")?;
        let path = self
            .named(instance.path)
            .ok_or("path not a string of STRINGS")?;
        let (own, ty) = types
            .resolved(instance.type_index)
            .ok_or("type outside TYPES")?;
        if own != kind.type_index && !derives(types, own, |base| base == kind.type_index) {
            return Err("type neither its kind's nor derived from it");
        }
        let length = u8::try_from(instance.area)
            .ok()
            .filter(|area| matches!(area, 4..=6))
            .and_then(|area| self.area_length(area))
            .ok_or("area not 4, 5 or 6, or absent")?;
        if u64::from(instance.offset).saturating_add(u64::from(ty.size)) > length {
            return Err("instance outside its area");
        }
        let place = self.instance_place(types, instance, path, own)?;
        Ok((place, ty.size))
    }
}

/// A kind: its family's, a function block type of `TYPES` that takes bytes, that no other kind has
/// and that derives from no other kind's type, its aliases resolved, its reserved bytes 0 (NX-34).
fn check_kind(
    number: u32,
    family: u32,
    kinds: &Table<'_, KindRecord>,
    types: &Types<'_>,
) -> Result<(), ImageError> {
    let fail = |reason| record(SectionId::Kinds, number, reason);
    let kind = kinds
        .get(number)
        .ok_or(ImageError::Table(SectionId::Kinds))?;
    if kind.family != family {
        return Err(fail("family not the one whose range holds it"));
    }
    if kind.reserved != 0 {
        return Err(fail("reserved bytes not 0"));
    }
    let block = types
        .find(kind.type_index)
        .filter(|ty| ty.kind == type_kind::FUNCTION_BLOCK)
        .ok_or_else(|| fail("type not a function block type of TYPES"))?;
    if block.size == 0 {
        return Err(fail("type of no bytes"));
    }
    let of_another = |ty: u32| {
        (0u32..)
            .zip(kinds.iter())
            .any(|(at, other)| at != number && other.type_index == ty)
    };
    if of_another(kind.type_index) {
        return Err(fail("type of another kind"));
    }
    if derives(types, kind.type_index, of_another) {
        return Err(fail("type derives from another kind's type"));
    }
    Ok(())
}

/// Whether type `index` derives from a type that `is` accepts, each base's aliases resolved. The walk
/// ends, as each base comes before the type that extends it, which the check of `TYPES` before this
/// one has made sure of (§5.8).
fn derives(types: &Types<'_>, index: u32, is: impl Fn(u32) -> bool) -> bool {
    let base_of = |index| {
        let (_, ty) = types.resolved(index)?;
        types.resolved(types.find_base(&ty)?).map(|(base, _)| base)
    };
    core::iter::successors(base_of(index), |&base| base_of(base)).any(is)
}

#[cfg(test)]
#[path = "families_tests.rs"]
pub(super) mod tests;
