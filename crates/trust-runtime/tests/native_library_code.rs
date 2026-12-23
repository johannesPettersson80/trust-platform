//! A project that selects a library with Rust code is built with it: the library's crate is compiled
//! with the program, for a computer, a chip and a browser alike, and the image holds the block families
//! that the program has instances of, and what their code needs of the runtime (specification 48 RU-90,
//! RU-93 to RU-96; specification 44 §5.15 and §8.11).
//! Every expected number is worked out by hand from these.
//!
//! The tests need the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`. With a toolchain that has
//! no cargo and SDK sources they end at the build's refusal, which names them.

mod rust_pous_support;

use std::path::{Path, PathBuf};

use trust_runtime::bundle_builder::{check_program, collect_project_sources_labelled};
use trust_runtime::native::{
    build_project, triple, Build, BuiltFamily, NativeError, Options, Target, Toolchain,
};
use trust_runtime::stdlib::conversions::ConversionProfile;
use trust_runtime_core::components::{Component, Need};
use trust_runtime_core::native::image::{
    EntryKind, EntryRecord, FamilyRecord, Image, InstanceRecord,
};

/// The library's Structured Text: a block that counts, and one that writes into the program's buffer.
const LIBRARY: &str = "NAMESPACE Tally
FUNCTION_BLOCK Counter
VAR_INPUT
    Active : BOOL;
END_VAR
VAR_OUTPUT
    Count : UDINT;
END_VAR
END_FUNCTION_BLOCK
FUNCTION_BLOCK Sender
VAR_INPUT
    Send : BOOL;
END_VAR
VAR_IN_OUT
    Text : ARRAY[*] OF BYTE;
END_VAR
END_FUNCTION_BLOCK
END_NAMESPACE
";

/// What a sender writes into its buffer: bytes that only the code of this kind holds.
const SENT: &str = "only a sender links this text";

/// The library's crate, whose exchange holds `more` before it returns. Its function `unused` is one that
/// the compiler warns of.
fn crate_with(more: &str) -> String {
    format!(
        r##"#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use trust_plc::family::prelude::*;

trust_plc::families!(Counters);

/// Counts the cycles in which each counter is active.
#[trust_family(name = "counters", version = 3, converts_from = 2)]
#[kinds(Counter = "Tally.Counter", Sender = "Tally.Sender")]
#[needs(ethernet_frames = 1, Sender: can = 1)]
#[budget(exchange = "50us", operation = "200us", lifecycle = "1ms")]
#[stages(largest = 4, exchange(Counter = 16), stop(family = 16))]
pub struct Counters;

pub struct Counter;

#[members(kind = Counter)]
impl Counter {{
    pub const ACTIVE: In<Counters, bool> = In::new("Active");
    pub const COUNT: Out<Counters, u32> = Out::new("Count");
}}

pub struct Sender;

#[members(kind = Sender)]
impl Sender {{
    pub const SEND: In<Counters, bool> = In::new("Send");
    pub const TEXT: Buf<Counters> = Buf::new("Text");
}}

/// The cycles that the library has seen.
#[derive(Clone, Copy, State)]
#[repr(C)]
pub struct Total {{
    cycles: u64,
}}

/// What the family keeps of each block.
#[derive(Clone, Copy, State)]
#[repr(C)]
pub struct Seen {{
    count: u32,
}}

fn unused() {{}}

/// Counts one cycle of a counter.
fn count(
    records: &mut RecordsMut<'_, Counters>,
    cx: &mut Exchange<'_, Counters>,
    id: Id,
) -> Result<(), Fault> {{
    if cx.read(id, Counter::ACTIVE)? {{
        let seen = records.record_mut(id);
        seen.count = seen.count.saturating_add(1);
        cx.stage(Some(id), Form::LinkState, seen.as_bytes())?;
        cx.write(id, Counter::COUNT, seen.count)?;
    }}
    Ok(())
}}

/// Writes a sender's text into its buffer.
fn send(cx: &mut Exchange<'_, Counters>, id: Id) -> Result<(), Fault> {{
    const TEXT: &[u8] = b"{SENT}";
    if !cx.read(id, Sender::SEND)? {{
        return Ok(());
    }}
    if let Ok(buffer) = cx.buffer(id, Sender::TEXT)? {{
        cx.buffer_write(&buffer, 0, TEXT)?;
    }}
    Ok(())
}}

impl Family for Counters {{
    type Shared = Total;
    type Instance = Seen;

    fn exchange<const KINDS: u64>(
        records: &mut RecordsMut<'_, Self>,
        cx: &mut Exchange<'_, Self>,
    ) -> Result<(), Fault> {{
        let total = records.shared_mut();
        total.cycles = total.cycles.wrapping_add(1);
        for id in cx.instances() {{
            if KINDS & Self::SENDER != 0 && cx.kind(id) == Self::SENDER {{
                send(cx, id)?;
            }} else {{
                count(records, cx, id)?;
            }}
        }}
        {more}
        Ok(())
    }}

    fn renumber<const KINDS: u64>(
        _records: &mut RecordsMut<'_, Self>,
        _cx: &mut Renumber<'_, Self>,
    ) -> Result<(), Fault> {{
        Ok(())
    }}

    fn operation<const KINDS: u64>(
        _records: &mut RecordsMut<'_, Self>,
        _cx: &mut Operation<'_, Self>,
    ) -> Result<(), Fault> {{
        Ok(())
    }}

    fn stop<const KINDS: u64>(
        records: &Records<'_, Self>,
        cx: &mut Stop<'_, Self>,
    ) -> Result<(), Fault> {{
        let cycles = records.shared().cycles.to_le_bytes();
        cx.stage(None, Form::LinkState, &[cycles[0], cycles[1], cycles[2], cycles[3]])
    }}

    fn retire<const KINDS: u64>(
        _records: &Records<'_, Self>,
        _cx: &mut Retire<'_, Self>,
    ) -> Result<(), Fault> {{
        Ok(())
    }}
}}

/// Version 2 did not count the library's cycles.
impl Converts for Counters {{
    fn convert<const KINDS: u64>(
        records: &mut RecordsMut<'_, Self>,
        cx: &mut Convert<'_, Self>,
    ) -> Result<(), Fault> {{
        let previous = cx.previous::<(), Seen>()?;
        for id in cx.instances() {{
            let running = cx.continues(id)?;
            if let Some(seen) = running.and_then(|number| previous.record(number)) {{
                *records.record_mut(id) = *seen;
            }}
        }}
        Ok(())
    }}
}}
"##
    )
}

