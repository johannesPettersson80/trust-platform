//! The bodies of the generated crate (specification 44 §6.4 to §6.6): each program, function block,
//! method and function lowered into one Rust function, with its frame in a debug image (§13.2).

use std::collections::BTreeSet;

use smol_str::SmolStr;
use trust_syntax::syntax::SyntaxKind as K;

use super::super::classes::Owner;
use super::super::front::{Front, StatementIds};
use super::super::lower::{Frame, Lowerer, Need};
use super::super::model::{AreaLayout, Model};
use super::super::recursion::Recursion;
use super::super::types::{mangle, Kind, Ty};
use super::super::NativeError;
use super::frames::{bind_storage, declare_locals, frame};
use super::{method_function, structure, PouFrame, PouInstance, Work};
use crate::program_model::{method_static_storage_owner, FunctionDef, MethodDef};

/// What the lowering of every body takes besides its POU: the sources, the statement ids, whether
/// the image is a debug image with statement hooks, the recursive calls, the POU's id and those of
/// its own variables that something is known to refer to, none before its first lowering.
pub(super) struct BodyContext<'c> {
    pub(super) front: &'c Front,
    pub(super) ids: &'c StatementIds,
    pub(super) hooks: bool,
    pub(super) recursion: &'c Recursion,
    pub(super) pou: u16,
    pub(super) referred: BTreeSet<SmolStr>,
}

impl BodyContext<'_> {
    /// A lowerer of the body of the generated function `name`, in `file`, in `frame`.
    fn lowerer<'m, 'a>(
        &'m self,
        model: &'m mut Model<'a>,
        file: usize,
        frame: Frame,
        name: &str,
    ) -> Lowerer<'m, 'a> {
        model.function_files.insert(name.to_string(), file);
        let mut lowerer = Lowerer::new(
            model,
            &self.front.sources[file],
            file,
            self.ids,
            frame,
            self.hooks,
        );
        lowerer.pou = self.pou;
        lowerer.recursive = self.recursion.callees_of(name);
        lowerer.referred.clone_from(&self.referred);
        lowerer
    }
}

/// The body `item`, generated; its calls that the context's `recursion` names take one from the
/// call depth.
///
/// Which of the body's own variables something refers to is known once it is lowered: a body with
/// any is lowered again, with them in its frame's structure (specification 44 §7.3).
pub(super) fn body<'a>(
    mut context: BodyContext<'_>,
    model: &mut Model<'a>,
    item: &Work<'a>,
) -> Result<GeneratedBody, NativeError> {
    let refused = model.refused.len();
    loop {
        let body = lowered(&context, model, item)?;
        // A refused construct ends the build, and lowering its body again would name it twice.
        if model.refused.len() > refused || body.refers.is_subset(&context.referred) {
            return Ok(body);
        }
        context.referred.extend(body.refers);
    }
}

/// The body `item`, lowered once.
fn lowered<'a>(
    context: &BodyContext<'_>,
    model: &mut Model<'a>,
    item: &Work<'a>,
) -> Result<GeneratedBody, NativeError> {
    match item {
        Work::Program(index) => program_body(context, model, *index),
        Work::FunctionBlock(ty) => block_body(context, model, *ty),
        Work::Method(owner, method, ty) => method_pou_body(context, model, *owner, method, *ty),
        Work::ProgramMethod(index, method) => program_method_body(context, model, *index, method),
        Work::Function(def) => function_body(context, model, def),
    }
}

