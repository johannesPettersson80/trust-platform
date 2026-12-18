//! The tables of library code (specification 44 §8.11: NX-23, NX-24) and the checks of step 5 that
//! NX-34 adds for them, on the sample image of the image tests with library code: one family,
//! `Comm.sockets`, of one kind, `TcpClient`, with two instances in the global area, `Main.Client`, a
//! `TcpClient` at offset 0, and `Main.Logger`, a `LogClient`, which extends `TcpClient`, at offset 8,
//! both declared as globals for the walk. The global area holds 32 bytes; a `TcpClient` takes 8 and a
//! `LogClient` 12. `TcpAlias`, after them in `TYPES`, is an alias of `TcpClient`. Every expected value
//! is worked out from the specification.

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use super::super::tests::sample_with_library;
use super::super::{
    ImageWriter, MemberDetail, StringPool, SymbolRecord, TypeRecord, SYMBOL_INSTANCE,
    TABLE_PREFIX_BYTES,
};
use super::*;

/// A type that the sample adds for library code: a function block or a class with its base,
/// [`NONE`] for none, its number of interfaces and their names' string offsets, or an alias with the
/// type it names.
#[derive(Clone, Default)]
pub(in crate::native::image) struct LibraryType {
    pub name: &'static str,
    pub kind: u32,
    pub base: u32,
    pub size: u32,
    pub interfaces: u32,
    pub names: Vec<u32>,
    /// An array's dimensions, its element in `base`.
    pub dimensions: Vec<(i64, i64)>,
    /// A structure's, function block's or class's members, before its base.
    pub members: Vec<MemberDetail>,
}

/// String offsets of the pool for the tests' own variables and paths.
#[derive(Clone, Copy)]
pub(in crate::native::image) struct Spare {
    /// `Main.Extra` and its canonical name.
    pub extra: [u32; 2],
    /// `Main.Clients` and its canonical name.
    pub clients: [u32; 2],
    /// `Main.Clients[1,0]`, `[1,1]`, `[2,0]` and `[2,1]`.
    pub elements: [u32; 4],
}

/// A global function block instance: its canonical and display names, its type, its offset in the
/// global area and its size.
pub(in crate::native::image) fn global(
    names: [u32; 2],
    type_index: u32,
    offset: u32,
    size: u32,
) -> SymbolRecord {
    SymbolRecord {
        canonical: names[1],
        display: names[0],
        type_index,
        area: 4,
        flags: SYMBOL_INSTANCE,
        noinit: false,
        hidden: false,
        owner: 0,
        offset,
        size,
        parent: NONE,
        pou: 0,
    }
}

/// The library tables, entries and types that the sample writes, for a test to change.
pub(in crate::native::image) struct Library {
    pub families: Vec<FamilyRecord>,
    pub kinds: Vec<KindRecord>,
    pub instances: Vec<InstanceRecord>,
    pub entries: Vec<EntryRecord>,
    pub types: Vec<LibraryType>,
    /// The global variables that the walk finds the instances in, sorted by canonical name.
    pub globals: Vec<SymbolRecord>,
    /// Strings for the tests' own variables and paths.
    pub spare: Spare,
    /// Whether the sample writes the three tables; the entries are written in any case.
    pub tables: bool,
    /// The entry that the sample's task runs, its program body (0) unless a test changes it.
    pub task_program: u32,
}

impl Library {
    /// The sample's tables with their strings added to `strings`, as `change` leaves them.
    pub(in crate::native::image) fn written(
        strings: &mut StringPool,
        block: u32,
        change: fn(&mut Library),
    ) -> Self {
        let mut library = Self::sample(strings, block);
        change(&mut library);
        library
    }

    /// Writes the three tables, unless a test leaves them out.
    pub(in crate::native::image) fn write(&self, writer: &mut ImageWriter) {
        if self.tables {
            writer.table(&self.families, &[]);
            writer.table(&self.kinds, &[]);
            writer.table(&self.instances, &[]);
        }
    }

