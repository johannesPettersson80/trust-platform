//! The toolchain bundle end to end (specification 44 §4.6): `trust-runtime toolchain bundle` writes
//! the bundle of this computer's platform from the development toolchain at `TRUST_TOOLCHAIN`,
//! `toolchain install --from` installs it into truST's data folder, `toolchain status` names it,
//! and `build` compiles for every module target of §4.4 with the installed bundle alone.
//!
//! The test needs the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`, its libraries built
//! for every module target (`scripts/native/build_toolchain_libraries.sh`), and about 1 GB in the
//! temporary folder. Each command runs with a home, configuration and data folder of the test's own.
//! A Windows development folder has no compiler of its own (§4.6), so on Windows CI writes and
//! installs the bundle the same way before the tests, which then build with it.
#![cfg(unix)]

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::{json, Value as JsonValue};
use smol_str::SmolStr;
use trust_runtime::bundle_template::{build_io_config_auto, render_io_toml, render_runtime_toml};
use trust_runtime::native::bundle::{bundle_targets, MODULE_TARGETS, WASM_TARGET};
use trust_runtime::native::rust_pous::{write_declarations, Written};
use trust_runtime::native::Target;

/// A counter in a 10 ms task.
const COUNTER: &str = "
PROGRAM Counter
VAR
    Count : UDINT;
END_VAR
Count := Count + 1;
END_PROGRAM

CONFIGURATION Bundled
RESOURCE Bundled ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM Main WITH Fast : Counter;
END_RESOURCE
END_CONFIGURATION
";

/// A Rust function, which the SDK's procedural macros declare.
const RUST_CRATE: &str = "#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use trust_plc::prelude::*;

/// Its input plus one.
#[trust_function(name = \"PLUS_ONE\")]
#[budget(\"1us\")]
pub fn plus_one(_cx: &mut Cx, a: i32) -> Result<i32, Fault> {
    Ok(a.wrapping_add(1))
}
";

/// A program that calls the Rust function.
const RUST_PROGRAM: &str = "
PROGRAM Line
VAR
    Bumped : DINT;
END_VAR
Bumped := PLUS_ONE(41);
END_PROGRAM

CONFIGURATION Bundled
RESOURCE Bundled ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM Main WITH Fast : Line;
END_RESOURCE
END_CONFIGURATION
";

