//! The generator's facts and the shared preparation of specification 44 §3.1: the calling
//! convention and the memory functions follow the output, and one preparation keeps the project's
//! layout and its initial values.

use super::super::front::Front;
use super::generate;
use super::Generation;
use crate::harness::SourceFile;
use crate::stdlib::conversions::ConversionProfile;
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
    let front =
        Front::analyze(&source(), &[], ConversionProfile::Iec).expect("the test project checks");
    let targets = [
        (Target::Rv32imac, "C", false),
        (Target::ThumbV8mMainHf, "C", false),
        (Target::X86_64, "sysv64", true),
        (Target::Aarch64, "C", true),
        (Target::Armv7, "C", true),
        (Target::Wasm, "C", false),
    ];
    for (target, abi, memory) in targets {
        let prepared = generate(
            &front,
            &[],
            ConversionProfile::Iec,
            Generation::for_target(target),
            false,
        )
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
        ConversionProfile::Iec,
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
    let front =
        Front::analyze(&source(), &[], ConversionProfile::Iec).expect("the test project checks");
    let mut prepared = generate(
        &front,
        &[],
        ConversionProfile::Iec,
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
