//! Small evaluators for non-executor helper flows.

#![allow(missing_docs)]

mod const_expr;
mod integer_operands;
mod storage_api;
mod storage_context;
mod storage_expr;
mod storage_lvalue;

pub(crate) use const_expr::eval_const_expr_with_resolver_and_registry;
pub(crate) use storage_api::eval_storage_expr_with_stdlib;
pub(crate) use storage_api::{read_storage_lvalue, write_storage_lvalue};
pub(crate) use storage_expr::array_repeat_group;
