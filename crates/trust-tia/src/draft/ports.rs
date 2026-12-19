//! Resolve individual port connections separately from the shared FB interface.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use serde::Serialize;

use super::{body, claim, find, gap, name, Gap};
use crate::body::{Block, FieldType, Scalar, Storage};
use crate::origins::Document;
use crate::{Application, Area, BindingOrigin, BitMapping, Task};

pub(super) type Interface = BTreeMap<String, Storage>;

#[derive(Debug, Serialize)]
pub struct Tag {
    pub root: String,
    pub field: String,
    pub name: String,
    pub address: String,
    pub direction: Storage,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin: Option<BindingOrigin>,
}

pub(super) fn tags(
    app: &Application,
    bits: Vec<BitMapping<'_>>,
    names: &mut BTreeSet<String>,
) -> Result<Vec<Tag>, Gap> {
    let mut paths = BTreeSet::new();
    let mut tags = Vec::new();
    for (binding, bit) in app.bindings.iter().zip(bits) {
        let path = &binding.path;
        if bit.path != path || !paths.insert(path.to_ascii_uppercase()) {
            return Err(gap(path, "ambiguous_binding"));
        }
        let (owner, member) = path
            .split_once('.')
            .ok_or_else(|| gap(path, "unresolved_binding"))?;
        let root = app
            .instances
            .iter()
            .find(|r| r.name.eq_ignore_ascii_case(owner))
            .ok_or_else(|| gap(path, "unresolved_binding"))?;
        let program = find(app.programs.as_deref().unwrap_or_default(), &root.program)?;
        let field = body(program)?
            .0
            .iter()
            .find(|f| f.name.eq_ignore_ascii_case(member))
            .ok_or_else(|| gap(path, "unresolved_binding"))?;
        if field.ty != FieldType::Scalar(Scalar::Bool) || field.storage != Storage::Instance {
            return Err(gap(path, "expected_local_bool"));
        }
        let direction = match binding.area {
            Area::Input => Storage::Input,
            Area::Output => Storage::Output,
            Area::Memory => return Err(gap(path, "marker_outside_partition")),
        };
        let tag = format!("{}_{}", name(&root.name)?, name(&field.name)?);
        claim(names, &tag)?;
        if let Some(origin) = &binding.origin {
            super::source_file(&origin.file)?;
            if origin.span.end <= origin.span.start {
                return Err(gap(path, "invalid_binding_range"));
            }
        }
        tags.push(Tag {
            root: root.name.clone(),
            field: field.name.clone(),
            name: tag,
            address: bit.address,
            direction,
            origin: binding.origin.clone(),
        });
    }
    if tags.len() != app.bindings.len() {
        return Err(gap("bindings", "unmapped_io"));
    }
    Ok(tags)
}

pub(super) fn interface(program: &Block, roots: &[String], tags: &[Tag]) -> Result<Interface, Gap> {
    let mut layouts = roots.iter().map(|root| {
        tags.iter()
            .filter(|t| t.root == *root)
            .map(|t| (t.field.clone(), t.direction))
            .collect::<Interface>()
    });
    let layout = layouts.next().unwrap_or_default();
    if layouts.any(|other| other != layout) {
        return Err(gap(&program.name, "inconsistent_root_ports"));
    }
    Ok(layout)
}

pub(super) fn calls(app: &Application, task: &Task, tags: &[Tag]) -> Result<Document, Gap> {
    let mut file = Document::new("calls", &task.name, "sclfrag");
    let mut called = BTreeSet::new();
    for entry in &task.programs {
        let root = app
            .instances
            .iter()
            .find(|r| r.name.eq_ignore_ascii_case(entry))
            .ok_or_else(|| gap(entry, "unresolved_call"))?;
        called.insert(&root.name);
        let _ = write!(file.text, "\"DB_{}\"(", root.name);
        for (i, t) in tags.iter().filter(|t| t.root == root.name).enumerate() {
            if i > 0 {
                file.text.push_str(", ");
            }
            let operator = if t.direction == Storage::Input {
                ":="
            } else {
                "=>"
            };
            let _ = write!(file.text, "{} {operator} ", t.field);
            let start = file.text.len();
            let _ = write!(file.text, "\"{}\"", t.name);
            if let Some(origin) = &t.origin {
                file.mark(start, &origin.file, origin.span);
            }
        }
        file.text.push_str(");\r\n");
    }
    if called.len() != app.instances.len() {
        return Err(gap(&task.name, "unassigned_root"));
    }
    Ok(file)
}
