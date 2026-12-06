//! Specification 39 §16.2 item 2 and §7.2, on an image written by hand: the running program may
//! come from another build (specification 44 §5.3), whose image holds what the image format allows
//! and this compiler never writes. A type that the type table names through an alias (§5.8, kind
//! 112; this compiler resolves an alias before it writes the table) is its base type to every
//! check, as it is to the program. A symbol without storage is no global or program instance, so
//! no path starts at it, also where it is named as an identifier (this compiler names the symbol of
//! a POU `@` and the POU's name, §5.7). The image is written for
//!
//! ```text
//! TYPE Point : STRUCT X : REAL; Y : REAL; END_STRUCT END_TYPE     (* 8 bytes *)
//! TYPE Place : Point; END_TYPE                                     (* an ALIAS record *)
//! PROGRAM Main VAR Here : Point; There : Place; END_VAR            (* P 0, P 8 *)
//! (* and a function Calc, whose symbol CALC has no storage, with a variable Count at G 0 *)
//! ```

use trust_runtime_core::native::image::{
    type_kind, AreaRecord, CodeImage, EntryKind, EntryRecord, FileRecord, Image, ImageWriter,
    IoBindRecord, MemberDetail, MemoryFigure, Record, RetainRecord, SectionId, StmtRecord,
    StringPool, SymbolRecord, Target, TaskRecord, TypeRecord, NONE, SYMBOL_PROGRAM,
    TABLE_PREFIX_BYTES,
};

use super::running_tests::path;
use super::*;
use crate::harness::CompileSession;

/// The program the image is written for, which its declarations check as the editor does.
const SOURCE: &str = r#"
TYPE Point :
STRUCT
    X : REAL;
    Y : REAL;
END_STRUCT
END_TYPE
TYPE Place : Point; END_TYPE

PROGRAM Main
VAR
    Here : Point;
    There : Place;
END_VAR
END_PROGRAM
"#;

const REAL: u32 = 0;
const POINT: u32 = 1;
const PLACE: u32 = 2;
const MAIN: u32 = 3;

