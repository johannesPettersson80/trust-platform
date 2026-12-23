//! The scan crate graph keeps specification 48's rules (RU-09, RU-20); the graph is cargo's metadata
//! as `cargo metadata` gives it, here written by hand.

use std::path::{Path, PathBuf};

use serde_json::json;

use super::{check, check_compiled, image_crates, Listed};
use crate::native::rust_messages::CompiledCrate;
use crate::native::unsafe_code::GENERATED_ONLY;
use trust_runtime_core::deployment::CrateSource;

const ROOT: &str = "#![cfg_attr(not(test), no_std)]\n#![forbid(unsafe_code)]\n";

/// The path `path`, its parts joined with `/`, below `folder`, as this system writes it.
fn below(folder: &Path, path: &str) -> PathBuf {
    path.split('/')
        .fold(folder.to_path_buf(), |folder, part| folder.join(part))
}

/// A package of a metadata graph, one of crates.io when its folder is the registry's.
fn package(id: &str, manifest: &str, kinds: &[&str], sources: &str) -> serde_json::Value {
    let registry = "registry+https://github.com/rust-lang/crates.io-index";
    json!({
        "source": manifest.contains("registry").then_some(registry),
        "id": id,
        "name": id,
        "version": "1.0.0",
        "manifest_path": manifest,
        "targets": [
            { "kind": ["lib"], "src_path": format!("{sources}/lib.rs") },
            { "kind": kinds, "src_path": format!("{sources}/build.rs") },
        ],
    })
}

#[test]
fn the_graph_refuses_build_scripts_procedural_macros_and_unsafe_outside_the_sdk() {
    // RU-09 and RU-20: the SDK and the crates it is built from may have build scripts, procedural
    // macros and unsafe code; a crate the project builds with may have none. Catches a check that
    // lets one through, or refuses the SDK's own (proc-macro2's build script, the macros' crate), or a
    // variable that is called `r#unsafe`.
    let root = trust_test_support::unique_temp_path("rust-pou-graph");
    let sdk = root.join("sdk");
    let crate_folder = root.join("project/rust");
    let write = |path: PathBuf, text: &str| {
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
        std::fs::write(path, text).expect("the file");
    };
    let clean = root.join("registry/clean/src");
    let dirty = root.join("registry/dirty/src");
    write(
        clean.join("lib.rs"),
        "// unsafe in a comment\npub fn f() -> &'static str { \"unsafe\" }\n\
         pub fn flag(r#unsafe: bool) -> bool { r#unsafe }\n",
    );
    write(dirty.join("lib.rs"), "pub mod inner;\n");
    write(
        dirty.join("inner.rs"),
        "pub fn read(p: *const u8) -> u8 {\n    unsafe { *p }\n}\n",
    );
    write(crate_folder.join("src/lib.rs"), ROOT);
    let path = |folder: &PathBuf| folder.join("Cargo.toml").display().to_string();
    let metadata = json!({
        "packages": [
            package("project", &path(&crate_folder), &["lib"], &crate_folder.join("src").display().to_string()),
            package("trust-plc", &path(&sdk.join("trust-plc")), &["lib"], &sdk.join("trust-plc/src").display().to_string()),
            package("trust-plc-macros", &path(&sdk.join("trust-plc-macros")), &["proc-macro"], &sdk.join("trust-plc-macros/src").display().to_string()),
            package("proc-macro2", "/registry/proc-macro2/Cargo.toml", &["custom-build"], "/registry/proc-macro2/src"),
            package("clean", &path(&root.join("registry/clean")), &["lib"], &clean.display().to_string()),
            package("dirty", &path(&root.join("registry/dirty")), &["lib"], &dirty.display().to_string()),
            package("scripted", "/registry/scripted/Cargo.toml", &["custom-build"], "/registry/scripted/src"),
            package("derive", "/registry/derive/Cargo.toml", &["proc-macro"], "/registry/derive/src"),
            package("tester", "/registry/tester/Cargo.toml", &["custom-build"], "/registry/tester/src"),
        ],
        "resolve": { "nodes": [
            { "id": "project", "deps": [
                { "pkg": "trust-plc", "dep_kinds": [{ "kind": null }] },
                { "pkg": "clean", "dep_kinds": [{ "kind": null }] },
                { "pkg": "dirty", "dep_kinds": [{ "kind": null }] },
                { "pkg": "scripted", "dep_kinds": [{ "kind": null }] },
                { "pkg": "derive", "dep_kinds": [{ "kind": null }] },
                { "pkg": "tester", "dep_kinds": [{ "kind": "dev" }] },
            ]},
            { "id": "trust-plc", "deps": [{ "pkg": "trust-plc-macros", "dep_kinds": [{ "kind": null }] }] },
            { "id": "trust-plc-macros", "deps": [{ "pkg": "proc-macro2", "dep_kinds": [{ "kind": null }] }] },
        ]},
    });
    let found = check(&metadata, &sdk, None, &[&crate_folder], None);
    let expected = [
        "derive 1.0.0 is a procedural macro",
        "dirty 1.0.0 holds `unsafe` code at ",
        "scripted 1.0.0 has a build script",
    ];
    assert_eq!(found.len(), expected.len(), "{found:#?}");
    for (message, start) in found.iter().zip(expected) {
        assert!(message.starts_with(start), "{message}\n  expected: {start}");
    }
    assert!(found[1].contains("inner.rs:2"), "{}", found[1]);
}

