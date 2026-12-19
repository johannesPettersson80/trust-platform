//! A call acts on one local instance. Keep the receiver distinct from the
//! block definition and resolve each formal against that definition (53 §4.2).

use super::{
    gap, ident_of, span, Body, Context, Field, FieldType, Gap, Operation, Scalar, Statement,
    Storage, SyntaxNode, K,
};
use trust_tia::body::Input;

impl Context<'_> {
    fn instance(&self, receiver: &SyntaxNode) -> Result<(&str, &[Field]), Gap> {
        let target = self.field(receiver)?;
        let FieldType::Instance { block } = &target.ty else {
            return Err(gap(receiver, "instance"));
        };
        let definition = self
            .definitions
            .iter()
            .find(|def| def.name == *block)
            .ok_or_else(|| gap(receiver, "unresolved_block"))?;
        let Body::Described { fields, .. } = &definition.body else {
            return Err(gap(receiver, "unsupported_block"));
        };
        Ok((&target.name, fields))
    }

    pub(super) fn call(&self, statement: &SyntaxNode) -> Result<Statement, Gap> {
        let call = statement
            .children()
            .next()
            .filter(|n| n.kind() == K::CallExpr)
            .ok_or_else(|| gap(statement, "statement"))?;
        let mut children = call.children();
        let receiver = children.next().ok_or_else(|| gap(&call, "instance"))?;
        let (instance, fields) = self.instance(&receiver)?;
        let args = children
            .next()
            .filter(|n| n.kind() == K::ArgList)
            .ok_or_else(|| gap(&call, "arguments"))?;
        let mut inputs = Vec::<Input>::new();
        for arg in args.children() {
            // Positional, output and omitted arguments have different state
            // effects. An unrepresented form must invalidate the entire body.
            if arg.kind() != K::Arg || super::operator(&arg) != Some(K::Assign) {
                return Err(gap(&arg, "argument_form"));
            }
            let mut parts = arg.children();
            let formal = parts
                .next()
                .filter(|n| n.kind() == K::Name)
                .ok_or_else(|| gap(&arg, "argument_form"))?;
            let actual = parts.next().ok_or_else(|| gap(&arg, "argument_form"))?;
            let name = ident_of(&formal);
            let input = fields
                .iter()
                .find(|f| f.storage == Storage::Input && f.name.eq_ignore_ascii_case(&name))
                .ok_or_else(|| gap(&formal, "input_binding"))?;
            let FieldType::Scalar(ty) = input.ty else {
                return Err(gap(&formal, "input_type"));
            };
            if inputs.iter().any(|binding| binding.parameter == input.name) {
                return Err(gap(&formal, "duplicate_input"));
            }
            inputs.push(Input {
                parameter: input.name.clone(),
                value: self.expression(&actual, ty)?,
                span: span(&arg),
            });
        }
        if inputs.len()
            != fields
                .iter()
                .filter(|f| f.storage == Storage::Input)
                .count()
        {
            return Err(gap(&args, "omitted_input"));
        }
        Ok(Statement::Call {
            instance: instance.into(),
            inputs,
            span: span(statement),
        })
    }

    pub(super) fn output(&self, node: &SyntaxNode, expected: Scalar) -> Result<Operation, Gap> {
        let mut children = node.children();
        let receiver = children.next().ok_or_else(|| gap(node, "instance"))?;
        let (instance, fields) = self.instance(&receiver)?;
        let member = children.next().ok_or_else(|| gap(node, "output_binding"))?;
        let name = ident_of(&member);
        let field = fields
            .iter()
            .find(|f| f.storage == Storage::Output && f.name.eq_ignore_ascii_case(&name))
            .ok_or_else(|| gap(&member, "output_binding"))?;
        if field.ty != FieldType::Scalar(expected) {
            return Err(gap(node, "implicit_conversion"));
        }
        Ok(Operation::Output {
            instance: instance.into(),
            field: field.name.clone(),
        })
    }
}
