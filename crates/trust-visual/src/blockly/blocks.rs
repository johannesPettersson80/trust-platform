//! Blockly blocks as Structured Text (specification 25 §11.4).
//!
//! The conversion reads the workspace as the Blockly editor saved it: the declared variables
//! (`variables[]`, with `id`, `name` and `type`), and the top-level block chains
//! (`blocks.blocks[]`). A block names its kind in `type`, its settings in `fields`, the blocks
//! plugged into it in `inputs` (`{ "NAME": { "block": {…} } }`) and the block after it in `next`,
//! either inline (`{ "block": {…} }`) or by id (`"next": "<id>"`).
//!
//! Each chain becomes Structured Text statements in order (specification 17 §3.3): `controls_if`
//! an `IF` with its `ELSIF` and `ELSE` branches, the pre-tested `controls_whileUntil` a `WHILE`
//! (its `UNTIL` mode negates the condition), `controls_for` a `FOR`, `controls_flow_statements`
//! an `EXIT` or a `CONTINUE` inside a loop, `variables_set` an assignment, `math_change` an
//! addition to a variable, `io_digital_write` an assignment to a direct address, `timer_ton` and
//! `counter_ctu` the call of a `TON` or `CTU` instance (`instances`), `comment` a comment, and a
//! procedure call the call of the private method that its definition is (`procedures`); the
//! value blocks (`logic_compare`, `logic_operation`, `logic_negate`, `math_arithmetic`,
//! `variables_get`, `io_digital_read`, `logic_boolean`, `text`, `math_number`, and the math
//! functions, constants, roundings and number tests of `math`) become expressions. A declared
//! variable without a type takes the type of the first value assigned to it (`BOOL` for a
//! comparison, a logic operation, a negation, a Boolean or an input, `REAL` for a number with a
//! decimal point, `INT` for other numbers, for arithmetic the type its operands give, the type of
//! the sum for a `math_change`, `REAL` for a math function or constant, `INT` for a rounding,
//! `BOOL` for a number test, `BOOL` as a timer's or counter's `Q`, and a procedure's result for
//! its call), and `BOOL` when nothing gives it one. The procedures of the Functions category are
//! private methods of the function block (`procedures`). An unknown block becomes a comment and a
//! warning; a chain that leads back to itself stops with a warning.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use crate::js;
use crate::js::trim;
use crate::json::number_text;
use crate::naming::{comment_text, sanitize_identifier, st_string};
use crate::{Json, Problem};

mod instances;
mod math;
mod prime;
mod procedures;

use instances::Standard;
use procedures::Procedure;

/// How deeply blocks may nest before the conversion stops with a warning. Inline blocks cannot
/// nest deeper than the JSON reader allows; only chains joined by `next` ids can.
const MAX_NESTING: usize = 256;

/// The comparison operators of `logic_compare`, by the `OP` field.
const COMPARE_OPERATORS: [(&str, &str); 6] = [
    ("EQ", "="),
    ("NEQ", "<>"),
    ("LT", "<"),
    ("LTE", "<="),
    ("GT", ">"),
    ("GTE", ">="),
];

/// The arithmetic operators of `math_arithmetic`, by the `OP` field.
const ARITHMETIC_OPERATORS: [(&str, &str); 5] = [
    ("ADD", "+"),
    ("MINUS", "-"),
    ("MULTIPLY", "*"),
    ("DIVIDE", "/"),
    ("POWER", "**"),
];

/// The integer types of IEC 61131-3 (Table 10), which a `FOR` control variable may have
/// (§7.3.3.4.2).
const INTEGER_TYPES: [&str; 8] = [
    "SINT", "INT", "DINT", "LINT", "USINT", "UINT", "UDINT", "ULINT",
];

/// The operators of `logic_operation`, by the `OP` field.
const LOGIC_OPERATORS: [(&str, &str); 2] = [("AND", "AND"), ("OR", "OR")];

