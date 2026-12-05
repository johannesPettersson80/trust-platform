fn lower_program_node(
    program_node: &SyntaxNode,
    registry: &mut trust_hir::types::TypeRegistry,
    inputs: &mut LoweringInputs<'_>,
) -> Result<LoweredProgram, CompileError> {
    let name = qualified_pou_name(program_node)?;
    let mut ctx = inputs.context(registry, program_node);
    let vars = lower_program_var_blocks(program_node, &mut ctx)?;
    let mut globals = vars.globals;
    let mut access = Vec::new();
    for block in program_node
        .children()
        .filter(|child| child.kind() == SyntaxKind::VarAccessBlock)
    {
        let lowered = super::config::lower_var_access_block(&block, &mut ctx)?;
        globals.extend(lowered.globals);
        for mut declaration in lowered.access {
            if let AccessPath::Parts(parts) = &mut declaration.path {
                parts.insert(0, AccessPart::Name(name.clone()));
            }
            access.push(declaration);
        }
    }
    let body = lower_stmt_list(program_node, &mut ctx)?;
    // A program's METHODs and textual ACTIONs stand in its statement list, which runs only its
    // statements (specification 04 §4, §8).
    let mut methods = Vec::new();
    for member in program_node
        .children()
        .filter(|child| child.kind() == SyntaxKind::StmtList)
        .flat_map(|list| list.children())
    {
        match member.kind() {
            SyntaxKind::Method => methods.push(lower_method_node(&member, &mut ctx)?),
            SyntaxKind::Action => methods.push(lower_action_node(&member, &mut ctx)?),
            _ => {}
        }
    }
    Ok(LoweredProgram {
        program: ProgramDef {
            name,
            vars: vars.vars,
            temps: vars.temps,
            using: ctx.using.clone(),
            body,
            methods,
        },
        globals,
        access,
    })
}

fn lower_function_block_node(
    node: &SyntaxNode,
    ctx: &mut LoweringContext<'_>,
) -> Result<FunctionBlockDef, CompileError> {
    let name = qualified_pou_name(node)?;
    let interfaces = lower_implemented_interfaces(node, ctx)?;
    let mut base = None;
    if let Some(extends_clause) = node
        .children()
        .find(|child| child.kind() == SyntaxKind::ExtendsClause)
        && let Some(base_name) = extends_clause
            .children()
            .find(|child| matches!(child.kind(), SyntaxKind::Name | SyntaxKind::QualifiedName))
    {
        // A base in a namespace is written qualified, for example `Lib.Base`.
        let raw = node_text(&base_name);
        let resolved = resolve_named_type(ctx.registry, &raw, &ctx.scopes)?;
        let type_id = ctx
            .registry
            .lookup(resolved.as_ref())
            .ok_or_else(|| CompileError::new("unknown base type"))?;
        let base_type = ctx
            .registry
            .get(type_id)
            .ok_or_else(|| CompileError::new("unknown base type"))?;
        base = Some(match base_type {
            trust_hir::Type::FunctionBlock { .. } => FunctionBlockBase::FunctionBlock(resolved),
            trust_hir::Type::Class { .. } => FunctionBlockBase::Class(resolved),
            _ => {
                return Err(CompileError::new(
                    "function block EXTENDS must reference a FUNCTION_BLOCK or CLASS",
                ))
            }
        });
    }
    let (params, vars, temps) = lower_function_block_var_blocks(node, ctx)?;
    let mut methods = Vec::new();
    for method_node in node
        .children()
        .filter(|child| child.kind() == SyntaxKind::Method)
    {
        methods.push(lower_method_node(&method_node, ctx)?);
    }
    for property_node in node
        .children()
        .filter(|child| child.kind() == SyntaxKind::Property)
    {
        methods.extend(lower_property_methods(&property_node, ctx)?);
    }
    let property_aliases = property_aliases_of(node, &name, ctx);
    for action_node in node
        .children()
        .filter(|child| child.kind() == SyntaxKind::Action)
    {
        methods.push(lower_action_node(&action_node, ctx)?);
    }
    let body = lower_stmt_list(node, ctx)?;
    Ok(FunctionBlockDef {
        name,
        base,
        interfaces,
        params,
        vars,
        temps,
        using: ctx.using.clone(),
        methods,
        body,
        property_aliases,
        call_after_init: trust_hir::attributes::declares_attribute(node, "call_after_init"),
    })
}

