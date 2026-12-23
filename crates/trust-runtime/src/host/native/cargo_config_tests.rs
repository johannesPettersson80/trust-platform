//! Which cargo configuration a program's build takes (specification 48 RU-75, RU-10).

use std::path::{Path, PathBuf};

use super::{
    configuration_for_all, configuration_of, local_crates, missing_crate, root_folder, sources,
    write_sources, Configured,
};
use crate::native::NativeError;

/// A new folder with the configuration `text`.
fn folder(text: &str) -> PathBuf {
    let folder = trust_test_support::unique_temp_path("cargo-config");
    std::fs::create_dir_all(folder.join(".cargo")).expect("the folder");
    std::fs::write(folder.join(".cargo/config.toml"), text).expect("the configuration");
    folder
}

/// `path` below `folder` as the build writes it.
fn below(folder: &Path, path: &str) -> String {
    format!("{}/{path}", folder.display()).replace('\\', "/")
}

#[test]
fn the_build_takes_where_crates_come_from_and_nothing_else() {
    // RU-75. The first lines are the ones that `cargo vendor` prints. Catches a profile, a flag or a
    // wrapper that changes the program, a registry's token copied into the build's folder, and a folder
    // that is looked for from the build's.
    let folder = folder("");
    let absolute = below(&folder, "elsewhere");
    let text = format!(
        "paths = [\"local\"]\n\
         [source.crates-io]\nreplace-with = \"vendored-sources\"\n\
         [source.vendored-sources]\ndirectory = \"vendor\"\n\
         [source.other]\ndirectory = \"{absolute}\"\n\
         [source.git]\ngit = \"https://example.test/gain\"\nbranch = \"main\"\n\
         [patch.crates-io]\ngain = {{ path = \"../gain\" }}\nother = \"1.2\"\n\
         [registries.house]\nindex = \"sparse+https://example.test/\"\ntoken = \"secret\"\n\
         [build]\nrustc-wrapper = \"nothing\"\nrustflags = [\"-Cdebuginfo=2\"]\n\
         [profile.release]\noverflow-checks = true\n\
         [target.x86_64-unknown-linux-gnu]\nlinker = \"nothing\"\n\
         [env]\nNAME = \"value\"\n"
    );
    let expected: toml::Table = toml::from_str(&format!(
        "paths = [\"{}\"]\n\
         [source.crates-io]\nreplace-with = \"vendored-sources\"\n\
         [source.vendored-sources]\ndirectory = \"{}\"\n\
         [source.other]\ndirectory = \"{absolute}\"\n\
         [source.git]\ngit = \"https://example.test/gain\"\nbranch = \"main\"\n\
         [patch.crates-io]\ngain = {{ path = \"{}\" }}\nother = \"1.2\"\n\
         [registries.house]\nindex = \"sparse+https://example.test/\"\n",
        below(&folder, "local"),
        below(&folder, "vendor"),
        below(&folder, "../gain"),
    ))
    .expect("the expected table");
    assert_eq!(sources(&text, &folder), Ok(expected));
    assert!(sources("[source", &folder).is_err());
}

#[test]
fn the_local_crates_of_a_configuration_are_those_of_its_patches_and_paths() {
    // Protocol annex E8.2: a crate that `[patch]` puts in the place of one of any registry or repository, and those of
    // `paths`, by their folders seen from the configuration's. A crate of a repository lies in no folder, and the
    // SDK's own crates the build takes from the toolchain, whatever a patch says (RU-12). Catches a local crate whose
    // changes a controller search does not see, and one refused for a crate that no build takes.
    let text = "paths = [\"../shared\"]\n\
        [patch.crates-io]\nfilter = { git = \"https://example.test/filter\" }\ngain = { path = \"local/gain\" }\n\
        trust-plc = { path = \"local/sdk\" }\n\
        [patch.\"https://example.test/plant\"]\npump = { path = \"local/pump\" }\n";
    let folder = trust_test_support::unique_temp_path("local-crates");
    let crates = local_crates(text, &folder, &["trust-plc"]).expect("a configuration");
    let expected = ["local/gain", "local/pump", "../shared"].map(|path| folder.join(path));
    assert_eq!(crates, expected);
}

