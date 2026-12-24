//! The Rust code that an isolated run reads where it lies (protocol annex E8.2). Each expected value is
//! worked out by hand from the annex and from specification 44 §8.11. The test that builds a program
//! needs the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`, with cargo and the SDK's sources.

use std::path::{Path, PathBuf};

use trust_hir::Dialect;

use super::super::program::IsolatedProgram;
use super::super::snapshot::{project_revision, Snapshot, Source};
use super::super::worker::{program_revision, BuildSetting};
use super::{check_unchanged, read, CrateInPlace, Whose};
use crate::harness::SourceFile;
use crate::native::Toolchain;
use crate::value::{Duration, Value};

/// The library's Structured Text: a block that its Rust code alone fills.
const LIBRARY: &str = "NAMESPACE Tally
FUNCTION_BLOCK Counter
VAR_OUTPUT
    Count : UDINT;
END_VAR
END_FUNCTION_BLOCK
END_NAMESPACE
";

/// The library's crate: each exchange counts one cycle of each counter.
const CRATE: &str = r#"#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use trust_plc::family::prelude::*;

trust_plc::families!(Counters);

/// Counts the cycles.
#[trust_family(name = "counters", version = 1)]
#[kinds(Counter = "Tally.Counter")]
#[budget(exchange = "50us", operation = "50us", lifecycle = "50us")]
#[stages(largest = 1)]
pub struct Counters;

pub struct Counter;

#[members(kind = Counter)]
impl Counter {
    pub const COUNT: Out<Counters, u32> = Out::new("Count");
}

/// What the family keeps of each counter.
#[derive(Clone, Copy, State)]
#[repr(C)]
pub struct Seen {
    count: u32,
}

impl Family for Counters {
    type Shared = ();
    type Instance = Seen;

    fn exchange<const KINDS: u64>(
        records: &mut RecordsMut<'_, Self>,
        cx: &mut Exchange<'_, Self>,
    ) -> Result<(), Fault> {
        for id in cx.instances() {
            let seen = records.record_mut(id);
            seen.count = seen.count.saturating_add(1);
            cx.write(id, Counter::COUNT, seen.count)?;
        }
        Ok(())
    }

    fn renumber<const KINDS: u64>(
        _records: &mut RecordsMut<'_, Self>,
        _cx: &mut Renumber<'_, Self>,
    ) -> Result<(), Fault> {
        Ok(())
    }

    fn operation<const KINDS: u64>(
        _records: &mut RecordsMut<'_, Self>,
        _cx: &mut Operation<'_, Self>,
    ) -> Result<(), Fault> {
        Ok(())
    }

    fn stop<const KINDS: u64>(
        _records: &Records<'_, Self>,
        _cx: &mut Stop<'_, Self>,
    ) -> Result<(), Fault> {
        Ok(())
    }

    fn retire<const KINDS: u64>(
        _records: &Records<'_, Self>,
        _cx: &mut Retire<'_, Self>,
    ) -> Result<(), Fault> {
        Ok(())
    }
}
"#;

const PROGRAM: &str = "PROGRAM Line
VAR
    Cycles : Tally.Counter;
    Seen : UDINT;
END_VAR
Cycles();
Seen := Cycles.Count;
END_PROGRAM

CONFIGURATION Probe
RESOURCE Probe ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM Main WITH Fast : Line;
END_RESOURCE
END_CONFIGURATION
";

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
    std::fs::write(path, text).expect("the file");
}

/// The folder of a project that selects the library Tally, which lies beside it.
fn project(name: &str) -> PathBuf {
    let folder = trust_test_support::unique_temp_path(name);
    write(
        &folder,
        "line/trust-lsp.toml",
        "[dependencies]\nTally = \"../tally\"\n",
    );
    write(&folder, "line/src/main.st", PROGRAM);
    write(
        &folder,
        "tally/trust-lsp.toml",
        "[native]\ncrate = \"native\"\n",
    );
    write(&folder, "tally/src/tally.st", LIBRARY);
    write(
        &folder,
        "tally/native/Cargo.toml",
        &format!(
            "[package]\nname = \"tally-native\"\nversion = \"1.2.0\"\nedition = \"2024\"\n\n\
             [dependencies]\ntrust-plc = \"{}\"\n",
            env!("CARGO_PKG_VERSION")
        ),
    );
    write(&folder, "tally/native/src/lib.rs", CRATE);
    let line = folder.join("line");
    line.canonicalize().expect("the project's folder")
}