/// The Structured Text of a workspace.
pub(super) struct Conversion {
    /// The variables in declaration order with their types.
    pub variables: Vec<(String, String)>,
    /// The function block instances in declaration order with their types.
    pub instances: Vec<(String, &'static str)>,
    /// The methods of the workspace's procedures, in order.
    pub methods: Vec<String>,
    /// The statements of the top-level chains, in order; a statement may span several lines.
    pub body: Vec<String>,
    /// The blocks the conversion could not express.
    pub errors: Vec<String>,
}

/// Converts the blocks of `workspace` (whose `blocks.blocks` is a list).
///
/// # Errors
/// The `variables` member is present but no list, or a variable entry is `null`.
pub(super) fn convert(workspace: &Json) -> Result<Conversion, Problem> {
    let mut converter = Converter::default();
    converter.declare(workspace.get("variables"))?;
    let roots: &[Json] = workspace
        .get("blocks")
        .and_then(|blocks| blocks.get("blocks"))
        .and_then(Json::as_array)
        .map_or(&[], Vec::as_slice);
    converter.collect_procedures(roots);
    for root in roots {
        let holder = converter.procedure_of(root);
        converter.register(root, holder);
    }
    converter.check_procedures();
    if converter.procedures.is_empty() {
        for root in roots {
            converter.infer(root);
        }
    } else {
        // Variables, parameters and results type one another: again until none changes, at most
        // once for each thing that a round can type.
        let rounds = converter.variables.len() + 4 * converter.procedures.len() + 2;
        for _ in 0..rounds {
            let before = converter.variables.clone();
            for root in roots {
                converter.param_scope.set(converter.procedure_of(root));
                converter.infer(root);
            }
            converter.param_scope.set(None);
            if !converter.type_step() && converter.variables == before {
                break;
            }
        }
        converter.default_parameter_types();
    }
    for (_, ty) in &mut converter.variables {
        if ty.is_empty() {
            "BOOL".clone_into(ty);
        }
    }
    converter.default_result_types();
    let mut methods = converter.methods();
    let mut body = Vec::new();
    for root in roots.iter().filter(|root| !procedures::is_definition(root)) {
        body.extend(converter.statement_chain(root));
    }
    // The prime test's method, once a procedure or the body called it.
    methods.extend(converter.prime_method_text());
    Ok(Conversion {
        variables: converter.variables,
        instances: converter
            .instances
            .iter()
            .map(|(name, standard)| (name.clone(), standard.type_name()))
            .collect(),
        methods,
        body,
        errors: converter.errors,
    })
}

/// A block id as a key: ids compare as JavaScript `Map` keys do (text with text, numbers with
/// numbers, an object only with itself, and a missing id with every other missing id).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum IdKey {
    Missing,
    Value(String),
}

fn id_key(block: &Json) -> IdKey {
    match block.get("id") {
        None => IdKey::Missing,
        Some(Json::String(text)) => IdKey::Value(format!("s:{text}")),
        Some(Json::Number(number)) => IdKey::Value(format!("n:{}", number_text(*number))),
        Some(Json::Bool(value)) => IdKey::Value(format!("b:{value}")),
        Some(Json::Null) => IdKey::Value("null".to_owned()),
        Some(other) => IdKey::Value(format!("p:{:p}", std::ptr::from_ref(other))),
    }
}

/// The field `name` of a block (`block.fields?.[name]`).
fn field<'a>(block: &'a Json, name: &str) -> Option<&'a Json> {
    block.get("fields").and_then(|fields| fields.get(name))
}

/// The text of the field `name`, or `default` when the field is absent or falsy.
fn field_text(block: &Json, name: &str, default: &str) -> String {
    let value = field(block, name);
    if js::truthy(value) {
        js::string(value)
    } else {
        default.to_owned()
    }
}

/// The Structured Text of a number's text, and whether it is a `REAL`: a number with a decimal
/// point or an exponent is a `REAL` literal (`REAL#2.5`, `REAL#1.0e-7`), because an untyped real
/// literal is an `LREAL` wherever no `REAL` beside it types it (specification 05 §5.2.1); any other
/// text is written as it is.
fn number_literal(text: &str) -> (String, bool) {
    let decimal = text
        .bytes()
        .all(|byte| byte.is_ascii_digit() || matches!(byte, b'.' | b'e' | b'E' | b'+' | b'-'));
    let real = decimal && text.contains(['.', 'e', 'E']) && js::number_from_text(text).is_some();
    if !real {
        return (text.to_owned(), false);
    }
    let code = match text.find(['e', 'E']) {
        // A real literal needs its decimal point before the exponent (IEC 61131-3 Table 5).
        Some(at) if !text[..at].contains('.') => format!("REAL#{}.0{}", &text[..at], &text[at..]),
        _ => format!("REAL#{text}"),
    };
    (code, true)
}