    /// Adds the library's types to the sample's, after its other records, which move the details on
    /// by their 24 bytes each. A block's or class's detail is its base, its number of interfaces and
    /// their names, without members, and an alias's the type it names (§5.8).
    pub(in crate::native::image) fn add_types(
        &self,
        types: &mut Vec<TypeRecord>,
        details: &mut Vec<u8>,
        strings: &mut StringPool,
    ) {
        let added = u32::try_from(self.types.len() * TypeRecord::BYTES).unwrap();
        for ty in types.iter_mut().filter(|ty| ty.detail != 0) {
            ty.detail += added;
        }
        let start = TABLE_PREFIX_BYTES + (types.len() + self.types.len()) * TypeRecord::BYTES;
        for ty in &self.types {
            types.push(TypeRecord {
                kind: ty.kind,
                name: strings.add(ty.name),
                size: ty.size,
                alignment: 4,
                detail: u32::try_from(start + details.len()).unwrap(),
                count: u32::try_from(ty.dimensions.len() + ty.members.len()).unwrap(),
            });
            for member in &ty.members {
                for word in [member.name, member.type_index, member.offset, member.flags] {
                    details.extend_from_slice(&word.to_le_bytes());
                }
            }
            if ty.kind == type_kind::STRUCT {
                continue;
            }
            details.extend_from_slice(&ty.base.to_le_bytes());
            if ty.kind == type_kind::ARRAY {
                details.extend_from_slice(&[0; 4]);
                for (lower, upper) in &ty.dimensions {
                    details.extend_from_slice(&lower.to_le_bytes());
                    details.extend_from_slice(&upper.to_le_bytes());
                }
            } else if ty.kind != type_kind::ALIAS {
                details.extend_from_slice(&ty.interfaces.to_le_bytes());
                details.extend(ty.names.iter().flat_map(|name| name.to_le_bytes()));
            }
        }
    }

    /// The sample's tables, valid, their strings added to `strings`: `block` is the index of
    /// `TcpClient` in `TYPES`, with `LogClient` and `TcpAlias` after it. The family's queue holds its
    /// largest record, 16 bytes, rounded up to 8, and 8 bytes more: 24 bytes.
    pub(in crate::native::image) fn sample(strings: &mut StringPool, block: u32) -> Self {
        let mut add = |names: &[&str]| {
            names
                .iter()
                .map(|name| strings.add(name))
                .collect::<Vec<_>>()
        };
        let [library, name, client, logger] =
            add(&["Comm", "sockets", "Main.Client", "Main.Logger"])[..]
        else {
            unreachable!()
        };
        let canonical = add(&["MAIN.CLIENT", "MAIN.LOGGER"]);
        let spare = add(&[
            "Main.Extra",
            "MAIN.EXTRA",
            "Main.Clients",
            "MAIN.CLIENTS",
            "Main.Clients[1,0]",
            "Main.Clients[1,1]",
            "Main.Clients[2,0]",
            "Main.Clients[2,1]",
        ]);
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
            interfaces: 0,
            names: Vec::new(),
            dimensions: Vec::new(),
            members: Vec::new(),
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
                    reserved: 0,
                },
                InstanceRecord {
                    family: 0,
                    kind: 0,
                    path: logger,
                    type_index: block + 1,
                    area: 4,
                    offset: 8,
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
            ],
            globals: vec![
                global([client, canonical[0]], block, 0, 8),
                global([logger, canonical[1]], block + 1, 8, 12),
            ],
            spare: Spare {
                extra: [spare[0], spare[1]],
                clients: [spare[2], spare[3]],
                elements: [spare[4], spare[5], spare[6], spare[7]],
            },
            tables: true,
            task_program: 0,
        }
    }
}

