//! The procedures of the Functions category (specification 17 §3.3): each
//! `procedures_defnoreturn` and `procedures_defreturn` is a private method of the companion
//! function block (IEC 61131-3 §6.6.5.4), declared after its variables and before its body, so
//! that it reads and writes the workspace's variables as a Blockly procedure does;
//! `procedures_callnoreturn` and `procedures_callreturn` call it with its inputs by name, and
//! `procedures_ifreturn` returns from it.
//!
//! The types are stored, not worked out at each question: the parameters' from their calls'
//! arguments and the results' from their values, again until none changes
//! ([`Converter::type_step`]), and the defaults last.

use trust_runtime_core::stdlib::conversions::is_conversion_name;

use super::{
    field, field_text, input_block, input_values, named_input_block, Converter, INTEGER_TYPES,
};
use crate::js;
use crate::naming::{comment_text, is_st_identifier, sanitize_identifier};
use crate::Json;

/// The functions that the conversion itself writes (the math functions of IEC 61131-3 Table 28 and
/// the `MAX` of a timer's preset), which a method of the same name would hide inside the function
/// block; the conversions are checked by [`is_conversion_name`].
const WRITTEN_FUNCTIONS: [&str; 13] = [
    "ABS", "SQRT", "LN", "LOG", "EXP", "EXPT", "SIN", "COS", "TAN", "ASIN", "ACOS", "ATAN", "MAX",
];

/// A procedure that the workspace defines.
pub(super) struct Procedure<'a> {
    /// Its definition block.
    block: &'a Json,
    /// Its name in the workspace, which its calls name.
    blockly_name: String,
    /// Its name in Structured Text.
    name: String,
    /// Its parameters' names, in order.
    params: Vec<String>,
    /// Its inputs' names: a parameter's own, or `<name>_in` for one that the procedure assigns.
    inputs: Vec<String>,
    /// Whether the procedure assigns each parameter.
    written: Vec<bool>,
    /// The parameters' types, while known.
    param_types: Vec<Option<String>>,
    /// The result's type, while known; always `None` for a procedure without a result.
    result_type: Option<String>,
    /// Whether it gives a result (`procedures_defreturn`).
    returns: bool,
    /// Why Structured Text cannot declare it, when it cannot.
    problem: Option<String>,
}

/// Whether `block` defines a procedure.
pub(super) fn is_definition(block: &Json) -> bool {
    matches!(
        block.str_at("type"),
        Some("procedures_defnoreturn" | "procedures_defreturn")
    )
}

/// The name of the procedure a call block calls: its saved `extraState.name`, or the `NAME`
/// field of an older save.
pub(super) fn call_name(block: &Json) -> String {
    block
        .get("extraState")
        .and_then(|state| state.get("name"))
        .filter(|name| js::truthy(Some(name)))
        .map_or_else(
            || field_text(block, "NAME", ""),
            |name| js::string(Some(name)),
        )
}

/// The value that an empty argument or result of type `ty` reads.
fn empty_value(ty: &str) -> &'static str {
    match ty {
        "BOOL" => "FALSE",
        "REAL" => "REAL#0.0",
        _ => "0",
    }
}

/// The bits and the sign of an integer type.
fn integer_width(ty: &str) -> Option<(u8, bool)> {
    Some(match ty {
        "SINT" => (8, true),
        "USINT" => (8, false),
        "INT" => (16, true),
        "UINT" => (16, false),
        "DINT" => (32, true),
        "UDINT" => (32, false),
        "LINT" => (64, true),
        "ULINT" => (64, false),
        _ => return None,
    })
}

/// Two types unified as a number adapts: a `REAL` over the integers, the wider integer over the
/// narrower (the signed one of equal width); `Err` keeps the first of two that do not unify, such
/// as a `BOOL` and a number.
fn unify(first: Option<String>, second: Option<String>) -> Result<Option<String>, Option<String>> {
    let (first, second) = match (first, second) {
        (None, other) | (other, None) => return Ok(other),
        (Some(first), Some(second)) => (first, second),
    };
    if first == second {
        return Ok(Some(first));
    }
    let real = |ty: &str| matches!(ty, "REAL" | "LREAL");
    let number = |ty: &str| real(ty) || integer_width(ty).is_some();
    if !number(&first) || !number(&second) {
        return Err(Some(first));
    }
    if first == "LREAL" || second == "LREAL" {
        return Ok(Some("LREAL".to_owned()));
    }
    if real(&first) || real(&second) {
        return Ok(Some("REAL".to_owned()));
    }
    let (Some(a), Some(b)) = (integer_width(&first), integer_width(&second)) else {
        return Err(Some(first));
    };
    Ok(Some(if b.0 > a.0 || (b.0 == a.0 && b.1 && !a.1) {
        second
    } else {
        first
    }))
}