/// The body of the program type `index`.
fn program_body(
    context: &BodyContext<'_>,
    model: &mut Model<'_>,
    index: usize,
) -> Result<GeneratedBody, NativeError> {
    let (def, rust, rust_retain, name) = {
        let program = &model.program_types[index];
        (
            program.def,
            program.rust.clone(),
            program.rust_retain.clone(),
            program.body.clone(),
        )
    };
    let signature = format!(
        "pub fn {name}(cx: &mut Cx, w: &World<'_>, me: &{rust}, mr: &{rust_retain}) -> R<()> {{\n",
    );
    let Some((file, node)) = find_pou(context.front, K::Program, &def.name, None) else {
        return Err(NativeError::Compile(format!(
            "program {} has no body",
            def.name
        )));
    };
    let mut lowerer = context.lowerer(model, file, Frame::Program(index), &name);
    declare_locals(&mut lowerer, &def.name, &def.temps)?;
    edge_inputs(&mut lowerer, &def.name, |model, input| {
        let (member, retained) = model.program_types[index].member(input)?;
        let owner = if retained { "mr" } else { "me" };
        Some(format!("{owner}.{}", member.field()))
    })?;
    // A Rust program's body is its Rust item, which the glue calls (specification 48 RU-35); its
    // declaration holds no statements. The glue stays a function of its own, so that the code of
    // the item inlined into it carries the POU's name (RU-45).
    let rust = trust_hir::rust_pous::is_rust_pou(&node);
    if rust {
        let link = rust_link(context, &def.name)?;
        super::rust_glue::program(&mut lowerer, index, &link, &context.front.rust_structures)?;
    }
    let signature = if rust {
        format!("#[inline(never)]\n{signature}")
    } else {
        signature
    };
    if let Some(list) = body_of(&node) {
        lowerer.body(&list)?;
    }
    // The end of the body does what a `RETURN` does: its `VAR_TEMP` instances leave first.
    let exit = lowerer.exit.clone();
    lowerer.line(&exit);
    let of = PouOf {
        name: def.name.to_string(),
        instance: Some(PouInstance::Program(index)),
        returns: "()".into(),
    };
    Ok(finished(lowerer, &signature, name, of))
}

/// The body of the function block type `ty`.
fn block_body(
    context: &BodyContext<'_>,
    model: &mut Model<'_>,
    ty: Ty,
) -> Result<GeneratedBody, NativeError> {
    let info = model.types.info(ty).clone();
    let Kind::Fb { def, .. } = &info.kind else {
        return Err(NativeError::Compile(
            "a function block without its definition".into(),
        ));
    };
    let Some(Owner::Fb(def)) = model.types.owner(def) else {
        return Err(NativeError::Compile(format!(
            "function block {def} is not declared"
        )));
    };
    let signature = format!(
        "pub fn fb_{}(cx: &mut Cx, w: &World<'_>, me: &{}) -> R<()> {{\n",
        mangle(&def.name),
        info.rust
    );
    let Some((file, node)) = find_pou(context.front, K::FunctionBlock, &def.name, None) else {
        return Err(NativeError::Compile(format!(
            "function block {} has no body",
            def.name
        )));
    };
    let name = format!("fb_{}", mangle(&def.name));
    let mut lowerer = context.lowerer(model, file, Frame::FunctionBlock(ty), &name);
    declare_locals(&mut lowerer, &def.name, &def.temps)?;
    edge_inputs(&mut lowerer, &def.name, |model, input| {
        model
            .types
            .info(ty)
            .members()
            .iter()
            .find(|member| member.via.is_empty() && member.name.eq_ignore_ascii_case(input))
            .map(|member| format!("me.{}", member.field()))
    })?;
    // A Rust function block's body is its Rust item, which the glue calls (specification 48 RU-28);
    // its declaration holds no statements. The glue stays a function of its own, so that the code
    // of the item inlined into it carries the POU's name (RU-45).
    let rust = trust_hir::rust_pous::is_rust_pou(&node);
    if rust {
        let link = rust_link(context, &def.name)?;
        super::rust_glue::block(&mut lowerer, ty, &link, &context.front.rust_structures)?;
    }
    let signature = if rust {
        format!("#[inline(never)]\n{signature}")
    } else {
        signature
    };
    // Its statements may stand before and after its methods and actions, each run of them a
    // statement list of its own, run in source order (specification 04 §8).
    for list in node.children().filter(|child| child.kind() == K::StmtList) {
        lowerer.body(&list)?;
    }
    // The end of the body does what a `RETURN` does: its `VAR_TEMP` instances leave first.
    let exit = lowerer.exit.clone();
    lowerer.line(&exit);
    let of = PouOf {
        name: def.name.to_string(),
        instance: Some(PouInstance::Block(ty)),
        returns: "()".into(),
    };
    Ok(finished(lowerer, &signature, name, of))
}