/// The image of [`SOURCE`], its variable `There` of the alias `Place`.
fn image() -> Vec<u8> {
    let mut strings = StringPool::new();
    // A detail offset counts from the start of the TYPES section, past its prefix and its records.
    let base = u32::try_from(TABLE_PREFIX_BYTES + 4 * TypeRecord::BYTES).unwrap();
    let mut details = Vec::new();
    let mut members = |details: &mut Vec<u8>, rows: &[(&str, u32, u32)]| {
        let at = base + u32::try_from(details.len()).unwrap();
        for &(name, type_index, offset) in rows {
            let member = MemberDetail {
                name: strings.add(name),
                type_index,
                offset,
                flags: 0,
            };
            details.extend_from_slice(&member.bytes());
        }
        at
    };
    let point = members(&mut details, &[("X", REAL, 0), ("Y", REAL, 4)]);
    let main = members(&mut details, &[("Here", POINT, 0), ("There", PLACE, 8)]);
    // An alias's detail is its base type.
    let place = base + u32::try_from(details.len()).unwrap();
    details.extend_from_slice(&POINT.to_le_bytes());
    let record = |kind, name, size, detail, count| TypeRecord {
        kind,
        name,
        size,
        alignment: 4,
        detail,
        count,
    };
    let types = [
        record(type_kind::REAL, strings.add("REAL"), 4, 0, 0),
        record(type_kind::STRUCT, strings.add("Point"), 8, point, 2),
        record(type_kind::ALIAS, strings.add("Place"), 8, place, 0),
        record(type_kind::PROGRAM, strings.add("Main"), 16, main, 2),
    ];
    // Sorted by canonical name: `CALC` without storage, its variable `CALC.COUNT` in the globals'
    // area, and the instance `MAIN`, the parent of its variables.
    let mut symbol =
        |canonical: &str, display: &str, type_index, area, offset, size, parent| SymbolRecord {
            canonical: strings.add(canonical),
            display: strings.add(display),
            type_index,
            area,
            flags: if canonical == "MAIN" {
                SYMBOL_PROGRAM
            } else {
                0
            },
            noinit: false,
            hidden: false,
            owner: 0,
            offset,
            size,
            parent,
            pou: if canonical == "MAIN" { 0 } else { NONE },
        };
    let symbols = [
        symbol("CALC", "Calc", NONE, 0, 0, 0, NONE),
        symbol("CALC.COUNT", "Calc.Count", REAL, 4, 0, 4, 0),
        symbol("MAIN", "Main", MAIN, 6, 0, 16, NONE),
        symbol("MAIN.HERE", "Main.Here", POINT, 6, 0, 8, 2),
        symbol("MAIN.THERE", "Main.There", PLACE, 6, 8, 8, 2),
    ];
    let label = strings.add("main.st");
    // A parse reads neither the target nor the interface version; admission does.
    let mut writer = ImageWriter::new(Target::X86_64, 0);
    writer.module(CodeImage {
        code: vec![0; 64],
        rodata: Vec::new(),
        rodata_distance: 64,
    });
    writer.table(
        &[EntryRecord {
            kind: EntryKind::ColdInit as u32,
            index: 0,
            code_offset: 0,
        }],
        &[],
    );
    let area = |id: u32, length: u64| AreaRecord {
        id,
        length,
        alignment: 8,
        flags: 0,
        init_offset: 0,
    };
    writer.table(
        &[
            area(1, 0),
            area(2, 0),
            area(3, 0),
            area(4, 4),
            area(5, 0),
            area(6, 16),
        ],
        &[],
    );
    writer.section(SectionId::Init, Vec::new());
    writer.table::<TaskRecord>(&[], &[]);
    writer.table::<IoBindRecord>(&[], &[]);
    writer.table(&symbols, &[]);
    writer.table(&types, &details);
    writer.table::<StmtRecord>(&[], &[]);
    writer.table::<RetainRecord>(&[], &[]);
    writer.table(
        &[FileRecord {
            label,
            source_offset: NONE,
            source_length: 0,
        }],
        &[],
    );
    let figure = MemoryFigure {
        total: 1000,
        stack: 64,
        ..MemoryFigure::default()
    };
    writer.section(SectionId::MemFig, figure.bytes().to_vec());
    writer.section(SectionId::Strings, strings.into_bytes());
    writer.finish().expect("the image writes")
}

/// Worked by hand: `Place` is `Point`, so `Main.There` names a `Point` structure, as `Main.Here`
/// does, and as the program's declarations name it. Catches a check that reads the alias record's
/// own kind, which no value has, so that the image named nothing at `Main.There` and a deployment
/// refused a binding to it that `hmi check` took.
#[test]
fn a_variable_of_an_alias_is_checked_as_one_of_its_base_type() {
    let bytes = image();
    let running = RunningProgram::new(Image::parse(&bytes).expect("the image parses"));
    let there = running.named(&path("Main.There"));
    match &there {
        Some(Named::Value(held)) => {
            assert!(held.is(ValueKind::Structure), "{held:?}");
            assert_eq!(held.type_name(), "Point");
        }
        other => panic!("Main.There names {other:?}"),
    }
    assert_eq!(there, running.named(&path("Main.Here")));
    assert_eq!(running.write_block(&path("Main.There")), None);

    let declarations = CompileSession::from_source(SOURCE)
        .declarations()
        .expect("the program compiles");
    let compiled = Program {
        metadata: declarations.metadata(),
        storage: declarations.storage(),
    };
    assert_eq!(compiled.named(&path("Main.There")), there);
}

/// Worked by hand: a path starts at a global or a program instance (§7.2). `CALC` has no storage,
/// so it is neither, and `Calc.Count` names nothing, although the symbol `CALC.COUNT` has storage.
/// Catches a root rule that took any symbol without a parent, so that the path started at a
/// function.
#[test]
fn a_path_does_not_start_at_a_symbol_without_storage() {
    let bytes = image();
    let running = RunningProgram::new(Image::parse(&bytes).expect("the image parses"));
    assert_eq!(running.named(&path("Calc.Count")), None);
    assert_eq!(running.named(&path("Calc")), None);
}