/// A change of the sample's tables and the reason that the checks then give.
type Case = (fn(&mut Library), &'static str);

/// The checks' verdict on the sample as `change` leaves it.
/// Step 5's checks of the sample changed by `change`, then NX-34's walk.
fn verdict(change: fn(&mut Library)) -> Result<(), ImageError> {
    let bytes = sample_with_library(change, None);
    let image = Image::parse(&bytes)?;
    image.check_tables()?;
    image.check_family_walk()
}

/// The index of `TcpClient`, the sample's kind, in `TYPES`.
fn block() -> u32 {
    let bytes = sample_with_library(|_| {}, None);
    let image = Image::parse(&bytes).unwrap();
    image
        .table::<KindRecord>()
        .unwrap()
        .get(0)
        .unwrap()
        .type_index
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
    assert_eq!(image.check_family_walk(), Ok(()));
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
    assert_eq!(image.string(instances[1].path), Some("Main.Logger"));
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
/// not), the counts, the ranges and the names. Catches a family whose state or queue the kernel
/// would lay out wrongly.
#[test]
fn a_family_is_checked_field_by_field() {
    let cases: [Case; 9] = [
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
            "largest record of no bytes, or a queue that cannot hold it",
        ),
        (
            |library| library.families[0].largest_record = 0,
            "largest record of no bytes, or a queue that cannot hold it",
        ),
        (
            |library| {
                (
                    library.families[0].largest_record,
                    library.families[0].queue_bytes,
                ) = (17, 31)
            },
            "largest record of no bytes, or a queue that cannot hold it",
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
/// bytes at 20 ends at the area's 32nd byte; at 24 it would end past it), its reserved bytes.
/// Catches an instance that the kernel would read outside the program's memory.
#[test]
fn an_instance_is_checked() {
    let cases: [Case; 7] = [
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
    ];
    for (change, reason) in cases {
        assert_eq!(
            verdict(change),
            refused(SectionId::Instances, 1, reason),
            "{reason}"
        );
    }
    // At 20 with its variable, which the walk finds there.
    assert_eq!(
        verdict(|library| {
            library.instances[1].offset = 20;
            library.globals[1].offset = 20;
        }),
        Ok(())
    );
}

/// NX-23's and NX-24's layouts, from bytes laid out by hand in the tables' order: the families'
/// sixteen words, a kind's family and type, an instance's six words, each with 8 reserved bytes, the
/// low word first; the sections' numbers 20 to 22 and the entries' kinds 10 to 12 (§5.3, §5.4), 13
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
        reserved: 7 | 8 << 32,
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
/// `TcpAlias`, and an instance may be declared as `TcpAlias`, both of the kind `TcpClient`; a
/// second kind `LogClient` that extends `TcpAlias` derives from the first kind's type. An alias that
/// names itself, and bases that lead back to a type, directly or through an alias, are refused.
/// Catches a check that compares a base's index unresolved, and a walk that never ends.
#[test]
fn aliases_are_resolved_and_cycles_refused() {
    assert_eq!(
        verdict(|library| library.types[1].base = library.kinds[0].type_index + 2),
        Ok(())
    );
    assert_eq!(
        verdict(|library| library.instances[0].type_index = library.kinds[0].type_index + 2),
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
    assert_eq!(
        verdict(|library| {
            let alias = library.kinds[0].type_index + 2;
            (library.types[1].base, library.types[2].base) = (alias, alias);
        }),
        refused(SectionId::Instances, 1, UNRESOLVED)
    );
    assert_eq!(
        verdict(|library| library.types[0].base = library.kinds[0].type_index + 1),
        refused(
            SectionId::Kinds,
            0,
            "type's bases form a cycle or nest too deep"
        )
    );
    assert_eq!(
        verdict(|library| library.types[0].base = library.kinds[0].type_index + 2),
        refused(
            SectionId::Kinds,
            0,
            "type's bases form a cycle or nest too deep"
        )
    );
}

/// NX-34 follows only the bases that IEC 61131-3 allows: a function block extends a function block
/// or a class, a class only a class (specification 04 §5). A class `LogClient` that extends
/// `TcpClient`, directly or through `TcpAlias`, and a block that extends `INT` are refused. Catches a
/// check that takes an inheritance that no program can declare for a derivation.
#[test]
fn only_the_bases_that_iec_allows_are_followed() {
    let reason = "type extends a type that it may not";
    assert_eq!(
        verdict(|library| library.types[1].kind = type_kind::CLASS),
        refused(SectionId::Instances, 1, reason)
    );
    assert_eq!(
        verdict(|library| {
            library.types[1].kind = type_kind::CLASS;
            library.types[1].base = library.kinds[0].type_index + 2;
        }),
        refused(SectionId::Instances, 1, reason)
    );
    assert_eq!(
        verdict(|library| library.types[1].base = 0),
        refused(SectionId::Instances, 1, reason)
    );
}

/// A base is read with its block's whole detail, as the debugger reads it: the list of interfaces
/// lies inside `TYPES` and names strings of the pool (§5.8). 256 interfaces without their names run
/// past the table, and a name outside the pool is refused; the family's library name is a string.
/// Catches a walk that reads a base from a detail cut short.
#[test]
fn a_base_is_read_with_its_whole_detail() {
    assert_eq!(
        verdict(|library| library.types[1].interfaces = 256),
        refused(SectionId::Instances, 1, UNREADABLE)
    );
    assert_eq!(
        verdict(|library| {
            library.types[1].interfaces = 1;
            library.types[1].names = vec![0xFFFF_FF00];
        }),
        refused(SectionId::Instances, 1, UNREADABLE)
    );
    assert_eq!(
        verdict(|library| {
            library.types[1].interfaces = 1;
            library.types[1].names = vec![library.families[0].library];
        }),
        Ok(())
    );
}

/// A type resolves through at most 64 aliases (§5.8: a type nests 64 edges deep, 65 types):
/// `Main.Client` declared as the last of a chain of 64 aliases of `TcpClient` is of its kind, and as
/// the last of 65 it is refused. Catches a bound that refuses a table that the specification allows,
/// and one that never ends.
#[test]
fn aliases_resolve_to_the_nesting_bound() {
    fn chain(library: &mut Library, aliases: u32) {
        let block = library.kinds[0].type_index;
        // `TcpAlias`, at `block + 2`, names `TcpClient`; each further alias names the one before it.
        for at in 3..=aliases + 1 {
            library.types.push(LibraryType {
                name: "TcpAlias",
                kind: type_kind::ALIAS,
                base: block + at - 1,
                size: 8,
                interfaces: 0,
                names: Vec::new(),
                dimensions: Vec::new(),
                members: Vec::new(),
            });
        }
        library.instances[0].type_index = block + aliases + 1;
    }
    assert_eq!(verdict(|library| chain(library, 64)), Ok(()));
    assert_eq!(
        verdict(|library| chain(library, 65)),
        refused(SectionId::Instances, 0, UNRESOLVED)
    );
}

/// A type nests at most 64 bases deep (§5.8), counted to its root, past its kind's type too:
/// `LogClient`, which extends `TcpClient`, is of its kind when `TcpClient` has 63 bases above it, 64
/// in all, and refused when `TcpClient` has 64, which `TcpClient` itself may have. Catches a walk that
/// stops at the kind and admits a type deeper than the bound.
#[test]
fn bases_count_to_the_root() {
    fn above(library: &mut Library, bases: u32) {
        let block = library.kinds[0].type_index;
        // `TcpClient`'s bases follow `TcpAlias`, from `block + 3` on, each extending the next.
        library.types[0].base = block + 3;
        for at in 0..bases {
            library.types.push(LibraryType {
                name: "Base",
                kind: type_kind::FUNCTION_BLOCK,
                base: if at + 1 < bases { block + 4 + at } else { NONE },
                size: 8,
                interfaces: 0,
                names: Vec::new(),
                dimensions: Vec::new(),
                members: Vec::new(),
            });
        }
    }
    assert_eq!(verdict(|library| above(library, 63)), Ok(()));
    assert_eq!(
        verdict(|library| above(library, 64)),
        refused(
            SectionId::Instances,
            1,
            "type's bases form a cycle or nest too deep"
        )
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

/// NX-34's walk on the sample: the globals `Main.Client` and `Main.Logger`, by offset, are the
/// family's two instances in `INSTANCES`' order. An instance listed at another offset than its
/// variable's, at another path, or before one that the walk finds first, one more global of the
/// kind that `INSTANCES` does not list, and a listed instance without its variable are refused.
/// Catches a table of instances that the kernel's walk would not find as listed.
#[test]
fn the_walk_finds_the_listed_instances() {
    let not_found = "not the instance that the walk finds";
    assert_eq!(
        verdict(|library| library.instances[1].offset = 20),
        refused(SectionId::Instances, 1, not_found)
    );
    assert_eq!(
        verdict(|library| library.instances[1].path = library.families[0].name),
        refused(SectionId::Instances, 1, not_found)
    );
    // `Main.Logger` at 0 and `Main.Client` at 12: the walk finds `Main.Logger` first.
    assert_eq!(
        verdict(|library| {
            (library.globals[0].offset, library.instances[0].offset) = (12, 12);
            (library.globals[1].offset, library.instances[1].offset) = (0, 0);
        }),
        refused(SectionId::Instances, 0, not_found)
    );
    // `Main.Extra`, a `TcpClient` at 20, sorts between the two by its canonical name.
    assert_eq!(
        verdict(|library| {
            let extra = global(library.spare.extra, library.kinds[0].type_index, 20, 8);
            library.globals.insert(1, extra);
        }),
        refused(
            SectionId::Families,
            0,
            "the walk finds an instance that INSTANCES does not list"
        )
    );
    assert_eq!(
        verdict(|library| {
            library.globals.pop();
        }),
        refused(
            SectionId::Instances,
            1,
            "an instance that the walk does not find"
        )
    );
}

/// The walk visits an array's elements in row-major order, the last index moving fastest, and names
/// each `[i,j]` (NX-24): `Main.Clients`, an `ARRAY[1..2, 0..1] OF TcpClient` of 32 bytes, holds the
/// family's four instances `Main.Clients[1,0]`, `[1,1]`, `[2,0]` and `[2,1]` at 0, 8, 16 and 24.
/// The second and third listed the other way round are refused at the second. Catches a walk in
/// column-major order and paths that name the elements otherwise.
/// The sample with `Main.Clients`, an `ARRAY[1..2, 0..1] OF TcpClient` of 32 bytes, in place of its
/// two globals, and the family's four instances in it: `Main.Clients[1,0]`, `[1,1]`, `[2,0]` and
/// `[2,1]` at 0, 8, 16 and 24.
fn array_of_clients(library: &mut Library) {
    let block = library.kinds[0].type_index;
    library.types.push(LibraryType {
        name: "ClientArray",
        kind: type_kind::ARRAY,
        base: block,
        size: 32,
        interfaces: 0,
        names: Vec::new(),
        dimensions: vec![(1, 2), (0, 1)],
        members: Vec::new(),
    });
    library.globals = vec![global(library.spare.clients, block + 3, 0, 32)];
    let template = library.instances[0];
    library.instances = (0..4)
        .map(|at| InstanceRecord {
            path: library.spare.elements[at as usize],
            offset: 8 * at,
            ..template
        })
        .collect();
    library.families[0].instances = 4;
}

#[test]
fn the_walk_names_an_arrays_elements_in_row_major_order() {
    assert_eq!(verdict(array_of_clients), Ok(()));
    assert_eq!(
        verdict(|library| {
            array_of_clients(library);
            let paths = library.spare.elements;
            (library.instances[1].path, library.instances[2].path) = (paths[2], paths[1]);
        }),
        refused(
            SectionId::Instances,
            1,
            "not the instance that the walk finds"
        )
    );
}

/// The walk counts an array's elements and checks that they lie inside it before it visits one
/// (specification 34 LOAD-04): `Main.Clients`, an `ARRAY[1..2, 0..1] OF TcpClient`, declared with 31
/// bytes, one less than its 4 elements of 8 bytes take, and as an `ARRAY[1..65536, 1..65536] OF
/// TcpClient`, of 2^32 elements, one more than 32 bits count, is refused at its type. Catches a walk
/// that steps through elements that its array has no bytes for, and a count that saturates.
#[test]
fn the_walk_visits_only_elements_inside_their_array() {
    assert_eq!(
        verdict(|library| {
            array_of_clients(library);
            library.types[3].size = 31;
        }),
        refused(
            SectionId::Types,
            block() + 3,
            "elements past the array's bytes"
        )
    );
    assert_eq!(
        verdict(|library| {
            array_of_clients(library);
            library.types[3].dimensions = vec![(1, 65_536), (1, 65_536)];
        }),
        refused(
            SectionId::Types,
            block() + 3,
            "array of more than 0xFFFF_FFFF elements"
        )
    );
}

/// The check's walk and today's engines' walk (`reflect::walk_instances`, NX-24) visit the same
/// instances of `image` in the same order, at the same places, with the same types and paths,
/// descending into every instance.
fn walks_agree(image: &Image<'_>) {
    let mut engines = Vec::new();
    crate::native::reflect::walk_instances(image, &mut |path, located| {
        engines.push((String::from(path), located));
        crate::native::reflect::Walk::Descend
    })
    .unwrap();
    let types = Types::of(image).unwrap();
    let mut visits = 0;
    image
        .walk(&types, &mut |visited| {
            let (path, located) = &engines[visits];
            let place = crate::native::memory::Place::Area {
                area: visited.area,
                offset: visited.offset,
            };
            assert_eq!(
                (place, visited.type_index),
                (located.place, located.type_index)
            );
            assert!(visited.path_is(&types, path)?, "{path}");
            visits += 1;
            Ok(super::super::walk::Next::Descend)
        })
        .unwrap();
    assert_eq!(visits, engines.len());
    assert!(visits >= 2);
}

/// The check's walk is today's engines' walk on the sample and on the array of instances. Catches a
/// check whose walk drifts from the walk that finds the blocks.
#[test]
fn the_walk_is_the_engines_walk() {
    for change in [|_: &mut Library| {}, array_of_clients] {
        let bytes = sample_with_library(change, None);
        walks_agree(&Image::parse(&bytes).unwrap());
    }
}

/// `Main.Client` declared as the last of `aliases` aliases of `TcpClient`: `TcpAlias`, at
/// `block + 2`, names `TcpClient`, and each further alias names the one before it.
fn client_through(library: &mut Library, aliases: u32) {
    let block = library.kinds[0].type_index;
    for at in 3..=aliases + 1 {
        library.types.push(LibraryType {
            name: "TcpAlias",
            kind: type_kind::ALIAS,
            base: block + at - 1,
            size: 8,
            interfaces: 0,
            names: Vec::new(),
            dimensions: Vec::new(),
            members: Vec::new(),
        });
    }
    library.globals[0].type_index = block + aliases + 1;
}

/// Whether today's engines' walk fails on `image`.
fn engines_fail(image: &Image<'_>) -> bool {
    crate::native::reflect::walk_instances(image, &mut |_, _| crate::native::reflect::Walk::Descend)
        .is_err()
}

/// The check's walk reads an alias chain as far as the engines' walk does (`reflect`'s `MAX_DEPTH`
/// records: 31 aliases): `Main.Client` declared through 31 aliases of `TcpClient` passes and both
/// walks find it alike; through 32, the check refuses its type and the engines' walk fails. Catches a
/// check that admits a variable that the engines cannot walk, or refuses one that they can.
#[test]
fn the_walk_resolves_aliases_as_the_engines_walk() {
    let bytes = sample_with_library(|library| client_through(library, 31), None);
    let image = Image::parse(&bytes).unwrap();
    assert_eq!(image.check_tables(), Ok(()));
    assert_eq!(image.check_family_walk(), Ok(()));
    walks_agree(&image);
    let bytes = sample_with_library(|library| client_through(library, 32), None);
    let image = Image::parse(&bytes).unwrap();
    assert_eq!(image.check_tables(), Ok(()));
    assert_eq!(
        image.check_family_walk(),
        refused(SectionId::Types, block() + 33, "type does not resolve")
    );
    assert!(engines_fail(&image));
}

/// An array's elements take the bytes of their type: `Main.Clients` as an `ARRAY[1..2, 0..1]` of
/// `TcpAlias` declaring 4 bytes for the 8 of `TcpClient`, 16 bytes in all, would lay the four
/// instances over each other at 0, 4, 8 and 12, and is refused at its type. Catches a walk that steps
/// by the bytes an alias declares instead of its type's.
#[test]
fn an_arrays_elements_take_their_types_bytes() {
    assert_eq!(
        verdict(|library| {
            array_of_clients(library);
            let block = library.kinds[0].type_index;
            library.types[2].size = 4;
            library.types[3].base = block + 2;
            library.types[3].size = 16;
            library.globals[0].size = 16;
            for (at, instance) in (0u32..).zip(library.instances.iter_mut()) {
                instance.offset = 4 * at;
            }
        }),
        refused(
            SectionId::Types,
            block() + 3,
            "element's bytes not its type's"
        )
    );
}

/// `Main.Extra` at 8, of an `ARRAY[0..0]` of an `ARRAY[0..0]` and so on, 32 arrays of `size` bytes
/// whose innermost elements are of type `innermost`, which lies 32 levels below the variable, the
/// deepest the walk goes; `Main.Logger` and its instance move to 20, after it.
fn deep_extra(library: &mut Library, innermost: u32, size: u32) {
    let block = library.kinds[0].type_index;
    let mut element = innermost;
    for _ in 0..32 {
        library.types.push(LibraryType {
            name: "Deep",
            kind: type_kind::ARRAY,
            base: element,
            size,
            dimensions: vec![(0, 0)],
            ..LibraryType::default()
        });
        element = block + u32::try_from(library.types.len()).unwrap() - 1;
    }
    library
        .globals
        .insert(1, global(library.spare.extra, element, 8, size));
    library.globals[2].offset = 20;
    library.instances[1].offset = 20;
}

/// At the deepest level the walk still reads what the engines' walk reads there, without going
/// below it: an array whose element type does not resolve, 32 levels below `Main.Extra`, and a
/// structure there whose member's name lies outside `STRINGS` are refused at their types before the
/// walk reaches `Main.Logger`, as the engines' walk fails there. Catches a check that admits a
/// program whose walk the engines cannot finish.
#[test]
fn the_walk_reads_the_deepest_level_as_the_engines_walk() {
    fn unresolved(library: &mut Library) {
        library.types.push(LibraryType {
            name: "Broken",
            kind: type_kind::ARRAY,
            base: 0xFFFF,
            dimensions: vec![(0, 0)],
            ..LibraryType::default()
        });
        deep_extra(library, library.kinds[0].type_index + 3, 0);
    }
    fn unnamed(library: &mut Library) {
        let block = library.kinds[0].type_index;
        library.types.push(LibraryType {
            name: "Broken",
            kind: type_kind::STRUCT,
            size: 8,
            members: vec![MemberDetail {
                name: 0xFFFF_FF00,
                type_index: block,
                offset: 0,
                flags: 0,
            }],
            ..LibraryType::default()
        });
        deep_extra(library, block + 3, 8);
    }
    let check = |change: fn(&mut Library), reason: &'static str| {
        let bytes = sample_with_library(change, None);
        let image = Image::parse(&bytes).unwrap();
        assert_eq!(image.check_tables(), Ok(()), "{reason}");
        assert_eq!(
            image.check_family_walk(),
            refused(SectionId::Types, block() + 3, reason)
        );
        assert!(engines_fail(&image), "{reason}");
    };
    check(unresolved, "type does not resolve");
    check(unnamed, "members do not read");
}