/// The request's snapshot of `sources` and `crates_in_place` of the project at `root`.
fn snapshot(root: &str, sources: Vec<Source>, crates_in_place: Vec<CrateInPlace>) -> Snapshot {
    Snapshot {
        project_revision: String::new(),
        project_identity: root.into(),
        sources,
        simulation: String::new(),
        process_inputs: Vec::new(),
        process_inputs_revision: String::new(),
        conversion_profile: String::new(),
        crate_files: Vec::new(),
        project_in_workspace: String::new(),
        crates_in_place,
    }
}

/// The snapshot of a request for a run of the [`project`] at `root`.
fn request(root: &Path) -> Snapshot {
    let library = root.parent().expect("the folder of both").join("tally");
    let sources = [root.join("src/main.st"), library.join("src/tally.st")]
        .iter()
        .map(|path| Source {
            path: path.to_string_lossy().into_owned(),
            text: std::fs::read_to_string(path).expect("the source"),
        })
        .collect();
    let libraries = read(root).expect("the library's crate reads");
    snapshot(&root.to_string_lossy(), sources, libraries)
}

/// The program of the run that `snapshot` asks for, or why it does not build.
fn build(snapshot: &Snapshot) -> Result<IsolatedProgram, String> {
    let files: Vec<SourceFile> = snapshot
        .sources
        .iter()
        .map(|source| SourceFile::with_path(&source.path, &source.text))
        .collect();
    let folder = trust_test_support::unique_temp_path("isolated-library-work");
    let setting = BuildSetting {
        toolchain: None,
        temporary_folder: Some(folder),
    };
    IsolatedProgram::compile(&files, snapshot, Dialect::Iec, &setting)
}

/// Whether the toolchain compiles Rust crates.
fn builds_crates() -> bool {
    let toolchain =
        Toolchain::find().expect("TRUST_TOOLCHAIN names the toolchain of specification 44 §4.6");
    toolchain.cargo.is_some() && toolchain.sdk.is_some()
}

/// E8.2: a run of a project whose library has Rust code is built with it. The library's block does
/// nothing in Structured Text; its code counts each cycle, at the exchange before the tasks (specification
/// 44 NX-26), so that the cycles at 0, 10 and 20 ms leave 3. A runtime that has loaded this program is
/// ready for a run of the project's folder, whose snapshot names the library, and not for one of a folder
/// without it. Catches a run built from the Structured Text alone, whose counter stays 0, and a folder
/// without the library that is taken for a project whose blocks work.
#[test]
fn a_run_is_built_with_the_rust_code_of_the_projects_libraries() {
    if !builds_crates() {
        return;
    }
    let root = project("isolated-library");
    let requested = request(&root);
    let mut program =
        build(&requested).unwrap_or_else(|error| panic!("the project builds isolated: {error}"));
    for ms in [0, 10, 20] {
        let runtime = program.runtime_mut();
        runtime.set_current_time(Duration::from_millis(ms));
        runtime
            .execute_cycle()
            .unwrap_or_else(|error| panic!("the scan at {ms} ms runs: {error}"));
    }
    let seen = program.runtime().read_variable("Main.Seen");
    assert_eq!(seen, Ok(Value::UDInt(3)));
    #[cfg(target_os = "linux")]
    is_ready_with_its_library(program, root, &requested);
}

