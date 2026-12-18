//! The tables of library code (specification 44 §8.11): the family table `FAMILIES` (NX-23), and the
//! kinds `KINDS` and the instances `INSTANCES` of the block families (NX-24), with the checks of
//! step 5 that NX-34 adds for them, the entries of library code (kinds 10 to 12) and the size of the
//! library area included, and NX-34's walk of the program's instances (`walk`).

use super::records::u32_at;
use super::walk::Next;
use super::{
    record, type_kind, EntryKind, EntryRecord, Image, ImageError, Record, SectionId, Table, NONE,
};
use crate::native::reflect::class_base;
use crate::native::values::{Types, MAX_TYPE_NESTING};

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

impl FamilyRecord {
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
    /// Reserved, 0.
    pub reserved: u64,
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
            reserved: u64::from(u32_at(bytes, 24)) | u64::from(u32_at(bytes, 28)) << 32,
        }
    }
    fn write(&self, out: &mut [u8]) {
        out[0..4].copy_from_slice(&self.family.to_le_bytes());
        out[4..8].copy_from_slice(&self.kind.to_le_bytes());
        out[8..12].copy_from_slice(&self.path.to_le_bytes());
        out[12..16].copy_from_slice(&self.type_index.to_le_bytes());
        out[16..20].copy_from_slice(&self.area.to_le_bytes());
        out[20..24].copy_from_slice(&self.offset.to_le_bytes());
        out[24..32].copy_from_slice(&self.reserved.to_le_bytes());
    }
}

/// The kinds of the entries of library code, in the order of a family's parts (specification 44
/// §5.4): its exchange, its operation and its lifecycle.
const LIBRARY_ENTRIES: [EntryKind; 3] = [
    EntryKind::LibraryExchange,
    EntryKind::LibraryOperation,
    EntryKind::LibraryLifecycle,
];

/// The reason for a type that its aliases do not lead to a type of `TYPES` within
/// [`MAX_TYPE_NESTING`] of them (§5.8).
const UNRESOLVED: &str = "type outside TYPES, or its aliases do not end";