/// Every block inside `root`'s inputs and after them, each once.
fn blocks_inside<'a>(converter: &Converter<'a>, root: &'a Json) -> Vec<&'a Json> {
    let mut found = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut pending: Vec<&'a Json> = input_values(root)
        .into_iter()
        .rev()
        .filter_map(input_block)
        .collect();
    while let Some(block) = pending.pop() {
        if !js::truthy(Some(block)) || !seen.insert(std::ptr::from_ref(block)) {
            continue;
        }
        found.push(block);
        if let Some(next) = converter.next_block(block) {
            pending.push(next);
        }
        for input in input_values(block).into_iter().rev() {
            if let Some(nested) = input_block(input) {
                pending.push(nested);
            }
        }
    }
    found
}

impl<'a> Converter<'a> {
    /// Collects the procedures that the roots define, in order.
    pub(super) fn collect_procedures(&mut self, roots: &'a [Json]) {
        for root in roots.iter().filter(|root| is_definition(root)) {
            let blockly_name = field_text(root, "NAME", "");
            let params: Vec<String> = root
                .get("extraState")
                .and_then(|state| state.get("params"))
                .and_then(Json::as_array)
                .map(|params| {
                    params
                        .iter()
                        .map(|param| js::string(param.get("name")))
                        .collect()
                })
                .unwrap_or_default();
            self.procedures.push(Procedure {
                block: root,
                name: sanitize_identifier(&blockly_name, "procedure"),
                blockly_name,
                inputs: params.clone(),
                written: vec![false; params.len()],
                param_types: vec![None; params.len()],
                params,
                result_type: None,
                returns: root.str_at("type") == Some("procedures_defreturn"),
                problem: None,
            });
        }
    }

    /// The procedure that `root` defines.
    pub(super) fn procedure_of(&self, root: &Json) -> Option<usize> {
        self.procedures
            .iter()
            .position(|procedure| std::ptr::eq(procedure.block, root))
    }

    /// Checks the procedures' names and parameter names, finds the parameters each assigns and
    /// names their inputs.
    pub(super) fn check_procedures(&mut self) {
        let instance_names: Vec<String> = self
            .blocks_by_id
            .values()
            .filter(|block| matches!(block.str_at("type"), Some("timer_ton" | "counter_ctu")))
            .map(|block| field_text(block, "NAME", ""))
            .collect();
        for index in 0..self.procedures.len() {
            let name = self.procedures[index].name.clone();
            let same = |other: &str| other.eq_ignore_ascii_case(&name);
            let bad_param = self.procedures[index]
                .params
                .iter()
                .find(|param| !is_st_identifier(param))
                .cloned();
            let problem = if !is_st_identifier(&name) {
                Some(format!("The procedure name is no identifier: '{name}'"))
            } else if WRITTEN_FUNCTIONS.iter().any(|function| same(function))
                || is_conversion_name(&name)
            {
                Some(format!(
                    "The procedure name {name} names a function the conversion writes"
                ))
            } else if self.variables.iter().any(|(variable, _)| same(variable)) {
                Some(format!(
                    "The procedure name {name} is also a variable's name"
                ))
            } else if instance_names.iter().any(|instance| same(instance)) {
                Some(format!(
                    "The procedure name {name} is also a timer's or counter's name"
                ))
            } else if self
                .procedures
                .iter()
                .enumerate()
                .any(|(other, procedure)| other != index && same(&procedure.name))
            {
                Some(format!(
                    "The procedure name {name} names another procedure too"
                ))
            } else {
                bad_param.map(|param| {
                    format!(
                        "The procedure {name} has a parameter name that is no identifier: '{param}'"
                    )
                })
            };
            if let Some(problem) = &problem {
                let id = js::string(self.procedures[index].block.get("id"));
                self.errors.push(format!("{problem}: {id}"));
            }
            self.procedures[index].problem = problem;
            self.name_written_inputs(index, &instance_names);
        }
    }

