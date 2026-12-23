//! The build of a program with Rust crates, the project's or its libraries' (specification 48 §9.3): the
//! generated crate becomes a cargo package that depends on them, the SDK's crates are taken
//! from the toolchain's sources, and the toolchain's cargo and compiler build the whole crate graph
//! into one module with the flags of specification 44 §4.5, which the build without a crate passes
//! to the compiler itself (`Toolchain::compile`).
//!
//! Every crate of the graph is compiled from source with the module's code generation flags, so
//! these crates and the generated code share one interface crate, and one link with
//! link-time optimization makes the module. The build runs offline, its cargo in the toolchain's
//! own home and with no configuration from outside the project (`cargo_config`, RU-75): the SDK and
//! the crates.io crates it is built from come from the toolchain's copies, and every other crate from the
//! vendored sources of the project and its libraries, in the versions that their locks pin (RU-10, RU-12,
//! `crate_locks`, `crate_sources`).

use std::fmt::Write as _;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use semver::Version;

use super::cargo_config;
use super::crate_locks::{self, Joined, Own, Owner};
use super::crate_sources;
use super::library_crates::LibraryCrate;
use super::pointer_calls::{self, PointerCalls};
use super::rust_messages::{self, RustDiagnostic, RustSeverity};
use super::rust_pous::RustCrate as RustPous;
use super::toolchain::{cpu, link_module, triple, LINKER_SCRIPT};
use super::{NativeError, RustFailure, Toolchain};
use trust_runtime_core::deployment::RustCrate;
use trust_runtime_core::native::image::Target;

/// The name the generated code gives the project's crate.
pub(super) const PROJECT_CRATE: &str = "trust_project";

/// The name the generated code gives the crate of the library at `index` of the build's libraries.
pub(super) fn library_crate(index: usize) -> String {
    format!("trust_library_{index}")
}

/// The file in the build's folder that the compiler writes the module's LLVM code into.
const LLVM_CODE: &str = "module.ll";

/// The colour the build asks of its cargo, whose report is text that the build filters and passes
/// on, never a terminal's: cargo writes it without colour whatever the user's environment asks of
/// cargo (`CARGO_TERM_COLOR`), so that the report names the project's diagnostics in plain text
/// (RU-44) and the user's settings play no part (RU-75).
const NO_COLOUR: &str = "never";

/// The variables of the user's environment, besides `CARGO` and cargo's `CARGO_` configuration,
/// that give cargo's compiler flags, wrap the compiler or unlock its unstable features, which the
/// build's cargo runs without (RU-75).
const USER_COMPILER_SETTINGS: [&str; 5] = [
    "RUSTFLAGS",
    "RUSTDOCFLAGS",
    "RUSTC_WRAPPER",
    "RUSTC_WORKSPACE_WRAPPER",
    "RUSTC_BOOTSTRAP",
];

/// The SDK's crates, which the build takes from the toolchain's sources whatever version a
/// manifest names (RU-12); of them, a crate outside the SDK may name only those RU-12 publishes for
/// projects (RU-20, `crate_graph`).
const SDK_CRATES: [&str; 5] = [
    "trust-plc",
    "trust-plc-macros",
    "trust-plc-decl",
    "trust-plc-abi",
    "trust-plc-lib",
];

/// The crates beside the SDK's that a build compiles with the program.
#[derive(Clone, Copy, Debug)]
pub(super) struct Crates<'c> {
    /// The project's, when the build takes it (`assembly::crate_build`).
    pub(super) project: Option<&'c ProjectCrate>,
    /// Those of the libraries that the project selects (specification 48 RU-90).
    pub(super) libraries: &'c [LibraryCrate],
}

/// One of a build's [`Crates`], as cargo and the compiler know it.
#[derive(Debug)]
pub(super) struct LinkedCrate {
    /// The name the generated code gives it.
    pub(super) name: String,
    /// Its package's name.
    pub(super) package: String,
    /// Its folder, an absolute path as cargo names it.
    pub(super) folder: PathBuf,
    /// The name the build gives the compiler for the folder (`--remap-path-prefix`).
    pub(super) remapped: String,
    /// Its folder as the project names it, with `/` (`rust`).
    pub(super) label: String,
    /// The library whose crate it is; none for the project's.
    pub(super) library: Option<String>,
}

