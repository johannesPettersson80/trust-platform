//! Render the checked scalar operations. Record offsets while appending final bytes.

use std::collections::BTreeSet;
use std::fmt::Write;

use super::ports::Interface;
use super::{body, claim, find, gap, name, Gap};
use crate::body::{
    Block, Expression, Field, FieldType, Operation, Scalar, SharedDint, Statement, Storage,
};
use crate::origins::Document;

const ATTRIBUTES: &str = "{ S7_Optimized_Access := 'TRUE' }\r\nVERSION : 0.1\r\n";

fn database(object: &str) -> Document {
    let mut file = Document::new("scl", object, "db");
    let _ = write!(
        file.text,
        "DATA_BLOCK \"{object}\"\r\n{ATTRIBUTES}NON_RETAIN\r\n"
    );
    file
}

pub(super) fn shared(values: &[SharedDint]) -> Document {
    let mut file = database("DB_Shared");
    file.text.push_str("VAR\r\n");
    for var in values {
        let start = file.text.len();
        let _ = write!(file.text, "    {} : DInt := {};", var.name, var.initial);
        file.mark(start, &var.file, var.span);
        file.text.push_str("\r\n");
    }
    file.text.push_str("END_VAR\r\nBEGIN\r\nEND_DATA_BLOCK\r\n");
    file
}

pub(super) fn instance(object: &str, program: &str) -> Document {
    let mut file = database(object);
    let _ = write!(file.text, "\"FB_{program}\"\r\nBEGIN\r\nEND_DATA_BLOCK\r\n");
    file
}

pub(super) fn block(
    source: &Block,
    object: &str,
    ports: &Interface,
    globals: &BTreeSet<String>,
    blocks: &[Block],
) -> Result<Document, Gap> {
    let (fields, statements) = body(source)?;
    let mut file = Document::new("scl", object, "scl");
    let _ = write!(file.text, "FUNCTION_BLOCK \"{object}\"\r\n{ATTRIBUTES}");
    let mut names = BTreeSet::new();
    for (role, label) in [
        (Storage::Input, "VAR_INPUT"),
        (Storage::Output, "VAR_OUTPUT"),
        (Storage::Instance, "VAR"),
    ] {
        let mut opened = false;
        for field in fields {
            if ports.get(&field.name).copied().unwrap_or(field.storage) != role {
                continue;
            }
            if !opened {
                file.text.push_str(label);
                file.text.push_str("\r\n");
                opened = true;
            }
            claim(&mut names, &field.name)?;
            let ty = match &field.ty {
                FieldType::Scalar(Scalar::Bool) => "Bool".to_owned(),
                FieldType::Scalar(Scalar::Dint) => "DInt".to_owned(),
                FieldType::Instance { block } => format!("\"{}\"", name(block)?),
            };
            file.text.push_str("    ");
            file.token(&field.name, &source.file, field.span);
            let _ = write!(file.text, " : {ty};\r\n");
        }
        if opened {
            file.text.push_str("END_VAR\r\n");
        }
    }
    file.text.push_str("BEGIN\r\n");
    let context = Context {
        source: &source.file,
        ports,
        globals,
        fields,
        blocks,
    };
    context.statements(&mut file, statements, "    ")?;
    // Check the final map so even a deeply nested operand in a saved
    // preview cannot redirect a diagnostic to another block in this file.
    if source.span.start >= source.span.end
        || file.origins.iter().any(|origin| {
            let span = origin.source;
            span.start >= span.end || span.start < source.span.start || span.end > source.span.end
        })
    {
        return Err(gap(&source.name, "invalid_source_range"));
    }
    file.text.push_str("END_FUNCTION_BLOCK\r\n");
    Ok(file)
}

struct Context<'a> {
    source: &'a str,
    ports: &'a Interface,
    globals: &'a BTreeSet<String>,
    fields: &'a [Field],
    blocks: &'a [Block],
}

fn field<'a>(fields: &'a [Field], id: &str) -> Result<&'a Field, Gap> {
    fields
        .iter()
        .find(|f| f.name.eq_ignore_ascii_case(id))
        .ok_or_else(|| gap(id, "missing_field"))
}

