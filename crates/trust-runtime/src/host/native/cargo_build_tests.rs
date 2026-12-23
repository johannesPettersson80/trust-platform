//! The manifest of the build's package (specification 48 §9.3): the paths that cargo reads in it.

use super::*;

/// The crate of the package `package` in `folder`, which the generated code names `name`.
fn linked(name: &str, package: &str, folder: &str) -> LinkedCrate {
    LinkedCrate {
        name: name.to_owned(),
        package: package.to_owned(),
        folder: folder.into(),
        remapped: "project".to_owned(),
        label: "rust".to_owned(),
        library: None,
    }
}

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
    let crates = [linked("trust_project", "rust-first-cell", r"\\?\D:\a\cell")];
    let carried = [Carried {
        name: "libm".to_owned(),
        version: Version::new(0, 2, 16),
        folder: PathBuf::from(r"\\?\C:\trust\vendor\libm"),
    }];
    let bindings = PathBuf::from(r"\\?\D:\a\cell\build\trust_st");
    let text = manifest(
        Target::X86_64,
        Path::new(r"\\?\C:\trust\sdk"),
        &carried,
        &crates,
        Some((&bindings, "")),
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
    let crates = [linked("trust_project", "line", "/project/rust")];
    let wasm = manifest(Target::Wasm, Path::new("/sdk"), &[], &crates, None);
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
    let cpu = manifest(Target::X86_64, Path::new("/sdk"), &[], &crates, None);
    assert!(
        cpu.contains("[[bin]]\nname = \"trust_module\"\npath = \"module.rs\"\n"),
        "{cpu}"
    );
    assert!(!cpu.contains("[lib]"), "{cpu}");
    assert_eq!(module_selection(Target::X86_64), ["--bin", "trust_module"]);
}

#[test]
fn a_librarys_crate_is_one_that_the_generated_code_names_by_its_place() {
    // Specification 48 RU-90: the package of every library's crate lies with the project's in one
    // module, and two libraries may name their packages as they like, so the generated code knows each
    // by its library's place. Catches a second library's crate under the first one's name, which cargo
    // refuses, a package without its own name, and a project without a crate of its own that gets none
    // of its libraries'.
    let crates = [
        linked(&library_crate(0), "comm-net", "/p/libraries/comm/rust"),
        linked(&library_crate(1), "plant", "/shared/plant"),
    ];
    let text = manifest(Target::Rv32imac, Path::new("/sdk"), &[], &crates, None);
    for line in [
        "trust_library_0 = { path = \"/p/libraries/comm/rust\", package = \"comm-net\" }\n",
        "trust_library_1 = { path = \"/shared/plant\", package = \"plant\" }\n",
    ] {
        assert!(text.contains(line), "{line} in\n{text}");
    }
    assert!(!text.contains("trust_project"), "{text}");
}

#[test]
fn the_compiler_knows_each_librarys_files_by_the_librarys_place() {
    // Specification 48 RU-44: a message names the library and its file, which the build finds by the name
    // that it gave the compiler for the crate's folder. Catches two libraries under one name, so that an
    // error in the second one's `src/lib.rs` is said to be in the first one's.
    let krate = |library: &str| LibraryCrate {
        library: library.to_owned(),
        folder: PathBuf::from("/p").join(library),
        label: library.to_owned(),
        project: "/p".into(),
        sources: "/p/src".into(),
        package: "native".to_owned(),
        name: "native".to_owned(),
        families: Vec::new(),
    };
    let libraries = [krate("Alpha"), krate("Comm")];
    let crates = Crates {
        project: None,
        libraries: &libraries,
    };
    let linked = crates.linked().expect("two folders");
    let known: Vec<_> = linked
        .iter()
        .map(|krate| (&*krate.name, &*krate.remapped, krate.library.as_deref()))
        .collect();
    assert_eq!(
        known,
        [
            ("trust_library_0", "library-0", Some("Alpha")),
            ("trust_library_1", "library-1", Some("Comm")),
        ]
    );
}

#[test]
fn a_build_with_only_a_library_uses_the_projects_configuration() {
    // RU-75 always takes the project's configuration. Catches a library-only build that
    // leaves out that folder or takes the library's configuration instead.
    let root = trust_test_support::unique_temp_path("library-configuration");
    let sdk = root.join("sdk");
    std::fs::create_dir_all(&sdk).expect("an SDK folder");
    let toolchain = Toolchain {
        rustc: root.join("unused"),
        linker: root.join("unused"),
        libraries: root.clone(),
        version: String::new(),
        cargo: Some(root.join("unused")),
        sdk: Some(sdk),
        macros: None,
        vendor: None,
        cargo_home: root.join("home"),
    };
    let config = root.join(".cargo/config.toml");
    std::fs::create_dir_all(root.join(".cargo")).expect("the configuration folder");
    std::fs::write(&config, "[source").expect("a broken configuration");
    let libraries = [LibraryCrate {
        library: "Comm".into(),
        folder: root.join("comm/native"),
        project: root.clone(),
        label: "comm/native".into(),
        sources: root.join("comm/src"),
        package: "comm".into(),
        name: "comm".into(),
        families: Vec::new(),
    }];
    let crates = Crates {
        project: None,
        libraries: &libraries,
    };
    let built = write_package(&toolchain, "", Target::Wasm, &root.join("work"), crates);
    let Err(NativeError::Compile(message)) = built else {
        panic!("the project's broken configuration must stop the build");
    };
    assert!(message.contains(&config.display().to_string()), "{message}");
}

#[test]
fn a_folder_given_to_cargo_is_absolute_and_plain() {
    // The build's cargo runs in the build's own folder. Catches a crate named as the project names it
    // (`rust` of a project `.`), which cargo would look for below that folder, and one whose `..` stays
    // in the text, which the compiler's file names, and with them the module, would then hold.
    let here = std::env::current_dir().expect("the test's folder");
    assert_eq!(
        absolute(Path::new("project/../rust")).expect("a folder"),
        here.join("rust")
    );
    assert_eq!(absolute(&here).expect("a folder"), here);
}
