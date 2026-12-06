//! Method commands checked against the project's declarations and the control that sends them
//! (specification 39, §21.2 item 2): the block implements the interface, the interface declares
//! the method, the method returns BOOL and takes inputs only, and every input fits its type, the
//! control's options and its limits. The binding checks of `hmi check`, of a deployment and of the
//! editor check a command so; the running runtime checks it against the program that runs, through
//! that program's image (`program_checks`).
use super::capability::{Argument, MethodCommand};
use crate::{
    hmi::page_files::{HmiObject, HmiScalar},
    hmi::write_value::{declared_capacity, text_fits},
    program_model::{ClassDef, FunctionBlockBase, FunctionBlockDef, InterfaceDef, MethodDef},
    runtime::RuntimeMetadata,
    value::Value,
};
use serde_json::{json, Value as Json};
use std::collections::BTreeSet;
use trust_hir::symbols::ParamDirection;
use trust_hir::types::{ArrayDimensionExt, TypeRegistry};
use trust_hir::Type;

/// Whether a class or FB implements an interface, including inherited capabilities.
pub fn implements(metadata: &RuntimeMetadata, block: &str, interface: &str) -> bool {
    implements_in(
        metadata.function_blocks(),
        metadata.classes(),
        metadata.interfaces(),
        block,
        interface,
    )
}

pub(crate) fn implements_in(
    blocks_by_name: &indexmap::IndexMap<smol_str::SmolStr, FunctionBlockDef>,
    classes: &indexmap::IndexMap<smol_str::SmolStr, ClassDef>,
    interface_defs: &indexmap::IndexMap<smol_str::SmolStr, InterfaceDef>,
    block: &str,
    interface: &str,
) -> bool {
    let mut blocks = vec![block.to_owned()];
    let mut visited = BTreeSet::new();
    while let Some(name) = blocks.pop() {
        if !visited.insert(name.to_ascii_uppercase()) {
            continue;
        }
        let (interfaces, base) = if let Some(definition) = blocks_by_name
            .values()
            .find(|item| item.name.eq_ignore_ascii_case(&name))
        {
            (
                &definition.interfaces,
                definition.base.as_ref().map(|base| match base {
                    FunctionBlockBase::FunctionBlock(name) | FunctionBlockBase::Class(name) => {
                        name.to_string()
                    }
                }),
            )
        } else if let Some(definition) = classes
            .values()
            .find(|item| item.name.eq_ignore_ascii_case(&name))
        {
            (
                &definition.interfaces,
                definition.base.as_ref().map(ToString::to_string),
            )
        } else {
            continue;
        };
        if let Some(base) = base {
            blocks.push(base);
        }
        let mut pending: Vec<_> = interfaces.iter().map(ToString::to_string).collect();
        let mut checked = BTreeSet::new();
        while let Some(candidate) = pending.pop() {
            if candidate.eq_ignore_ascii_case(interface) {
                return true;
            }
            if !checked.insert(candidate.to_ascii_uppercase()) {
                continue;
            }
            // Every base of the interface: it may extend several (specification 04).
            if let Some(definition) = interface_defs
                .values()
                .find(|item| item.name.eq_ignore_ascii_case(&candidate))
            {
                pending.extend(definition.bases.iter().map(ToString::to_string));
            }
        }
    }
    false
}

pub(crate) fn declared_method<'a>(
    metadata: &'a RuntimeMetadata,
    interface: &str,
    method: &str,
) -> Option<&'a MethodDef> {
    declared_method_in(metadata.interfaces(), interface, method)
}