/// The program: three counters, and a sender when `sender` is set.
fn program(sender: bool) -> String {
    let (block, call) = if sender {
        (
            "    Out : Tally.Sender;\n    Bytes : ARRAY[0..63] OF BYTE;\n",
            "Out(Send := More[2].Count > 1, Text := Bytes);\n",
        )
    } else {
        ("", "")
    };
    format!(
        "PROGRAM Main\nVAR\n{block}    First : Tally.Counter;\n    More : ARRAY[1..2] OF Tally.Counter;\n\
         END_VAR\nFirst(Active := TRUE);\nMore[1](Active := First.Count > 3);\nMore[2](Active := TRUE);\n\
         {call}END_PROGRAM\n\nCONFIGURATION Cell\nRESOURCE Station ON PLC\n\
         TASK T (INTERVAL := T#10ms, PRIORITY := 1);\nPROGRAM Line WITH T : Main;\nEND_RESOURCE\n\
         END_CONFIGURATION\n"
    )
}

/// A project that selects the library Tally, whose crate's exchange holds `more`.
fn project(name: &str, more: &str, sender: bool) -> PathBuf {
    let folder = trust_test_support::unique_temp_path(name);
    let sdk = env!("CARGO_PKG_VERSION");
    let manifest = format!(
        "[package]\nname = \"tally-native\"\nversion = \"1.2.0\"\nedition = \"2024\"\n\n\
         [dependencies]\ntrust-plc = \"{sdk}\"\n"
    );
    for (path, text) in [
        (
            "line/trust-lsp.toml",
            "[dependencies]\nTally = \"../tally\"\n",
        ),
        ("line/src/main.st", program(sender).as_str()),
        ("tally/trust-lsp.toml", "[native]\ncrate = \"native\"\n"),
        ("tally/src/tally.st", LIBRARY),
        ("tally/native/Cargo.toml", manifest.as_str()),
        ("tally/native/src/lib.rs", crate_with(more).as_str()),
    ] {
        let file = folder.join(path);
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("the folder");
        std::fs::write(file, text).expect("the file");
    }
    folder.join("line")
}

