//! The bindings of the Structured Text function blocks a Rust POU holds or names through a reference
//! (specification 48 RU-38, RU-39): each block's inputs and outputs, its call, which gives the
//! instance the inputs, runs its body on its own variables where they lie and takes its outputs, its
//! `PUBLIC` methods, and the binding of the instance a reference names.

use std::collections::BTreeSet;

use smol_str::SmolStr;
use trust_hir::types::TypeRegistry;
use trust_hir::{Type, TypeId};

use super::super::classes::Owner;
use super::super::dispatch::{body_function, virtual_function};
use super::super::front::Front;
use super::super::lower::Need;
use super::super::model::Model;
use super::super::rust_pous::StructuredTextUse;
use super::super::types::{mangle, Kind, Ty, Types};
use super::super::NativeError;
use super::rust_shared;
use super::st_bindings::{
    field_name, load, parameters, returned, rust_type, store, Parameters, Returned, Scope,
};
use trust_runtime_core::native::image::{SYMBOL_INPUT, SYMBOL_IN_OUT, SYMBOL_OUTPUT};

/// A `PUBLIC` method of a held block (RU-39): the block that declares it, its name, and the path
/// from the instance to that block's part, `.__BASE` once for each level the held block inherits
/// it by.
#[derive(Clone, Debug)]
pub(super) struct HeldMethod {
    pub(super) declaring: SmolStr,
    pub(super) method: SmolStr,
    pub(super) path: String,
}

/// A held block's input or output as its binding holds it (RU-39).
pub(super) struct HeldMember {
    /// Its name in the binding.
    pub(super) field: String,
    /// Its field in the instance's cells.
    pub(super) cells: String,
    /// Its Rust type, RU-25's for its elementary type.
    rust: String,
    /// Its type.
    pub(super) ty: Ty,
    /// Whether its address overlaps another variable's (specification 44 §7.7).
    shares: bool,
}

/// Whether the block with the inputs `inputs` has one whose address overlaps another variable's.
/// Its binding then remembers in `__given` the inputs as the block last had them, so that only
/// those that the Rust POU changed since go to the instance ([`rust_shared`]).
fn remembers(inputs: &[HeldMember]) -> bool {
    inputs.iter().any(|input| input.shares)
}

/// The type of the instances of `owner`, a Structured Text block or class that the project's crate
/// names: the program's, or the one a field of a Rust function block holds, laid out here when no
/// program has an instance of that block, since the crate is compiled as a whole (RU-38). `None` when no
/// field holds one.
///
/// # Errors
///
/// [`NativeError`] for a type the generator does not compile.
pub(super) fn held_type<'a>(
    front: &Front,
    model: &mut Model<'a>,
    owner: Owner<'a>,
) -> Result<Option<Ty>, NativeError> {
    if let Some(ty) = model.types.by_rust(&owner.rust()) {
        return Ok(Some(ty));
    }
    let held = front.rust.keys().any(|rust| {
        let fields = model.types.owner(rust).map_or(&[][..], Owner::vars);
        fields
            .iter()
            .any(|field| is_instance(model.types.registry(), field.type_id, owner.name()))
    });
    if !held {
        return Ok(None);
    }
    model.types.class_like(owner).map(Some)
}

/// Whether a variable of the type `id` is an instance of the function block or the class `name`, or an
/// array of them.
fn is_instance(registry: &TypeRegistry, id: TypeId, name: &str) -> bool {
    match registry.get(id) {
        Some(Type::FunctionBlock { name: own } | Type::Class { name: own }) => {
            own.eq_ignore_ascii_case(name)
        }
        Some(Type::Array { element: ty, .. } | Type::Alias { target: ty, .. }) => {
            is_instance(registry, *ty, name)
        }
        _ => false,
    }
}

/// The generated function a binding's `call` runs on an instance of the block `owner`, of type `ty`,
/// with the need that generates it: its body, `fb_X`, which every laid-out block has; or, when a
/// block derived from it has a body of its own, the body dispatcher `b_X`, since a reference to the
/// block may name an instance of the derived one (IEC §6.6.8.3, §6.6.8.4; specification 44 §6.4).
pub(super) fn body_call(model: &Model<'_>, owner: Owner<'_>, ty: Ty) -> (String, Option<Need>) {
    if model.types.defs.extended_below(owner) {
        (body_function(model, ty), Some(Need::Body(ty)))
    } else {
        (format!("fb_{}", mangle(owner.name())), None)
    }
}

