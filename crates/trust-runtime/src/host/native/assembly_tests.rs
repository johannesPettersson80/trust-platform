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

/// Protocol annex E8.2 and specification 48 RU-92: an isolated run takes the project's crate, from its copy,
/// as the project's own build does. One without a Rust POU counts when a library has a crate, whose pins it
/// may settle, and not without one. The measured times that its budgets take are those of the project's
/// code, since the copy leaves files out (RU-48). Catches a controller search that is refused where the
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
            libraries,
        };
        let parts = ProjectParts::of_isolated_run(&run, &options);
        let parts = parts.unwrap_or_else(|error| panic!("the crates read: {error}"));
        let measured = parts.crate_build.map(|found| found.root);
        (measured, parts.libraries.len())
    };
    assert_eq!(taken(true), (Some(project.clone()), 1));
    assert_eq!(taken(false), (None, 0));
}
