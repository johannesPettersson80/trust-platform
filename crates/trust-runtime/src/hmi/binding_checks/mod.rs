//! Binding checks of HMI pages against the compiled program (specification 39, §7.6).

use serde::Serialize;
use trust_hir::symbols::ParamDirection;

use super::catalogue::{Catalogue, ComponentDef, ValueKind};
use super::member_paths::{find_ignoring_case as find, MemberPath};
use super::page_files::{HmiBinding, HmiBindingDirection, HmiObject, HmiPage, MODE_NAMES};
use crate::program_model::{
    property_setter_method_name, FunctionBlockBase, MethodDef, Param, PropertyAlias, VarDef,
};
use crate::runtime::RuntimeMetadata;

mod attachments;
mod faceplate_fields;
mod pairs;
mod placed;
mod program;
mod running;

pub use faceplate_fields::{check_faceplate, field_problems, without_fields};
pub use pairs::{block_named, check_pair, PairProblem, PairProgram};
pub use placed::check_placements;
pub use program::{CheckedProgram, Held, Named, Program};
pub use running::RunningProgram;
mod pipes;

#[cfg(test)]
mod attachment_tests;
#[cfg(test)]
mod pair_tests;
#[cfg(test)]
mod pipe_tests;
#[cfg(test)]
mod running_configured_tests;
#[cfg(test)]
mod running_property_tests;
#[cfg(test)]
pub(crate) mod running_tests;
#[cfg(test)]
mod tests;

/// One problem with an object of a page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BindingProblem {
    /// Id of the object.
    pub object: String,
    /// The bound property, when the problem belongs to a binding.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub property: Option<String>,
    /// Plain description.
    pub message: String,
    /// The point a control writes that no rule of the write policy covers, which the editor's
    /// quick fix allows (specification 39, §12.2.3); none for any other problem.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub point: Option<String>,
}

/// Checks every object and binding of a page.
pub fn check_page(
    page: &HmiPage,
    catalogue: &Catalogue,
    program: &dyn CheckedProgram,
) -> Vec<BindingProblem> {
    check_page_with_remote(page, catalogue, program, &std::collections::BTreeMap::new())
}

/// Checks against explicitly supplied, fresh owner catalogue entries as well as local metadata.
pub fn check_page_with_remote(
    page: &HmiPage,
    catalogue: &Catalogue,
    program: &dyn CheckedProgram,
    remote: &std::collections::BTreeMap<String, serde_json::Value>,
) -> Vec<BindingProblem> {
    let mut problems = Vec::new();
    for object in &page.objects {
        let Some(component) = catalogue.component(&object.kind) else {
            problems.push(problem(
                object,
                None,
                format!("the component type \"{}\" is not defined", object.kind),
            ));
            continue;
        };
        problems.extend(placed::check_placed(object, program));
        if let Some(command) = &object.command {
            let checked = (|| -> Result<(), String> {
                if component.category != super::catalogue::ComponentCategory::Control {
                    return Err("only an operator control may declare a capability command".into());
                }
                program.check_command(&MemberPath::parse(&command.instance)?, command)
            })();
            if let Err(message) = checked {
                problems.push(problem(object, Some("command"), message));
            }
        }
        for (property, binding) in &object.bind {
            if let Some(quality) = &binding.quality
                && let Err(message) = check_quality(quality, program, remote)
            {
                problems.push(problem(object, Some(property), message));
            }
            if let Err(message) =
                check_direction(component, property, binding, object.command.is_some())
                    .and_then(|()| {
                        check_binding_with_remote(component, property, binding, program, remote)
                    })
                    .and_then(|()| check_choices(object, property, binding, program))
            {
                problems.push(problem(object, Some(property), message));
            }
        }
    }
    problems.extend(pipes::check_pipes(page, catalogue, program, remote));
    problems.extend(attachments::check_attachments(page, catalogue));
    problems
}

