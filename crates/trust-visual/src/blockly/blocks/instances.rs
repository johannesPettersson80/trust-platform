//! The `timer_ton` and `counter_ctu` blocks (specification 17 §3.3): each calls the instance of
//! the standard function block `TON` or `CTU` that its `NAME` names, and copies the instance's
//! `Q` into the variable its `Q` field chooses. The companion declares each instance once, after
//! the variables.

use super::{field, field_text, plugged_value, Converter, INTEGER_TYPES};
use crate::js;
use crate::naming::{comment_text, is_st_identifier};
use crate::Json;

/// A standard function block that a block calls an instance of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Standard {
    /// The on-delay timer (IEC 61131-3 §6.6.3.5.5, Table 46).
    Ton,
    /// The up-counter (IEC 61131-3 §6.6.3.5.4, Table 45).
    Ctu,
}

impl Standard {
    /// The function block's type name.
    pub(super) fn type_name(self) -> &'static str {
        match self {
            Self::Ton => "TON",
            Self::Ctu => "CTU",
        }
    }
}

impl<'a> Converter<'a> {
    /// The call of the instance that the block names and the copy of its `Q`; a comment and a
    /// warning when the name cannot name that instance.
    pub(super) fn instance_call(&mut self, block: &'a Json, standard: Standard) -> String {
        let name = field_text(block, "NAME", "").trim().to_owned();
        if let Some(problem) = self.instance_problem(&name, standard) {
            let comment = format!("(* {} *)", comment_text(&problem));
            self.errors.push(problem);
            return comment;
        }
        if !self
            .instances
            .iter()
            .any(|(known, _)| known.eq_ignore_ascii_case(&name))
        {
            self.instances.push((name.clone(), standard));
        }
        let arguments = match standard {
            Standard::Ton => {
                let input = self.plugged_code(block, "IN", "FALSE");
                let preset = self.preset_time(block);
                format!("IN := {input}, PT := {preset}")
            }
            Standard::Ctu => {
                let up = self.plugged_code(block, "CU", "FALSE");
                let reset = self.plugged_code(block, "R", "FALSE");
                let preset = self.preset_count(block);
                format!("CU := {up}, R := {reset}, PV := {preset}")
            }
        };
        let output = self.variable_name(field(block, "Q"));
        format!("{name}({arguments});\n{output} := {name}.Q;")
    }

    /// Why `name` cannot name an instance of `standard`: it is no identifier (IEC 61131-3 §6.1.2,
    /// and no keyword), a variable has it, or an instance of the other function block has it.
    /// Identifiers compare without case, as §6.1.2 has them.
    fn instance_problem(&self, name: &str, standard: Standard) -> Option<String> {
        let kind = standard.type_name();
        if !is_st_identifier(name) {
            return Some(format!(
                "The {kind} block's name is no identifier: '{name}'"
            ));
        }
        if self
            .variables
            .iter()
            .any(|(variable, _)| variable.eq_ignore_ascii_case(name))
        {
            return Some(format!(
                "The {kind} block's name {name} is also a variable's name"
            ));
        }
        if self.is_procedure_name(name) {
            return Some(format!(
                "The {kind} block's name {name} is also a procedure's name"
            ));
        }
        self.instances
            .iter()
            .find(|(known, other)| known.eq_ignore_ascii_case(name) && *other != standard)
            .map(|(_, other)| {
                format!(
                    "The {kind} block's name {name} already names a {}",
                    other.type_name()
                )
            })
    }

    /// The `PT` of a `timer_ton`, in milliseconds (specification 17 §3.3): a whole number of 0 or
    /// more as a `TIME` literal, a negative number `T#0ms`, as a TON reads a negative preset as
    /// zero; any other value through `<type>_TO_DWORD` and `DWORD_TO_TIME`, a signed or `REAL`
    /// one held at 0 or more by `MAX`, and a `REAL` one rounded to a `DINT` first, because
    /// `REAL_TO_DWORD` transfers its bits (specification 07 §2.3).
    fn preset_time(&mut self, block: &'a Json) -> String {
        let Some(value) = plugged_value(block, "PT") else {
            return "T#0ms".to_owned();
        };
        if value.str_at("type") == Some("math_number") {
            let number = field_text(value, "NUM", "0");
            if number.bytes().all(|byte| byte.is_ascii_digit()) {
                return format!("T#{number}ms");
            }
            // A TON reads a negative preset as zero.
            if js::number_from_text(&number).is_some_and(|number| number < 0.0) {
                return "T#0ms".to_owned();
            }
        }
        let ty = self.expression_type(Some(value));
        let code = self.block_code(value);
        match ty.as_deref() {
            Some("REAL") => format!("DWORD_TO_TIME(DINT_TO_DWORD(MAX(REAL_TO_DINT({code}), 0)))"),
            Some(unsigned @ ("USINT" | "UINT" | "UDINT" | "ULINT")) => {
                format!("DWORD_TO_TIME({unsigned}_TO_DWORD({code}))")
            }
            Some(signed) if INTEGER_TYPES.contains(&signed) => {
                format!("DWORD_TO_TIME({signed}_TO_DWORD(MAX({code}, 0)))")
            }
            _ => format!("DWORD_TO_TIME(INT_TO_DWORD(MAX({code}, 0)))"),
        }
    }

    /// The `PV` of a `counter_ctu`, an `INT`: a value of another integer type through its
    /// `<type>_TO_INT`, a `REAL` one rounded by `REAL_TO_INT`.
    fn preset_count(&mut self, block: &'a Json) -> String {
        let Some(value) = plugged_value(block, "PV") else {
            return "0".to_owned();
        };
        let ty = self.expression_type(Some(value));
        let code = self.block_code(value);
        match ty.as_deref() {
            Some("REAL") => format!("REAL_TO_INT({code})"),
            Some(other) if other != "INT" && INTEGER_TYPES.contains(&other) => {
                format!("{other}_TO_INT({code})")
            }
            _ => code,
        }
    }
}