/// The body of `method` of `owner`, whose instance type is `ty`.
fn method_pou_body(
    context: &BodyContext<'_>,
    model: &mut Model<'_>,
    owner: Owner<'_>,
    method: &MethodDef,
    ty: Ty,
) -> Result<GeneratedBody, NativeError> {
    let info = model.types.info(ty).clone();
    let Some((file, list)) = method_body(context.front, owner.name(), method) else {
        return Err(NativeError::Compile(format!(
            "method {}.{} has no body",
            owner.name(),
            method.name
        )));
    };
    let name = method_function(owner, method);
    let mut lowerer = context.lowerer(model, file, Frame::Method(ty), &name);
    let (parameters, returns) = frame(
        &mut lowerer,
        &method_static_storage_owner(owner.name(), &method.name),
        &method.name,
        method.return_type,
        &method.params,
        &method.locals,
    )?;
    // Its `VAR_STAT` variables are members of the instance (specification 01 §3).
    for local in &method.static_locals {
        let hidden =
            crate::native::types::method_static_name(owner.name(), &method.name, &local.name);
        let Some(member) = lowerer
            .info(ty)
            .members()
            .iter()
            .find(|member| member.via.is_empty() && member.name == hidden)
            .cloned()
        else {
            return Err(NativeError::Compile(format!(
                "VAR_STAT {} of {}.{} is not laid out",
                local.name,
                owner.name(),
                method.name
            )));
        };
        let shares = lowerer.model.types.member_shares(&member);
        lowerer.bind_static(
            &local.name,
            format!("me.{}", member.field()),
            member.ty,
            shares,
        );
    }
    // A Rust function block's method is its Rust method, which the glue calls (specification 48
    // RU-32): its declaration holds no statements, and its function stays one of its own, so that
    // the code of the method inlined into it carries the method's name (RU-45).
    let rust = context
        .front
        .rust
        .get(&owner.name().to_ascii_uppercase())
        .and_then(|link| {
            link.methods
                .iter()
                .find(|linked| linked.name.eq_ignore_ascii_case(&method.name))
                .map(|linked| (link.clone(), linked.clone()))
        });
    if let Some((link, linked)) = &rust {
        super::rust_glue::method(
            &mut lowerer,
            ty,
            &method.params,
            (link, linked),
            &context.front.rust_structures,
        )?;
    } else if let Some(list) = list {
        lowerer.body(&list)?;
    }
    let exit = lowerer.exit.clone();
    lowerer.line(&exit);
    let inline = if rust.is_some() {
        "#[inline(never)]\n"
    } else {
        ""
    };
    let signature = format!(
        "{inline}pub fn {name}(cx: &mut Cx, w: &World<'_>, me: &{}{parameters}) -> R<{returns}> {{\n",
        info.rust
    );
    let of = PouOf {
        name: format!("{}.{}", owner.name(), method.name),
        instance: Some(PouInstance::Block(ty)),
        returns,
    };
    Ok(finished(lowerer, &signature, name, of))
}

