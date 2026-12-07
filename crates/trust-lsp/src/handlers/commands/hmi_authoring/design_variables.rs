//! Pending equipment is visible in pickers before source generation. These nodes are
//! declaration-shaped design intent, never instantiated or passed to a runtime.
use super::super::ProjectInputs;
use super::declarations::Declarations;
use std::collections::BTreeMap;
use trust_runtime::hmi::variable_tree::{VariableKind, VariableNode};
pub(in crate::handlers::commands) fn variables(
    inputs: &ProjectInputs,
    index: &Declarations,
) -> Result<Vec<VariableNode>, String> {
    let bundle = super::bundle::read_edited(&inputs.root, &inputs.open)
        .map_err(|error| error.to_string())?;
    let mut pending = BTreeMap::<String, String>::new();
    for (file, bytes) in &bundle.files {
        if !file.starts_with("hmi/pages/") || !file.ends_with(".toml") {
            continue;
        }
        let Ok(text) = std::str::from_utf8(bytes) else {
            continue;
        };
        let Ok(table) = toml::from_str::<toml::Table>(text) else {
            continue;
        };
        for object in table
            .get("object")
            .and_then(toml::Value::as_array)
            .into_iter()
            .flatten()
        {
            if let (Some(instance), Some(block)) = (
                object.get("instance").and_then(toml::Value::as_str),
                object.get("block").and_then(toml::Value::as_str),
            ) {
                pending.insert(instance.into(), block.into());
            }
        }
    }
    // A design that does not load adds nothing here; the inspector reports why.
    if let Ok((design, _)) =
        super::super::hmi_plant_project::read_design(&inputs.root, &inputs.open)
    {
        pending.extend(
            design
                .equipment
                .into_iter()
                .map(|(path, entry)| (path, entry.block)),
        );
    }
    let mut variables = index.variables.clone();
    for (path, block) in pending {
        if index.resolve(&path).is_some() {
            continue;
        }
        let Some((root, name)) = path.split_once('.') else {
            continue;
        };
        if name.contains('.') {
            continue;
        }
        let Some(ty) = index.registry.lookup(&block) else {
            continue;
        };
        let target = if let Some(position) = variables
            .iter()
            .position(|node| node.path.eq_ignore_ascii_case(root))
        {
            position
        } else {
            variables.push(VariableNode {
                name: root.into(),
                path: root.into(),
                type_name: root.into(),
                kind: VariableKind::Program,
                kinds: vec![],
                writable: false,
                write_block: None,
                access: None,
                children: vec![],
                array: None,
                type_id: None,
                hidden: false,
            });
            variables.len() - 1
        };
        if !variables[target]
            .children
            .iter()
            .any(|node| node.path.eq_ignore_ascii_case(&path))
        {
            variables[target]
                .children
                .push(index.node(name, &path, ty, None, 0));
        }
    }
    Ok(variables)
}

/// The whole tree as JSON, hidden variables included, which the quality warnings read, as a
/// binding that names a hidden variable still binds (specification 10 §4.8); each node that names
/// no declared variable yet is marked `pending`.
pub(in crate::handlers::commands) fn json(
    inputs: &ProjectInputs,
    index: &Declarations,
) -> Result<serde_json::Value, String> {
    marked(variables(inputs, index)?, index)
}

/// The tree that the editor lists, its variable picker and its Tags (specification 39 §7 item 1),
/// as [`json`] gives it but without the hidden variables (specification 10 §4.8), as the runtime's
/// tree leaves them out.
pub(in crate::handlers::commands) fn listed_json(
    inputs: &ProjectInputs,
    index: &Declarations,
) -> Result<serde_json::Value, String> {
    marked(listed(inputs, index)?, index)
}

/// The tree without the hidden variables (specification 10 §4.8), from which the editor's lists
/// offer variables: the variable picker and Tags, and an equipment's dependency choices
/// (specification 39 §7 item 1 and §10.4).
pub(in crate::handlers::commands) fn listed(
    inputs: &ProjectInputs,
    index: &Declarations,
) -> Result<Vec<VariableNode>, String> {
    let mut nodes = variables(inputs, index)?;
    leave_out_hidden(&mut nodes);
    Ok(nodes)
}

/// Leaves the hidden nodes out of `nodes`, with what they hold, at every depth.
fn leave_out_hidden(nodes: &mut Vec<VariableNode>) {
    nodes.retain(|node| !node.hidden);
    for node in nodes {
        leave_out_hidden(&mut node.children);
        if let Some(array) = &mut node.array {
            leave_out_hidden(&mut array.element.children);
        }
    }
}

/// `nodes` as JSON, each node that names no declared variable yet marked `pending`.
fn marked(nodes: Vec<VariableNode>, index: &Declarations) -> Result<serde_json::Value, String> {
    let mut value = serde_json::to_value(nodes).map_err(|error| error.to_string())?;
    fn mark(node: &mut serde_json::Value, index: &Declarations) {
        if node["path"]
            .as_str()
            .is_some_and(|path| index.resolve(path).is_none())
        {
            node["pending"] = serde_json::json!(true);
        }
        if let Some(children) = node
            .get_mut("children")
            .and_then(serde_json::Value::as_array_mut)
        {
            for child in children {
                mark(child, index);
            }
        }
        if let Some(element) = node
            .get_mut("array")
            .and_then(|array| array.get_mut("element"))
        {
            mark(element, index);
        }
    }
    if let Some(nodes) = value.as_array_mut() {
        for node in nodes {
            mark(node, index);
        }
    }
    Ok(value)
}
