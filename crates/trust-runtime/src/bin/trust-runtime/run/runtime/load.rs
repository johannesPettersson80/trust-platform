fn load_runtime(
    project: Option<PathBuf>,
    config: Option<PathBuf>,
    runtime_root: Option<PathBuf>,
) -> anyhow::Result<LoadedRuntime> {
    let ide_shell_mode = project.is_none() && config.is_none();

    if let Some(project_path) = project {
        return load_admitted_program(RuntimeBundle::load(&project_path)?);
    }

    if let Some(config_path) = config {
        let runtime_root = runtime_root.unwrap_or_else(|| {
            config_path
                .parent()
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."))
        });
        let sources = load_sources(&runtime_root)?;
        let profile = trust_runtime::native::language_profile(&runtime_root)?;
        let runtime = build_sources(&sources, profile, Some(&runtime_root))?;
        return Ok(LoadedRuntime {
            bundle: None,
            runtime,
            sources,
            ide_shell_mode,
            missing_program: None,
        });
    }

    let runtime_root = runtime_root
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."));
    let bootstrap_source = SourceFile {
        id: 0,
        path: runtime_root.join("__ide_bootstrap__.st"),
        text: "PROGRAM Main\nEND_PROGRAM\n".to_string(),
    };
    let sources = SourceRegistry::new(vec![bootstrap_source]);
    let runtime = build_sources(&sources, trust_hir::Dialect::Iec, None)?;

    Ok(LoadedRuntime {
        bundle: None,
        runtime,
        sources,
        ide_shell_mode,
        missing_program: None,
    })
}

/// What `trust-runtime run` loads at its start: [`load_runtime`], except that a project folder that
/// holds no program image, or one that this computer refuses, such as a program built with an
/// earlier release's program library before an update of truST, starts without a program, as a
/// chip without an installed program or with one that it refuses does (specification 11 §6.8, the
/// first bullet; specification 34, STATE-08). Its runtime is then the program that does nothing
/// ([`trust_runtime::CompiledRuntime::without_program`]), its sources are none, and
/// `missing_program` is the reason it has no program; its configuration is checked as that of any
/// project is, and the folder's files stay as they are. The restart that later loads the installed
/// program loads it with [`load_runtime`], which refuses a project that holds none.
fn load_runtime_to_run(
    project: Option<PathBuf>,
    config: Option<PathBuf>,
    runtime_root: Option<PathBuf>,
) -> anyhow::Result<LoadedRuntime> {
    let Some(project_path) = &project else {
        return load_runtime(project, config, runtime_root);
    };
    let (mut bundle, missing_program) = RuntimeBundle::load_for_run(project_path)?;
    let reason = match missing_program {
        Some(reason) => reason,
        None => match trust_runtime::CompiledRuntime::admission_refusal(
            &bundle.image,
            bundle.runtime.max_statements_per_scan,
        )? {
            Some(refusal) => {
                // The refused image is not this launch's program; `program.tpi` stays.
                bundle.image = Vec::new();
                refusal
            }
            None => return load_admitted_program(bundle),
        },
    };
    let runtime =
        trust_runtime::CompiledRuntime::without_program(bundle.runtime.resource_name.clone())?;
    Ok(LoadedRuntime {
        bundle: Some(bundle),
        runtime,
        sources: SourceRegistry::new(Vec::new()),
        ide_shell_mode: false,
        missing_program: Some(reason),
    })
}

/// [`load_project_program`], once this runtime holds every component that the project's configuration
/// needs: a refusal comes before anything of the program is made, and a restart then leaves the program
/// that stopped as it is (specification 34 §5.1.1, admission step 5).
fn load_admitted_program(bundle: RuntimeBundle) -> anyhow::Result<LoadedRuntime> {
    trust_runtime::components::admit_configuration(&bundle.runtime, &bundle.io)?;
    load_project_program(bundle)
}