/// The body of `method`, a method or a textual action of the program type `index`: a function on
/// the variables of the program instance it is called on, `me` and `mr` as the program's body has
/// them (specification 04 §4, §8).
fn program_method_body(
    context: &BodyContext<'_>,
    model: &mut Model<'_>,
    index: usize,
    method: &MethodDef,
) -> Result<GeneratedBody, NativeError> {
    let (def, rust, rust_retain, name) = {
        let program = &model.program_types[index];
        (
            program.def,
            program.rust.clone(),
            program.rust_retain.clone(),
            program.method_function(method),
        )
    };
    let Some((file, list)) = method_body(context.front, &def.name, method) else {
        return Err(NativeError::Compile(format!(
            "method {}.{} has no body",
            def.name, method.name
        )));
    };
    let mut lowerer = context.lowerer(model, file, Frame::Program(index), &name);
    let (parameters, returns) = frame(
        &mut lowerer,
        &method_static_storage_owner(&def.name, &method.name),
        &method.name,
        method.return_type,
        &method.params,
        &method.locals,
    )?;
    // Its `VAR_STAT` variables are members of the program instance (specification 01 §3).
    for local in &method.static_locals {
        let hidden = crate::native::types::method_static_name(&def.name, &method.name, &local.name);
        let Some((member, retained)) = lowerer.model.program_types[index]
            .member(&hidden)
            .map(|(member, retained)| (member.clone(), retained))
        else {
            return Err(NativeError::Compile(format!(
                "VAR_STAT {} of {}.{} is not laid out",
                local.name, def.name, method.name
            )));
        };
        let owner = if retained { "mr" } else { "me" };
        let shares = lowerer.model.program_shares(index, &member);
        lowerer.bind_static(
            &local.name,
            format!("{owner}.{}", member.field()),
            member.ty,
            shares,
        );
    }
    if let Some(list) = list {
        lowerer.body(&list)?;
    }
    let exit = lowerer.exit.clone();
    lowerer.line(&exit);
    let signature = format!(
        "pub fn {name}(cx: &mut Cx, w: &World<'_>, me: &{rust}, mr: &{rust_retain}{parameters}) -> R<{returns}> {{\n",
    );
    let of = PouOf {
        name: format!("{}.{}", def.name, method.name),
        instance: Some(PouInstance::Program(index)),
        returns,
    };
    Ok(finished(lowerer, &signature, name, of))
}

/// The body of the function `def`.
fn function_body(
    context: &BodyContext<'_>,
    model: &mut Model<'_>,
    def: &FunctionDef,
) -> Result<GeneratedBody, NativeError> {
    let Some((file, node)) = find_pou(context.front, K::Function, &def.name, None) else {
        return Err(NativeError::Compile(format!(
            "function {} has no body",
            def.name
        )));
    };
    let name = format!("f_{}", mangle(&def.name));
    let mut lowerer = context.lowerer(model, file, Frame::Function, &name);
    let (parameters, returns) = frame(
        &mut lowerer,
        &def.name,
        &def.name,
        Some(def.return_type),
        &def.params,
        &def.locals,
    )?;
    // Its `VAR_STAT` variables are globals of hidden names (specification 01 §3).
    for local in &def.static_locals {
        bind_storage(&mut lowerer, &def.name, &local.name)?;
    }
    // A Rust function's body is the call of its Rust item (specification 48 RU-28), a function of
    // its own that carries the POU's name (RU-45).
    let rust = trust_hir::rust_pous::is_rust_pou(&node);
    if rust {
        let link = rust_link(context, &def.name)?;
        super::rust_glue::function(
            &mut lowerer,
            &def.params,
            &link,
            &context.front.rust_structures,
        )?;
    }
    if let Some(list) = body_of(&node) {
        lowerer.body(&list)?;
    }
    let exit = lowerer.exit.clone();
    lowerer.line(&exit);
    let inline = if rust { "#[inline(never)]\n" } else { "" };
    let signature = format!(
        "{inline}pub fn {name}(cx: &mut Cx, w: &World<'_>{parameters}) -> R<{returns}> {{\n"
    );
    let of = PouOf {
        name: def.name.to_string(),
        instance: None,
        returns,
    };
    Ok(finished(lowerer, &signature, name, of))
}

/// How the generated code calls the Rust POU `name` (specification 48 RU-28).
fn rust_link(
    context: &BodyContext<'_>,
    name: &str,
) -> Result<super::super::rust_pous::RustLink, NativeError> {
    context
        .front
        .rust
        .get(&name.to_ascii_uppercase())
        .cloned()
        .ok_or_else(|| NativeError::Compile(format!("the Rust POU {name} has no Rust item")))
}

