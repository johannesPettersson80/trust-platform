//! Member paths of HMI bindings (specification 39, §7.2–7.3).
//!
//! A path such as `FeedArea.P101.Running` or `FeedArea.Pumps[2].Running` starts at a program
//! instance or a global and walks function block instance members, structure fields and array
//! elements. The runtime resolves the paths that HMI pages bind in the running program through
//! its image's symbol and type tables (specification 44 §13.3); the editor's checks resolve them
//! in the project's declarations. Neither enumerates every nested member of every instance.

use indexmap::IndexMap;
use smol_str::SmolStr;
use trust_hir::symbols::ParamDirection;
use trust_runtime_core::native::image::{Image, NONE};

use crate::harness::Declarations;
use crate::memory::VariableStorage;
use crate::program_model::PropertyAlias;
use crate::runtime::program_access::{Located, ProgramRead};
use crate::runtime::RuntimeMetadata;
use crate::value::{array_offset_i64, Value};

#[cfg(test)]
mod tests;

/// A parsed member path.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MemberPath {
    /// Program instance or global the path starts at.
    pub root: SmolStr,
    /// The steps after the root.
    pub segments: Vec<PathSegment>,
}

/// One step of a member path.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PathSegment {
    /// A function block member or structure field.
    Field(SmolStr),
    /// An array element, one index per dimension.
    Index(Vec<i64>),
}

impl MemberPath {
    /// Parses a path written as identifiers separated by dots, each optionally followed by
    /// `[index]` or `[i, j]`.
    pub fn parse(path: &str) -> Result<Self, String> {
        if let Some((peer, local)) = path.split_once(':') {
            if peer.is_empty()
                || peer.len() > 128
                || !peer
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
                || local.contains(':')
            {
                return Err(
                    "a remote binding needs one runtime identity and a local member path"
                        .to_string(),
                );
            }
            let mut parsed = Self::parse(local)?;
            parsed.root = format!("{peer}:{}", parsed.root).into();
            return Ok(parsed);
        }
        if path.trim().is_empty() {
            return Err("the path is empty".to_string());
        }
        let mut root = None;
        let mut segments = Vec::new();
        for (position, part) in path.split('.').enumerate() {
            let (name, indices) = split_part(part).map_err(|error| format!("`{path}`: {error}"))?;
            if position == 0 {
                root = Some(name);
            } else {
                segments.push(PathSegment::Field(name));
            }
            segments.extend(indices.into_iter().map(PathSegment::Index));
        }
        Ok(Self {
            root: root.expect("splitting a non-empty path yields a first part"),
            segments,
        })
    }
}

