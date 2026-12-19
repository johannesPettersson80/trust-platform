//! Read-only application preview (specification 53 §4).

use anyhow::Context;
use trust_tia::instances::InstanceLayout;
use trust_tia::{Inventory, Preview};

use crate::cli::SiemensAction;

pub fn run(action: SiemensAction) -> anyhow::Result<()> {
    let SiemensAction::Plan {
        project,
        target,
        json,
    } = action;
    let application = trust_runtime::native::project_application(&project)?;
    let deployment = trust_runtime::native::project_schedule(&project)?;
    let inventory = target
        .map(|path| {
            let contents =
                std::fs::read(&path).with_context(|| format!("read {}", path.display()))?;
            serde_json::from_slice::<Inventory>(&contents)
                .with_context(|| format!("invalid inventory {}", path.display()))
        })
        .transpose()?;
    let report = Preview::new(&application, deployment.as_ref(), inventory.as_ref());
    if json {
        outln!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        outln!(
            "Declared application ({}). Export has not been validated.",
            application.vendor_profile
        );
        for instance in &application.instances {
            outln!("{} : {}", instance.name, instance.program);
        }
        match &report.instance_layout {
            InstanceLayout::Described { definitions } => {
                for definition in definitions {
                    outln!(
                        "{} instances: {}",
                        definition.name,
                        definition.instances.join(", ")
                    );
                }
            }
            InstanceLayout::Unsupported { field, reason } => {
                outln!("Instance layout unsupported at {field} ({reason})");
            }
        }
        for task in &application.tasks {
            outln!(
                "{} ({} ns, priority {}): {}",
                task.name,
                task.interval_ns,
                task.priority,
                task.programs
                    .iter()
                    .chain(&task.blocks)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
        if !application.background.is_empty() {
            outln!("Background: {}", application.background.join(", "));
        }
        for binding in &application.bindings {
            outln!("{} AT {}", binding.path, binding.address);
        }
        for effect in application.configuration_effects.iter().flatten() {
            outln!(
                "Configuration {} at {} bytes {}..{}",
                effect.kind.code(),
                effect.file,
                effect.span.start,
                effect.span.end
            );
        }
        for bit in &report.bit_mappings {
            outln!("Proposed bit {} AT {}", bit.path, bit.address);
        }
        for shared in &application.shared_dints {
            outln!("Shared {} : DINT = {}", shared.name, shared.initial);
        }
        for (kind, block) in application
            .function_blocks
            .iter()
            .flatten()
            .map(|b| ("FB", b))
            .chain(
                application
                    .programs
                    .iter()
                    .flatten()
                    .map(|b| ("PROGRAM", b)),
            )
        {
            match &block.body {
                trust_tia::body::Body::Described { fields, statements } => outln!(
                    "{} {} ({} field{}, {} top-level statement{})",
                    kind,
                    block.name,
                    fields.len(),
                    if fields.len() == 1 { "" } else { "s" },
                    statements.len(),
                    if statements.len() == 1 { "" } else { "s" }
                ),
                trust_tia::body::Body::Unsupported { reason, span } => outln!(
                    "{} {} unsupported at {} bytes {}..{} ({})",
                    kind,
                    block.name,
                    block.file,
                    span.start,
                    span.end,
                    reason
                ),
            }
        }
        if let Some(settings) = &deployment {
            outln!(
                "Resource {} ({} ns)",
                settings.resource,
                settings.cycle_interval_ns
            );
            if let Some(overrides) = &settings.task_overrides {
                outln!("Configured task overrides: {}", overrides.len());
                for task in overrides {
                    outln!(
                        "{} ({} ns, priority {}): {}",
                        task.name,
                        task.interval_ns,
                        task.priority,
                        task.programs.join(", ")
                    );
                }
            }
        }
        outln!("Schedule: {:?}", report.schedule.status);
        for issue in report.schedule.findings {
            outln!("{}: {}", issue.field, issue.code);
        }
    }
    Ok(())
}
