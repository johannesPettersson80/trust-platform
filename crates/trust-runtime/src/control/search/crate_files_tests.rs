//! The crate files of an isolated run (protocol annex E8.2): what is copied and what is not, the
//! limits, a dependency outside the crate, and the copied cargo configuration read in place.

use std::path::Path;

use base64::Engine as _;

use super::{read, write, CrateFile, MAX_FILES, TOO_LARGE};

fn file(root: &Path, path: &str, bytes: &[u8]) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
    std::fs::write(path, bytes).expect("the file");
}

const MANIFEST: &str = "[package]\nname = \"rules\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n\
                        [dependencies]\nhelper = { path = \"helper\" }\n";

/// A project with the crate `rust/`, a path crate inside it, its outputs and vendored sources, and
/// the project's `trust.toml` and cargo configuration.
fn project(name: &str) -> std::path::PathBuf {
    let root = trust_test_support::unique_temp_path(name);
    file(&root, "rust/Cargo.toml", MANIFEST.as_bytes());
    file(&root, "rust/Cargo.lock", b"version = 4\n");
    file(&root, "rust/src/lib.rs", b"#![no_std]\n");
    file(&root, "rust/src/table.bin", &[0, 159, 255, 7]);
    file(
        &root,
        "rust/helper/Cargo.toml",
        b"[package]\nname = \"helper\"\nversion = \"0.3.1\"\n",
    );
    file(&root, "rust/helper/src/lib.rs", b"#![no_std]\n");
    file(&root, "rust/target/debug/out.rlib", b"output");
    file(&root, "rust/vendor/heapless/Cargo.toml", b"[package]\n");
    file(
        &root,
        "trust.toml",
        b"[timing]\nprofile = \"development\"\n",
    );
    file(&root, ".cargo/config.toml", b"[source.crates-io]\nreplace-with = \"vendored\"\n\n[source.vendored]\ndirectory = \"vendor\"\n");
    file(&root, "src/main.st", b"PROGRAM Main\nEND_PROGRAM\n");
    root
}

#[test]
fn the_crates_folder_is_copied_without_its_outputs_and_vendored_sources() {
    // E8.2: every file of the crate's folder but the `target`, `build`, `vendor`, `.git` and
    // `node_modules` folders beside a manifest, with the project's `trust.toml` and the cargo
    // configurations of the project's folder and of the crate's, by their paths in the project, in
    // order and each once; a file that is not text keeps its bytes. Catches a copy without the path
    // crate or the module `build` the build needs, one with the outputs of either crate or the
    // vendored sources (read in place), the Structured Text sources (the snapshot's own), a
    // configuration that counts twice toward the limits or a binary file garbled as text.
    let root = project("crate-files-copied");
    file(&root, "rust/.cargo/config.toml", b"[net]\noffline = true\n");
    file(&root, "rust/src/build/mod.rs", b"\n");
    file(&root, "rust/helper/target/debug/out.rlib", b"output");
    let (_, files) = read(&root).expect("the crate's files read");
    let paths: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            ".cargo/config.toml",
            "rust/.cargo/config.toml",
            "rust/Cargo.lock",
            "rust/Cargo.toml",
            "rust/helper/Cargo.toml",
            "rust/helper/src/lib.rs",
            "rust/src/build/mod.rs",
            "rust/src/lib.rs",
            "rust/src/table.bin",
            "trust.toml",
        ]
    );
    let table = files
        .iter()
        .find(|file| file.path == "rust/src/table.bin")
        .expect("the table");
    assert_eq!(
        base64::engine::general_purpose::STANDARD
            .decode(&table.bytes)
            .expect("base64"),
        [0, 159, 255, 7]
    );
}

#[test]
fn a_project_without_a_crate_has_no_crate_files() {
    // E8.2: only a project with a Rust crate adds files. Catches a snapshot that copies the project
    // of a Structured Text program.
    let root = trust_test_support::unique_temp_path("crate-files-none");
    file(&root, "src/main.st", b"PROGRAM Main\nEND_PROGRAM\n");
    assert_eq!(read(&root), Ok((String::new(), Vec::new())));
}

