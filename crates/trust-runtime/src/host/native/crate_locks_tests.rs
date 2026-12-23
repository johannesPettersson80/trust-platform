//! Specification 48 RU-10 and RU-92: which crates the joined lock pins, which of them the project's settle, and
//! what is refused. That cargo keeps what a joined lock says is shown by whole builds
//! (`native_library_code`).

use std::path::Path;

use semver::Version;

use super::{check, join, Own, Owner};

const REGISTRY: &str = "registry+https://github.com/rust-lang/crates.io-index";

/// The crate `package` of an owner, in a folder of its own: its manifest, with the lines `manifest` after its
/// package, and its lock with the entries `lock`.
fn owner(library: Option<&str>, package: &str, manifest: &str, lock: &[String]) -> Owner {
    let folder = trust_test_support::unique_temp_path("crate-locks").join(package);
    std::fs::create_dir_all(&folder).expect("the crate's folder");
    let manifest = format!("[package]\nname = \"{package}\"\n{manifest}");
    std::fs::write(folder.join("Cargo.toml"), manifest).expect("the manifest");
    let lock = format!("version = 4\n{}", lock.concat());
    std::fs::write(folder.join("Cargo.lock"), lock).expect("the lock");
    Owner {
        library: library.map(str::to_owned),
        folder,
        package: package.to_owned(),
        vendored: Vec::new(),
    }
}

/// The library `name`, whose crate has the same name in lower case.
fn library(name: &str, lock: &[String]) -> Owner {
    owner(Some(name), &name.to_lowercase(), "", lock)
}

fn project(lock: &[String]) -> Owner {
    owner(None, "rules", "", lock)
}

/// The list of the dependencies `uses` of a lock's entry.
fn list(uses: &[&str]) -> String {
    let uses: Vec<String> = uses.iter().map(|used| format!("\"{used}\"")).collect();
    format!("dependencies = [{}]\n", uses.join(", "))
}

/// The entry of a crate that lies in a folder.
fn local(name: &str, uses: &[&str]) -> String {
    let uses = list(uses);
    format!("\n[[package]]\nname = \"{name}\"\nversion = \"0.1.0\"\n{uses}")
}

/// The entry of a crate of the registry, whose archive has the checksum `checksum`.
fn registry(name: &str, version: &str, checksum: &str, uses: &[&str]) -> String {
    let (package, uses) = (sourced(name, version, REGISTRY), list(uses));
    format!("{package}checksum = \"{checksum}\"\n{uses}")
}

/// The entry of a crate from `source`.
fn sourced(name: &str, version: &str, source: &str) -> String {
    format!("\n[[package]]\nname = \"{name}\"\nversion = \"{version}\"\nsource = \"{source}\"\n")
}

/// The crates that the joined lock of `owners` pins.
fn pinned(owners: &[Owner]) -> Vec<String> {
    let joined = join(owners, &[]).expect("the owners agree");
    joined.pins.keys().map(ToString::to_string).collect()
}

fn refusal(owners: &[Owner]) -> String {
    let refused = join(owners, &[]).expect_err("the owners do not agree");
    refused.join("\n")
}

