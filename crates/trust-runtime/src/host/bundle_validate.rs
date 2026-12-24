//! The checks a project passes before a start, made without starting it (specification 11,
//! "validate"). `trust-runtime validate` and the Agent API's `runtime.validate` (specification 20
//! §7) both make them here, so that each accepts exactly the projects that the start accepts and
//! reports the same warnings.

use std::path::Path;

use serde_json::{json, Value as JsonValue};

use crate::config::RuntimeBundle;
use crate::control::endpoint::project_control_endpoint_text;
use crate::control::ControlEndpoint;
use crate::io::IoDriverRegistry;
use crate::security::load_tls_materials;

/// A project that passed the checks of [`validate_project`].
pub struct ValidatedProject {
    bundle: RuntimeBundle,
    warnings: Vec<JsonValue>,
}

impl ValidatedProject {
    /// The warnings the start would log about the project, each as its event's data.
    #[must_use]
    pub fn warnings(&self) -> &[JsonValue] {
        &self.warnings
    }

    /// The report of the checks, which `trust-runtime validate --ci` prints and `runtime.validate`
    /// answers: the project, its resource, its control endpoint, its enabled I/O drivers and the
    /// warnings.
    #[must_use]
    pub fn report(&self) -> JsonValue {
        let bundle = &self.bundle;
        let io_drivers: Vec<String> = bundle
            .io
            .drivers
            .iter()
            .filter(|driver| driver.enabled)
            .map(|driver| driver.name.to_string())
            .collect();
        json!({
            "version": 1,
            "command": "validate",
            "status": "ok",
            "project": bundle.root.display().to_string(),
            "resource": bundle.runtime.resource_name.to_string(),
            "control_endpoint": project_control_endpoint_text(
                &bundle.root,
                bundle.runtime.control_endpoint.as_deref(),
            ),
            "io_driver": io_drivers.first().cloned().unwrap_or_default(),
            "io_drivers": io_drivers,
            "warnings": self.warnings,
        })
    }
}

/// Makes the checks of the project at `path` that the start makes before it runs, without starting
/// it: its configuration, its TLS materials, its control endpoint, its enabled I/O drivers, its
/// program image on this computer and its resource, its composed drivers, OPC UA `expose` patterns
/// and mesh names, of which the start warns, and its identify output.
///
/// # Errors
///
/// The start's error for a project that the start refuses.
pub fn validate_project(path: &Path) -> anyhow::Result<ValidatedProject> {
    let bundle = RuntimeBundle::load(path)?;
    let _tls_materials = load_tls_materials(&bundle.runtime.tls, Some(bundle.root.as_path()))?;
    // An omitted endpoint is the platform default, which generates its own token when it is TCP.
    if let Some(configured) = bundle.runtime.control_endpoint.as_deref() {
        let control_endpoint = ControlEndpoint::parse(configured)?;
        if matches!(control_endpoint, ControlEndpoint::Tcp(_))
            && bundle.runtime.control_auth_token.is_none()
        {
            anyhow::bail!("tcp control endpoint requires runtime.control.auth_token");
        }
    }
    let registry = IoDriverRegistry::default_registry();
    for driver in &bundle.io.drivers {
        if !driver.enabled {
            continue;
        }
        let params = crate::io::params_in_project(&driver.name, &driver.params, &bundle.root);
        registry
            .validate(driver.name.as_str(), &params)
            .map_err(anyhow::Error::from)?;
    }
    // The program image is admitted as the computer admits it at its start (specification 44
    // §10.2, §8.8).
    crate::native::admit_on_this_computer(&bundle.image)?;
    crate::native::check_resource(&bundle.image, &bundle.runtime.resource_name)?;
    // An MQTT driver's tag mappings are part of its configuration, which the start resolves
    // against the program before it builds the driver (specification 32 §5): `validate` validates
    // the I/O-driver configurations as the start does (specification 11), and finds the composed
    // drivers that would fill the same input bytes (§6.5), the OPC UA `expose` patterns that match
    // nothing and the mesh names that take nothing, of which the start warns.
    let warnings = program_warnings(&bundle)?;
    // Launch's own identify check (spec 11, "Identify", load): a project that `validate` accepts is
    // a project that `run` accepts.
    check_bundle_identify_output(&bundle)?;
    Ok(ValidatedProject { bundle, warnings })
}

/// The warnings the start would log about the bundle's program, each as its event's data, found
/// before a start:
/// - the composed drivers of its `io.toml` that would fill the same input bytes, from their
///   parameters (`CompiledRuntime::io_config_input_overlaps`, specification 11 §6.5). It resolves
///   each enabled MQTT driver's tag mappings against the program as the start does, so that a tag
///   the start refuses fails validation with the start's error;
/// - then the patterns of its `[runtime.opcua] expose` that match no variable the server could
///   publish (specification 11, "OPC UA server surface, security, and cold start");
/// - then the names of its `[runtime.mesh]` `publish` and `subscribe` that take nothing
///   (specification 11, "A mesh name that takes nothing is warned about").
///
/// It loads the program only when one of them needs it: two or more enabled drivers, tag
/// mappings, an enabled OPC UA server with an `expose` list, or an enabled mesh with a `publish`
/// or `subscribe` entry.
fn program_warnings(bundle: &RuntimeBundle) -> anyhow::Result<Vec<JsonValue>> {
    let enabled: Vec<_> = bundle
        .io
        .drivers
        .iter()
        .filter(|driver| driver.enabled)
        .collect();
    let mapped = enabled.iter().any(|driver| {
        crate::io::takes_tag_mappings(driver.name.as_str())
            && driver.params.get("mappings").is_some()
    });
    let composed = enabled.len() >= 2 || mapped;
    let opcua = &bundle.runtime.opcua;
    let exposed = opcua.enabled && !opcua.expose.is_empty();
    let mesh = &bundle.runtime.mesh;
    let meshed = mesh.enabled && !(mesh.publish.is_empty() && mesh.subscribe.is_empty());
    if !composed && !exposed && !meshed {
        return Ok(Vec::new());
    }
    let mut program =
        crate::CompiledRuntime::load(bundle.image.clone(), bundle.runtime.resource_name.clone())?;
    let mut warnings = Vec::new();
    if composed {
        let overlaps = program.io_config_input_overlaps(&bundle.io)?;
        warnings.extend(overlaps.iter().map(|overlap| overlap.event_data()));
    }
    if !exposed && !meshed {
        return Ok(warnings);
    }
    let state = program.snapshot()?;
    if exposed {
        let unmatched = crate::opcua::unmatched_expose_patterns(
            &state.variables(),
            |symbol| state.value_of(symbol),
            &opcua.expose,
        )?;
        warnings.extend(
            unmatched
                .iter()
                .map(|pattern| crate::opcua::expose_unmatched_event_data(pattern)),
        );
    }
    if meshed {
        warnings.extend(crate::mesh::unmatched_mesh_names(
            &state,
            &mesh.publish,
            &mesh.subscribe,
        ));
    }
    Ok(warnings)
}

/// The identify load check of a loaded project bundle without starting it (specification 11,
/// "Identify", load): the program is loaded only when the bundle has an identify output to check.
fn check_bundle_identify_output(bundle: &RuntimeBundle) -> anyhow::Result<()> {
    let Some(output) = &bundle.runtime.identify_output else {
        return Ok(());
    };
    let runtime = crate::CompiledRuntime::load_deployed(
        bundle.image.clone(),
        bundle.runtime.resource_name.clone(),
        bundle.runtime.max_statements_per_scan,
    )?;
    crate::io::check_runtime_identify_output(output, &runtime, &bundle.io)?;
    Ok(())
}