fn lower_class_node(
    node: &SyntaxNode,
    ctx: &mut LoweringContext<'_>,
) -> Result<ClassDef, CompileError> {
    let name = qualified_pou_name(node)?;
    let interfaces = lower_implemented_interfaces(node, ctx)?;
    let mut base = None;
    if let Some(extends_clause) = node
        .children()
        .find(|child| child.kind() == SyntaxKind::ExtendsClause)
        && let Some(base_name) = extends_clause
            .children()
            .find(|child| matches!(child.kind(), SyntaxKind::Name | SyntaxKind::QualifiedName))
    {
        // A base in a namespace is written qualified, for example `Lib.Base`.
        let raw = node_text(&base_name);
        base = Some(resolve_named_type(ctx.registry, &raw, &ctx.scopes)?);
    }

    let vars = lower_class_var_blocks(node, ctx)?;
    let mut methods = Vec::new();
    for method_node in node
        .children()
        .filter(|child| child.kind() == SyntaxKind::Method)
    {
        methods.push(lower_method_node(&method_node, ctx)?);
    }
    for property_node in node
        .children()
        .filter(|child| child.kind() == SyntaxKind::Property)
    {
        methods.extend(lower_property_methods(&property_node, ctx)?);
    }
    let property_aliases = property_aliases_of(node, &name, ctx);

    Ok(ClassDef {
        name,
        base,
        interfaces,
        vars,
        using: ctx.using.clone(),
        methods,
        property_aliases,
    })
}

fn lower_implemented_interfaces(
    node: &SyntaxNode,
    ctx: &LoweringContext<'_>,
) -> Result<Vec<SmolStr>, CompileError> {
    let Some(clause) = node
        .children()
        .find(|child| child.kind() == SyntaxKind::ImplementsClause)
    else {
        return Ok(Vec::new());
    };
    clause
        .children()
        .filter(|child| matches!(child.kind(), SyntaxKind::Name | SyntaxKind::QualifiedName))
        .map(|name| resolve_named_type(ctx.registry, &node_text(&name), &ctx.scopes))
        .collect()
}

fn lower_interface_node(
    node: &SyntaxNode,
    ctx: &mut LoweringContext<'_>,
) -> Result<InterfaceDef, CompileError> {
    if node.children().any(|child| {
        matches!(
            child.kind(),
            SyntaxKind::VarBlock | SyntaxKind::VarAccessBlock | SyntaxKind::VarConfigBlock
        )
    }) {
        return Err(CompileError::new(
            "direct variable sections are not supported in INTERFACE",
        ));
    }
    let name = qualified_pou_name(node)?;
    let mut bases = Vec::new();
    if let Some(extends_clause) = node
        .children()
        .find(|child| child.kind() == SyntaxKind::ExtendsClause)
    {
        // Every base, in its written order: an interface may extend several (specification 04,
        // "Interface Inheritance"). A base in a namespace is written qualified, for example
        // `Lib.Base`; `__SYSTEM.IQueryInterface` is no base.
        for base_name in extends_clause
            .children()
            .filter(|child| matches!(child.kind(), SyntaxKind::Name | SyntaxKind::QualifiedName))
        {
            let raw = node_text(&base_name);
            bases.push(resolve_named_type(ctx.registry, &raw, &ctx.scopes)?);
        }
    }

    let mut methods = Vec::new();
    for method_node in node
        .children()
        .filter(|child| child.kind() == SyntaxKind::Method)
    {
        methods.push(lower_method_node(&method_node, ctx)?);
    }
    for property_node in node
        .children()
        .filter(|child| child.kind() == SyntaxKind::Property)
    {
        methods.extend(lower_property_methods(&property_node, ctx)?);
    }

    Ok(InterfaceDef {
        name,
        bases,
        using: ctx.using.clone(),
        methods,
    })
}

fn lower_function_node(
    node: &SyntaxNode,
    ctx: &mut LoweringContext<'_>,
) -> Result<FunctionDef, CompileError> {
    let name = qualified_pou_name(node)?;
    let return_type = node
        .children()
        .find(|child| child.kind() == SyntaxKind::TypeRef)
        .ok_or_else(|| CompileError::new("missing function return type"))?;
    let return_type = lower_type_ref(&return_type, ctx)?;

    let (params, locals, static_locals) = lower_function_var_blocks(node, ctx)?;
    let body = lower_stmt_list(node, ctx)?;

    Ok(FunctionDef {
        name,
        return_type,
        params,
        locals,
        static_locals,
        using: ctx.using.clone(),
        body,
    })
}

