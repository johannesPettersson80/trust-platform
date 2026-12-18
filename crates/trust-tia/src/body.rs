//! Source operations for specification 53 §4.1. No target spelling, compiler
//! indices or target layout. A block with a gap has no usable statement list.

use serde::{Deserialize, Serialize};

/// Half-open UTF-8 byte range in the enclosing block's file.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Span {
    pub start: u32,
    pub end: u32,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Block {
    pub name: String,
    pub file: String,
    pub span: Span,
    pub body: Body,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Body {
    Described {
        fields: Vec<Field>,
        statements: Vec<Statement>,
    },
    Unsupported {
        reason: String,
        span: Span,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Scalar {
    Bool,
    Dint,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Storage {
    Input,
    Output,
    Instance,
}

/// All three field kinds live in the enclosing FB instance. The described
/// subset has default initialization and no explicit retention qualifiers.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Field {
    pub name: String,
    pub ty: Scalar,
    pub storage: Storage,
    pub span: Span,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Statement {
    Assign {
        target: String,
        target_span: Span,
        value: Expression,
        span: Span,
    },
    If {
        condition: Expression,
        then: Vec<Statement>,
        span: Span,
    },
}

/// Pure operands appear in evaluation order. Only assignment writes state.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Expression {
    pub ty: Scalar,
    pub span: Span,
    pub operation: Operation,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Operation {
    Read {
        field: String,
    },
    Dint {
        value: i32,
    },
    Not {
        operand: Box<Expression>,
    },
    And {
        left: Box<Expression>,
        right: Box<Expression>,
    },
    Add {
        left: Box<Expression>,
        right: Box<Expression>,
    },
}
