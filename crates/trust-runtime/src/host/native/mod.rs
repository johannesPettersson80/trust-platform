//! Compiled programs, the build (specification 44 §3 to §6): a project's Structured Text into a
//! typed Rust crate, the crate into a native module with the pinned Rust compiler, and the module
//! with its tables into a program image that every truST kernel runs where it lies.
//!
//! The steps: trust-hir checks the sources and the harness lowers their declarations (`front`);
//! every variable is laid out in its area (`model`, `types`); every POU's statements become Rust
//! (`lower`) and the crate is written around them (`emit`); the runtime's own initialization gives
//! the starting memory (`init`); the toolchain compiles and links the crate (`toolchain`), the
//! module is checked (`module`) and the image is written (`tables`).

mod addresses;
mod application;
mod assembly;
mod bindings;
mod build_lock;
pub mod bundle;
mod call_graph;
mod cargo_build;
pub(crate) mod cargo_config;
pub(crate) mod cargo_workspace;
mod check;
mod classes;
mod code_owners;
mod conversion_api;
mod crate_graph;
mod crate_locks;
mod crate_sources;
mod declared_shape;
mod dispatch;
mod emit;
mod entries;
mod fb_exit;
mod fb_init;
mod fb_reinit;
mod frame_init;
mod front;
mod init;
mod layers;
mod library_crates;
mod library_families;
mod library_layer;
mod located;
mod lower;
mod model;
mod module;
mod module_rules;
mod panics;
mod pointer_calls;
mod prepare;
mod recursion;
mod retain_map;
mod run;
mod rust_budget;
mod rust_messages;
pub mod rust_pous;
mod self_calls;
pub mod service_bindings;
mod service_table;
mod settings;
mod shared;
mod signing;
mod stack;
mod std_blocks;
mod tables;
mod toolchain;
mod tools;
mod types;
mod unsafe_code;
mod wasm;

use std::path::{Path, PathBuf};

use trust_hir::Dialect;

use crate::harness::SourceFile;
pub use application::{project_application, project_schedule};
use assembly::{build_sources, ProjectParts};
pub use bindings::write_bindings_with_language;
pub use build_lock::{lock_project_build, ProjectBuild, BUILD_LOCK_FILE};
pub use check::check_project_with_language;
pub use code_owners::CodeOwner;
pub use conversion_api::{
    build_project, build_with_conversions, check_project, generate_source_with_conversions,
    write_bindings,
};
pub(crate) use crate_locks::lock_of;
pub use declared_shape::declared_shape;
pub(crate) use library_crates::folders as library_crate_folders;
pub use run::{load, load_kept, on_program_stack, read_wall_clock_from, HostCode};
pub use rust_messages::{RustDiagnostic, RustSeverity};
pub use settings::{
    conversion_profile, debug_hooks, language_profile, settings_file_schema, signing_key_setting,
};
pub use signing::{
    computer_trusted_keys, config_folder, create_key, project_key, read_key, sign,
    trusted_key_text, trusted_keys_in, user_key,
};
pub use toolchain::{stack_frames, triple, Toolchain, ToolchainSource};
use trust_runtime_core::components::Unmet;
pub use trust_runtime_core::native::image::Target;
use trust_runtime_core::native::image::{Image, MemoryFigure};
pub use trust_runtime_core::native::program::{Device, NativeProgram, NoHooks, ScanHooks};
pub use trust_runtime_core::native::signature::TrustedKey;
pub use trust_runtime_services::cycle_step::assertion_json;
pub use trust_runtime_services::debug::sources::{fault_at, StatementAt};

/// The global the test build declares for the mark of a finished multi-cycle test (specification 22, "Multi-cycle tests"):
/// `TEST_FINISHED()` sets it, and the test runner reads it after each cycle. A project may not declare it itself.
pub const TEST_FINISHED_GLOBAL: &str = "TRUST_TEST_FINISHED";

/// The file of a project's program image for the computer that runs it, where the project kept
/// `program.stbc` (specification 44 §8.8, NX-15).
pub const PROGRAM_IMAGE_FILE: &str = "program.tpi";

