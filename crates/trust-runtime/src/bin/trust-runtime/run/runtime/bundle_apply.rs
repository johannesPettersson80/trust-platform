/// Applies the runtime-level services of `bundle` to its program (specification 44 §8.8): the
/// watchdog and fault policies, the safe outputs, the `io.toml` drivers with their MQTT tag
/// mappings, the retain file, the OpenOT telemetry and the project's clients, each reaching the
/// program's variables by name through its symbol table (§13.3).
fn apply_bundle_services(
    program: &mut trust_runtime::CompiledRuntime,
    bundle: &RuntimeBundle,
) -> anyhow::Result<()> {
    if bundle.runtime.bundle_version != 1 {
        anyhow::bail!(
            "unsupported bundle version {}",
            bundle.runtime.bundle_version
        );
    }
    program.set_watchdog_policy(bundle.runtime.watchdog);
    program.set_fault_policy(bundle.runtime.fault_policy);
    program.configure_openot_telemetry(&bundle.runtime.openot, Some(&bundle.root))?;

    // The safe outputs, then each enabled driver after the others under its link, an MQTT driver
    // with its tag mappings bound first (specification 44 §8.8, §13.3; specification 42 §2).
    program.add_io_config(&bundle.io, &bundle.root)?;

    match bundle.runtime.retain_mode {
        trust_runtime::watchdog::RetainMode::File => {
            // A relative path lies in the folder of the runtime's files, which for a program
            // store is the store folder, so an install keeps the retained values (spec 11 §6.7).
            let store = bundle
                .runtime
                .retain_path
                .as_ref()
                .map(|path| trust_runtime::retain::prepare_retain_file(&bundle.root, path))
                .transpose()?
                .map(|path| Box::new(FileRetainStore::new(path)) as _);
            program.set_retain_store(store, Some(bundle.runtime.retain_save_interval))?;
        }
        trust_runtime::watchdog::RetainMode::None => {
            program.set_retain_store(None, None)?;
        }
    }

    program.start_project_clients(bundle)?;
    Ok(())
}

fn start_openot_persistence_service(
    bundle: &RuntimeBundle,
) -> anyhow::Result<Option<OpenOtPersistenceService>> {
    OpenOtPersistenceService::start(&bundle.runtime.openot, &bundle.root)
        .map_err(|error| anyhow::anyhow!("start OpenOT persistence: {error:?}"))
}

/// The endpoint and token that the runtime binds (spec 11, section 6.8.0a). Without a project the
/// runtime keeps its fallback TCP endpoint, which needs a configured token.
fn parse_control_binding(bundle: Option<&RuntimeBundle>) -> anyhow::Result<ControlBinding> {
    if let Some(bundle) = bundle {
        return Ok(control_binding(
            &bundle.root,
            bundle.runtime.control_endpoint.as_deref(),
            bundle.runtime.control_auth_token.as_deref(),
        )?);
    }
    Ok(ControlBinding {
        endpoint: ControlEndpoint::parse("tcp://127.0.0.1:9000")?,
        auth_token: None,
        generated_token: false,
    })
}

fn ensure_control_auth_requirements(
    binding: &ControlBinding,
    ide_shell_mode: bool,
) -> anyhow::Result<()> {
    if matches!(binding.endpoint, ControlEndpoint::Tcp(_))
        && binding.auth_token.is_none()
        && !ide_shell_mode
    {
        anyhow::bail!("tcp control endpoint requires runtime.control.auth_token");
    }
    Ok(())
}