/// Splits `Name`, `Name[1]`, `Name[1, 2]` or `Name[1][2]` into the identifier and its indices.
fn split_part(part: &str) -> Result<(SmolStr, Vec<Vec<i64>>), String> {
    let part = part.trim();
    let name_end = part.find('[').unwrap_or(part.len());
    let name = part[..name_end].trim();
    if name.is_empty() {
        return Err("an identifier is missing".to_string());
    }
    if !is_identifier(name) {
        return Err(format!("`{name}` is not an identifier"));
    }
    let mut rest = &part[name_end..];
    let mut indices = Vec::new();
    while !rest.is_empty() {
        let Some(inside) = rest.strip_prefix('[') else {
            return Err(format!("unexpected `{rest}`"));
        };
        let Some(close) = inside.find(']') else {
            return Err("a `]` is missing".to_string());
        };
        let index = inside[..close]
            .split(',')
            .map(|value| {
                let value = value.trim();
                value
                    .parse::<i64>()
                    .map_err(|_| format!("`{value}` is not an array index"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        indices.push(index);
        rest = inside[close + 1..].trim_start();
    }
    Ok((SmolStr::new(name), indices))
}

fn is_identifier(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some(first) if first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Where `path` lies in the running program: its first name a global or a program instance, then
/// function block members (inherited ones included), structure fields and array elements within
/// their declared bounds, matched without regard to case (IEC 61131-3 §6.1.2). `None` for a path
/// that names nothing, a remote path among them.
pub fn locate_member(path: &MemberPath, program: &dyn ProgramRead) -> Option<Located> {
    if !starts_at_a_root(&program.program_image(), path) {
        return None;
    }
    program.locate(&located_text(path)).ok()
}

/// Whether `path` starts where a path may start in the running program `image` (§7.2): at a
/// global or a program instance, never at a program's variable by its own name.
pub(crate) fn starts_at_a_root(image: &Image<'_>, path: &MemberPath) -> bool {
    image
        .find_symbol(&path.root.to_ascii_uppercase())
        .is_some_and(|(_, root)| root.parent == NONE && root.area != 0)
}

/// The value at `path` in the running program; `None` for a path that names nothing, and for an
/// instance, which holds no single value.
pub fn member_value(path: &MemberPath, program: &dyn ProgramRead) -> Option<Value> {
    let at = locate_member(path, program)?;
    program.read_at(&at).ok()
}

/// A path as the program's tables resolve it: `Main.Pumps[2,1].Running`.
fn located_text(path: &MemberPath) -> String {
    let mut text = path.root.to_string();
    for segment in &path.segments {
        match segment {
            PathSegment::Field(name) => {
                text.push('.');
                text.push_str(name);
            }
            PathSegment::Index(indices) => {
                let list: Vec<String> = indices.iter().map(i64::to_string).collect();
                text.push('[');
                text.push_str(&list.join(","));
                text.push(']');
            }
        }
    }
    text
}

/// Resolves a path against the declarations' storage, `metadata` naming the properties that the
/// program keeps as aliases of its variables (specification 39 §7 item 2). Identifiers match
/// without regard to case, as in IEC 61131-3; array indices use the declared bounds.
pub fn resolve_member<'a>(
    path: &MemberPath,
    metadata: &RuntimeMetadata,
    storage: &'a VariableStorage,
) -> Option<&'a Value> {
    resolve_member_with(path, metadata, storage, |_, _| {})
}

/// Resolves a path like [`resolve_member`] and reports each step that names a member of a
/// program, function block or class instance, with the instance's own type and the member's name,
/// a property's for a property. The write checks search the instance's chain from its own type,
/// as a call of a property's SET reaches the nearest block that declares a SET of it.
pub fn resolve_member_with<'a>(
    path: &MemberPath,
    metadata: &RuntimeMetadata,
    storage: &'a VariableStorage,
    mut on_instance_member: impl FnMut(&str, &str),
) -> Option<&'a Value> {
    let mut current = find_ignoring_case(storage.globals(), &path.root)?;
    for segment in &path.segments {
        current = match segment {
            PathSegment::Field(name) => match current {
                Value::Instance(id) => {
                    let own_type = &storage.get_instance(*id)?.type_name;
                    let (_, found) = instance_member(metadata, storage, *id, name)?;
                    on_instance_member(own_type.as_str(), name.as_str());
                    found
                }
                Value::Struct(structure) => find_ignoring_case(structure.fields(), name)?,
                _ => return None,
            },
            PathSegment::Index(indices) => element(current, indices)?,
        };
    }
    Some(current)
}

/// What a named part of a path names (specification 39, §7.8), so a rename can follow it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathStep {
    /// The first part: a global, with the program or function block type when it is an instance.
    Root {
        /// The instance's type, for a program instance its program.
        instance_type: Option<SmolStr>,
    },
    /// A member of an instance, with the type that declares it, a base for an inherited member.
    Member {
        /// The declaring type, for example `Pump`.
        declaring_type: SmolStr,
    },
    /// A structure field, with the structure type.
    Field {
        /// The structure type.
        structure_type: SmolStr,
    },
}

/// One step per named part of a path (indices name no part) in the project's declarations, or
/// `None` where it does not resolve.
pub fn path_steps(path: &MemberPath, declarations: &Declarations) -> Option<Vec<PathStep>> {
    let storage = declarations.storage();
    let mut current = find_ignoring_case(storage.globals(), &path.root)?;
    // A program instance a configuration names is of its program's type, not of its own name.
    let program = declarations.metadata().program_type(&path.root);
    let root = match current {
        Value::Instance(id) => Some(*id),
        _ => None,
    };
    let instance_type = match (root, program) {
        (Some(_), Some(program)) => Some(program.clone()),
        (Some(id), None) => Some(storage.get_instance(id)?.type_name.clone()),
        (None, _) => None,
    };
    let mut steps = vec![PathStep::Root { instance_type }];
    for segment in &path.segments {
        current = match segment {
            PathSegment::Field(name) => match current {
                Value::Instance(id) => {
                    let (declaring, found) =
                        instance_member(declarations.metadata(), storage, *id, name)?;
                    let declaring_type = match program {
                        Some(program) if Some(*id) == root => program.clone(),
                        _ => declaring.clone(),
                    };
                    steps.push(PathStep::Member { declaring_type });
                    found
                }
                Value::Struct(structure) => {
                    steps.push(PathStep::Field {
                        structure_type: structure.type_name().clone(),
                    });
                    find_ignoring_case(structure.fields(), name)?
                }
                _ => return None,
            },
            PathSegment::Index(indices) => element(current, indices)?,
        };
    }
    Some(steps)
}

