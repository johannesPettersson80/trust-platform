//! Where a build of a project with Rust POUs takes its crates from, and what it looks for in their files
//! (specification 48 RU-10, RU-20, RU-43 and RU-75): a crate that `cargo vendor` put into the project is
//! built in, no cargo configuration from outside the project plays a part, and `unsafe` code is refused
//! wherever a crate takes it from. What a configuration gives the build and what counts as `unsafe` code
//! are the unit tests of `cargo_config` and `unsafe_code`.
//!
//! The tests need the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`. A toolchain without
//! cargo and the SDK's sources refuses the build with that reason.

mod rust_pous_support;

use rust_pous_support::{build_error, built, custom_project, manifest};
use trust_runtime::bundle_builder::check_program;
use trust_runtime::native::{load, NoHooks, Toolchain};
use trust_runtime::value::{Duration, Value};

/// A project's crate whose function gives what the crate `gain` gives for its input.
const CRATE: &str = "#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use trust_plc::prelude::*;

/// The number after `a`.
#[trust_function(name = \"NEXT_OF\")]
#[budget(\"1us\")]
pub fn next_of(_cx: &mut Cx, a: i16) -> Result<i16, Fault> {
    Ok(gain::next(a))
}
";

/// The crate `gain`: the number after `x`, by the rules of the profile that it is compiled with.
const GAIN: &str = "#![no_std]\npub fn next(x: i16) -> i16 {\n    x + 1\n}\n";

const PROGRAM: &str = "PROGRAM Line
VAR
    after : INT;
