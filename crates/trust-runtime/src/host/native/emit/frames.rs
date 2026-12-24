//! The frame of a call (IEC §6.5.1, §6.5.2.1): the variables that a function, a method and the
//! `VAR_TEMP` of a program or a function block have for one call, each at its starting value, and those
//! of them that are declared at an address, which are the one variable there (specification 03 §5).

use smol_str::SmolStr;

use super::super::lower::{Lowerer, Place};
use super::super::types::{rust_field, Kind, Ty};
use super::super::NativeError;
use super::{return_type, signature};
use crate::program_model::{Param, VarDef};

/// Declares the `VAR_TEMP` of the program or the function block `owner`, each at its starting value at
/// each call (IEC §6.5.2.1), its instances' `FB_init` and `FB_exit` with it (specification 10 §4.8).
pub(super) fn declare_locals(
    lowerer: &mut Lowerer<'_, '_>,
    owner: &SmolStr,
    temps: &[VarDef],
) -> Result<(), NativeError> {
    let mut exits = Vec::new();
    for temp in temps {
        if temp.address.is_some() {
            located_local(lowerer, owner, temp)?;
            continue;
        }
        let ty = local_type(lowerer, &temp.name, temp.type_id)?;
        let variable = lowerer.declare(&temp.name, ty, temp.hidden);
        let place = Place {
            expr: variable,
            ty,
            is_ref: false,
            shares: false,
        };
        crate::native::frame_init::start(
            lowerer,
            &place,
            temp.type_id,
            temp.initializer.as_ref(),
            &temp.name,
        )?;
        start_instances(lowerer, &place, temp, &mut exits)?;
    }
    leave_instances(lowerer, exits);
    Ok(())
}

/// Names the global of the hidden name that holds the variable `local` of `owner`, its `VAR_STAT` or
/// one at an address, `local` in the body, and gives its place.
pub(super) fn bind_storage(
    lowerer: &mut Lowerer<'_, '_>,
    owner: &SmolStr,
    local: &SmolStr,
) -> Result<Place, NativeError> {
    let hidden = crate::program_model::static_storage_name(owner, local);
    let Some((retained, ty)) = lowerer
        .model
        .global(&hidden)
        .map(|global| (global.retained, global.ty))
    else {
        return Err(NativeError::Compile(format!(
            "the storage of {local} of {owner} is not laid out"
        )));
    };
    let place = Place {
        expr: format!(
            "{}.{}",
            if retained { "w.r" } else { "w.g" },
            rust_field(&hidden)
        ),
        ty,
        is_ref: false,
        shares: lowerer.model.global_shares(&hidden, ty),
    };
    lowerer.bind_static(local, place.expr.clone(), ty, place.shares);
    Ok(place)
}

/// Names the variable `local` of a call of `owner` that is declared at an address: the one variable
/// there, which the call finds as it lies. An initial value that its declaration gives is written there
/// first (specification 03 §5, "Symbolic Mapping with AT").
fn located_local(
    lowerer: &mut Lowerer<'_, '_>,
    owner: &SmolStr,
    local: &VarDef,
) -> Result<(), NativeError> {
    let place = bind_storage(lowerer, owner, &local.name)?;
    if local.initializer.is_some() {
        crate::native::frame_init::write(
            lowerer,
            &place,
            local.type_id,
            local.initializer.as_ref(),
            &local.name,
        )?;
    }
    Ok(())
}

/// Under the CODESYS profiles, the call of `FB_init(bInitRetains := FALSE, bInCopyCode := FALSE)`
/// of the instances of the frame variable `local` at `place`, right after its starting values, and
/// the `FB_exit(bInCopyCode := FALSE)` of them, which `exits` gathers for the body's exit
/// (specification 10 §4.8).
fn start_instances(
    lowerer: &mut Lowerer<'_, '_>,
    place: &Place,
    local: &VarDef,
    exits: &mut Vec<String>,
) -> Result<(), NativeError> {
    let (init, needs) = crate::native::fb_init::frame_calls(
        lowerer.model,
        &place.expr,
        place.ty,
        &local.init_args,
        local.initializer.as_ref(),
    )?;
    for need in needs {
        need.add_to(&mut lowerer.needs);
    }
    if !init.is_empty() {
        lowerer.note_own(&local.name);
        lowerer.line("{");
        lowerer.line("let (retains, copy) = (false, false);");
        for line in init {
            lowerer.line(&line);
        }
        lowerer.line("}");
    }
    let (exit, needs) =
        crate::native::fb_exit::frame_calls(lowerer.model, &place.expr, place.ty, local.no_exit)?;
    for need in needs {
        need.add_to(&mut lowerer.needs);
    }
    if !exit.is_empty() {
        lowerer.note_own(&local.name);
        exits.push(format!(
            "{{\n        let copy = false;\n        {}\n        }}",
            exit.join("\n        ")
        ));
    }
    Ok(())
}

