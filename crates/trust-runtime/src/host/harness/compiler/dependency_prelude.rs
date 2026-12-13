use smol_str::SmolStr;
use trust_hir::db::{FileId, SemanticDatabase};
use trust_syntax::syntax::{SyntaxKind, SyntaxNode};

use crate::debug::SourceLocation;
use crate::value::DateTimeProfile;

use super::super::lower::{lower_expr_with_context, resolve_initializer_enum_variant};
use super::super::types::CompileError;
use super::super::util::{collect_using_directives, namespace_qualified_name};
use super::model::{CompileTimeConsts, LoweringContext};
use super::name_scopes::NameScopes;
use super::types::lower_type_ref;
use super::vars::{parse_var_decl, var_block_kind, var_block_qualifiers, VarBlockKind};

#[derive(Clone)]
struct PendingConstant {
    names: Vec<SmolStr>,
    type_ref: SyntaxNode,
    initializer: SyntaxNode,
    using: Vec<SmolStr>,
    scopes: NameScopes,
    file_index: usize,
}

pub(crate) fn predeclare_project_types(
    syntaxes: &[SyntaxNode],
    registry: &mut trust_hir::types::TypeRegistry,
) -> Result<Vec<trust_hir::TypeId>, CompileError> {
    let mut reserved = Vec::new();
    for syntax in syntaxes {
        for declaration in syntax
            .descendants()
            .filter(|node| node.kind() == SyntaxKind::TypeDecl)
        {
            for name_node in declaration
                .children()
                .filter(|node| node.kind() == SyntaxKind::Name)
            {
                let raw = super::super::util::node_text(&name_node);
                let name = namespace_qualified_name(&declaration, &raw);
                if registry.lookup(name.as_str()).is_some() {
                    return Err(CompileError::new(format!("duplicate type name '{name}'")));
                }
                reserved.push(registry.reserve(name));
            }
        }
    }
    Ok(reserved)
}

pub(crate) fn resolve_project_global_constants(
    syntaxes: &[SyntaxNode],
    registry: &mut trust_hir::types::TypeRegistry,
    profile: DateTimeProfile,
    semantic_db: &dyn SemanticDatabase,
    file_ids: &[FileId],
    statement_locations: &mut [Vec<SourceLocation>],
    allow_partial: bool,
) -> Result<CompileTimeConsts, CompileError> {
    let mut pending = Vec::new();
    let mut constants = CompileTimeConsts::default();
    for (file_index, syntax) in syntaxes.iter().enumerate() {
        for var_block in syntax
            .descendants()
            .filter(|node| node.kind() == SyntaxKind::VarBlock)
        {
            if !matches!(var_block_kind(&var_block)?, VarBlockKind::Global)
                || !var_block_qualifiers(&var_block)?.constant
            {
                continue;
            }
            for declaration in var_block
                .children()
                .filter(|node| node.kind() == SyntaxKind::VarDecl)
            {
                let parts = parse_var_decl(&declaration)?;
                let Some(initializer) = parts.initializer else {
                    continue;
                };
                let names = parts
                    .names
                    .iter()
                    .map(|name| namespace_qualified_name(&var_block, name.as_str()))
                    .collect::<Vec<_>>();
                for name in &names {
                    constants.reserve_global(name.as_str());
                }
                pending.push(PendingConstant {
                    names,
                    type_ref: parts.type_ref,
                    initializer,
                    using: collect_using_directives(&var_block),
                    scopes: NameScopes::around(&var_block),
                    file_index,
                });
            }
        }
    }

    let mut last_error = None;
    while !pending.is_empty() {
        let mut next = Vec::new();
        let mut progress = false;
        for declaration in pending {
            let file_index = declaration.file_index;
            let mut ctx = LoweringContext {
                registry,
                profile,
                using: declaration.using.clone(),
                scopes: declaration.scopes.clone(),
                file_id: file_ids[file_index].0,
                semantic_db: Some(semantic_db),
                semantic_file_id: Some(file_ids[file_index]),
                statement_locations: &mut statement_locations[file_index],
                compile_time_consts: constants.clone(),
                lower_bodies: true,
            };
            match evaluate_constant(&declaration, &mut ctx) {
                Ok(value) => {
                    for name in &declaration.names {
                        if let Some(value) = &value {
                            constants.insert_global(name.as_str(), value.clone());
                        }
                    }
                    progress = true;
                }
                Err(error) => {
                    last_error = Some(error);
                    next.push(declaration);
                }
            }
        }
        pending = next;
        if !progress {
            break;
        }
    }

    if !pending.is_empty() && !allow_partial {
        return Err(last_error.unwrap_or_else(|| {
            CompileError::new("unable to resolve project constant dependency graph")
        }));
    }
    Ok(constants)
}

