//! The tables of library code (specification 44 §8.11: NX-23, NX-24) and the checks of step 5 that
//! NX-34 adds for them, on the sample image of the image tests with library code: one family,
//! `Comm.sockets`, of one kind, `TcpClient`, with two instances in the global `Weigher`, a structure
//! `Station` at the start of the global area: `Weigher.Client`, a `TcpClient` at offset 0, and
//! `Weigher.Logger`, a `LogClient`, which extends `TcpClient`, at offset 8. The global area holds 32
//! bytes; a `TcpClient` takes 8, a `LogClient` 12 and `Weigher` 20. `TcpAlias`, after the two blocks
//! in `TYPES`, is an alias of `TcpClient`, and `Station` follows it. Every expected value is worked
//! out from the specification.

use alloc::vec;
use alloc::vec::Vec;

use super::super::tests::{sample_with_library, AddedType};
use super::super::{ImageWriter, NeedRecord, StringPool, SymbolRecord};
use super::*;

/// A type that the sample adds for library code.
#[derive(Clone, Default)]
pub(in crate::native) struct LibraryType {
    pub name: &'static str,
    pub kind: u32,
    /// What a function block or class extends, [`NONE`] for nothing, the type that an alias names or
    /// that of an array's elements.
    pub base: u32,
    pub size: u32,
    /// The members of a structure, function block or class: each name, type, offset and flags.
    pub members: Vec<(&'static str, u32, u32, u32)>,
    /// An array's dimensions, a subrange's bounds or an enumeration's values.
    pub bounds: Vec<(i64, i64)>,
}

/// The library tables, entries and types that the sample writes, for a test to change.
pub(in crate::native) struct Library {
    pub families: Vec<FamilyRecord>,
    pub kinds: Vec<KindRecord>,
    pub instances: Vec<InstanceRecord>,
    pub entries: Vec<EntryRecord>,
    pub types: Vec<LibraryType>,
    /// The global variables, whose symbols follow the sample's own three.
    pub variables: Vec<SymbolRecord>,
    /// Whether the sample writes the three tables; the entries are written in any case.
    pub tables: bool,
    /// The needs of the library code (§5.15); none writes no table.
    pub needs: Option<Vec<NeedRecord>>,
    /// The entry that the sample's task runs, its program body (0) unless a test changes it.
    pub task_program: u32,
    /// The bytes of the global area.
    pub globals: u64,
    /// The image's strings, for a name that a test adds.
    pub strings: StringPool,
}

impl Library {
    /// The sample's tables with their strings added to `strings`, as `change` leaves them.
    pub(in crate::native::image) fn written(
        strings: &mut StringPool,
        block: u32,
        change: fn(&mut Library),
    ) -> Self {
        let names = [
            "Comm",
            "sockets",
            "Weigher.Client",
            "Weigher.Logger",
            "WEIGHER",
            "Weigher",
        ];
        let names = names.map(|name| strings.add(name));
        let mut library = Self::sample(names, block);
        library.strings = core::mem::take(strings);
        change(&mut library);
        *strings = core::mem::take(&mut library.strings);
        library
    }

    /// Writes the three tables, unless a test leaves them out, and the needs when it gives some.
    pub(in crate::native::image) fn write(&self, writer: &mut ImageWriter) {
        if let Some(needs) = &self.needs {
            writer.table(needs, &[]);
        }
        if self.tables {
            writer.table(&self.families, &[]);
            writer.table(&self.kinds, &[]);
            writer.table(&self.instances, &[]);
        }
    }