/// The reason for a block or class whose base or interfaces do not read (§5.8).
const UNREADABLE: &str = "type's base or interfaces do not read";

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
    /// entries of library code and the sizes; the walk is [`Image::check_family_walk`]. They read the
    /// tables where they lie and allocate nothing (§10.2).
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
            for number in family.first_instance..last {
                let instance = instances
                    .get(number)
                    .ok_or(ImageError::Table(SectionId::Instances))?;
                self.check_instance(number, index, &family, &instance, &kinds, &types)?;
            }
        }
        self.library_area().map(|_| ())
    }

    /// The bytes of the library area (NX-23): for each family in the table's order its state block,
    /// its staging queue and the kernel's records of it, each part at a multiple of 8. The state block
    /// is the shared record and the record of each instance, each rounded up to the family's
    /// alignment; the kernel's records are 64 bytes and 4 bytes of kind and 4 of continuation per
    /// instance. Computed in 64 bits with checked arithmetic; an area past `0xFFFF_FFFF` bytes is
    /// refused (NX-34). Zero without library code.
    ///
    /// # Errors
    ///
    /// [`ImageError::Record`] for the family whose parts take the area past `0xFFFF_FFFF` bytes, and
    /// the table's errors.
    pub fn library_area(&self) -> Result<u32, ImageError> {
        if !self.has_library_code() {
            return Ok(0);
        }
        let mut end = 0u64;
        for (index, family) in (0u32..).zip(self.table::<FamilyRecord>()?.iter()) {
            let fail = || {
                record(
                    SectionId::Families,
                    index,
                    "library area past 0xFFFF_FFFF bytes",
                )
            };
            let alignment = u64::from(family.alignment.max(1));
            let instances = u64::from(family.instances);
            let shared = u64::from(family.shared_bytes).next_multiple_of(alignment);
            let each = u64::from(family.instance_bytes).next_multiple_of(alignment);
            let block = each
                .checked_mul(instances)
                .and_then(|all| all.checked_add(shared))
                .ok_or_else(fail)?;
            let kernel = instances
                .checked_mul(8)
                .and_then(|both| both.checked_add(64))
                .ok_or_else(fail)?;
            // Refused as soon as a part ends past 32 bits, so that the next one starts in range.
            for part in [block, u64::from(family.queue_bytes), kernel] {
                end = end
                    .next_multiple_of(8)
                    .checked_add(part)
                    .filter(|end| *end <= u64::from(u32::MAX))
                    .ok_or_else(fail)?;
            }
        }
        Ok(u32::try_from(end).unwrap_or(u32::MAX))
    }

    /// NX-34's walk for every family, after [`Image::check_tables`], whose checks it relies on: the
    /// kernel's walk of the program's instances (NX-24) finds each family's instances as `INSTANCES`
    /// lists them. Admission does not run it yet, since it refuses library code after step 5
    /// (`Refusal::LibraryCode`); running it there needs a bound on the walk's work first
    /// (specification 34 LOAD-04).
    ///
    /// # Errors
    ///
    /// [`ImageError::Record`] for the first instance that the walk does not find as listed and for a
    /// type that it cannot walk, and the tables' errors.
    pub fn check_family_walk(&self) -> Result<(), ImageError> {
        if !self.has_library_code() {
            return Ok(());
        }
        let families = self.table::<FamilyRecord>()?;
        let kinds = self.table::<KindRecord>()?;
        let instances = self.table::<InstanceRecord>()?;
        let types = Types::of(self).map_err(|_| ImageError::Table(SectionId::Types))?;
        for (index, family) in (0u32..).zip(families.iter()) {
            self.check_walk(index, &family, &kinds, &instances, &types)?;
        }
        Ok(())
    }

    /// NX-34's walk: the kernel's walk of the program's instances (NX-24) finds, for family `index`,
    /// exactly its instances, in their order, each at its path, area and offset, with its type, and
    /// of the kind whose type it is or derives from. The walk does not search an instance of one of
    /// the family's kinds for more of them.
    fn check_walk(
        &self,
        index: u32,
        family: &FamilyRecord,
        kinds: &Table<'a, KindRecord>,
        instances: &Table<'a, InstanceRecord>,
        types: &Types<'a>,
    ) -> Result<(), ImageError> {
        let mut found = 0u32;
        self.walk(types, &mut |visited| {
            let Some(kind) = kind_of(types, family, kinds, visited.type_index)? else {
                return Ok(Next::Descend);
            };
            if found == family.instances {
                return Err(record(
                    SectionId::Families,
                    index,
                    "the walk finds an instance that INSTANCES does not list",
                ));
            }
            let number = family.first_instance.saturating_add(found);
            let fail = || {
                record(
                    SectionId::Instances,
                    number,
                    "not the instance that the walk finds",
                )
            };
            let expected = instances.get(number).ok_or_else(fail)?;
            let text = self.string(expected.path).ok_or_else(fail)?;
            let same_type = types.resolved(expected.type_index).map(|(own, _)| own)
                == types.resolved(visited.type_index).map(|(own, _)| own);
            let same = expected.kind == kind
                && expected.area == u32::from(visited.area)
                && expected.offset == visited.offset
                && same_type
                && visited.path_is(types, text)?;
            if !same {
                return Err(fail());
            }
            found += 1;
            Ok(Next::Skip)
        })?;
        if found < family.instances {
            return Err(record(
                SectionId::Instances,
                family.first_instance.saturating_add(found),
                "an instance that the walk does not find",
            ));
        }
        Ok(())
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
        if family.largest_record == 0 || u64::from(family.queue_bytes) < needs {
            return Err(fail(
                "largest record of no bytes, or a queue that cannot hold it",
            ));
        }
        if family.kinds == 0 || family.instances == 0 {
            return Err(fail("no kind or no instance"));
        }
        Ok(())
    }

    /// Each family has exactly one entry of each of the kinds 10, 11 and 12 with its index, and no
    /// other entry has one of these kinds; without the tables none has one (NX-34). No task names
    /// one, as a task's programs are program bodies (step 5's check of the tasks). Kind 13 is not a
    /// kind of the entry table's, which step 5 refuses as an unknown kind.
    fn check_library_entries(&self, families: u32) -> Result<(), ImageError> {
        let entries = self.table::<EntryRecord>()?;
        let is_library = |entry: &EntryRecord| {
            LIBRARY_ENTRIES
                .iter()
                .any(|&kind| kind as u32 == entry.kind)
        };
        if let Some((index, _)) = (0u32..)
            .zip(entries.iter())
            .find(|(_, entry)| is_library(entry) && entry.index >= families)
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

    /// An instance: its family's, of one of its family's kinds, at a path of the pool, of its kind's
    /// type or one derived from it, its aliases resolved, inside area 4, 5 or 6, its reserved bytes
    /// 0 (NX-34).
    fn check_instance(
        &self,
        number: u32,
        family: u32,
        of: &FamilyRecord,
        instance: &InstanceRecord,
        kinds: &Table<'a, KindRecord>,
        types: &Types<'_>,
    ) -> Result<(), ImageError> {
        let fail = |reason| record(SectionId::Instances, number, reason);
        if instance.family != family {
            return Err(fail("family not the one whose range holds it"));
        }
        if instance.reserved != 0 {
            return Err(fail("reserved bytes not 0"));
        }
        let kind = (instance.kind < of.kinds)
            .then(|| kinds.get(of.first_kind.saturating_add(instance.kind)))
            .flatten();
        let Some(kind) = kind else {
            return Err(fail("kind not one of its family's"));
        };
        if self.named(instance.path).is_none() {
            return Err(fail("path not a string of STRINGS"));
        }
        let (own, ty) = types
            .resolved(instance.type_index)
            .ok_or_else(|| fail(UNRESOLVED))?;
        if own != kind.type_index && !derives(types, own, |base| base == kind.type_index, &fail)? {
            return Err(fail("type neither its kind's nor derived from it"));
        }
        let area = u8::try_from(instance.area)
            .ok()
            .filter(|area| matches!(area, 4..=6))
            .and_then(|area| self.area_length(area));
        let Some(length) = area else {
            return Err(fail("area not 4, 5 or 6, or absent"));
        };
        if u64::from(instance.offset).saturating_add(u64::from(ty.size)) > length {
            return Err(fail("instance outside its area"));
        }
        Ok(())
    }
}