/// The generated function a binding's method `held` runs on an instance of the block `owner`, of
/// type `ty`, the receiver it passes and the need that generates it: the method its declaring block
/// has, `m_D__M`, on that block's part of the instance; or, when a block derived from `owner`
/// overrides it, the dispatcher `v_X__M` on the instance, since a reference to the block may name
/// an instance of the derived one (IEC §6.6.8.5; specification 44 §6.4).
pub(super) fn method_call(
    model: &Model<'_>,
    owner: Owner<'_>,
    ty: Ty,
    held: &HeldMethod,
) -> (String, String, Need) {
    if model.types.defs.overridden_below(owner, &held.method) {
        return (
            virtual_function(model, ty, &held.method),
            ", me".to_string(),
            Need::Virtual(ty, held.method.clone()),
        );
    }
    let receiver = if held.path.is_empty() {
        ", me".to_string()
    } else {
        format!(", &me{}", held.path)
    };
    (
        format!("m_{}__{}", mangle(&held.declaring), mangle(&held.method)),
        receiver,
        Need::Method(held.declaring.clone(), held.method.clone()),
    )
}

/// The inputs and the outputs of the Structured Text function block `ty` as its binding holds
/// them (RU-39).
///
/// # Errors
///
/// What the binding does not pass yet, described: a name in a namespace, a variable of a type the
/// bindings have no Rust type for.
pub(super) fn held_members(
    types: &Types<'_>,
    ty: Ty,
    data_types: &mut BTreeSet<Ty>,
) -> Result<(Vec<HeldMember>, Vec<HeldMember>), String> {
    let info = types.info(ty);
    if super::st_bindings::binding_path(&info.name).is_none() {
        return Err("is named in a namespace".to_string());
    }
    let Kind::Fb { members, .. } = &info.kind else {
        return Err("is no function block".to_string());
    };
    let mut inputs = Vec::new();
    let mut outputs = Vec::new();
    for member in members {
        // An in-out, which the instance holds as the reference of its last call (specification 44
        // §7.3), is a field of `input` of type `Ref<T>` (RU-29).
        let list = if member.flags & (SYMBOL_INPUT | SYMBOL_IN_OUT) != 0 {
            &mut inputs
        } else if member.flags & SYMBOL_OUTPUT != 0 {
            &mut outputs
        } else {
            continue;
        };
        let member_info = types.info(member.ty);
        let rust = match rust_type(types, member.ty, data_types) {
            Some(rust) => rust,
            None => {
                return Err(format!(
                    "has the variable {} of type {}",
                    member.name, member_info.name
                ));
            }
        };
        list.push(HeldMember {
            field: field_name(&member.name),
            cells: member.field(),
            rust,
            ty: member.ty,
            shares: types.member_shares(member) && rust_shared::elementary(types, member.ty),
        });
    }
    Ok((inputs, outputs))
}