/// The device this computer is to a compiled program (specification 44 §8.8, NX-15): its CPU, no
/// maximum for program memory, and the task stack, the statement budget and the wall clock of
/// [`DeviceDescriptor::hosted`](trust_runtime_core::deployment::DeviceDescriptor::hosted), with the
/// components of this runtime, trusting every signer, as the tools run the images they build; `None`
/// on a CPU that runs no program image.
#[must_use]
pub fn this_computer() -> Option<Device> {
    let computer =
        trust_runtime_core::deployment::DeviceDescriptor::hosted(crate::components::COMPONENTS);
    computer.native.map(|native| native.device(None, &computer))
}

/// [`this_computer`] as trust-runtime admits the program it is given (specification 44 §5.11): with
/// the keys of the computer's `device.toml`.
///
/// # Errors
///
/// [`NativeError::Signing`] when the computer's trusted keys cannot be read.
pub fn runtime_device() -> Result<Option<Device>, NativeError> {
    let trusted_keys = computer_trusted_keys()?;
    Ok(this_computer().map(|device| Device {
        trusted_keys,
        ..device
    }))
}

/// Admits `image` on this computer as trust-runtime admits the program it is given at its start
/// (specification 44 §10.2, §8.8): this computer's device, with the keys of its `device.toml`.
///
/// # Errors
///
/// [`NativeError::Image`] on a CPU that runs no program image and for an image the device refuses,
/// and [`NativeError::Signing`] when the computer's trusted keys cannot be read.
pub fn admit_on_this_computer(image: &[u8]) -> Result<(), NativeError> {
    let device = runtime_device()?
        .ok_or_else(|| NativeError::Image(String::from("this computer's CPU runs none")))?;
    trust_runtime_core::native::program::admit(image, &device)
        .map_err(|refusal| NativeError::Image(format!("refused: {refusal}")))?;
    Ok(())
}

/// Refuses `image` for the resource `configured`, the name a computer's `runtime.toml` gives, when
/// the image's program declares another `RESOURCE` in its `CONFIGURATION`, compared without regard
/// to case: an image runs the resource it was built from (specification 10 §4.7, specification 44
/// §5.2). A program that declares no `CONFIGURATION`, or the legacy placeholder named `RESOURCE`,
/// runs under the name it is given.
///
/// # Errors
///
/// [`crate::error::RuntimeError::InvalidConfig`] naming both resources;
/// [`crate::error::RuntimeError::InvalidBundle`] for an image that does not parse.
pub fn check_resource(image: &[u8], configured: &str) -> Result<(), crate::error::RuntimeError> {
    use crate::error::RuntimeError;
    let parsed = Image::parse(image)
        .map_err(|error| RuntimeError::InvalidBundle(error.to_string().into()))?;
    match parsed.resource_name() {
        Some(declared)
            if !declared.eq_ignore_ascii_case(configured)
                && !declared.eq_ignore_ascii_case("RESOURCE") =>
        {
            Err(RuntimeError::InvalidConfig(
                format!(
                    "resource '{configured}' of runtime.toml is not the RESOURCE the program \
                     declares ('{declared}')"
                )
                .into(),
            ))
        }
        _ => Ok(()),
    }
}

/// The target `name` names: a device, a CPU, a Rust target triple or `host`, this computer's CPU
/// (specification 44 §4.4); `None` for a name that names none.
#[must_use]
pub fn target_named(name: &str) -> Option<Target> {
    match name.to_ascii_lowercase().as_str() {
        "host" => Target::this_cpu(),
        "wasm" | bundle::WASM_TARGET => Some(Target::Wasm),
        "esp32c6" | "esp32-c6" | "riscv32imac" | "riscv32imac-unknown-none-elf" => {
            Some(Target::Rv32imac)
        }
        "stm32u5a9" | "thumbv8m" | "thumbv8m.main-none-eabihf" => Some(Target::ThumbV8mMainHf),
        "x86_64" | "x86-64" | "x86_64-unknown-linux-gnu" | "x86_64-pc-windows-msvc" => {
            Some(Target::X86_64)
        }
        "aarch64" | "arm64" | "aarch64-unknown-linux-gnu" | "aarch64-apple-darwin" => {
            Some(Target::Aarch64)
        }
        "armv7" | "armhf" | "armv7-unknown-linux-gnueabihf" => Some(Target::Armv7),
        _ => None,
    }
}