impl Context<'_> {
    fn child(&self, id: &str) -> Result<&[Field], Gap> {
        let FieldType::Instance { block } = &field(self.fields, id)?.ty else {
            return Err(gap(id, "expected_instance"));
        };
        Ok(body(find(self.blocks, block)?)?.0)
    }

    fn global(&self, id: &str) -> Result<String, Gap> {
        if !self.globals.contains(&id.to_ascii_uppercase()) {
            return Err(gap(id, "missing_shared_dint"));
        }
        Ok(format!("\"DB_Shared\".{}", name(id)?))
    }

    fn statements(
        &self,
        file: &mut Document,
        statements: &[Statement],
        indent: &str,
    ) -> Result<(), Gap> {
        for statement in statements {
            file.text.push_str(indent);
            let start = file.text.len();
            let span = match statement {
                Statement::Assign {
                    target,
                    target_span,
                    value,
                    span,
                } => {
                    let destination = field(self.fields, target)?;
                    if self
                        .ports
                        .get(&destination.name)
                        .copied()
                        .unwrap_or(destination.storage)
                        == Storage::Input
                    {
                        return Err(gap(target, "write_to_input"));
                    }
                    if destination.ty != FieldType::Scalar(value.ty) {
                        return Err(gap(target, "field_type_mismatch"));
                    }
                    file.token(&format!("#{}", name(target)?), self.source, *target_span);
                    file.text.push_str(" := ");
                    self.expression(file, value)?;
                    span
                }
                Statement::WriteGlobal {
                    global,
                    target_span,
                    value,
                    span,
                } => {
                    if value.ty != Scalar::Dint {
                        return Err(gap(global, "field_type_mismatch"));
                    }
                    file.token(&self.global(global)?, self.source, *target_span);
                    file.text.push_str(" := ");
                    self.expression(file, value)?;
                    span
                }
                Statement::Call {
                    instance,
                    inputs,
                    span,
                } => {
                    let child = self.child(instance)?;
                    let mut seen = BTreeSet::new();
                    let _ = write!(file.text, "#{}(", name(instance)?);
                    for (i, input) in inputs.iter().enumerate() {
                        let port = field(child, &input.parameter)?;
                        if port.storage != Storage::Input
                            || port.ty != FieldType::Scalar(input.value.ty)
                            || !seen.insert(&port.name)
                        {
                            return Err(gap(&input.parameter, "invalid_actual"));
                        }
                        if i != 0 {
                            file.text.push_str(", ");
                        }
                        let arg = file.text.len();
                        file.text.push_str(name(&input.parameter)?);
                        file.text.push_str(" := ");
                        self.expression(file, &input.value)?;
                        file.mark(arg, self.source, input.span);
                    }
                    if child
                        .iter()
                        .any(|port| port.storage == Storage::Input && !seen.contains(&port.name))
                    {
                        return Err(gap(instance, "omitted_input"));
                    }
                    file.text.push(')');
                    span
                }
                Statement::If {
                    condition,
                    then,
                    span,
                } => {
                    if condition.ty != Scalar::Bool {
                        return Err(gap(self.source, "operand_type_mismatch"));
                    }
                    file.text.push_str("IF ");
                    self.expression(file, condition)?;
                    file.text.push_str(" THEN\r\n");
                    self.statements(file, then, &format!("{indent}    "))?;
                    file.text.push_str(indent);
                    file.text.push_str("END_IF");
                    span
                }
            };
            file.text.push(';');
            file.mark(start, self.source, *span);
            file.text.push_str("\r\n");
        }
        Ok(())
    }

    fn expression(&self, file: &mut Document, value: &Expression) -> Result<(), Gap> {
        let start = file.text.len();
        let mismatch = || gap(self.source, "operand_type_mismatch");
        match &value.operation {
            Operation::Read { field: id } => {
                if field(self.fields, id)?.ty != FieldType::Scalar(value.ty) {
                    return Err(gap(id, "field_type_mismatch"));
                }
                let _ = write!(file.text, "#{}", name(id)?);
            }
            Operation::ReadGlobal { global } => {
                if value.ty != Scalar::Dint {
                    return Err(mismatch());
                }
                file.text.push_str(&self.global(global)?);
            }
            Operation::Output {
                instance,
                field: id,
            } => {
                let port = field(self.child(instance)?, id)?;
                if port.storage != Storage::Output || port.ty != FieldType::Scalar(value.ty) {
                    return Err(gap(id, "invalid_output"));
                }
                let _ = write!(file.text, "#{}.{}", name(instance)?, name(id)?);
            }
            Operation::Dint { value: literal } => {
                if value.ty != Scalar::Dint {
                    return Err(mismatch());
                }
                let _ = write!(file.text, "DINT#{literal}");
            }
            Operation::Not { operand } => {
                if value.ty != Scalar::Bool || operand.ty != Scalar::Bool {
                    return Err(mismatch());
                }
                file.text.push_str("NOT (");
                self.expression(file, operand)?;
                file.text.push(')');
            }
            Operation::Add { left, right }
            | Operation::And { left, right }
            | Operation::Greater { left, right } => {
                let (op, operand, result) = match value.operation {
                    Operation::Add { .. } => (" + ", Scalar::Dint, Scalar::Dint),
                    Operation::And { .. } => (" AND ", Scalar::Bool, Scalar::Bool),
                    _ => (" > ", Scalar::Dint, Scalar::Bool),
                };
                if value.ty != result || left.ty != operand || right.ty != operand {
                    return Err(mismatch());
                }
                file.text.push('(');
                self.expression(file, left)?;
                file.text.push_str(op);
                self.expression(file, right)?;
                file.text.push(')');
            }
        }
        file.mark(start, self.source, value.span);
        Ok(())
    }
}