/// Declared initial values of plain (non-constant) global variables, for
/// declaration-size lowering only (docs/IEC_DEVIATIONS.md DEV-033). Each
/// initializer is evaluated against true constants alone, so chains through
/// other mutable variables stay undecidable; unresolved initializers are
/// skipped silently and the size site reports when a name is needed.
#[allow(clippy::too_many_arguments)]
pub(crate) fn resolve_project_declared_sizes(
    syntaxes: &[SyntaxNode],
    registry: &mut trust_hir::types::TypeRegistry,
    profile: DateTimeProfile,
    semantic_db: &dyn SemanticDatabase,
    file_ids: &[FileId],
    statement_locations: &mut [Vec<SourceLocation>],
    constants: &CompileTimeConsts,
) -> CompileTimeConsts {
    let mut declared = CompileTimeConsts::default();
    for (file_index, syntax) in syntaxes.iter().enumerate() {
        for var_block in syntax
            .descendants()
            .filter(|node| node.kind() == SyntaxKind::VarBlock)
        {
            let Ok(kind) = var_block_kind(&var_block) else {
                continue;
            };
            if !matches!(kind, VarBlockKind::Global)
                || var_block_qualifiers(&var_block).is_ok_and(|qualifiers| qualifiers.constant)
            {
                continue;
            }
            for declaration in var_block
                .children()
                .filter(|node| node.kind() == SyntaxKind::VarDecl)
            {
                let Ok(parts) = parse_var_decl(&declaration) else {
                    continue;
                };
                let Some(initializer) = parts.initializer else {
                    continue;
                };
                let names = parts
                    .names
                    .iter()
                    .map(|name| namespace_qualified_name(&var_block, name.as_str()))
                    .collect::<Vec<_>>();
                let pending = PendingConstant {
                    names: parts.names.clone(),
                    type_ref: parts.type_ref.clone(),
                    initializer: initializer.clone(),
                    using: collect_using_directives(&var_block),
                    scopes: NameScopes::around(&var_block),
                    file_index,
                };
                let mut ctx = LoweringContext {
                    registry,
                    profile,
                    using: pending.using.clone(),
                    scopes: pending.scopes.clone(),
                    file_id: file_ids[file_index].0,
                    semantic_db: Some(semantic_db),
                    semantic_file_id: Some(file_ids[file_index]),
                    statement_locations: &mut statement_locations[file_index],
                    compile_time_consts: constants.clone(),
                    lower_bodies: false,
                };
                if let Ok(Some(value)) = evaluate_constant(&pending, &mut ctx) {
                    for name in &names {
                        declared.insert_declared_size(name.as_str(), value.clone());
                    }
                }
            }
        }
    }
    declared
}