impl Crates<'_> {
    /// Whether there is none, so that the compiler alone builds the program.
    pub(super) fn is_empty(&self) -> bool {
        self.project.is_none() && self.libraries.is_empty()
    }

    /// These crates as cargo knows them. It runs in the computer's root folder, so every path it is
    /// given is absolute: a project named `.` would otherwise be looked for there.
    fn linked(&self) -> Result<Vec<LinkedCrate>, NativeError> {
        let mut linked = Vec::new();
        if let Some(project) = self.project {
            linked.push(LinkedCrate {
                name: PROJECT_CRATE.into(),
                package: project.package.clone(),
                folder: absolute(&project.folder)?,
                remapped: "project".into(),
                label: project.label.clone(),
                library: None,
            });
        }
        for (index, library) in self.libraries.iter().enumerate() {
            linked.push(LinkedCrate {
                name: library_crate(index),
                package: library.package.clone(),
                folder: absolute(&library.folder)?,
                remapped: format!("library-{index}"),
                label: library.label.clone(),
                library: Some(library.library.clone()),
            });
        }
        Ok(linked)
    }
}

/// `path` absolute, as cargo and the compiler name it: in plain form ([`plain_path`]), and with each
/// `..` taken out of its text.
fn absolute(path: &Path) -> Result<PathBuf, NativeError> {
    let path = std::path::absolute(path)
        .map_err(|error| NativeError::Toolchain(format!("{}: {error}", path.display())))?;
    let mut named = PathBuf::new();
    for part in Path::new(&plain_path(&path)).components() {
        if part == Component::ParentDir {
            named.pop();
        } else {
            named.push(part);
        }
    }
    Ok(named)
}

/// The project's crate a build links.
#[derive(Debug, Clone)]
pub(super) struct ProjectCrate {
    /// The project's folder.
    pub(super) root: PathBuf,
    /// Its folder, `rust/` of the project.
    pub(super) folder: PathBuf,
    /// Its folder as the project names it, with `/` (`rust`): the compiler's diagnostics name the
    /// crate's files below it (specification 48 RU-44).
    pub(super) label: String,
    /// Its package's name.
    pub(super) package: String,
    /// The folder of layer 1, the bindings' crate `trust_st`, when the crate calls Structured
    /// Text (specification 48 RU-39).
    pub(super) bindings: Option<PathBuf>,
    /// Whether the image is a debug image, whose layer 1 holds the debugger's statement hooks, its
    /// cargo feature `hooks` (specification 44 §13).
    pub(super) debug: bool,
}

impl ProjectCrate {
    /// The crate `krate` of the project in the folder `project`, with layer 1 in the folder `bindings`,
    /// for a debug image when `debug`.
    pub(super) fn of(
        project: &Path,
        krate: &RustPous,
        bindings: Option<PathBuf>,
        debug: bool,
    ) -> Self {
        let folder = &krate.layout.crate_folder;
        Self {
            root: project.to_path_buf(),
            folder: project.join(folder),
            label: folder.replace('\\', "/"),
            package: krate.package.clone(),
            bindings,
            debug,
        }
    }
}

/// The manifest of layer 1, the crate `trust_st` whose library `st` holds the Structured Text that
/// the project's crate calls (specification 48 RU-39), on the SDK of this toolchain's version.
fn layer_one_manifest() -> String {
    let version = env!("CARGO_PKG_VERSION");
    format!(
        "# Generated by truST from the project's Structured Text (specification 48 RU-39); do not \
         edit.\n[package]\nname = \"trust_st\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\
         publish = false\n\n[lib]\nname = \"st\"\npath = \"src/lib.rs\"\n\n[features]\nhooks = []\n\n\
         [dependencies]\n\
         trust-plc = \"={version}\"\ntrust-plc-abi = \"={version}\"\ntrust-plc-lib = \"={version}\"\n"
    )
}

/// Writes layer 1 with the library `library` into `folder`, the project's `build/trust_st`
/// (specification 48 RU-39), with the `.gitignore` that keeps the folder out of version control:
/// only the files whose text changed, so that cargo compiles it again only when the Structured
/// Text it holds changed.
///
/// # Errors
///
/// [`NativeError::Toolchain`] when a file cannot be written.
pub(super) fn write_layer_one(folder: &Path, library: &str) -> Result<(), NativeError> {
    for (file, text) in [
        (folder.join(".gitignore"), "*\n".to_string()),
        (folder.join("Cargo.toml"), layer_one_manifest()),
        (folder.join("src").join("lib.rs"), library.to_string()),
    ] {
        if std::fs::read_to_string(&file).is_ok_and(|old| old == text) {
            continue;
        }
        let failed =
            |error: std::io::Error| NativeError::Toolchain(format!("{}: {error}", file.display()));
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent).map_err(failed)?;
        }
        std::fs::write(&file, text).map_err(failed)?;
    }
    Ok(())
}

/// A crate that the toolchain carries: the SDK's, and those of crates.io that the SDK is built from
/// (specification 48 RU-74).
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Carried {
    name: String,
    version: Version,
    folder: PathBuf,
}

impl Toolchain {
    /// The names of the crates that a build always takes from this toolchain (RU-91): the SDK's and those of
    /// crates.io that it carries. A folder that does not read gives none, and a build says why.
    pub(crate) fn own_crates(&self) -> Vec<String> {
        let folders = self.sdk.iter().chain(&self.vendor);
        let crates = folders.filter_map(|folder| crates_in(folder).ok());
        crates.flatten().map(|krate| krate.name).collect()
    }
}