/// The program that the project `bundle` holds, loaded as a computer loads it, with the project's
/// sources.
fn load_project_program(bundle: RuntimeBundle) -> anyhow::Result<LoadedRuntime> {
    let sources = if bundle.root.join("src").is_dir() {
        load_project_bundle_sources(bundle.root.as_path())?
    } else {
        SourceRegistry::new(Vec::new())
    };
    // The project runs with the conversion rules of its `vendor_profile`, which its image was
    // built with and records (docs/specs/07-standard-functions.md 2.10; specification 44
    // §5.2); an unknown profile refuses it.
    trust_runtime::native::language_profile(bundle.root.as_path())?;
    // A project runs the program image it was built into for this computer (specification 44
    // §8.8, NX-15).
    let runtime = trust_runtime::CompiledRuntime::load_deployed(
        bundle.image.clone(),
        bundle.runtime.resource_name.clone(),
        bundle.runtime.max_statements_per_scan,
    )?;
    refuse_program_use_of_identify_output(&bundle, &runtime)?;
    Ok(LoadedRuntime {
        bundle: Some(bundle),
        runtime,
        sources,
        ide_shell_mode: false,
        missing_program: None,
    })
}

/// Refuses a project whose program uses the output that `[runtime.identify] output` names, or
/// whose output lies beyond the output image, before anything runs (specification 11, "Identify",
/// load). `run`, `play` and every restart that reloads the program make this check, and so do
/// `check` and `ide serve`; `validate` makes it through `trust_runtime::bundle::validate`.
fn refuse_program_use_of_identify_output(
    bundle: &RuntimeBundle,
    runtime: &trust_runtime::CompiledRuntime,
) -> anyhow::Result<()> {
    let Some(output) = &bundle.runtime.identify_output else {
        return Ok(());
    };
    trust_runtime::io::check_runtime_identify_output(output, runtime, &bundle.io)?;
    Ok(())
}

/// The program of `sources`, built for this computer with the toolchain, installed on the first
/// build that needs it (specification 44 §8.8, §4.6), with the conversion rules `profile` of the
/// project's `vendor_profile` (docs/specs/07-standard-functions.md 2.10): a launch without a
/// project builds the sources it is given, in a temporary folder, and a project's build takes its
/// Rust crate (specification 48 §9).
fn build_sources(
    sources: &SourceRegistry,
    profile: trust_hir::Dialect,
    project: Option<&Path>,
) -> anyhow::Result<trust_runtime::CompiledRuntime> {
    let toolchain = crate::toolchain::build_toolchain()?;
    let target = trust_runtime::native::Target::this_cpu()
        .ok_or_else(|| anyhow::anyhow!("this computer's CPU runs no program image"))?;
    let files = sources
        .files()
        .iter()
        .map(|file| {
            trust_runtime::harness::SourceFile::with_path(
                file.path.to_string_lossy().as_ref(),
                file.text.clone(),
            )
        })
        .collect::<Vec<_>>();
    let work = std::env::temp_dir().join(format!("trust-runtime-sources-{}", std::process::id()));
    let options = trust_runtime::native::Options {
        target,
        hooks: true,
    };
    let built = match project {
        Some(project) => trust_runtime::native::build_project_with_language(
            project, &files, &[], &options, profile, &toolchain, &work,
        ),
        None => trust_runtime::native::build_with_language(
            &files, &[], &options, profile, &toolchain, &work,
        ),
    };
    let _ = std::fs::remove_dir_all(&work);
    Ok(trust_runtime::CompiledRuntime::load(
        built?.image,
        "RESOURCE",
    )?)
}

fn load_project_bundle_sources(bundle_root: &Path) -> anyhow::Result<SourceRegistry> {
    load_source_registry(bundle_root, None)
}

fn load_source_registry(
    bundle_root: &Path,
    sources_root: Option<&Path>,
) -> anyhow::Result<SourceRegistry> {
    let files =
        trust_runtime::bundle_builder::collect_project_source_files(
            bundle_root,
            sources_root.map(Path::to_path_buf).as_slice(),
        )?
            .into_iter()
            .enumerate()
            .map(|(index, source)| {
                let path = source
                    .path
                    .map(PathBuf::from)
                    .unwrap_or_else(|| bundle_root.join(format!("__source_{index}.st")));
                SourceFile {
                    id: u32::try_from(index).unwrap_or(u32::MAX),
                    path,
                    text: source.text,
                }
            })
            .collect();
    Ok(SourceRegistry::new(files))
}
