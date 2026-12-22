//! Source operations for specification 53 §§4.1–4.2. No target spelling, compiler
//! indices or target layout. A block with a gap has no usable statement list.

use serde::{Deserialize, Serialize};

/// Half-open UTF-8 byte range in the enclosing block's file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Span {
    pub start: u32,
    pub end: u32,
}

/// One unqualified project global of the reference application's DINT subset.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedDint {
    pub name: String,
    pub file: String,
    pub span: Span,
    pub initial: i32,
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

/// The existing scalar spelling stays unchanged. A nested instance names
/// its block definition, while its owning field identifies its storage.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum FieldType {
    Scalar(Scalar),
    Instance { block: String },
}

/// All three field kinds live in the enclosing instance. The described
/// subset has default initialization and no explicit retention qualifiers.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Field {
    pub name: String,
    pub ty: FieldType,
    pub storage: Storage,
    pub span: Span,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Input {
    pub parameter: String,
    pub value: Expression,
    pub span: Span,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Statement {
    WriteGlobal {
        global: String,
        target_span: Span,
        value: Expression,
        span: Span,
    },
    Call {
        instance: String,
        inputs: Vec<Input>,
        span: Span,
    },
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

/// Pure operands appear in evaluation order. Calls are separate statements.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Expression {
    pub ty: Scalar,
    pub span: Span,
    pub operation: Operation,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Operation {
    ReadGlobal {
        global: String,
    },
    Output {
        instance: String,
        field: String,
    },
    Greater {
        left: Box<Expression>,
        right: Box<Expression>,
    },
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