/// The source file of a POU, the file whose syntax tree holds its body, and the POU's node. A POU
/// without `owner` is found by its qualified name, and a member (a method, an action or a property)
/// by its own name in the POU whose qualified name `owner` is: POUs of one name in different
/// namespaces are each their own (specification 44 §6.4).
pub(in crate::native) fn find_pou(
    front: &Front,
    kind: trust_syntax::syntax::SyntaxKind,
    name: &str,
    owner: Option<&str>,
) -> Option<(usize, trust_syntax::syntax::SyntaxNode)> {
    let qualified_as = |node: &trust_syntax::syntax::SyntaxNode, name: &str| {
        crate::harness::qualified_pou_name(node)
            .is_ok_and(|qualified| qualified.eq_ignore_ascii_case(name))
    };
    for (index, source) in front.sources.iter().enumerate() {
        for node in source.root.descendants().filter(|node| node.kind() == kind) {
            let found = match owner {
                None => qualified_as(&node, name),
                Some(owner) => {
                    let own_name = node
                        .children()
                        .find(|child| child.kind() == K::Name)
                        .is_some_and(|found| {
                            crate::native::lower::ident_of(&found).eq_ignore_ascii_case(name)
                        });
                    own_name
                        && node
                            .ancestors()
                            .skip(1)
                            .find(|ancestor| {
                                matches!(ancestor.kind(), K::FunctionBlock | K::Class | K::Program)
                            })
                            .is_some_and(|parent| qualified_as(&parent, owner))
                }
            };
            if found {
                return Some((index, node));
            }
        }
    }
    None
}

/// The statement list of a POU's body.
fn body_of(node: &trust_syntax::syntax::SyntaxNode) -> Option<trust_syntax::syntax::SyntaxNode> {
    node.children()
        .find(|child| child.kind() == trust_syntax::syntax::SyntaxKind::StmtList)
}

/// The file and the statement list of `method` of the POU `owner`: a method's body, a textual
/// action's (specification 04 §8), or a property's `GET` or `SET`, which the declarations hold as a
/// method named like the property and one named `__set_<property>`.
pub(in crate::native) fn method_body(
    front: &Front,
    owner: &str,
    method: &MethodDef,
) -> Option<(usize, Option<trust_syntax::syntax::SyntaxNode>)> {
    let accessor = |kind: K, name: &str| {
        let (file, node) = find_pou(front, K::Property, name, Some(owner))?;
        let accessor = node.children().find(|child| child.kind() == kind)?;
        Some((file, body_of(&accessor)))
    };
    if let Some(property) = method.name.strip_prefix("__set_") {
        return accessor(K::PropertySet, property);
    }
    if let Some((file, node)) = find_pou(front, K::Method, &method.name, Some(owner))
        .or_else(|| find_pou(front, K::Action, &method.name, Some(owner)))
    {
        return Some((file, body_of(&node)));
    }
    accessor(K::PropertyGet, &method.name)
}

/// One body as [`body`] generates it.
pub(super) struct GeneratedBody {
    /// The name of its function.
    pub(super) name: String,
    /// Its function's Rust.
    pub(super) text: String,
    /// Its statements.
    pub(super) statements: Vec<u32>,
    /// The POUs it needs.
    pub(super) needs: Vec<Need>,
    /// The generated functions it calls.
    pub(super) called: BTreeSet<String>,
    /// The definition of its frame's structure; empty when it has none.
    pub(super) structure: String,
    /// Its POU's frame, in a debug image.
    pub(super) frame: Option<PouFrame>,
    /// Its own variables that something refers to.
    refers: BTreeSet<SmolStr>,
}