pub(crate) fn resolve_pou_local_constants(
    node: &SyntaxNode,
    ctx: &mut LoweringContext<'_>,
) -> Result<(), CompileError> {
    let mut pending = Vec::new();
    for var_block in node
        .children()
        .filter(|child| child.kind() == SyntaxKind::VarBlock)
    {
        let kind = var_block_kind(&var_block)?;
        if !matches!(
            kind,
            VarBlockKind::Var | VarBlockKind::Stat | VarBlockKind::Temp
        ) || !var_block_qualifiers(&var_block)?.constant
        {
            continue;
        }
        for declaration in var_block
            .children()
            .filter(|child| child.kind() == SyntaxKind::VarDecl)
        {
            let parts = parse_var_decl(&declaration)?;
            let Some(initializer) = parts.initializer else {
                continue;
            };
            for name in &parts.names {
                ctx.compile_time_consts.reserve_local(name.as_str());
            }
            pending.push(PendingConstant {
                names: parts.names,
                type_ref: parts.type_ref,
                initializer,
                using: ctx.using.clone(),
                scopes: ctx.scopes.clone(),
                file_index: 0,
            });
        }
    }

    let mut last_error = None;
    while !pending.is_empty() {
        let mut next = Vec::new();
        let mut progress = false;
        for declaration in pending {
            match evaluate_constant(&declaration, ctx) {
                Ok(value) => {
                    for name in &declaration.names {
                        if let Some(value) = &value {
                            ctx.compile_time_consts
                                .insert_local(name.as_str(), value.clone());
                        }
                    }
                    progress = true;
                }
                Err(error) => {
                    last_error = Some(error);
                    next.push(declaration);
                }
            }
        }
        pending = next;
        if !progress {
            break;
        }
    }
    if pending.is_empty() {
        Ok(())
    } else {
        Err(last_error.unwrap_or_else(|| {
            CompileError::new("unable to resolve local constant dependency graph")
        }))
    }?;
    record_pou_declared_sizes(node, ctx)
}

/// Plain `VAR`/`VAR_STAT` initializers become declared sizes for this POU
/// (docs/IEC_DEVIATIONS.md DEV-033). Evaluated against constants and local
/// constants only — never against other declared sizes — mirroring the
/// project-global pass. TEMP sections are excluded (per-invocation values).
fn record_pou_declared_sizes(
    node: &SyntaxNode,
    ctx: &mut LoweringContext<'_>,
) -> Result<(), CompileError> {
    for var_block in node
        .children()
        .filter(|child| child.kind() == SyntaxKind::VarBlock)
    {
        let kind = var_block_kind(&var_block)?;
        if !matches!(kind, VarBlockKind::Var | VarBlockKind::Stat)
            || var_block_qualifiers(&var_block)?.constant
        {
            continue;
        }
        for declaration in var_block
            .children()
            .filter(|child| child.kind() == SyntaxKind::VarDecl)
        {
            let parts = parse_var_decl(&declaration)?;
            let Some(initializer) = parts.initializer else {
                continue;
            };
            let pending = PendingConstant {
                names: parts.names.clone(),
                type_ref: parts.type_ref,
                initializer,
                using: ctx.using.clone(),
                scopes: ctx.scopes.clone(),
                file_index: 0,
            };
            if let Ok(Some(value)) = evaluate_constant(&pending, ctx) {
                for name in &parts.names {
                    ctx.compile_time_consts
                        .insert_declared_size(name.as_str(), value.clone());
                }
            }
        }
    }
    Ok(())
}

/// The value at compile time of `declaration`'s initial value, `None` for a constant whose type
/// holds members (`LoweringContext::named_constant_value`).
fn evaluate_constant(
    declaration: &PendingConstant,
    ctx: &mut LoweringContext<'_>,
) -> Result<Option<crate::value::Value>, CompileError> {
    let type_id = lower_type_ref(&declaration.type_ref, ctx)?;
    let expression = lower_expr_with_context(&declaration.initializer, ctx, Some(type_id))
        .and_then(|lowered| {
            resolve_initializer_enum_variant(&declaration.initializer, lowered, type_id, ctx)
        })?;
    ctx.named_constant_value(&expression, type_id)
}

pub(crate) fn validate_project_aliases(
    type_ids: &[trust_hir::TypeId],
    registry: &trust_hir::types::TypeRegistry,
) -> Result<(), CompileError> {
    for start in type_ids {
        let mut current = *start;
        let mut visited = indexmap::IndexSet::new();
        loop {
            if !visited.insert(current) {
                let name = registry
                    .type_name(*start)
                    .unwrap_or_else(|| SmolStr::new("unknown"));
                return Err(CompileError::new(format!(
                    "cyclic type alias involving '{name}'"
                )));
            }
            match registry.get(current) {
                Some(trust_hir::Type::Alias { target, .. }) => current = *target,
                _ => break,
            }
        }
    }
    Ok(())
}