#[test]
fn the_files_that_the_compiler_read_are_checked_wherever_they_lie() {
    // RU-43: the compiler lists the files of each crate beside its library. Catches `unsafe` code that a
    // crate takes from outside the folder of its library with `#[path]` or `include!`, code that is
    // `unsafe` without the keyword, a refusal of the SDK's own or of what the build generates, and a crate
    // that passes because the build does not know what it holds.
    let root = trust_test_support::unique_temp_path("rust-pou-compiled");
    let write = |path: &str, text: &str| {
        let path = below(&root, path);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
        std::fs::write(&path, text).expect("the file");
        path.display().to_string()
    };
    // The crate `name` as cargo names it once it is compiled, whose list has a line for each of `files`.
    let compiled = |name: &str, files: &[String]| {
        let lines: String = files.iter().map(|file| format!("{file}:\n")).collect();
        write(&format!("deps/{name}-1.d"), &lines);
        CompiledCrate {
            package: name.into(),
            library: Some(below(&root, &format!("deps/lib{name}-1.rlib"))),
        }
    };
    let unsafe_code = "pub fn read(p: *const u8) -> u8 {\n    unsafe { *p }\n}\n";
    let crates = [
        compiled(
            "trust-plc",
            &[write("sdk/trust-plc/src/lib.rs", unsafe_code)],
        ),
        compiled("libm", &[write("registry/libm/src/lib.rs", unsafe_code)]),
        compiled("layer-one", &[write("bindings/src/lib.rs", unsafe_code)]),
        compiled("module", &[write("build/module.rs", unsafe_code)]),
        compiled(
            "outside",
            &[
                write(
                    "registry/outside/src/lib.rs",
                    "include!(\"../more.inc\");\n",
                ),
                write("registry/outside/more.inc", unsafe_code),
                write("registry/outside/README.md", "No unsafe code.\n"),
            ],
        ),
        compiled(
            "named",
            &[write(
                "registry/named/src/lib.rs",
                "#[no_mangle]\npub fn memcpy() {}\n",
            )],
        ),
        // The compiler may also name a file from the crate's folder.
        compiled(
            "relative",
            &[below(Path::new("src"), "lib.rs").display().to_string()],
        ),
        compiled(
            "unread",
            &[write("registry/unread/src/lib.rs", "pub fn f() { \"\n")],
        ),
        CompiledCrate {
            package: "unlisted".into(),
            library: Some(below(&root, "deps/libunlisted-1.rlib")),
        },
        CompiledCrate {
            package: "program".into(),
            library: None,
        },
        compiled("stranger", &[write("elsewhere/lib.rs", unsafe_code)]),
    ];
    write("registry/relative/src/lib.rs", unsafe_code);
    let listed = |name: &str, folder: &str| {
        let folder = below(&root, folder);
        let manifest = folder.join("Cargo.toml").display().to_string();
        package(
            name,
            &manifest,
            &["lib"],
            &folder.join("src").display().to_string(),
        )
    };
    let metadata = json!({
        "packages": [
            listed("trust-plc", "sdk/trust-plc"),
            listed("libm", "registry/libm"),
            listed("layer-one", "bindings"),
            listed("module", "build"),
            listed("outside", "registry/outside"),
            listed("named", "registry/named"),
            listed("relative", "registry/relative"),
            listed("unread", "registry/unread"),
            listed("unlisted", "registry/unlisted"),
            listed("program", "registry/program"),
        ],
        "resolve": { "root": "module", "nodes": [
            { "id": "trust-plc", "deps": [{ "pkg": "libm", "dep_kinds": [{ "kind": null }] }] },
        ]},
    });
    let found = check_compiled(
        &metadata,
        &root.join("sdk"),
        Some(&root.join("bindings")),
        &crates,
    );
    let path = |file: &str| below(&root, file).display().to_string();
    let rule = "no crate of the scan crate graph but the SDK's interface crate does (specification 48 RU-20)";
    let unknown = |name: &str| {
        format!("the build cannot tell whether {name} 1.0.0 holds `unsafe` code, which {rule}: ")
    };
    let expected = [
        format!(
            "outside 1.0.0 holds `unsafe` code at {}:2: {rule}",
            path("registry/outside/more.inc")
        ),
        format!(
            "named 1.0.0 holds `unsafe` code (`no_mangle`) at {}:1: {rule}",
            path("registry/named/src/lib.rs")
        ),
        format!(
            "relative 1.0.0 holds `unsafe` code at {}:2: {rule}",
            path("registry/relative/src/lib.rs")
        ),
        format!(
            "{}{}: ",
            unknown("unread"),
            path("registry/unread/src/lib.rs")
        ),
        format!("{}{}: ", unknown("unlisted"), path("deps/unlisted-1.d")),
        format!("{}the compiler wrote no library for it", unknown("program")),
        format!(
            "stranger holds `unsafe` code at {}:2: {rule}",
            path("elsewhere/lib.rs")
        ),
    ];
    assert_eq!(found.len(), expected.len(), "{found:#?}");
    for (message, start) in found.iter().zip(expected) {
        assert!(
            message.starts_with(&start),
            "{message}\n  expected: {start}"
        );
    }
}