#[test]
fn a_crate_past_the_limits_is_refused() {
    // E8.2: at most 256 files and 4,194,304 bytes. Catches an unbounded copy into every run.
    let many = project("crate-files-many");
    for index in 0..MAX_FILES {
        file(&many, &format!("rust/src/part{index}.rs"), b"\n");
    }
    assert_eq!(read(&many), Err(TOO_LARGE.to_string()));
    let large = project("crate-files-large");
    file(&large, "rust/src/blob.bin", &vec![1u8; 4 * 1024 * 1024]);
    assert_eq!(read(&large), Err(TOO_LARGE.to_string()));
}

#[test]
fn the_workspaces_lock_comes_with_a_member_even_with_a_lock_beside_it() {
    // RU-10 gives a member only the workspace lock. Catches a run with a stray member lock
    // or without the workspace manifest that the build uses.
    let root = project("crate-files-workspace");
    file(&root, "Cargo.toml", b"[workspace]\nmembers = [\"rust\"]\n");
    file(&root, "Cargo.lock", b"version = 4\n");
    let paths = || {
        let (_, files) = read(&root).expect("the crate's files read");
        let paths: Vec<String> = files.into_iter().map(|file| file.path).collect();
        ["Cargo.lock", "Cargo.toml", "rust/Cargo.lock"]
            .map(|path| paths.iter().any(|own| own == path))
    };
    assert_eq!(paths(), [true, true, false]);
    std::fs::remove_file(root.join("rust/Cargo.lock")).expect("the crate's own lock");
    assert_eq!(paths(), [true, true, false]);
}

#[test]
fn the_copy_keeps_the_projects_place_in_an_enclosing_workspace() {
    // RU-10 gives a member the enclosing workspace's lock. Catches a copy that loses it
    // above the project, or lets a supplied member path write outside the run's folder.
    let workspace = trust_test_support::unique_temp_path("outer-workspace");
    let root = workspace.join("line");
    file(
        &workspace,
        "Cargo.toml",
        b"[workspace]\nmembers = ['*/rust']\n",
    );
    file(&workspace, "Cargo.lock", b"version = 4\n");
    file(&root, "rust/Cargo.toml", MANIFEST.as_bytes());
    file(&root, "rust/Cargo.lock", b"version = 3\n");
    let (member, files) = read(&root).expect("the snapshot");
    assert_eq!(member, "line");
    let run = trust_test_support::unique_temp_path("outer-workspace-copy");
    write(&files, &run, &root, &member).expect("the copy");
    assert!(run.join("line/rust/Cargo.toml").is_file());
    assert!(!run.join("line/rust/Cargo.lock").exists());
    assert_eq!(
        std::fs::read(run.join("Cargo.lock")).expect("the lock"),
        b"version = 4\n"
    );
    assert!(write(&files, &run, &root, "../outside").is_err());
}

/// A file of 64 GiB that takes no room on the disk.
#[cfg(unix)]
#[test]
fn no_more_of_a_file_is_read_than_the_copy_holds() {
    // E8.2: the limit is one on what the runtime reads too, since a tool asks for the readiness again and again.
    // Catches a request that takes the computer's memory for a file it then refuses.
    let root = project("crate-files-endless");
    let endless = std::fs::File::create(root.join("rust/src/endless.bin")).expect("the file");
    endless.set_len(64 << 30).expect("its length");
    assert_eq!(read(&root), Err(TOO_LARGE.to_string()));
}

#[test]
fn a_dependency_outside_the_crates_folder_is_refused_with_its_path() {
    // E8.2: a dependency whose `path` leaves the crate's folder is not in the copy, so the project
    // is not ready, naming it; one inside (`helper`) is copied. Catches a run whose build would find
    // the dependency missing, and one refused for a path crate it holds.
    let root = project("crate-files-outside");
    file(
        &root,
        "rust/Cargo.toml",
        format!("{MANIFEST}shared = {{ path = \"../shared\" }}\n").as_bytes(),
    );
    assert_eq!(
        read(&root),
        Err("the Rust crate's dependency ../shared lies outside its folder, which an isolated run does not copy".into())
    );
    let outside = root.join("shared");
    let manifest = format!("{MANIFEST}shared = {{ path = {outside:?} }}\n");
    file(&root, "rust/Cargo.toml", manifest.as_bytes());
    assert_eq!(
        read(&root),
        Err(format!(
            "the Rust crate's dependency {} lies outside its folder, which an isolated run does not copy",
            outside.display()
        ))
    );
}