    /// Marks the parameters that procedure `index` assigns and gives each the input `<name>_in`,
    /// with a number added while that name is taken.
    fn name_written_inputs(&mut self, index: usize, instance_names: &[String]) {
        let block = self.procedures[index].block;
        let assigned: Vec<String> = blocks_inside(self, block)
            .into_iter()
            .filter_map(|inside| {
                let target = match inside.str_at("type")? {
                    "variables_set" | "math_change" | "controls_for" => "VAR",
                    "timer_ton" | "counter_ctu" => "Q",
                    _ => return None,
                };
                Some(self.variable_name(field(inside, target)))
            })
            .collect();
        for place in 0..self.procedures[index].params.len() {
            let param = self.procedures[index].params[place].clone();
            if !assigned.contains(&param) {
                continue;
            }
            let taken = |candidate: &str| {
                let same = |other: &str| other.eq_ignore_ascii_case(candidate);
                self.variables.iter().any(|(variable, _)| same(variable))
                    || instance_names.iter().any(|instance| same(instance))
                    || self.procedures.iter().any(|procedure| {
                        same(&procedure.name) || procedure.params.iter().any(|other| same(other))
                    })
                    || self.procedures[index]
                        .inputs
                        .iter()
                        .any(|input| same(input))
            };
            let mut input = format!("{param}_in");
            let mut number = 2;
            while taken(&input) {
                input = format!("{param}_in{number}");
                number += 1;
            }
            self.procedures[index].inputs[place] = input;
            self.procedures[index].written[place] = true;
        }
    }

    /// The types of the procedures, one step: each parameter's from its calls' arguments, unified,
    /// else from the variable of its name; the variable of its name, while untyped, takes it; each
    /// result's from its value and its `procedures_ifreturn` values. Whether a type changed.
    pub(super) fn type_step(&mut self) -> bool {
        let mut changed = false;
        for index in 0..self.procedures.len() {
            for place in 0..self.procedures[index].params.len() {
                let param = self.procedures[index].params[place].clone();
                let ty = self.argument_types(index, place).0.or_else(|| {
                    self.variable_type(&param)
                        .filter(|ty| !ty.is_empty())
                        .map(str::to_owned)
                });
                if ty.is_some() && ty != self.procedures[index].param_types[place] {
                    self.procedures[index].param_types[place].clone_from(&ty);
                    changed = true;
                }
                if let Some(ty) = &self.procedures[index].param_types[place]
                    && self.variable_type(&param) == Some("")
                {
                    self.set_variable(param, ty.clone());
                    changed = true;
                }
            }
            if self.procedures[index].returns {
                let ty = self.result_value_type(index);
                if ty.is_some() && ty != self.procedures[index].result_type {
                    self.procedures[index].result_type = ty;
                    changed = true;
                }
            }
        }
        changed
    }

    /// The unified type of the arguments that procedure `index`'s calls pass for its parameter
    /// `place`, each typed in the procedure that holds the call, and whether two of them do not
    /// unify.
    fn argument_types(&self, index: usize, place: usize) -> (Option<String>, bool) {
        let blockly_name = &self.procedures[index].blockly_name;
        let argument = format!("ARG{place}");
        let mut ty = None;
        let mut disagree = false;
        for (call, holder) in &self.calls {
            if call_name(call) != *blockly_name {
                continue;
            }
            self.param_scope.set(*holder);
            let value = self.expression_type(named_input_block(call, &[argument.as_str()]));
            ty = match unify(ty, value) {
                Ok(unified) => unified,
                Err(first) => {
                    disagree = true;
                    first
                }
            };
        }
        self.param_scope.set(None);
        (ty, disagree)
    }

    /// The unified type of procedure `index`'s result value and its `procedures_ifreturn` values.
    fn result_value_type(&self, index: usize) -> Option<String> {
        let block = self.procedures[index].block;
        self.param_scope.set(Some(index));
        let mut ty = self.expression_type(named_input_block(block, &["RETURN"]));
        for inside in blocks_inside(self, block) {
            if inside.str_at("type") == Some("procedures_ifreturn") {
                let value = self.expression_type(named_input_block(inside, &["VALUE"]));
                ty = unify(ty, value).unwrap_or_else(|first| first);
            }
        }
        self.param_scope.set(None);
        ty
    }