/// The project in `root` built for `target`, or the build's refusal; none with a toolchain without cargo
/// and the SDK's sources.
fn build(root: &Path, target: Target) -> Option<Result<Build, NativeError>> {
    let toolchain =
        Toolchain::find().expect("TRUST_TOOLCHAIN names the toolchain of specification 44 §4.6");
    let sources = collect_project_sources_labelled(root, &[root.join("src")]).expect("the sources");
    let options = Options {
        target,
        hooks: true,
    };
    let work = root.join("build/native").join(triple(target));
    let iec = ConversionProfile::Iec;
    let built = build_project(root, &sources, &[], &options, iec, &toolchain, &work);
    if toolchain.cargo.is_none() || toolchain.sdk.is_none() {
        let error = built.err().expect("the build is refused").to_string();
        assert!(error.contains("no cargo and SDK sources"), "{error}");
        return None;
    }
    Some(built)
}

/// RU-90, RU-93, RU-94 and RU-96 with NX-23 and NX-24: for each target, the image holds the family with
/// the sizes that this target's compiler gives its records, the queue that its bounds ask for, its
/// instances in the order of their places, and the three entries that the kernel calls. Catches a target
/// for which a library's crate is not compiled or not linked, records whose sizes are not the target's,
/// and an entry that the link dropped.
#[test]
fn a_librarys_code_is_built_into_the_program_for_every_target() {
    let root = project("library-code-targets", "", true);
    for target in [
        Target::X86_64,
        Target::Aarch64,
        Target::Armv7,
        Target::Rv32imac,
        Target::ThumbV8mMainHf,
        Target::Wasm,
    ] {
        let Some(built) = build(&root, target) else {
            return;
        };
        let built = built.unwrap_or_else(|error| panic!("{target:?}: {error}"));

        let image = Image::parse(&built.image).expect("the image reads");
        image.check_tables().expect("the tables hold together");
        assert_eq!(image.header().target, target as u32);
        let families = image.table::<FamilyRecord>().expect("the families");
        let [family] = families.iter().collect::<Vec<_>>()[..] else {
            panic!("{target:?}: one family");
        };
        assert_eq!(image.string(family.library), Some("Tally"));
        assert_eq!(image.string(family.name), Some("counters"));
        assert_eq!((family.version, family.converts_from), (3, 2));
        // `Total` is a u64 and `Seen` a u32, and the one alignment is the larger.
        assert_eq!(
            (family.shared_bytes, family.instance_bytes, family.alignment),
            (8, 4, 8),
            "{target:?}"
        );
        assert_eq!(
            image.needs().collect::<Vec<_>>(),
            [
                Need::of(Component::Can),
                Need::of(Component::EthernetFrames)
            ],
            "{target:?}"
        );
        // Three counters stage 16 bytes each in an exchange, and a stop 16 for the family.
        assert_eq!((family.queue_bytes, family.largest_record), (64, 4));
        assert!(family.exchange_stack > 0 && family.operation_stack > 0);
        let paths: Vec<_> = image
            .table::<InstanceRecord>()
            .expect("the instances")
            .iter()
            .map(|instance| {
                (
                    image.string(instance.path).unwrap_or_default(),
                    instance.kind,
                )
            })
            .collect();
        let expected = [
            ("Line.Out", 1),
            ("Line.First", 0),
            ("Line.More[1]", 0),
            ("Line.More[2]", 0),
        ];
        assert_eq!(paths, expected, "{target:?}");
        let entries: Vec<_> = image
            .table::<EntryRecord>()
            .expect("the entries")
            .iter()
            .filter_map(|entry| EntryKind::from_raw(entry.kind))
            .filter(|kind| {
                [
                    EntryKind::LibraryExchange,
                    EntryKind::LibraryOperation,
                    EntryKind::LibraryLifecycle,
                ]
                .contains(kind)
            })
            .collect();
        assert_eq!(entries.len(), 3, "{target:?}: {entries:?}");
        // The state 8 + 4 × 8 = 40, the queue 64, and the kernel's records 64 + 4 × 8 = 96.
        assert_eq!(built.library_area, 200, "{target:?}");
        assert_eq!(
            built.families,
            [BuiltFamily {
                library: "Tally".into(),
                name: "counters".into(),
                instances: 4,
                exchange_ns: 50_000,
                operation_ns: 200_000,
                lifecycle_ns: 1_000_000,
            }]
        );
        // RU-79: the crate table names the library's crate with the crates that it is built from.
        let listed = |name: &str| {
            let versions = built.crates.iter().filter(|of| of.name == name);
            versions.map(|of| of.version.as_str()).collect::<Vec<_>>()
        };
        assert_eq!(listed("tally-native"), ["1.2.0"], "{target:?}");
        assert_eq!(listed("trust-plc"), [env!("CARGO_PKG_VERSION")]);
        // RU-44: whoever builds the project cannot change the library, so its warnings are not theirs.
        assert!(built.crate_warnings.is_empty(), "{target:?}");
    }
}