#[test]
fn a_crate_that_the_sdk_is_built_from_comes_from_the_toolchain() {
    // RU-12: cargo's list `paths` wins over the build's own patches. `libm` lies in the toolchain; the copy of
    // `ryu` in the project replaces the toolchain's, and as a crate of the SDK it would be spared the checks
    // of the project's crates. A project that ran `cargo vendor` pins a `syn` of its own, whose contents cargo
    // checks. Catches a build with that copy of `ryu`, and one that refuses the toolchain's or the pinned one.
    let root = trust_test_support::unique_temp_path("rust-pou-graph-replaced");
    let folder = |path: &str| below(&root, path);
    let listed = |name: &str, path: &str| {
        let manifest = folder(path).join("Cargo.toml").display().to_string();
        let sources = folder(path).join("src").display().to_string();
        package(name, &manifest, &["lib"], &sources)
    };
    let mut pinned = listed("syn", "project/rust/vendor/syn");
    pinned["source"] = json!("registry+https://github.com/rust-lang/crates.io-index");
    let metadata = json!({
        "packages": [
            listed("project", "project/rust"),
            listed("trust-plc", "sdk/trust-plc"),
            listed("libm", "vendor/libm"),
            listed("ryu", "project/rust/ryu"),
            pinned,
        ],
        "resolve": { "nodes": [
            { "id": "project", "deps": [{ "pkg": "trust-plc", "dep_kinds": [{ "kind": null }] }] },
            { "id": "trust-plc", "deps": [
                { "pkg": "libm", "dep_kinds": [{ "kind": null }] },
                { "pkg": "ryu", "dep_kinds": [{ "kind": null }] },
                { "pkg": "syn", "dep_kinds": [{ "kind": null }] },
            ]},
        ]},
    });
    let (sdk, vendor, project) = (folder("sdk"), folder("vendor"), folder("project/rust"));
    let found = check(&metadata, &sdk, Some(&vendor), &[&project], None);
    let copy = folder("project/rust/ryu/Cargo.toml");
    assert_eq!(
        found,
        [format!(
            "ryu 1.0.0, which the SDK is built from, comes from {} and not from the toolchain: the \
             project's cargo configuration names this copy (specification 48 RU-12)",
            copy.display()
        )]
    );
    // A toolchain without copies of its own takes these crates from a registry.
    let found = check(&metadata, &sdk, None, &[&project], None);
    assert_eq!(found.len(), 2, "{found:?}");
}

#[test]
fn a_crate_that_names_what_the_sdk_keeps_for_generated_code_is_refused() {
    // RU-20: the SDK's `__private` and the like trust what the macros and the build give them, such as an
    // entry's raw pointer or a structure's fields, so a library without `unsafe` could reach any memory
    // through them. Catches a crate that names one, also as a raw identifier and through a crate that
    // hands the SDK on, and also in the second of two libraries (RU-90); a refusal of a crate that has such
    // a name of its own and no way to the SDK's; and one of a comment.
    let root = trust_test_support::unique_temp_path("rust-graph-generated-only");
    let sdk = root.join("sdk/trust-plc");
    let write = |folder: &str, text: &str| {
        let sources = root.join(folder).join("src");
        std::fs::create_dir_all(&sources).expect("the folder");
        std::fs::write(sources.join("lib.rs"), text).expect("the file");
        let manifest = root.join(folder).join("Cargo.toml").display().to_string();
        package(folder, &manifest, &["lib"], &sources.display().to_string())
    };
    let depends = |on: &[&str]| -> Vec<_> {
        let on = on.iter();
        on.map(|on| json!({ "pkg": on, "dep_kinds": [{ "kind": null }] }))
            .collect()
    };
    let metadata = json!({
        "packages": [
            write("library", "// trust_plc::__private\npub fn f() {\n    trust_plc::r#__private::f();\n}\n"),
            write("client", "const A: u8 = hands::trust_plc::__numbered(1);\n"),
            write("hands", "pub use trust_plc;\n"),
            write("own", "pub mod __private {}\n"),
            write("second", "\nconst B: u8 = trust_plc::__at(1);\n"),
            package("trust-plc", &sdk.join("Cargo.toml").display().to_string(), &["lib"], "/none"),
        ],
        "resolve": { "nodes": [
            { "id": "library", "deps": depends(&["trust-plc", "client", "own"]) },
            { "id": "client", "deps": depends(&["hands"]) },
            { "id": "hands", "deps": depends(&["trust-plc"]) },
            { "id": "second", "deps": depends(&["trust-plc"]) },
        ]},
    });
    let libraries = [root.join("library"), root.join("second")];
    let libraries = libraries.each_ref().map(PathBuf::as_path);
    let found = check(&metadata, &root.join("sdk"), None, &libraries, None);
    let [client, library, second] = &found[..] else {
        panic!("three crates: {found:#?}");
    };
    assert!(client.starts_with("client 1.0.0 names at "), "{client}");
    assert!(library.starts_with("library 1.0.0 names at "), "{library}");
    assert!(library.contains("lib.rs:3 what the SDK keeps"), "{library}");
    assert!(second.starts_with("second 1.0.0 names at "), "{second}");
    assert!(second.contains("lib.rs:2 what the SDK keeps"), "{second}");
}