#[test]
fn an_inherited_path_is_relative_to_the_workspace_manifest() {
    // E8.2 refuses a dependency outside the copy. Catches a search that treats the workspace's
    // gain as rust/gain, or refuses an unrelated dependency that the crate never inherits.
    let root = project("crate-files-inherited");
    file(
        &root,
        "rust/Cargo.toml",
        format!("{MANIFEST}gain.workspace = true\n").as_bytes(),
    );
    let workspace = |path| {
        let text = format!(
            "[workspace]\nmembers = ['rust']\n[workspace.dependencies]\n\
             gain = {{ path = '{path}' }}\nother = {{ path = 'other' }}\n"
        );
        file(&root, "Cargo.toml", text.as_bytes());
    };
    workspace("gain");
    assert_eq!(
        read(&root),
        Err("the Rust crate's dependency gain lies outside its folder, which an isolated run does not copy".into())
    );
    workspace("rust/helper");
    assert!(read(&root).is_ok());

    // The crate may itself own the workspace. Its unused shared paths still name no dependency.
    let local = format!(
        "{MANIFEST}gain.workspace = true\n[workspace]\n[workspace.dependencies]\n\
         gain = {{ path = 'helper' }}\nother = {{ path = '../other' }}\n"
    );
    file(&root, "rust/Cargo.toml", local.as_bytes());
    assert!(read(&root).is_ok());
    let used = local.replace("gain.workspace", "other.workspace");
    file(&root, "rust/Cargo.toml", used.as_bytes());
    assert_eq!(
        read(&root),
        Err("the Rust crate's dependency ../other lies outside its folder, which an isolated run does not copy".into())
    );
}

#[test]
fn nested_and_inherited_absolute_paths_stay_in_the_copy_with_their_original_text_for_measurement() {
    // The workspace and a nested crate both name the helper by absolute path. A live path
    // would compile later edits and a rewritten manifest would invalidate its measured time.
    let root = project("crate-files-absolute");
    let helper = root.join("rust/helper");
    let workspace = format!(
        "[workspace]\nmembers = ['rust']\n[workspace.dependencies]\n\
         helper = {{ path = {helper:?} }}\nunused = {{ path = {:?} }}\n",
        root.join("outside")
    );
    let member = MANIFEST.replace("helper = { path = \"helper\" }", "helper.workspace = true");
    let nested = format!(
        "[package]\nname = 'nested'\n[target.'cfg(unix)'.build-dependencies]\nhelper = {{ path = {helper:?} }}\n"
    );
    file(&root, "Cargo.toml", workspace.as_bytes());
    file(&root, "rust/Cargo.toml", member.as_bytes());
    file(&root, "rust/nested/Cargo.toml", nested.as_bytes());
    let (member, files) = read(&root).expect("only the inherited path counts");
    let run = trust_test_support::unique_temp_path("absolute-copy");
    let originals = write(&files, &run, &root, &member).expect("the copy");
    let copied = |file: &str, original: &str| -> toml::Table {
        let path = run.join(file);
        assert_eq!(originals[&path], original);
        toml::from_str(&std::fs::read_to_string(path).expect("the manifest")).expect("valid TOML")
    };
    let workspace = copied("Cargo.toml", &workspace);
    let nested = copied("rust/nested/Cargo.toml", &nested);
    for dependencies in [
        &workspace["workspace"]["dependencies"],
        &nested["target"]["cfg(unix)"]["build-dependencies"],
    ] {
        let path = dependencies["helper"]["path"].as_str().expect("the path");
        assert_eq!(Path::new(path), run.join("rust/helper"));
    }
}