/// The build target of a runtime on `platform` (specification 11, `status`): a device's board name,
/// or the `<arch>` of a computer's `<os>-<arch>`, when the build knows it (specification 44 §4.4),
/// where `arm`, Rust's name of 32-bit ARM, names the ARMv7 target; `None` for any other platform.
/// `host` names the building computer's own CPU, never the runtime's.
#[must_use]
pub fn target_of_platform(platform: &str) -> Option<&str> {
    let known = |name: &str| !name.eq_ignore_ascii_case("host") && target_named(name).is_some();
    if known(platform) {
        return Some(platform);
    }
    let (_, arch) = platform.split_once('-')?;
    // The only computer target of 32-bit ARM is ARMv7's, which no name `arm` gives: on its own,
    // `arm` could as well mean the STM32U5A9's Cortex-M33.
    let arch = if arch.eq_ignore_ascii_case("arm") {
        "armv7"
    } else {
        arch
    };
    known(arch).then_some(arch)
}

/// Where a construct is in the sources, as a check's issue names it (specification 11 §6.8.1c): the
/// source's label, and the 1-based line and column of the construct's first token, the column
/// counted in UTF-16 code units.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourcePlace {
    /// The source's label: its path relative to the project, or `file_<n>` without one.
    pub file: String,
    /// The line, 1-based.
    pub line: u32,
    /// The column, 1-based, in UTF-16 code units.
    pub column: u32,
}

/// A project's Rust crate that does not compile (specification 48 RU-44).
#[derive(Debug, Clone)]
pub struct RustFailure {
    /// The compiler's report, in cargo's order, then cargo's own lines.
    pub report: String,
    /// The errors and warnings of the crate that have a place in its files, at least one error.
    pub diagnostics: Vec<RustDiagnostic>,
}

/// Why a project cannot be compiled.
#[derive(Debug)]
pub enum NativeError {
    /// The sources have errors, or a declaration the build needs is missing.
    Compile(String),
    /// The sources have the errors trust-hir reports, each where it is (specification 11
    /// §6.8.1c).
    Sources(crate::harness::CompileError),
    /// A construct the generator does not compile yet: a build error, never a fallback
    /// (specification 44 NX-09).
    Unsupported {
        /// The construct.
        construct: String,
        /// Where it is in the sources; none for a construct of the declarations that the build
        /// works out without a place, such as an instance's `FB_init` arguments.
        at: Option<SourcePlace>,
    },
    /// More than one construct the generator does not compile yet, each an
    /// [`NativeError::Unsupported`], in the order of their places: the build goes on after each
    /// one to find the others (specification 11 §6.8.1c).
    AllUnsupported(Vec<NativeError>),
    /// The Rust toolchain is missing a part or failed.
    Toolchain(String),
    /// This release's toolchain is not installed and `TRUST_TOOLCHAIN` names none (specification 44
    /// §4.6): one sentence that names the toolchain and what installs it.
    ToolchainNotInstalled(String),
    /// The project's Rust crate does not compile (specification 48 RU-44).
    Rust(RustFailure),
    /// The linked module has something a module must not have.
    Module(String),
    /// The image could not be written or does not read back.
    Image(String),
    /// The program needs a component that this computer's runtime does not implement (specification 44
    /// §10.2, step 5).
    Component(Unmet),
    /// The project's settings file cannot be read, or its build setting is not one the build takes
    /// (specification 44 §13.2).
    Settings(String),
    /// A signing key cannot be read or made, or the computer's trusted keys cannot be read
    /// (specification 44 §5.11).
    Signing(String),
}