/// RU-93 and specification 44 §5.15: the code of a kind that the program has no instance of is not
/// linked, and the program does not need what that kind alone needs, the sender's `can`. Catches the
/// kinds' bits given to the entry as if the program had them all, with which every program would carry the
/// code of every block of its libraries, and a device refused for a block that the program does not use.
#[test]
fn the_code_of_a_kind_without_an_instance_is_not_linked() {
    let host = Target::this_cpu().expect("a computer target");
    for (target, sender) in [(host, true), (host, false), (Target::Wasm, false)] {
        let root = project("library-code-kinds", "", sender);
        let Some(built) = build(&root, target) else {
            return;
        };
        let built = built.unwrap_or_else(|error| panic!("{target:?}: {error}"));
        let holds = built
            .image
            .windows(SENT.len())
            .any(|bytes| bytes == SENT.as_bytes());
        assert_eq!(holds, sender, "{target:?}");
        let image = Image::parse(&built.image).expect("the image reads");
        let needs_can = image.needs().any(|need| need.component == Component::Can);
        assert_eq!(needs_can, sender, "{target:?}");
        assert_eq!(image.needs().count(), 1 + usize::from(sender));
    }
}

/// NX-33 and specification 44 §8.5: a family's frames count in the stack bound of its own exchange, which
/// `FAMILIES` gives, and not in the program's, which `MEMFIG` gives. Catches a chip's task stack that a
/// library's block overruns because no figure counts it, and a program refused for a stack that it does
/// not use.
#[test]
fn the_stack_of_a_librarys_code_is_counted_as_its_familys() {
    let deep = "let mut bytes = [0_u8; 16_384];
        bytes.fill(u8::from(records.shared().cycles > 9));
        let sum = core::hint::black_box(&bytes).iter().fold(0_u8, |sum, byte| sum.wrapping_add(*byte));
        records.shared_mut().cycles += u64::from(sum);";
    let host = Target::this_cpu().expect("a computer target");
    // The array's bytes with the margin of a quarter that §8.5 adds.
    let with_the_array = 16_384 + 4_096;
    for target in [host, Target::Rv32imac, Target::Wasm] {
        let stacks = ["", deep].map(|more| {
            let root = project("library-code-stack", more, false);
            let built = build(&root, target)?;
            let built = built.unwrap_or_else(|error| panic!("{target:?}: {error}"));
            let image = Image::parse(&built.image).expect("the image reads");
            let families = image.table::<FamilyRecord>().expect("the families");
            let family = families.iter().next().expect("the family");
            Some((
                built.figure.stack,
                family.exchange_stack,
                family.operation_stack,
            ))
        });
        let [Some(plain), Some(deep)] = stacks else {
            return;
        };
        assert_eq!((deep.0, deep.2), (plain.0, plain.2), "{target:?}");
        assert!(deep.1 >= with_the_array, "{target:?}: {}", deep.1);
        assert!(plain.1 < with_the_array, "{target:?}: {}", plain.1);
    }
}

