//! What a build takes from a project beyond its Structured Text.

use std::path::PathBuf;

use super::ProjectParts;
use crate::native::{IsolatedRun, Options, Target};

/// A new folder with `files`.
fn folder(files: &[(&str, &str)]) -> PathBuf {
    let folder = trust_test_support::unique_temp_path("project-parts");
    for (path, text) in files {
        let file = folder.join(path);
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("the folder");
        std::fs::write(file, text).expect("the file");
    }
    folder
}

#[test]
fn production_checks_the_structured_text_selected_for_the_build() {
    // RU-48 uses the sources handed to the compiler. Catches a measurement of src/main.st
    // accepted when --sources compiles a different program with the same Rust function.
    use crate::bundle_builder::collect_project_sources_labelled;
    use crate::native::rust_pous::{measured, write_declarations};
    use crate::native::triple;

    let manifest = format!(
        "[package]\nname = 'rules'\nversion = '0.1.0'\nedition = '2024'\n\
         [dependencies]\ntrust-plc = '={}'\n",
        env!("CARGO_PKG_VERSION")
    );
    let lib = "#![cfg_attr(not(test), no_std)]\n#![forbid(unsafe_code)]\n\
               use trust_plc::prelude::*;\n#[trust_function(name = \"GAIN\")]\n#[budget(\"1us\")]\n\
               pub fn gain(_cx: &mut Cx, a: i32) -> Result<i32, Fault> { Ok(a) }\n";
    let program = "PROGRAM Line\nVAR x : DINT; END_VAR\nx := GAIN(1);\nEND_PROGRAM\n\
                   CONFIGURATION Cell\nRESOURCE Cell ON PLC\n\
                   TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);\n\
                   PROGRAM Main WITH Fast : Line;\nEND_RESOURCE\nEND_CONFIGURATION\n";
    let root = folder(&[
        ("trust.toml", "[timing]\nprofile = 'production'\n"),
        ("rust/Cargo.toml", &manifest),
        ("rust/src/lib.rs", lib),
        ("src/main.st", program),
        ("other/main.st", &program.replace("GAIN(1)", "GAIN(2)")),
    ]);
    write_declarations(&root).expect("the declarations");
    let target = Target::Rv32imac;
    let record = measured::Measured {
        pou: "GAIN".into(),
        longest_ns: 200,
        code: measured::code(&root, triple(target)).expect("the default inputs"),
        device: "device".into(),
    };
    measured::write(&root, triple(target), &[record]).expect("the measurement");
    let options = Options {
        target,
        hooks: true,
    };
    let admission = |folders: &[PathBuf]| {
        let parts = ProjectParts::read(&root, &options, Some(folders)).expect("the project");
        let files = collect_project_sources_labelled(&root, folders).expect("the selection");
        let krate = parts.crate_build.as_ref().map(|found| &found.krate);
        let front =
            super::front_of(&files, &[], trust_hir::Dialect::Iec, krate).expect("the front");
        let generation = super::Generation::for_target(target);
        let built = super::prepare::generate(&front, &[], generation, true).expect("the model");
        let checked = parts.production_code(&files, target).expect("the identity");
        super::rust_work(
            &front,
            &built.model,
            &parts,
            &[],
            target,
            checked.as_deref(),
        )
    };
    admission(&[]).expect("the measured program");
    let changed = admission(&["other".into(), "src/generated".into()]);
    let error = changed.expect_err("an unmeasured program").to_string();
    assert!(
        error.contains("GAIN (measured on an older image)"),
        "{error}"
    );
    assert!(
        error.contains(
            "trust-dev rust bench --sources other --sources src/generated \
                        --device <port> --target riscv32imac-unknown-none-elf"
        ),
        "{error}"
    );
}

/// Protocol annex E8.2 and specification 48 RU-92: an isolated run takes the project's crate, from its copy,
/// as the project's own build does. One without a Rust POU counts when a library has a crate, whose pins it
/// may settle, and not without one. Its measured times are the ones in the copy
/// (RU-48). Catches a controller search that is refused where the
/// project builds, and one that checks its budgets with estimates though the project has measured them.
#[test]
fn an_isolated_run_takes_the_projects_crate_as_its_build_does() {
    let manifest = |name: &str| {
        format!(
            "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n\
             [dependencies]\ntrust-plc = \"={}\"\n",
            env!("CARGO_PKG_VERSION")
        )
    };
    let root = "#![cfg_attr(not(test), no_std)]\n#![forbid(unsafe_code)]\n";
    let families = "use trust_plc::family::prelude::*;
trust_plc::families!(Pipes);
#[trust_family(name = \"pipes\", version = 1)]
#[kinds(Pipe = \"Comm.Pipe\")]
#[budget(exchange = \"20us\", operation = \"200us\", lifecycle = \"1ms\")]
#[stages(largest = 8)]
pub struct Pipes;
pub struct Pipe;
#[members(kind = Pipe)]
impl Pipe { pub const DATA: Buf<Pipes> = Buf::new(\"Data\"); }
";
    let project = folder(&[
        (
            "line/trust-lsp.toml",
            "[dependencies]\nComm = \"../comm\"\n",
        ),
        ("comm/trust-lsp.toml", "[native]\ncrate = \"native\"\n"),
        (
            "comm/src/comm.st",
            "NAMESPACE Comm\nFUNCTION_BLOCK Pipe\nVAR_IN_OUT\n    Data : ARRAY[*] OF BYTE;\nEND_VAR\n\
             END_FUNCTION_BLOCK\nEND_NAMESPACE\n",
        ),
        ("comm/native/Cargo.toml", &manifest("comm-native")),
        ("comm/native/src/lib.rs", &(root.to_owned() + families)),
    ]);
    let project = project.join("line");
    let copy = folder(&[
        ("rust/Cargo.toml", &manifest("rules")),
        ("rust/src/lib.rs", root),
    ]);
    let options = Options {
        target: Target::Wasm,
        hooks: true,
    };
    let taken = |libraries| {
        let run = IsolatedRun {
            project: &project,
            copy: Some(&copy),
            originals: Default::default(),
            libraries,
        };
        let parts = ProjectParts::of_isolated_run(run, &options);
        let parts = parts.unwrap_or_else(|error| panic!("the crates read: {error}"));
        let measured = parts.crate_build.map(|found| found.project.root);
        (measured, parts.libraries.len())
    };
    assert_eq!(taken(true), (Some(copy.clone()), 1));
    assert_eq!(taken(false), (None, 0));
}