#[test]
fn a_name_that_the_sdk_keeps_is_found_in_every_file_that_the_compiler_read() {
    // RU-20, RU-43: catches a crate that takes the file with such a name from outside the folder of its
    // library, and a refusal of a name of its own in a crate that is not built with the SDK.
    let root = trust_test_support::unique_temp_path("rust-graph-kept-names");
    let write = |path: &str, text: &str| {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
        std::fs::write(&path, text).expect("the file");
        path.display().to_string()
    };
    let named = write("more/kept.rs", "pub fn f() {\n    trust_plc::__at(1);\n}\n");
    let compiled = ["served", "own"].map(|name| {
        write(&format!("deps/{name}-1.d"), &format!("{named}:\n"));
        CompiledCrate {
            package: name.into(),
            library: Some(root.join(format!("deps/lib{name}-1.rlib"))),
        }
    });
    let listed = |name: &str, folder: &str| {
        let folder = root.join(folder);
        let manifest = folder.join("Cargo.toml").display().to_string();
        package(
            name,
            &manifest,
            &["lib"],
            &folder.join("src").display().to_string(),
        )
    };
    let metadata = json!({
        "packages": [
            listed("trust-plc", "sdk/trust-plc"),
            listed("served", "served"),
            listed("own", "own"),
        ],
        "resolve": { "nodes": [
            { "id": "served", "deps": [{ "pkg": "trust-plc", "dep_kinds": [{ "kind": null }] }] },
        ]},
    });
    let found = check_compiled(&metadata, &root.join("sdk"), None, &compiled);
    let expected = format!(
        "served 1.0.0 names at {named}:2 what the SDK keeps for the code that its macros and the build \
         write: no other crate of the scan crate graph uses it (specification 48 RU-20)"
    );
    assert_eq!(found, [expected]);
}

#[test]
fn the_build_knows_every_name_that_the_sdk_keeps_for_generated_code() {
    // RU-20: `trust-plc` gives such a name two underscores in front. Catches one that a later change adds
    // and that a library could then use.
    fn names(tokens: proc_macro2::TokenStream, found: &mut std::collections::BTreeSet<String>) {
        for token in tokens {
            match token {
                proc_macro2::TokenTree::Ident(ident) if ident.to_string().starts_with("__") => {
                    found.insert(ident.to_string());
                }
                proc_macro2::TokenTree::Group(group) => names(group.stream(), found),
                _ => {}
            }
        }
    }
    let mut found = std::collections::BTreeSet::new();
    let mut folders = vec![PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../trust-plc/src")];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).expect("the SDK's sources") {
            let path = entry.expect("a file").path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let text = std::fs::read_to_string(&path).expect("a source file");
                names(text.parse().expect("Rust"), &mut found);
            }
        }
    }
    let mut known = GENERATED_ONLY.map(str::to_owned);
    known.sort();
    assert_eq!(found.into_iter().collect::<Vec<_>>(), known);
}

#[cfg(unix)]
#[test]
fn a_project_named_through_a_link_is_checked_all_the_same() {
    // Catches a check that compares the folders as named with cargo's canonical paths: macOS's
    // temporary folder `/var/folders` is a link to `/private/var/folders`, so on macOS a crate the
    // project builds with went unchecked and its `unsafe` code through (pull request #530's macOS
    // run). Here the project is named through a link while the metadata names its real folders.
    let real = trust_test_support::unique_temp_path("rust-pou-graph-real");
    let crate_folder = real.join("project/rust");
    let dirty = crate_folder.join("vendor/dirty/src");
    std::fs::create_dir_all(crate_folder.join("src")).expect("the crate's folder");
    std::fs::create_dir_all(&dirty).expect("the vendored crate's folder");
    std::fs::write(crate_folder.join("src/lib.rs"), ROOT).expect("the root");
    std::fs::write(
        dirty.join("lib.rs"),
        "pub fn f(p: *const u8) -> u8 { unsafe { *p } }\n",
    )
    .expect("the vendored crate");
    let link = trust_test_support::unique_temp_path("rust-pou-graph-link");
    std::os::unix::fs::symlink(&real, &link).expect("the link");
    let canonical = std::fs::canonicalize(&crate_folder).expect("the real folder");
    let manifest = |folder: &PathBuf| folder.join("Cargo.toml").display().to_string();
    let vendored = canonical.join("vendor/dirty");
    let metadata = json!({
        "packages": [
            package("project", &manifest(&canonical), &["lib"], &canonical.join("src").display().to_string()),
            package("dirty", &manifest(&vendored), &["lib"], &vendored.join("src").display().to_string()),
        ],
        "resolve": { "nodes": [
            { "id": "project", "deps": [{ "pkg": "dirty", "dep_kinds": [{ "kind": null }] }] },
        ]},
    });
    let named = link.join("project/rust");
    let found = check(&metadata, &link.join("sdk"), None, &[&named], None);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(
        found[0].starts_with("dirty 1.0.0 holds `unsafe` code at "),
        "{}",
        found[0]
    );
}