/// RU-13, RU-14 and RU-18 hold for a library's code, and the refusal says which library breaks them, as
/// its user has to know whom to ask. Catches a library whose code can panic, keeps state outside its
/// records or has no bound for its stack, on a computer or in a browser.
#[test]
fn a_librarys_code_that_breaks_a_rule_is_refused_with_its_name() {
    let host = Target::this_cpu().expect("a computer target");
    let breaks = [
        (
            "let cycles = [1_u8, 2, 3][usize::try_from(records.shared().cycles).unwrap_or(0)];\n\
             records.shared_mut().cycles += u64::from(cycles);",
            "RU-14",
        ),
        (
            "static CALLS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);\n\
             let calls = CALLS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);\n\
             records.shared_mut().cycles += u64::from(calls);",
            "RU-13",
        ),
        (
            "fn fib(n: u64) -> u64 { if n < 2 { n } else { fib(n - 1).wrapping_add(fib(n - 2)) } }\n\
             records.shared_mut().cycles = fib(records.shared().cycles);",
            "RU-18",
        ),
    ];
    for (code, rule) in breaks {
        let root = project("library-code-rules", code, false);
        for target in [host, Target::Wasm] {
            let Some(built) = build(&root, target) else {
                return;
            };
            let Err(error) = built else {
                panic!("{target:?} {rule}: the build takes it");
            };
            let error = error.to_string();
            assert!(error.contains(rule), "{target:?} {rule}: {error}");
            assert!(
                error.contains("the library Tally"),
                "{target:?} {rule}: {error}"
            );
        }
    }
}

/// RU-93: the build gives numbers to the members that it reads in the crate's sources, so the compiler
/// refuses constants that the build does not see, whose attribute bears another name here: beside those
/// that it read, and instead of them. The second case would have read `Active` as `Count` and written
/// `Count` over `Active`. Catches a library whose code reaches another member of the program than it
/// names, without a word.
#[test]
fn members_that_the_build_does_not_read_are_refused() {
    let read = "#[members(kind = Counter)]";
    let more = "use trust_plc::family::members as fields;
pub struct More;
#[fields(kind = Counter)]
impl More {
    pub const COUNT: In<Counters, u32> = In::new(\"Count\");
}
";
    let others = "use trust_plc::family::members as fields;
#[fields(kind = Counter)]
impl Counter {
    pub const COUNT: Out<Counters, u32> = Out::new(\"Count\");
    pub const ACTIVE: In<Counters, bool> = In::new(\"Active\");
}
";
    let host = Target::this_cpu().expect("a computer target");
    for (kept, hidden, why) in [
        (
            read.to_string(),
            more,
            "conflicting implementations of trait",
        ),
        (
            format!("#[cfg(any())]\n{read}"),
            others,
            "the crate compiles other members of the kind `Counter` than the build reads",
        ),
    ] {
        let root = project("library-code-members", "", false);
        let file = root.with_file_name("tally").join("native/src/lib.rs");
        let text = std::fs::read_to_string(&file).expect("the crate");
        std::fs::write(&file, text.replace(read, &kept) + hidden).expect("the crate");
        let Some(built) = build(&root, host) else {
            return;
        };
        let error = built.err().expect(why).to_string();
        assert!(error.contains(why), "{error}");
    }
}

/// RU-44 and specification 11 §6.8.1c: an error in a library's crate is reported with the library's name
/// and the place in its sources, by a build and by a check alike. Catches a check that passes over the
/// libraries' crates, and an error without a word of whose code it is.
#[test]
fn an_error_in_a_librarys_crate_names_the_library() {
    let root = project("library-code-error", "let cycles: u32 = \"three\";", false);
    let host = Target::this_cpu().expect("a computer target");
    let Some(built) = build(&root, host) else {
        return;
    };
    let built = built.err().expect("the build refuses it");
    let checked = check_program(&root, &[]).expect_err("the check refuses it");
    let checked = checked
        .chain()
        .find_map(|cause| cause.downcast_ref::<NativeError>())
        .expect("the compiler's error");
    for error in [&built, checked] {
        let NativeError::Rust(failure) = error else {
            panic!("the compiler's error: {error}");
        };
        let [diagnostic] = &failure.diagnostics[..] else {
            panic!("one error: {error}");
        };
        assert_eq!(diagnostic.code.as_deref(), Some("E0308"));
        assert_eq!(diagnostic.message, "mismatched types (the library Tally)");
        assert!(
            diagnostic.file.ends_with("tally/native/src/lib.rs"),
            "{}",
            diagnostic.file
        );
        assert!(error.to_string().contains("the library Tally"), "{error}");
    }
}
