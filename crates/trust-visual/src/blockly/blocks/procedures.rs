//! The procedures of the Functions category (specification 17 §3.3): each
//! `procedures_defnoreturn` and `procedures_defreturn` is a private method of the companion
//! function block (IEC 61131-3 §6.6.5.4), declared after its variables and before its body, so
//! that it reads and writes the workspace's variables as a Blockly procedure does;
//! `procedures_callnoreturn` and `procedures_callreturn` call it with its parameters by name, and
//! `procedures_ifreturn` returns from it.

use trust_runtime_core::stdlib::conversions::is_conversion_name;
use trust_runtime_core::stdlib::StandardLibrary;

use super::{field_text, input_block, input_values, named_input_block, Converter};
use crate::js;
use crate::naming::{comment_text, is_st_identifier, sanitize_identifier};
use crate::Json;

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
    /// Their types, once the variables' types are known.
    param_types: Vec<String>,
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

/// The value that an empty argument or result of type `ty` reads.
fn empty_value(ty: &str) -> &'static str {
    match ty {
        "BOOL" => "FALSE",
        "REAL" => "REAL#0.0",
        _ => "0",
    }
}

impl<'a> Converter<'a> {
    /// Collects the procedures that the roots define, in order, and the calls inside the roots in
    /// the order a walk meets them, then checks the procedures' names.
    pub(super) fn collect_procedures(&mut self, roots: &'a [Json]) {
        for root in roots.iter().filter(|root| is_definition(root)) {
            let blockly_name = field_text(root, "NAME", "");
            let params = root
                .get("extraState")
                .and_then(|state| state.get("params"))
                .and_then(Json::as_array)
                .map(|params| {
                    params
                        .iter()
                        .map(|param| js::string(param.get("name")))
                        .filter(|name| !name.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            self.procedures.push(Procedure {
                block: root,
                name: sanitize_identifier(&blockly_name, "procedure"),
                blockly_name,
                params,
                param_types: Vec::new(),
                returns: root.str_at("type") == Some("procedures_defreturn"),
                problem: None,
            });
        }
        if self.procedures.is_empty() {
            return;
        }
        for root in roots {
            self.walk_calls(root);
        }
        let library = StandardLibrary::new();
        let instance_names: Vec<String> = self
            .blocks_by_id
            .values()
            .filter(|block| matches!(block.str_at("type"), Some("timer_ton" | "counter_ctu")))
            .map(|block| field_text(block, "NAME", ""))
            .collect();
        for index in 0..self.procedures.len() {
            let name = self.procedures[index].name.clone();
            let same = |other: &str| other.eq_ignore_ascii_case(&name);
            let problem = if !is_st_identifier(&name) {
                Some(format!("The procedure name is no identifier: '{name}'"))
            } else if library.get(&name).is_some() || is_conversion_name(&name) {
                Some(format!(
                    "The procedure name {name} names a standard function"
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
                None
            };
            if let Some(problem) = &problem {
                let id = js::string(self.procedures[index].block.get("id"));
                self.errors.push(format!("{problem}: {id}"));
            }
            self.procedures[index].problem = problem;
        }
    }

    /// Records the calls inside and after `root`, in the order the register walk meets them.
    fn walk_calls(&mut self, root: &'a Json) {
        let mut pending = vec![root];
        let mut seen = std::collections::HashSet::new();
        while let Some(block) = pending.pop() {
            if !js::truthy(Some(block)) || !seen.insert(std::ptr::from_ref(block)) {
                continue;
            }
            if matches!(
                block.str_at("type"),
                Some("procedures_callnoreturn" | "procedures_callreturn")
            ) {
                self.calls.push(block);
            }
            if let Some(next) = self.next_block(block) {
                pending.push(next);
            }
            for input in input_values(block).into_iter().rev() {
                if let Some(nested) = input_block(input) {
                    pending.push(nested);
                }
            }
        }
    }

    /// Gives each parameter the type of the variable of its name when that has one, else the
    /// type of the first argument a call passes for it, else `INT`; a variable of its name that
    /// nothing typed takes the parameter's type. From here on a procedure's result has a type.
    pub(super) fn infer_procedures(&mut self) {
        for index in 0..self.procedures.len() {
            let types: Vec<String> = (0..self.procedures[index].params.len())
                .map(|place| {
                    let param = &self.procedures[index].params[place];
                    if let Some(ty) = self.variable_type(param).filter(|ty| !ty.is_empty()) {
                        return ty.to_owned();
                    }
                    let blockly_name = &self.procedures[index].blockly_name;
                    let argument = format!("ARG{place}");
                    self.calls
                        .iter()
                        .filter(|call| call_name(call) == *blockly_name)
                        .find_map(|call| {
                            self.expression_type(named_input_block(call, &[argument.as_str()]))
                        })
                        .unwrap_or_else(|| "INT".to_owned())
                })
                .collect();
            for (param, ty) in self.procedures[index]
                .params
                .clone()
                .into_iter()
                .zip(&types)
            {
                if self.variable_type(&param).is_none_or(str::is_empty) {
                    self.set_variable(param, ty.clone());
                }
            }
            self.procedures[index].param_types = types;
        }
        self.procedures_typed = true;
    }

    /// The type of the result of the procedure called `blockly_name`: the type of its result's
    /// value, else `INT`; `None` before the parameters have types, for a procedure without a
    /// result or one the workspace does not define, and while its own result is being typed (a
    /// procedure that calls itself there).
    pub(super) fn procedure_result_type(&self, blockly_name: &str) -> Option<String> {
        if !self.procedures_typed {
            return None;
        }
        let index = self
            .procedures
            .iter()
            .position(|procedure| procedure.blockly_name == blockly_name)?;
        let procedure = &self.procedures[index];
        if !procedure.returns || !self.typing_procedures.borrow_mut().insert(index) {
            return None;
        }
        let ty = self.expression_type(named_input_block(procedure.block, &["RETURN"]));
        self.typing_procedures.borrow_mut().remove(&index);
        Some(ty.unwrap_or_else(|| "INT".to_owned()))
    }

    /// The methods of the workspace's procedures, in order: a procedure Structured Text cannot
    /// declare is a comment.
    pub(super) fn methods(&mut self) -> Vec<String> {
        (0..self.procedures.len())
            .map(|index| self.method(index))
            .collect()
    }

    /// `METHOD PRIVATE name [: type]`, its `VAR_INPUT`, its statements and its result.
    fn method(&mut self, index: usize) -> String {
        let procedure = &self.procedures[index];
        if let Some(problem) = &procedure.problem {
            return format!("(* {} *)", comment_text(problem));
        }
        let (block, name, returns) = (procedure.block, procedure.name.clone(), procedure.returns);
        let inputs: Vec<String> = procedure
            .params
            .iter()
            .zip(&procedure.param_types)
            .map(|(param, ty)| format!("  {param} : {ty};"))
            .collect();
        let blockly_name = procedure.blockly_name.clone();
        let result_type = if returns {
            self.procedure_result_type(&blockly_name)
        } else {
            None
        };
        let mut lines = vec![match &result_type {
            Some(ty) => format!("METHOD PRIVATE {name} : {ty}"),
            None => format!("METHOD PRIVATE {name}"),
        }];
        if !inputs.is_empty() {
            lines.push("VAR_INPUT".to_owned());
            lines.extend(inputs);
            lines.push("END_VAR".to_owned());
        }
        let outer = self.current_procedure.replace(index);
        if let Some(first) = named_input_block(block, &["STACK"]) {
            lines.extend(self.statement_chain(first));
        }
        if let Some(ty) = &result_type {
            let value = self.plugged_code(block, "RETURN", empty_value(ty));
            lines.push(format!("{name} := {value};"));
        }
        self.current_procedure = outer;
        lines.push("END_METHOD".to_owned());
        lines.join("\n")
    }

    /// `name(param := value, …)`, a statement when `statement`; a call of a procedure that the
    /// workspace does not define, or that Structured Text cannot declare, is a comment and a
    /// warning.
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
        let params: Vec<(String, String)> = self.procedures[index]
            .params
            .iter()
            .cloned()
            .zip(self.procedures[index].param_types.iter().cloned())
            .collect();
        let arguments: Vec<String> = params
            .iter()
            .enumerate()
            .map(|(place, (param, ty))| {
                let value = self.plugged_code(block, &format!("ARG{place}"), empty_value(ty));
                format!("{param} := {value}")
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
        if !procedure.returns {
            return format!("IF {condition} THEN\n  RETURN;\nEND_IF;");
        }
        let name = procedure.name.clone();
        let blockly_name = procedure.blockly_name.clone();
        let ty = self
            .procedure_result_type(&blockly_name)
            .unwrap_or_else(|| "INT".to_owned());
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
