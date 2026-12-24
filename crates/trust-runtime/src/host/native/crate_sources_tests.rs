//! Specification 48 RU-10 and RU-91: which copy of a pinned crate the build takes, what lies in its own folder
//! afterwards, and what is refused. That cargo builds from that folder is shown by whole builds
//! (`native_library_code`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use sha2::{Digest as _, Sha256};

use super::super::crate_locks::{join, Owner, Pins};
use super::lay_out;

const CRATES_IO: &str = "registry+https://github.com/rust-lang/crates.io-index";

/// Writes a crate as `cargo vendor` does into the folder `folder`: its manifest, the files `files` and their listing
/// with the archive's checksum `archive`.
fn vendor(folder: &Path, name: &str, version: &str, archive: Option<&str>, files: &[(&str, &str)]) {
    let manifest = format!("[package]\nname = \"{name}\"\nversion = \"{version}\"\n");
    let mut listed = BTreeMap::new();
    for (file, text) in [("Cargo.toml", manifest.as_str())].iter().chain(files) {
        let path = folder.join(file);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("the crate's folder");
        std::fs::write(path, text).expect("the crate's file");
        listed.insert(*file, hex::encode(Sha256::digest(text)));
    }
    let listing = serde_json::json!({ "files": listed, "package": archive });
    std::fs::write(folder.join(".cargo-checksum.json"), listing.to_string()).expect("the listing");
}

/// An owner whose crate has the library's name, whose lock pins the crates `crates`, each by name, version, source and
/// checksum, and whose vendored folder is `vendor` in its own.
fn owner(library: Option<&str>, crates: &[(&str, &str, &str, &str)]) -> Owner {
    let package = library.unwrap_or("own").to_lowercase();
    let folder = trust_test_support::unique_temp_path("crate-sources");
    std::fs::create_dir_all(&folder).expect("the crate's folder");
    let manifest = format!("[package]\nname = \"{package}\"\n");
    std::fs::write(folder.join("Cargo.toml"), manifest).expect("the manifest");
    let mut lock = "version = 4\n".to_owned();
    for (name, version, source, checksum) in crates {
        lock += &format!(
            "[[package]]\nname = \"{name}\"\nversion = \"{version}\"\nsource = \"{source}\"\nchecksum = \"{checksum}\"\n"
        );
    }
    let uses = crates
        .iter()
        .map(|(name, version, _, _)| format!("\"{name} {version}\""));
    let uses: Vec<String> = uses.collect();
    lock += &format!(
        "[[package]]\nname = \"{package}\"\nversion = \"0.1.0\"\ndependencies = [{}]\n",
        uses.join(", ")
    );
    std::fs::write(folder.join("Cargo.lock"), lock).expect("the lock");
    Owner {
        library: library.map(str::to_owned),
        vendored: vec![folder.join("vendor")],
        folder,
        package,
    }
}

fn pins(owners: &[Owner]) -> Pins {
    join(owners, &[]).expect("the owners agree").pins
}

/// The files below `folder` with their texts, without the listings and the manifests, and without what each crate's
/// folder is named after its version ([`content`]).
fn files(folder: &Path) -> BTreeMap<String, String> {
    fn below(folder: &Path, root: &Path, found: &mut BTreeMap<String, String>) {
        for entry in std::fs::read_dir(folder).expect("a folder") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                below(&path, root, found);
            } else if !path.ends_with(".cargo-checksum.json") {
                let name = path.strip_prefix(root).expect("a file below");
                let name = name.display().to_string().replace('\\', "/");
                let [source, krate, file] = name.splitn(3, '/').collect::<Vec<_>>()[..] else {
                    panic!("{name} lies in no crate");
                };
                let (krate, _) = krate.rsplit_once('-').expect("the name of its content");
                let text = std::fs::read_to_string(&path).expect("a text");
                found.insert(format!("{source}/{krate}/{file}"), text);
            }
        }
    }
    let mut found = BTreeMap::new();
    below(folder, folder, &mut found);
    found.retain(|name, _| !name.ends_with("Cargo.toml"));
    found
}

/// What the folder of the one crate of the build's folder `build` is named after its version.
fn content(build: &Path) -> String {
    let mut crates = std::fs::read_dir(build.join("0")).expect("the crates of the first source");
    let krate = crates.next().expect("a crate").expect("an entry");
    assert!(crates.next().is_none(), "one crate");
    let name = krate.file_name().into_string().expect("a name");
    name.rsplit_once('-').expect("three parts").1.to_owned()
}