pub(crate) fn declared_method_in<'a>(
    interface_defs: &'a indexmap::IndexMap<smol_str::SmolStr, InterfaceDef>,
    interface: &str,
    method: &str,
) -> Option<&'a MethodDef> {
    // The interface's own methods first, then its bases' depth first in their written order: an
    // interface may extend several (specification 04, "Interface Inheritance").
    let mut pending = vec![interface.to_owned()];
    let mut visited = BTreeSet::new();
    while let Some(name) = pending.pop() {
        if !visited.insert(name.to_ascii_uppercase()) {
            continue;
        }
        let Some(definition) = interface_defs
            .values()
            .find(|definition| definition.name.eq_ignore_ascii_case(&name))
        else {
            continue;
        };
        if let Some(found) = definition
            .methods
            .iter()
            .find(|m| m.name.eq_ignore_ascii_case(method))
        {
            return Some(found);
        }
        pending.extend(definition.bases.iter().rev().map(ToString::to_string));
    }
    None
}

/// Validate a declared command without executing the PLC or changing any instance, with the
/// runtime's checks in the runtime's order, so that the first that fails is the reason the runtime
/// gives (specification 39, §21.2 item 5): `block` implements the interface, the interface
/// declares the method, the method takes inputs only and returns BOOL (TRUE when the instance
/// accepts the command), the arguments name its inputs, at most one takes the entered value, and
/// each fixed value fits its type, a text within its input's declared capacity. An input the
/// arguments leave out is no error: a call gives it the initial value the interface declares
/// (IEC 61131-3 §6.6.1).
pub fn check(
    metadata: &RuntimeMetadata,
    block: &str,
    command: &MethodCommand,
) -> Result<(), String> {
    command.validate()?;
    if !implements(metadata, block, &command.interface) {
        return Err(format!(
            "{} does not implement {}",
            block, command.interface
        ));
    }
    let method = declared_method(metadata, &command.interface, &command.method)
        .ok_or_else(|| format!("{} has no method {}", command.interface, command.method))?;
    // A method that takes an output, an in-out, a function block instance or an `ARRAY[*]` has
    // no tool entry in the program's image, so the runtime refuses its command (§21.2 item 5).
    if method.params.iter().any(|p| {
        p.direction != ParamDirection::In || !holds_a_value(metadata.registry(), p.type_id)
    }) {
        return Err("HMI methods accept only input parameters".into());
    }
    if method.return_type != Some(trust_hir::TypeId::BOOL) {
        return Err(format!(
            "{}.{} must return BOOL, TRUE when the command is accepted",
            command.interface, command.method
        ));
    }
    let mut given = Vec::with_capacity(command.arguments.len());
    for (name, value) in &command.arguments {
        let parameter = method
            .params
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(name))
            .ok_or_else(|| format!("{} has no argument {name}", command.method))?;
        given.push((parameter, value));
    }
    let entered = given
        .iter()
        .filter(|(_, value)| matches!(value, Argument::Input { .. }))
        .count();
    if entered > 1 {
        return Err("One visual control supplies one entered value".into());
    }
    for (parameter, value) in given {
        if let Argument::Constant(value) = value {
            // The messages name the input as the method declares it, as the runtime's do.
            let converted = convert(metadata, parameter.type_id, &scalar(value))
                .map_err(|e| format!("{}: {e}", parameter.name))?;
            if let Some(capacity) = declared_capacity(metadata.registry(), parameter.type_id) {
                text_fits(capacity, &converted, &parameter.name)?;
            }
        }
    }
    Ok(())
}

/// Whether an input of type `id` holds its value in the call block of the method's tool entry
/// (specification 44 §5.7): not a function block or class instance, which a call passes as the
/// caller's own instance, nor an `ARRAY[*]`, whose bounds the caller supplies (IEC 61131-3
/// §6.5.3). An alias is its target's type.
fn holds_a_value(registry: &TypeRegistry, id: trust_hir::TypeId) -> bool {
    let mut current = id;
    for _ in 0..16 {
        match registry.get(current) {
            Some(Type::Alias { target, .. }) => current = *target,
            Some(Type::FunctionBlock { .. } | Type::Class { .. }) => return false,
            Some(Type::Array { dimensions, .. }) => {
                return !dimensions.iter().any(ArrayDimensionExt::is_wildcard);
            }
            _ => return true,
        }
    }
    true
}

