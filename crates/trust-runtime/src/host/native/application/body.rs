//! Project the counter subset from the same checked sources as native
//! emission. Keep symbol IDs local to one source's analysis (53 §4.1).

mod calls;
pub(super) mod shared;

use trust_hir::{SymbolId, Type, TypeId};
use trust_syntax::syntax::{SyntaxKind as K, SyntaxNode};
use trust_tia::body::{
    Block, Body, Expression, Field, FieldType, Operation, Scalar, Span, Statement, Storage,
};

use crate::native::front::{first_token_start, last_token_end, Front, Source};
use crate::native::lower::{ident_of, operator};

pub(super) fn function_blocks(front: &Front) -> anyhow::Result<Vec<Block>> {
    project(front, K::FunctionBlock, &[], &[])
}

pub(super) fn programs(
    front: &Front,
    blocks: &[Block],
    globals: &[shared::Global],
) -> anyhow::Result<Vec<Block>> {
    project(front, K::Program, blocks, globals)
}

fn project(
    front: &Front,
    kind: K,
    definitions: &[Block],
    globals: &[shared::Global],
) -> anyhow::Result<Vec<Block>> {
    let mut blocks = Vec::new();
    for source in &front.sources {
        for node in source.root.descendants().filter(|n| n.kind() == kind) {
            let name = crate::harness::qualified_pou_name(&node)
                .map_err(|_| anyhow::anyhow!("{}: missing POU name", source.at(&node)))?;
            let body = describe(source, &node, &name, definitions, globals).unwrap_or_else(|gap| {
                Body::Unsupported {
                    reason: gap.reason.into(),
                    span: gap.span,
                }
            });
            blocks.push(Block {
                name: name.into(),
                file: source.label.clone(),
                span: span(&node),
                body,
            });
        }
    }
    Ok(blocks)
}

fn span(node: &SyntaxNode) -> Span {
    Span {
        start: first_token_start(node),
        end: last_token_end(node),
    }
}

struct Gap {
    reason: &'static str,
    span: Span,
}

fn gap(node: &SyntaxNode, reason: &'static str) -> Gap {
    Gap {
        reason,
        span: span(node),
    }
}

fn describe(
    source: &Source,
    node: &SyntaxNode,
    name: &str,
    definitions: &[Block],
    globals: &[shared::Global],
) -> Result<Body, Gap> {
    let symbols = &source.analysis.symbols;
    let owner = symbols
        .resolve_global_or_qualified_name(name)
        .ok_or_else(|| gap(node, "unresolved_block"))?;
    let mut fields = Vec::new();
    // A pragma is trivia to the parser, but can change initialization.
    if let Some(token) = node
        .descendants_with_tokens()
        .find(|t| t.kind() == K::Pragma)
    {
        return Err(Gap {
            reason: "block_attribute",
            span: Span {
                start: token.text_range().start().into(),
                end: token.text_range().end().into(),
            },
        });
    }
    let mut statements = Vec::new();
    for child in node.children() {
        match child.kind() {
            K::Name => {}
            K::VarBlock => fields.extend(declarations(source, owner, &child, definitions)?),
            K::StmtList => {
                let context = Context {
                    source,
                    fields: &fields,
                    definitions,
                    globals,
                };
                statements = context.statements(child.children())?;
            }
            _ => return Err(gap(&child, "block_member")),
        }
    }
    Ok(Body::Described {
        fields: fields.into_iter().map(|(_, field)| field).collect(),
        statements,
    })
}

fn declarations(
    source: &Source,
    owner: SymbolId,
    section: &SyntaxNode,
    definitions: &[Block],
) -> Result<Vec<(SymbolId, Field)>, Gap> {
    let storage = match operator(section) {
        Some(K::KwVarInput) => Storage::Input,
        Some(K::KwVarOutput) => Storage::Output,
        Some(K::KwVar) => Storage::Instance,
        _ => return Err(gap(section, "storage")),
    };
    if section.children_with_tokens().any(|t| {
        !t.kind().is_trivia()
            && !matches!(
                t.kind(),
                K::KwVarInput | K::KwVarOutput | K::KwVar | K::VarDecl | K::KwEndVar
            )
    }) {
        return Err(gap(section, "storage_qualifier"));
    }
    let symbols = &source.analysis.symbols;
    let mut fields = Vec::new();
    for decl in section.children() {
        for part in decl.children() {
            match part.kind() {
                K::TypeRef => continue,
                K::Name => {}
                _ => return Err(gap(&part, "field_declaration")),
            }
            let symbol = symbols
                .resolve_child_symbol(owner, &ident_of(&part))
                .and_then(|id| symbols.get(id))
                .ok_or_else(|| gap(&part, "unresolved_field"))?;
            if symbol.direct_address.is_some()
                || symbol.edge_qualifier.is_some()
                || symbol.is_constant
            {
                return Err(gap(&decl, "field_qualifier"));
            }
            let ty = match symbol.type_id {
                TypeId::BOOL => FieldType::Scalar(Scalar::Bool),
                TypeId::DINT => FieldType::Scalar(Scalar::Dint),
                id if storage == Storage::Instance && !definitions.is_empty() => {
                    let Some(Type::FunctionBlock { name }) = symbols.type_by_id(id) else {
                        return Err(gap(&decl, "field_type"));
                    };
                    let definition = definitions
                        .iter()
                        .find(|b| b.name.eq_ignore_ascii_case(name))
                        .ok_or_else(|| gap(&decl, "unresolved_block"))?;
                    if !matches!(definition.body, Body::Described { .. }) {
                        return Err(gap(&decl, "unsupported_block"));
                    }
                    FieldType::Instance {
                        block: definition.name.clone(),
                    }
                }
                _ => return Err(gap(&decl, "field_type")),
            };
            fields.push((
                symbol.id,
                Field {
                    name: symbol.name.to_string(),
                    storage,
                    ty,
                    span: span(&part),
                },
            ));
        }
    }
    Ok(fields)
}

