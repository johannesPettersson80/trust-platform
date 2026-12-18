//! The generator's facts and the shared preparation of specification 44 §3.1: the calling
//! convention and the memory functions follow the output, the rules follow the source, and one
//! preparation keeps the project's layout and its initial values.

use super::super::front::Front;
use super::generate;
use super::Generation;
use crate::harness::SourceFile;
use crate::stdlib::conversions::ConversionProfile;
use trust_hir::Dialect;
use trust_runtime_core::native::image::Target;

/// A project of two instances of one program type in one task. `count` starts at 5, an INT of two
/// bytes aligned to two, so each instance is two bytes and the instance area holds both.
fn source() -> [SourceFile; 1] {
    [SourceFile::with_path(
        "src/main.st",
        r#"
PROGRAM Counter
VAR
    count : INT := 5;
END_VAR
count := count + 1;
END_PROGRAM

CONFIGURATION Cell
RESOURCE Station ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM A WITH Fast : Counter;
    PROGRAM B WITH Fast : Counter;
END_RESOURCE
END_CONFIGURATION
"#,
    )]
}

/// The facts of each CPU target (specification 44 §4.4, §8.3): `sysv64` on x86-64 and `C` on the
/// others, and `trust_plc_mem` linked for the computers that bring no C library. The generated
/// Rust carries them, and an output that constructs the C convention without the memory crate, as
/// WebAssembly will, generates its entries and head from those facts. Catches the ABI or the
/// memory crate taken from a target rather than from the output, a chip's output linking
/// `trust_plc_mem`, and a computer's output omitting it.
#[test]
fn generated_entry_abi_and_memory_follow_the_output() {
    let front = Front::analyze(&source(), &[], Dialect::Iec).expect("the test project checks");
    let targets = [
        (Target::Rv32imac, "C", false),
        (Target::ThumbV8mMainHf, "C", false),
        (Target::X86_64, "sysv64", true),
        (Target::Aarch64, "C", true),
        (Target::Armv7, "C", true),
        (Target::Wasm, "C", false),
    ];
    for (target, abi, memory) in targets {
        let prepared = generate(&front, &[], Generation::for_target(target), false)
            .expect("the test project generates");
        let source = &prepared.generated.source;
        assert_eq!(
            source.contains("extern crate trust_plc_mem;\n"),
            memory,
            "{target:?}"
        );
        assert!(
            source.contains(&format!("pub extern \"{abi}\" fn trust_entry_p0")),
            "{target:?}: {source}"
        );
        let other = if abi == "C" { "sysv64" } else { "C" };
        assert!(
            !source.contains(&format!("pub extern \"{other}\" fn trust_entry_p0")),
            "{target:?}: {source}"
        );
    }
    // An output that is no CPU target: the C convention and no freestanding memory functions. Its
    // generated Rust follows those two facts alone.
    let prepared = generate(
        &front,
        &[],
        Generation {
            entry_abi: "C",
            needs_mem: false,
        },
        false,
    )
    .expect("the test project generates");
    let source = &prepared.generated.source;
    assert!(!source.contains("extern crate trust_plc_mem;\n"));
    assert!(
        source.contains("pub extern \"C\" fn trust_entry_p0"),
        "{source}"
    );
    assert!(
        !source.contains("pub extern \"sysv64\" fn trust_entry_p0"),
        "{source}"
    );
}

/// Two instances of one program type keep their declaration order and layout, and each starts its
/// `count` at 5: B lies two bytes after A, the instance area is four bytes, and its starting bytes
/// are `[5, 0, 5, 0]` little-endian. The one statement keeps its id. Catches both instances sharing
/// one instance's storage, a nonzero initial value lost in preparation, and the statement ids
/// dropped between preparation and the tables.
#[test]
fn prepared_program_preserves_layout_and_initial_values() {
    let front = Front::analyze(&source(), &[], Dialect::Iec).expect("the test project checks");
    let mut prepared = generate(
        &front,
        &[],
        Generation {
            entry_abi: "C",
            needs_mem: false,
        },
        false,
    )
    .expect("the test project generates");
    assert_eq!(prepared.ids.order.len(), 1, "one assignment statement");
    let instances: Vec<&str> = prepared
        .model
        .instances
        .iter()
        .map(|instance| instance.name.as_str())
        .collect();
    assert_eq!(instances, ["A", "B"]);
    let area = &prepared.model.area_p;
    assert_eq!(area.fields.len(), 2);
    assert_eq!((area.fields[0].offset, area.fields[1].offset), (0, 2));
    assert_eq!(area.size, 4);
    let program = prepared.model.instances[0].program;
    let (count, retained) = prepared.model.program_types[program]
        .member("count")
        .expect("the program declares count");
    assert!(!retained);
    assert_eq!(count.offset, 0);
    let memory = prepared
        .starting_memory()
        .expect("the initial values fit their places");
    assert_eq!(memory.instances, vec![5, 0, 5, 0]);
}

/// A program that converts a text to an integer, which the CODESYS rules parse by their one rule
/// and the IEC rules strictly (specification 07 §2.10, §2.7).
fn converting() -> [SourceFile; 1] {
    [SourceFile::with_path(
        "src/main.st",
        r#"
PROGRAM Main
VAR
    text : STRING := '123abc';
    number : INT;
END_VAR
number := STRING_TO_INT(text);
END_PROGRAM

CONFIGURATION Cell
RESOURCE Station ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM M WITH Fast : Main;
END_RESOURCE
END_CONFIGURATION
"#,
    )]
}

/// The output never changes the rules of the source (specification 07 §2.10, specification 44
/// §3.1): a front checked under the CODESYS language rules prepares, for every target, a model
/// under the CODESYS language and conversion rules whose `STRING_TO_INT` takes the CODESYS parse,
/// and an IEC front the strict parse of §2.7 for every target alike. Catches a chip's or the
/// WebAssembly output building a CODESYS project under the IEC rules, and rules taken from the
/// output instead of from the checked source.
#[test]
fn target_does_not_change_source_profile() {
    let cases = [
        (
            Dialect::Codesys,
            ConversionProfile::Codesys,
            "lib::parse_int_codesys(",
            "lib::parse_int(cx, ",
        ),
        (
            Dialect::Iec,
            ConversionProfile::Iec,
            "lib::parse_int(cx, ",
            "lib::parse_int_codesys(",
        ),
    ];
    let targets = [
        Target::Rv32imac,
        Target::ThumbV8mMainHf,
        Target::X86_64,
        Target::Aarch64,
        Target::Armv7,
        Target::Wasm,
    ];
    for (language, conversions, parse, other) in cases {
        let front = Front::analyze(&converting(), &[], language).expect("the project checks");
        for target in targets {
            let prepared = generate(&front, &[], Generation::for_target(target), false)
                .expect("the test project generates");
            assert_eq!(prepared.model.language, language, "{target:?}");
            assert_eq!(prepared.model.conversions(), conversions, "{target:?}");
            let source = &prepared.generated.source;
            assert!(source.contains(parse), "{language:?} {target:?}: {source}");
            assert!(!source.contains(other), "{language:?} {target:?}: {source}");
        }
    }
}