/// The crates in the toolchain's folder `folder`, in the order of their names.
///
/// # Errors
///
/// [`NativeError::Toolchain`] when the folder or a crate's manifest cannot be read.
fn crates_in(folder: &Path) -> Result<Vec<Carried>, NativeError> {
    let failed = |file: &Path, error: &dyn std::fmt::Display| {
        NativeError::Toolchain(format!("{}: {error}", file.display()))
    };
    let mut crates = Vec::new();
    for entry in std::fs::read_dir(folder).map_err(|error| failed(folder, &error))? {
        let folder = entry.map_err(|error| failed(folder, &error))?.path();
        let file = folder.join("Cargo.toml");
        if !file.is_file() {
            continue;
        }
        let text = std::fs::read_to_string(&file).map_err(|error| failed(&file, &error))?;
        let manifest: toml::Table = toml::from_str(&text).map_err(|error| failed(&file, &error))?;
        let given = |key: &str| manifest.get("package")?.get(key)?.as_str();
        let version = given("version").and_then(|version| Version::parse(version).ok());
        let (Some(name), Some(version)) = (given("name").map(str::to_owned), version) else {
            return Err(failed(&file, &"it names no package with a version"));
        };
        crates.push(Carried {
            name,
            version,
            folder,
        });
    }
    crates.sort();
    Ok(crates)
}

/// `path` as cargo reads a path in a manifest: in plain form ([`plain_path`]), with `/` between its
/// parts.
pub(super) fn cargo_path(path: &Path) -> String {
    plain_path(path).replace('\\', "/")
}

/// `path` without the verbatim prefix that a canonical path carries on Windows (`\\?\D:\…`,
/// `\\?\UNC\server\…`), which cargo refuses as an "invalid path url". trust-sim opens a machine test's
/// project at its canonical folder, and a project's libraries are found at theirs, so the build of a
/// project with Rust code meets such a path there (specification 48 RU-58).
fn plain_path(path: &Path) -> String {
    let text = path.display().to_string();
    match text.strip_prefix(r"\\?\") {
        Some(rest) => rest
            .strip_prefix(r"UNC\")
            .map_or_else(|| rest.to_owned(), |unc| format!(r"\\{unc}")),
        None => text,
    }
}

/// The target of the generated crate's package that cargo builds: the program's module, which a
/// CPU links as an executable and the WebAssembly target as a library a host instantiates
/// (specification 44 §4.4), as [`Toolchain::compile`](super::Toolchain::compile) builds it.
fn module_target(target: Target) -> &'static str {
    if target == Target::Wasm {
        "[lib]\nname = \"trust_module\"\npath = \"module.rs\"\ncrate-type = [\"cdylib\"]\ntest = false\n\
         bench = false\n"
    } else {
        "[[bin]]\nname = \"trust_module\"\npath = \"module.rs\"\ntest = false\nbench = false\n"
    }
}

/// The argument that selects the module's target in cargo's commands ([`module_target`]).
fn module_selection(target: Target) -> &'static [&'static str] {
    if target == Target::Wasm {
        &["--lib"]
    } else {
        &["--bin", "trust_module"]
    }
}

/// The manifest of the generated crate's package in `work`, for `target`, depending on `crates`, on
/// layer 1 in the folder `layer_one` with its cargo features, and on the SDK's crates in `sdk`, with
/// the toolchain's crates `carried` in place of crates.io's.
fn manifest(
    target: Target,
    sdk: &Path,
    carried: &[Carried],
    crates: &[LinkedCrate],
    layer_one: Option<(&Path, &str)>,
) -> String {
    let path = |crate_name: &str| cargo_path(&sdk.join(crate_name));
    let mut text = format!(
        "[package]\nname = \"trust_module\"\nversion = \"0.0.0\"\nedition = \"2024\"\npublish = false\n\n\
         {}\n[dependencies]\n",
        module_target(target)
    );
    // The SDK too: the generated code reads a Rust POU's variables through its types (RU-25).
    for crate_name in ["trust-plc-abi", "trust-plc-lib", "trust-plc"] {
        let _ = writeln!(text, "{crate_name} = {{ path = \"{}\" }}", path(crate_name));
    }
    // A computer's module takes the memory functions from trust-plc-mem; a chip's target builtins
    // have them (specification 44 §4.5).
    if target.is_computer() {
        let _ = writeln!(
            text,
            "trust-plc-mem = {{ path = \"{}\" }}",
            path("trust-plc-mem")
        );
    }
    for krate in crates {
        let _ = writeln!(
            text,
            "{} = {{ path = \"{}\", package = \"{}\" }}",
            krate.name,
            cargo_path(&krate.folder),
            krate.package
        );
    }
    // Layer 1, whose types and functions the generated code takes (specification 48 §9.2).
    if let Some((folder, features)) = layer_one {
        let _ = writeln!(
            text,
            "trust_st = {{ path = \"{}\"{features} }}",
            cargo_path(folder)
        );
    }
    text.push_str("\n[patch.crates-io]\n");
    for crate_name in SDK_CRATES {
        let _ = writeln!(text, "{crate_name} = {{ path = \"{}\" }}", path(crate_name));
    }
    // The crates.io crates the SDK is built from come from the toolchain's copies, so its cargo
    // needs no registry (RU-75); the build gives cargo their build scripts' output (RU-74).
    for Carried { name, folder, .. } in carried {
        let _ = writeln!(text, "{name} = {{ path = \"{}\" }}", cargo_path(folder));
    }
    // The module's code generation of specification 44 §4.5: one unit, link-time optimization,
    // abort on panic, integer overflow without checks.
    text.push_str(
        "\n[profile.release]\nopt-level = 2\ncodegen-units = 1\nlto = \"fat\"\npanic = \"abort\"\n\
         overflow-checks = false\ndebug = 0\n\n[workspace]\n",
    );
    text
}