/// The values plugged into a block's inputs, in input order (`Object.values(block.inputs)`).
fn input_values(block: &Json) -> Vec<&Json> {
    match block.get("inputs") {
        Some(Json::Object(members)) => js::ordered(members)
            .into_iter()
            .map(|(_, value)| value)
            .collect(),
        Some(Json::Array(items)) => items.iter().collect(),
        _ => Vec::new(),
    }
}

/// A value that is a block: an object with a text `id` and a text `type`.
fn as_block(value: Option<&Json>) -> Option<&Json> {
    value.filter(|candidate| {
        matches!(candidate.get("id"), Some(Json::String(_)))
            && matches!(candidate.get("type"), Some(Json::String(_)))
    })
}

/// The block plugged into an input value `{ "block": {…} }`.
fn input_block(input: &Json) -> Option<&Json> {
    as_block(input.get("block"))
}

/// The block plugged into the first of the inputs `names` that holds one.
fn named_input_block<'a>(block: &'a Json, names: &[&str]) -> Option<&'a Json> {
    let inputs = block.get("inputs")?;
    names
        .iter()
        .find_map(|name| inputs.get(name).and_then(input_block))
}

/// The value the input `name` plugs in, without checking that it is a block
/// (`block.inputs?.[name]?.block`, when truthy).
fn plugged_value<'a>(block: &'a Json, name: &str) -> Option<&'a Json> {
    block
        .get("inputs")
        .and_then(|inputs| inputs.get(name))
        .and_then(|input| input.get("block"))
        .filter(|value| js::truthy(Some(value)))
}

/// The statements after a line break, every line indented by two spaces; nothing without
/// statements.
fn indented(statements: &[String]) -> String {
    if statements.is_empty() {
        return String::new();
    }
    let lines: Vec<String> = statements
        .iter()
        .flat_map(|statement| statement.split('\n'))
        .map(|line| format!("  {line}"))
        .collect();
    format!("\n{}", lines.join("\n"))
}

