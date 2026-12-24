//! The steps of a build, from what the project holds to its program image (specification 44 §3.1;
//! specification 48 §9): the project's Rust crate and those of its libraries, the generated crate, the
//! budgets of its Rust code, the linked module and the tables.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use trust_hir::Dialect;
use trust_runtime_core::deployment::RustCrate as ImageCrate;
use trust_runtime_core::native::image::{Image, ImageWriter, SectionId};

use crate::harness::SourceFile;

use super::call_graph::{self, Function};
use super::cargo_build::{Compiled, Crates, ProjectCrate};
use super::code_owners::{self, SizedFunction};
use super::emit::Generated;
use super::library_crates::{self, LibraryCrate};
use super::library_families::{self, ProgramFamily};
use super::library_layer;
use super::model::Model;
use super::module::Module;
use super::module_rules::{self, RustCode};
use super::prepare::Generation;
use super::stack::Chains;
use super::{
    cargo_build, emit, front, init, module, prepare, rust_budget, rust_pous, service_table,
    settings, sources_hash, stack_frames, tables, triple, wasm, Build, BuiltFamily, IsolatedRun,
    NativeError, Options, Target, Toolchain,
};

/// What a build takes from the project beyond its Structured Text; nothing of a project without a
/// folder.
#[derive(Default)]
pub(super) struct ProjectParts<'a> {
    /// Its Rust crate, when the build takes it ([`crate_build`]).
    crate_build: Option<CrateBuild>,
    /// The crates of its libraries (specification 48 RU-90).
    libraries: Vec<LibraryCrate>,
    /// The Rust POUs' budgets for the build's target (specification 48 RU-46), and whether the
    /// deployment's profile is `production`, which makes RU-47's findings errors.
    timing: rust_pous::Timing,
    /// The source selection to measure in production. Test and bench images need no measurements.
    measurement_folders: Option<&'a [PathBuf]>,
    /// The variables that its services may write (specification 48 §9, RU-63).
    services: Vec<rust_pous::ServiceWrites>,
    /// Its `[build] embed_source`; none for its target's default (specification 44 §5.3).
    embed_source: Option<bool>,
    /// The lists of its `runtime.toml`; none without one (specification 49 §3).
    sockets: Option<trust_runtime_core::sockets::SocketAllowList>,
}

/// The Rust crate a build compiles with the program, and the crate cargo links (specification 48
/// §9).
pub(super) struct CrateBuild {
    /// The folder the compiler's source paths refer to, also for an isolated copy.
    origin: PathBuf,
    /// The project's own text of each file that the copy of an isolated run changed (RU-48).
    originals: BTreeMap<PathBuf, String>,
    pub(super) project: ProjectCrate,
    pub(super) krate: rust_pous::RustCrate,
}

impl<'a> ProjectParts<'a> {
    /// What a build for `options` takes from the project in folder `project`.
    ///
    /// # Errors
    ///
    /// Those of [`crate_build`] and of [`library_crates::read`], and [`NativeError::Compile`] for a file
    /// of the project's settings that does not read.
    pub(super) fn read(
        project: &Path,
        options: &Options,
        measurement_folders: Option<&'a [PathBuf]>,
    ) -> Result<Self, NativeError> {
        Self::with_libraries(
            project,
            options,
            library_crates::read(project)?,
            measurement_folders,
        )
    }

    /// [`Self::read`] with the crates `libraries`.
    fn with_libraries(
        project: &Path,
        options: &Options,
        libraries: Vec<LibraryCrate>,
        measurement_folders: Option<&'a [PathBuf]>,
    ) -> Result<Self, NativeError> {
        let crate_build = crate_build(project, options, &libraries)?;
        let services = rust_pous::service_writes(project)
            .map_err(|message| NativeError::Compile(format!("trust.toml: {message}")))?;
        let krate = crate_build.as_ref().map(|found| &found.krate);
        // Only Rust code has a timing.
        let timing = if krate.is_some() || !libraries.is_empty() {
            rust_pous::timing(project, triple(options.target), krate)
                .map_err(NativeError::Compile)?
        } else {
            rust_pous::Timing::default()
        };
        Ok(Self {
            crate_build,
            libraries,
            timing,
            measurement_folders,
            services,
            embed_source: settings::embed_source(project)?,
            sockets: crate::socket_literals::allow_list(project),
        })
    }