#[test]
fn a_crate_outside_the_sdk_depends_only_on_the_crates_the_sdk_publishes() {
    // RU-20: the crates the SDK is built from serve the generated code (`trust-plc-abi`'s `run`
    // trusts the context it is handed), so a crate outside the SDK, the project's or one it builds
    // with, depends on `trust-plc` and `trust-plc-macros` but not on them; what the SDK itself is
    // built from (`libm`) and a test-only dependency stay allowed. Catches a check that lets the
    // project or a vendored crate reach the interface crate, or that refuses the SDK's own edges.
    let root = trust_test_support::unique_temp_path("rust-pou-graph-sdk");
    let sdk = root.join("sdk");
    let crate_folder = root.join("project/rust");
    std::fs::create_dir_all(crate_folder.join("src")).expect("the crate's folder");
    std::fs::write(crate_folder.join("src/lib.rs"), ROOT).expect("the root");
    let manifest = |folder: &PathBuf| folder.join("Cargo.toml").display().to_string();
    let sources = |folder: &PathBuf| folder.join("src").display().to_string();
    let sdk_crate = |name: &str| {
        package(
            name,
            &manifest(&sdk.join(name)),
            &["lib"],
            &sources(&sdk.join(name)),
        )
    };
    let helper = root.join("registry/helper");
    let metadata = json!({
        "packages": [
            package("project", &manifest(&crate_folder), &["lib"], &sources(&crate_folder)),
            sdk_crate("trust-plc"),
            sdk_crate("trust-plc-macros"),
            sdk_crate("trust-plc-abi"),
            sdk_crate("trust-plc-lib"),
            package("libm", "/registry/libm/Cargo.toml", &["lib"], "/registry/libm/src"),
            package("helper", &manifest(&helper), &["lib"], &sources(&helper)),
        ],
        "resolve": { "nodes": [
            { "id": "project", "deps": [
                { "pkg": "trust-plc", "dep_kinds": [{ "kind": null }] },
                { "pkg": "trust-plc-macros", "dep_kinds": [{ "kind": null }] },
                { "pkg": "trust-plc-abi", "dep_kinds": [{ "kind": null }] },
                { "pkg": "trust-plc-lib", "dep_kinds": [{ "kind": "dev" }] },
                { "pkg": "libm", "dep_kinds": [{ "kind": null }] },
                { "pkg": "helper", "dep_kinds": [{ "kind": null }] },
            ]},
            { "id": "helper", "deps": [{ "pkg": "trust-plc-lib", "dep_kinds": [{ "kind": null }] }] },
            { "id": "trust-plc", "deps": [
                { "pkg": "trust-plc-abi", "dep_kinds": [{ "kind": null }] },
                { "pkg": "trust-plc-lib", "dep_kinds": [{ "kind": null }] },
                { "pkg": "trust-plc-macros", "dep_kinds": [{ "kind": null }] },
            ]},
            { "id": "trust-plc-lib", "deps": [{ "pkg": "libm", "dep_kinds": [{ "kind": null }] }] },
        ]},
    });
    let found = check(&metadata, &sdk, None, &[&crate_folder], None);
    let expected = [
        "helper 1.0.0 depends on trust-plc-lib 1.0.0, which the SDK is built from",
        "project 1.0.0 depends on trust-plc-abi 1.0.0, which the SDK is built from",
    ];
    assert_eq!(found.len(), expected.len(), "{found:#?}");
    for (message, start) in found.iter().zip(expected) {
        assert!(message.starts_with(start), "{message}\n  expected: {start}");
        assert!(message.contains("RU-20"), "{message}");
    }
}

#[test]
fn a_library_of_any_crate_type_is_checked() {
    // RU-20 (checklist G923): cargo's metadata gives the crate types of a library as its kinds, so
    // that one with `crate-type = ["rlib"]` is no `lib`. Its sources and its name are checked as any
    // other library's. Catches `unsafe` code, and a name the checks know, that a manifest hides.
    let root = trust_test_support::unique_temp_path("rust-pou-graph-kinds");
    let crate_folder = root.join("project/rust");
    std::fs::create_dir_all(crate_folder.join("src")).expect("the crate's folder");
    std::fs::write(crate_folder.join("src/lib.rs"), ROOT).expect("the root");
    let kinds: [(&str, &[&str]); 4] = [
        ("a", &["rlib"]),
        ("b", &["cdylib", "rlib"]),
        ("c", &["dylib"]),
        ("d", &["staticlib", "lib"]),
    ];
    let mut packages = vec![package(
        "project",
        &crate_folder.join("Cargo.toml").display().to_string(),
        &["lib"],
        &crate_folder.join("src").display().to_string(),
    )];
    for (id, kinds) in kinds {
        let folder = root.join("registry").join(id);
        std::fs::create_dir_all(folder.join("src")).expect("the folder");
        std::fs::write(
            folder.join("src/lib.rs"),
            "pub fn read(p: *const u8) -> u8 {\n    unsafe { *p }\n}\n",
        )
        .expect("the sources");
        let mut package = package(
            id,
            &folder.join("Cargo.toml").display().to_string(),
            &["bench"],
            &folder.join("src").display().to_string(),
        );
        package["targets"][0] = json!({
            "kind": kinds,
            "name": "core",
            "src_path": folder.join("src/lib.rs").display().to_string(),
        });
        packages.push(package);
    }
    let deps = kinds.map(|(id, _)| json!({ "pkg": id, "dep_kinds": [{ "kind": null }] }));
    let metadata = json!({
        "packages": packages,
        "resolve": { "nodes": [{ "id": "project", "deps": deps }] },
    });
    let found = check(&metadata, &root.join("sdk"), None, &[&crate_folder], None);
    let expected: Vec<String> = kinds
        .iter()
        .flat_map(|(id, _)| {
            // As the build finds it, folder by folder.
            let place = root.join("registry").join(id).join("src").join("lib.rs");
            [
                format!("{id} 1.0.0 is a library named `core`"),
                format!("{id} 1.0.0 holds `unsafe` code at {}:2", place.display()),
            ]
        })
        .collect();
    assert_eq!(found.len(), expected.len(), "{found:#?}");
    for (message, start) in found.iter().zip(&expected) {
        assert!(message.starts_with(start), "{message}\n  expected: {start}");
    }
}

