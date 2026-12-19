//! Offline engineering drafts only. No draft is a validated export (specification 53 §6).

mod emit;
mod ports;

use std::collections::BTreeSet;

use serde::Serialize;

use crate::body::{Block, Body, Field, Statement};
use crate::instances::{InstanceLayout, Kind};
use crate::origins::Document;
use crate::{Application, Deployment, Preview, Task, Version};

pub use ports::Tag;

#[derive(Debug, Serialize)]
pub struct Draft<'a> {
    pub status: &'static str,
    pub version: &'a Version,
    pub source_hash: [u8; 32],
    pub task: &'a Task,
    pub tags: Vec<Tag>,
    pub documents: Vec<Document>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Gap {
    pub object: String,
    pub reason: &'static str,
}

fn gap(object: &str, reason: &'static str) -> Gap {
    Gap {
        object: object.into(),
        reason,
    }
}

fn name(s: &str) -> Result<&str, Gap> {
    if !s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        || !s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
    {
        return Err(gap(s, "unsupported_identifier"));
    }
    Ok(s)
}

fn claim(names: &mut BTreeSet<String>, s: &str) -> Result<(), Gap> {
    if !names.insert(name(s)?.to_ascii_uppercase()) {
        return Err(gap(s, "name_collision"));
    }
    Ok(())
}

fn source_file(file: &str) -> Result<(), Gap> {
    if file.contains(['\\', ':'])
        || file.chars().any(char::is_control)
        || file.split('/').any(|part| matches!(part, "" | "." | ".."))
    {
        return Err(gap("source", "invalid_relative_path"));
    }
    Ok(())
}

fn body(block: &Block) -> Result<(&[Field], &[Statement]), Gap> {
    let Body::Described { fields, statements } = &block.body else {
        return Err(gap(&block.name, "unsupported_body"));
    };
    Ok((fields, statements))
}

fn find<'a>(blocks: &'a [Block], wanted: &str) -> Result<&'a Block, Gap> {
    blocks
        .iter()
        .find(|b| b.name.eq_ignore_ascii_case(wanted))
        .ok_or_else(|| gap(wanted, "missing_definition"))
}

/// Render the source model for offline comparison. No inventory or filesystem
/// is consulted. The result cannot be submitted as a validated target plan.
///
/// # Errors
/// Returns the first unresolved ownership, operation or mapping, without partial files.
pub fn render<'a>(app: &'a Application, settings: &Deployment) -> Result<Draft<'a>, Gap> {
    let preview = Preview::new(app, Some(settings), None);
    if let Some(issue) = preview
        .schedule
        .findings
        .iter()
        .find(|f| f.code != "missing_target")
    {
        return Err(gap(&issue.field, issue.code));
    }
    let [task] = app.tasks.as_slice() else {
        return Err(gap("tasks", "expected_one_task"));
    };
    name(&task.name)?;
    match app.configuration_effects.as_deref() {
        None => return Err(gap("configuration", "unexamined_configuration")),
        Some([effect, ..]) => {
            source_file(&effect.file)?;
            return Err(gap(&effect.file, effect.kind.code()));
        }
        Some([]) => {}
    }
    let definitions = match preview.instance_layout {
        InstanceLayout::Described { definitions } => definitions,
        InstanceLayout::Unsupported { field, reason } => return Err(gap(&field, reason)),
    };
    let programs = app.programs.as_deref().unwrap_or_default();
    let blocks = app.function_blocks.as_deref().unwrap_or_default();
    let mut names = BTreeSet::new();
    let mut documents = Vec::new();
    let mut globals = BTreeSet::new();
    if !app.shared_dints.is_empty() {
        claim(&mut names, "DB_Shared")?;
        for var in &app.shared_dints {
            source_file(&var.file)?;
            if var.span.start >= var.span.end {
                return Err(gap(&var.name, "invalid_source_range"));
            }
            claim(&mut globals, &var.name)?;
        }
        documents.push(emit::shared(&app.shared_dints));
    }
    let tags = ports::tags(app, preview.bit_mappings, &mut names)?;
    for definition in definitions {
        let (source, object) = match definition.kind {
            Kind::FunctionBlock => (find(blocks, definition.name)?, definition.name.to_owned()),
            Kind::Program => (
                find(programs, definition.name)?,
                format!("FB_{}", name(definition.name)?),
            ),
        };
        claim(&mut names, &object)?;
        source_file(&source.file)?;
        let ports = if matches!(definition.kind, Kind::Program) {
            ports::interface(source, &definition.instances, &tags)?
        } else {
            ports::Interface::default()
        };
        documents.push(emit::block(source, &object, &ports, &globals, blocks)?);
    }
    for root in &app.instances {
        let program = find(programs, &root.program)?;
        let db = format!("DB_{}", name(&root.name)?);
        claim(&mut names, &db)?;
        documents.push(emit::instance(&db, &program.name));
    }
    documents.push(ports::calls(app, task, &tags)?);
    Ok(Draft {
        status: "unqualified",
        version: &app.version,
        source_hash: app.source_hash,
        task,
        tags,
        documents,
    })
}