/// The build's package that [`write_package`] wrote, with every path absolute.
struct Package {
    cargo: PathBuf,
    sdk: PathBuf,
    work: PathBuf,
    crates: Vec<LinkedCrate>,
    /// The folder of layer 1, when the project's crate calls Structured Text.
    bindings: Option<PathBuf>,
    /// The folder that cargo runs in, which has no configuration in or above it (RU-75).
    runs_in: PathBuf,
    /// The configurations that cargo reads: what the project's own say about where crates come from, and the
    /// build's for the crates that it laid out.
    configurations: Vec<PathBuf>,
    /// The lock that the build made of the project's and its libraries' (RU-92).
    joined: Joined,
}

impl Package {
    /// The folder of the project's crate, when it is one of the package's.
    fn project(&self) -> Option<&Path> {
        let mut crates = self.crates.iter();
        let project = crates.find(|krate| krate.library.is_none())?;
        Some(&project.folder)
    }

    /// The text of its lock.
    fn lock(&self) -> Result<String, NativeError> {
        let file = self.work.join("Cargo.lock");
        std::fs::read_to_string(&file)
            .map_err(|error| NativeError::Toolchain(format!("{}: {error}", file.display())))
    }
}

/// Writes the build's package into `work`: the generated crate `source` as `module.rs`, the
/// linker script, the manifest for `target` (`manifest`), the lock of its crate graph and the crates that it
/// pins ([`pin_crates`]).
///
/// # Errors
///
/// [`NativeError::Toolchain`] when the toolchain has no cargo and SDK sources, or a file cannot be
/// written, and [`NativeError::Compile`] when the crates' locks or sources are refused.
fn write_package(
    toolchain: &Toolchain,
    source: &str,
    target: Target,
    work: &Path,
    crates: Crates<'_>,
) -> Result<Package, NativeError> {
    let (Some(cargo), Some(sdk)) = (&toolchain.cargo, &toolchain.sdk) else {
        return Err(NativeError::Toolchain(
            "this toolchain has no cargo and SDK sources, which build a project with Rust POUs \
             (specification 48 §9.3): build its folder again with \
             scripts/native/build_toolchain_libraries.sh"
                .into(),
        ));
    };
    let work = absolute(work)?;
    let linked = crates.linked()?;
    let bindings = crates
        .project
        .and_then(|project| project.bindings.as_deref())
        .map(absolute)
        .transpose()?;
    let hooks = crates.project.is_some_and(|project| project.debug);
    let features = if hooks {
        ", features = [\"hooks\"]"
    } else {
        ""
    };
    let layer_one = bindings.as_deref().map(|folder| (folder, features));
    let failed =
        |error: std::io::Error| NativeError::Toolchain(format!("{}: {error}", work.display()));
    std::fs::create_dir_all(&work).map_err(failed)?;
    let carried = match &toolchain.vendor {
        Some(vendor) => crates_in(vendor)?,
        None => Vec::new(),
    };
    std::fs::write(work.join("module.rs"), source)
        .and_then(|()| std::fs::write(work.join("module.x"), LINKER_SCRIPT))
        .and_then(|()| {
            std::fs::write(
                work.join("Cargo.toml"),
                manifest(target, sdk, &carried, &linked, layer_one),
            )
        })
        .map_err(failed)?;
    // A Rust-first project's crate is the project's folder, which has one configuration (RU-65).
    let mut folders = match crates.project {
        Some(project) => vec![absolute(&project.root)?, absolute(&project.folder)?],
        None => match crates.libraries.first() {
            Some(library) => vec![absolute(&library.project)?],
            None => Vec::new(),
        },
    };
    folders.dedup();
    let folders: Vec<&Path> = folders.iter().map(PathBuf::as_path).collect();
    let own = |krate: Carried, every| Own {
        name: krate.name,
        version: krate.version,
        every,
    };
    let sdks = crates_in(sdk)?.into_iter().map(|krate| own(krate, true));
    let others = carried.into_iter().map(|krate| own(krate, false));
    let bundle: Vec<Own> = sdks.chain(others).collect();
    let names: Vec<&str> = bundle.iter().map(|own| own.name.as_str()).collect();
    let configured = cargo_config::write_sources(&folders, &names, &work)?;
    let (joined, laid_out) = pin_crates(&linked, &configured, &bundle, &work)?;
    Ok(Package {
        cargo: cargo.clone(),
        sdk: sdk.clone(),
        runs_in: cargo_config::root_folder(&work, &toolchain.cargo_home)?,
        configurations: configured.files.into_iter().chain([laid_out]).collect(),
        joined,
        work,
        crates: linked,
        bindings,
    })
}