#[test]
fn no_crate_outside_the_sdk_has_the_library_name_of_one_that_the_checks_know() {
    // RU-20 (checklist G903): the checks on the linked module know the SDK's crates, the generated
    // code and `core` by the crate in a function's name. A crate `helper` whose library is named
    // `trust_plc_abi` could have a function `module::kernel_calls::apply`, whose calls through
    // pointers the build left out as the kernel's. A package may have a known name when its library
    // has another one, a crate that the SDK is built from may be there twice, and a library
    // without a name of its own has its package's, with `_` for `-`. The SDK has eight crates (RU-12,
    // RU-20), of which this module is built with two. Catches a library that takes a name from the
    // SDK, also of a crate that the module is not built with, the generated code or the standard
    // library.
    let root = trust_test_support::unique_temp_path("rust-pou-graph-names");
    let sdk = root.join("sdk");
    let crate_folder = root.join("project/rust");
    std::fs::create_dir_all(crate_folder.join("src")).expect("the crate's folder");
    std::fs::write(crate_folder.join("src/lib.rs"), ROOT).expect("the root");
    let of = |id: &str, library: &str, folder: PathBuf| {
        let manifest = folder.join("Cargo.toml").display().to_string();
        let sources = folder.join("src").display().to_string();
        let mut package = package(id, &manifest, &["lib"], &sources);
        package["targets"][0]["name"] = json!(library);
        package
    };
    let registry = root.join("registry");
    let outside = [
        ("abi", "trust-plc-abi"),
        ("alloc", "alloc"),
        ("builtins", "compiler_builtins"),
        ("core", "core"),
        ("decl", "trust_plc_decl"),
        ("entry", "trust_entry"),
        ("kit", "trust_plc"),
        ("lib", "trust_plc_lib"),
        ("libm-1", "libm"),
        ("macros", "trust_plc_macros"),
        ("mem", "trust_plc_mem"),
        ("module", "trust_module"),
        ("service", "trust-service"),
        ("sim", "trust_sim"),
        ("st", "trust_st"),
        ("trust_st", "structured_text"),
    ];
    let mut packages = vec![
        of("project", "rules", crate_folder.clone()),
        of("trust-plc", "trust_plc", sdk.join("trust-plc")),
        of("trust-plc-abi", "trust_plc_abi", sdk.join("trust-plc-abi")),
        of("libm", "libm", registry.join("libm")),
    ];
    packages.extend(outside.map(|(id, library)| of(id, library, registry.join(id))));
    let built = |id: &str| json!({ "pkg": id, "dep_kinds": [{ "kind": null }] });
    let mut project = vec![built("trust-plc")];
    project.extend(outside.map(|(id, _)| built(id)));
    let metadata = json!({
        "packages": packages,
        "resolve": { "nodes": [
            { "id": "project", "deps": project },
            { "id": "trust-plc", "deps": [built("trust-plc-abi"), built("libm")] },
        ]},
    });
    let found = check(&metadata, &sdk, None, &[&crate_folder], None);
    let expected = [
        "abi 1.0.0 is a library named `trust_plc_abi`",
        "alloc 1.0.0 is a library named `alloc`",
        "builtins 1.0.0 is a library named `compiler_builtins`",
        "core 1.0.0 is a library named `core`",
        "decl 1.0.0 is a library named `trust_plc_decl`",
        "kit 1.0.0 is a library named `trust_plc`",
        "lib 1.0.0 is a library named `trust_plc_lib`",
        "macros 1.0.0 is a library named `trust_plc_macros`",
        "mem 1.0.0 is a library named `trust_plc_mem`",
        "module 1.0.0 is a library named `trust_module`",
        "service 1.0.0 is a library named `trust_service`",
        "sim 1.0.0 is a library named `trust_sim`",
        "st 1.0.0 is a library named `trust_st`",
    ];
    assert_eq!(found.len(), expected.len(), "{found:#?}");
    for (message, start) in found.iter().zip(expected) {
        assert!(message.starts_with(start), "{message}\n  expected: {start}");
        assert!(message.contains("RU-20"), "{message}");
    }
}