/// The binding's `field: value` of each of `members`, read from the cells of the instance `me`
/// (RU-39).
fn member_loads(types: &Types<'_>, members: &[HeldMember]) -> String {
    members
        .iter()
        .map(|member| {
            let cells = format!("me.{}", member.cells);
            let value = load(types, member.ty, &cells, Scope::Bindings);
            format!("{}: {value}", member.field)
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The statement that writes the input `member` of a held block, a field of `now`, into the cells of
/// the instance at `place` (RU-39); one whose address overlaps another variable's only when the
/// block last had another value, the field of `given`.
///
/// # Errors
///
/// None: the bindings store every type that they pass.
pub(super) fn member_store(
    types: &Types<'_>,
    member: &HeldMember,
    place: &str,
    [given, now]: [&str; 2],
    scope: Scope,
) -> Result<String, NativeError> {
    let cells = format!("{place}.{}", member.cells);
    let [given, now] = [given, now].map(|from| format!("{from}.{}", member.field));
    if !member.shares {
        return Ok(store(types, member.ty, &cells, &now, scope));
    }
    let blank = match scope {
        Scope::Bindings => "__generated::blank",
        Scope::Generated => "blank",
    };
    rust_shared::store_changed(
        types,
        member.ty,
        &cells,
        [&given, &now],
        blank,
        |cells, value| Ok(store(types, member.ty, cells, value, scope)),
    )
}

/// The statements that write each of `members`, the fields of `now`, into the cells of the
/// instance `me` (RU-39), as [`member_store`] writes one.
fn member_stores(
    types: &Types<'_>,
    members: &[HeldMember],
    [given, now]: [&str; 2],
) -> Result<String, NativeError> {
    members
        .iter()
        .map(|member| {
            let statement = member_store(types, member, "me", [given, now], Scope::Bindings)?;
            Ok(format!("                    {statement}\n"))
        })
        .collect()
}

/// The binding of the Structured Text function block `def`, which a field of the crate holds
/// (RU-38, RU-39): its inputs, its outputs as its last call left them, and its call, which gives
/// the instance the inputs, runs its body on its own variables where they lie and takes its
/// outputs.
pub(super) fn block(
    model: &mut Model<'_>,
    used: &StructuredTextUse,
    owner: Owner<'_>,
    methods: &[HeldMethod],
    data_types: &mut BTreeSet<Ty>,
) -> Result<String, NativeError> {
    let declared = owner.name();
    let unsupported = |what: String| {
        NativeError::Compile(format!(
            "st::{} at {}:{}: {} {what}, which a held block does not pass yet (specification 48 \
             RU-39, milestone R3)",
            used.name, used.file, used.line, declared
        ))
    };
    // Declared by its last name in its namespace's module (IEC §6.9).
    let name = super::st_bindings::split_name(declared.as_str()).1;
    let Some(ty) = model.types.by_rust(&owner.rust()) else {
        return Err(NativeError::Compile(format!(
            "function block {name} has no layout"
        )));
    };
    let (inputs, outputs) = held_members(&model.types, ty, data_types).map_err(unsupported)?;
    let cells = model.types.info(ty).rust.clone();
    let mut method_texts = String::new();
    for held in methods {
        let (callee, receiver, _) = method_call(model, owner, ty, held);
        let text = method(
            model,
            used,
            name,
            held,
            (&callee, &receiver),
            &cells,
            (&inputs, &outputs),
            data_types,
        )?;
        method_texts.push_str(&text);
    }
    let fields = |list: &[HeldMember]| -> String {
        list.iter()
            .map(|member| format!("    pub {}: {},\n", member.field, member.rust))
            .collect()
    };
    let zeros = |list: &[HeldMember]| -> String {
        list.iter()
            .map(|member| format!("{}: trust_plc::declared_default()", member.field))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let stores = member_stores(&model.types, &inputs, ["self.2", "self.1"])?;
    let loads = member_loads(&model.types, &outputs);
    let input_loads = member_loads(&model.types, &inputs);
    // A class has no body, so its binding has no `call` (IEC §6.6.5).
    let what = if owner.is_class() {
        "class"
    } else {
        "function block"
    };
    // The inputs as the block last had them, where its binding remembers them.
    let when_remembered = |text: String| {
        if remembers(&inputs) {
            text
        } else {
            String::new()
        }
    };
    let given_input = when_remembered(format!(", {name}_Input"));
    let given_value = when_remembered(", self.__given".into());
    let given_now = when_remembered("        self.__given = self.input;\n".into());
    let call = if owner.is_class() {
        String::new()
    } else {
        let (body, _) = body_call(model, owner, ty);
        format!(
            "    /// Calls the block as Structured Text calls an instance: gives it `input`, runs its body on its\n\
    /// own variables, and takes its outputs into `output`. Its instance lies in the program's\n\
    /// memory, which a unit test does not hold: there the call ends with\n\
    /// `FaultCode::ModuleInternal` (specification 48 RU-56).\n\
    ///\n\
    /// # Errors\n\
    ///\n\
    /// The fault of its Structured Text, which ends the scan.\n\
    pub fn call(&mut self, cx: &mut trust_plc::Cx) -> Result<(), trust_plc::Fault> {{\n\
        struct Call(trust_plc_abi::RefValue, {name}_Input{given_input});\n\
        impl trust_plc_abi::StructuredTextCall for Call {{\n\
            type Output = {name}_Output;\n\
            fn call(self, cx: &mut trust_plc_abi::Cx) -> Result<{name}_Output, trust_plc_abi::Fault> {{\n\
                trust_plc_abi::module::with_areas(cx, |cx, areas| {{\n\
                    let w = __generated::World::new(cx, &areas)?;\n\
                    let me: &__generated::{cells} = areas.deref(cx, &self.0)?;\n\
{stores}                    __generated::{body}(cx, &w, me)?;\n\
                    Ok({name}_Output {{ {loads} }})\n\
                }})\n\
            }}\n\
        }}\n\
        self.output = cx.__call_structured_text(Call(self.place, self.input{given_value}))?;\n\
{given_now}        Ok(())\n\
    }}\n\
"
        )
    };
    Ok(format!(
        "/// The Structured Text {what} `{name}` of the project, as a Rust function block or
/// program holds it (specification 48 RU-38, RU-39).
#[derive(Clone, Copy)]
pub struct {name} {{
    /// Its inputs, which `call` gives it.
    pub input: {name}_Input,
    /// Its outputs, as its last call left them.
    pub output: {name}_Output,
{given_field}    place: trust_plc_abi::RefValue,
}}

/// The inputs of [`{name}`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct {name}_Input {{
{input_fields}}}

/// The outputs of [`{name}`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct {name}_Output {{
{output_fields}}}

impl trust_plc::Declared for {name} {{
    const DEFAULT: Self = Self {{
        input: {name}_Input {{ {input_zeros} }},
        output: {name}_Output {{ {output_zeros} }},
{given_default}        place: trust_plc_abi::RefValue::NULL_REF,
    }};
}}

impl {name} {{
    #[doc(hidden)]
    #[must_use]
    pub const fn __held(place: trust_plc_abi::RefValue, input: {name}_Input, output: {name}_Output) -> Self {{
        Self {{ input, output, {given_held}place }}
    }}

    /// The reference to the instance the binding names, which an interface the {what}
    /// implements takes as its value (specification 48 RU-39).
    #[doc(hidden)]
    #[must_use]
    pub const fn __place(&self) -> trust_plc_abi::RefValue {{
        self.place
    }}

    /// The binding of the instance `place` names, with its inputs and outputs as they are: what
    /// `trust_plc::Ref::get` gives of a reference to the {what} (specification 48 RU-39).
    ///
    /// # Errors
    ///
    /// The faults of Structured Text's dereference: `NULL`, a reference of another generation or
    /// outside its area, or one that names no `{name}`.
    #[doc(hidden)]
    pub fn __at(cx: &mut trust_plc_abi::Cx, place: &trust_plc_abi::RefValue, _: trust_plc_abi::Reach) -> Result<Self, trust_plc_abi::Fault> {{
        trust_plc_abi::module::with_areas(cx, |cx, areas| {{
            let me: &__generated::{cells} = areas.deref(cx, place)?;
            Ok(Self::__held(
                *place,
                {name}_Input {{ {input_loads} }},
                {name}_Output {{ {loads} }},
            ))
        }})
    }}

{call}{method_texts}}}

",
        input_fields = fields(&inputs),
        output_fields = fields(&outputs),
        input_zeros = zeros(&inputs),
        output_zeros = zeros(&outputs),
        given_field = when_remembered(format!(
            "    #[doc(hidden)]\n    pub __given: {name}_Input,\n"
        )),
        given_default = when_remembered(format!(
            "        __given: {name}_Input {{ {} }},\n",
            zeros(&inputs)
        )),
        given_held = when_remembered("__given: input, ".into()),
    ))
}