    /// The parameters that no type reached become `INT`, and the variables of their names too
    /// while untyped; a warning names a parameter whose calls pass a Boolean and a number.
    pub(super) fn default_parameter_types(&mut self) {
        for index in 0..self.procedures.len() {
            for place in 0..self.procedures[index].params.len() {
                if self.procedures[index].problem.is_none() && self.argument_types(index, place).1 {
                    let procedure = &self.procedures[index];
                    let id = js::string(procedure.block.get("id"));
                    let warning = format!(
                        "The calls of {} pass different kinds of values for {}: {id}",
                        procedure.name, procedure.params[place]
                    );
                    self.errors.push(warning);
                }
                if self.procedures[index].param_types[place].is_none() {
                    let param = self.procedures[index].params[place].clone();
                    self.procedures[index].param_types[place] = Some("INT".to_owned());
                    if self.variable_type(&param) == Some("") {
                        self.set_variable(param, "INT".to_owned());
                    }
                }
            }
        }
    }

    /// The results' types once the variables have their defaults: from their values, else `INT`.
    pub(super) fn default_result_types(&mut self) {
        for index in 0..self.procedures.len() {
            if self.procedures[index].returns {
                let ty = self
                    .result_value_type(index)
                    .or_else(|| self.procedures[index].result_type.clone())
                    .unwrap_or_else(|| "INT".to_owned());
                self.procedures[index].result_type = Some(ty);
            }
        }
    }

    /// The stored result type of the procedure called `blockly_name`.
    pub(super) fn procedure_result_type(&self, blockly_name: &str) -> Option<String> {
        self.procedures
            .iter()
            .find(|procedure| procedure.blockly_name == blockly_name)
            .and_then(|procedure| procedure.result_type.clone())
    }

    /// The procedure in scope and the place of its parameter `name`, when `name` is one.
    pub(super) fn scoped_parameter(&self, name: &str) -> Option<(usize, usize)> {
        let index = self.param_scope.get()?;
        let place = self.procedures[index]
            .params
            .iter()
            .position(|param| param == name)?;
        Some((index, place))
    }

    /// The type of the parameter at `place` of procedure `index`, while known.
    pub(super) fn parameter_type(&self, index: usize, place: usize) -> Option<String> {
        self.procedures[index].param_types[place].clone()
    }

    /// The names of the procedures and of their parameters and inputs, which a method of the same
    /// name would clash with or be hidden by inside a procedure.
    pub(super) fn procedure_names(&self) -> impl Iterator<Item = &String> {
        self.procedures.iter().flat_map(|procedure| {
            std::iter::once(&procedure.name)
                .chain(&procedure.params)
                .chain(&procedure.inputs)
        })
    }

    /// The methods of the workspace's procedures, in order: a procedure Structured Text cannot
    /// declare is a comment.
    pub(super) fn methods(&mut self) -> Vec<String> {
        (0..self.procedures.len())
            .map(|index| self.method(index))
            .collect()
    }

