use indexmap::IndexMap;
use smol_str::SmolStr;

use crate::io::IoAddress;
use crate::task::ProgramDef;
use crate::value::Duration;
use trust_syntax::syntax::{SyntaxKind, SyntaxNode};

use super::super::lower::{
    const_duration_from_node, const_int_from_node, lower_expr_with_context,
    resolve_initializer_enum_variant,
};
use super::super::types::CompileError;
use super::super::util::{
    collect_using_directives, extract_name_from_expr, is_expression_kind, namespace_qualified_name,
    node_text,
};
use super::lower_type_ref;
use super::model::{
    AccessDecl, AccessPart, AccessPath, ConfigInit, ConfigModel, ConnectionEnd, FbTaskBinding,
    GlobalInit, LoweringContext, LoweringInputs, ProgramConnection, ProgramInstanceConfig,
};
use super::name_scopes::NameScopes;
use super::vars::{
    declares_hidden, declares_no_exit, declares_noinit, lower_init_args, parse_var_decl,
    var_block_kind, var_block_qualifiers, VarBlockKind,
};

include!("config/entry.rs");
include!("config/globals_access.rs");
include!("config/access_path.rs");
include!("config/tasks_programs.rs");
include!("config/resolve.rs");

pub(crate) fn lower_root_global_var_blocks(
    node: &SyntaxNode,
    registry: &mut trust_hir::types::TypeRegistry,
    inputs: &mut LoweringInputs<'_>,
) -> Result<Vec<GlobalInit>, CompileError> {
    let mut ctx = inputs.context(registry, node);
    let globals = lower_root_global_var_blocks_in_scope(node, &mut ctx)?;
    inputs.compile_time_consts = ctx.compile_time_consts.clone();
    Ok(globals)
}

fn lower_root_global_var_blocks_in_scope(
    node: &SyntaxNode,
    ctx: &mut LoweringContext<'_>,
) -> Result<Vec<GlobalInit>, CompileError> {
    let mut globals = Vec::new();
    for child in node.children() {
        match child.kind() {
            SyntaxKind::VarBlock => {
                if !matches!(var_block_kind(&child)?, VarBlockKind::Global) {
                    continue;
                }
                let saved_using = ctx.using.clone();
                let saved_scopes = ctx.scopes.clone();
                ctx.using = collect_using_directives(&child);
                ctx.scopes = NameScopes::around(&child);
                let lowered = lower_global_var_block(&child, ctx)?;
                ctx.using = saved_using;
                ctx.scopes = saved_scopes;
                globals.extend(lowered);
            }
            SyntaxKind::Namespace => {
                globals.extend(lower_root_global_var_blocks_in_scope(&child, ctx)?);
            }
            _ => {}
        }
    }
    Ok(globals)
}