    /// The library's types for the sample's table, their details as §5.8 lays them out.
    pub(in crate::native::image) fn added_types(&self, strings: &mut StringPool) -> Vec<AddedType> {
        let added = self.types.iter().map(|ty| {
            let mut words = Vec::new();
            for &(name, type_index, offset, flags) in &ty.members {
                words.extend([strings.add(name), type_index, offset, flags]);
            }
            match ty.kind {
                // An enumeration's values are its `bounds`: each the place of its name in the strings
                // and its number.
                type_kind::STRUCT | type_kind::ENUM => {}
                type_kind::ALIAS => words.push(ty.base),
                // A block's base and its number of interfaces; an array's element, or a subrange's
                // elementary kind, and a word kept.
                _ => words.extend([ty.base, 0]),
            }
            let mut detail: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
            for (lower, upper) in &ty.bounds {
                detail.extend(lower.to_le_bytes());
                detail.extend(upper.to_le_bytes());
            }
            AddedType {
                kind: ty.kind,
                name: strings.add(ty.name),
                size: ty.size,
                count: u32::try_from(ty.members.len() + ty.bounds.len()).unwrap(),
                detail,
            }
        });
        added.collect()
    }

    /// The sample's tables, valid: `names` are the string offsets of `Comm`, `sockets`,
    /// `Weigher.Client` and `Weigher.Logger` and of the canonical and the display name of `Weigher`,
    /// and `block` is the index of `TcpClient` in `TYPES`, with `LogClient`, `TcpAlias` and `Station`
    /// after it. The family's queue holds its largest record, 16 bytes, rounded up to 8, and 8 bytes
    /// more: 24 bytes.
    pub(in crate::native::image) fn sample(names: [u32; 6], block: u32) -> Self {
        let [library, name, client, logger, canonical, display] = names;
        let entry = |kind: EntryKind, code_offset| EntryRecord {
            kind: kind as u32,
            index: 0,
            code_offset,
        };
        let ty = |name, kind, base, size| LibraryType {
            name,
            kind,
            base,
            size,
            ..LibraryType::default()
        };
        Self {
            families: vec![FamilyRecord {
                library,
                name,
                version: 2,
                converts_from: 1,
                shared_bytes: 16,
                instance_bytes: 8,
                alignment: 8,
                queue_bytes: 24,
                largest_record: 16,
                diagnosis: 0,
                exchange_stack: 256,
                operation_stack: 512,
                first_kind: 0,
                kinds: 1,
                first_instance: 0,
                instances: 2,
            }],
            kinds: vec![KindRecord {
                family: 0,
                type_index: block,
                reserved: 0,
            }],
            instances: vec![
                InstanceRecord {
                    family: 0,
                    kind: 0,
                    path: client,
                    type_index: block,
                    area: 4,
                    offset: 0,
                    variable: 3,
                    reserved: 0,
                },
                InstanceRecord {
                    family: 0,
                    kind: 0,
                    path: logger,
                    type_index: block + 1,
                    area: 4,
                    offset: 8,
                    variable: 3,
                    reserved: 0,
                },
            ],
            entries: vec![
                entry(EntryKind::LibraryExchange, 8),
                entry(EntryKind::LibraryOperation, 12),
                entry(EntryKind::LibraryLifecycle, 24),
            ],
            types: vec![
                ty("TcpClient", type_kind::FUNCTION_BLOCK, NONE, 8),
                ty("LogClient", type_kind::FUNCTION_BLOCK, block, 12),
                ty("TcpAlias", type_kind::ALIAS, block, 8),
                LibraryType {
                    members: vec![("Client", block, 0, 0), ("Logger", block + 1, 8, 0)],
                    ..ty("Station", type_kind::STRUCT, NONE, 20)
                },
            ],
            variables: vec![SymbolRecord {
                canonical,
                display,
                type_index: block + 3,
                area: 4,
                flags: 0,
                noinit: false,
                hidden: false,
                owner: 0,
                offset: 0,
                size: 20,
                parent: NONE,
                pou: NONE,
            }],
            tables: true,
            needs: None,
            task_program: 0,
            globals: 32,
            strings: StringPool::new(),
        }
    }
}

/// A change of the sample's tables and the reason that the checks then give.
type Case = (fn(&mut Library), &'static str);

/// The checks' verdict on the sample as `change` leaves it.
fn verdict(change: fn(&mut Library)) -> Result<(), ImageError> {
    Image::parse(&sample_with_library(change, None)).and_then(|image| image.check_tables())
}

fn refused(section: SectionId, index: u32, reason: &'static str) -> Result<(), ImageError> {
    Err(ImageError::Record {
        section,
        index,
        reason,
    })
}

/// The tables read back as written, before `SIGN`, and the sample passes every check: a
/// `LogClient` is an instance of the kind `TcpClient`, whose type it extends (NX-22). Catches a
/// record read from other bytes than NX-23 and NX-24 give its fields.
#[test]
fn the_library_tables_read_back_as_written() {
    let bytes = sample_with_library(|_| {}, None);
    let image = Image::parse(&bytes).unwrap();
    assert_eq!(image.check_tables(), Ok(()));
    assert!(image.has_library_code());
    let family = image.table::<FamilyRecord>().unwrap().get(0).unwrap();
    assert_eq!(
        (image.string(family.library), image.string(family.name)),
        (Some("Comm"), Some("sockets"))
    );
    assert_eq!(
        (
            family.version,
            family.converts_from,
            family.queue_bytes,
            family.instances
        ),
        (2, 1, 24, 2)
    );
    let instances: Vec<InstanceRecord> = image.table::<InstanceRecord>().unwrap().iter().collect();
    assert_eq!(image.string(instances[1].path), Some("Weigher.Logger"));
    assert_eq!((instances[1].area, instances[1].offset), (4, 8));
    let without = sample_with_library(|_| {}, Some(SectionId::Families));
    assert!(!Image::parse(&without).unwrap().has_library_code());
}

/// NX-34: the three tables are present together or absent together. Catches an image whose
/// instances no family table describes, or a family whose kinds are missing.
#[test]
fn the_three_tables_come_together() {
    for (without, missing) in [
        (SectionId::Families, SectionId::Families),
        (SectionId::Kinds, SectionId::Kinds),
        (SectionId::Instances, SectionId::Instances),
    ] {
        let bytes = sample_with_library(|_| {}, Some(without));
        assert_eq!(
            Image::parse(&bytes).and_then(|image| image.check_tables()),
            Err(ImageError::MissingSection(missing)),
            "without {without:?}"
        );
    }
}

/// NX-34: each family has exactly one exchange, one operation and one lifecycle entry with its
/// index, and no other entry has one of these kinds; kind 13 is kept and no entry has it. Catches a
/// family that the kernel could never call, an entry called for no family, and a part called twice.
#[test]
fn each_family_has_its_three_entries() {
    assert_eq!(
        verdict(|library| {
            library.entries.pop();
        }),
        refused(
            SectionId::Families,
            0,
            "family without its exchange, operation and lifecycle entries"
        )
    );
    // The sample's own entries are 0 and 1; the library's follow from 2.
    assert_eq!(
        verdict(|library| library.entries[1].kind = EntryKind::LibraryExchange as u32),
        refused(
            SectionId::Entry,
            3,
            "second library entry of its kind for its family"
        )
    );
    assert_eq!(
        verdict(|library| library.entries[2].index = 1),
        refused(SectionId::Entry, 4, "library entry of no family")
    );
    assert_eq!(
        verdict(|library| library.entries[2].kind = 13),
        refused(SectionId::Entry, 4, "unknown entry kind")
    );
}

/// NX-34's checks of a family, each on the field it names: the alignment, the field kept for the
/// diagnosis, the version that it converts from, the queue against the largest record (24 bytes
/// hold a record of 16, 23 do not; a record of 17 rounds up to 24, so it needs 32 bytes and 31 do
/// not), the largest record against the 28 bits of a record's length in the queue (NX-28), the
/// counts, the ranges and the names. Catches a family whose state or queue the kernel would lay out
/// wrongly, and one whose largest record no queue takes.
#[test]
fn a_family_is_checked_field_by_field() {
    let cases: [Case; 10] = [
        (
            |library| library.families[0].alignment = 3,
            "alignment not 1, 2, 4 or 8",
        ),
        (
            |library| library.families[0].diagnosis = 1,
            "field kept for the diagnosis not 0",
        ),
        (
            |library| library.families[0].converts_from = 2,
            "converts from a version not below its own",
        ),
        (
            |library| library.families[0].queue_bytes = 23,
            "largest record not 1 to 0x0FFF_FFFF bytes, or a queue that cannot hold it",
        ),
        (
            |library| library.families[0].largest_record = 0,
            "largest record not 1 to 0x0FFF_FFFF bytes, or a queue that cannot hold it",
        ),
        (
            |library| {
                (
                    library.families[0].largest_record,
                    library.families[0].queue_bytes,
                ) = (17, 31)
            },
            "largest record not 1 to 0x0FFF_FFFF bytes, or a queue that cannot hold it",
        ),
        (
            |library| {
                (
                    library.families[0].largest_record,
                    library.families[0].queue_bytes,
                ) = (0x1000_0000, 0x1000_0008)
            },
            "largest record not 1 to 0x0FFF_FFFF bytes, or a queue that cannot hold it",
        ),
        (
            |library| library.families[0].kinds = 0,
            "no kind or no instance",
        ),
        (
            |library| library.families[0].first_instance = 1,
            "kinds or instances not after the previous family's",
        ),
        (
            |library| library.families[0].name = 0,
            "library or family name not a string of STRINGS",
        ),
    ];
    for (change, reason) in cases {
        assert_eq!(
            verdict(change),
            refused(SectionId::Families, 0, reason),
            "{reason}"
        );
    }
    // The bounds themselves pass: a queue of exactly 24 bytes, a family that converts none.
    assert_eq!(
        verdict(|library| library.families[0].converts_from = NONE),
        Ok(())
    );
    assert_eq!(
        verdict(|library| (
            library.families[0].largest_record,
            library.families[0].queue_bytes
        ) = (17, 32)),
        Ok(())
    );
    assert_eq!(
        verdict(|library| (
            library.families[0].largest_record,
            library.families[0].queue_bytes
        ) = (0x0FFF_FFFF, 0x1000_0008)),
        Ok(())
    );
}

/// NX-34: no two families have the same library and family names. The second family repeats the
/// first's, with a kind and an instance of its own and its three entries. Catches two families
/// that a device's diagnosis and an online change could not tell apart.
#[test]
fn a_family_repeated_is_refused() {
    assert_eq!(
        verdict(|library| {
            let mut second = library.families[0];
            (second.first_kind, second.first_instance, second.instances) = (1, 2, 1);
            library.families.push(second);
            library.kinds.push(KindRecord {
                family: 1,
                ..library.kinds[0]
            });
            library.instances.push(InstanceRecord {
                family: 1,
                ..library.instances[0]
            });
            let entries: Vec<EntryRecord> = library
                .entries
                .iter()
                .map(|entry| EntryRecord { index: 1, ..*entry })
                .collect();
            library.entries.extend(entries);
        }),
        refused(SectionId::Families, 1, "library and family name repeated")
    );
}

/// NX-34's checks of a kind: its family, its reserved bytes, a function block type (`INT`, type 0,
/// is not), no type of another kind, none derived from another kind's type (`LogClient` extends
/// `TcpClient`). Catches a kind whose instances the kernel could not tell apart from another's.
#[test]
fn a_kind_is_checked() {
    assert_eq!(
        verdict(|library| library.kinds[0].family = 1),
        refused(
            SectionId::Kinds,
            0,
            "family not the one whose range holds it"
        )
    );
    assert_eq!(
        verdict(|library| library.kinds[0].reserved = 1),
        refused(SectionId::Kinds, 0, "reserved bytes not 0")
    );
    assert_eq!(
        verdict(|library| library.kinds[0].type_index = 0),
        refused(
            SectionId::Kinds,
            0,
            "type not a function block type of TYPES"
        )
    );
    assert_eq!(
        verdict(|library| {
            // `TcpClient` and its alias.
            library.types[0].size = 0;
            library.types[2].size = 0;
        }),
        refused(SectionId::Kinds, 0, "type of no bytes")
    );
    // A second kind of the family: `LogClient`, then `TcpClient` again.
    fn second_kind(library: &mut Library, type_index: u32) {
        library.families[0].kinds = 2;
        library.kinds.push(KindRecord {
            type_index,
            ..library.kinds[0]
        });
    }
    assert_eq!(
        verdict(|library| {
            let derived = library.kinds[0].type_index + 1;
            second_kind(library, derived);
        }),
        refused(SectionId::Kinds, 1, "type derives from another kind's type")
    );
    assert_eq!(
        verdict(|library| {
            let same = library.kinds[0].type_index;
            second_kind(library, same);
        }),
        refused(SectionId::Kinds, 0, "type of another kind")
    );
}

/// NX-34's checks of an instance: its family, its kind, its path, its type (its kind's or one
/// derived from it: `INT` is neither), its area (4, 5 or 6) and its place in it (a `LogClient` of 12
/// bytes at 24 would end past the area's 32nd byte), its reserved bytes, its variable (symbol 0 is the
/// program `Vat`, symbol 99 none), and its path from there: `Comm` does not begin with `Weigher`, and
/// `Weigher.Client` leads to offset 0. Catches an instance that the kernel would read outside the
/// program's memory, or whose bytes are another variable's.
#[test]
fn an_instance_is_checked() {
    let cases: [Case; 13] = [
        (
            |library| library.instances[1].family = 1,
            "family not the one whose range holds it",
        ),
        (
            |library| library.instances[1].kind = 1,
            "kind not one of its family's",
        ),
        (
            |library| library.instances[1].path = 0,
            "path not a string of STRINGS",
        ),
        (
            |library| library.instances[1].type_index = 0,
            "type neither its kind's nor derived from it",
        ),
        (
            |library| library.instances[1].area = 3,
            "area not 4, 5 or 6, or absent",
        ),
        (
            |library| library.instances[1].offset = 24,
            "instance outside its area",
        ),
        (
            |library| library.instances[1].reserved = 1,
            "reserved bytes not 0",
        ),
        (
            |library| library.instances[1].variable = 0,
            "variable not a program instance's own or a global",
        ),
        (
            |library| library.instances[1].variable = 99,
            "variable not a program instance's own or a global",
        ),
        (
            |library| library.instances[1].path = library.families[0].library,
            "path to no part of its variable",
        ),
        (
            |library| library.instances[1].path = library.instances[0].path,
            "path to no part of its variable",
        ),
        (
            |library| library.instances[1].type_index = library.instances[0].type_index,
            "path to another place or type",
        ),
        (
            |library| library.instances[1].offset = 12,
            "path to another place or type",
        ),
    ];
    for (change, reason) in cases {
        assert_eq!(
            verdict(change),
            refused(SectionId::Instances, 1, reason),
            "{reason}"
        );
    }
    // `Weigher` at 12 ends at the area's last byte, and so does its `Logger`, at 20.
    assert_eq!(
        verdict(|library| {
            library.variables[0].offset = 12;
            library.instances[0].offset = 12;
            library.instances[1].offset = 20;
        }),
        Ok(())
    );
}

/// NX-34's check of the order: the instances of a family come in NX-24's order, by their offsets in
/// one global, and each once. Catches an instance that the kernel would serve twice in a scan, and
/// instances served in another order than the build promises.
#[test]
fn the_instances_of_a_family_come_in_their_order() {
    let reason = "instance not after the one before it";
    assert_eq!(
        verdict(|library| library.instances.swap(0, 1)),
        refused(SectionId::Instances, 1, reason)
    );
    assert_eq!(
        verdict(|library| library.instances[1] = library.instances[0]),
        refused(SectionId::Instances, 1, reason)
    );
}

/// NX-23's and NX-24's layouts, from bytes laid out by hand in the tables' order: the families'
/// sixteen words, a kind's family and type and 8 reserved bytes, the low word first, and an
/// instance's seven words and 4 reserved bytes; the sections' numbers 20 to 22 and the entries' kinds 10 to 12 (§5.3, §5.4), 13
/// none. Catches a reader and a writer that agree with each other on a wrong place.
#[test]
fn the_records_have_nx23s_and_nx24s_layouts() {
    let words = |words: &[u32]| {
        words
            .iter()
            .flat_map(|word| word.to_le_bytes())
            .collect::<Vec<u8>>()
    };
    let family = words(&(1..=16).collect::<Vec<u32>>());
    let expected = FamilyRecord {
        library: 1,
        name: 2,
        version: 3,
        converts_from: 4,
        shared_bytes: 5,
        instance_bytes: 6,
        alignment: 7,
        queue_bytes: 8,
        largest_record: 9,
        diagnosis: 10,
        exchange_stack: 11,
        operation_stack: 12,
        first_kind: 13,
        kinds: 14,
        first_instance: 15,
        instances: 16,
    };
    assert_eq!(FamilyRecord::read(&family), expected);
    let mut out = [0; 64];
    expected.write(&mut out);
    assert_eq!(out.as_slice(), family);
    let kind = words(&[1, 2, 3, 4]);
    let expected = KindRecord {
        family: 1,
        type_index: 2,
        reserved: 3 | 4 << 32,
    };
    assert_eq!(KindRecord::read(&kind), expected);
    let mut out = [0; 16];
    expected.write(&mut out);
    assert_eq!(out.as_slice(), kind);
    let instance = words(&[1, 2, 3, 4, 5, 6, 7, 8]);
    let expected = InstanceRecord {
        family: 1,
        kind: 2,
        path: 3,
        type_index: 4,
        area: 5,
        offset: 6,
        variable: 7,
        reserved: 8,
    };
    assert_eq!(InstanceRecord::read(&instance), expected);
    let mut out = [0; 32];
    expected.write(&mut out);
    assert_eq!(out.as_slice(), instance);
    assert_eq!(
        (
            FamilyRecord::BYTES,
            KindRecord::BYTES,
            InstanceRecord::BYTES
        ),
        (64, 16, 32)
    );
    let sections = [SectionId::Families, SectionId::Kinds, SectionId::Instances];
    assert_eq!(sections.map(|id| id as u32), [20, 21, 22]);
    assert_eq!(
        sections.map(SectionId::name),
        ["FAMILIES", "KINDS", "INSTANCES"]
    );
    assert_eq!(
        [10, 11, 12, 13].map(EntryKind::from_raw),
        [
            Some(EntryKind::LibraryExchange),
            Some(EntryKind::LibraryOperation),
            Some(EntryKind::LibraryLifecycle),
            None
        ]
    );
}

/// NX-34: without the tables no entry has one of the kinds 10 to 12, and no task names one. Catches
/// library code that no family describes, and a task that would run a family's exchange as a
/// program.
#[test]
fn library_entries_need_the_tables_and_no_task_runs_one() {
    assert_eq!(
        verdict(|library| library.tables = false),
        refused(SectionId::Entry, 2, "library entry of no family")
    );
    assert_eq!(
        verdict(|library| library.task_program = 2),
        refused(SectionId::Tasks, 0, "program is no program body")
    );
}

/// NX-34 compares types, not the names that aliases give them: `LogClient` may extend
/// `TcpAlias`, and an instance may be declared as `TcpAlias`, in its record or in the structure that
/// holds it, all of the kind `TcpClient`; a
/// second kind `LogClient` that extends `TcpAlias` derives from the first kind's type. Catches a check
/// that compares a base's index unresolved.
#[test]
fn aliases_are_resolved() {
    assert_eq!(
        verdict(|library| library.types[1].base = library.kinds[0].type_index + 2),
        Ok(())
    );
    assert_eq!(
        verdict(|library| library.instances[0].type_index = library.kinds[0].type_index + 2),
        Ok(())
    );
    assert_eq!(
        verdict(|library| library.types[3].members[0].1 = library.kinds[0].type_index + 2),
        Ok(())
    );
    assert_eq!(
        verdict(|library| {
            let block = library.kinds[0].type_index;
            library.types[1].base = block + 2;
            library.families[0].kinds = 2;
            library.kinds.push(KindRecord {
                type_index: block + 1,
                ..library.kinds[0]
            });
        }),
        refused(SectionId::Kinds, 1, "type derives from another kind's type")
    );
}

/// A type is of its kind however many types lie between the two: `Weigher.Logger` of a block that
/// extends `LogClient` through 99 others, 101 bases below `TcpClient`. Catches a walk that ends after
/// a fixed number of bases, which the language does not bound.
#[test]
fn a_type_is_of_its_kind_through_any_number_of_bases() {
    assert_eq!(
        verdict(|library| {
            let block = library.kinds[0].type_index;
            // `LogClient` is `block + 1`, and the types after `Station` start at `block + 4`.
            for at in 0..100 {
                library.types.push(LibraryType {
                    name: "LogClient",
                    kind: type_kind::FUNCTION_BLOCK,
                    base: if at == 0 { block + 1 } else { block + 3 + at },
                    size: 12,
                    ..LibraryType::default()
                });
            }
            library.instances[1].type_index = block + 103;
            library.types[3].members[1].1 = block + 103;
        }),
        Ok(())
    );
}

/// NX-23's library area of the sample: the state block, the 16-byte shared record and two 8-byte
/// instance records, 32 bytes; the queue, 24 bytes, at 32; the kernel's records, 64 bytes and 8 per
/// instance, 80 bytes, at 56: 136 bytes. Instance records of 4 bytes are rounded up to the alignment
/// of 8, so the area stays 136 (128 without the rounding); a queue of 25 bytes ends at 57 and moves
/// the kernel's records to 64: 144. Records of 0x7FFF_FFC0 bytes give 0xFFFF_FFF8 bytes, which fit
/// 32 bits; of 0x7FFF_FFC8, 0x1_0000_0008, which do not, and step 5 refuses them (NX-34). Every
/// field at its largest with an alignment of 1, read without the other checks, is refused without an
/// overflow: the block alone takes 2^64 - 2^32 bytes. Without library code the area is empty. Catches
/// a part not at a multiple of 8, a record not rounded to the alignment, a size that wraps or
/// overflows, and a step 5 that does not check the size.
#[test]
fn the_library_area_is_nx23s_sum() {
    let area = |change: fn(&mut Library)| {
        let bytes = sample_with_library(change, None);
        let image = Image::parse(&bytes).unwrap();
        image.check_tables().and_then(|()| image.library_area())
    };
    let past = || {
        refused(
            SectionId::Families,
            0,
            "library area past 0xFFFF_FFFF bytes",
        )
    };
    assert_eq!(area(|_| {}), Ok(136));
    assert_eq!(
        area(|library| library.families[0].instance_bytes = 4),
        Ok(136)
    );
    assert_eq!(
        area(|library| library.families[0].queue_bytes = 25),
        Ok(144)
    );
    assert_eq!(
        area(|library| library.families[0].instance_bytes = 0x7FFF_FFC0),
        Ok(0xFFFF_FFF8)
    );
    assert_eq!(
        verdict(|library| library.families[0].instance_bytes = 0x7FFF_FFC8),
        past()
    );
    let largest = sample_with_library(
        |library| {
            let family = &mut library.families[0];
            family.alignment = 1;
            family.shared_bytes = u32::MAX;
            family.instance_bytes = u32::MAX;
            family.instances = u32::MAX;
            family.queue_bytes = u32::MAX;
        },
        None,
    );
    let image = Image::parse(&largest).unwrap();
    assert_eq!(image.library_area().map(|_| ()), past());
    let without = sample_with_library(|library| library.tables = false, None);
    assert_eq!(Image::parse(&without).unwrap().library_area(), Ok(0));
}