#[test]
fn the_configurations_go_to_cargo_in_the_order_in_which_the_nearer_wins() {
    // RU-75: the crate's settings win over the project's, and for cargo a later `--config` wins over an
    // earlier one. A configuration that says nothing for cargo is no file. The folders with downloaded crates
    // the build reads itself (RU-91), and of a source that two configurations describe the nearer folder's
    // counts, as for cargo: the crate's `own` in the place of the project's `vendor`, beside the third's
    // source of another name. Catches the project's word over the crate's, a crate taken from the folder that
    // the crate's own configuration replaces, a `[source]` that cargo reads beside the build's own, and a
    // build that goes on without a configuration that does not read.
    let patch = |name: &str| format!("[patch.house.gain]\nversion = \"{name}\"\n");
    let source = |name: &str, folder: &str| {
        format!(
            "[source.crates-io]\nreplace-with = \"{name}\"\n\
             [source.{name}]\ndirectory = \"{folder}\"\n"
        )
    };
    let project = folder(&(source("vendored-sources", "vendor") + &patch("1.0")));
    let own = folder(&(source("vendored-sources", "own") + &patch("2.0")));
    let vendored = folder(&source("third-sources", "third"));
    let profile = folder("[profile.release]\nopt-level = 1\n");
    let none = trust_test_support::unique_temp_path("cargo-config-none");
    let work = trust_test_support::unique_temp_path("cargo-config-work");
    std::fs::create_dir_all(&work).expect("the build's folder");

    let folders = [&project, &profile, &none, &vendored, &own].map(PathBuf::as_path);
    let configured = write_sources(&folders, &[], &work).expect("the files");
    let Configured {
        files,
        vendored: downloaded,
        ..
    } = configured;
    let texts: Vec<String> = files
        .iter()
        .map(|file| std::fs::read_to_string(file).expect("a file"))
        .collect();
    assert_eq!(texts, [patch("1.0"), patch("2.0")]);
    assert!(files.iter().all(|file| file.starts_with(&work)));
    let expected = [&vendored.join("third"), &own.join("own")];
    assert_eq!(downloaded.iter().collect::<Vec<_>>(), expected);

    let wrong = folder("[source");
    let error = write_sources(&[&project, &wrong], &[], &work).expect_err("it does not read");
    let NativeError::Compile(why) = error else {
        panic!("{error}");
    };
    let named = wrong.join(".cargo/config.toml").display().to_string();
    assert!(why.starts_with(&named), "{why}");
}

#[test]
fn the_toolchains_own_crates_are_not_patched() {
    // RU-12: the build always compiles the bundle's copy of the SDK and of what it is built from, and for
    // cargo a configuration's patch wins over a package's. A user may keep one for their own cargo, by the
    // crate's name or by another, below the registry's name or its address. Catches a build with another SDK
    // than its toolchain's, and one that leaves out the patch of a crate that is not the toolchain's: one of
    // another name, or one of the same name in a registry of the user's own.
    let index = "https://github.com/rust-lang/crates.io-index/";
    let text = format!(
        "[patch.crates-io]\ntrust-plc = {{ path = \"/clone/trust-plc\" }}\n\
         gain = {{ path = \"/clone/gain\" }}\n\
         sine = {{ package = \"libm\", path = \"/clone/libm\" }}\n\
         libm = {{ package = \"own-libm\", path = \"/clone/own\" }}\n\
         [patch.\"{index}\"]\ntrust-plc = {{ path = \"/clone/trust-plc\" }}\n\
         other = {{ path = \"/clone/other\" }}\n\
         [patch.house]\nlibm = {{ path = \"/clone/house/libm\" }}\n"
    );
    let project = folder(&text);
    let work = trust_test_support::unique_temp_path("cargo-config-own");
    std::fs::create_dir_all(&work).expect("the build's folder");
    let configured = write_sources(&[&project], &["trust-plc", "libm"], &work).expect("the file");
    let text = std::fs::read_to_string(&configured.files[0]).expect("the file reads");
    let table: toml::Table = toml::from_str(&text).expect("a configuration");
    let names = |registry: &str| -> Vec<&str> {
        let patches = table["patch"][registry].as_table().expect("the patches");
        let mut names: Vec<&str> = patches.keys().map(String::as_str).collect();
        names.sort_unstable();
        names
    };
    assert_eq!(names("crates-io"), ["gain", "libm"]);
    assert_eq!(names(index), ["other"]);
    assert_eq!(names("house"), ["libm"]);
}

#[test]
fn cargo_runs_in_the_root_folder_above_which_nothing_lies() {
    // RU-75: cargo reads the configuration of the folder that it runs in and of every folder above it.
    // Catches a build that runs below a folder with one, such as the user's home, and one that goes on with a
    // configuration in the home of the toolchain's cargo.
    let work = trust_test_support::unique_temp_path("cargo-config-root");
    std::fs::create_dir_all(&work).expect("the build's folder");
    let root = root_folder(&work, &work).expect("this computer's root folder");
    assert_eq!(root.parent(), None);
    assert!(root.is_dir() && work.starts_with(&root));
    let file = work.join("config.toml");
    std::fs::write(&file, "").expect("a configuration for every project");
    let error = root_folder(&work, &work).expect_err("it would count for this one");
    let NativeError::Toolchain(why) = error else {
        panic!("{error}");
    };
    assert!(why.starts_with(&file.display().to_string()), "{why}");
}