/// The second half of the test before: what a runtime that has loaded `program`, that of the project at `root`,
/// is ready for. Isolated runs of a test program work on Linux alone (E8.1).
#[cfg(target_os = "linux")]
fn is_ready_with_its_library(mut program: IsolatedProgram, root: PathBuf, requested: &Snapshot) {
    use super::super::snapshot::load;
    let (mut state, plant) =
        crate::control::tests::search_fixture_with("PROGRAM Main\nEND_PROGRAM");
    state.debug = crate::debug::DebugControl::new();
    program.runtime_mut().set_debug_control(state.debug.clone());
    assert_eq!(
        load(&state).err(),
        Some("the loaded program runs Rust code of the library Tally, which the project's folder does not have".to_owned())
    );
    let simulation = plant.path().join("simulation.toml");
    std::fs::copy(simulation, root.join("simulation.toml")).expect("the plant's file");
    state.project_root = Some(root);
    let ready = load(&state).unwrap_or_else(|error| panic!("the project is ready: {error}"));
    assert_eq!(ready.crates_in_place, requested.crates_in_place);
}

/// E8.2: a run whose build has read a library's code with another hash than the request's ends with the
/// reason. The project's `[timing] profile` holds for it as for the project's own build (specification 48
/// RU-47), which knows no profile `fast`. Catches a run that executes code nobody asked it to, and one
/// that leaves out the project's own rules for Rust code.
#[test]
fn a_run_is_not_built_with_code_that_changed_after_the_request() {
    if !builds_crates() {
        return;
    }
    let root = project("isolated-library-late");
    let requested = request(&root);
    let library = root.join("../tally/native");
    write(&library, "src/lib.rs", &format!("{CRATE}\n"));
    assert_eq!(
        build(&requested).err(),
        Some("the Rust code of the library Tally changed after the run was requested".to_owned())
    );
    write(&library, "src/lib.rs", CRATE);
    write(&root, "trust.toml", "[timing]\nprofile = \"fast\"\n");
    let error = build(&requested).err().unwrap_or_default();
    assert!(
        error.contains(
            "[timing] profile is \"development\" or \"production\" (specification 48 RU-47)"
        ),
        "{error}"
    );
}

/// E8.2: the snapshot names a library with the hash of its crate's files, which the run's build must
/// find again. Another byte in one of them, a file more or one under another name is another crate; what
/// cargo writes below `target` is none of its files. Catches a run of other code than the one that was
/// requested, and one that is refused because the crate was compiled meanwhile.
#[test]
fn a_library_whose_code_changed_after_the_request_is_named() {
    let root = project("isolated-library-changed");
    let native = root.join("../tally/native");
    let requested = read(&root).expect("the library's crate reads");
    let [CrateInPlace { whose, revision }] = &requested[..] else {
        panic!("one library: {requested:?}");
    };
    assert_eq!(*whose, Whose::Library("Tally".into()));
    assert!(
        revision.starts_with("sha256:") && revision.len() == 7 + 64,
        "{revision}"
    );

    write(&native, "target/debug/note.txt", "compiled");
    assert_eq!(check_unchanged(&root, &requested), Ok(()));

    let changed =
        Err("the Rust code of the library Tally changed after the run was requested".to_owned());
    write(&native, "src/lib.rs", &format!("{CRATE}\n"));
    assert_eq!(check_unchanged(&root, &requested), changed);
    write(&native, "src/lib.rs", CRATE);
    assert_eq!(check_unchanged(&root, &requested), Ok(()));
    write(&native, "notes/a.txt", "1");
    assert_eq!(check_unchanged(&root, &requested), changed);
    let with_note = read(&root).expect("the crate reads");
    std::fs::rename(native.join("notes/a.txt"), native.join("notes/b.txt")).expect("another name");
    assert_eq!(check_unchanged(&root, &with_note), changed);
}

#[test]
fn a_library_workspace_member_uses_the_workspaces_lock_in_a_search() {
    // RU-10 and E8.2 count the workspace lock even for a crate read in place. Catches a
    // library revision that follows the member's ignored lock or misses a changed pin.
    let root = project("isolated-library-workspace");
    let tally = root.join("../tally");
    write(&tally, "Cargo.toml", "[workspace]\nmembers = ['native']\n");
    write(&tally, "Cargo.lock", "version = 4\n");
    let before = read(&root).expect("the library");
    write(&tally, "native/Cargo.lock", "version = 3\n");
    assert_eq!(check_unchanged(&root, &before), Ok(()));
    write(&tally, "Cargo.lock", "version = 3\n");
    assert_eq!(
        check_unchanged(&root, &before),
        Err("the Rust code of the library Tally changed after the run was requested".to_owned())
    );
}