END_VAR
after := NEXT_OF(INT#32767);
END_PROGRAM

CONFIGURATION Probe
RESOURCE Probe ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM Main WITH Fast : Line;
END_RESOURCE
END_CONFIGURATION
";

/// The manifest of the crate `name` of the edition `edition`.
fn package(name: &str, edition: &str) -> String {
    format!("[package]\nname = \"{name}\"\nversion = \"1.0.0\"\nedition = \"{edition}\"\n")
}

#[test]
fn a_vendored_crate_is_built_in_and_no_setting_from_outside_the_project_counts() {
    // RU-10 and RU-75. The project's crate depends on `gain` of the registry, which `cargo vendor`, run in
    // `rust/`, put into `rust/vendor`; the configuration holds the lines that it prints, where it says to
    // write them. Beside them stand a profile of the user's own cargo and a patch with which that cargo finds
    // the SDK, whose folder is gone since the last release; and in the folder above the project stands a
    // configuration that does not read, as a user's home may hold one. `cargo vendor` also put the newest
    // `unicode-ident` there, which the SDK's macros are built from, and the project's lock pins it. Plain `+`
    // wraps (RU-15): the number after 32767 is -32768. Catches a build that looks for the vendored crate from
    // its own folder, one that stops at a configuration outside the project, one whose arithmetic a profile
    // changes, one that looks for the SDK where the project's patch says (RU-12), and one that takes the newer
    // `unicode-ident` for a copy of the toolchain's.
    let home = trust_test_support::unique_temp_path("rust-sources-home");
    std::fs::create_dir_all(home.join(".cargo")).expect("the folder above the project");
    std::fs::write(home.join(".cargo/config.toml"), "no configuration").expect("its configuration");
    let checksum = "0123456789abcdef".repeat(4);
    let listed = format!("{{\"files\":{{}},\"package\":\"{checksum}\"}}");
    let pinned = [("gain", "1.0.0"), ("unicode-ident", "1.0.999")].map(|(name, version)| {
        format!(
            "\n[[package]]\nname = \"{name}\"\nversion = \"{version}\"\n\
             source = \"registry+https://github.com/rust-lang/crates.io-index\"\n\
             checksum = \"{checksum}\"\n"
        )
    });
    let project = custom_project(
        "rust-sources-vendored",
        &[
            ("Cargo.toml", &manifest("gain = \"1\"\n")),
            ("Cargo.lock", &format!("version = 4\n{}", pinned.concat())),
            ("src/lib.rs", CRATE),
            (
                ".cargo/config.toml",
                "[source.crates-io]\nreplace-with = \"vendored-sources\"\n\n\
                 [source.vendored-sources]\ndirectory = \"vendor\"\n\n\
                 [patch.crates-io]\ntrust-plc = { path = \"../../older/trust-plc\" }\n\n\
                 [profile.release]\noverflow-checks = true\n",
            ),
            ("vendor/gain/Cargo.toml", &package("gain", "2024")),
            ("vendor/gain/src/lib.rs", GAIN),
            ("vendor/gain/.cargo-checksum.json", &listed),
            (
                "vendor/unicode-ident/Cargo.toml",
                &package("unicode-ident", "2021").replace("1.0.0", "1.0.999"),
            ),
            ("vendor/unicode-ident/src/lib.rs", "#![no_std]\n"),
            ("vendor/unicode-ident/.cargo-checksum.json", &listed),
        ],
        PROGRAM,
    );
    let root = home.join("project");
    std::fs::rename(&project, &root).expect("the project moves below the folder");
    let Some((built, device)) = built(&root) else {
        return;
    };
    let mut program = load(&built.image, &device).expect("the image loads");
    program.cold_start(Duration::ZERO).expect("the cold start");
    // The task is due at its start (specification 10 §4.3).
    program
        .scan(Duration::ZERO, &mut NoHooks)
        .expect("the scan runs");
    assert_eq!(program.value("MAIN.AFTER"), Some(Value::Int(-32768)));
    let lock = std::fs::read_to_string(root.join("build/native/Cargo.lock")).expect("its lock");
    assert!(lock.contains(&pinned[1]), "{lock}");
}

#[test]
fn a_crate_that_the_project_does_not_hold_is_named_with_what_to_run() {
    // RU-10: the build downloads nothing. Catches cargo's own advice, which is to leave out `--offline`,
    // an option that no truST command has.
    let root = custom_project(
        "rust-sources-missing",
        &[
            ("Cargo.toml", &manifest("gain = \"1\"\n")),
            ("src/lib.rs", CRATE),
        ],
        PROGRAM,
    );
    let (error, toolchain) = build_error(&root);
    if toolchain.cargo.is_none() || toolchain.sdk.is_none() {
        assert!(error.contains("no cargo and SDK sources"), "{error}");
        return;
    }
    assert!(
        error.contains("no matching package named `gain` found"),
        "{error}"
    );
    assert!(error.contains("run `cargo vendor` in `rust/`"), "{error}");
    assert!(!error.contains("--offline"), "{error}");
}

#[test]
fn a_copy_of_a_crate_that_the_sdk_is_built_from_is_refused() {
    // RU-12: the project's configuration names a crate `ryu` of the toolchain's version in cargo's list
    // `paths`, which wins over the build's own patches. Catches a program whose SDK is built with that copy,
    // which the build checks as little as the SDK's own crates.
    let toolchain = Toolchain::find().expect("the toolchain of specification 44 §4.6");
    let vendored = toolchain
        .vendor
        .as_ref()
        .map(|vendor| vendor.join("ryu/Cargo.toml"));
    let Some(text) = vendored.and_then(|manifest| std::fs::read_to_string(manifest).ok()) else {
        return;
    };
    let bundled: toml::Table = toml::from_str(&text).expect("the toolchain's manifest");
    let version = bundled["package"]["version"].as_str().expect("its version");
    // The feature is the one that the SDK asks of it.
    let copy = package("ryu", "2021").replace("1.0.0", version) + "\n[features]\nsmall = []\n";
    let root = custom_project(
        "rust-sources-replaced",
        &[
            ("Cargo.toml", &manifest("")),
            ("src/lib.rs", &CRATE.replace("gain::next(a)", "a")),
            (".cargo/config.toml", "paths = [\"ryu\"]\n"),
            ("ryu/Cargo.toml", &copy),
            ("ryu/src/lib.rs", "#![no_std]\n"),
        ],
        PROGRAM,
    );
    let (error, _) = build_error(&root);
    let error = error.replace('\\', "/");
    let start = format!("ryu {version}, which the SDK is built from, comes from ");
    let end = "/rust/ryu/Cargo.toml and not from the toolchain";
    assert!(error.contains(&start) && error.contains(end), "{error}");
}

#[test]
fn unsafe_code_is_refused_wherever_a_crate_takes_it_from() {
    // RU-20 and RU-43. Four crates hold `unsafe` code that the keyword in the folder of their library does
    // not show: in a file above it that `#[path]` names, in one that `include!` takes in, and two without
    // the keyword, a function with a name of its own in the module and machine code. A fifth says in its
    // README, its documentation, that it has none. Catches a build, or the check before it, that lets one
    // of the four through, and one that refuses the fifth.
    let read = "pub fn read(p: &u8) -> u8 {\n    unsafe { core::ptr::read(p) }\n}\n";
    let crates = ["above", "taken", "named", "machine", "clean"];
    let dependencies: String = crates
        .iter()
        .map(|name| format!("{name} = {{ path = \"{name}\" }}\n"))
        .collect();
    let manifests = crates.map(|name| (format!("{name}/Cargo.toml"), package(name, "2021")));
    let mut files = vec![
        ("Cargo.toml", manifest(&dependencies)),
        ("src/lib.rs", CRATE.replace("gain::next(a)", "a")),
        (
            "above/src/lib.rs",
            "#![no_std]\n#[path = \"../more.rs\"]\npub mod more;\n".into(),
        ),
        ("above/more.rs", read.into()),
        (
            "taken/src/lib.rs",
            "#![no_std]\ninclude!(\"../more.inc\");\n".into(),
        ),
        ("taken/more.inc", read.into()),
        (
            "named/src/lib.rs",
            "#![no_std]\n\n#[no_mangle]\npub fn rust_sources_named() {}\n".into(),
        ),
        (
            "machine/src/lib.rs",
            "#![no_std]\ncore::arch::global_asm!(\"\");\n".into(),
        ),
        (
            "clean/src/lib.rs",
            "#![no_std]\n#![doc = include_str!(\"../README.md\")]\n".into(),
        ),
        ("clean/README.md", "# Clean\n\nNo unsafe code.\n".into()),
    ];
    files.extend(
        manifests
            .iter()
            .map(|(path, text)| (path.as_str(), text.clone())),
    );
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(path, text)| (*path, text.as_str()))
        .collect();
    let root = custom_project("rust-sources-unsafe", &files, PROGRAM);
    let (built, toolchain) = build_error(&root);
    if toolchain.cargo.is_none() || toolchain.sdk.is_none() {
        assert!(built.contains("no cargo and SDK sources"), "{built}");
        return;
    }
    let checked = check_program(&root, &[]).expect_err("the check refuses the crates");
    for error in [built, format!("{checked:#}")] {
        let error = error.replace('\\', "/");
        for (name, code, place) in [
            ("above", "`unsafe` code", "/rust/above/src/../more.rs:2"),
            ("taken", "`unsafe` code", "/rust/taken/src/../more.inc:2"),
            (
                "named",
                "`unsafe` code (`no_mangle`)",
                "/rust/named/src/lib.rs:3",
            ),
            (
                "machine",
                "`unsafe` code (`global_asm`)",
                "/rust/machine/src/lib.rs:2",
            ),
        ] {
            let start = format!("{name} 1.0.0 holds {code} at ");
            assert!(
                error
                    .lines()
                    .any(|line| line.contains(&start) && line.contains(place)),
                "{name}: {error}"
            );
        }
        assert!(!error.contains("clean 1.0.0"), "{error}");
    }
}