/// Joins the locks of the crates `linked` into that of the build's package in `work`, and lays the crates that it
/// pins out there (RU-91, RU-92): the project's from the configured folders, a library's from its own.
/// It gives the lock and the configuration that replaces their registries and repositories. The
/// toolchain's crates, `bundle`, are none of them.
///
/// # Errors
///
/// [`NativeError::Compile`] with each lock that does not read, each crate about which the locks do not agree and
/// each that no vendored folder holds, and [`NativeError::Toolchain`] when a file cannot be written.
fn pin_crates(
    linked: &[LinkedCrate],
    configured: &cargo_config::Configured,
    bundle: &[Own],
    work: &Path,
) -> Result<(Joined, PathBuf), NativeError> {
    let refused = |errors: Vec<String>| NativeError::Compile(errors.join("\n"));
    let owner = |krate: &LinkedCrate| Owner {
        library: krate.library.clone(),
        folder: krate.folder.clone(),
        package: krate.package.clone(),
        vendored: match krate.library {
            Some(_) => vec![krate.folder.join("vendor")],
            None => configured.vendored.clone(),
        },
    };
    let owners: Vec<Owner> = linked.iter().map(owner).collect();
    let joined =
        crate_locks::join_configured(&owners, bundle, &configured.registries).map_err(refused)?;
    let sources = crate_sources::lay_out(&joined.pins, &owners, &work.join("crates"));
    let sources = sources.map_err(refused)?.to_string();
    let configuration = work.join("crates.toml");
    for (file, text) in [
        (&work.join("Cargo.lock"), &joined.text),
        (&configuration, &sources),
    ] {
        std::fs::write(file, text)
            .map_err(|error| NativeError::Toolchain(format!("{}: {error}", file.display())))?;
    }
    Ok((joined, configuration))
}

/// What [`compile`] gives.
pub(super) struct Compiled {
    /// The linked module, an ELF file or for the WebAssembly target a WebAssembly module, as
    /// [`Toolchain::compile`] gives it for a project without a crate.
    pub(super) elf: Vec<u8>,
    /// The compiler's report of each function's stack frame.
    pub(super) remarks: String,
    /// The module's calls through pointers, for a project with a crate: the generated code of
    /// Structured Text makes none (specification 44 §8.5).
    pub(super) pointer_calls: Option<PointerCalls>,
    /// The linker's map of a WebAssembly module, which names each `static` with its section
    /// (specification 48 RU-13); a CPU's module names them itself, and has none here.
    pub(super) map: String,
    /// The warnings of the project's crate; a library's are not reported (specification 48 RU-44).
    pub(super) warnings: Vec<RustDiagnostic>,
    /// The crates of the scan crate graph that the image lists (specification 44 §5.12).
    pub(super) crates: Vec<RustCrate>,
}