/// Drawing and binding checks with a declaration-only resolver, shared by the editor.
/// The callback owns type/access checks; no runtime, storage or PLC evaluation is required.
pub fn check_declared_page(
    page: &HmiPage,
    catalogue: &Catalogue,
    check: &dyn Fn(&ComponentDef, &str, &HmiBinding) -> Result<(), String>,
) -> Vec<BindingProblem> {
    let mut problems = Vec::new();
    for object in &page.objects {
        let Some(component) = catalogue.component(&object.kind) else {
            problems.push(problem(
                object,
                None,
                format!("the component type \"{}\" is not defined", object.kind),
            ));
            continue;
        };
        for (property, binding) in &object.bind {
            let checked = check_direction(component, property, binding, object.command.is_some())
                .and_then(|()| check(component, property, binding));
            if let Err(error) = checked {
                problems.push(problem(object, Some(property), error));
            }
        }
    }
    problems.extend(pipes::check_pipes_using(page, catalogue, check));
    problems.extend(attachments::check_attachments(page, catalogue));
    problems
}

fn problem(object: &HmiObject, property: Option<&str>, message: String) -> BindingProblem {
    BindingProblem {
        object: object.id.clone(),
        property: property.map(str::to_string),
        message,
        point: None,
    }
}

fn check_quality(
    quality: &str,
    program: &dyn CheckedProgram,
    remote: &std::collections::BTreeMap<String, serde_json::Value>,
) -> Result<(), String> {
    let path = MemberPath::parse(quality)?;
    let valid = if super::remote_values::remote_path(&path).is_some() {
        remote
            .get(&super::remote_values::qualified_key(quality))
            .and_then(|entry| entry["kinds"].as_array())
            .is_some_and(|kinds| {
                kinds
                    .iter()
                    .any(|kind| kind == "boolean" || kind == "enumeration")
            })
    } else {
        matches!(
            program.named(&path),
            Some(Named::Value(held))
                if held.is(ValueKind::Boolean) || held.is(ValueKind::Enumeration)
        )
    };
    if valid {
        Ok(())
    } else {
        Err(format!("quality {quality} must name a BOOL or quality enumeration with a fresh owner declaration"))
    }
}

/// Whether a binding's direction suits its property: one of the property's directions, or only
/// reading on a control that calls a method. Such a control writes nothing through its bindings;
/// its command calls the method, and its bindings show the program's values (§12.2).
pub(super) fn check_direction(
    component: &ComponentDef,
    property: &str,
    binding: &HmiBinding,
    calls_method: bool,
) -> Result<(), String> {
    let kind = &component.kind;
    let rule = component
        .property(property)
        .ok_or_else(|| format!("a {kind} has no property \"{property}\""))?;
    if rule.directions.contains(&binding.direction)
        || (calls_method && binding.direction == HmiBindingDirection::Read)
    {
        return Ok(());
    }
    let allowed = rule
        .directions
        .iter()
        .map(|direction| direction_words(*direction))
        .collect::<Vec<_>>()
        .join(" or ");
    Err(format!(
        "a {kind}'s {property} only {allowed}, but this binding {}",
        direction_words(binding.direction)
    ))
}

