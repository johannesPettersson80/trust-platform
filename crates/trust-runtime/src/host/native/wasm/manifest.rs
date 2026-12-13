//! Describe the cells the worker can reach. Addresses are resolved after linking.

use std::collections::BTreeSet;

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use trust_plc_abi::{AREA_INPUTS, AREA_OUTPUTS};
use trust_runtime_core::native::image::{
    SYMBOL_CONSTANT, SYMBOL_INPUT, SYMBOL_OUTPUT, SYMBOL_PROGRAM,
};

use super::super::{
    emit::{find_pou, parameters},
    front::Front,
    model::Model,
    tables::Pending,
    types::{Kind, Ty, TypeInfo},
};
use super::{layout::Storage, Adapter, NativeError};

/// A custom section (id 0) containing a 12-byte name and a 32-byte layout digest.
/// Both lengths fit in one unsigned LEB128 byte. Omit the hash of the finished
/// module to avoid a circular dependency between the two files.
pub(super) fn layout_section(description: &Value) -> Vec<u8> {
    let mut layout = description.clone();
    if let Some(fields) = layout.as_object_mut() {
        fields.remove("module");
    }
    layout.sort_all_objects();
    let mut section = b"\0\x2d\x0ctrust.layout".to_vec();
    section.extend(Sha256::digest(layout.to_string().as_bytes()));
    section
}

/// The program layout describes storage. Recover the connection directions from the
/// same declarations the compiler uses to check the configuration's parameter list.
pub(super) fn directions(front: &Front, model: &Model<'_>, symbols: &mut [Pending]) {
    use trust_syntax::syntax::SyntaxKind;

    // The native debugger also describes the arguments of internal FB calls.
    // Only the program's parameters and direct addresses are machine ports.
    for symbol in symbols.iter_mut() {
        symbol.flags &= !(SYMBOL_INPUT | SYMBOL_OUTPUT);
    }
    for instance in &model.instances {
        let name = &model.program_types[instance.program].def.name;
        let Some((_, pou)) = find_pou(front, SyntaxKind::Program, name, None) else {
            continue;
        };
        let (inputs, outputs) = parameters(&pou);
        for (names, flag) in [(inputs, SYMBOL_INPUT), (outputs, SYMBOL_OUTPUT)] {
            for name in names {
                let path = format!("{}.{name}", instance.name).to_ascii_uppercase();
                if let Ok(index) = symbols.binary_search_by(|s| s.canonical.cmp(&path)) {
                    symbols[index].flags |= flag;
                    // The parameter itself is not a tag for a structure. Export its
                    // fields, including nested fields, under the same direction.
                    let prefix = format!("{path}.");
                    let first = symbols.partition_point(|s| s.canonical < prefix);
                    for field in symbols[first..]
                        .iter_mut()
                        .take_while(|s| s.canonical.starts_with(&prefix))
                    {
                        field.flags |= flag;
                    }
                }
            }
        }
    }
}

fn task_list(
    model: &Model<'_>,
    adapter: Adapter,
    warnings: &mut Vec<String>,
) -> Result<Vec<Value>, NativeError> {
    let mut tasks = Vec::new();
    for task in &model.tasks {
        let programs: Vec<_> = task
            .programs
            .iter()
            .map(|&index| model.instances[index].name.as_str())
            .collect();
        let name = if task.name.is_empty() {
            "Background"
        } else {
            task.name.as_str()
        };
        let mut item = json!({"name":name,"priority":task.priority,"programs":programs});
        if let Some(trigger) = &task.single {
            if task.interval_ns != 0 && adapter == Adapter::Oip {
                return Err(NativeError::Compile(format!(
                    "OIP v1 cannot schedule both an event and an interval on task {name}"
                )));
            }
            item["kind"] = json!("event");
            item["trigger"] = json!(trigger.as_str());
        } else if task.interval_ns == 0 {
            item["kind"] = json!("step");
        } else {
            item["kind"] = json!("periodic");
        }
        if task.interval_ns != 0 {
            item["intervalNs"] = json!(task.interval_ns);
            if adapter == Adapter::Oip {
                warnings.push(format!("OIP v1 schedules {name} after its first interval ({} ns). truST releases it at time zero.", task.interval_ns));
            }
        }
        tasks.push(item);
    }
    if tasks.is_empty() {
        return Err(NativeError::Compile(
            "the WebAssembly controller has no runnable task".into(),
        ));
    }
    Ok(tasks)
}