/// Compiles the crate `source` for `target` in folder `work` with `crates`.
///
/// # Errors
///
/// [`NativeError::Rust`] when one of `crates` does not compile, with the compiler's report and
/// the crate's diagnostics, and [`NativeError::Toolchain`] when the toolchain has no cargo or SDK
/// sources or the build fails otherwise, with cargo's and the compiler's report.
pub(super) fn compile(
    toolchain: &Toolchain,
    source: &str,
    target: Target,
    entries: &[String],
    work: &Path,
    crates: Crates<'_>,
) -> Result<Compiled, NativeError> {
    let package = write_package(toolchain, source, target, work, crates)?;
    let graph = check_graph(&package, toolchain, target)?;
    let (cargo, work) = (&package.cargo, &package.work);
    let script = work.join("module.x");
    let llvm = work.join(LLVM_CODE);
    let flags = rust_flags(&package, toolchain, target);
    let mut command = cargo_command(&package, toolchain, "rustc");
    command
        .arg("--release")
        .args(module_selection(target))
        // The compiler's diagnostics as JSON messages, each with its place (RU-44).
        .args(["--message-format", "json"])
        .args(["--target", triple(target)]);
    // The output of the vendored crates' build scripts, which cargo takes instead of compiling and
    // running the scripts (RU-74).
    if let Some(overrides) = toolchain
        .vendor
        .as_ref()
        .map(|vendor| vendor.join("build-scripts.toml"))
        .filter(|overrides| overrides.is_file())
    {
        command.arg("--config").arg(overrides);
    }
    command
        .arg("--")
        .args(["--cfg", "trust_module", "-C", "remark=prolog-epilog"])
        // The compiler, which runs in `work`, takes a comma in this path for the path's end.
        .arg(format!("--emit=llvm-ir={LLVM_CODE}"))
        .arg("-C")
        .arg(format!("linker={}", toolchain.linker.display()));
    // The module's link, the same as a project's without a crate (specification 44 §4.4, §4.5).
    link_module(&mut command, target, entries, &script);
    let map = work.join("module.map");
    if target == Target::Wasm {
        command
            .arg("-C")
            .arg(format!("link-arg=--Map={}", map.display()));
    }
    command.env("CARGO_ENCODED_RUSTFLAGS", flags.join("\u{1f}"));
    let result = command
        .output()
        .map_err(|error| NativeError::Toolchain(format!("{}: {error}", cargo.display())))?;
    let messages = rust_messages::read(&result.stdout, &package.crates);
    if !result.status.success() {
        return Err(failure(messages, &result.stderr));
    }
    check_compiled(&package, &graph, &messages)?;
    let output = work
        .join("target")
        .join(triple(target))
        .join("release")
        .join(if target == Target::Wasm {
            "trust_module.wasm"
        } else {
            "trust_module"
        });
    let read = |file: &Path| {
        std::fs::read(file)
            .map_err(|error| NativeError::Toolchain(format!("{}: {error}", file.display())))
    };
    let text = |file: &Path| read(file).map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
    let map = if target == Target::Wasm {
        text(&map)?
    } else {
        String::new()
    };
    Ok(Compiled {
        elf: read(&output)?,
        remarks: messages.text,
        pointer_calls: Some(pointer_calls::read(&text(&llvm)?, target)?),
        map,
        warnings: messages.diagnostics,
        crates: graph.crates,
    })
}

/// The flags of every crate of the graph, which [`compile`] and [`check`] give cargo alike:
/// position-independent code without RELRO, the module's CPU, the build's folders kept out of the
/// module, so that the same project builds the same bytes wherever it lies (specification 44
/// NX-07), and the SDK's prebuilt macros.
fn rust_flags(package: &Package, toolchain: &Toolchain, target: Target) -> Vec<String> {
    let (cpu, features) = cpu(target);
    // The flags of every crate of the graph: position-independent code without RELRO, the module's
    // CPU, and the build's folders kept out of the module, so that the same project builds the same
    // bytes wherever it lies (specification 44 NX-07).
    let mut flags = vec![
        "-C".to_string(),
        "relocation-model=pic".into(),
        "-C".into(),
        "relro-level=off".into(),
        "-C".into(),
        format!("target-cpu={cpu}"),
        "-C".into(),
        format!("target-feature={features}"),
        // The compiler would make a table of the texts that a `match` chooses from: a constant with
        // addresses, which a module does not hold (specification 48 RU-13).
        "-C".into(),
        "jump-tables=no".into(),
        format!("--remap-path-prefix={}=.", package.work.display()),
    ];
    // Of several folders that hold a file, the compiler takes the last one's name: a library's crate may
    // lie inside the project's.
    flags.extend(package.crates.iter().map(|krate| {
        let (folder, name) = (krate.folder.display(), &krate.remapped);
        format!("--remap-path-prefix={folder}={name}")
    }));
    flags.push(format!("--remap-path-prefix={}=sdk", package.sdk.display()));
    flags.push(format!(
        "--remap-path-prefix={}=registry",
        toolchain.cargo_home.join("registry").display()
    ));
    if let Some(vendor) = &toolchain.vendor {
        flags.push(format!("--remap-path-prefix={}=vendor", vendor.display()));
    }
    // The SDK's macros from the toolchain's prebuilt library: `trust-plc` then has no dependency on
    // them, so no procedural macro is compiled for the computer (specification 48 RU-74, RU-09).
    // The library's folder is a dependency path too: a crate that uses `trust-plc` finds the macros
    // as its dependency there, which `--extern` names only for the crates that use them directly.
    if let Some(macros) = &toolchain.macros {
        flags.extend([
            "--cfg".to_string(),
            "trust_prebuilt_macros".into(),
            "--extern".into(),
            format!("trust_plc_macros={}", macros.display()),
        ]);
        if let Some(folder) = macros.parent() {
            flags.extend(["-L".to_string(), format!("dependency={}", folder.display())]);
        }
    }
    flags
}