fn build_folder() -> PathBuf {
    trust_test_support::unique_temp_path("crate-sources-build")
}

fn refusal(owners: &[Owner]) -> String {
    let refused = lay_out(&pins(owners), owners, &build_folder()).expect_err("a refusal");
    refused.join("\n")
}

#[test]
fn the_build_has_the_pinned_crates_and_no_others() {
    // The vendored folder holds foo in three versions, of which the lock pins two, and a file that no listing names.
    // Then the lock pins one version less. Catches a build whose cargo finds a version that no lock pins, also one of
    // an earlier build, and one that compiles a file that the crate's archive does not hold.
    let foo = |version, checksum| ("foo", version, CRATES_IO, checksum);
    let own = owner(None, &[foo("0.4.7", "47"), foo("1.2.0", "12")]);
    let vendored = &own.vendored[0];
    for (folder, version, archive) in [
        ("foo", "1.2.0", "12"),
        ("foo-0.4.7", "0.4.7", "47"),
        ("foo-1.5.3", "1.5.3", "15"),
    ] {
        let files = [("src/lib.rs", version)];
        vendor(
            &vendored.join(folder),
            "foo",
            version,
            Some(archive),
            &files,
        );
    }
    std::fs::write(vendored.join("foo/build.rs"), "fn main() {}").expect("a file of the user's");
    std::fs::write(vendored.join("notes.txt"), "mine").expect("another");
    let build = build_folder();
    let own = [own];
    let settings = lay_out(&pins(&own), &own, &build).expect("both are vendored");
    let laid = |crates: &[(&str, &str)]| {
        let files = crates
            .iter()
            .map(|(krate, text)| (format!("0/{krate}/src/lib.rs"), (*text).to_owned()));
        BTreeMap::from_iter(files)
    };
    assert_eq!(
        files(&build),
        laid(&[("foo-0.4.7", "0.4.7"), ("foo-1.2.0", "1.2.0")])
    );
    let expected = format!(
        "[source.crates-io]\nreplace-with = \"trust-crates-0\"\n\n[source.trust-crates-0]\ndirectory = \"{}\"\n",
        build.join("0").display().to_string().replace('\\', "/")
    );
    assert_eq!(
        settings,
        toml::from_str(&expected).expect("a configuration")
    );
    let one = owner(None, &[foo("1.2.0", "12")]);
    let one = [Owner {
        vendored: own[0].vendored.clone(),
        ..one
    }];
    lay_out(&pins(&one), &one, &build).expect("it is vendored");
    assert_eq!(files(&build), laid(&[("foo-1.2.0", "1.2.0")]));
}

#[test]
fn each_source_is_replaced_by_a_folder_of_its_own() {
    // A registry by its index, with the protocol that cargo's configuration writes, and a repository by its address and
    // what is asked for in it. Catches a crate of a repository that cargo takes for the registry's of the same name.
    let own = owner(
        None,
        &[
            ("foo", "1.0.0", "registry+https://example.test/index", "aa"),
            ("bar", "1.0.0", "sparse+https://example.test/sparse/", "bb"),
            ("one", "1.0.0", "git+https://example.test/a?tag=v1#c1", ""),
            ("two", "0.0.0", "git+https://example.test/a#c2", ""),
        ],
    );
    let vendored = &own.vendored[0];
    for (name, archive) in [("foo", Some("aa")), ("bar", Some("bb")), ("one", None)] {
        vendor(
            &vendored.join(name),
            name,
            "1.0.0",
            archive,
            &[("src/lib.rs", name)],
        );
    }
    vendor(
        &vendored.join("two"),
        "two",
        "0.0.0",
        None,
        &[("src/lib.rs", "two")],
    );
    let build = build_folder();
    let own = [own];
    let settings = lay_out(&pins(&own), &own, &build).expect("each is vendored");
    let laid: Vec<String> = files(&build).into_keys().collect();
    assert_eq!(
        laid,
        [
            "0/foo-1.0.0/src/lib.rs",
            "1/bar-1.0.0/src/lib.rs",
            "2/two-0.0.0/src/lib.rs",
            "3/one-1.0.0/src/lib.rs",
        ]
    );
    let expected = [
        "registry = \"https://example.test/index\"",
        "registry = \"sparse+https://example.test/sparse/\"",
        "git = \"https://example.test/a\"",
        "git = \"https://example.test/a\"\ntag = \"v1\"",
    ];
    let folder = build.display().to_string().replace('\\', "/");
    let expected: String = (0..4)
        .zip(expected)
        .map(|(number, source)| {
            format!(
                "[source.trust-source-{number}]\n{source}\nreplace-with = \"trust-crates-{number}\"\n\
                 [source.trust-crates-{number}]\ndirectory = \"{folder}/{number}\"\n"
            )
        })
        .collect();
    assert_eq!(
        settings,
        toml::from_str(&expected).expect("a configuration")
    );
}