#[test]
fn the_generated_package_in_a_rust_first_project_is_the_builds_own() {
    // RU-20, RU-65: in a Rust-first project the crate's folder is the project's own, so the build's
    // generated package, which `cargo metadata` names as its root, lies inside it; it depends on the
    // crates the SDK is built from as the generated code does, while the project's crate still may
    // not. Catches the generated package taken for one of the project's crates, which refused every
    // Rust-first project.
    let root = trust_test_support::unique_temp_path("rust-pou-graph-first");
    let sdk = root.join("sdk");
    let crate_folder = root.join("project");
    let generated = crate_folder.join("build/native/x86_64-unknown-linux-gnu/module");
    std::fs::create_dir_all(crate_folder.join("src")).expect("the crate's folder");
    std::fs::write(crate_folder.join("src/lib.rs"), ROOT).expect("the root");
    std::fs::create_dir_all(generated.join("src")).expect("the generated package's folder");
    let manifest = |folder: &PathBuf| folder.join("Cargo.toml").display().to_string();
    let sources = |folder: &PathBuf| folder.join("src").display().to_string();
    let sdk_crate = |name: &str| {
        package(
            name,
            &manifest(&sdk.join(name)),
            &["lib"],
            &sources(&sdk.join(name)),
        )
    };
    let metadata = |project_reaches_abi: bool| {
        let mut project_deps = vec![json!({ "pkg": "trust-plc", "dep_kinds": [{ "kind": null }] })];
        if project_reaches_abi {
            project_deps.push(json!({ "pkg": "trust-plc-abi", "dep_kinds": [{ "kind": null }] }));
        }
        json!({
            "packages": [
                package("trust_module", &manifest(&generated), &["lib"], &sources(&generated)),
                package("project", &manifest(&crate_folder), &["lib"], &sources(&crate_folder)),
                sdk_crate("trust-plc"),
                sdk_crate("trust-plc-abi"),
                sdk_crate("trust-plc-lib"),
            ],
            "resolve": {
                "root": "trust_module",
                "nodes": [
                    { "id": "trust_module", "deps": [
                        { "pkg": "project", "dep_kinds": [{ "kind": null }] },
                        { "pkg": "trust-plc-abi", "dep_kinds": [{ "kind": null }] },
                        { "pkg": "trust-plc-lib", "dep_kinds": [{ "kind": null }] },
                    ]},
                    { "id": "project", "deps": project_deps },
                    { "id": "trust-plc", "deps": [
                        { "pkg": "trust-plc-abi", "dep_kinds": [{ "kind": null }] },
                    ]},
                ],
            },
        })
    };
    assert_eq!(
        check(&metadata(false), &sdk, None, &[&crate_folder], None),
        Vec::<String>::new()
    );
    let found = check(&metadata(true), &sdk, None, &[&crate_folder], None);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(
        found[0].starts_with("project 1.0.0 depends on trust-plc-abi 1.0.0"),
        "{found:#?}"
    );
}

#[test]
fn the_bindings_package_is_the_builds_own() {
    // RU-39, RU-20: the crate `trust_st` that the build generates in the project's `build/trust_st`
    // for a crate that calls Structured Text depends on the crates the SDK is built from, as the
    // generated code does; the project's crate depends on it. Named as the bindings' folder, it is
    // the build's own package, and the graph holds nothing to refuse; not named, it would be one the
    // project builds with, refused for its dependencies. A crate `helper` in a folder below it is the
    // project's all the same. Catches every project that calls Structured Text refused for the
    // build's own package, and a crate that no check sees because of where it lies.
    let root = trust_test_support::unique_temp_path("rust-pou-graph-bindings");
    let sdk = root.join("sdk");
    let crate_folder = root.join("project/rust");
    let bindings = root.join("project/build/trust_st");
    std::fs::create_dir_all(crate_folder.join("src")).expect("the crate's folder");
    std::fs::write(crate_folder.join("src/lib.rs"), ROOT).expect("the root");
    std::fs::create_dir_all(bindings.join("src")).expect("the bindings' folder");
    let manifest = |folder: &PathBuf| folder.join("Cargo.toml").display().to_string();
    let sources = |folder: &PathBuf| folder.join("src").display().to_string();
    let sdk_crate = |name: &str| {
        package(
            name,
            &manifest(&sdk.join(name)),
            &["lib"],
            &sources(&sdk.join(name)),
        )
    };
    let mut metadata = json!({
        "packages": [
            package("project", &manifest(&crate_folder), &["lib"], &sources(&crate_folder)),
            package("trust_st", &manifest(&bindings), &["lib"], &sources(&bindings)),
            sdk_crate("trust-plc"),
            sdk_crate("trust-plc-abi"),
            sdk_crate("trust-plc-lib"),
        ],
        "resolve": { "nodes": [
            { "id": "project", "deps": [
                { "pkg": "trust-plc", "dep_kinds": [{ "kind": null }] },
                { "pkg": "trust_st", "dep_kinds": [{ "kind": null }] },
            ]},
            { "id": "trust_st", "deps": [
                { "pkg": "trust-plc", "dep_kinds": [{ "kind": null }] },
                { "pkg": "trust-plc-abi", "dep_kinds": [{ "kind": null }] },
                { "pkg": "trust-plc-lib", "dep_kinds": [{ "kind": null }] },
            ]},
            { "id": "trust-plc", "deps": [
                { "pkg": "trust-plc-abi", "dep_kinds": [{ "kind": null }] },
            ]},
        ]},
    });
    assert_eq!(
        check(&metadata, &sdk, None, &[&crate_folder], Some(&bindings)),
        Vec::<String>::new()
    );
    let found = check(&metadata, &sdk, None, &[&crate_folder], None);
    let expected = [
        "trust_st 1.0.0 depends on trust-plc-abi 1.0.0, which the SDK is built from",
        "trust_st 1.0.0 depends on trust-plc-lib 1.0.0, which the SDK is built from",
    ];
    assert_eq!(found.len(), expected.len(), "{found:#?}");
    for (message, start) in found.iter().zip(expected) {
        assert!(message.starts_with(start), "{message}\n  expected: {start}");
    }

    let helper = bindings.join("helper");
    let of_helper = package("helper", &manifest(&helper), &["lib"], &sources(&helper));
    let built = |id: &str| json!({ "pkg": id, "dep_kinds": [{ "kind": null }] });
    let add = |list: &mut serde_json::Value, value| {
        list.as_array_mut().expect("a list").push(value);
    };
    add(&mut metadata["packages"], of_helper);
    let nodes = &mut metadata["resolve"]["nodes"];
    add(&mut nodes[0]["deps"], built("helper"));
    add(
        nodes,
        json!({ "id": "helper", "deps": [built("trust-plc-abi")] }),
    );
    let found = check(&metadata, &sdk, None, &[&crate_folder], Some(&bindings));
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(
        found[0].starts_with("helper 1.0.0 depends on trust-plc-abi 1.0.0"),
        "{}",
        found[0]
    );
}