/// The error of a cargo run that failed with the compiler's `messages` and cargo's own `stderr`:
/// the crate's when its errors explain it, the toolchain's otherwise, such as a link that fails.
/// The report holds the compiler's messages, then cargo's own lines, the stack remarks left out.
fn failure(messages: rust_messages::Messages, stderr: &[u8]) -> NativeError {
    let cargo_says = String::from_utf8_lossy(stderr);
    let report: String = messages
        .text
        .lines()
        .chain(cargo_says.lines())
        .filter(|line| !line.starts_with("note: <unknown file>:0:0 prolog-epilog"))
        .collect::<Vec<_>>()
        .join("\n");
    let crate_errors = messages
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.severity == RustSeverity::Error);
    if !crate_errors {
        return NativeError::Toolchain(report);
    }
    NativeError::Rust(RustFailure {
        report,
        diagnostics: messages.diagnostics,
    })
}

/// Checks the crate `source` for `target` in folder `work` with `crates` as
/// [`compile`] builds them, without code or a link: the toolchain's `cargo check`, offline, on the
/// same package with the same flags, after the same checks of the scan crate graph (specification
/// 11 §6.8.1c). Cargo keeps what it checked in `work`, beside what a build compiled.
///
/// # Errors
///
/// As [`compile`]: [`NativeError::Rust`] when one of `crates` does not compile, with its
/// diagnostics, and [`NativeError::Toolchain`] otherwise.
pub(super) fn check(
    toolchain: &Toolchain,
    source: &str,
    target: Target,
    work: &Path,
    crates: Crates<'_>,
) -> Result<Vec<RustDiagnostic>, NativeError> {
    let package = write_package(toolchain, source, target, work, crates)?;
    let graph = check_graph(&package, toolchain, target)?;
    let cargo = &package.cargo;
    let flags = rust_flags(&package, toolchain, target);
    let mut command = cargo_command(&package, toolchain, "check");
    command
        .arg("--release")
        .args(module_selection(target))
        .args(["--message-format", "json"])
        .args(["--target", triple(target)]);
    if let Some(overrides) = toolchain
        .vendor
        .as_ref()
        .map(|vendor| vendor.join("build-scripts.toml"))
        .filter(|overrides| overrides.is_file())
    {
        command.arg("--config").arg(overrides);
    }
    command.env("CARGO_ENCODED_RUSTFLAGS", flags.join("\u{1f}"));
    let result = command
        .output()
        .map_err(|error| NativeError::Toolchain(format!("{}: {error}", cargo.display())))?;
    let messages = rust_messages::read(&result.stdout, &package.crates);
    if !result.status.success() {
        return Err(failure(messages, &result.stderr));
    }
    check_compiled(&package, &graph, &messages)?;
    Ok(messages.diagnostics)
}

/// The toolchain's `cargo` with its command `name` on `package`, offline, as the build runs it
/// (RU-75): in the toolchain's own home, with the toolchain's compiler, its report without colour
/// (RU-44), with the project's word on where crates come from and no other configuration, and with
/// none of the user's cargo settings from the environment: neither `CARGO` nor a `CARGO_`
/// variable, which cargo reads as configuration that would change what it builds (a release
/// profile's `CARGO_PROFILE_RELEASE_OVERFLOW_CHECKS`) or how it reports (`CARGO_TERM_QUIET`), and
/// none of [`USER_COMPILER_SETTINGS`].
fn cargo_command(package: &Package, toolchain: &Toolchain, name: &str) -> Command {
    // For its metadata cargo completes the joined lock, and every later command keeps it (RU-92).
    let lock = if name == "metadata" {
        "--offline"
    } else {
        "--frozen"
    };
    let mut command = Command::new(&package.cargo);
    command
        .current_dir(&package.runs_in)
        .args(["--color", NO_COLOUR])
        .args([name, lock, "--manifest-path"])
        .arg(cargo_path(&package.work.join("Cargo.toml")));
    // After the command's name, as every other `--config`: cargo reads none before it when one follows.
    for file in &package.configurations {
        command.arg("--config").arg(cargo_path(file));
    }
    for (name, _) in std::env::vars_os() {
        // Windows matches a variable's name in any case.
        let upper = name.to_string_lossy().to_ascii_uppercase();
        if upper == "CARGO"
            || upper.starts_with("CARGO_")
            || USER_COMPILER_SETTINGS.contains(&upper.as_str())
        {
            command.env_remove(&name);
        }
    }
    command
        .env("RUSTC", &toolchain.rustc)
        .env("CARGO_TARGET_DIR", package.work.join("target"))
        .env("CARGO_HOME", &toolchain.cargo_home);
    command
}