#[test]
fn a_crate_that_is_not_vendored_is_named_with_the_folder_to_vendor_in() {
    // RU-10. The project vendored bar with another archive than its lock pins and not foo; the library vendored its own.
    // Catches a build that takes any crate of the name, and a message that sends the user to the library's folder.
    let foo = ("foo", "1.0.0", CRATES_IO, "aa");
    let bar = ("bar", "1.0.0", CRATES_IO, "bb");
    let own = [
        owner(None, &[foo, bar]),
        owner(Some("Pulse"), &[("low", "2.0.0", CRATES_IO, "cc")]),
    ];
    vendor(
        &own[0].vendored[0].join("bar"),
        "bar",
        "1.0.0",
        Some("b0"),
        &[],
    );
    vendor(
        &own[1].vendored[0].join("low"),
        "low",
        "2.0.0",
        Some("cc"),
        &[],
    );
    let refused = refusal(&own);
    let expected = format!(
        "{}: no vendored folder holds bar 1.0.0, foo 1.0.0 as the `Cargo.lock` pins it, and the build downloads no \
         crate: run `cargo vendor` in this folder",
        own[0].folder.display()
    );
    assert!(refused.starts_with(&expected), "{refused}");
    assert_eq!(refused.lines().count(), 1, "{refused}");
    // RU-91: a library brings its crates itself, so the project's own configuration cannot help.
    std::fs::remove_dir_all(own[1].vendored[0].join("low")).expect("the library's copy goes");
    let refused = refusal(&own[1..]);
    let expected = format!(
        "{}: no vendored folder holds low 2.0.0 as the `Cargo.lock` pins it, and the build downloads no crate: who \
         makes the library Pulse runs `cargo vendor` in this folder (specification 48 RU-91)",
        own[1].folder.display()
    );
    assert_eq!(refused, expected);
}

#[test]
fn an_owner_without_a_copy_takes_the_others() {
    // RU-91: the copies that two owners have of one version are one crate. Both pin foo, the library alone vendored it.
    // Catches a build that looks only in the first owner's folder.
    let foo = ("foo", "1.0.0", CRATES_IO, "aa");
    let own = [owner(None, &[foo]), owner(Some("Pulse"), &[foo])];
    vendor(
        &own[1].vendored[0].join("foo"),
        "foo",
        "1.0.0",
        Some("aa"),
        &[("src/lib.rs", "x")],
    );
    lay_out(&pins(&own), &own, &build_folder()).expect("the library has it");
}

#[test]
fn two_copies_of_one_version_agree_in_every_file_that_both_have() {
    // RU-91. The second copy leaves a test out, as another version of `cargo vendor` does; the third one's code differs
    // although it names the same archive. Catches a build that takes one of two contents without a word, and one that
    // refuses two owners because they vendored with two versions of cargo.
    let foo = ("foo", "1.0.0", CRATES_IO, "aa");
    let copy = |library, files: &[(&str, &str)]| {
        let own = owner(library, &[foo]);
        vendor(
            &own.vendored[0].join("foo"),
            "foo",
            "1.0.0",
            Some("aa"),
            files,
        );
        own
    };
    let project = || copy(None, &[("src/lib.rs", "x"), ("tests/a.rs", "t")]);
    let own = [project(), copy(Some("Pulse"), &[("src/lib.rs", "x")])];
    lay_out(&pins(&own), &own, &build_folder()).expect("one content");
    let own = [project(), copy(Some("Wave"), &[("src/lib.rs", "y")])];
    assert_eq!(
        refusal(&own),
        format!(
            "{} and {} hold the crate foo 1.0.0 with two contents (specification 48 RU-91)",
            own[0].vendored[0].join("foo").display(),
            own[1].vendored[0].join("foo").display()
        )
    );
}