fn listed(name: &str, version: &str, source: Option<&str>) -> Listed {
    Listed {
        name: name.into(),
        version: version.into(),
        source: source.map(str::to_string),
    }
}

const CRATES_IO: &str = "registry+https://github.com/rust-lang/crates.io-index";

/// A `Cargo.lock` that pins `heapless` 0.8.0 from crates.io with the checksum of 0xab bytes, the
/// path crate `helper` without one, and a git crate without one, as cargo writes them.
fn lock() -> String {
    format!(
        "version = 4\n\n\
         [[package]]\nname = \"heapless\"\nversion = \"0.8.0\"\nsource = \"{CRATES_IO}\"\n\
         checksum = \"{}\"\n\n\
         [[package]]\nname = \"helper\"\nversion = \"0.3.1\"\n\n\
         [[package]]\nname = \"trust-ext\"\nversion = \"1.0.0\"\n\
         source = \"git+https://example.org/trust-ext?rev=1#{}\"\n",
        "ab".repeat(32),
        "cd".repeat(20)
    )
}

#[test]
fn the_image_lists_each_crate_with_its_source_and_the_checksum_its_lock_pins() {
    // Specification 44 §5.12: a registry crate carries the SHA-256 its Cargo.lock pins, a git crate
    // its commit and 12 zero bytes, a path crate nothing; the list is ordered by name, version and
    // source. Catches a checksum taken from another crate, a commit read from the wrong part of the
    // source, a path crate given a checksum, and the metadata's order kept.
    let git = format!(
        "git+https://example.org/trust-ext?rev=1#{}",
        "cd".repeat(20)
    );
    let crates = image_crates(
        &[
            listed("trust-ext", "1.0.0", Some(&git)),
            listed("helper", "0.3.1", None),
            listed("heapless", "0.8.0", Some(CRATES_IO)),
        ],
        &lock(),
    )
    .expect("the crates are listed");
    let summary: Vec<(&str, &str, CrateSource)> = crates
        .iter()
        .map(|entry| (entry.name.as_str(), entry.version.as_str(), entry.source))
        .collect();
    assert_eq!(
        summary,
        [
            ("heapless", "0.8.0", CrateSource::Registry),
            ("helper", "0.3.1", CrateSource::Path),
            ("trust-ext", "1.0.0", CrateSource::Git),
        ]
    );
    assert_eq!(crates[0].checksum, [0xAB; 32]);
    assert_eq!(crates[1].checksum, [0; 32]);
    assert_eq!(crates[2].checksum[..20], [0xCD; 20]);
    assert_eq!(crates[2].checksum[20..], [0; 12]);
}

#[test]
fn a_crate_the_image_cannot_list_refuses_the_build_with_its_name() {
    // RU-10: Cargo.lock pins every registry crate with its checksum, and a git source names its
    // commit. Catches a list that silently drops a registry crate's checksum or a git commit, and a
    // source of another kind taken for one of the three.
    let missing = image_crates(&[listed("serde", "1.0.0", Some(CRATES_IO))], &lock())
        .expect_err("no checksum is pinned");
    assert_eq!(
        missing,
        "Cargo.lock pins no checksum for serde 1.0.0 (specification 48 RU-10)"
    );
    let no_commit = image_crates(
        &[listed(
            "trust-ext",
            "1.0.0",
            Some("git+https://example.org/trust-ext"),
        )],
        &lock(),
    )
    .expect_err("no commit");
    assert!(no_commit.contains("names no commit"), "{no_commit}");
    let unknown = image_crates(&[listed("odd", "1.0.0", Some("local+/somewhere"))], &lock())
        .expect_err("an unknown source");
    assert_eq!(
        unknown,
        "odd 1.0.0 comes from an unknown source: local+/somewhere"
    );
}
