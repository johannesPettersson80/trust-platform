//! Offline Siemens commands (specification 53 §§4 and 10).

use std::path::{Path, PathBuf};

use anyhow::Context;
use trust_tia::instances::InstanceLayout;
use trust_tia::{Inventory, Preview};

use crate::cli::SiemensAction;

pub fn run(action: SiemensAction) -> anyhow::Result<()> {
    match action {
        SiemensAction::Check { files, json } => check(&files, json),
        SiemensAction::Export {
            project,
            out,
            draft,
            json,
        } => {
            anyhow::ensure!(draft, "only unqualified drafts are available");
            export(&project, &out, json)
        }
        SiemensAction::Plan {
            project,
            target,
            json,
        } => plan(project, target, json),
    }
}

fn plan(project: PathBuf, target: Option<PathBuf>, json: bool) -> anyhow::Result<()> {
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

fn check(files: &[PathBuf], json: bool) -> anyhow::Result<()> {
    let texts = files
        .iter()
        .map(|file| {
            std::fs::read_to_string(file).with_context(|| format!("read {}", file.display()))
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
    let sources = texts.iter().map(String::as_str).collect::<Vec<_>>();
    let diagnostics = trust_hir::db::check_scl(&sources);
    let mut messages = Vec::new();
    let mut failed = false;
    for ((file, text), issues) in files.iter().zip(sources).zip(diagnostics) {
        for issue in issues {
            let start = usize::from(issue.range.start());
            let line = text.as_bytes()[..start]
                .iter()
                .filter(|&&b| b == b'\n')
                .count()
                + 1;
            failed |= issue.is_error();
            if json {
                messages.push(serde_json::json!({
                    "file": file, "line": line, "start": start, "end": u32::from(issue.range.end()),
                    "code": issue.code.code(), "severity": format!("{:?}", issue.severity),
                    "message": issue.message,
                }));
            } else {
                outln!(
                    "{}:{} {} {}",
                    file.display(),
                    line,
                    issue.code.code(),
                    issue.message
                );
            }
        }
    }
    if json {
        outln!(
            "{}",
            serde_json::json!({"ok": !failed,"qualified":false,"diagnostics":messages})
        );
    } else {
        outln!(
            "Checked {} external sources offline. TIA verification pending.",
            files.len()
        );
    }
    anyhow::ensure!(!failed, "SCL source check failed");
    Ok(())
}

fn export(project: &Path, out: &Path, json: bool) -> anyhow::Result<()> {
    let application = trust_runtime::native::project_application(project)?;
    let deployment = trust_runtime::native::project_schedule(project)?
        .context("an SCL draft requires deployment settings in runtime.toml")?;
    let review = trust_tia::review::Review::new(&application, &deployment)
        .map_err(|gap| anyhow::anyhow!("{} at {}", gap.reason, gap.object))?;
    let documents = &review.draft().documents;
    let blocks: Vec<_> = documents
        .iter()
        .filter(|doc| doc.path.starts_with("scl/"))
        .collect();
    let sources: Vec<_> = blocks.iter().map(|doc| doc.text.as_str()).collect();
    for (doc, issues) in blocks.iter().zip(trust_hir::db::check_scl(&sources)) {
        if let Some(issue) = issues.iter().find(|issue| issue.is_error()) {
            anyhow::bail!("{} at bytes {:?}: {}", doc.path, issue.range, issue.message);
        }
    }
    review
        .export_draft(project, out)
        .with_context(|| format!("publish draft to {}", out.display()))?;
    if json {
        outln!(
            "{}",
            serde_json::json!({
                "status":review.draft().status,"review_sha256":review.identity(),
                "documents":documents.len(),"tags":review.draft().tags.len()
            })
        );
    } else {
        outln!(
            "Unqualified SCL draft in {}. Review {}. TIA verification pending.",
            out.display(),
            review.identity()
        );
    }
    Ok(())
}