/// Runs the trigger of each edge-qualified input of `owner` on the level the input holds as the
/// body starts, and names the trigger's `Q` by the input's name for the rest of the body, so the
/// body reads the pulse and the variable keeps the level (IEC §6.5.2.2). `place` gives the Rust
/// place of a variable of the body's instance by its name.
fn edge_inputs(
    lowerer: &mut Lowerer<'_, '_>,
    owner: &str,
    place: impl Fn(&Model<'_>, &str) -> Option<String>,
) -> Result<(), NativeError> {
    let bool_ty = lowerer.model.types.elem(crate::native::types::Elem::Bool);
    for edge in lowerer.model.types.defs.edge_inputs(owner) {
        let trigger_name = crate::native::types::edge_trigger_name(&edge.name);
        let (Some(input), Some(trigger)) = (
            place(lowerer.model, &edge.name),
            place(lowerer.model, &trigger_name),
        ) else {
            return Err(NativeError::Compile(format!(
                "the edge-qualified input {} of {owner} is not laid out",
                edge.name
            )));
        };
        let function = match edge.qualifier {
            trust_hir::symbols::EdgeQualifier::Rising => "lib::r_trig",
            trust_hir::symbols::EdgeQualifier::Falling => "lib::f_trig",
        };
        lowerer.line(&format!("{trigger}.CLK.set({input}.get());"));
        lowerer.line(&format!("{function}(&{trigger});"));
        lowerer.bind_static(&edge.name, format!("{trigger}.Q"), bool_ty, false);
    }
    Ok(())
}

/// What the frame of a body names: the POU's declared name, the instance it runs on and its
/// function's result type.
struct PouOf {
    name: String,
    instance: Option<PouInstance>,
    returns: String,
}

/// The body `lowerer` wrote, under `signature`, as the function `name`. A body that makes a
/// recursive call is never inlined, so that no cycle collapses into a call of a function to itself,
/// which the link keeps no relocation for (specification 44 §6.4, §8.5).
///
/// The body runs as a call that the interface crate links into `cx.frame` until it returns, with a
/// fault too: in a debug image, whose frame variables lie in one structure at the offsets their
/// symbols name (§5.7, §13.2), and in either image when something refers to the frame's variables,
/// which then take their numbers (§7.3). Any other body of a release image is its function's own.
fn finished(lowerer: Lowerer<'_, '_>, signature: &str, name: String, of: PouOf) -> GeneratedBody {
    let needs = lowerer.needs.clone();
    let called = lowerer.called.clone();
    let refers = lowerer.refers.clone();
    let attribute = if lowerer.recursive.is_empty() {
        ""
    } else {
        "#[inline(never)]\n"
    };
    let (pou, hooks) = (lowerer.pou, lowerer.hooks);
    let layout = AreaLayout::new(
        lowerer
            .frame_vars
            .iter()
            .map(|var| {
                let info = lowerer.model.types.info(var.ty);
                (var.name.clone(), info.rust.clone(), info.size, info.align)
            })
            .collect(),
    );
    let (body, statements, vars) = lowerer.finish();
    let mut definition = String::new();
    let mut text = String::new();
    if !vars.is_empty() {
        let structure_name = format!("Fr{pou}");
        let fields: Vec<(String, String, u32)> = vars
            .iter()
            .zip(&layout.fields)
            .map(|(var, field)| (var.field.clone(), field.rust.clone(), field.offset))
            .collect();
        structure(
            &mut definition,
            &structure_name,
            &fields,
            layout.size,
            false,
        );
        // The body's closure takes one pointer to the structure, not one to each variable.
        text = format!(
            "    let own: {structure_name} = <{structure_name} as Plain>::ZEROED;\n    \
             let fr = &own;\n"
        );
    }
    let instance = if of.instance.is_some() {
        "(me as *const _ as *const u8)"
    } else {
        "core::ptr::null()"
    };
    let run = if !refers.is_empty() {
        Some(("call_with_own", "fr"))
    } else if !hooks {
        None
    } else if vars.is_empty() {
        Some(("call", "core::ptr::null()"))
    } else {
        Some(("call", "(fr as *const _ as *const u8)"))
    };
    match run {
        Some((run, locals)) => text.push_str(&format!(
            "    abi::module::{run}(cx, {pou}, {instance}, {locals}, |cx| -> R<{returns}> {{\n\
             {body}    }})\n",
            returns = of.returns
        )),
        None => text.push_str(&body),
    }
    let frame = hooks.then(|| PouFrame {
        id: pou,
        name: of.name,
        instance: of.instance,
        vars: vars
            .into_iter()
            .zip(layout.fields.iter().map(|field| field.offset))
            .collect(),
        size: layout.size,
    });
    GeneratedBody {
        name,
        text: format!("{attribute}{signature}{text}}}\n\n"),
        statements,
        needs,
        called,
        structure: definition,
        frame,
        refers,
    }
}