#[test]
fn a_library_alone_uses_the_projects_configured_crates() {
    // RU-75 and E8.2 include the project's patches when only a library has Rust code. Catches
    // a search that misses a changed patch because the project has no rust/Cargo.toml.
    let root = project("isolated-library-patch");
    write(&root, ".cargo/config.toml", "paths = ['gain']\n");
    write(&root, "gain/Cargo.toml", "[package]\nname = 'gain'\n");
    write(&root, "gain/src/lib.rs", "pub const GAIN: i32 = 1;\n");
    let requested = read(&root).expect("the library and the patch");
    write(&root, "gain/src/lib.rs", "pub const GAIN: i32 = 2;\n");
    assert_eq!(
        check_unchanged(&root, &requested),
        Err("the Rust code in gain changed after the run was requested".to_owned())
    );
}

/// E8.2: a local crate that a cargo configuration of the project names is read where it lies as a library's
/// crate is, with the crates in other folders that its manifest names. The snapshot holds it by its folder.
/// Catches a run that executes code nobody asked it to, because the libraries alone are compared.
#[test]
fn a_local_crate_that_a_configuration_names_is_compared_too() {
    let root = project("isolated-local-crate");
    let package = |name: &str| format!("[package]\nname = \"{name}\"\nversion = \"1.0.0\"\n");
    write(&root, "rust/Cargo.toml", &package("rules"));
    let patch = "[patch.crates-io]\ngain = { path = \"../crates/gain\" }\n";
    write(&root, "rust/.cargo/config.toml", patch);
    let uses = "[dependencies]\nhelp = { path = \"../help\" }\n";
    write(&root, "crates/gain/Cargo.toml", &(package("gain") + uses));
    write(&root, "crates/help/Cargo.toml", &package("help"));
    for name in ["gain", "help"] {
        write(&root, &format!("crates/{name}/src/lib.rs"), "");
    }

    let requested = read(&root).expect("the crates read");
    let whose: Vec<&Whose> = requested.iter().map(|krate| &krate.whose).collect();
    let library = Whose::Library("Tally".into());
    assert_eq!(whose, [&library, &Whose::Folder("crates/gain".into())]);
    write(&root, "crates/gain/target/debug/note.txt", "compiled");
    assert_eq!(check_unchanged(&root, &requested), Ok(()));
    for name in ["gain", "help"] {
        let file = format!("crates/{name}/src/lib.rs");
        write(&root, &file, "// another\n");
        assert_eq!(
            check_unchanged(&root, &requested),
            Err("the Rust code in crates/gain changed after the run was requested".to_owned()),
            "{name}"
        );
        write(&root, &file, "");
        assert_eq!(check_unchanged(&root, &requested), Ok(()));
    }
}

/// E8.2: at most 256 files for each library, and the reason names the library. The crate has two files
/// already. Catches a request that reads a folder of any size, and a reason that does not say which
/// library is too large.
#[test]
fn a_library_past_the_limits_is_named() {
    let root = project("isolated-library-large");
    let native = root.join("../tally/native");
    for index in 0..254 {
        write(&native, &format!("data/{index}.txt"), "1");
    }
    assert_eq!(read(&root).map(|libraries| libraries.len()), Ok(1));
    write(&native, "data/254.txt", "1");
    assert_eq!(
        read(&root),
        Err("the Rust crate of the library Tally holds more than 256 files or 4 MiB, which an isolated run does not read".to_owned())
    );
}