/// A folder of the test's own, removed when dropped.
struct Fixture {
    folder: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let folder = trust_test_support::unique_temp_path(&format!(
            "trust-toolchain-bundle-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_nanos())
        ));
        let project = folder.join("project");
        std::fs::create_dir_all(project.join("src")).expect("the project folder");
        for name in ["home", "config", "data"] {
            std::fs::create_dir_all(folder.join(name)).expect("a user folder");
        }
        let runtime = render_runtime_toml(&SmolStr::new("bundled"), 10);
        #[cfg(windows)]
        let runtime = runtime.replacen(
            "[runtime.control]\n",
            "[runtime.control]\nendpoint = \"tcp://127.0.0.1:19094\"\nauth_token = \"bundle-test-token\"\n",
            1,
        );
        std::fs::write(project.join("runtime.toml"), runtime).expect("runtime.toml");
        let io = render_io_toml(&build_io_config_auto("loopback").expect("loopback I/O"));
        std::fs::write(project.join("io.toml"), io).expect("io.toml");
        std::fs::write(project.join("src/main.st"), COUNTER).expect("the program");
        Self { folder }
    }

    fn project(&self) -> PathBuf {
        self.folder.join("project")
    }

    /// A project beside [`Self::project`] whose program calls a Rust function of its crate, with
    /// the crate's declarations written (specification 48 §9.1).
    fn rust_project(&self) -> PathBuf {
        let root = self.folder.join("rust-project");
        let manifest = format!(
            "[package]\nname = \"rules\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n\
             [dependencies]\ntrust-plc = \"={}\"\n",
            env!("CARGO_PKG_VERSION")
        );
        for (path, text) in [
            ("rust/Cargo.toml", manifest.as_str()),
            ("rust/src/lib.rs", RUST_CRATE),
            ("src/main.st", RUST_PROGRAM),
        ] {
            let file = root.join(path);
            std::fs::create_dir_all(file.parent().expect("a folder")).expect("the folder");
            std::fs::write(file, text).expect("the file");
        }
        for name in ["runtime.toml", "io.toml"] {
            std::fs::copy(self.project().join(name), root.join(name)).expect(name);
        }
        let written = write_declarations(&root);
        assert!(matches!(written, Ok(Written::Wrote(_))), "{written:?}");
        root
    }

    /// truST's data folder of the user the commands run as (specification 44 §4.6).
    fn trust_data(&self) -> PathBuf {
        if cfg!(target_os = "macos") {
            self.folder.join("home/Library/Application Support/trust")
        } else {
            self.folder.join("data/trust")
        }
    }

    /// `trust-runtime` with `args`, as a user whose folders are the fixture's, with
    /// `TRUST_TOOLCHAIN` set to `toolchain` or unset.
    fn run(&self, args: &[&std::ffi::OsStr], toolchain: Option<&OsString>) -> Output {
        let mut command = Command::new(
            std::env::var_os("CARGO_BIN_EXE_trust-runtime")
                .expect("Cargo provides the trust-runtime binary to integration tests"),
        );
        command
            .args(args)
            .env("HOME", self.folder.join("home"))
            .env("XDG_CONFIG_HOME", self.folder.join("config"))
            .env("APPDATA", self.folder.join("config"))
            .env("XDG_DATA_HOME", self.folder.join("data"))
            .env("LOCALAPPDATA", self.folder.join("data"))
            .env_remove("TRUST_TOOLCHAIN");
        if let Some(toolchain) = toolchain {
            command.env("TRUST_TOOLCHAIN", toolchain);
        }
        command.output().expect("run trust-runtime")
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

fn failure(output: &Output) -> String {
    format!(
        "status {:?}\nstdout:\n{}\nstderr:\n{}",
        output.status.code(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn succeeded(output: &Output) -> String {
    assert!(output.status.success(), "{}", failure(output));
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn os(text: &str) -> &std::ffi::OsStr {
    std::ffi::OsStr::new(text)
}

/// The names directly in `folder`, in order.
fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .unwrap_or_else(|error| panic!("{}: {error}", folder.display()))
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

/// Specification 44 §4.6: the bundle's targets are the five CPU targets of §4.4 in their order and
/// then the WebAssembly target `wasm32v1-none`, named once, which is no CPU target and carries no
/// CPU id. Catches a bundle whose pack loop or manifest leaves WebAssembly out, lists it twice, or
/// gives it a CPU's triple.
#[test]
fn bundle_targets_include_wasm_once_without_a_cpu_id() {
    assert_eq!(
        bundle_targets(),
        [
            "riscv32imac-unknown-none-elf",
            "thumbv8m.main-none-eabihf",
            "x86_64-unknown-linux-gnu",
            "aarch64-unknown-linux-gnu",
            "armv7-unknown-linux-gnueabihf",
            "wasm32v1-none",
        ]
    );
    assert_eq!(WASM_TARGET, "wasm32v1-none");
    assert_eq!(
        bundle_targets()
            .iter()
            .filter(|target| **target == WASM_TARGET)
            .count(),
        1
    );
    let cpus: Vec<&str> = MODULE_TARGETS
        .iter()
        .map(|target| trust_runtime::native::triple(*target))
        .collect();
    assert_eq!(cpus.len(), 5);
    assert!(
        !cpus.contains(&WASM_TARGET),
        "WebAssembly took a CPU's triple"
    );
    assert!(Target::from_raw(5).is_some() && Target::from_raw(6).is_none());
}

/// Specification 44 §4.6, end to end: the bundle written from the development toolchain installs
/// from its file into `toolchains/<version>/` of truST's data folder, whose path the last JSON line
/// names; `status` names it as installed with this release's version while `TRUST_TOOLCHAIN` is
/// unset, and names `TRUST_TOOLCHAIN` while it is set; and with the installed bundle alone, a build
/// for this computer writes its program image, a build for each module target of §4.4 succeeds,
/// and a project with Rust POUs builds (specification 48 RU-74, RU-75). Catches a bundle that
/// leaves out a part a module links (a target's `core`, a compiler library, a program library) or
/// a part a project with Rust POUs builds with (cargo, the SDK, its macros, the crates it is built
/// from), an install the tools do not find, and a status that names the wrong toolchain.
#[test]
fn an_installed_bundle_builds_for_every_module_target() {
    let development = std::env::var_os("TRUST_TOOLCHAIN")
        .expect("TRUST_TOOLCHAIN names the toolchain of specification 44 §4.6");
    let fixture = Fixture::new();
    let archive = fixture.folder.join("trust-toolchain.tar.gz");

    let wrote = succeeded(&fixture.run(
        &[
            os("toolchain"),
            os("bundle"),
            development.as_os_str(),
            archive.as_os_str(),
        ],
        Some(&development),
    ));
    assert!(wrote.starts_with("Wrote "), "{wrote}");

    let version = env!("CARGO_PKG_VERSION");
    let installed = fixture.trust_data().join("toolchains").join(version);
    let events = succeeded(&fixture.run(
        &[
            os("toolchain"),
            os("install"),
            os("--from"),
            archive.as_os_str(),
            os("--json"),
        ],
        None,
    ));
    let last: JsonValue =
        serde_json::from_str(events.lines().last().expect("an event")).expect("a JSON event");
    assert_eq!(
        last,
        json!({"event": "installed", "folder": installed.display().to_string()})
    );

    let status: JsonValue = serde_json::from_str(&succeeded(
        &fixture.run(&[os("toolchain"), os("status"), os("--json")], None),
    ))
    .expect("the status");
    assert_eq!(
        status,
        json!({
            "installed": true,
            "folder": installed.display().to_string(),
            "source": "installed",
            "trust": version,
        })
    );
    let overridden: JsonValue = serde_json::from_str(&succeeded(&fixture.run(
        &[os("toolchain"), os("status"), os("--json")],
        Some(&development),
    )))
    .expect("the status");
    assert_eq!(overridden["source"], "TRUST_TOOLCHAIN");

    let project = fixture.project();
    succeeded(&fixture.run(
        &[
            os("build"),
            os("--project"),
            project.as_os_str(),
            os("--ci"),
        ],
        None,
    ));
    assert!(
        project.join("program.tpi").is_file(),
        "the build for this computer wrote no program image"
    );
    for target in [
        "riscv32imac-unknown-none-elf",
        "thumbv8m.main-none-eabihf",
        "x86_64-unknown-linux-gnu",
        "aarch64-unknown-linux-gnu",
        "armv7-unknown-linux-gnueabihf",
        "wasm32v1-none",
    ] {
        succeeded(&fixture.run(
            &[
                os("build"),
                os("--project"),
                project.as_os_str(),
                os("--target"),
                os(target),
                os("--ci"),
            ],
            None,
        ));
        assert!(
            project
                .join("build")
                .join(format!("program.{target}.tpi"))
                .is_file(),
            "no image for {target}"
        );
        if target == "wasm32v1-none" {
            // Specification 44 §4.4: a WebAssembly program image names the target `WASM` and holds
            // a WebAssembly module as its code. Catches a build that writes a CPU module under the
            // WebAssembly target's name.
            use trust_runtime_core::native::image::{Image, SectionId};
            let bytes = std::fs::read(project.join("build/program.wasm32v1-none.tpi"))
                .expect("the WebAssembly image");
            let image = Image::parse(&bytes).expect("a program image");
            assert_eq!(image.header().target.to_le_bytes(), *b"WASM");
            assert!(
                image
                    .section_bytes(SectionId::Code)
                    .starts_with(b"\0asm\x01\0\0\0"),
                "the code is no WebAssembly module"
            );
        }
    }
    // Specification 44 §4.6: the installed bundle carries the WebAssembly target beside the CPU
    // targets, with its `core` and `compiler_builtins` from rust-std, the program library, its
    // interface and the crates they link (`libm`, `ryu`), its `LIBRARY` marker and the list of the
    // components of the release's WebAssembly runtime (specification 34 §5.1.1), but no
    // `trust-plc-mem`, whose memory functions WebAssembly's built-ins hold. The paths name the
    // installed bundle, not the development folder. Catches a bundle that leaves the target out or
    // ships an incomplete one.
    let wasm_std = Path::new(&installed).join("lib/rustlib/wasm32v1-none/lib");
    let wasm_std_names = names(&wasm_std);
    for part in ["libcore-", "libcompiler_builtins-"] {
        assert!(
            wasm_std_names.iter().any(|name| name.starts_with(part)),
            "the installed WebAssembly rust-std lacks {part}: {wasm_std_names:?}"
        );
    }
    let wasm_libraries = Path::new(&installed).join("lib/wasm32v1-none");
    let wasm_names = names(&wasm_libraries);
    for crate_name in ["trust_plc_abi", "trust_plc_lib", "libm", "ryu"] {
        let prefix = format!("lib{crate_name}-");
        assert!(
            wasm_names.iter().any(|name| name.starts_with(&prefix)),
            "the installed WebAssembly libraries lack {crate_name}: {wasm_names:?}"
        );
    }
    assert!(
        wasm_names.iter().any(|name| name == "LIBRARY"),
        "the installed WebAssembly libraries lack LIBRARY: {wasm_names:?}"
    );
    assert_eq!(
        std::fs::read_to_string(wasm_libraries.join("LIBRARY"))
            .expect("the WebAssembly LIBRARY")
            .trim(),
        format!("trust-plc-lib {version}")
    );
    let components = std::fs::read_to_string(wasm_libraries.join("COMPONENTS"));
    assert_eq!(
        components.expect("the WebAssembly runtime's components"),
        include_str!("../../trust-platform-wasm/COMPONENTS")
    );
    assert!(
        !wasm_names
            .iter()
            .any(|name| name.starts_with("libtrust_plc_mem-")),
        "the installed WebAssembly libraries carry trust-plc-mem: {wasm_names:?}"
    );
    // Specification 48 RU-74, RU-75: with the installed bundle alone, a project with Rust POUs
    // builds for this computer, its cargo in a home of its own in the bundle's folder, which takes
    // the SDK and the crates.io crates it is built from from the bundle: the user's folders hold no
    // Rust, and no registry is reached.
    let rust_project = fixture.rust_project();
    succeeded(&fixture.run(
        &[
            os("build"),
            os("--project"),
            rust_project.as_os_str(),
            os("--ci"),
        ],
        None,
    ));
    assert!(
        rust_project.join("program.tpi").is_file(),
        "the build of the project with Rust POUs wrote no program image"
    );
    assert!(
        Path::new(&installed).join("cargo-home").is_dir(),
        "the build's cargo ran in a home other than the bundle's"
    );
    assert!(Path::new(&installed).join("manifest.json").is_file());
}

/// What a command says when this release's toolchain is not installed (specification 44 §4.6, "When
/// none is installed"): the toolchain named once, with what installs it.
fn not_installed() -> String {
    format!(
        "the truST toolchain {} is not installed: `trust-runtime toolchain install` installs it, \
         from the bundle beside the tools or downloaded (about 185 to 285 MB, once)",
        env!("CARGO_PKG_VERSION")
    )
}

/// Specification 44 NX-08 (the CODESYS toolkit's B7): a build that needs the toolchain and finds
/// none installs nothing silently. Without a terminal and without `--install-toolchain` it fails
/// with the sentence of §4.6, "When none is installed", and the advice to build with the flag, and
/// creates no toolchains folder. Catches the old first build, which downloaded about 200 MB without
/// asking, and the error that named the toolchain twice, `the Rust toolchain: the truST toolchain
/// <version> is not installed: ...` (checklist G342).
#[test]
fn a_build_without_a_terminal_installs_no_toolchain_unasked() {
    let fixture = Fixture::new();
    let project = fixture.project();
    let output = fixture.run(&[os("build"), os("--project"), project.as_os_str()], None);
    assert!(!output.status.success(), "{}", failure(&output));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        stderr.trim_end(),
        format!(
            "Error: {}; or build again with `--install-toolchain`",
            not_installed()
        ),
        "{}",
        failure(&output)
    );
    assert!(
        !stderr.contains("Downloading the truST toolchain"),
        "{}",
        failure(&output)
    );
    assert!(!fixture.trust_data().join("toolchains").exists());
}

/// Specification 44 §4.6, `--carried`: tools without a bundle beside them, as these, install and
/// download nothing, and that is no failure: the extension runs it for every project that opens.
#[test]
fn tools_without_a_bundle_have_nothing_to_install_for_an_opened_project() {
    let fixture = Fixture::new();
    let arguments = [
        os("toolchain"),
        os("install"),
        os("--carried"),
        os("--json"),
    ];
    assert_eq!(succeeded(&fixture.run(&arguments, None)), "");
    assert!(!fixture.trust_data().join("toolchains").exists());
}

/// Specification 44 §4.6, "When none is installed": `toolchain status` without a toolchain prints
/// the sentence that names it once and what installs it. Catches the status that said `the Rust
/// toolchain: the truST toolchain <version> is not installed: ...` (checklist G342).
#[test]
fn toolchain_status_names_a_missing_toolchain_once() {
    let fixture = Fixture::new();
    let stdout = succeeded(&fixture.run(&[os("toolchain"), os("status")], None));
    assert_eq!(stdout.trim_end(), not_installed());
}