impl std::fmt::Display for NativeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Compile(message) => f.write_str(message),
            Self::Sources(error) => write!(f, "{error}"),
            Self::Unsupported {
                construct,
                at: Some(place),
            } => write!(
                f,
                "{construct} is not compiled yet ({}:{}; specification 44 NX-09)",
                place.file, place.line
            ),
            Self::Unsupported {
                construct,
                at: None,
            } => write!(
                f,
                "{construct} is not compiled yet (the declarations; specification 44 NX-09)"
            ),
            Self::AllUnsupported(each) => {
                for (index, refusal) in each.iter().enumerate() {
                    if index > 0 {
                        f.write_str("\n")?;
                    }
                    write!(f, "{refusal}")?;
                }
                Ok(())
            }
            Self::Toolchain(message) => write!(f, "the Rust toolchain: {message}"),
            Self::ToolchainNotInstalled(advice) => f.write_str(advice),
            Self::Rust(failure) => write!(f, "the program's Rust code: {}", failure.report),
            Self::Module(message) => write!(f, "the compiled module: {message}"),
            Self::Image(message) => write!(f, "the program image: {message}"),
            Self::Component(unmet) => write!(f, "the program image: {unmet}"),
            Self::Settings(message) => write!(f, "the project's settings: {message}"),
            Self::Signing(message) => write!(f, "the signature: {message}"),
        }
    }
}

impl std::error::Error for NativeError {}

impl NativeError {
    /// A construct of the declarations the generator does not compile yet.
    pub(crate) fn unsupported(construct: String) -> Self {
        Self::Unsupported {
            construct,
            at: None,
        }
    }

    /// Whether this error is a construct that the generator does not compile yet, or several.
    pub(crate) fn is_unsupported(&self) -> bool {
        matches!(self, Self::Unsupported { .. } | Self::AllUnsupported(_))
    }

    /// The error of the constructs `refused` that one build met, none of them compiled yet: the
    /// one construct as it is, or every one in the order of their places, a construct without a
    /// place last (specification 11 §6.8.1c). `refused` holds errors for which
    /// [`NativeError::is_unsupported`] is true; `None` when it is empty.
    pub(crate) fn refusals(refused: Vec<NativeError>) -> Option<Self> {
        let mut each: Vec<NativeError> = refused
            .into_iter()
            .flat_map(|error| match error {
                Self::AllUnsupported(inner) => inner,
                other => vec![other],
            })
            .collect();
        each.sort_by(|a, b| place_order(a).cmp(&place_order(b)));
        match each.len() {
            0 => None,
            1 => each.pop(),
            _ => Some(Self::AllUnsupported(each)),
        }
    }
}

/// Where `error` sorts among the constructs one build did not compile: by its place, and after
/// every place when it has none.
fn place_order(error: &NativeError) -> (bool, &str, u32, u32) {
    match error {
        NativeError::Unsupported {
            at: Some(place), ..
        } => (false, place.file.as_str(), place.line, place.column),
        _ => (true, "", 0, 0),
    }
}

/// How to build.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// The CPU the module is for.
    pub target: Target,
    /// Whether every statement calls the statement hook, a debug image (specification 44 §13.2);
    /// without the hooks the build is a release image, which says so in its header and cannot be
    /// debugged.
    pub hooks: bool,
}