/// E8.2: the limits hold for each crate: one with 150 files that is built from another with as many, which lies
/// beside it, is read. Catches a count that goes on from crate to crate.
#[test]
fn each_crate_has_the_limits_of_its_own() {
    let root = project("isolated-library-two-crates");
    let tally = root.join("../tally");
    write(
        &tally,
        "native/helper/Cargo.toml",
        "[package]\nname = \"helper\"\n\n[dependencies]\nshared = { path = \"../../shared\" }\n",
    );
    write(
        &tally,
        "shared/Cargo.toml",
        "[package]\nname = \"shared\"\n",
    );
    let few = read(&root).expect("both crates are read");
    for index in 0..150 {
        write(&tally, &format!("native/data/{index}.txt"), "1");
        write(&tally, &format!("shared/data/{index}.txt"), "1");
    }
    let many = read(&root).expect("each crate is within the limits");
    assert_ne!(many, few);
}

/// E8.2: a crate that came after the request changes what the run executes as much as one that changed: the
/// library Gauge gets Rust code between the request and the build. Catches a comparison that looks only
/// for the crates of the request.
#[test]
fn a_library_that_got_a_crate_after_the_request_is_named() {
    let root = project("isolated-library-added");
    let gauge = root.join("../gauge");
    write(&gauge, "src/gauge.st", "NAMESPACE Gauge\nEND_NAMESPACE\n");
    write(&gauge, "trust-lsp.toml", "");
    write(
        &root,
        "trust-lsp.toml",
        "[dependencies]\nTally = \"../tally\"\nGauge = \"../gauge\"\n",
    );
    let requested = read(&root).expect("the crates are read");
    assert_eq!(requested.len(), 1);
    assert_eq!(check_unchanged(&root, &requested), Ok(()));
    write(&gauge, "trust-lsp.toml", "[native]\ncrate = \"native\"\n");
    write(&gauge, "native/Cargo.toml", "[package]\nname = \"gauge\"\n");
    assert_eq!(
        check_unchanged(&root, &requested),
        Err("the Rust code of the library Gauge changed after the run was requested".to_owned())
    );
}

/// E8.2: the compiler reads a module through a link, so the module's text belongs to the crate's files. Catches a
/// crate whose linked code changes without another hash, and one that a link back to its own folder never ends.
#[cfg(unix)]
#[test]
fn a_linked_module_belongs_to_the_crates_files() {
    let root = project("isolated-library-linked");
    let tally = root.join("../tally");
    write(&tally, "shared/count.rs", "pub const START: u32 = 1;\n");
    let link = |from: &str, to: &str| {
        std::os::unix::fs::symlink(tally.join(from), tally.join(to)).expect("a link");
    };
    write(&tally, "one.rs", "pub const ONE: u32 = 1;\n");
    link("one.rs", "native/src/one.rs");
    link("shared", "native/shared");
    link("native", "native/again");
    link("nowhere", "native/.#lib.rs");
    let requested = read(&root).expect("the crate is read");
    assert_eq!(check_unchanged(&root, &requested), Ok(()));
    for path in ["one.rs", "shared/count.rs"] {
        let before = read(&root).expect("the crate reads");
        write(&tally, path, "pub const NEW: u32 = 2;\n");
        assert_eq!(
            check_unchanged(&root, &before),
            Err(
                "the Rust code of the library Tally changed after the run was requested".to_owned()
            ),
            "{path}"
        );
    }
}

/// E8.2: the project's revision and that of the program which a run executes hold the libraries' names
/// and hashes when there are any. Catches a run whose revisions stay the same when the Rust code of a
/// library is another.
#[test]
fn the_revisions_change_with_a_librarys_code() {
    let sources = [Source {
        path: "src/main.st".into(),
        text: "PROGRAM Main\nEND_PROGRAM\n".into(),
    }];
    let of = |libraries: &[CrateInPlace]| {
        let run = snapshot("/project", sources.to_vec(), libraries.to_vec());
        [
            project_revision("/project", "", &sources, &[], libraries, "[plant]"),
            program_revision(&run),
        ]
    };
    let library = |revision: &str| CrateInPlace {
        whose: Whose::Library("Tally".into()),
        revision: revision.into(),
    };
    let (one, two) = ([library("sha256:01")], [library("sha256:02")]);
    let (first, none, other) = (of(&one), of(&[]), of(&two));
    for revision in 0..2 {
        assert_ne!(first[revision], none[revision]);
        assert_ne!(first[revision], other[revision]);
    }
    assert_eq!(first, of(&one));
}
