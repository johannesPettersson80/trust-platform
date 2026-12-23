//! The manifest of the build's package (specification 48 §9.3): the paths that cargo reads in it.

use super::*;

#[test]
fn a_canonical_windows_path_is_written_as_cargo_reads_it() {
    // A canonical folder on Windows carries the verbatim prefix `\\?\`, which cargo refuses in a
    // manifest as an "invalid path url": a machine test of a Rust-first project failed so on
    // Windows (26 November 2026). Catches a manifest path that keeps the prefix, of a drive's
    // folder or of a network share's, and one that keeps `\`.
    assert_eq!(cargo_path(Path::new(r"\\?\D:\a\cell")), "D:/a/cell");
    assert_eq!(
        cargo_path(Path::new(r"\\?\UNC\server\share\cell")),
        "//server/share/cell"
    );
    assert_eq!(cargo_path(Path::new(r"D:\a\cell")), "D:/a/cell");
    assert_eq!(cargo_path(Path::new("/home/me/cell")), "/home/me/cell");
}

#[test]
fn the_manifest_names_canonical_folders_as_cargo_reads_them() {
    // trust-sim builds a machine test's project at its canonical folder (specification 48 RU-58):
    // the manifest's dependencies on the project's crate, its bindings, the SDK's crates and the
    // vendored crates name their folders without the verbatim prefix. Catches any of the four
    // written as the canonical path gives it.
    let project = ProjectCrate {
        root: PathBuf::from(r"\\?\D:\a\cell"),
        folder: PathBuf::from(r"\\?\D:\a\cell"),
        label: ".".to_owned(),
        package: "rust-first-cell".to_owned(),
        bindings: Some(PathBuf::from(r"\\?\D:\a\cell\build\trust_st")),
        debug: false,
    };
    let vendored = [(
        "libm".to_owned(),
        PathBuf::from(r"\\?\C:\trust\vendor\libm"),
    )];
    let text = manifest(
        Target::X86_64,
        Path::new(r"\\?\C:\trust\sdk"),
        &vendored,
        &project,
    );
    for line in [
        r#"trust_project = { path = "D:/a/cell", package = "rust-first-cell" }"#,
        r#"trust_st = { path = "D:/a/cell/build/trust_st" }"#,
        r#"trust-plc = { path = "C:/trust/sdk/trust-plc" }"#,
        r#"libm = { path = "C:/trust/vendor/libm" }"#,
    ] {
        assert!(text.contains(line), "{line} in\n{text}");
    }
    assert!(!text.contains("?"), "{text}");
}

#[test]
fn the_webassembly_module_is_a_library_that_a_host_instantiates() {
    // Specification 44 §4.4 and specification 48 RU-82: the WebAssembly target's module is a
    // library that a host instantiates, as the module of a project without a crate is, and a CPU's
    // module an executable; the WebAssembly module, as a chip's, takes no trust-plc-mem (§4.5).
    // Catches a WebAssembly build that links an executable, whose entries no host could reach.
    let project = ProjectCrate {
        root: PathBuf::from("/project"),
        folder: PathBuf::from("/project/rust"),
        label: "rust".to_owned(),
        package: "line".to_owned(),
        bindings: None,
        debug: false,
    };
    let wasm = manifest(Target::Wasm, Path::new("/sdk"), &[], &project);
    assert!(
        wasm.contains(
            "[lib]\nname = \"trust_module\"\npath = \"module.rs\"\ncrate-type = [\"cdylib\"]\n"
        ),
        "{wasm}"
    );
    assert!(
        !wasm.contains("[[bin]]") && !wasm.contains("trust-plc-mem"),
        "{wasm}"
    );
    assert_eq!(module_selection(Target::Wasm), ["--lib"]);
    let cpu = manifest(Target::X86_64, Path::new("/sdk"), &[], &project);
    assert!(
        cpu.contains("[[bin]]\nname = \"trust_module\"\npath = \"module.rs\"\n"),
        "{cpu}"
    );
    assert!(!cpu.contains("[lib]"), "{cpu}");
    assert_eq!(module_selection(Target::X86_64), ["--bin", "trust_module"]);
}