    /// `METHOD PRIVATE name [: type]`, its inputs, the locals of the parameters it assigns, its
    /// statements and its result.
    fn method(&mut self, index: usize) -> String {
        let procedure = &self.procedures[index];
        if let Some(problem) = &procedure.problem {
            return format!("(* {} *)", comment_text(problem));
        }
        let (block, name) = (procedure.block, procedure.name.clone());
        let result_type = procedure.result_type.clone();
        let typed = |place: usize| {
            procedure.param_types[place]
                .clone()
                .unwrap_or_else(|| "INT".to_owned())
        };
        let inputs: Vec<String> = (0..procedure.params.len())
            .map(|place| format!("  {} : {};", procedure.inputs[place], typed(place)))
            .collect();
        let written: Vec<usize> = (0..procedure.params.len())
            .filter(|place| procedure.written[*place])
            .collect();
        let locals: Vec<String> = written
            .iter()
            .map(|place| format!("  {} : {};", procedure.params[*place], typed(*place)))
            .collect();
        let copies: Vec<String> = written
            .iter()
            .map(|place| {
                format!(
                    "{} := {};",
                    procedure.params[*place], procedure.inputs[*place]
                )
            })
            .collect();
        let mut lines = vec![match &result_type {
            Some(ty) => format!("METHOD PRIVATE {name} : {ty}"),
            None => format!("METHOD PRIVATE {name}"),
        }];
        if !inputs.is_empty() {
            lines.push("VAR_INPUT".to_owned());
            lines.extend(inputs);
            lines.push("END_VAR".to_owned());
        }
        if !locals.is_empty() {
            lines.push("VAR".to_owned());
            lines.extend(locals);
            lines.push("END_VAR".to_owned());
        }
        lines.extend(copies);
        let outer = self.current_procedure.replace(index);
        self.param_scope.set(Some(index));
        if let Some(first) = named_input_block(block, &["STACK"]) {
            lines.extend(self.statement_chain(first));
        }
        if let Some(ty) = &result_type {
            let value = self.plugged_code(block, "RETURN", empty_value(ty));
            lines.push(format!("{name} := {value};"));
        }
        self.current_procedure = outer;
        self.param_scope.set(outer);
        lines.push("END_METHOD".to_owned());
        lines.join("\n")
    }

    /// `name(input := value, …)`, a statement when `statement`. An argument of an integer type
    /// that does not widen to a `REAL` parameter goes through its `<type>_TO_REAL`. A call of a
    /// procedure that the workspace does not define, or that Structured Text cannot declare, is
    /// a comment and a warning.
    pub(super) fn procedure_call(&mut self, block: &'a Json, statement: bool) -> String {
        let blockly_name = call_name(block);
        let Some(index) = self
            .procedures
            .iter()
            .position(|procedure| procedure.blockly_name == blockly_name)
        else {
            return self.inexpressible(
                block,
                "A call of a procedure that the workspace does not define",
            );
        };
        if self.procedures[index].problem.is_some() {
            return self.inexpressible(
                block,
                "A call of a procedure that Structured Text cannot declare",
            );
        }
        let name = self.procedures[index].name.clone();
        let inputs = self.procedures[index].inputs.clone();
        let types: Vec<String> = self.procedures[index]
            .param_types
            .iter()
            .map(|ty| ty.clone().unwrap_or_else(|| "INT".to_owned()))
            .collect();
        let arguments: Vec<String> = inputs
            .iter()
            .zip(&types)
            .enumerate()
            .map(|(place, (input, ty))| {
                let slot = format!("ARG{place}");
                let given = self.expression_type(named_input_block(block, &[slot.as_str()]));
                let code = self.plugged_code(block, &slot, empty_value(ty));
                let value = match given.as_deref() {
                    Some(integer)
                        if ty == "REAL"
                            && INTEGER_TYPES.contains(&integer)
                            && !matches!(integer, "SINT" | "INT") =>
                    {
                        format!("{integer}_TO_REAL({code})")
                    }
                    _ => code,
                };
                format!("{input} := {value}")
            })
            .collect();
        let call = format!("{name}({})", arguments.join(", "));
        if statement {
            format!("{call};")
        } else {
            call
        }
    }

    /// `IF condition THEN name := value; RETURN; END_IF;` inside a procedure, without the result
    /// in one that gives none; outside a procedure a comment and a warning.
    pub(super) fn procedure_return(&mut self, block: &'a Json) -> String {
        let Some(index) = self.current_procedure else {
            return self.inexpressible(block, "A return outside a procedure");
        };
        let condition = self.plugged_code(block, "CONDITION", "FALSE");
        let procedure = &self.procedures[index];
        let Some(ty) = procedure.result_type.clone() else {
            return format!("IF {condition} THEN\n  RETURN;\nEND_IF;");
        };
        let name = procedure.name.clone();
        let value = self.plugged_code(block, "VALUE", empty_value(&ty));
        format!("IF {condition} THEN\n  {name} := {value};\n  RETURN;\nEND_IF;")
    }

    /// Whether `name` names a procedure that the workspace defines, compared without case.
    pub(super) fn is_procedure_name(&self, name: &str) -> bool {
        self.procedures
            .iter()
            .any(|procedure| procedure.name.eq_ignore_ascii_case(name))
    }
}