/// The value a control sends with its method command, checked against the control: a selector's
/// or a mode selector's must be one of its options and becomes the option as listed, which an
/// enumeration input takes by name (`OutOfService` for `E_Mode#OutOfService`); a number must be
/// finite and within `low` and `high`, the control's limits.
pub(crate) fn entered_value(
    object: &HmiObject,
    value: &Json,
    low: Option<f64>,
    high: Option<f64>,
) -> Result<Json, String> {
    if matches!(object.kind.as_str(), "selector" | "mode-selector") {
        let (option, _) = super::plan::choice(object, value)?;
        return Ok(Json::String(option));
    }
    if let Some(number) = value.as_f64() {
        if !number.is_finite() {
            return Err(format!("{value} is not a finite number"));
        }
        if let Some(low) = low.filter(|low| number < *low) {
            return Err(format!("{number} is below the lowest allowed value {low}"));
        }
        if let Some(high) = high.filter(|high| number > *high) {
            return Err(format!(
                "{number} is above the highest allowed value {high}"
            ));
        }
    }
    Ok(value.clone())
}

/// A requested value as a value of a parameter's type.
fn convert(
    metadata: &RuntimeMetadata,
    type_id: trust_hir::TypeId,
    requested: &Json,
) -> Result<Value, String> {
    let default =
        crate::value::default_value_for_type_id(type_id, metadata.registry(), &metadata.profile())
            .map_err(|e| format!("{e:?}"))?;
    crate::hmi::write_value::value_for_target_in(metadata.registry(), &default, requested)
}