/// Whether the program has a binding's value with a kind its property takes; its direction is
/// [`check_direction`]'s.
pub(super) fn check_binding_with_remote(
    component: &ComponentDef,
    property: &str,
    binding: &HmiBinding,
    program: &dyn CheckedProgram,
    remote: &std::collections::BTreeMap<String, serde_json::Value>,
) -> Result<(), String> {
    let kind = &component.kind;
    let rule = component
        .property(property)
        .ok_or_else(|| format!("a {kind} has no property \"{property}\""))?;
    let path = MemberPath::parse(&binding.path)
        .map_err(|error| format!("\"{}\" is not a valid path: {error}", binding.path))?;
    if super::remote_values::remote_path(&path).is_some() {
        let variable = remote
            .get(&super::remote_values::qualified_key(&binding.path))
            .ok_or_else(|| {
                format!(
                    "\"{}\" has no fresh owning-runtime publish declaration",
                    binding.path
                )
            })?;
        let kinds = variable["kinds"]
            .as_array()
            .ok_or("owner declaration has no value kinds")?;
        if !rule.accepts.iter().any(|kind| {
            serde_json::to_value(kind)
                .ok()
                .is_some_and(|kind| kinds.contains(&kind))
        }) {
            return Err(format!(
                "\"{}\" has incompatible published value kinds",
                binding.path
            ));
        }
        if binding.direction != HmiBindingDirection::Read && variable["writable"] != true {
            return Err(format!(
                "\"{}\" cannot be written on its owning runtime",
                binding.path
            ));
        }
        return Ok(());
    }
    let named = program
        .named(&path)
        .ok_or_else(|| format!("\"{}\" is not a variable of the program", binding.path))?;
    // No kind of value is an instance.
    let taken = match &named {
        Named::Value(held) => rule.accepts.iter().any(|accepted| held.is(*accepted)),
        Named::Instance(_) => false,
    };
    if !taken {
        let needed = rule
            .accepts
            .iter()
            .map(|accepted| accepted.words())
            .collect::<Vec<_>>()
            .join(" or ");
        let actual = match &named {
            Named::Value(held) => held.type_name().to_string(),
            // As the debugger names an instance's type.
            Named::Instance(_) => "INSTANCE".to_string(),
        };
        return Err(format!(
            "\"{}\" is {actual}; a {kind}'s {property} needs {needed}",
            binding.path
        ));
    }
    if binding.direction != HmiBindingDirection::Read
        && let Some(reason) = program.write_block(&path)
    {
        return Err(format!(
            "\"{}\" {reason} and cannot be written",
            binding.path
        ));
    }
    Ok(())
}

/// A selector's options are values of a bound enumeration, and a mode selector's enumeration
/// has the modes it offers (§5.8). A number target takes any options.
fn check_choices(
    object: &HmiObject,
    property: &str,
    binding: &HmiBinding,
    program: &dyn CheckedProgram,
) -> Result<(), String> {
    let own: Vec<&str> = object
        .options
        .iter()
        .flatten()
        .map(String::as_str)
        .collect();
    let offered = match (object.kind.as_str(), property) {
        ("selector", "value") => own,
        ("mode-selector", "mode") if own.is_empty() => MODE_NAMES.to_vec(),
        ("mode-selector", "mode") => own,
        _ => return Ok(()),
    };
    let Ok(path) = MemberPath::parse(&binding.path) else {
        return Ok(());
    };
    let Some(Named::Value(held)) = program.named(&path) else {
        return Ok(());
    };
    let Some(type_name) = held.enumeration() else {
        return Ok(());
    };
    let Some(values) = program.enumeration_values(type_name) else {
        return Ok(());
    };
    match offered.iter().find(|option| {
        !values
            .iter()
            .any(|(name, _)| name.eq_ignore_ascii_case(option))
    }) {
        Some(mode) if object.kind == "mode-selector" => Err(format!(
            "{type_name} has no value {mode}; list the modes it has in options"
        )),
        Some(option) => Err(format!("\"{option}\" is not a value of {type_name}")),
        None => Ok(()),
    }
}

fn direction_words(direction: HmiBindingDirection) -> &'static str {
    match direction {
        HmiBindingDirection::Read => "reads",
        HmiBindingDirection::Write => "writes",
        HmiBindingDirection::ReadWrite => "reads and writes",
    }
}

/// Why a global cannot be written, if it cannot: it is a constant. The variable picker uses the
/// same rule for the roots of its tree (§7.1).
pub(super) fn global_write_block(metadata: &RuntimeMetadata, name: &str) -> Option<String> {
    metadata
        .global_is_constant(name)
        .then(|| "is a constant".to_string())
}