/// Puts the frame's `FB_exit` calls `exits`, in the reverse of the frame's order, before what a
/// `RETURN` and the end of the body do.
fn leave_instances(lowerer: &mut Lowerer<'_, '_>, mut exits: Vec<String>) {
    if exits.is_empty() {
        return;
    }
    exits.reverse();
    lowerer.exit = format!("{}\n        {}", exits.join("\n        "), lowerer.exit);
}

/// The type of the frame variable `name`: never one that holds an instance with a class id, which
/// a dynamic call reaches only where it lies in an area (specification 44 §6.4, §7.3), nor one that
/// holds a variable at an address, which lasts longer than the call (specification 03 §5).
fn local_type(
    lowerer: &mut Lowerer<'_, '_>,
    name: &SmolStr,
    type_id: trust_hir::TypeId,
) -> Result<Ty, NativeError> {
    let ty = lowerer.model.ty(type_id)?;
    if lowerer.model.types.holds_class(ty) {
        return Err(NativeError::unsupported(format!(
            "the frame variable {name}, an instance of a class with inheritance or interfaces"
        )));
    }
    if lowerer.model.types.holds_address(ty) {
        return Err(NativeError::Compile(format!(
            "{name} lasts no longer than the call and holds a variable at an address (AT): declare \
             it in VAR_STAT, in a program, a function block or a class, or as a global"
        )));
    }
    Ok(ty)
}