struct Context<'a> {
    source: &'a Source,
    fields: &'a [(SymbolId, Field)],
    definitions: &'a [Block],
    globals: &'a [shared::Global],
}

impl Context<'_> {
    fn statements(&self, nodes: impl Iterator<Item = SyntaxNode>) -> Result<Vec<Statement>, Gap> {
        // The delimiter following END_IF is a separate empty statement.
        // Reject unrecognized branches rather than filtering to known operations.
        nodes
            .filter(|node| node.kind() != K::EmptyStmt)
            .map(|stmt| self.statement(&stmt))
            .collect()
    }

    fn field(&self, node: &SyntaxNode) -> Result<&Field, Gap> {
        // A legacy #name can bind a global. Require the exact declaration.
        let binding = self.source.symbol_of(node);
        self.fields
            .iter()
            .find(|(id, _)| Some(*id) == binding && node.kind() == K::NameRef)
            .map(|(_, field)| field)
            .ok_or_else(|| gap(node, "nonlocal_operand"))
    }

    fn statement(&self, node: &SyntaxNode) -> Result<Statement, Gap> {
        let mut children = node.children();
        match node.kind() {
            K::ExprStmt => self.call(node),
            K::AssignStmt if operator(node) == Some(K::Assign) => {
                let target = children.next().ok_or_else(|| gap(node, "assignment"))?;
                let value = children.next().ok_or_else(|| gap(node, "assignment"))?;
                if let Some(global) = self.shared(&target) {
                    return Ok(Statement::WriteGlobal {
                        global: global.into(),
                        target_span: span(&target),
                        value: self.expression(&value, Scalar::Dint)?,
                        span: span(node),
                    });
                }
                let field = self.field(&target)?;
                let FieldType::Scalar(ty) = field.ty else {
                    return Err(gap(&target, "instance_assignment"));
                };
                Ok(Statement::Assign {
                    target: field.name.clone(),
                    target_span: span(&target),
                    value: self.expression(&value, ty)?,
                    span: span(node),
                })
            }
            K::IfStmt => {
                let condition = children.next().ok_or_else(|| gap(node, "condition"))?;
                Ok(Statement::If {
                    condition: self.expression(&condition, Scalar::Bool)?,
                    then: self.statements(children)?,
                    span: span(node),
                })
            }
            _ => Err(gap(node, "statement")),
        }
    }

    fn expression(&self, node: &SyntaxNode, ty: Scalar) -> Result<Expression, Gap> {
        let mut children = node.children();
        let mut operand = |expected| {
            let part = children.next().ok_or_else(|| gap(node, "operand"))?;
            self.expression(&part, expected).map(Box::new)
        };
        let operation = match node.kind() {
            K::FieldExpr => self.output(node, ty)?,
            K::NameRef => {
                if let Some(global) = self.shared(node) {
                    if ty != Scalar::Dint {
                        return Err(gap(node, "implicit_conversion"));
                    }
                    Operation::ReadGlobal {
                        global: global.into(),
                    }
                } else {
                    let field = self.field(node)?;
                    if field.ty != FieldType::Scalar(ty) {
                        return Err(gap(node, "implicit_conversion"));
                    }
                    Operation::Read {
                        field: field.name.clone(),
                    }
                }
            }
            K::Literal if ty == Scalar::Dint && operator(node) == Some(K::IntLiteral) => {
                let value = ident_of(node)
                    .parse()
                    .map_err(|_| gap(node, "integer_literal"))?;
                Operation::Dint { value }
            }
            K::UnaryExpr
                if ty == Scalar::Bool
                    && operator(node) == Some(K::KwNot)
                    && self.source.type_of(node) == Some(TypeId::BOOL) =>
            {
                Operation::Not {
                    operand: operand(ty)?,
                }
            }
            K::BinaryExpr => match (ty, self.source.type_of(node), operator(node)) {
                (Scalar::Bool, Some(TypeId::BOOL), Some(K::Gt))
                    if node
                        .children()
                        .any(|part| self.source.type_of(&part) == Some(TypeId::DINT)) =>
                {
                    Operation::Greater {
                        left: operand(Scalar::Dint)?,
                        right: operand(Scalar::Dint)?,
                    }
                }
                (Scalar::Bool, Some(TypeId::BOOL), Some(K::KwAnd | K::Ampersand)) => {
                    Operation::And {
                        left: operand(ty)?,
                        right: operand(ty)?,
                    }
                }
                (Scalar::Dint, Some(TypeId::DINT), Some(K::Plus)) => Operation::Add {
                    left: operand(ty)?,
                    right: operand(ty)?,
                },
                _ => return Err(gap(node, "binary_operation")),
            },
            _ => return Err(gap(node, "expression")),
        };
        Ok(Expression {
            ty,
            span: span(node),
            operation,
        })
    }
}