/// The answer to a write of a property that the HMI can only read (§7 item 6): one without a SET,
/// or whose SET, the one a write of it reaches, does more than assign the variable its GET
/// returns or is declared by a block nearer the instance than its GET.
pub(crate) const ONLY_READ_PROPERTY: &str = "is a property the HMI can only read";

/// Why a member of an instance cannot be written from outside it, if it cannot (§7 item 6): it is
/// an output of a function block (or of a block it extends), a constant of a program, a function
/// block or a class (or of a type it extends), or a property the HMI can only read. `type_name` is
/// the instance's own type, or the part of it that holds the member's variable. Its chain is
/// searched nearest first, as a call reaches a member, so that a property's GET and its SET are
/// those a call of the property reaches. The variable picker uses the same rule (§7.1).
pub(super) fn member_write_block(
    metadata: &RuntimeMetadata,
    type_name: &str,
    member: &str,
) -> Option<String> {
    let is_constant = |vars: &[VarDef]| {
        vars.iter()
            .any(|var| var.constant && var.name.eq_ignore_ascii_case(member))
    };
    if let Some(program) = find(metadata.program_templates(), type_name) {
        return is_constant(&program.vars).then(|| "is a constant".to_string());
    }
    let setter = property_setter_method_name(&member.into());
    // Whether a block nearer the instance than the one searched declares the property's SET.
    let mut set_nearer = false;
    let mut owner = type_name;
    // Inheritance chains are short; the bound only guards against a malformed cycle.
    for _ in 0..32 {
        let level = Declares::of(metadata, owner)?;
        if let Some(param) = level
            .params
            .iter()
            .find(|param| param.name.eq_ignore_ascii_case(member))
        {
            return (param.direction == ParamDirection::Out)
                .then(|| format!("is an output of {}", level.name));
        }
        if level
            .vars
            .iter()
            .any(|var| var.name.eq_ignore_ascii_case(member))
        {
            return is_constant(level.vars).then(|| "is a constant".to_string());
        }
        if level.declares(member) {
            // A property is written as the variable it is an alias of (specification 44 §5.8).
            let alias = level
                .aliases
                .iter()
                .find(|alias| alias.name.eq_ignore_ascii_case(member))?;
            return if alias.writable && !set_nearer {
                member_write_block(metadata, owner, &alias.member)
            } else {
                Some(ONLY_READ_PROPERTY.to_string())
            };
        }
        set_nearer |= level.declares(&setter);
        owner = level.base?;
    }
    None
}

/// What a function block or class declares, as the write rule reads it.
struct Declares<'m> {
    name: &'m str,
    params: &'m [Param],
    vars: &'m [VarDef],
    methods: &'m [MethodDef],
    aliases: &'m [PropertyAlias],
    base: Option<&'m str>,
}

impl<'m> Declares<'m> {
    fn of(metadata: &'m RuntimeMetadata, type_name: &str) -> Option<Self> {
        if let Some(block) = find(metadata.function_blocks(), type_name) {
            return Some(Self {
                name: &block.name,
                params: &block.params,
                vars: &block.vars,
                methods: &block.methods,
                aliases: &block.property_aliases,
                base: block.base.as_ref().map(|base| match base {
                    FunctionBlockBase::FunctionBlock(base) | FunctionBlockBase::Class(base) => {
                        base.as_str()
                    }
                }),
            });
        }
        let class = find(metadata.classes(), type_name)?;
        Some(Self {
            name: &class.name,
            params: &[],
            vars: &class.vars,
            methods: &class.methods,
            aliases: &class.property_aliases,
            base: class.base.as_deref(),
        })
    }

    /// Whether it declares a method `name`, a property's GET named as the property among them.
    fn declares(&self, name: &str) -> bool {
        self.methods
            .iter()
            .any(|method| method.name.eq_ignore_ascii_case(name))
    }
}
