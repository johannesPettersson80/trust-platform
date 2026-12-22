//! Project declaration facts before native emission. Keep compiler indices and memory layout private.

use std::path::Path;

use trust_runtime_core::io_address::IoSize;
use trust_runtime_core::memory::IoArea;
use trust_tia::{Application, Area, Binding, Deployment, Instance, Task, Version};

use super::{front::Front, model::Model, rust_pous, settings, sources_hash};
use crate::bundle_builder::collect_project_sources_labelled;

mod body;
mod locations;

/// Project the configured resource without changing the source tasks or opening any drivers.
///
/// # Errors
///
/// Reports an unreadable or invalid configuration or an interval outside the contract.
pub fn project_schedule(project: &Path) -> anyhow::Result<Option<Deployment>> {
    let path = project.join("runtime.toml");
    if !path.try_exists()? {
        return Ok(None);
    }
    anyhow::ensure!(path.is_file(), "{} is not a regular file", path.display());
    let settings = crate::deployment::project_configuration(project)?;
    let task_overrides = settings
        .task_overrides
        .map(|tasks| {
            tasks
                .into_iter()
                .map(|task| {
                    Ok(Task {
                        name: task.name.to_string(),
                        interval_ns: u64::try_from(task.interval.as_nanos())?,
                        priority: u32::from(task.priority),
                        single: task.single.map(|value| value.to_string()),
                        programs: task
                            .programs
                            .into_iter()
                            .map(|name| name.to_string())
                            .collect(),
                        blocks: Vec::new(),
                    })
                })
                .collect::<anyhow::Result<Vec<_>>>()
        })
        .transpose()?;
    Ok(Some(Deployment {
        resource: settings.resource_name.to_string(),
        cycle_interval_ns: settings.cycle_interval_nanos,
        task_overrides,
    }))
}

/// Read a Structured Text project's checked instance, task and binding declarations (specification 53).
/// No generated code, program image or deployment settings are involved.
///
/// # Errors
///
/// Reports an unreadable project, unsupported Rust crate, invalid source or unresolved configuration.
pub fn project_application(project: &Path) -> anyhow::Result<Application> {
    let layout = rust_pous::layout(project).map_err(anyhow::Error::msg)?;
    anyhow::ensure!(
        !project.join(layout.crate_file("Cargo.toml")).try_exists()?,
        "application preview requires a Structured Text project without a Rust crate"
    );
    let (vendor_profile, language) = settings::project_profile(project)?;
    let sources = collect_project_sources_labelled(project, &[])?;
    anyhow::ensure!(!sources.is_empty(), "no Structured Text sources found");
    let front = Front::analyze(&sources, &[], language)?;
    let configuration = front
        .lowered
        .configuration
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("no prepared application configuration"))?;
    let model = Model::new(
        &front.lowered,
        front.lowered.builder.registry().clone(),
        &[],
        &front.direct_addresses()?,
    )?;

    let instances = model
        .instances
        .iter()
        .map(|instance| Instance {
            name: instance.name.to_string(),
            program: model.program_types[instance.program].def.name.to_string(),
        })
        .collect::<Vec<_>>();
    let mut tasks = Vec::new();
    let mut background = Vec::new();
    for task in &model.tasks {
        let programs = task
            .programs
            .iter()
            .map(|&i| instances[i].name.clone())
            .collect();
        // The compiler appends one unnamed entry for programs with no task association.
        if task.name.is_empty() {
            background = programs;
            continue;
        }
        let blocks = task
            .blocks
            .iter()
            .map(|&i| {
                let block = &model.block_tasks[i];
                format!(
                    "{}.{}",
                    instances[block.instance].name,
                    block.path.join(".")
                )
            })
            .collect();
        tasks.push(Task {
            name: task.name.to_string(),
            interval_ns: task.interval_ns,
            priority: task.priority,
            single: task.single.as_ref().map(ToString::to_string),
            programs,
            blocks,
        });
    }

    let (locations, effects) = locations::configuration(&front);
    let bindings = model
        .bindings
        .iter()
        .map(|binding| {
            let address = &binding.address;
            Binding {
                path: binding.leaf_path.to_string(),
                area: match address.area {
                    IoArea::Input => Area::Input,
                    IoArea::Output => Area::Output,
                    IoArea::Memory => Area::Memory,
                },
                address: address.to_string(),
                byte: address.byte,
                bit: (address.size == IoSize::Bit).then_some(address.bit),
                origin: locations.get(binding),
            }
        })
        .collect();

    let function_blocks = body::function_blocks(&front)?;
    let globals = body::shared::declarations(&front);
    let programs = body::programs(&front, &function_blocks, &globals)?;
    Ok(Application {
        version: Version::V1,
        source_hash: sources_hash(&sources),
        vendor_profile,
        conversion_profile: model.conversions().name().to_owned(),
        configuration: configuration.name.as_ref().map(ToString::to_string),
        resource: configuration
            .resource_name
            .as_ref()
            .map(ToString::to_string),
        instances,
        tasks,
        background,
        bindings,
        configuration_effects: Some(effects),
        function_blocks: Some(function_blocks),
        programs: Some(programs),
        shared_dints: globals.into_iter().map(|g| g.declaration).collect(),
    })
}