fn lower_method_node(
    node: &SyntaxNode,
    ctx: &mut LoweringContext<'_>,
) -> Result<MethodDef, CompileError> {
    let name_node = node
        .children()
        .find(|child| child.kind() == SyntaxKind::Name)
        .ok_or_else(|| CompileError::new("missing method name"))?;
    let name: SmolStr = node_text(&name_node).into();

    let using = collect_using_directives(node);
    let mut method_ctx = LoweringContext {
        registry: ctx.registry,
        profile: ctx.profile,
        using,
        scopes: NameScopes::around(node),
        file_id: ctx.file_id,
        semantic_db: ctx.semantic_db,
        semantic_file_id: ctx.semantic_file_id,
        statement_locations: ctx.statement_locations,
        compile_time_consts: ctx.compile_time_consts.clone(),
        lower_bodies: ctx.lower_bodies,
    };

    let return_type = node
        .children()
        .find(|child| child.kind() == SyntaxKind::TypeRef)
        .map(|type_ref| lower_type_ref(&type_ref, &mut method_ctx))
        .transpose()?;

    let (params, locals, static_locals) = lower_function_var_blocks(node, &mut method_ctx)?;
    let body = lower_stmt_list(node, &mut method_ctx)?;

    Ok(MethodDef {
        name,
        return_type,
        params,
        locals,
        static_locals,
        using: method_ctx.using.clone(),
        body,
        call_after_init: trust_hir::attributes::declares_attribute(node, "call_after_init"),
    })
}

/// A textual ACTION: a method of its owner without parameters, result or variables of its own,
/// whose body runs on the owner's variables when it is called (specification 04 §8).
fn lower_action_node(
    node: &SyntaxNode,
    ctx: &mut LoweringContext<'_>,
) -> Result<MethodDef, CompileError> {
    let name_node = node
        .children()
        .find(|child| child.kind() == SyntaxKind::Name)
        .ok_or_else(|| CompileError::new("missing action name"))?;
    let name: SmolStr = node_text(&name_node).into();
    let body = lower_stmt_list(node, ctx)?;
    Ok(MethodDef {
        name,
        return_type: None,
        params: Vec::new(),
        locals: Vec::new(),
        static_locals: Vec::new(),
        using: ctx.using.clone(),
        body,
        call_after_init: false,
    })
}

/// The aliases of the properties that the function block or class `block`, named `name`, declares
/// itself (specification 44 §5.8); none where the lowering has no semantic analysis, as for a
/// debugger's expression, which declares no block.
fn property_aliases_of(
    block: &SyntaxNode,
    name: &str,
    ctx: &LoweringContext<'_>,
) -> Vec<PropertyAlias> {
    match (ctx.semantic_db, ctx.semantic_file_id) {
        (Some(db), Some(file)) => block_property_aliases(block, name, db, file),
        _ => Vec::new(),
    }
}

fn lower_property_methods(
    node: &SyntaxNode,
    ctx: &mut LoweringContext<'_>,
) -> Result<Vec<MethodDef>, CompileError> {
    let name_node = node
        .children()
        .find(|child| child.kind() == SyntaxKind::Name)
        .ok_or_else(|| CompileError::new("missing property name"))?;
    let name: SmolStr = node_text(&name_node).into();
    let type_ref = node
        .children()
        .find(|child| child.kind() == SyntaxKind::TypeRef)
        .ok_or_else(|| CompileError::new("missing property type"))?;
    let prop_type = lower_type_ref(&type_ref, ctx)?;
    let using = collect_using_directives(node);
    let mut property_ctx = LoweringContext {
        registry: ctx.registry,
        profile: ctx.profile,
        using,
        scopes: NameScopes::around(node),
        file_id: ctx.file_id,
        semantic_db: ctx.semantic_db,
        semantic_file_id: ctx.semantic_file_id,
        statement_locations: ctx.statement_locations,
        compile_time_consts: ctx.compile_time_consts.clone(),
        lower_bodies: ctx.lower_bodies,
    };

    let mut methods = Vec::new();
    if let Some(get_node) = node
        .children()
        .find(|child| child.kind() == SyntaxKind::PropertyGet)
    {
        methods.push(MethodDef {
            name: name.clone(),
            return_type: Some(prop_type),
            params: Vec::new(),
            locals: Vec::new(),
            static_locals: Vec::new(),
            using: property_ctx.using.clone(),
            body: lower_stmt_list(&get_node, &mut property_ctx)?,
            call_after_init: false,
        });
    }

    if let Some(set_node) = node
        .children()
        .find(|child| child.kind() == SyntaxKind::PropertySet)
    {
        methods.push(MethodDef {
            name: crate::program_model::property_setter_method_name(&name),
            return_type: None,
            params: vec![Param {
                name: name.clone(),
                type_id: prop_type,
                direction: ParamDirection::In,
                address: None,
                default: None,
                retain: crate::RetainPolicy::Unspecified,
                noinit: false,
                hidden: false,
            }],
            locals: Vec::new(),
            static_locals: Vec::new(),
            using: property_ctx.using.clone(),
            body: lower_stmt_list(&set_node, &mut property_ctx)?,
            call_after_init: false,
        });
    }

    Ok(methods)
}