/// A member of an instance with the type that declares it: a variable, or a property that the
/// program keeps as an alias of one of its type's variables, whose value is that variable's
/// (specification 44 §5.8). An inherited member lives in the instance's base part (IEC 61131-3
/// Edition 3, 6.6.5.3), so the chain of parents is searched, nearest first: a property that a
/// block declares again is its own, as the image lists it. A property whose GET does more is no
/// alias and names nothing, and so does an in-out ([`declared_in_out`]).
pub(crate) fn instance_member<'a>(
    metadata: &RuntimeMetadata,
    storage: &'a VariableStorage,
    id: crate::memory::InstanceId,
    name: &str,
) -> Option<(&'a SmolStr, &'a Value)> {
    let mut level = id;
    let mut instance = storage.get_instance(level)?;
    for _ in 0..32 {
        if let Some(found) = find_ignoring_case(&instance.variables, name) {
            if declared_in_out(metadata, &instance.type_name, name) {
                return None;
            }
            return Some((&instance.type_name, found));
        }
        if let Some(property) = declared_property(metadata, &instance.type_name, name) {
            let found = nearest_variable(storage, level, &property?.member)?;
            return Some((&instance.type_name, found));
        }
        level = instance.parent?;
        instance = storage.get_instance(level)?;
    }
    None
}

/// The variable `name` of the instance part `id` or, when that part's block does not declare it,
/// of the nearest base part that does: the variable that a GET of the part's block names, its own
/// or one it inherits (specification 44 §5.8, §6.4).
fn nearest_variable<'a>(
    storage: &'a VariableStorage,
    id: crate::memory::InstanceId,
    name: &str,
) -> Option<&'a Value> {
    let mut instance = storage.get_instance(id)?;
    // Inheritance chains are short; the bound only guards against a malformed cycle.
    for _ in 0..32 {
        if let Some(found) = find_ignoring_case(&instance.variables, name) {
            return Some(found);
        }
        instance = storage.get_instance(instance.parent?)?;
    }
    None
}

/// Whether the function block or program `type_name` declares `member` as `VAR_IN_OUT`: it refers
/// to the variable that a call of its instance passes, and it "can only be used in the function
/// block body and within the call statement" (IEC 61131-3 Ed.3 §6.6.7.2.6, §6.6.7.7), so an HMI
/// path names no such member (specification 39 §7 item 2). A configured program instance is found
/// by its own name, as its storage names it.
pub(crate) fn declared_in_out(metadata: &RuntimeMetadata, type_name: &str, member: &str) -> bool {
    let named = |name: &str| name.eq_ignore_ascii_case(member);
    if let Some(block) = find_ignoring_case(metadata.function_blocks(), type_name) {
        return block
            .params
            .iter()
            .any(|param| param.direction == ParamDirection::InOut && named(&param.name));
    }
    find_ignoring_case(metadata.programs(), type_name)
        .or_else(|| find_ignoring_case(metadata.program_templates(), type_name))
        .is_some_and(|program| {
            program
                .vars
                .iter()
                .any(|var| var.in_out && named(&var.name))
        })
}

/// The properties that the function block or class `type_name` itself declares and the program
/// keeps as aliases of a variable (specification 44 §5.8), in their declaration order; none for
/// another type.
pub(crate) fn property_aliases<'m>(
    metadata: &'m RuntimeMetadata,
    type_name: &str,
) -> &'m [PropertyAlias] {
    match find_ignoring_case(metadata.function_blocks(), type_name) {
        Some(block) => &block.property_aliases,
        None => find_ignoring_case(metadata.classes(), type_name)
            .map_or(&[], |class| class.property_aliases.as_slice()),
    }
}

/// Whether the function block or class `type_name` itself declares a property or method `name`
/// (a property's GET is a method of its name): `Some` with the property's alias when the program
/// keeps it as one (specification 44 §5.8), else `Some(None)`; `None` where it declares neither.
pub(crate) fn declared_property<'m>(
    metadata: &'m RuntimeMetadata,
    type_name: &str,
    name: &str,
) -> Option<Option<&'m PropertyAlias>> {
    let (methods, aliases) = match find_ignoring_case(metadata.function_blocks(), type_name) {
        Some(block) => (&block.methods, &block.property_aliases),
        None => {
            let class = find_ignoring_case(metadata.classes(), type_name)?;
            (&class.methods, &class.property_aliases)
        }
    };
    methods
        .iter()
        .any(|method| method.name.eq_ignore_ascii_case(name))
        .then(|| {
            aliases
                .iter()
                .find(|alias| alias.name.eq_ignore_ascii_case(name))
        })
}

fn element<'a>(value: &'a Value, indices: &[i64]) -> Option<&'a Value> {
    let Value::Array(array) = value else {
        return None;
    };
    array
        .elements()
        .get(array_offset_i64(array.dimensions(), indices)?)
}

/// Looks a name up the way IEC 61131-3 compares identifiers: without regard to case.
pub(crate) fn find_ignoring_case<'a, T>(
    map: &'a IndexMap<SmolStr, T>,
    name: &str,
) -> Option<&'a T> {
    map.get(name).or_else(|| {
        map.iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value)
    })
}
