/// Applies the runtime-level services of `bundle` to its program (specification 44 §8.8): the
/// watchdog and fault policies, the safe outputs, the `io.toml` drivers with their MQTT tag
/// mappings, the retain file, the ADS, OPC UA and S7 clients and the OpenOT telemetry, each reaching
/// the program's variables by name through its symbol table (§13.3), and what the program's socket
/// blocks and S7 connections may reach (specification 49 §3, specification 51 §3).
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
    program.set_socket_allow_list(bundle.runtime.sockets.clone());
    program.configure_openot_telemetry(&bundle.runtime.openot, Some(&bundle.root))?;

    // The safe outputs, then each enabled driver after the others under its link, an MQTT driver
    // with its tag mappings bound first (specification 44 §8.8, §13.3; specification 42 §2).
    program.add_io_config(&bundle.io)?;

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

    start_ads_runtime(program, bundle)?;
    start_enip_runtime(program, bundle)?;
    start_opcua_client_runtime(program, bundle)?;
    start_s7_runtime(program, bundle)?;
    Ok(())
}

/// Starts the EtherNet/IP connections of `enip.toml`, each binding the program's globals
/// (specification 50 §5 items 3 and 4).
fn start_enip_runtime(
    runtime: &mut trust_runtime::CompiledRuntime,
    bundle: &RuntimeBundle,
) -> anyhow::Result<()> {
    if !bundle.runtime.enip.enabled {
        return Ok(());
    }
    let Some(config) = bundle.enip.as_ref() else {
        anyhow::bail!("runtime.enip.enabled=true but no EtherNet/IP config was loaded");
    };
    for connection in &config.connections {
        runtime
            .start_enip_connection(connection)
            .map_err(anyhow::Error::from)?;
    }
    Ok(())
}

fn start_openot_persistence_service(
    bundle: &RuntimeBundle,
) -> anyhow::Result<Option<OpenOtPersistenceService>> {
    OpenOtPersistenceService::start(&bundle.runtime.openot, &bundle.root)
        .map_err(|error| anyhow::anyhow!("start OpenOT persistence: {error:?}"))
}

/// Registers the S7 connections of `s7.toml` (specification 51 §4): their workers start with the
/// program's first scan.
fn start_s7_runtime(
    runtime: &mut trust_runtime::CompiledRuntime,
    bundle: &RuntimeBundle,
) -> anyhow::Result<()> {
    if !bundle.runtime.s7.enabled {
        return Ok(());
    }
    let Some(config) = bundle.s7.as_ref() else {
        anyhow::bail!("runtime.s7.enabled=true but no S7 config was loaded");
    };
    runtime
        .start_s7_connections(config)
        .map_err(anyhow::Error::from)
}

#[cfg(feature = "ads-wire")]
fn start_ads_runtime(
    runtime: &mut trust_runtime::CompiledRuntime,
    bundle: &RuntimeBundle,
) -> anyhow::Result<()> {
    start_ads_runtime_with_factory(runtime, bundle, |connection| {
        Ok(trust_runtime::ads::HostAdsClient::new(
            connection.route.clone(),
        ))
    })
}

#[cfg(not(feature = "ads-wire"))]
fn start_ads_runtime(
    _runtime: &mut trust_runtime::CompiledRuntime,
    bundle: &RuntimeBundle,
) -> anyhow::Result<()> {
    if bundle.runtime.ads.enabled {
        anyhow::bail!(
            "runtime.ads.enabled=true requires trust-runtime built with feature 'ads-wire'"
        );
    }
    Ok(())
}

#[cfg(feature = "opcua-wire")]
fn start_opcua_client_runtime(
    runtime: &mut trust_runtime::CompiledRuntime,
    bundle: &RuntimeBundle,
) -> anyhow::Result<()> {
    // Every connection keeps the client's one identity in the project's certificate store, which a
    // restart and a deployment keep (specification 11).
    let pki_dir = trust_runtime::opcua::opcua_client_pki_dir(Some(bundle.root.as_path()));
    start_opcua_client_runtime_with_factory(runtime, bundle, |_connection| {
        Ok(trust_runtime::opcua::OpcUaWireClientTransport::new(
            pki_dir.clone(),
        ))
    })
}

#[cfg(feature = "opcua-wire")]
fn start_opcua_client_runtime_with_factory<T, F>(
    runtime: &mut trust_runtime::CompiledRuntime,
    bundle: &RuntimeBundle,
    mut transport_factory: F,
) -> anyhow::Result<()>
where
    T: trust_runtime::opcua::OpcUaClientTransport + Send + 'static,
    F: FnMut(&trust_runtime::opcua::OpcUaClientConnectionConfig) -> anyhow::Result<T>,
{
    if !bundle.runtime.opcua_client.enabled {
        return Ok(());
    }
    let Some(config) = bundle.opcua_client.as_ref() else {
        anyhow::bail!("runtime.opcua_client.enabled=true but no OPC UA client config was loaded");
    };
    runtime.reset_opcua_client_connections()?;
    runtime.set_opcua_client_deployed_config_hash(bundle.opcua_client_config_hash.clone());
    let worker_tick_interval = std::time::Duration::from_millis(
        u64::try_from(bundle.runtime.opcua_client.poll_interval.as_millis()).unwrap_or(20),
    );
    for connection in &config.connections {
        let transport = transport_factory(connection)?;
        runtime
            .start_opcua_client_connection(connection, transport, worker_tick_interval)
            .map_err(anyhow::Error::from)?;
    }
    Ok(())
}

#[cfg(not(feature = "opcua-wire"))]
fn start_opcua_client_runtime(
    _runtime: &mut trust_runtime::CompiledRuntime,
    bundle: &RuntimeBundle,
) -> anyhow::Result<()> {
    if bundle.runtime.opcua_client.enabled {
        anyhow::bail!(
            "runtime.opcua_client.enabled=true requires trust-runtime built with feature 'opcua-wire'"
        );
    }
    Ok(())
}

#[cfg(any(test, feature = "ads-wire"))]
fn start_ads_runtime_with_factory<T, F>(
    runtime: &mut trust_runtime::CompiledRuntime,
    bundle: &RuntimeBundle,
    mut transport_factory: F,
) -> anyhow::Result<()>
where
    T: trust_runtime::ads::AdsTransport + Send + 'static,
    F: FnMut(&trust_runtime::ads::AdsConnectionConfig) -> anyhow::Result<T>,
{
    if !bundle.runtime.ads.enabled {
        return Ok(());
    }
    let Some(config) = bundle.ads.as_ref() else {
        anyhow::bail!("runtime.ads.enabled=true but no ADS client config was loaded");
    };
    runtime.set_ads_deployed_config_hash(bundle.ads_config_hash.clone());
    let worker_tick_interval = std::time::Duration::from_millis(
        u64::try_from(bundle.runtime.ads.worker_tick_interval.as_millis()).unwrap_or(20),
    );
    for connection in &config.connections {
        let transport = transport_factory(connection)?;
        runtime
            .start_ads_connection(connection, transport, worker_tick_interval)
            .map_err(anyhow::Error::from)?;
    }
    Ok(())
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