/// The scan crate graph of a build.
struct Graph {
    /// Cargo's metadata of the build's package for the module's target.
    metadata: serde_json::Value,
    /// The crates of the graph that the image lists, with the checksums of the package's `Cargo.lock`
    /// (RU-79).
    crates: Vec<RustCrate>,
}

/// The scan crate graph of `package` for `target`, which is refused where it breaks specification 48's
/// rules (RU-09, RU-20).
fn check_graph(
    package: &Package,
    toolchain: &Toolchain,
    target: Target,
) -> Result<Graph, NativeError> {
    let metadata = metadata(package, toolchain, target)?;
    let folders: Vec<&Path> = package.crates.iter().map(|krate| &*krate.folder).collect();
    let bindings = package.bindings.as_deref();
    let vendor = toolchain.vendor.as_deref();
    let errors = super::crate_graph::check(&metadata, &package.sdk, vendor, &folders, bindings);
    if !errors.is_empty() {
        return Err(NativeError::Compile(errors.join("\n")));
    }
    let listed = super::crate_graph::audited(&metadata, package.project(), bindings);
    let crates = super::crate_graph::image_crates(&listed, &package.lock()?)
        .map_err(NativeError::Compile)?;
    Ok(Graph { metadata, crates })
}

/// Refuses the build of `package`, whose compiler wrote `messages`, for the `unsafe` code that the
/// compiler read for a crate of the `graph` outside the SDK (RU-43).
fn check_compiled(
    package: &Package,
    graph: &Graph,
    messages: &rust_messages::Messages,
) -> Result<(), NativeError> {
    let errors = super::crate_graph::check_compiled(
        &graph.metadata,
        &package.sdk,
        package.bindings.as_deref(),
        &messages.compiled,
    );
    if errors.is_empty() {
        return Ok(());
    }
    Err(NativeError::Compile(errors.join("\n")))
}

/// The crates of the scan crate graph of `crates` for `target` that an advisory of the RustSec
/// database can name (specification 48 RU-79), each with its name and version: from cargo's
/// metadata of the build's package, which is written into `work` as the build writes it, with an
/// empty generated crate.
///
/// # Errors
///
/// [`NativeError::Toolchain`] when the toolchain has no cargo and SDK sources, a file cannot be
/// written, or cargo reads no metadata.
pub(super) fn graph_crates(
    toolchain: &Toolchain,
    target: Target,
    work: &Path,
    crates: Crates<'_>,
) -> Result<Vec<(String, String)>, NativeError> {
    let package = write_package(toolchain, "", target, work, crates)?;
    let metadata = metadata(&package, toolchain, target)?;
    let mut crates: Vec<(String, String)> =
        super::crate_graph::audited(&metadata, package.project(), package.bindings.as_deref())
            .into_iter()
            .map(|entry| (entry.name, entry.version))
            .collect();
    // A name and version from two sources is one crate to the advisories.
    crates.dedup();
    Ok(crates)
}

/// Cargo's metadata of `package` for `target`, as the build's cargo reads it (`cargo_command`). Cargo completes the
/// joined lock with the crates that lie in folders.
///
/// # Errors
///
/// [`NativeError::Toolchain`] with cargo's report, which names a crate that no lock pins or that does not fit, and
/// [`NativeError::Compile`] when cargo took a crate that no lock pins (RU-92).
fn metadata(
    package: &Package,
    toolchain: &Toolchain,
    target: Target,
) -> Result<serde_json::Value, NativeError> {
    let output = cargo_command(package, toolchain, "metadata")
        .args(["--format-version", "1"])
        .args(["--filter-platform", triple(target)])
        .output()
        .map_err(|error| NativeError::Toolchain(format!("{}: {error}", package.cargo.display())))?;
    if !output.status.success() {
        let report = String::from_utf8_lossy(&output.stderr);
        // The crate that needs what is missing, which cargo names with its folder.
        let needs =
            |krate: &&LinkedCrate| report.contains(&format!("({})", krate.folder.display()));
        let krate = package.crates.iter().find(needs).or(package.crates.first());
        let (folder, library) = krate.map_or((".", None), |krate| {
            (krate.label.as_str(), krate.library.as_deref())
        });
        let mut lines = vec![cargo_config::missing_crate(&report, folder, library)];
        lines.extend(package.joined.settled.iter().cloned());
        return Err(NativeError::Toolchain(lines.join("\n")));
    }
    crate_locks::check(&package.lock()?, &package.joined.text)
        .map_err(|errors| NativeError::Compile(errors.join("\n")))?;
    serde_json::from_slice(&output.stdout)
        .map_err(|error| NativeError::Toolchain(format!("cargo metadata: {error}")))
}

#[cfg(test)]
#[path = "cargo_build_tests.rs"]
mod tests;