#[test]
fn a_root_package_that_names_the_crate_by_an_absolute_path_is_its_workspace_in_the_copy_too() {
    // E8.2 with specification 48 RU-10: the root package makes the crate a member by its path alone, so the
    // crate's shared helper stands in the root's manifest. Catches a run that builds the helper of the live
    // project, and one that is refused for a dependency which only the root package has.
    let root = project("crate-files-root-package");
    let place = |folder: &str| root.join(folder);
    let workspace = format!(
        "[package]\nname = 'plant'\nversion = '0.1.0'\n[dependencies]\nrules = {{ path = {:?} }}\n\
         other = {{ path = {:?} }}\n[workspace]\n[workspace.dependencies]\nhelper = {{ path = {:?} }}\n",
        place("rust"),
        place("outside"),
        place("rust/helper")
    );
    let member = MANIFEST.replace("helper = { path = \"helper\" }", "helper.workspace = true");
    file(&root, "Cargo.toml", workspace.as_bytes());
    file(&root, "rust/Cargo.toml", member.as_bytes());
    let (member, files) = read(&root).expect("the crate's files read");
    let run = trust_test_support::unique_temp_path("root-package-copy");
    let originals = write(&files, &run, &root, &member).expect("the copy");
    let manifest = run.join("Cargo.toml");
    assert_eq!(originals[&manifest], workspace);
    let text = std::fs::read_to_string(manifest).expect("the manifest");
    let copied: toml::Table = toml::from_str(&text).expect("valid TOML");
    let path = |dependencies: &toml::Value, name: &str| {
        std::path::PathBuf::from(dependencies[name]["path"].as_str().expect("the path"))
    };
    let shared = &copied["workspace"]["dependencies"];
    assert_eq!(path(shared, "helper"), run.join("rust/helper"));
    assert_eq!(path(&copied["dependencies"], "rules"), run.join("rust"));
    assert_eq!(path(&copied["dependencies"], "other"), place("outside"));
}

#[test]
fn the_copied_cargo_configuration_reads_the_vendored_sources_in_place() {
    // E8.2: the run's build reads the crate's registry dependencies where the project's cargo
    // configuration puts them; the copy's relative `directory` becomes the project's folder, and in the
    // configuration of the crate's folder, where `cargo vendor` says to write it (specification 48 RU-75),
    // the crate's. Catches a run that looks for `vendor/` in its own folder, where it is not copied, and a
    // file written outside the run's folder.
    let root = project("crate-files-config");
    file(
        &root,
        "rust/.cargo/config.toml",
        b"[source.vendored]\ndirectory = \"vendor\"\n",
    );
    let (_, files) = read(&root).expect("the crate's files read");
    let run = trust_test_support::unique_temp_path("crate-files-run");
    write(&files, &run, &root, "").expect("the files are written");
    let configuration = |path: &str| -> toml::Table {
        let text = std::fs::read_to_string(run.join(path)).expect("the configuration");
        toml::from_str(&text).expect("the configuration reads")
    };
    let folder = |path: &str| root.join(path).to_string_lossy().replace('\\', "/");
    let own = configuration("rust/.cargo/config.toml");
    assert_eq!(
        own["source"]["vendored"]["directory"].as_str(),
        Some(folder("rust/vendor").as_str())
    );
    let config = configuration(".cargo/config.toml");
    assert_eq!(
        config["source"]["vendored"]["directory"].as_str(),
        Some(folder("vendor").as_str())
    );
    assert_eq!(
        config["source"]["crates-io"]["replace-with"].as_str(),
        Some("vendored")
    );
    assert_eq!(
        std::fs::read(run.join("rust/src/table.bin")).expect("the table"),
        [0, 159, 255, 7]
    );
    let outside = CrateFile {
        path: "../escape.rs".into(),
        bytes: String::new(),
    };
    assert!(write(&[outside], &run, &root, "").is_err());
}