/// The symbol of the operator `op`; an unknown operator is the default's.
fn operator_symbol(operators: &[(&str, &'static str)], op: &str, default: &str) -> &'static str {
    operators
        .iter()
        .find(|(name, _)| *name == op)
        .or_else(|| operators.iter().find(|(name, _)| *name == default))
        .map_or("", |(_, symbol)| *symbol)
}

/// How many `ELSIF` branches an `if` block has and whether it has an `ELSE`: as many as its
/// `extraState` (`elseIfCount`, `hasElse`) or its inputs (`IF<n>`, `DO<n>`, `ELSE`) name, at most
/// `MAX_NESTING` branches.
fn if_shape(block: &Json) -> (usize, bool) {
    let state = block.get("extraState");
    let counted = state
        .and_then(|state| state.get("elseIfCount"))
        .and_then(|count| js::string(Some(count)).parse::<usize>().ok())
        .unwrap_or(0);
    let inputs = match block.get("inputs") {
        Some(Json::Object(members)) => members.as_slice(),
        _ => &[],
    };
    let named = inputs
        .iter()
        .filter_map(|(name, _)| {
            name.strip_prefix("IF")
                .or_else(|| name.strip_prefix("DO"))
                .and_then(|branch| branch.parse::<usize>().ok())
        })
        .max()
        .unwrap_or(0);
    let has_else = state
        .and_then(|state| state.get("hasElse"))
        .and_then(Json::as_bool)
        .unwrap_or(false)
        || inputs.iter().any(|(name, _)| name == "ELSE");
    (counted.max(named).min(MAX_NESTING), has_else)
}

#[derive(Default)]
struct Converter<'a> {
    /// Every block reachable from the roots, by id; the first block with an id is kept.
    blocks_by_id: HashMap<IdKey, &'a Json>,
    /// The variables in declaration order with their types (empty while unknown).
    variables: Vec<(String, String)>,
    /// The place of each variable in `variables`.
    variable_index: HashMap<String, usize>,
    /// The declared name of each variable id.
    names_by_id: HashMap<String, Option<&'a Json>>,
    /// The blocks being converted, to stop a chain that leads back into the block holding it.
    converting: HashSet<*const Json>,
    /// How many loops hold the block being converted, so that `EXIT` and `CONTINUE` stay inside
    /// one.
    loop_depth: usize,
    /// The function block instances that the blocks name, in the order they first name them.
    instances: Vec<(String, Standard)>,
    /// The procedures that the workspace defines, in order.
    procedures: Vec<Procedure<'a>>,
    /// The calls of procedures, in the order a walk of the roots meets them, each with the
    /// procedure whose definition holds it.
    calls: Vec<(&'a Json, Option<usize>)>,
    /// The procedure whose method is being converted.
    current_procedure: Option<usize>,
    /// The procedure whose parameters a variable's name means while types are worked out.
    param_scope: Cell<Option<usize>>,
    /// The name of the prime test's method, once a block calls it.
    prime_method: Option<String>,
    errors: Vec<String>,
}

impl<'a> Converter<'a> {
    /// Declares the workspace's variables in order; a repeated name keeps its place and takes
    /// the later type.
    fn declare(&mut self, variables: Option<&'a Json>) -> Result<(), Problem> {
        if !js::truthy(variables) {
            return Ok(());
        }
        let Some(variables) = variables.and_then(Json::as_array) else {
            return Err(Problem::new("The Blockly variables must be a list."));
        };
        for variable in variables {
            if matches!(variable, Json::Null) {
                return Err(Problem::new("A Blockly variable entry is null."));
            }
            let ty = variable.get("type");
            let ty = if js::truthy(ty) {
                js::string(ty)
            } else {
                String::new()
            };
            self.set_variable(js::string(variable.get("name")), ty);
            if let Some(Json::String(id)) = variable.get("id") {
                self.names_by_id.insert(id.clone(), variable.get("name"));
            }
        }
        Ok(())
    }

    fn set_variable(&mut self, name: String, ty: String) {
        if let Some(index) = self.variable_index.get(&name) {
            self.variables[*index].1 = ty;
        } else {
            self.variable_index
                .insert(name.clone(), self.variables.len());
            self.variables.push((name, ty));
        }
    }

    fn variable_type(&self, name: &str) -> Option<&str> {
        self.variable_index
            .get(name)
            .map(|index| self.variables[*index].1.as_str())
    }

    /// Registers `root` and the blocks inside and after it by id, in that order; the first block
    /// of an id is kept, and the blocks of a block already registered are not visited again. The
    /// procedure calls among them are kept in that order with `holder`, the procedure that `root`
    /// defines.
    fn register(&mut self, root: &'a Json, holder: Option<usize>) {
        let mut pending = vec![root];
        while let Some(block) = pending.pop() {
            if !js::truthy(Some(block)) {
                continue;
            }
            let key = id_key(block);
            if self.blocks_by_id.contains_key(&key) {
                continue;
            }
            self.blocks_by_id.insert(key, block);
            if matches!(
                block.str_at("type"),
                Some("procedures_callnoreturn" | "procedures_callreturn")
            ) {
                self.calls.push((block, holder));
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

    /// The block after `block`: inline, or the block registered under the id `next` names.
    fn next_block(&self, block: &'a Json) -> Option<&'a Json> {
        match block.get("next") {
            Some(Json::String(id)) if !id.is_empty() => self
                .blocks_by_id
                .get(&IdKey::Value(format!("s:{id}")))
                .copied(),
            Some(next @ Json::Object(_)) => as_block(next.get("block")),
            _ => None,
        }
    }

    /// The name a `VAR` field stands for: the text itself, the variable's `name`, the declared
    /// name of its `id` (or the id made an identifier), and `temp` otherwise.
    fn variable_name(&self, field: Option<&Json>) -> String {
        match field {
            Some(Json::String(text)) if !trim(text).is_empty() => text.clone(),
            Some(candidate @ Json::Object(_)) => {
                if let Some(Json::String(name)) = candidate.get("name")
                    && !trim(name).is_empty()
                {
                    return name.clone();
                }
                if let Some(Json::String(id)) = candidate.get("id")
                    && !trim(id).is_empty()
                {
                    return match self.names_by_id.get(id) {
                        Some(name) if js::truthy(*name) => js::string(*name),
                        _ => sanitize_identifier(id, "temp"),
                    };
                }
                "temp".to_owned()
            }
            _ => "temp".to_owned(),
        }
    }

    /// Gives untyped variables the type of the values assigned to them, walking `root`, the
    /// blocks inside it and the blocks after it in that order. A block met again on its own path
    /// (a chain that leads back to itself) is not walked again.
    fn infer(&mut self, root: &'a Json) {
        enum Step<'b> {
            Enter(&'b Json),
            Leave(*const Json),
        }
        let mut path: HashSet<*const Json> = HashSet::new();
        let mut steps = vec![Step::Enter(root)];
        while let Some(step) = steps.pop() {
            let block = match step {
                Step::Leave(block) => {
                    path.remove(&block);
                    continue;
                }
                Step::Enter(block) => block,
            };
            if !js::truthy(Some(block)) {
                continue;
            }
            let identity = std::ptr::from_ref(block);
            if !path.insert(identity) {
                continue;
            }
            let (target, assigned) = match block.str_at("type") {
                Some("variables_set") => (
                    "VAR",
                    Some(self.expression_type(named_input_block(block, &["VALUE"]))),
                ),
                Some("controls_for") => ("VAR", Some(self.control_type(block))),
                Some("math_change") => {
                    let delta = self.expression_type(named_input_block(block, &["DELTA"]));
                    let sum = if delta.as_deref() == Some("REAL") {
                        "REAL"
                    } else {
                        "INT"
                    };
                    ("VAR", Some(Some(sum.to_owned())))
                }
                // The variable in `Q` takes the instance's output `Q`.
                Some("timer_ton" | "counter_ctu") => ("Q", Some(Some("BOOL".to_owned()))),
                _ => ("VAR", None),
            };
            if let Some(Some(ty)) = assigned {
                let name = self.variable_name(field(block, target));
                if self.variable_type(&name).is_none_or(str::is_empty) {
                    self.set_variable(name, ty);
                }
            }
            steps.push(Step::Leave(identity));
            if let Some(next) = self.next_block(block) {
                steps.push(Step::Enter(next));
            }
            for input in input_values(block).into_iter().rev() {
                if let Some(nested) = input_block(input) {
                    steps.push(Step::Enter(nested));
                }
            }
        }
    }

    /// The type that a `controls_for` gives its untyped control variable (specification 17
    /// §3.3): that of the first of `FROM`, `TO` and `BY` that is a variable with an integer type,
    /// as a number adapts to it, else that of `FROM`; an empty `FROM` reads 0, an `INT`.
    fn control_type(&self, block: &Json) -> Option<String> {
        let integer_variable = ["FROM", "TO", "BY"].iter().find_map(|name| {
            let bound = named_input_block(block, &[name])
                .filter(|bound| bound.str_at("type") == Some("variables_get"))?;
            self.expression_type(Some(bound))
                .filter(|ty| INTEGER_TYPES.contains(&ty.as_str()))
        });
        integer_variable.or_else(|| match named_input_block(block, &["FROM"]) {
            Some(from) => self.expression_type(Some(from)),
            None => Some("INT".to_owned()),
        })
    }

    /// The type a value block gives a variable it is assigned to.
    fn expression_type(&self, block: Option<&Json>) -> Option<String> {
        let block = block?;
        let ty = match block.str_at("type")? {
            "logic_boolean"
            | "logic_compare"
            | "logic_operation"
            | "logic_negate"
            | "io_digital_read"
            | "math_number_property" => "BOOL",
            "math_trig" | "math_constant" => "REAL",
            "math_single" => match field_text(block, "OP", "ROOT").as_str() {
                // The absolute value and the negation keep their argument's type; an empty input
                // reads 0, an `INT`.
                "ABS" | "NEG" => {
                    return match named_input_block(block, &["NUM"]) {
                        Some(input) => self.expression_type(Some(input)),
                        None => Some("INT".to_owned()),
                    }
                }
                _ => "REAL",
            },
            "math_round" => {
                let ty = self.expression_type(named_input_block(block, &["NUM"]));
                if ty.as_deref().is_some_and(|ty| INTEGER_TYPES.contains(&ty)) {
                    return ty;
                }
                "INT"
            }
            "math_number" => {
                let value = match field(block, "NUM") {
                    None | Some(Json::Null) => "0".to_owned(),
                    value => js::string(value),
                };
                if number_literal(&value).1 {
                    "REAL"
                } else {
                    "INT"
                }
            }
            "math_arithmetic" => {
                // A number adapts to the other operand's type, so arithmetic takes the integer
                // type of an operand that is no number, `REAL` as soon as one operand is `REAL`.
                let operands = [
                    named_input_block(block, &["A"]),
                    named_input_block(block, &["B"]),
                ];
                let types = operands.map(|operand| self.expression_type(operand));
                if types.iter().any(|ty| ty.as_deref() == Some("REAL")) {
                    "REAL"
                } else {
                    return operands
                        .iter()
                        .zip(types)
                        .find(|(operand, ty)| {
                            operand.is_some_and(|operand| {
                                operand.str_at("type") != Some("math_number")
                            }) && ty.as_deref().is_some_and(|ty| INTEGER_TYPES.contains(&ty))
                        })
                        .and_then(|(_, ty)| ty)
                        .or_else(|| Some("INT".to_owned()));
                }
            }
            "variables_get" => {
                let name = self.variable_name(field(block, "VAR"));
                // Inside a procedure its parameter hides the variable of its name.
                if let Some((procedure, place)) = self.scoped_parameter(&name) {
                    return self.parameter_type(procedure, place);
                }
                return self
                    .variable_type(&name)
                    .filter(|ty| !ty.is_empty())
                    .map(str::to_owned);
            }
            "procedures_callreturn" => {
                return self.procedure_result_type(&procedures::call_name(block));
            }
            _ => return None,
        };
        Some(ty.to_owned())
    }

    /// The statements of the chain that starts at `start`, in order. A block whose id the chain
    /// already passed stops the chain with a warning.
    fn statement_chain(&mut self, start: &'a Json) -> Vec<String> {
        let mut lines = Vec::new();
        let mut visited: HashSet<IdKey> = HashSet::new();
        let mut current = Some(start);
        while let Some(block) = current {
            if !js::truthy(Some(block)) {
                break;
            }
            if !visited.insert(id_key(block)) {
                self.errors.push(format!(
                    "Detected cycle while generating block chain at: {}",
                    js::string(block.get("id"))
                ));
                break;
            }
            let code = self.block_code(block);
            if !code.is_empty() {
                lines.push(code);
            }
            current = self.next_block(block);
        }
        lines
    }

    /// The Structured Text of one block. A block met again while it is being converted (a chain
    /// that leads back into the block holding it) is a warning and no code.
    fn block_code(&mut self, block: &'a Json) -> String {
        let identity = std::ptr::from_ref(block);
        if self.converting.contains(&identity) {
            self.errors.push(format!(
                "Detected cycle while generating block chain at: {}",
                js::string(block.get("id"))
            ));
            return String::new();
        }
        if self.converting.len() >= MAX_NESTING {
            self.errors.push(format!(
                "Blocks are nested too deeply at: {}",
                js::string(block.get("id"))
            ));
            return String::new();
        }
        self.converting.insert(identity);
        let code = self.code_of(block);
        self.converting.remove(&identity);
        code
    }

    fn code_of(&mut self, block: &'a Json) -> String {
        let Some(kind) = block.str_at("type") else {
            return self.unknown(block);
        };
        match kind {
            "controls_if" => self.if_statement(block),
            "controls_whileUntil" => self.while_statement(block),
            "controls_for" => self.for_statement(block),
            "controls_flow_statements" => self.flow_statement(block),
            "logic_compare" => self.binary(block, &COMPARE_OPERATORS, "EQ"),
            "logic_operation" => self.logic_operation(block),
            "logic_negate" => {
                // An empty input reads TRUE, as in Blockly's own generators.
                let value = self.plugged_code(block, "BOOL", "TRUE");
                format!("(NOT {value})")
            }
            "math_arithmetic" => self.binary(block, &ARITHMETIC_OPERATORS, "ADD"),
            "variables_set" => {
                let name = self.variable_name(field(block, "VAR"));
                let value = self.plugged_code(block, "VALUE", "0");
                format!("{name} := {value};")
            }
            "variables_get" => self.variable_name(field(block, "VAR")),
            "io_digital_write" => {
                let address = field_text(block, "ADDRESS", "%QX0.0");
                let value = self.plugged_code(block, "VALUE", "FALSE");
                format!("{address} := {value};")
            }
            "io_digital_read" => field_text(block, "ADDRESS", "%IX0.0"),
            "math_single" => self.math_single(block),
            "math_trig" => self.math_trig(block),
            "math_constant" => self.math_constant(block),
            "math_round" => self.math_round(block),
            "math_number_property" => self.math_number_property(block),
            "timer_ton" => self.instance_call(block, Standard::Ton),
            "counter_ctu" => self.instance_call(block, Standard::Ctu),
            "procedures_callnoreturn" => self.procedure_call(block, true),
            "procedures_callreturn" => self.procedure_call(block, false),
            "procedures_ifreturn" => self.procedure_return(block),
            // A definition is a method of its own; one inside another block is a warning.
            "procedures_defnoreturn" | "procedures_defreturn" => {
                self.inexpressible(block, "A procedure definition inside another block")
            }
            "math_change" => {
                let name = self.variable_name(field(block, "VAR"));
                let delta = self.plugged_code(block, "DELTA", "0");
                format!("{name} := ({name} + {delta});")
            }
            "comment" => format!("(* {} *)", comment_text(&field_text(block, "TEXT", ""))),
            "logic_boolean" => field_text(block, "BOOL", "TRUE"),
            "text" => st_string(&field_text(block, "TEXT", "")),
            "math_number" => number_literal(&field_text(block, "NUM", "0")).0,
            _ => self.unknown(block),
        }
    }

    fn unknown(&mut self, block: &Json) -> String {
        let kind = js::string(block.get("type"));
        self.errors.push(format!("Unknown block type: {kind}"));
        format!("(* Unknown block: {} *)", comment_text(&kind))
    }

    /// The code of the value plugged into the input `name`, or `default`.
    fn plugged_code(&mut self, block: &'a Json, name: &str, default: &str) -> String {
        match plugged_value(block, name) {
            Some(value) => self.block_code(value),
            None => default.to_owned(),
        }
    }

    /// `(A <operator> B)`, the operator chosen by the `OP` field (`default` when absent, the
    /// default's symbol when unknown). Beside a `REAL`, an operand of an integer type other than
    /// `SINT` and `INT` goes through `<type>_TO_REAL`, as only those two widen to a `REAL`
    /// implicitly (IEC 61131-3 §6.6.1.6; `docs/IEC_DECISIONS.md`, 2026-07-15).
    fn binary(
        &mut self,
        block: &'a Json,
        operators: &[(&str, &'static str)],
        default: &str,
    ) -> String {
        let op = field(block, "OP");
        let op = if js::truthy(op) {
            js::string(op)
        } else {
            default.to_owned()
        };
        let symbol = operator_symbol(operators, &op, default);
        let types = ["A", "B"].map(|name| self.expression_type(named_input_block(block, &[name])));
        let real = types.iter().any(|ty| ty.as_deref() == Some("REAL"));
        let [left, right] = [("A", &types[0]), ("B", &types[1])].map(|(name, ty)| {
            let code = self.plugged_code(block, name, "0");
            match ty.as_deref() {
                Some(integer)
                    if real
                        && INTEGER_TYPES.contains(&integer)
                        && !matches!(integer, "SINT" | "INT") =>
                {
                    format!("{integer}_TO_REAL({code})")
                }
                _ => code,
            }
        });
        format!("({left} {symbol} {right})")
    }

    /// `IF … ELSIF … ELSE … END_IF;`, with the branches that [`if_shape`] counts; an empty
    /// condition reads FALSE.
    fn if_statement(&mut self, block: &'a Json) -> String {
        let (else_ifs, has_else) = if_shape(block);
        let mut code = String::new();
        for branch in 0..=else_ifs {
            let (conditions, statements) = if branch == 0 {
                (
                    vec!["IF0".to_owned(), "IF".to_owned()],
                    vec!["DO0".to_owned(), "DO".to_owned()],
                )
            } else {
                (vec![format!("IF{branch}")], vec![format!("DO{branch}")])
            };
            let conditions: Vec<&str> = conditions.iter().map(String::as_str).collect();
            let statements: Vec<&str> = statements.iter().map(String::as_str).collect();
            let condition = match named_input_block(block, &conditions) {
                Some(condition) => self.block_code(condition),
                None => "FALSE".to_owned(),
            };
            let statements = match named_input_block(block, &statements) {
                Some(first) => self.statement_chain(first),
                None => Vec::new(),
            };
            let keyword = if branch == 0 { "IF" } else { "\nELSIF" };
            let _ = write!(code, "{keyword} {condition} THEN{}", indented(&statements));
        }
        if has_else {
            let statements = match named_input_block(block, &["ELSE"]) {
                Some(first) => self.statement_chain(first),
                None => Vec::new(),
            };
            let _ = write!(code, "\nELSE{}", indented(&statements));
        }
        code.push_str("\nEND_IF;");
        code
    }

    /// `(A AND B)` or `(A OR B)`. An empty operand does not change the result, as in Blockly's own
    /// generators: it reads TRUE in `AND` and FALSE in `OR`; with both empty the block reads
    /// FALSE.
    fn logic_operation(&mut self, block: &'a Json) -> String {
        let op = field(block, "OP");
        let op = if js::truthy(op) {
            js::string(op)
        } else {
            "AND".to_owned()
        };
        let symbol = operator_symbol(&LOGIC_OPERATORS, &op, "AND");
        let left = plugged_value(block, "A").map(|value| self.block_code(value));
        let right = plugged_value(block, "B").map(|value| self.block_code(value));
        let neutral = if (left.is_none() && right.is_none()) || symbol == "OR" {
            "FALSE"
        } else {
            "TRUE"
        };
        let left = left.unwrap_or_else(|| neutral.to_owned());
        let right = right.unwrap_or_else(|| neutral.to_owned());
        format!("({left} {symbol} {right})")
    }

    /// `FOR v := from TO to BY by DO … END_FOR;`; an empty `FROM` or `TO` reads 0 and an empty
    /// `BY` 1. With `FROM`, `TO` and `BY` numbers it counts as Blockly does: down when `FROM` is
    /// greater than `TO`, by the size of `BY` either way. A `BY` of 0 makes truST fault when the
    /// loop starts (specification 06 §7, rule 7), so that block is a warning and a comment.
    fn for_statement(&mut self, block: &'a Json) -> String {
        let number = |name: &str, empty: f64| match plugged_value(block, name) {
            None => Some(empty),
            Some(value) if value.str_at("type") == Some("math_number") => {
                js::number_from_text(&field_text(value, "NUM", "0"))
            }
            Some(_) => None,
        };
        let (from_number, to_number, by_number) =
            (number("FROM", 0.0), number("TO", 0.0), number("BY", 1.0));
        if by_number == Some(0.0) {
            self.errors.push(format!(
                "A for loop that counts by 0 faults when it starts: {}",
                js::string(block.get("id"))
            ));
            return "(* A for loop that counts by 0 faults when it starts *)".to_owned();
        }
        let variable = self.variable_name(field(block, "VAR"));
        let from = self.plugged_code(block, "FROM", "0");
        let to = self.plugged_code(block, "TO", "0");
        let by = match (from_number, to_number, by_number) {
            (Some(from), Some(to), Some(by)) => {
                let step = number_text(by.abs());
                if from <= to {
                    step
                } else {
                    format!("-{step}")
                }
            }
            _ => self.plugged_code(block, "BY", "1"),
        };
        self.loop_depth += 1;
        let statements = match named_input_block(block, &["DO"]) {
            Some(first) => self.statement_chain(first),
            None => Vec::new(),
        };
        self.loop_depth -= 1;
        format!(
            "FOR {variable} := {from} TO {to} BY {by} DO{}\nEND_FOR;",
            indented(&statements)
        )
    }

    /// `EXIT;` for `BREAK` and `CONTINUE;` for `CONTINUE` inside a loop; outside one the block is a
    /// warning and a comment.
    fn flow_statement(&mut self, block: &'a Json) -> String {
        let statement = if field_text(block, "FLOW", "BREAK") == "CONTINUE" {
            "CONTINUE"
        } else {
            "EXIT"
        };
        if self.loop_depth == 0 {
            self.errors.push(format!(
                "{statement} outside a loop: {}",
                js::string(block.get("id"))
            ));
            return format!("(* {statement} outside a loop *)");
        }
        format!("{statement};")
    }

    /// A pre-tested loop: Blockly's `UNTIL` mode is also tested before each pass, so it is a
    /// `WHILE` with the condition negated (not a `REPEAT`).
    fn while_statement(&mut self, block: &'a Json) -> String {
        let condition = match named_input_block(block, &["BOOL"]) {
            Some(condition) => self.block_code(condition),
            None => "FALSE".to_owned(),
        };
        let mode = field(block, "MODE");
        let mode = if js::truthy(mode) {
            js::string(mode).to_uppercase()
        } else {
            "WHILE".to_owned()
        };
        let condition = if mode == "UNTIL" {
            format!("NOT ({condition})")
        } else {
            condition
        };
        self.loop_depth += 1;
        let statements = match named_input_block(block, &["DO"]) {
            Some(first) => self.statement_chain(first),
            None => Vec::new(),
        };
        self.loop_depth -= 1;
        format!("WHILE {condition} DO{}\nEND_WHILE;", indented(&statements))
    }
}