#[test]
fn each_lock_keeps_its_own_selections() {
    // Cargo treats 0.4 and 1.2 as two crates, so both versions of `foo` stay: the library Pulse locked 0.4.7 and the
    // crate `bar` of the library Wave 1.2.0. Catches a joined lock that says `foo` alone, from which cargo takes the
    // higher version for both.
    let pulse = [
        local("pulse", &["foo"]),
        registry("foo", "0.4.7", "47", &[]),
    ];
    let wave = [
        registry("bar", "1.0.0", "ba", &["foo"]),
        registry("foo", "1.2.0", "12", &[]),
        local("wave", &["bar"]),
    ];
    let joined = join(&[library("Pulse", &pulse), library("Wave", &wave)], &[]);
    let expected = "version = 4\n
[[package]]\nname = \"bar\"\nversion = \"1.0.0\"\nsource = \"REGISTRY\"\nchecksum = \"ba\"
dependencies = [\n \"foo 1.2.0\",\n]\n
[[package]]\nname = \"foo\"\nversion = \"0.4.7\"\nsource = \"REGISTRY\"\nchecksum = \"47\"\n
[[package]]\nname = \"foo\"\nversion = \"1.2.0\"\nsource = \"REGISTRY\"\nchecksum = \"12\"\n
[[package]]\nname = \"pulse\"\nversion = \"0.1.0\"\ndependencies = [\n \"foo 0.4.7\",\n]\n
[[package]]\nname = \"wave\"\nversion = \"0.1.0\"\ndependencies = [\n \"bar\",\n]\n";
    let joined = joined.expect("the libraries agree");
    assert_eq!(joined.text, expected.replace("REGISTRY", REGISTRY));
    let pins: Vec<String> = joined.pins.keys().map(ToString::to_string).collect();
    assert_eq!(pins, ["bar 1.0.0", "foo 0.4.7", "foo 1.2.0"]);
    assert!(joined.settled.is_empty(), "{:?}", joined.settled);
}

#[test]
fn a_version_that_two_libraries_pin_otherwise_is_settled_by_the_project_alone() {
    // 1.2.0 and 1.5.3 are one version for cargo. Without the project's word the build refuses them, naming the crate,
    // both pins and the libraries; with 1.4.0 in the project's lock both libraries get that one, with what the
    // project locked for it, and `old`, which only 1.2.0 needs, is no part of the graph. Catches a build that takes
    // the higher or the first of the two, and one that keeps the crates of a pin that it replaced.
    let pulse = [
        registry("foo", "1.2.0", "12", &["old"]),
        registry("old", "0.1.0", "01", &[]),
        local("pulse", &["foo"]),
    ];
    let wave = [registry("foo", "1.5.3", "15", &[]), local("wave", &["foo"])];
    let libraries = [library("Pulse", &pulse), library("Wave", &wave)];
    assert_eq!(
        refusal(&libraries),
        "the `Cargo.lock` files pin the crate foo at 1.2.0 (the library Pulse) and 1.5.3 (the library Wave), which \
         cargo treats as one version: a dependency of the project's crate on foo settles which one counts \
         (specification 48 RU-92)"
    );
    let rules = [
        registry("foo", "1.4.0", "14", &["new"]),
        registry("new", "2.0.0", "20", &[]),
        local("rules", &["foo"]),
    ];
    let [pulse, wave] = libraries;
    let joined = join(&[project(&rules), pulse, wave], &[]).expect("the project settles it");
    let pins: Vec<String> = joined.pins.keys().map(ToString::to_string).collect();
    assert_eq!(pins, ["foo 1.4.0", "new 2.0.0"]);
    let settled: Vec<&str> = joined.settled.iter().map(String::as_str).collect();
    assert_eq!(
        settled,
        [
            "The project's `Cargo.lock` pins foo 1.4.0, which counts for the library Pulse too, whose own pins foo \
             1.2.0.",
            "The project's `Cargo.lock` pins foo 1.4.0, which counts for the library Wave too, whose own pins foo \
             1.5.3.",
        ]
    );
}

#[test]
fn versions_that_agree_up_to_their_leftmost_number_that_is_not_zero_are_one() {
    // RU-92's examples and the version 0.0.x, whose every number is another version for cargo. Catches a rule that
    // compares the first number alone, and one that takes 0.4 and 0.5 for one.
    for (one, other, agree) in [
        ("1.2.0", "2.0.0", true),
        ("1.2.0", "1.5.3", false),
        ("0.4.1", "0.4.7", false),
        ("0.4.1", "0.5.0", true),
        ("0.0.1", "0.0.2", true),
    ] {
        let of = |name: &str, version| {
            let lock = [
                registry("foo", version, version, &[]),
                local(&name.to_lowercase(), &["foo"]),
            ];
            library(name, &lock)
        };
        let joined = join(&[of("Pulse", one), of("Wave", other)], &[]);
        assert_eq!(joined.is_ok(), agree, "{one} and {other}");
    }
}

#[test]
fn one_version_with_two_checksums_is_refused_whatever_the_project_pins() {
    // RU-91: one of the two is not the crate that the registry gives. Catches a build that lets the project's lock
    // choose between them.
    let of = |package: &str, checksum| {
        [
            registry("foo", "1.2.0", checksum, &[]),
            local(package, &["foo"]),
        ]
    };
    let rules = project(&of("rules", "aa"));
    assert_eq!(
        refusal(&[rules, library("Pulse", &of("pulse", "bb"))]),
        "the `Cargo.lock` files pin the crate foo 1.2.0 with the checksums aa (the project) and bb (the library \
         Pulse): one of them is not the registry's crate (specification 48 RU-91)"
    );
}

#[test]
fn a_checksum_that_two_libraries_do_not_agree_about_is_refused_beside_another_pin_of_the_projects()
{
    // RU-92: two pins of one version with two checksums are refused whatever the project pins. Its 1.4.0 replaces both
    // libraries' 1.2.0, one of which is not the registry's. Catches a build that no longer sees the two that it
    // replaced.
    let library = |name: &str, checksum: &str| {
        let package = name.to_lowercase();
        let lock = [
            registry("gain", "1.2.0", checksum, &[]),
            local(&package, &["gain"]),
        ];
        library(name, &lock)
    };
    let own = [
        registry("gain", "1.4.0", "14", &[]),
        local("rules", &["gain"]),
    ];
    let owners = [project(&own), library("Pulse", "aa"), library("Wave", "bb")];
    assert_eq!(
        refusal(&owners),
        "the `Cargo.lock` files pin the crate gain 1.2.0 with the checksums aa (the library Pulse) and bb (the library \
         Wave): one of them is not the registry's crate (specification 48 RU-91)"
    );
}

#[test]
fn one_crate_built_with_two_versions_of_another_is_settled_by_the_project_alone() {
    // RU-92: each lock's selections are kept. `bridge` takes any `gain`, so one library locked 1.0.0 for it and the
    // other 2.0.0, and cargo would choose one of them for both. Without the project's word the build refuses it;
    // the project's lock, which gives `bridge` 1.0.0, counts for both. A lock that gives it both, through two of its
    // dependencies, agrees with either. Catches a library that is built with another crate than its author's.
    let library = |name: &str, gains: &[&str]| {
        let package = name.to_lowercase();
        let uses: Vec<String> = gains.iter().map(|gain| format!("gain {gain}")).collect();
        let uses: Vec<&str> = uses.iter().map(String::as_str).collect();
        let mut lock = vec![
            registry("bridge", "1.0.0", "b0", &uses),
            local(&package, &["bridge"]),
        ];
        lock.extend(gains.iter().map(|gain| registry("gain", gain, gain, &[])));
        library(name, &lock)
    };
    let (pulse, wave) = (library("Pulse", &["1.0.0"]), library("Wave", &["2.0.0"]));
    assert_eq!(
        refusal(&[pulse.clone(), wave.clone()]),
        "the `Cargo.lock` files give the crate bridge 1.0.0 the crate gain at 1.0.0 (the library Pulse) and 2.0.0 (the \
         library Wave): a dependency of the project's crate on bridge settles which one counts (specification 48 \
         RU-92)"
    );
    let own = [
        registry("bridge", "1.0.0", "b0", &["gain"]),
        registry("gain", "1.0.0", "1.0.0", &[]),
        local("rules", &["bridge"]),
    ];
    let joined = join(&[project(&own), pulse.clone(), wave], &[]).expect("the project settles it");
    let pins: Vec<String> = joined.pins.keys().map(ToString::to_string).collect();
    assert_eq!(pins, ["bridge 1.0.0", "gain 1.0.0"]);
    let settled: Vec<&str> = joined.settled.iter().map(String::as_str).collect();
    assert_eq!(
        settled,
        ["The project's `Cargo.lock` gives bridge 1.0.0 the crate gain 1.0.0, which counts for the library Wave too, \
          whose own gives it 2.0.0."]
    );
    let both = library("Wave", &["1.0.0", "2.0.0"]);
    assert_eq!(
        pinned(&[pulse, both]),
        ["bridge 1.0.0", "gain 1.0.0", "gain 2.0.0"]
    );
}

#[test]
fn a_version_that_tests_alone_use_settles_nothing() {
    // RU-92 leaves development dependencies out. The project is built with gain 1.x and tested against 2.x, by another
    // name; the library is built with 2.1.0. Catches a build that gives the library the version of the project's
    // tests, and one that leaves out what the project is built with because its tests use it too.
    let manifest = "[dependencies]\ngain = \"1.0\"\n[dev-dependencies]\n\
                    next = { package = \"gain\", version = \"2\" }\n";
    let own = [
        registry("gain", "1.4.0", "14", &[]),
        registry("gain", "2.4.0", "24", &[]),
        local("rules", &["gain 1.4.0", "gain 2.4.0"]),
    ];
    let own = owner(None, "rules", manifest, &own);
    let pulse = [
        registry("gain", "2.1.0", "21", &[]),
        local("pulse", &["gain"]),
    ];
    assert_eq!(
        pinned(&[own, library("Pulse", &pulse)]),
        ["gain 1.4.0", "gain 2.1.0"]
    );
}

#[test]
fn a_patched_test_dependency_cannot_replace_a_library_pin() {
    // RU-92 leaves out diagnostics and its gain 2.4 even though the lock gives it a local source.
    let manifest = "[dev-dependencies]\ndiagnostics = '1'\n\
                    [patch.crates-io]\ndiagnostics = { path = 'diagnostics' }\n";
    let lock = [
        local("rules", &["diagnostics"]),
        "\n[[package]]\nname = 'diagnostics'\nversion = '1.0.0'\ndependencies = ['gain']\n"
            .to_owned(),
        registry("gain", "2.4.0", "24", &[]),
    ];
    let rules = owner(None, "rules", manifest, &lock);
    let pulse = library(
        "Pulse",
        &[
            local("pulse", &["gain"]),
            registry("gain", "2.1.0", "21", &[]),
        ],
    );
    assert_eq!(pinned(&[rules, pulse]), ["gain 2.1.0"]);
}

#[test]
fn a_path_or_inherited_dependency_does_not_promote_a_test_pin() {
    // RU-92 leaves the project's test-only gain 2.4 out. Catches a path or an inherited
    // dependency matching every source and version, replacing the library's gain 2.1.
    let pins = [
        "\n[[package]]\nname = 'gain'\nversion = '1.0.0'\n".to_owned(),
        registry("gain", "2.4.0", "24", &[]),
        local("rules", &["gain 1.0.0", "gain 2.4.0"]),
    ];
    let pulse = library(
        "Pulse",
        &[
            registry("gain", "2.1.0", "21", &[]),
            local("pulse", &["gain"]),
        ],
    );
    let tests = "[dev-dependencies]\nnext = { package = 'gain', version = '2' }\n";
    let direct = format!("[dependencies]\ngain = {{ path = 'gain' }}\n{tests}");
    let own = owner(None, "rules", &direct, &pins);
    assert_eq!(pinned(&[own, pulse.clone()]), ["gain 2.1.0"]);

    // At the same version the unqualified reference is the path crate, which alone uses relay.
    let same = [
        registry("gain", "2.4.0", "24", &[]),
        "\n[[package]]\nname = 'gain'\nversion = '2.4.0'\ndependencies = ['relay']\n".to_owned(),
        registry("relay", "1.0.0", "10", &[]),
        local(
            "rules",
            &["gain 2.4.0", &format!("gain 2.4.0 ({REGISTRY})")],
        ),
    ];
    let own = owner(None, "rules", &direct, &same);
    assert_eq!(pinned(&[own, pulse.clone()]), ["gain 2.1.0", "relay 1.0.0"]);

    let inherited = format!("[dependencies]\ngain.workspace = true\n{tests}");
    let member = owner(None, "rules", &inherited, &[]);
    let workspace = member.folder.parent().expect("the workspace");
    std::fs::write(
        workspace.join("Cargo.toml"),
        "[workspace]\nmembers = ['rules']\n[workspace.dependencies]\ngain = { path = 'gain' }\n",
    )
    .expect("the workspace manifest");
    std::fs::write(workspace.join("Cargo.lock"), pins.concat()).expect("the workspace lock");
    assert_eq!(pinned(&[member.clone(), pulse.clone()]), ["gain 2.1.0"]);

    // The inherited requirement counts too when both versions come from the registry.
    std::fs::write(
        workspace.join("Cargo.toml"),
        "[workspace]\nmembers = ['rules']\n[workspace.dependencies]\ngain = '1'\n",
    )
    .expect("the inherited version");
    let pins = [
        registry("gain", "1.0.0", "10", &[]),
        pins[1].clone(),
        pins[2].clone(),
    ];
    std::fs::write(workspace.join("Cargo.lock"), pins.concat()).expect("the workspace lock");
    assert_eq!(pinned(&[member, pulse]), ["gain 1.0.0", "gain 2.1.0"]);
}

#[test]
fn a_relative_crate_finds_the_lock_above_the_current_folder() {
    // RU-10 gives this crate the workspace lock even when the lookup starts at dot.
    let runtime = Path::new(env!("CARGO_MANIFEST_DIR"));
    let workspace = runtime
        .parent()
        .and_then(Path::parent)
        .expect("the workspace");
    assert_eq!(super::lock_of(Path::new(".")), workspace.join("Cargo.lock"));
}

#[test]
fn only_a_workspace_member_takes_the_workspaces_lock() {
    // RU-10 gives every member the workspace lock. Catches a stale member lock taking precedence
    // and a crate outside the workspace taking its pins merely because it lies below it.
    let lock = [
        registry("gain", "1.4.0", "14", &[]),
        local("rules", &["gain"]),
    ];
    let member = owner(None, "rules", "", &[]);
    let workspace = member.folder.parent().expect("a folder above");
    std::fs::write(
        workspace.join("Cargo.toml"),
        "[workspace]\nmembers = [\"rules\"]\n",
    )
    .expect("the workspace");
    let text = format!("version = 4\n{}", lock.concat());
    std::fs::write(workspace.join("Cargo.lock"), &text).expect("its lock");
    assert_eq!(pinned(std::slice::from_ref(&member)), ["gain 1.4.0"]);
    std::fs::remove_file(member.folder.join("Cargo.lock")).expect("the crate's own lock");
    assert_eq!(pinned(std::slice::from_ref(&member)), ["gain 1.4.0"]);
    let library = Owner {
        library: Some("Rules".to_owned()),
        ..member.clone()
    };
    assert_eq!(pinned(&[library]), ["gain 1.4.0"]);
    // Only the path dependency makes the crate a member, even before Cargo writes the lock.
    let names = |members: &str| {
        let manifest = format!("[workspace]\n{members}\n");
        std::fs::write(workspace.join("Cargo.toml"), manifest).expect("another workspace");
    };
    names("members = ['other']");
    let other = workspace.join("other");
    std::fs::create_dir(&other).expect("the other member");
    let manifest = other.join("Cargo.toml");
    std::fs::write(&manifest, "[package]\nname = 'rules'\n").expect("the namesake");
    assert!(pinned(std::slice::from_ref(&member)).is_empty());
    std::fs::write(
        &manifest,
        "[package]\nname = 'other'\n[dependencies]\nrules = { path = '../rules' }\n",
    )
    .expect("a path dependency");
    assert_eq!(pinned(std::slice::from_ref(&member)), ["gain 1.4.0"]);
    names("members = ['oth*']");
    assert_eq!(pinned(std::slice::from_ref(&member)), ["gain 1.4.0"]);
    std::fs::remove_file(workspace.join("Cargo.lock")).expect("remove the old lock");
    names(
        "[package]\nname = 'top'\n[dependencies]\nother.workspace = true\n\
           [workspace.dependencies]\nother = { path = 'other' }",
    );
    assert_eq!(super::lock_of(&member.folder), workspace.join("Cargo.lock"));
    std::fs::write(workspace.join("Cargo.lock"), text).expect("restore the workspace lock");
    names("members = ['*']\nexclude = ['rules']");
    assert_eq!(
        super::lock_of(&member.folder),
        member.folder.join("Cargo.lock")
    );
    assert!(pinned(std::slice::from_ref(&member)).is_empty());
    std::fs::write(manifest, "[package]\nname = 'other'\n").expect("no path dependency");
    let others = [
        registry("gain", "1.4.0", "14", &[]),
        local("other", &["gain"]),
    ];
    let text = format!("version = 4\n{}", others.concat());
    std::fs::write(workspace.join("Cargo.lock"), text).expect("a lock without the crate");
    names("members = ['other']");
    assert!(pinned(std::slice::from_ref(&member)).is_empty());
    let lock = [
        registry("gain", "2.0.0", "20", &[]),
        local("rules", &["gain"]),
    ];
    std::fs::write(member.folder.join("Cargo.lock"), lock.concat()).expect("its own lock");
    assert_eq!(pinned(&[member]), ["gain 2.0.0"]);
}

#[test]
fn two_crates_in_folders_with_one_name_keep_their_versions() {
    // A crate may be built from two of one name, each in a folder of its own and with crates of its own. Catches a build
    // that takes the one's manifest for both, and so loses what the other is built from.
    let helper = |version: &str, uses: &str| {
        format!("\n[[package]]\nname = \"helper\"\nversion = \"{version}\"\ndependencies = [\"{uses}\"]\n")
    };
    let lock = [
        helper("1.0.0", "one"),
        helper("2.0.0", "two"),
        registry("one", "1.1.0", "11", &[]),
        registry("two", "2.2.0", "22", &[]),
        local("rules", &["helper 1.0.0", "helper 2.0.0"]),
    ];
    let manifest = "[dependencies]\nold = { package = \"helper\", path = \"old\" }\n\
                    new = { package = \"helper\", path = \"new\" }\n";
    let own = owner(None, "rules", manifest, &lock);
    for (folder, version) in [("old", "1.0.0"), ("new", "2.0.0")] {
        let folder = own.folder.join(folder);
        std::fs::create_dir_all(&folder).expect("the helper's folder");
        let manifest = format!("[package]\nname = \"helper\"\nversion = \"{version}\"\n");
        std::fs::write(folder.join("Cargo.toml"), manifest).expect("its manifest");
    }
    let joined = join(&[own], &[]).expect("one owner agrees with itself");
    let pins: Vec<String> = joined.pins.keys().map(ToString::to_string).collect();
    assert_eq!(pins, ["one 1.1.0", "two 2.2.0"]);
    for (version, uses) in [("1.0.0", "one"), ("2.0.0", "two")] {
        assert!(
            joined.text.contains(&format!(
                "name = \"helper\"\nversion = \"{version}\"\ndependencies = [\n \"{uses}\",\n]"
            )),
            "{}",
            joined.text
        );
    }
}

#[test]
fn the_checksums_of_the_oldest_format_are_read() {
    // Cargo still reads a lock that keeps its checksums apart from its packages. Catches a project of that age that the
    // build refuses for checksums which its lock holds.
    let own = [
        sourced("gain", "1.4.0", REGISTRY),
        local("rules", &["gain"]),
        format!("\n[metadata]\n\"checksum gain 1.4.0 ({REGISTRY})\" = \"14\"\n"),
    ];
    let joined = join(&[project(&own)], &[]).expect("the lock reads");
    let contents: Vec<&str> = joined.pins.keys().map(|pin| pin.content.as_str()).collect();
    assert_eq!(contents, ["14"]);
}

#[test]
fn the_crates_of_one_repository_come_from_one_commit() {
    // RU-92: the libraries take two crates of one repository at one tag from two commits. GitHub's address is the same
    // with `.git`, a `/` and capitals. The project settles it when its lock has each crate that the graph takes from
    // the repository. Catches a build that compares the commits of one crate alone, one that takes two spellings for
    // two repositories, and one that lets the project choose a commit for which it has not every crate.
    let of = |library: Option<&str>, package: &str, crates: &[&str], source: &str| {
        let mut lock: Vec<String> = crates
            .iter()
            .map(|name| sourced(name, "1.0.0", &format!("git+https://{source}")))
            .collect();
        lock.push(local(package, crates));
        owner(library, package, "", &lock)
    };
    let pulse = || {
        of(
            Some("Pulse"),
            "pulse",
            &["one"],
            "GitHub.com/A/B.git?tag=v1#c1",
        )
    };
    let wave = |source: &str| of(Some("Wave"), "wave", &["two"], source);
    assert_eq!(
        refusal(&[pulse(), wave("github.com/a/b/?tag=v1#c2")]),
        "the `Cargo.lock` files pin the crates of https://github.com/a/b?tag=v1 at the commits c1 (the library \
         Pulse) and c2 (the library Wave): dependencies of the project's crate on those crates settle which one \
         counts (specification 48 RU-92)"
    );
    // One commit, another tag, another repository.
    for source in ["a/b?tag=v1#c1", "a/b?tag=v2#c2", "a/c?tag=v1#c2"] {
        let wave = wave(&format!("github.com/{source}"));
        assert_eq!(pinned(&[pulse(), wave]).len(), 2, "{source}");
    }
    let rules = |crates: &[&str]| of(None, "rules", crates, "github.com/a/b?tag=v1#c3");
    let wave = || wave("github.com/a/b?tag=v1#c2");
    assert_eq!(
        pinned(&[rules(&["one", "two"]), pulse(), wave()]),
        [
            "one 1.0.0 of https://github.com/a/b at the commit c3",
            "two 1.0.0 of https://github.com/a/b at the commit c3",
        ]
    );
    let missing = refusal(&[rules(&["one"]), pulse(), wave()]);
    assert!(
        missing.contains("at the commits c2 (the library Wave) and c3 (the project)"),
        "{missing}"
    );
}

#[test]
fn two_crates_that_the_image_cannot_tell_apart_are_refused() {
    // Specification 44 §5.12: the image's table names a crate by its name, its version and the kind of its source.
    // The libraries bring two crates `foo` 1.0.0, each from a registry of its own. Catches an image that names one of
    // them alone, which an audit then looks up. A crate of a repository beside one of a registry is another kind.
    let house = "sparse+https://example.test/index/";
    let other = |source: &str| sourced("foo", "1.0.0", source);
    let pulse = library(
        "Pulse",
        &[
            local("pulse", &["foo"]),
            registry("foo", "1.0.0", "aa", &[]),
        ],
    );
    let wave = |foo: String| library("Wave", &[local("wave", &["foo"]), foo]);
    let foo = other(house) + "checksum = \"bb\"\n";
    assert_eq!(
        refusal(&[pulse.clone(), wave(foo)]),
        "2 crates are named foo 1.0.0, one from https://github.com/rust-lang/crates.io-index (the library \
         Pulse) and one from sparse+https://example.test/index/ (the library Wave): a program image cannot tell \
         them apart, so only one of them can be built in (specification 48 RU-92)"
    );
    let commit = "0123456789012345678901234567890123456789";
    let foo = other(&format!("git+https://example.test/foo#{commit}"));
    assert_eq!(
        pinned(&[pulse, wave(foo)]),
        [
            "foo 1.0.0".to_owned(),
            format!("foo 1.0.0 of https://example.test/foo at the commit {commit}"),
        ]
    );
}

#[test]
fn two_crates_in_folders_with_one_name_and_version_are_refused() {
    // The crates of two libraries are both named `native` 0.1.0, as `cargo init` names the crate in a folder of that
    // name. Cargo tells crates in folders apart by name and version alone. Catches a joined lock with one entry for
    // both, for which cargo complains about a crate that neither library names. A folder that both libraries build from
    // is one crate, however each names it.
    let native = |library: &str| owner(Some(library), "native", "", &[local("native", &[])]);
    let (pulse, wave) = (native("Pulse"), native("Wave"));
    let refused = refusal(&[pulse.clone(), wave.clone()]);
    let first = "2 crates are named native 0.1.0, one in ";
    assert!(refused.starts_with(first), "{refused}");
    for (library, name) in [(&pulse, "Pulse"), (&wave, "Wave")] {
        let whose = format!("in {} (the library {name})", library.folder.display());
        assert!(refused.contains(&whose), "{refused}");
    }

    let shared = pulse.folder.with_file_name("shared");
    std::fs::create_dir_all(&shared).expect("the shared folder");
    let manifest = "[package]\nname = \"shared\"\n";
    std::fs::write(shared.join("Cargo.toml"), manifest).expect("the shared manifest");
    let of = |library: &str, shared: &Path| {
        let manifest = format!("[dependencies]\nshared = {{ path = {shared:?} }}\n");
        let package = library.to_lowercase();
        let lock = [local(&package, &["shared"]), local("shared", &[])];
        owner(Some(library), &package, &manifest, &lock)
    };
    let libraries = [of("Pulse", &shared), of("Wave", &shared.join("../shared"))];
    join(&libraries, &[]).expect("one shared crate");

    // They are two crates also when their locks select other versions of a third one, about which they need not
    // agree. Catches a message that sends the user to a pin when a name is wrong.
    let using = |library: &str, version, checksum| {
        let gain = registry("gain", version, checksum, &[]);
        let lock = [local("native", &["gain"]), gain];
        owner(Some(library), "native", "", &lock)
    };
    let refused = refusal(&[using("Pulse", "0.4.7", "47"), using("Wave", "1.2.0", "12")]);
    assert!(refused.starts_with(first), "{refused}");
}

#[test]
fn a_branch_is_written_as_cargo_writes_it() {
    // Cargo writes the `/` of a branch as `%2F` and, up to its third format, as it is. Catches one branch taken for
    // two, and a lock that cargo reads as another branch.
    let of = |name: &str, branch: &str| {
        let source = format!("git+https://example.test/a?branch={branch}#c1");
        let lock = [
            sourced("one", "1.0.0", &source),
            local(&name.to_lowercase(), &["one"]),
        ];
        library(name, &lock)
    };
    let joined = join(&[of("Pulse", "new/x"), of("Wave", "new%2Fx")], &[]);
    let joined = joined.expect("one branch");
    assert_eq!(joined.pins.len(), 1);
    let source = "source = \"git+https://example.test/a?branch=new%2Fx#c1\"\n";
    assert!(joined.text.contains(source), "{}", joined.text);
}

#[test]
fn what_only_tests_use_is_no_part_of_the_graph() {
    // RU-92: development dependencies are left out, those of the crate and of the crates in folders that it is built
    // from, in every target's section, under the name of their package; a crate that the code uses too stays. Catches a
    // disagreement about a crate that no program holds.
    let manifest = "[dependencies]\nhelp = { path = \"help\" }\nboth = \"1\"\n\
        [dev-dependencies]\nboth = \"1\"\ncheck = { version = \"1\", package = \"probe\" }\n\
        [target.'cfg(unix)'.dev-dependencies]\nshell = \"1\"\n";
    let lock = [
        registry("bench", "1.0.0", "be", &[]),
        registry("both", "1.0.0", "bo", &[]),
        local("help", &["bench"]),
        registry("probe", "1.0.0", "pr", &[]),
        local("pulse", &["both", "help", "probe", "shell"]),
        registry("shell", "1.0.0", "sh", &[]),
    ];
    let pulse = owner(Some("Pulse"), "pulse", manifest, &lock);
    let help = pulse.folder.join("help");
    std::fs::create_dir_all(&help).expect("the helper's folder");
    let manifest = "[package]\nname = \"help\"\n[dev-dependencies]\nbench = \"1\"\n";
    std::fs::write(help.join("Cargo.toml"), manifest).expect("the helper's manifest");
    assert_eq!(pinned(&[pulse]), ["both 1.0.0"]);
}

#[test]
fn a_crate_in_a_folder_has_the_version_of_its_manifest() {
    // The author of Pulse raised its version after the lock was written, and no crate in it has changed. Cargo knows a
    // crate again by name and version. Catches a library that is resolved anew, to the highest versions there are,
    // because its number in the lock is the former one.
    let lock = [
        registry("foo", "0.4.7", "47", &[]),
        local("pulse", &["foo"]),
    ];
    let pulse = owner(Some("Pulse"), "pulse", "version = \"0.2.0\"\n", &lock);
    let joined = join(&[pulse], &[]).expect("one library").text;
    let own = "name = \"pulse\"\nversion = \"0.2.0\"\ndependencies = [\n \"foo\",\n]\n";
    assert!(joined.ends_with(own), "{joined}");
}

#[test]
fn the_toolchains_crates_are_left_out() {
    // RU-91: the SDK's crates in every version, and a crate that the SDK is built from in the versions that cargo
    // treats as the toolchain's: 0.2.20 of `libm` beside the toolchain's 0.2.16, not 0.1.4. The toolchain's stand in
    // the lock as cargo writes a crate in a folder, so a crate that needs `libm` 0.1.4 names it with its version.
    // A crate `libm` of a private registry is another crate, whatever its version. Catches a program that is
    // compiled with a library's copy of the SDK's crates, a refusal of a crate that needs another `libm`, a private
    // crate that is dropped for its name, and a lock without the toolchain's crates, whose other pins cargo passes
    // over.
    let lock = [
        registry("libm", "0.1.4", "14", &[]),
        registry("libm", "0.2.20", "20", &[]),
        local("pulse", &["libm 0.1.4", "libm 0.2.20", "trust-plc"]),
        registry("trust-plc", "0.40.0", "40", &["libm 0.2.20"]),
    ];
    let own = |name: &str, (major, minor, patch), every| Own {
        name: name.to_owned(),
        version: Version::new(major, minor, patch),
        every,
    };
    let bundle = [
        own("libm", (0, 2, 16), false),
        own("trust-plc", (0, 48, 0), true),
    ];
    let joined = join(&[library("Pulse", &lock)], &bundle).expect("one library");
    let pins: Vec<String> = joined.pins.keys().map(ToString::to_string).collect();
    assert_eq!(pins, ["libm 0.1.4"]);
    let expected = format!(
        "version = 4\n\
         \n[[package]]\nname = \"libm\"\nversion = \"0.2.16\"\n\
         \n[[package]]\nname = \"trust-plc\"\nversion = \"0.48.0\"\n\
         {}checksum = \"14\"\n\
         \n[[package]]\nname = \"pulse\"\nversion = \"0.1.0\"\ndependencies = [\n \"libm 0.1.4\",\n]\n",
        sourced("libm", "0.1.4", REGISTRY)
    );
    assert_eq!(joined.text, expected);

    let private = sourced("libm", "0.2.16", "sparse+https://example.test/index/");
    let lock = [local("pulse", &["libm"]), private + "checksum = \"16\"\n"];
    let joined = join(&[library("Pulse", &lock)], &bundle).expect("one library");
    let pins: Vec<String> = joined.pins.keys().map(ToString::to_string).collect();
    assert_eq!(pins, ["libm 0.2.16"]);
}

#[test]
fn a_dependency_is_told_from_the_others_of_its_name() {
    // The lock names a dependency with its source where its name and version fit two crates, as cargo writes it: without
    // a git source's commit. Catches a lock from which cargo takes the registry's crate for the repository's.
    let source = "git+https://example.test/a?rev=c1";
    let lock = [
        sourced("one", "1.0.0", &format!("{source}#c1")),
        registry("one", "1.0.0", "11", &[]),
        local("pulse", &[&format!("one 1.0.0 ({source})"), "two"]),
        registry("two", "1.0.0", "22", &[&format!("one 1.0.0 ({REGISTRY})")]),
    ];
    let joined = join(&[library("Pulse", &lock)], &[]).expect("one library");
    let of_pulse = format!("dependencies = [\n \"one 1.0.0 ({source})\",\n \"two\",\n]\n");
    let of_two = format!("dependencies = [\n \"one 1.0.0 ({REGISTRY})\",\n]\n");
    assert!(joined.text.contains(&of_pulse), "{}", joined.text);
    assert!(joined.text.contains(&of_two), "{}", joined.text);
}

#[test]
fn a_lock_that_does_not_read_is_named() {
    // Catches a lock whose crates the build leaves out without a word: of a newer format, without a checksum (RU-10),
    // from a source that the image's table has no number for, and one that is no lock.
    for (lock, why) in [
        (
            "version = 5\n".to_owned(),
            "it has the format 5, and the toolchain's cargo reads up to 4",
        ),
        (
            sourced("foo", "1.2.0", REGISTRY),
            "it pins no checksum or commit for foo 1.2.0 (specification 48 RU-10)",
        ),
        (
            sourced("foo", "1.2.0", "dir+file:///a"),
            "foo 1.2.0 comes from an unknown source: dir+file:///a",
        ),
        (
            "\n[[package]]\nname = \"foo\"\nversion = \"new\"\n".to_owned(),
            "the version of foo new: ",
        ),
        ("version = ".to_owned(), "TOML parse error"),
    ] {
        let pulse = library("Pulse", &[]);
        let file = pulse.folder.join("Cargo.lock");
        std::fs::write(&file, lock).expect("the lock");
        let refused = refusal(&[pulse]);
        assert!(
            refused.starts_with(&format!("{}: {why}", file.display())),
            "{refused}"
        );
    }
    let without = library("Pulse", &[]);
    std::fs::remove_file(without.folder.join("Cargo.lock")).expect("the lock goes");
    assert_eq!(pinned(&[without]), [""; 0]);
}

#[test]
fn a_crate_gets_no_other_one_than_its_lock_gives_it() {
    // RU-10 and RU-92: the build resolves no version on its own. Pulse locks foo 1.2.0 and Wave foo 0.4.7; cargo adds
    // the generated crate, which uses both libraries' crates. Catches a stale `Cargo.lock` beside a manifest that asks
    // for more, for which cargo takes another version, another archive, or the version that the other library locks.
    let foo = |version: &str, checksum: &str| registry("foo", version, checksum, &[]);
    let pulse = library("Pulse", &[foo("1.2.0", "12"), local("pulse", &["foo"])]);
    let wave = library("Wave", &[foo("0.4.7", "47"), local("wave", &["foo"])]);
    let joined = join(&[pulse, wave], &[])
        .expect("cargo treats them as two")
        .text;
    let completed = |used: &str, other: String| {
        let crates = [
            local("trust_module", &["pulse", "wave"]),
            local("pulse", &[used]),
            local("wave", &["foo 0.4.7"]),
            foo("0.4.7", "47"),
            other,
        ];
        check(&crates.concat(), &joined).map_err(|errors| errors.join("\n"))
    };
    let refused = |version: &str| {
        Err(format!(
            "the crate pulse 0.1.0 asks for foo {version}, which no `Cargo.lock` gives it: `cargo vendor` in the \
             folder of the crate whose lock is out of date writes that one anew (specification 48 RU-92)"
        ))
    };
    assert_eq!(completed("foo 1.2.0", foo("1.2.0", "12")), Ok(()));
    assert_eq!(completed("foo 1.2.1", foo("1.2.1", "12")), refused("1.2.1"));
    assert_eq!(completed("foo 1.2.0", foo("1.2.0", "13")), refused("1.2.0"));
    assert_eq!(completed("foo 0.4.7", String::new()), refused("0.4.7"));
}
