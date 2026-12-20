//! Specification 53 §5. Group the state that each definition owns.
//! A declaration allocates state even when no statement calls it.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::body::{Block, Body, FieldType, Storage};
use crate::Application;

#[derive(Debug, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum InstanceLayout<'a> {
    Described { definitions: Vec<Definition<'a>> },
    Unsupported { field: String, reason: &'static str },
}

#[derive(Debug, Serialize)]
pub struct Definition<'a> {
    pub kind: Kind,
    pub name: &'a str,
    pub instances: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    FunctionBlock,
    Program,
}

// Keep source order in the slice. An ambiguous reference must never select
// the first or last declaration just because of its position in that slice.
fn index(blocks: &[Block]) -> BTreeMap<String, Option<usize>> {
    let mut names = BTreeMap::new();
    for (i, block) in blocks.iter().enumerate() {
        names
            .entry(block.name.to_ascii_uppercase())
            .and_modify(|entry| *entry = None)
            .or_insert(Some(i));
    }
    names
}

impl<'a> InstanceLayout<'a> {
    pub(crate) fn new(app: &'a Application) -> Self {
        let programs = app.programs.as_deref().unwrap_or_default();
        let blocks = app.function_blocks.as_deref().unwrap_or_default();
        let program_names = index(programs);
        let block_names = index(blocks);
        let mut roots = vec![Vec::new(); programs.len()];
        let mut nested = vec![Vec::new(); blocks.len()];
        let mut paths = BTreeSet::new();
        for root in &app.instances {
            let gap = |reason| Self::Unsupported {
                field: root.name.clone(),
                reason,
            };
            if !paths.insert(root.name.to_ascii_uppercase()) {
                return gap("duplicate_instance");
            }
            let program = match program_names.get(&root.program.to_ascii_uppercase()) {
                None => return gap("missing_program"),
                Some(None) => return gap("ambiguous_definition"),
                Some(Some(i)) => *i,
            };
            let Body::Described { fields, .. } = &programs[program].body else {
                return gap("unsupported_program");
            };
            roots[program].push(root.name.clone());
            for field in fields {
                let FieldType::Instance { block } = &field.ty else {
                    continue;
                };
                let path = format!("{}.{}", root.name, field.name);
                let gap = |reason| Self::Unsupported {
                    field: path.clone(),
                    reason,
                };
                if !paths.insert(path.to_ascii_uppercase()) {
                    return gap("duplicate_instance");
                }
                let id = match block_names.get(&block.to_ascii_uppercase()) {
                    None => return gap("missing_function_block"),
                    Some(None) => return gap("ambiguous_definition"),
                    Some(Some(i)) => *i,
                };
                // The checked FB subset contains only scalar fields. A wider
                // contract must not silently lose a deeper level of state.
                if field.storage != Storage::Instance || !scalar_block(&blocks[id]) {
                    return gap("unsupported_function_block");
                }
                nested[id].push(path);
            }
        }

        let definitions = blocks
            .iter()
            .zip(nested)
            .map(|(block, instances)| Definition {
                kind: Kind::FunctionBlock,
                name: &block.name,
                instances,
            })
            .chain(
                programs
                    .iter()
                    .zip(roots)
                    .map(|(program, instances)| Definition {
                        kind: Kind::Program,
                        name: &program.name,
                        instances,
                    }),
            )
            .filter(|definition| !definition.instances.is_empty())
            .collect();
        Self::Described { definitions }
    }
}

fn scalar_block(block: &Block) -> bool {
    matches!(&block.body, Body::Described { fields, .. }
        if fields.iter().all(|field| matches!(field.ty, FieldType::Scalar(_))))
}