/// The binding of the held block `block`'s method `held` (RU-39): a method of the block's binding
/// that gives the instance `input`, runs the method on it as Structured Text's call does (IEC
/// §6.6.5.4.4), and takes the instance's outputs into `output`; its parameters and its result pass
/// as a function's. `cells` is the instance's type in the generated code, `members` the block's
/// inputs and outputs.
///
/// # Errors
///
/// A parameter or a result of a type the bindings do not pass yet, naming the call.
#[allow(clippy::too_many_arguments)]
fn method(
    model: &mut Model<'_>,
    used: &StructuredTextUse,
    block: &str,
    held: &HeldMethod,
    (callee, receiver): (&str, &str),
    cells: &str,
    members: (&[HeldMember], &[HeldMember]),
    data_types: &mut BTreeSet<Ty>,
) -> Result<String, NativeError> {
    let unsupported = |what: String| {
        NativeError::Compile(format!(
            "st::{} at {}:{}: the method {}.{} {what}, which a call from Rust does not pass yet \
             (specification 48 RU-39, milestone R3)",
            used.name, used.file, used.line, held.declaring, held.method
        ))
    };
    // The block or the class that declares it (IEC §6.6.5).
    let Some(declaring) = model.types.owner(&held.declaring) else {
        return Err(NativeError::Compile(format!(
            "{} is not declared",
            held.declaring
        )));
    };
    let Some(def) = declaring
        .methods()
        .iter()
        .find(|method| method.name.eq_ignore_ascii_case(&held.method))
    else {
        return Err(NativeError::Compile(format!(
            "method {}.{} is not declared",
            held.declaring, held.method
        )));
    };
    let params = parameters(model, &def.params, data_types, unsupported)?;
    let Returned {
        returns,
        raw,
        run,
        value,
        load: taken,
    } = returned(
        model,
        def.return_type,
        callee,
        receiver,
        &params,
        data_types,
        unsupported,
    )?;
    // The place and the inputs follow the parameters in `Call`, whose indices they keep.
    let place = params.values.len();
    let input = place + 1;
    let (inputs, outputs) = members;
    let given = input + 1;
    let stores = member_stores(
        &model.types,
        inputs,
        [&format!("self.{given}"), &format!("self.{input}")],
    )?;
    let loads = member_loads(&model.types, outputs);
    let Parameters {
        signature,
        mut fields,
        mut values,
        setup,
        in_outs,
        outputs: written,
        ..
    } = params;
    let generic = if in_outs.is_empty() && written.is_empty() {
        ""
    } else {
        "<'a>"
    };
    fields.extend([
        "trust_plc_abi::RefValue".to_string(),
        format!("{block}_Input"),
    ]);
    values.extend(["self.place".to_string(), "self.input".to_string()]);
    let mut given_now = "";
    if remembers(inputs) {
        fields.push(format!("{block}_Input"));
        values.push("self.__given".to_string());
        given_now = "        self.__given = self.input;\n";
    }
    Ok(format!(
        "
    /// The method `{method}` of the block (IEC §6.6.5.4), called as Structured Text calls it on
    /// the instance: gives the instance `input`, runs the method on it and takes its outputs
    /// into `output` (specification 48 RU-39).
    ///
    /// # Errors
    ///
    /// The fault of its Structured Text, which ends the scan.
    pub fn {method}{generic}(&mut self, cx: &mut trust_plc::Cx{signature}) -> Result<{returns}, trust_plc::Fault> {{
        struct Call{generic}({fields});
        impl{generic} trust_plc_abi::StructuredTextCall for Call{generic} {{
            type Output = ({block}_Output, {raw});
            fn call(mut self, cx: &mut trust_plc_abi::Cx) -> Result<({block}_Output, {raw}), trust_plc_abi::Fault> {{
                trust_plc_abi::module::with_areas(cx, |cx, areas| {{
                    let w = __generated::World::new(cx, &areas)?;
                    let me: &__generated::{cells} = areas.deref(cx, &self.{place})?;
{stores}{setup}                {run}                Ok(({block}_Output {{ {loads} }}, {value}))
                }})
            }}
        }}
        let (output, result) = cx.__call_structured_text(Call({values}))?;
        self.output = output;
{given_now}        Ok({taken})
    }}
",
        method = def.name,
        fields = fields.join(", "),
        values = values.join(", "),
    ))
}