/// A built program.
pub struct Build {
    /// The program image, `TRSTI001`.
    pub image: Vec<u8>,
    /// The program instances by their number in the image, which
    /// [`NativeProgram::run_instance`] takes.
    pub instances: Vec<String>,
    /// The program type of each instance, in the order of [`Build::instances`]: a bench finds a
    /// Rust program's instances by it (specification 48 RU-48).
    pub instance_types: Vec<String>,
    /// The generated crate.
    pub source: String,
    /// The memory figure the image carries.
    pub figure: MemoryFigure,
    /// The name of the `RESOURCE` the program declares; `None` for a program without a
    /// `CONFIGURATION`, which runs under the name its project gives it (specification 11 §6.7.1).
    pub resource: Option<smol_str::SmolStr>,
    /// What the build warns of: a task whose Rust code may take longer than its interval, or that
    /// calls a Rust POU in a loop without a bound (specification 48 RU-47), and a member of the
    /// program's own that has the name of one that library code uses (RU-93).
    pub warnings: Vec<String>,
    /// What the build warns of at a place in the sources: a socket block's literal address that
    /// the project's `runtime.toml` does not allow (specification 49 §8 item 5); none for a
    /// project without `runtime.toml`.
    pub source_warnings: Vec<crate::harness::SourceDiagnostic>,
    /// The compiler's warnings of the project's Rust crate, each where it is (specification 48
    /// RU-44); none for a project without a crate.
    pub crate_warnings: Vec<RustDiagnostic>,
    /// The crates of the image's crate table (specification 44 §5.12, specification 48 RU-79);
    /// none for a project without a crate.
    pub crates: Vec<trust_runtime_core::deployment::RustCrate>,
    /// The bytes of the library area, which a device keeps beside the memory of the figure
    /// (specification 44 §10.4); 0 without library code.
    pub library_area: u32,
    /// The block families that the image holds, in the order in which the kernel runs them
    /// (specification 44 §8.11).
    pub families: Vec<BuiltFamily>,
    /// The bytes of the functions in the image's code, by their owners (specification 52 RC-61).
    pub code_owners: std::collections::BTreeMap<CodeOwner, u64>,
}

/// A block family of a library that a built image holds (specification 44 NX-23).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuiltFamily {
    /// The library's name.
    pub library: String,
    /// The family's name.
    pub name: String,
    /// How many of its blocks the program has.
    pub instances: usize,
    /// The longest that one call of its exchange may take, in nanoseconds, which counts in the work
    /// of every task (specification 48 RU-96).
    pub exchange_ns: u64,
    /// The longest that one call of its operation may take, beside the tasks.
    pub operation_ns: u64,
    /// The longest that one call of its lifecycle may take, at a stop, a restart or an online change.
    pub lifecycle_ns: u64,
}

impl BuiltFamily {
    fn of(family: &library_families::ProgramFamily<'_>) -> Self {
        let declared = &family.declared.family;
        Self {
            library: family.library.to_string(),
            name: declared.name.clone(),
            instances: family.instances.len(),
            exchange_ns: declared.budget.exchange_ns,
            operation_ns: declared.budget.operation_ns,
            lifecycle_ns: declared.budget.lifecycle_ns,
        }
    }
}

/// The generated crate of `sources`, without compiling it.
///
/// # Errors
///
/// [`NativeError`] for sources with errors or a construct the generator does not compile.
pub fn generate_source(sources: &[SourceFile], options: &Options) -> Result<String, NativeError> {
    generate_source_with_language(sources, options, Dialect::Iec)
}

/// The generated crate of `sources` as [`generate_source`] writes it, with the rules of
/// `language`, selected by the project's `vendor_profile` (specification 07 §2.10).
///
/// # Errors
///
/// As [`generate_source`].
pub fn generate_source_with_language(
    sources: &[SourceFile],
    options: &Options,
    language: trust_hir::Dialect,
) -> Result<String, NativeError> {
    let front = front::Front::analyze(sources, &[], language)?;
    init::check_declared_conversions(&front)?;
    let prepared = prepare::generate(
        &front,
        &[],
        prepare::Generation::for_target(options.target),
        options.hooks,
    )?;
    Ok(prepared.generated.source)
}

/// Builds the program image of `sources` with `toolchain`, working in folder `work`.
///
/// # Errors
///
/// [`NativeError`] naming the step that failed.
pub fn build(
    sources: &[SourceFile],
    options: &Options,
    toolchain: &Toolchain,
    work: &Path,
) -> Result<Build, NativeError> {
    build_with_tests(sources, &[], options, toolchain, work)
}