    /// What the build of the isolated run `run` takes.
    ///
    /// # Errors
    ///
    /// Those of [`Self::read`].
    pub(super) fn of_isolated_run(
        run: IsolatedRun<'_>,
        options: &Options,
    ) -> Result<Self, NativeError> {
        let libraries = if run.libraries {
            library_crates::read(run.project)?
        } else {
            Vec::new()
        };
        let Some(copy) = run.copy else {
            let timing = if run.libraries {
                rust_pous::timing(run.project, triple(options.target), None)
                    .map_err(NativeError::Compile)?
            } else {
                rust_pous::Timing::default()
            };
            return Ok(Self {
                timing,
                libraries,
                ..Self::default()
            });
        };
        let mut parts = Self::with_libraries(copy, options, libraries, Some(&[]))?;
        if let Some(found) = &mut parts.crate_build {
            found.origin = run.project.to_path_buf();
            found.originals = run.originals;
        }
        Ok(parts)
    }

    /// The compiler holds the selected Structured Text in memory, but reads the crate from disk.
    fn production_code(
        &self,
        sources: &[SourceFile],
        target: Target,
    ) -> Result<Option<String>, NativeError> {
        let Some(found) = &self.crate_build else {
            return Ok(None);
        };
        if !self.timing.production || self.measurement_folders.is_none() {
            return Ok(None);
        }
        let libraries = self
            .libraries
            .iter()
            .map(|lib| lib.folder.clone())
            .collect();
        rust_pous::measured::image_code(
            &found.project.root,
            &found.origin,
            triple(target),
            sources,
            libraries,
            &found.originals,
        )
        .map(Some)
        .map_err(NativeError::Compile)
    }
}

/// The project's Rust crate in folder `project` as a build for `options` takes it (specification 48
/// §9.1): its services' heartbeats are what `trust.toml` declares (RU-63), its committed declarations
/// what its sources declare (RU-24), and its own rules hold (RU-08). None for a project without a crate,
/// or whose crate declares no Rust POU: beside the crates `libraries` that one counts too, since its lock
/// settles what theirs do not agree about (RU-92).
///
/// # Errors
///
/// [`NativeError::Compile`] with each finding.
pub(super) fn crate_build(
    project: &Path,
    options: &Options,
    libraries: &[LibraryCrate],
) -> Result<Option<CrateBuild>, NativeError> {
    let layout = rust_pous::layout(project)
        .map_err(|message| NativeError::Compile(format!("trust.toml: {message}")))?;
    rust_pous::check_services(project, &layout).map_err(NativeError::Compile)?;
    let krate = rust_pous::read(project).map_err(|errors| {
        let lines: Vec<String> = errors.iter().map(ToString::to_string).collect();
        NativeError::Compile(lines.join("\n"))
    })?;
    let Some(krate) = krate else {
        return Ok(None);
    };
    rust_pous::check_declarations(project, &krate).map_err(NativeError::Compile)?;
    if krate.pous.is_empty() && libraries.is_empty() {
        return Ok(None);
    }
    // The crate's own rules hold before anything compiles (specification 48 RU-08).
    rust_pous::check_crate(project, &krate.layout, &krate.root).map_err(|errors| {
        let lines: Vec<String> = errors.iter().map(ToString::to_string).collect();
        NativeError::Compile(lines.join("\n"))
    })?;
    let bindings =
        (!krate.structured_text.is_empty()).then(|| project.join(rust_pous::BINDINGS_FOLDER));
    Ok(Some(CrateBuild {
        origin: project.to_path_buf(),
        originals: BTreeMap::new(),
        project: ProjectCrate::of(project, &krate, bindings, options.hooks),
        krate,
    }))
}

/// Writes layer 1, the Structured Text that the project's crate `project` calls, where the crate's
/// manifest names it, when `generated` has one: one text for every target and image (specification
/// 48 RU-39), so the other image's module too.
///
/// # Errors
///
/// [`NativeError`] of the other image's generation or of the write.
pub(super) fn write_layer_one(
    front: &front::Front,
    tests: &[smol_str::SmolStr],
    options: &Options,
    generated: &Generated,
    project: Option<&ProjectCrate>,
) -> Result<(), NativeError> {
    let (
        Some(layer_one),
        Some(ProjectCrate {
            bindings: Some(folder),
            ..
        }),
    ) = (&generated.layer_one, project)
    else {
        return Ok(());
    };
    let other = generated_as(front, tests, options.target, !options.hooks)?;
    let other = other
        .layer_one
        .map(|other| other.module)
        .unwrap_or_default();
    let (release, debug) = if options.hooks {
        (&other, &layer_one.module)
    } else {
        (&layer_one.module, &other)
    };
    let library = emit::layer_one_library(release, debug, &layer_one.bindings);
    cargo_build::write_layer_one(folder, &library)
}