#[test]
fn later_copies_must_agree_on_files_missing_from_the_first() {
    // RU-91 compares a file wherever it is listed. Catches two different tests accepted
    // because the first copy lists neither.
    let foo = ("foo", "1.0.0", CRATES_IO, "aa");
    let owners = [None, Some("Pulse"), Some("Wave")].map(|library| owner(library, &[foo]));
    let folders = owners.each_ref().map(|own| own.vendored[0].join("foo"));
    vendor(&folders[0], "foo", "1.0.0", Some("aa"), &[]);
    for (folder, text) in [(&folders[1], "one"), (&folders[2], "two")] {
        vendor(folder, "foo", "1.0.0", Some("aa"), &[("tests/a.rs", text)]);
    }
    assert_eq!(
        refusal(&owners),
        format!(
            "{} and {} hold the crate foo 1.0.0 with two contents (specification 48 RU-91)",
            folders[1].display(),
            folders[2].display()
        )
    );
}

#[test]
fn a_file_that_is_not_the_vendored_one_is_named() {
    // The user changed a vendored file, before the first build and after one. Catches a build that compiles it although
    // the image's crate table names the registry's crate, one that goes on with its earlier copy without a word, and
    // one that names the file in the build's folder instead of the user's.
    let own = [owner(None, &[("foo", "1.0.0", CRATES_IO, "aa")])];
    let folder = own[0].vendored[0].join("foo");
    vendor(&folder, "foo", "1.0.0", Some("aa"), &[("src/lib.rs", "x")]);
    let build = build_folder();
    lay_out(&pins(&own), &own, &build).expect("the vendored files");
    std::fs::write(folder.join("src/lib.rs"), "changed").expect("a change");
    let file = format!(
        "{}: it is not the file that was vendored",
        folder.join("src/lib.rs").display()
    );
    for build in [build, build_folder()] {
        let refused = lay_out(&pins(&own), &own, &build)
            .expect_err("a changed file")
            .join("\n");
        assert!(refused.starts_with(&file), "{refused}");
    }
    // A list without files keeps cargo from checking any. Catches a crate laid out without its files, of which cargo
    // says that it does not find it.
    let listing = folder.join(".cargo-checksum.json");
    std::fs::write(&listing, r#"{"files":{},"package":"aa"}"#).expect("the list");
    let expected = format!(
        "{}: it does not list the crate's files: a changed crate belongs into a folder of its own, which `[patch]` \
         names",
        listing.display()
    );
    assert_eq!(refusal(&own), expected);
}

#[test]
fn a_crate_that_was_vendored_anew_is_laid_out_anew() {
    // RU-91. A repository's crate keeps its version from commit to commit; the new one has a file less. Cargo compiles
    // the crate of such a folder anew only when that folder has another name, which the same files keep, and a file
    // that is missing from the build's folder is laid out again. Catches a build that goes on with the code of the
    // earlier commit, one that keeps one of its files beside the new ones, a crate that each build compiles anew, and
    // a folder that an interrupted build left taken for whole.
    let own = [owner(
        None,
        &[("one", "1.0.0", "git+https://example.test/a#c1", "")],
    )];
    let folder = own[0].vendored[0].join("one");
    let build = build_folder();
    let laid = |files: &[(&str, &str)]| {
        vendor(&folder, "one", "1.0.0", None, files);
        lay_out(&pins(&own), &own, &build).expect("it is vendored");
        (self::files(&build), content(&build))
    };
    let (earlier, first) = laid(&[("build.rs", "b"), ("src/lib.rs", "x")]);
    assert_eq!(earlier.len(), 2);
    let new = BTreeMap::from([("0/one-1.0.0/src/lib.rs".to_owned(), "y".to_owned())]);
    let (files, second) = laid(&[("src/lib.rs", "y")]);
    assert_eq!(files, new);
    assert_ne!(second, first);
    let copy = build.join(format!("0/one-1.0.0-{second}/src/lib.rs"));
    std::fs::remove_file(copy).expect("a file goes");
    assert_eq!(laid(&[("src/lib.rs", "y")]), (new, second));
}

#[test]
fn a_listing_reaches_no_file_outside_its_crate() {
    // A project from somewhere else must not write outside the build's folder. Catches a listing whose path leads the
    // copy into another folder of the user's.
    let own = [owner(None, &[("foo", "1.0.0", CRATES_IO, "aa")])];
    let folder = own[0].vendored[0].join("foo");
    vendor(
        &folder,
        "foo",
        "1.0.0",
        Some("aa"),
        &[("src/lib.rs", "x"), ("../../out.rs", "o")],
    );
    let refused = refusal(&own);
    let listing = folder.join(".cargo-checksum.json");
    assert_eq!(
        refused,
        format!("{}: ../../out.rs lies outside the crate", listing.display())
    );
}
