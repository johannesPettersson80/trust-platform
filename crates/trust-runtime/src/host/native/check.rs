//! The check of a project as the build checks it, without a program image (specification 11
//! §6.8.1c): its Structured Text with the build's front and generator for the target, the variables
//! its services may write against the program's tables, and its Rust crates, that of a project that
//! declares Rust POUs and those of its libraries, read as the build reads them and checked by the
//! toolchain's `cargo check` on the build's package.

use std::path::Path;

use super::assembly::{crate_build, front_of, write_layer_one};
use super::cargo_build::{self, Crates};
use super::prepare::{self, Generation};
use super::{
    front, generate_source_with_language, init, library_crates, library_families, library_layer,
    rust_pous, service_table, NativeError, Options, RustDiagnostic, Toolchain,
};
use crate::harness::SourceFile;

/// Checks the project in folder `project` from `sources`, its Structured Text, for the target of
/// `options` under the rules of `language`, as [`super::build_project_with_language`] builds it,
/// without an image: a project without a Rust crate needs no toolchain; one whose crate declares
/// Rust POUs also writes its layer 1, and it and one whose libraries have crates are checked by the
/// cargo of the toolchain that `toolchain` finds, in folder `work`, where cargo keeps what it checked.
/// The warnings of the project's crate come back.
///
/// # Errors
///
/// What the build refuses before it compiles: the sources' diagnostics and unsupported
/// constructs, the crates' findings and errors where they are ([`NativeError::Rust`]), a service's
/// path that no write may reach, as the build refuses it from its image (specification 48 RU-63),
/// and [`NativeError::Toolchain`] for a project with a crate when no toolchain with cargo and the
/// SDK's sources is found.
pub fn check_project_with_language(
    project: &Path,
    sources: &[SourceFile],
    options: &Options,
    language: trust_hir::Dialect,
    toolchain: impl FnOnce() -> Result<Toolchain, NativeError>,
    work: &Path,
) -> Result<Vec<RustDiagnostic>, NativeError> {
    let services = rust_pous::service_writes(project)
        .map_err(|message| NativeError::Compile(format!("trust.toml: {message}")))?;
    let crate_build = crate_build(project, options)?;
    let libraries = library_crates::read(project)?;
    let crates = Crates {
        project: crate_build.as_ref().map(|found| &found.project),
        libraries: &libraries,
    };
    let generation = Generation::for_target(options.target);
    if crates.is_empty() {
        if services.is_empty() {
            generate_source_with_language(sources, options, language)?;
        } else {
            let front = front::Front::analyze(sources, &[], language)?;
            init::check_declared_conversions(&front)?;
            let mut prepared = prepare::generate(&front, &[], generation, options.hooks)?;
            service_table::check_against_program(
                prepared.front,
                &mut prepared.model,
                &prepared.generated,
                options.target,
                &services,
            )?;
        }
        return Ok(Vec::new());
    }
    // The crates are checked in the build's work folder, which a build of the project does not
    // write meanwhile (specification 11 §6.8.1d).
    let _lock = super::lock_project_build(project).map_err(|error| {
        NativeError::Compile(format!("lock the build of {}: {error}", project.display()))
    })?;
    let krate = crate_build.as_ref().map(|found| &found.krate);
    let front = front_of(sources, &[], language, krate)?;
    let mut prepared = prepare::generate(&front, &[], generation, options.hooks)?;
    let (families, _) = library_families::of_program(&libraries, &front, &mut prepared.model)?;
    library_layer::add(
        &mut prepared.generated,
        &libraries,
        &families,
        generation.entry_abi,
    );
    write_layer_one(&front, &[], options, &prepared.generated, crates.project)?;
    let toolchain = toolchain().map_err(|error| {
        NativeError::Toolchain(format!(
            "the Rust crates of a project are checked with the toolchain's cargo (specification 11 \
             §6.8.1c): {error}"
        ))
    })?;
    let source = &prepared.generated.source;
    let warnings = cargo_build::check(&toolchain, source, options.target, work, crates)?;
    // The services' paths after the crates, as the build checks them once the module is compiled.
    service_table::check_against_program(
        prepared.front,
        &mut prepared.model,
        &prepared.generated,
        options.target,
        &services,
    )?;
    Ok(warnings)
}