/// The `sources` checked and lowered under the language rules `language`, with the project's crate
/// `krate`, when there is one: how the generated code calls its Rust POUs, builds its structures
/// and which Structured Text it calls (specification 48 §9).
pub(super) fn front_of(
    sources: &[SourceFile],
    tests: &[smol_str::SmolStr],
    language: Dialect,
    krate: Option<&rust_pous::RustCrate>,
) -> Result<front::Front, NativeError> {
    // The OpenOT authoring of annotated variables is compiled with the program, and a build whose
    // authoring does not validate fails (specification 27 §10.3, §10.4); the header's hash is of
    // the sources as written.
    let instrumented = crate::openot_authoring::try_instrument_source_files(sources)
        .map_err(|error| NativeError::Compile(format!("OpenOT authoring: {error}")))?;
    let links = krate.map(rust_pous::links).unwrap_or_default();
    let mut front = front::Front::analyze_with_rust(&instrumented, tests, language, links)?;
    if let Some(krate) = krate {
        front.rust_structures = rust_pous::structure_paths(krate);
        front.structured_text.clone_from(&krate.structured_text);
    }
    init::check_declared_conversions(&front)?;
    Ok(front)
}

/// The generated crate of the checked `front` for `target`, with the debugger's hooks when `hooks`,
/// generated on a model of its own, so that what one generation records stays the build's.
pub(super) fn generated_as(
    front: &front::Front,
    tests: &[smol_str::SmolStr],
    target: Target,
    hooks: bool,
) -> Result<Generated, NativeError> {
    let generation = Generation::for_target(target);
    Ok(prepare::generate(front, tests, generation, hooks)?.generated)
}

/// Builds the program image of `sources` under the language rules `language`, with what the project
/// holds beside them.
pub(super) fn build_sources(
    sources: &[SourceFile],
    tests: &[smol_str::SmolStr],
    options: &Options,
    language: Dialect,
    toolchain: &Toolchain,
    work: &Path,
    parts: ProjectParts<'_>,
) -> Result<Build, NativeError> {
    let krate = parts.crate_build.as_ref().map(|found| &found.krate);
    let project = parts.crate_build.as_ref().map(|found| &found.project);
    let front = front_of(sources, tests, language, krate)?;
    let generation = Generation::for_target(options.target);
    let mut prepared = prepare::generate(&front, tests, generation, options.hooks)?;
    let program_entries = prepared.generated.entries.len();
    let (families, mut warnings) =
        library_families::of_program(&parts.libraries, &front, &mut prepared.model)?;
    library_layer::add(
        &mut prepared.generated,
        &parts.libraries,
        &families,
        generation.entry_abi,
    );
    write_layer_one(&front, tests, options, &prepared.generated, project)?;
    let checked = parts.production_code(sources, options.target)?;
    warnings.extend(rust_work(
        &front,
        &prepared.model,
        &parts,
        &families,
        options.target,
        checked.as_deref(),
    )?);
    // A debug image's Rust POUs with their budgets for the build's target, in the order of the
    // Rust POU table, by which its generated code names their records (specification 44 §5.13).
    let rust_pous = match krate {
        Some(krate) if options.hooks => rust_pous::table(krate, &parts.timing)?,
        _ => Vec::new(),
    };
    let memory = prepared.starting_memory()?;
    let symbols: Vec<String> = prepared
        .generated
        .entries
        .iter()
        .map(|entry| entry.symbol.clone())
        .collect();
    let crates = Crates {
        project,
        libraries: &parts.libraries,
    };
    let rust = (krate.is_some() || !families.is_empty()).then_some(RustCode {
        project: krate,
        libraries: &parts.libraries,
        families: &families,
    });
    let (linked, crate_warnings, crates) = link(
        toolchain,
        &mut prepared.generated,
        options.target,
        &symbols,
        work,
        crates,
        rust,
    )?;
    if checked.is_some() && parts.production_code(sources, options.target)? != checked {
        return Err(NativeError::Compile(
            "the project's code changed while it was built. Please build again.".into(),
        ));
    }
    let program = symbols.iter().take(program_entries).map(String::as_str);
    let stack = linked.chains.figure(program)?;
    let figures = library_layer::figures(&linked.records, &linked.chains, families.len())?;
    let code_owners = {
        let files = &prepared.model.function_files;
        let file = |function: &str| Some(front.sources[*files.get(function)?].label.clone());
        code_owners::of(&linked.functions, file, rust)
    };
    let families: Vec<_> = families.into_iter().zip(figures).collect();
    let mut writer = image_writer(options, toolchain, sources, &prepared.model)?;
    writer.module(linked.module.code.clone());
    // `SIGN` reserved unsigned, so that a tool that deploys the image signs it in place (§5.11).
    writer.section(
        SectionId::Sign,
        vec![0; trust_runtime_core::native::signature::SIGN_BYTES],
    );
    let figure = tables::write(
        &mut writer,
        &mut prepared.model,
        &tables::Inputs {
            front: prepared.front,
            ids: &prepared.ids,
            generated: &prepared.generated,
            module: &linked.module,
            memory: &memory,
            stack,
            crates: &crates,
            rust_pous: &rust_pous,
            services: &parts.services,
            families: &families,
            // The sources as written, as the header's hash takes them (§5.2, §5.3).
            embedded: parts
                .embed_source
                .unwrap_or_else(|| options.target.is_computer())
                .then_some(sources),
        },
    )?;
    let image = writer
        .finish()
        .map_err(|error| NativeError::Image(format!("{error:?}")))?;
    let library_area = check_image(&image, &parts.services)?;
    let (instances, instance_types) = instance_names(&prepared.model);
    Ok(Build {
        image,
        instances,
        instance_types,
        source: prepared.generated.source,
        figure,
        resource: front
            .lowered
            .configuration
            .as_ref()
            .and_then(|configuration| configuration.resource_name.clone()),
        warnings,
        source_warnings: front.socket_warnings(parts.sockets.as_ref()),
        crate_warnings,
        crates,
        library_area,
        families: families
            .iter()
            .map(|(family, _)| BuiltFamily::of(family))
            .collect(),
        code_owners,
    })
}