/// A kind: its family's, a function block type of `TYPES` that no other kind has and that derives
/// from no other kind's type, its aliases resolved, its reserved bytes 0 (NX-34).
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
    let is_block = types
        .get(kind.type_index)
        .is_ok_and(|ty| ty.kind == type_kind::FUNCTION_BLOCK);
    if !is_block {
        return Err(fail("type not a function block type of TYPES"));
    }
    let of_another = |ty: u32| {
        (0u32..)
            .zip(kinds.iter())
            .any(|(at, other)| at != number && other.type_index == ty)
    };
    if of_another(kind.type_index) {
        return Err(fail("type of another kind"));
    }
    if derives(types, kind.type_index, of_another, &fail)? {
        return Err(fail("type derives from another kind's type"));
    }
    Ok(())
}

/// The number of the kind of `family` whose type an instance of type `type_index` is or derives
/// from; `None` for an instance of none of its kinds.
fn kind_of(
    types: &Types<'_>,
    family: &FamilyRecord,
    kinds: &Table<'_, KindRecord>,
    type_index: u32,
) -> Result<Option<u32>, ImageError> {
    let fail = |reason| record(SectionId::Types, type_index, reason);
    let (own, _) = types.resolved(type_index).ok_or_else(|| fail(UNRESOLVED))?;
    for number in 0..family.kinds {
        let Some(kind) = kinds.get(family.first_kind.saturating_add(number)) else {
            return Err(ImageError::Table(SectionId::Kinds));
        };
        if own == kind.type_index || derives(types, own, |base| base == kind.type_index, &fail)? {
            return Ok(Some(number));
        }
    }
    Ok(None)
}

/// Whether a type of kind `from` may extend one of kind `to`: a function block a function block or a
/// class, a class a class (specification 04 §5; IEC 61131-3 Tables 40 and 48).
fn may_extend(from: u32, to: u32) -> bool {
    matches!(
        (from, to),
        (
            type_kind::FUNCTION_BLOCK,
            type_kind::FUNCTION_BLOCK | type_kind::CLASS
        ) | (type_kind::CLASS, type_kind::CLASS)
    )
}

/// Whether type `index` derives from a type that `is` accepts, each base's aliases resolved and each
/// base one that its type may extend; read in place. The walk goes on to the root past a match, so
/// that more than [`MAX_TYPE_NESTING`] bases in all, which only a cycle or a damaged table has
/// (§5.8), are refused through `fail`.
fn derives(
    types: &Types<'_>,
    index: u32,
    is: impl Fn(u32) -> bool,
    fail: &impl Fn(&'static str) -> ImageError,
) -> Result<bool, ImageError> {
    let (_, mut current) = types.resolved(index).ok_or_else(|| fail(UNRESOLVED))?;
    let mut bases = 0;
    let mut found = false;
    while let Some(base) = class_base(types, &current).map_err(|_| fail(UNREADABLE))? {
        bases += 1;
        if bases > MAX_TYPE_NESTING {
            return Err(fail("type's bases form a cycle or nest too deep"));
        }
        let (base, record) = types.resolved(base).ok_or_else(|| fail(UNRESOLVED))?;
        if !may_extend(current.kind, record.kind) {
            return Err(fail("type extends a type that it may not"));
        }
        found |= is(base);
        current = record;
    }
    Ok(found)
}

#[cfg(test)]
#[path = "families_tests.rs"]
pub(super) mod tests;