/// The header's hash of `sources` (specification 44 §5.2): the SHA-256 of each source's label, a
/// zero byte, its text and a zero byte, in the order of the labels, so that the same sources give
/// the same hash on every computer.
#[must_use]
pub fn sources_hash(sources: &[SourceFile]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let mut labelled: Vec<(&str, &str)> = sources
        .iter()
        .map(|source| (source.path.as_deref().unwrap_or(""), source.text.as_str()))
        .collect();
    labelled.sort_unstable();
    let mut hasher = Sha256::new();
    for (label, text) in labelled {
        hasher.update(label.as_bytes());
        hasher.update([0]);
        hasher.update(text.as_bytes());
        hasher.update([0]);
    }
    hasher.finalize().into()
}

/// Builds the program image of `sources` as [`build`] does, with each of the test programs `tests`
/// as an instance of its name that no task runs, for `trust-dev test` (specification 13).
///
/// # Errors
///
/// [`NativeError`] naming the step that failed.
pub fn build_with_tests(
    sources: &[SourceFile],
    tests: &[smol_str::SmolStr],
    options: &Options,
    toolchain: &Toolchain,
    work: &Path,
) -> Result<Build, NativeError> {
    build_with_language(sources, tests, options, Dialect::Iec, toolchain, work)
}

/// Builds the program image of `sources` as [`build_with_tests`] does, with the rules of
/// `language`, selected by the project's `vendor_profile` (specification 07 §2.10), which the image's header
/// records (specification 44 §5.2).
///
/// # Errors
///
/// [`NativeError`] naming the step that failed.
pub fn build_with_language(
    sources: &[SourceFile],
    tests: &[smol_str::SmolStr],
    options: &Options,
    language: trust_hir::Dialect,
    toolchain: &Toolchain,
    work: &Path,
) -> Result<Build, NativeError> {
    let parts = ProjectParts::default();
    build_sources(sources, tests, options, language, toolchain, work, parts)
}

/// The module targets whose scan crate graphs the audit reads (specification 44 §4.4).
const AUDITED_TARGETS: [Target; 6] = [
    Target::Rv32imac,
    Target::ThumbV8mMainHf,
    Target::X86_64,
    Target::Aarch64,
    Target::Armv7,
    Target::Wasm,
];

/// The crates of the scan crate graph of the project in folder `project` that an advisory of the
/// RustSec database can name (specification 48 RU-79), each with its name and version, once, in
/// order: for every module target, from cargo's metadata of the build's package as the build reads
/// it, every crate but the project's crate and the packages the build generates. The build's
/// package for each target is written into `work`, in a folder named after the target's triple.
/// `None` when the project's build compiles no crate: none of its libraries has one, and it has none
/// itself, or one that declares no Rust POU.
///
/// # Errors
///
/// [`NativeError::Compile`] when the crate's sources or `trust.toml` cannot be read, or the crate
/// calls Structured Text and its bindings are not written (RU-39); [`NativeError::Toolchain`] as
/// the build's cargo fails.
pub fn scan_crate_graph(
    project: &Path,
    toolchain: &Toolchain,
    work: &Path,
) -> Result<Option<Vec<(String, String)>>, NativeError> {
    let krate = rust_pous::read(project).map_err(|errors| {
        let lines: Vec<String> = errors.iter().map(ToString::to_string).collect();
        NativeError::Compile(lines.join("\n"))
    })?;
    let libraries = library_crates::read(project)?;
    let krate = krate.filter(|krate| !krate.pous.is_empty() || !libraries.is_empty());
    let bindings = krate
        .as_ref()
        .filter(|krate| !krate.structured_text.is_empty())
        .map(|_| project.join(rust_pous::BINDINGS_FOLDER));
    if bindings
        .as_ref()
        .is_some_and(|folder| !folder.join("Cargo.toml").is_file())
    {
        return Err(NativeError::Compile(format!(
            "the crate calls Structured Text and {} is not written: run `trust-dev rust \
             declarations` or build the project first (specification 48 RU-39)",
            rust_pous::BINDINGS_FOLDER
        )));
    }
    let project_crate =
        krate.map(|krate| cargo_build::ProjectCrate::of(project, &krate, bindings, false));
    let linked = cargo_build::Crates {
        project: project_crate.as_ref(),
        libraries: &libraries,
    };
    if linked.is_empty() {
        return Ok(None);
    }
    let mut crates = std::collections::BTreeSet::new();
    for target in AUDITED_TARGETS {
        crates.extend(cargo_build::graph_crates(
            toolchain,
            target,
            &work.join(triple(target)),
            linked,
        )?);
    }
    Ok(Some(crates.into_iter().collect()))
}