/// A fixed argument of a command as the value a control would send.
pub(super) fn scalar(value: &HmiScalar) -> Json {
    match value {
        HmiScalar::Bool(flag) => json!(flag),
        HmiScalar::Number(number) => json!(number),
        HmiScalar::Text(text) => json!(text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    const SOURCE: &str = r#"
TYPE E_Mode : (Auto, Manual, OutOfService); END_TYPE
INTERFACE IDevice
    METHOD SetMode : BOOL
    VAR_INPUT
        Value : E_Mode;
    END_VAR
    END_METHOD
    METHOD GetMode : E_Mode
    END_METHOD
END_INTERFACE
INTERFACE ISpeed EXTENDS IDevice
    METHOD SetSpeed : BOOL
    VAR_INPUT
        Value : LREAL;
    END_VAR
    END_METHOD
END_INTERFACE
FUNCTION_BLOCK Drive IMPLEMENTS ISpeed
VAR_OUTPUT
    Mode : E_Mode;
    Speed : LREAL;
END_VAR
METHOD PUBLIC SetMode : BOOL
VAR_INPUT
    Value : E_Mode;
END_VAR
    Mode := Value;
    SetMode := TRUE;
END_METHOD
METHOD PUBLIC GetMode : E_Mode
    GetMode := Mode;
END_METHOD
METHOD PUBLIC SetSpeed : BOOL
VAR_INPUT
    Value : LREAL;
END_VAR
    Speed := Value;
    SetSpeed := TRUE;
END_METHOD
END_FUNCTION_BLOCK
PROGRAM Main
VAR
    D1 : Drive;
END_VAR
END_PROGRAM
"#;

    fn metadata() -> RuntimeMetadata {
        crate::harness::CompileSession::from_source(SOURCE)
            .declarations()
            .expect("the program compiles")
            .metadata()
            .clone()
    }

    fn command(interface: &str, method: &str, value: Argument) -> MethodCommand {
        MethodCommand {
            interface: interface.into(),
            method: method.into(),
            instance: "Main.D1".into(),
            arguments: BTreeMap::from([("Value".into(), value)]),
        }
    }

    fn mode_selector(options: &[&str]) -> HmiObject {
        crate::hmi::page_files::parse_page(
            "hmi/pages/p.toml",
            &format!(
                "format = 1\ntitle = \"P\"\n[[object]]\nid = \"mode\"\ntype = \"mode-selector\"\noptions = [{}]\nat = [0, 0]\nsize = [200, 48]\n",
                options
                    .iter()
                    .map(|option| format!("\"{option}\""))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        )
        .expect("the page loads")
        .objects
        .remove(0)
    }

    #[test]
    fn a_plain_bool_method_of_an_implemented_interface_passes() {
        let metadata = metadata();
        let set_mode = command(
            "IDevice",
            "SetMode",
            Argument::Constant(HmiScalar::Text("OutOfService".into())),
        );
        assert_eq!(check(&metadata, "Drive", &set_mode), Ok(()));
        let speed = command("ISpeed", "SetSpeed", Argument::Input { input: true });
        assert_eq!(check(&metadata, "Drive", &speed), Ok(()));
        assert_eq!(
            check(
                &metadata,
                "Drive",
                &command("ISpeed", "SetMode", Argument::Input { input: true })
            ),
            Ok(()),
            "a method of the interface's base"
        );
    }

    #[test]
    fn a_method_that_returns_no_bool_or_is_not_declared_is_refused() {
        let metadata = metadata();
        let getter = MethodCommand {
            arguments: BTreeMap::new(),
            ..command("IDevice", "GetMode", Argument::Input { input: true })
        };
        assert!(check(&metadata, "Drive", &getter)
            .is_err_and(|reason| reason.contains("must return BOOL")));
        assert!(check(
            &metadata,
            "Drive",
            &command("IDevice", "Start", Argument::Input { input: true })
        )
        .is_err_and(|reason| reason.contains("has no method")));
        assert!(check(
            &metadata,
            "Main",
            &command("IDevice", "SetMode", Argument::Input { input: true })
        )
        .is_err_and(|reason| reason.contains("does not implement")));
        let wrong = command(
            "IDevice",
            "SetMode",
            Argument::Constant(HmiScalar::Text("Sideways".into())),
        );
        assert!(
            check(&metadata, "Drive", &wrong).is_err(),
            "not a value of E_Mode"
        );
    }

    #[test]
    fn an_input_the_command_leaves_out_is_no_error() {
        // IEC 61131-3 §6.6.1 and specification 39 §21.2 item 5: an input a call does not give
        // takes its initial value, the one the interface declares or else its type's, so the
        // authoring checks accept a command that names none of SetSpeed's inputs, as the running
        // runtime does. Catches the refusal "Required argument Value is missing" in `hmi check`,
        // a deployment or the editor for a command the runtime calls.
        let metadata = metadata();
        let speed = MethodCommand {
            arguments: BTreeMap::new(),
            ..command("ISpeed", "SetSpeed", Argument::Input { input: true })
        };
        assert_eq!(check(&metadata, "Drive", &speed), Ok(()));
    }

    #[test]
    fn a_mode_selector_sends_only_its_options_and_a_number_stays_within_the_limits() {
        let selector = mode_selector(&["Auto", "Manual"]);
        assert_eq!(
            entered_value(&selector, &json!("manual"), None, None),
            Ok(json!("Manual")),
            "the option as the control lists it"
        );
        assert!(entered_value(&selector, &json!("OutOfService"), None, None).is_err());
        let mut setpoint = selector.clone();
        setpoint.kind = "setpoint".into();
        assert_eq!(
            entered_value(&setpoint, &json!(40.0), Some(0.0), Some(80.0)),
            Ok(json!(40.0))
        );
        assert!(
            entered_value(&setpoint, &json!(90.0), Some(0.0), Some(80.0))
                .is_err_and(|reason| reason.contains("above"))
        );
        assert!(entered_value(&setpoint, &json!(-1.0), Some(0.0), None)
            .is_err_and(|reason| reason.contains("below")));
    }
}
