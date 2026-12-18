//! Read-only application preview (specification 53 §4).

use crate::cli::SiemensAction;

pub fn run(action: SiemensAction) -> anyhow::Result<()> {
    let SiemensAction::Plan { project, json } = action;
    let application = trust_runtime::native::project_application(&project)?;
    if json {
        let report = serde_json::json!({
            "status": "incomplete",
            "issues": ["missing_target"],
            "application": application,
        });
        outln!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        outln!(
            "Declared application ({}). No Siemens target assessed.",
            application.vendor_profile
        );
        for instance in &application.instances {
            outln!("{} : {}", instance.name, instance.program);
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
    }
    Ok(())
}