/// Builds the program image of the project in folder `project` from `sources`, its Structured
/// Text, as [`build_with_language`] does, with the project's Rust crate when it declares Rust
/// POUs and those of its libraries (specification 48 §9.1): the committed declarations must be what
/// the project's crate declares (RU-24), and the toolchain's cargo builds the program's module with
/// the crates (§9.3).
/// Every project's committed heartbeats of its services must be what its `trust.toml` declares
/// (RU-63), whether it has a crate or not.
///
/// # Errors
///
/// [`NativeError`] naming the step that failed: the crate's errors where they are, generated files
/// that are out of date, and those of [`build_with_language`].
pub fn build_project_with_language(
    project: &Path,
    sources: &[SourceFile],
    tests: &[smol_str::SmolStr],
    options: &Options,
    language: trust_hir::Dialect,
    toolchain: &Toolchain,
    work: &Path,
) -> Result<Build, NativeError> {
    let _build = ProjectBuild::lock(project)?;
    let parts = ProjectParts::read(project, options, Some(&[]))?;
    build_sources(sources, tests, options, language, toolchain, work, parts)
}

/// Builds an image for `trust-dev test` or `trust-dev rust bench`. Even a bench with only
/// Rust programs needs no prior measurements (specification 48 RU-48).
///
/// # Errors
///
/// As for [`build_project_with_language`].
pub fn build_project_for_tests(
    project: &Path,
    sources: &[SourceFile],
    tests: &[smol_str::SmolStr],
    options: &Options,
    language: trust_hir::Dialect,
    toolchain: &Toolchain,
    work: &Path,
) -> Result<Build, NativeError> {
    let _build = ProjectBuild::lock(project)?;
    let parts = ProjectParts::read(project, options, None)?;
    build_sources(sources, tests, options, language, toolchain, work, parts)
}

impl ProjectBuild<'_> {
    /// Builds under the lock the caller holds, including while cargo reads the generated bindings.
    pub(crate) fn build(
        &self,
        sources: &[SourceFile],
        folders: &[PathBuf],
        options: &Options,
        language: trust_hir::Dialect,
        toolchain: &Toolchain,
        work: &Path,
    ) -> Result<Build, NativeError> {
        let parts = ProjectParts::read(self.project, options, Some(folders))?;
        build_sources(sources, &[], options, language, toolchain, work, parts)
    }
}

/// Where the build of an isolated run finds the project's Rust code (protocol annex E8.2).
pub(crate) struct IsolatedRun<'p> {
    /// The project's folder.
    pub(crate) project: &'p Path,
    /// The folder with the files of its crate; none for a project without one.
    pub(crate) copy: Option<&'p Path>,
    /// The project's own text of each manifest and configuration whose paths the copy made absolute.
    pub(crate) originals: std::collections::BTreeMap<std::path::PathBuf, String>,
    /// Whether its libraries have crates, which are read where they lie.
    pub(crate) libraries: bool,
}

/// Builds the program of the isolated run `run` from `sources` as [`build_project_with_language`] does.
///
/// # Errors
///
/// Those of [`build_project_with_language`].
pub(crate) fn build_isolated_run(
    run: IsolatedRun<'_>,
    sources: &[SourceFile],
    options: &Options,
    language: Dialect,
    toolchain: &Toolchain,
    work: &Path,
) -> Result<Build, NativeError> {
    let _build = run.copy.map(ProjectBuild::lock).transpose()?;
    let parts = ProjectParts::of_isolated_run(run, options)?;
    build_sources(sources, &[], options, language, toolchain, work, parts)
}

#[cfg(test)]
#[path = "native_error_tests.rs"]
mod native_error_tests;