/// The Rust work of each task against its interval, the exchanges of `families` in it (specification 48
/// RU-47, RU-96): what the build warns of, or refuses in a `production` profile, whose image, when it is
/// `measured`, needs a current measurement of each Rust POU that its tasks run and sums the larger of its
/// budget and its measured time (RU-48).
fn rust_work(
    front: &front::Front,
    model: &Model<'_>,
    parts: &ProjectParts<'_>,
    families: &[ProgramFamily<'_>],
    target: Target,
    measured: Option<&str>,
) -> Result<Vec<String>, NativeError> {
    let timing = &parts.timing;
    if parts.crate_build.is_none() && families.is_empty() {
        return Ok(Vec::new());
    }
    let (budgets, unmeasured) = match (&parts.crate_build, measured, parts.measurement_folders) {
        (Some(found), Some(current), Some(folders)) => {
            let reached = rust_budget::reached(front, model, &timing.budgets);
            rust_pous::measured::production_budgets(
                &found.project.root,
                triple(target),
                current,
                Target::this_cpu() == Some(target),
                folders,
                &reached,
                &timing.budgets,
            )
            .map_err(NativeError::Compile)?
        }
        _ => (timing.budgets.clone(), None),
    };
    let findings = rust_budget::findings(front, model, &budgets, families);
    // What refuses a production image is named at once: the measurements it lacks and the
    // tasks its Rust work overruns.
    let refused: Vec<String> = unmeasured.into_iter().chain(findings.clone()).collect();
    if timing.production && !refused.is_empty() {
        return Err(NativeError::Compile(refused.join("\n")));
    }
    Ok(findings)
}

/// The linked module of a program, checked.
pub(super) struct Linked {
    pub(super) module: Module,
    /// The chains of its calls, which bound its stacks (specification 44 §8.5).
    pub(super) chains: Chains,
    /// What it says of its block families' records (`library_layer`).
    pub(super) records: Vec<u8>,
    /// Its functions with their sizes.
    pub(super) functions: Vec<SizedFunction>,
}

/// Compiles the generated crate `generated` for `target` in folder `work` with `crates`, whose code the
/// program uses is `rust`, and links it into the module whose entries are `symbols`; with the
/// compiler's warnings of the project's crate and the crates of the image's crate table.
fn link(
    toolchain: &Toolchain,
    generated: &mut Generated,
    target: Target,
    symbols: &[String],
    work: &Path,
    crates: Crates<'_>,
    rust: Option<RustCode<'_>>,
) -> Result<(Linked, Vec<super::RustDiagnostic>, Vec<ImageCrate>), NativeError> {
    if target == Target::Wasm {
        wasm::export_entries(&mut generated.source, symbols);
    }
    let source = &generated.source;
    let compiled = if crates.is_empty() {
        let (elf, remarks) = toolchain.compile(source, target, symbols, work)?;
        Compiled {
            elf,
            remarks,
            pointer_calls: None,
            map: String::new(),
            warnings: Vec::new(),
            crates: Vec::new(),
        }
    } else {
        cargo_build::compile(toolchain, source, target, symbols, work, crates)?
    };
    let Compiled {
        elf,
        remarks,
        pointer_calls,
        map,
        warnings,
        crates,
    } = compiled;
    let calls = pointer_calls.as_ref();
    let linked = if target == Target::Wasm {
        wasm::linked(
            elf,
            symbols,
            &remarks,
            calls,
            rust.map(|rust| (rust, map.as_str())),
        )?
    } else {
        if let Some(rust) = rust {
            module_rules::check_elf(&elf, target, calls, rust)?;
        }
        let graph = call_graph::read(&elf, target, calls)?;
        let sized = |function: &Function| SizedFunction {
            name: function.name.clone(),
            bytes: function.end - function.start,
        };
        Linked {
            module: module::extract(&elf, target, symbols)?,
            functions: graph.functions.iter().map(sized).collect(),
            chains: Chains::of_graph(graph, target, &stack_frames(&remarks))?,
            records: library_layer::records_of(&elf)?,
        }
    };
    Ok((linked, warnings, crates))
}

/// Checks the image as a device does, and gives the bytes of its library area (specification 44 NX-23).
fn check_image(image: &[u8], services: &[rust_pous::ServiceWrites]) -> Result<u32, NativeError> {
    let refused = |error: trust_runtime_core::native::image::ImageError| {
        NativeError::Image(error.to_string())
    };
    let parsed = Image::parse(image).map_err(refused)?;
    // Each service's paths against the program, naming the service and the path, before the
    // image's own check refuses them with the table's record (specification 48 RU-63).
    service_table::check(&parsed, services)?;
    parsed.check_tables().map_err(refused)?;
    parsed.library_area().map_err(refused)
}

/// The names of the program instances of `model` and of their program types, in the image's order.
fn instance_names(model: &Model<'_>) -> (Vec<String>, Vec<String>) {
    let instances = model.instances.iter();
    instances
        .map(|instance| {
            let program = &model.program_types[instance.program];
            (instance.name.to_string(), program.def.name.to_string())
        })
        .unzip()
}

/// A writer of the image for `options.target` with its header (specification 44 §5.2): the
/// compiler, the program library the module links, the hash of the sources as written, whether it
/// is a release image (§13.2), whether the program reads the wall clock, the conversion rules it
/// was built with and the time of the build.
fn image_writer(
    options: &Options,
    toolchain: &Toolchain,
    sources: &[SourceFile],
    model: &Model<'_>,
) -> Result<ImageWriter, NativeError> {
    let mut writer = ImageWriter::new(
        options.target,
        u16::try_from(trust_plc_abi::INTERFACE_VERSION).unwrap_or(u16::MAX),
    );
    writer.rustc.clone_from(&toolchain.version);
    // The program library the module links and the sources it was built from (§5.2).
    writer.library = trust_runtime_core::native::library::library_hash(
        &toolchain.program_library(options.target)?,
        options.target,
    );
    writer.source_hash = sources_hash(sources);
    // An image without statement hooks is a release image, and its header says so (§13.2).
    writer.release = !options.hooks;
    // A program that reads the wall clock needs a device that has one (§5.2).
    writer.wall_clock = model.wall_clock;
    // The conversion rules the program was built with, which a running program keeps (§5.2).
    writer.conversion_profile = model.conversions();
    writer.build_time = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    Ok(writer)
}

#[cfg(test)]
#[path = "assembly_tests.rs"]
mod tests;
