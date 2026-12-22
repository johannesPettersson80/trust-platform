/// The type that the untyped literals under the bit operator `node` take where a value of
/// `expected_type` is wanted. The bit operators of the CODESYS profile take integers too, so there
/// it is the type that the check gives the operator, by which a statement works (specification 05
/// §4.3 and §5.2.1); an operator of such literals alone takes a bit string's or `BOOL`'s type where
/// it goes.
fn bit_operand_context(
    node: &SyntaxNode,
    expected_type: Option<TypeId>,
    ctx: &mut LoweringContext<'_>,
) -> Result<Option<TypeId>, CompileError> {
    if !ctx.dialect().is_codesys() {
        return Ok(expected_type);
    }
    let takes_the_type = expected_type.is_some_and(|expected| {
        integer_destination(ctx.registry, expected)
            .and_then(|base| ctx.registry.get(base))
            .is_none_or(|base| !base.is_integer())
    });
    if takes_the_type && is_open_bit_expression(node) {
        return Ok(expected_type);
    }
    Ok(lower_expression_type(node, ctx)?.or(expected_type))
}

/// Whether `node` holds untyped integer literals alone, joined by bit operators.
fn is_open_bit_expression(node: &SyntaxNode) -> bool {
    match node.kind() {
        SyntaxKind::Literal => {
            let mut tokens = node
                .descendants_with_tokens()
                .filter_map(|element| element.into_token())
                .filter(|token| !token.kind().is_trivia());
            tokens.next().map(|token| token.kind()) == Some(SyntaxKind::IntLiteral)
        }
        SyntaxKind::ParenExpr => {
            first_expr_child(node).is_some_and(|inner| is_open_bit_expression(&inner))
        }
        SyntaxKind::UnaryExpr => {
            matches!(unary_op_from_node(node), Ok(UnaryOp::Not))
                && first_expr_child(node).is_some_and(|inner| is_open_bit_expression(&inner))
        }
        SyntaxKind::BinaryExpr => {
            matches!(
                binary_op_from_node(node),
                Ok(BinaryOp::And | BinaryOp::Or | BinaryOp::Xor)
            ) && direct_expr_children(node)
                .iter()
                .all(is_open_bit_expression)
        }
        _ => false,
    }
}