/// Declares a function's or a method's frame: its return variable first, its inputs copied from the call's arguments, its in-outs and outputs as the caller's
/// variables, its locals; the result, the outputs and the locals start at their starting values
/// (IEC §6.5.1, §6.5.2.1). `owner` is the name that the storage of its variables at an address has it
/// by. Returns the Rust parameters after `w` (or `me`) and the Rust return type, and sets the body's
/// exit.
pub(super) fn frame(
    lowerer: &mut Lowerer<'_, '_>,
    owner: &SmolStr,
    name: &SmolStr,
    ret: Option<trust_hir::TypeId>,
    params: &[Param],
    locals: &[VarDef],
) -> Result<(String, String), NativeError> {
    let signature = signature(lowerer.model, ret, params)?;
    if let (Some(ret_id), Some(ret)) = (ret, return_type(lowerer.model, ret)?) {
        let info = lowerer.info(ret).clone();
        let own = SmolStr::new(name.rsplit('.').next().unwrap_or(name));
        let variable = lowerer.declare(&own, ret, false);
        let place = Place {
            expr: variable.clone(),
            ty: ret,
            is_ref: false,
            shares: false,
        };
        // A reference to an instance starts as `NULL`, as the declaration leaves it.
        if !matches!(info.kind, Kind::Ref { .. }) {
            crate::native::frame_init::start(lowerer, &place, ret_id, None, &own)?;
        }
        lowerer.result = Some(place.clone());
        if crate::native::lower::is_scalar(&info.kind) {
            let value = lowerer.load(&place);
            lowerer.exit = format!("return Ok({value});");
        } else {
            let copy = lowerer.whole_copy(ret, "out", &format!("&{variable}"));
            lowerer.exit = format!("{copy}\n        return Ok(());");
        }
    }
    for param in params {
        let ty = lowerer.model.ty(param.type_id)?;
        let info = lowerer.info(ty).clone();
        // `EN` reads TRUE in the body, which runs only when the call is enabled (specification 10
        // §7.5).
        if param.name.eq_ignore_ascii_case("EN") {
            let local = lowerer.declare(&param.name, ty, param.hidden);
            lowerer.line(&format!("{local}.set(1);"));
            continue;
        }
        let argument = crate::native::lower::parameter(&param.name);
        // An open array names the caller's array through its view, whatever the direction: an
        // input reads it, and an output or an in-out writes it in place (specification 03 §6).
        if matches!(info.kind, Kind::Open { .. }) {
            lowerer.declare_reference(&param.name, ty, &argument);
            if param.direction == trust_hir::symbols::ParamDirection::In {
                lowerer.read_only.push(param.name.clone());
            }
            continue;
        }
        if param.direction != trust_hir::symbols::ParamDirection::In {
            // An in-out is the caller's variable itself (IEC §6.6.1.2.2); an output is the
            // caller's place for it, which the caller copies to the output's variable after the
            // call, and which starts at the output's starting value; one that something refers to
            // is a variable of the frame, copied there as the body returns.
            let output = param.direction == trust_hir::symbols::ParamDirection::Out;
            if param.default.is_some() && !output {
                return Err(NativeError::unsupported(format!(
                    "the initial value of in-out {} of {name}",
                    param.name
                )));
            }
            // A string in-out is the caller's string seen through the capacity it declares
            // (docs/IEC_DEVIATIONS.md DEV-035; specification 44 §7.3), a view named `sv_…`.
            if let (false, Kind::Str(capacity) | Kind::WStr(capacity)) = (output, &info.kind) {
                let within = if matches!(info.kind, Kind::WStr(_)) {
                    "within_wide"
                } else {
                    "within"
                };
                let view = format!("sv_{argument}");
                lowerer.line(&format!("let {view} = {within}({argument}, {capacity});"));
                lowerer.declare_reference(&param.name, ty, &view);
                continue;
            }
            if !output {
                lowerer.declare_reference(&param.name, ty, &argument);
                continue;
            }
            let (variable, is_ref) =
                lowerer.declare_output(&param.name, ty, param.hidden, &argument);
            if !is_ref {
                lowerer.exit = format!(
                    "Plain::copy_cells({argument}, &{variable});\n        {}",
                    lowerer.exit
                );
            }
            if param.name.eq_ignore_ascii_case("ENO") {
                // `ENO` starts TRUE, and the body may set it FALSE (specification 10 §7.5).
                lowerer.line(&format!("{variable}.set(1);"));
                continue;
            }
            let place = Place {
                expr: variable,
                ty,
                is_ref,
                shares: false,
            };
            crate::native::frame_init::start(
                lowerer,
                &place,
                param.type_id,
                param.default.as_ref(),
                &param.name,
            )?;
            continue;
        }
        // A function block instance given as an input is the caller's instance (§6.4).
        if info.kind.is_instance() {
            lowerer.declare_reference(&param.name, ty, &argument);
            continue;
        }
        let local = lowerer.declare(&param.name, ty, param.hidden);
        if crate::native::lower::is_scalar(&info.kind) {
            let elem = info.scalar().map_or("u8", |elem| elem.rust());
            let stored = if elem == "bool" {
                format!("u8::from({argument})")
            } else {
                argument.clone()
            };
            lowerer.line(&format!("{local}.set({stored});"));
        } else {
            let copy = lowerer.whole_copy(ty, &format!("&{local}"), &argument);
            lowerer.line(&copy);
        }
    }
    let mut exits = Vec::new();
    for local in locals {
        // A `VAR_EXTERNAL` names the global itself (IEC §6.5.2.2), which the frame does not hold.
        if local.external {
            continue;
        }
        if local.address.is_some() {
            located_local(lowerer, owner, local)?;
            continue;
        }
        let ty = local_type(lowerer, &local.name, local.type_id)?;
        let variable = lowerer.declare(&local.name, ty, local.hidden);
        let place = Place {
            expr: variable,
            ty,
            is_ref: false,
            shares: false,
        };
        crate::native::frame_init::start(
            lowerer,
            &place,
            local.type_id,
            local.initializer.as_ref(),
            &local.name,
        )?;
        start_instances(lowerer, &place, local, &mut exits)?;
    }
    leave_instances(lowerer, exits);
    Ok((signature.parameters, signature.returns))
}