#[test]
fn only_the_configuration_that_a_build_reads_is_changed_in_the_copy() {
    // Specification 48 RU-75: of `.cargo/config` and `.cargo/config.toml` in one folder cargo reads the
    // first, so the other need not even read. Catches a search that is refused for a file which its builds
    // ignore, and one that changes a file of the crate's tests which only looks like a configuration.
    let root = project("crate-files-older");
    file(
        &root,
        "rust/.cargo/config",
        b"paths = [\"gain\"]\n[build]\njobs = 1\n",
    );
    let others = [
        ("rust/.cargo/config.toml", &b"[source"[..]),
        (
            "rust/tests/.cargo/config.toml",
            b"[source.a]\ndirectory = \"b\" # kept\n",
        ),
    ];
    for (path, bytes) in others {
        file(&root, path, bytes);
    }
    let (_, files) = read(&root).expect("the crate's files read");
    let run = trust_test_support::unique_temp_path("crate-files-older-run");
    write(&files, &run, &root, "").expect("the files are written");
    let read = std::fs::read_to_string(run.join("rust/.cargo/config")).expect("the configuration");
    let gain = root.join("rust/gain").to_string_lossy().replace('\\', "/");
    assert_eq!(read, format!("paths = [\"{gain}\"]\n"));
    for (path, bytes) in others {
        assert_eq!(std::fs::read(run.join(path)).expect("the file"), bytes);
    }
}

#[cfg(unix)]
#[test]
fn a_module_folder_is_copied_under_both_names() {
    // E8.2 copies both module paths but stops at a link back to src. Catches a global set
    // of visited folders that drops one of two modules from the copy.
    let root = project("crate-files-alias");
    file(&root, "rust/src/primary/mod.rs", b"pub const N: u32 = 1;");
    let src = root.join("rust/src");
    std::os::unix::fs::symlink("primary", src.join("backup")).expect("a second module");
    std::os::unix::fs::symlink("..", src.join("primary/back")).expect("a cycle");
    let (_, files) = read(&root).expect("the copy");
    let paths: Vec<_> = files
        .iter()
        .filter(|file| file.path.ends_with("/mod.rs"))
        .map(|file| file.path.as_str())
        .collect();
    assert_eq!(paths, ["rust/src/backup/mod.rs", "rust/src/primary/mod.rs"]);
}

#[cfg(unix)]
#[test]
fn a_linked_configuration_is_copied_as_the_file_that_it_names() {
    // Specification 48 RU-75: a build reads a configuration through a link. Catches a run without the
    // sources that the project's builds have.
    let root = project("crate-files-linked");
    let linked = b"[source.vendored]\ndirectory = \"vendor\"\n";
    file(&root, "shared.toml", linked);
    let link = root.join("rust/.cargo/config.toml");
    std::fs::create_dir_all(link.parent().expect("a folder")).expect("the folder");
    std::os::unix::fs::symlink(root.join("shared.toml"), &link).expect("the link");
    let (_, files) = read(&root).expect("the crate's files read");
    let copied = files
        .iter()
        .find(|file| file.path == "rust/.cargo/config.toml")
        .expect("the configuration");
    let bytes = base64::engine::general_purpose::STANDARD.decode(&copied.bytes);
    assert_eq!(bytes.expect("base64"), linked);
}

#[test]
fn a_project_without_a_crate_keeps_the_revision_it_had_before_crates() {
    // Annex E8.2: a project without a crate hashes its path, sources and simulation alone, as
    // before crates were part of the snapshot, so that a snapshot taken then, such as trust-debug's
    // worker fixture, still matches; a crate's files change the revision. Catches a revision that
    // changes for every project without a crate, which makes the worker refuse such a snapshot as
    // "worker snapshot revision mismatch".
    use super::super::snapshot::{digest, project_revision, Source};
    let sources = vec![Source {
        path: "src/main.st".into(),
        text: "PROGRAM Main\nEND_PROGRAM\n".into(),
    }];
    let before = digest(("/project", &sources, "[plant]"));
    assert_eq!(
        project_revision("/project", "", &sources, &[], &[], "[plant]"),
        before
    );
    let files = [CrateFile {
        path: "rust/src/lib.rs".into(),
        bytes: base64::engine::general_purpose::STANDARD.encode(b"// lib"),
    }];
    assert_ne!(
        project_revision("/project", "", &sources, &files, &[], "[plant]"),
        before
    );
}