#[test]
fn a_configuration_that_counts_for_every_project_is_found_by_each_of_its_names() {
    // RU-75: one in the folder in which the build's cargo runs, or in that cargo's own home. A test cannot
    // write into the root folder, so another stands for it. Catches a build whose arithmetic a file there
    // changes, which no project shows.
    let none = trust_test_support::unique_temp_path("cargo-config-none-for-all");
    std::fs::create_dir_all(&none).expect("a folder without one");
    assert_eq!(configuration_for_all(&none, &none), None);
    let with = folder("");
    let newer = with.join(".cargo/config.toml");
    assert_eq!(configuration_of(&with), Some(newer.clone()));
    assert_eq!(configuration_for_all(&with, &none), Some(newer.clone()));
    // Of the two names in one folder cargo reads the older one.
    let older = with.join(".cargo/config");
    std::fs::write(&older, "").expect("the configuration without an ending");
    assert_eq!(configuration_of(&with), Some(older.clone()));
    let home = with.join(".cargo");
    assert_eq!(configuration_for_all(&none, &home), Some(older.clone()));
    std::fs::remove_file(&older).expect("the older one goes");
    assert_eq!(configuration_for_all(&none, &home), Some(newer));
}

#[test]
fn a_missing_crate_is_reported_with_what_the_user_can_do() {
    // RU-10: the message names the crate and `cargo vendor`, and where the guide shows the steps, since
    // `cargo vendor` alone fails until cargo knows where the SDK lies. The reports are the pinned
    // cargo's, for a crate of the registry, for one of a git repository and for a project whose `vendor/`
    // is gone, as in a clone of a repository that ignores it. Catches cargo's advice to leave out
    // `--offline`, an option of a command that the user never typed, and a report without its cause.
    let registry = "error: no matching package named `gain` found\n\
        location searched: crates.io index\n\
        required by package `rules v0.1.0 (/p/rust)`\n\
        note: offline mode (via `--offline`) can sometimes cause surprising resolution failures\n\
        help: if this error is too confusing you may wish to retry without `--offline`\n";
    assert_eq!(
        missing_crate(registry, "rust", None),
        "error: no matching package named `gain` found\n\
         location searched: crates.io index\n\
         required by package `rules v0.1.0 (/p/rust)`\n\
         The build downloads no crate: run `cargo vendor` in `rust/` and write the lines that it prints \
         into `.cargo/config.toml` there (specification 48 RU-10). The guide \"Rust POUs\" shows each step \
         under \"Use other crates\""
    );
    // A Rust-first project's crate is the project's folder (RU-65).
    let git = "error: failed to get `gain` as a dependency of package `rules v0.1.0 (/p)`\n\nCaused by:\n  \
        can't checkout from 'https://example.test/gain': you are in the offline mode (--offline)\n";
    assert_eq!(
        missing_crate(git, ".", None),
        "error: failed to get `gain` as a dependency of package `rules v0.1.0 (/p)`\n\nCaused by:\n  \
         can't checkout from 'https://example.test/gain': you are in the offline mode (--offline)\n\
         The build downloads no crate: run `cargo vendor` in the project's folder and write the lines \
         that it prints into `.cargo/config.toml` there (specification 48 RU-10). The guide \"Rust POUs\" \
         shows each step under \"Use other crates\""
    );
    let gone =
        "error: failed to get `gain` as a dependency of package `rules v0.1.0 (/p/rust)`\n\n\
        Caused by:\n  failed to read root of directory source: /p/rust/vendor\n\n\
        Caused by:\n  No such file or directory (os error 2)\n";
    let reported = missing_crate(gone, "rust", None);
    let advice = "\nThe build downloads no crate: run `cargo vendor` in `rust/` and write ";
    assert!(reported.starts_with(gone.trim_end()), "{reported}");
    assert!(reported.contains(advice), "{reported}");
    let other = "error: failed to parse manifest at `/p/rust/Cargo.toml`\n";
    assert_eq!(missing_crate(other, "rust", None), other);
    // RU-91: the user of a library cannot repair it.
    let library = missing_crate(registry, "../pulse/native", Some("Pulse"));
    let advice =
        "\nThe build downloads no crate: who makes the library Pulse runs `cargo vendor` in \
                  `../pulse/native/` (specification 48 RU-91)";
    assert!(library.ends_with(advice), "{library}");
}