fn elementary(info: &TypeInfo, item: &mut Value) -> Option<&'static str> {
    match info.kind {
        Kind::Str(n) | Kind::WStr(n) => {
            if !(1..=32767).contains(&n) {
                return None;
            }
            item["length"] = json!(n);
            Some(if matches!(info.kind, Kind::Str(_)) {
                "STRING"
            } else {
                "WSTRING"
            })
        }
        _ => Some(match info.scalar()?.name() {
            "TIME_OF_DAY" => "TOD",
            "LTIME_OF_DAY" => "LTOD",
            "DATE_AND_TIME" => "DT",
            "LDATE_AND_TIME" => "LDT",
            name => name,
        }),
    }
}

struct Tag<'a> {
    name: &'a str,
    ty: Ty,
    offset: u32,
    flags: u8,
}

// OIP arrays cannot carry a bit number. A packed array needs one tag per
// bit. Walk structured arrays in IEC index order. Each field uses its own
// binding when located and its declared position within the array otherwise.
fn indexed_fields(
    model: &Model<'_>,
    tag: Tag<'_>,
    emit: &mut impl FnMut(Tag<'_>) -> Result<(), NativeError>,
) -> Result<(), NativeError> {
    let info = model.types.info(tag.ty);
    match &info.kind {
        Kind::Array { elem, dims } => {
            let stride = model.types.info(*elem).size;
            let count = info.size.checked_div(stride).ok_or_else(|| {
                NativeError::Compile(format!("{} has a zero-sized element", tag.name))
            })?;
            let mut indices: Vec<_> = dims.iter().map(|(low, _)| *low).collect();
            for n in 0..count {
                let suffix = indices
                    .iter()
                    .map(i64::to_string)
                    .collect::<Vec<_>>()
                    .join(",");
                indexed_fields(
                    model,
                    Tag {
                        name: &format!("{}[{suffix}]", tag.name),
                        ty: *elem,
                        offset: tag.offset + n * stride,
                        flags: tag.flags,
                    },
                    emit,
                )?;
                for (index, &(low, high)) in indices.iter_mut().zip(dims).rev() {
                    if *index < high {
                        *index += 1;
                        break;
                    }
                    *index = low;
                }
            }
        }
        Kind::Struct { members } => {
            for member in members {
                indexed_fields(
                    model,
                    Tag {
                        name: &format!("{}.{}", tag.name, member.name),
                        ty: member.ty,
                        offset: tag.offset + member.offset,
                        flags: tag.flags | member.flags,
                    },
                    emit,
                )?;
            }
        }
        _ => emit(tag)?,
    }
    Ok(())
}

fn variable(
    storage: &Storage,
    model: &Model<'_>,
    tag: Tag<'_>,
    adapter: Adapter,
    base: u32,
) -> Result<Option<Value>, NativeError> {
    let mut item = json!({"name":tag.name,"hold":false});
    let mut info = model.types.info(tag.ty);
    let offset = tag.offset;
    let mut at = storage.public_output(offset).unwrap_or(offset);
    let mut direction = match tag.flags & (SYMBOL_INPUT | SYMBOL_OUTPUT) {
        SYMBOL_INPUT => Some("in"),
        SYMBOL_OUTPUT => Some("out"),
        _ => None,
    };
    if let Kind::Array { elem, ref dims } = info.kind {
        info = model.types.info(elem);
        let dims: Vec<_> = dims
            .iter()
            .map(|(lo, hi)| json!({"lo":lo,"hi":hi}))
            .collect();
        item["dims"] = json!(dims);
    }
    let Some(name) = elementary(info, &mut item) else {
        return Ok(None);
    };
    item["type"] = json!(name);
    if tag.flags & SYMBOL_CONSTANT != 0 {
        item["constant"] = json!(true);
    }
    if let Some((index, binding)) = storage.binding_at(offset) {
        let idx = usize::from(binding.image - 1);
        at = storage.images[idx] + (binding.byte - storage.areas[idx].0);
        direction = match binding.image {
            AREA_INPUTS => Some("in"),
            AREA_OUTPUTS => Some("out"),
            _ => None,
        };
        if adapter == Adapter::Portable || item.get("dims").is_none() {
            item["address"] = json!(model.bindings[index].address.to_string());
        }
        if binding.width == 0 {
            item["bit"] = json!(binding.bit);
        }
        if binding.millis {
            item["unit"] = json!("ms");
            if let Some(public) = storage.oip_time(at) {
                at = public;
                item["size"] = json!(8);
            } else {
                item["size"] = json!(4);
            }
        }
    } else if adapter == Adapter::Portable
        && direction == Some("in")
        && tag.flags & SYMBOL_CONSTANT == 0
    {
        item["bytes"] = json!(model.types.info(tag.ty).size);
    }
    let align = if item["size"] == 4 { 4 } else { info.align };
    if !at.is_multiple_of(align) {
        return Err(NativeError::Compile(format!(
            "{} is not aligned to {align} bytes in WebAssembly",
            tag.name
        )));
    }
    item["at"] = json!(base + at);
    if let Some(dir) = direction {
        item["dir"] = json!(dir);
    }
    Ok(Some(item))
}

pub(super) fn describe(
    storage: &Storage,
    model: &Model<'_>,
    symbols: &[Pending],
    adapter: Adapter,
    base: u32,
    size: u32,
    warnings: &mut Vec<String>,
) -> Result<Value, NativeError> {
    if !base.is_multiple_of(8) || base.checked_add(storage.size).is_none_or(|end| end > size) {
        return Err(NativeError::Module(
            "invalid WebAssembly controller memory layout".into(),
        ));
    }
    let tasks = task_list(model, adapter, warnings)?;
    let mut variables = Vec::new();
    let mut emit = |tag: Tag<'_>| {
        if let Some(value) = variable(storage, model, tag, adapter, base)? {
            variables.push(value);
        }
        Ok(())
    };
    for symbol in symbols {
        if symbol.hidden || symbol.flags & SYMBOL_PROGRAM != 0 {
            continue;
        }
        let tag = Tag {
            name: &symbol.display,
            ty: Ty(symbol.type_index),
            offset: storage.position(symbol)?,
            flags: symbol.flags,
        };
        if let Kind::Array { elem, .. } = model.types.info(tag.ty).kind
            && (storage
                .binding_at(tag.offset)
                .is_some_and(|(_, binding)| binding.width == 0)
                || matches!(
                    model.types.info(elem).kind,
                    Kind::Struct { .. } | Kind::Array { .. }
                ))
        {
            indexed_fields(model, tag, &mut emit)?;
        } else {
            emit(tag)?;
        }
    }
    if adapter == Adapter::Oip {
        // OIP resolves names and optional address aliases in one namespace.
        // Keep every qualified name, but register each address only once.
        let mut names: BTreeSet<_> = variables
            .iter()
            .filter_map(|v| v["name"].as_str().map(str::to_ascii_uppercase))
            .collect();
        for item in variables.iter_mut().filter_map(Value::as_object_mut) {
            if let Some(address) = item.get("address").and_then(Value::as_str)
                && !names.insert(address.to_ascii_uppercase())
            {
                item.remove("address");
            }
        }
    }
    for task in &model.tasks {
        if let Some(trigger) = &task.single
            && !variables.iter().any(|v| {
                v["type"] == "BOOL"
                    && v["name"]
                        .as_str()
                        .is_some_and(|s| s.eq_ignore_ascii_case(trigger))
            })
        {
            return Err(NativeError::Compile(format!(
                "no visible BOOL for event trigger {trigger}"
            )));
        }
    }
    let mut result = json!({"tasks":tasks,"variables":variables});
    match adapter {
        Adapter::Oip => result["oip"] = json!(1),
        Adapter::Portable => {
            result["trust"] = json!(1);
            result["memoryBytes"] = json!(size);
            let labels = ["inputs", "outputs", "markers"];
            let areas: Vec<_> = labels
                .iter()
                .enumerate()
                .map(|(i, name)| {
                    json!({"name": name, "at": base + storage.images[i], "bytes": storage.areas[i].1})
                })
                .collect();
            result["areas"] = json!(areas);
        }
    }
    Ok(result)
}
