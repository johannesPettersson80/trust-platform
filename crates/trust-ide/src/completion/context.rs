/// Detects the completion context at a given position.
fn detect_context(root: &SyntaxNode, position: TextSize) -> CompletionContext {
    // Try to find the token at or just before the position
    let token = find_token_at_position(root, position);

    let Some(token) = token else {
        return CompletionContext::General;
    };
    if member_access_dot(root, position).is_some() {
        return CompletionContext::MemberAccess;
    }

    // Check for trigger characters by looking at the previous non-trivia token
    if let Some(prev) = previous_non_trivia_token(&token) {
        match prev.kind() {
            // Colon triggers type annotation completion
            SyntaxKind::Colon => return CompletionContext::TypeAnnotation,
            // Comma in argument list
            SyntaxKind::Comma if is_in_argument_list(&prev) => {
                return CompletionContext::Argument;
            }
            // Opening paren might be function call
            SyntaxKind::LParen if is_in_call_expr(&prev) => {
                return CompletionContext::Argument;
            }
            _ => {}
        }
    }

    // Walk up ancestors to determine context
    for ancestor in token.parent_ancestors() {
        match ancestor.kind() {
            // Inside a type reference
            SyntaxKind::TypeRef => return CompletionContext::TypeAnnotation,

            // Inside extends/implements clause
            SyntaxKind::ExtendsClause | SyntaxKind::ImplementsClause => {
                return CompletionContext::TypeAnnotation;
            }

            // Inside a VAR block (but not in a type ref)
            SyntaxKind::VarBlock => {
                if is_recovered_statement_position(&ancestor, position) {
                    return CompletionContext::Statement;
                }
                return CompletionContext::VarBlock;
            }

            // Inside a VAR declaration (for type context)
            SyntaxKind::VarDecl => {
                if is_recovered_statement_position(&ancestor, position) {
                    return CompletionContext::Statement;
                }
                // Check if we're after the colon (type context)
                if has_colon_before_position(&ancestor, position) {
                    return CompletionContext::TypeAnnotation;
                }
                return CompletionContext::VarBlock;
            }

            // Inside an argument list
            SyntaxKind::ArgList => return CompletionContext::Argument,

            // Inside a statement list
            SyntaxKind::StmtList => return CompletionContext::Statement,

            // Inside a POU - we're in statement context
            SyntaxKind::Program
            | SyntaxKind::Function
            | SyntaxKind::FunctionBlock
            | SyntaxKind::Method
                if is_past_var_blocks(&ancestor, position) =>
            {
                return CompletionContext::Statement;
            }

            // At the source file level
            SyntaxKind::SourceFile if !is_inside_pou(&ancestor, position) => {
                return CompletionContext::TopLevel;
            }

            _ => {}
        }
    }

    CompletionContext::General
}

fn is_recovered_statement_position(node: &SyntaxNode, position: TextSize) -> bool {
    node.ancestors().any(|ancestor| {
        matches!(
            ancestor.kind(),
            SyntaxKind::Program
                | SyntaxKind::Function
                | SyntaxKind::FunctionBlock
                | SyntaxKind::Method
        ) && is_past_var_blocks(&ancestor, position)
    })
}

/// Finds the token at or just before a position.
fn find_token_at_position(root: &SyntaxNode, position: TextSize) -> Option<SyntaxToken> {
    // Try to get token at position, prefer right-biased
    if let Some(token) = root.token_at_offset(position).right_biased() {
        // If we're at the start of a token, return it
        if token.text_range().start() == position {
            return Some(token);
        }
        // If we're inside or at the end, return the previous token if position is at start
        return Some(token);
    }

    // If position is beyond file end, get the last token
    root.last_token()
}

/// The `.` whose members `position` completes: the dot just before it (`Timer.|`), or the dot
/// before the member name being typed there (`Timer.E|`), as an editor asks again while the user
/// types (specification 14 §6.1.1). A dot of a qualified type name is none: in a declaration's type
/// (`item : Company.Project.M|`), a base (`EXTENDS Company.B|`) or an interface
/// (`IMPLEMENTS Lib.I|`), the position completes a type.
fn member_access_dot(root: &SyntaxNode, position: TextSize) -> Option<SyntaxToken> {
    let token = find_token_at_position(root, position)?;
    let dot = previous_non_trivia_token(&token)
        .filter(|t| t.kind() == SyntaxKind::Dot)
        .or_else(|| {
            let typed = root
                .token_at_offset(position)
                .left_biased()
                .filter(|t| t.kind() == SyntaxKind::Ident && t.text_range().end() == position)?;
            previous_non_trivia_token(&typed).filter(|t| t.kind() == SyntaxKind::Dot)
        })?;
    let in_type = dot.parent_ancestors().any(|node| {
        matches!(
            node.kind(),
            SyntaxKind::TypeRef | SyntaxKind::ExtendsClause | SyntaxKind::ImplementsClause
        )
    });
    (!in_type).then_some(dot)
}

/// Gets the previous non-trivia (non-whitespace, non-comment) token.
fn previous_non_trivia_token(token: &SyntaxToken) -> Option<SyntaxToken> {
    let mut prev = token.prev_token();
    while let Some(t) = prev {
        if !is_trivia(t.kind()) {
            return Some(t);
        }
        prev = t.prev_token();
    }
    None
}

/// Checks if a syntax kind is trivia (whitespace or comment).
fn is_trivia(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::Whitespace | SyntaxKind::LineComment | SyntaxKind::BlockComment
    )
}

/// Checks if the token is inside an argument list.
fn is_in_argument_list(token: &SyntaxToken) -> bool {
    token
        .parent_ancestors()
        .any(|n| n.kind() == SyntaxKind::ArgList)
}

/// Checks if the token is inside a call expression.
fn is_in_call_expr(token: &SyntaxToken) -> bool {
    token
        .parent_ancestors()
        .any(|n| n.kind() == SyntaxKind::CallExpr)
}

/// Checks if there's a colon before the position in the given node.
fn has_colon_before_position(node: &SyntaxNode, position: TextSize) -> bool {
    node.descendants_with_tokens()
        .filter_map(|e| e.into_token())
        .any(|t| t.kind() == SyntaxKind::Colon && t.text_range().end() <= position)
}

/// Checks if the position is past all VAR blocks in a POU: after the end of the last one
/// ([`var_block_end`]), where the POU's body begins (specification 14 §6.1.2).
fn is_past_var_blocks(pou: &SyntaxNode, position: TextSize) -> bool {
    // Find the last VAR block
    let last_var_block = pou
        .children()
        .filter(|n| n.kind() == SyntaxKind::VarBlock)
        .last();

    if let Some(var_block) = last_var_block {
        position > var_block_end(&var_block)
    } else {
        // No VAR blocks, we're in statement context after the POU header
        // Check if we're past the POU name
        let pou_name_end = pou
            .children()
            .find(|n| n.kind() == SyntaxKind::Name)
            .map(|n| n.text_range().end())
            .unwrap_or(pou.text_range().start());
        position > pou_name_end
    }
}

/// Where `var_block` ends for completion: at the end of its `END_VAR`, or, while its `END_VAR` is
/// not typed yet, at the end of its node, which then runs on to what follows. The whitespace and
/// comments after `END_VAR` belong to the block's node in the syntax tree, but they are the POU's
/// body (specification 14 §6.1.2).
fn var_block_end(var_block: &SyntaxNode) -> TextSize {
    var_block
        .children_with_tokens()
        .filter_map(|element| element.into_token())
        .filter(|token| token.kind() == SyntaxKind::KwEndVar)
        .last()
        .map_or_else(
            || var_block.text_range().end(),
            |end_var| end_var.text_range().end(),
        )
}

/// Checks if the position is inside a POU.
fn is_inside_pou(source_file: &SyntaxNode, position: TextSize) -> bool {
    for child in source_file.children() {
        let is_pou = matches!(
            child.kind(),
            SyntaxKind::Program
                | SyntaxKind::Function
                | SyntaxKind::FunctionBlock
                | SyntaxKind::Method
                | SyntaxKind::Interface
        );
        if is_pou && child.text_range().contains(position) {
            return true;
        }
    }
    false
}

/// Whether `position` lies in a comment, where completion offers nothing (specification 14 §6.1.3),
/// since a comment has no meaning in the program (IEC 61131-3 Ed.3 §6.1.5). A line comment runs to
/// the end of its line, so its end is still in it. A block comment ends before its closing `*)` or
/// `*/`; one not closed yet, as while it is typed, runs to the end of the text, where the lexer
/// makes it an error token. A position at a comment's first character is before it.
fn in_comment(root: &SyntaxNode, position: TextSize) -> bool {
    position <= root.text_range().end()
        && root.token_at_offset(position).any(|token| {
            let range = token.text_range();
            range.start() < position
                && match token.kind() {
                    SyntaxKind::LineComment => true,
                    SyntaxKind::BlockComment => position < range.end(),
                    SyntaxKind::Error => {
                        token.text().starts_with("(*") || token.text().starts_with("/*")
                    }
                    _ => false,
                }
        })
}

/// Whether `position` lies in a string literal, where completion offers nothing (specification 14
/// §6.1.3), since its characters are its value (IEC 61131-3 Ed.3 §6.3.3). A literal with a
/// malformed escape, which the lexer makes an error token, counts as well, and so does one whose
/// closing quote is not typed yet.
fn in_string_literal(root: &SyntaxNode, position: TextSize) -> bool {
    if position > root.text_range().end() {
        return false;
    }
    root.token_at_offset(position).any(|token| {
        let range = token.text_range();
        range.start() < position
            && position < range.end()
            && match token.kind() {
                SyntaxKind::StringLiteral | SyntaxKind::WideStringLiteral => true,
                SyntaxKind::Error => is_quoted(token.text()),
                _ => false,
            }
    }) || after_unclosed_quote(root, position)
}

/// Whether `position` follows, on its line, a quote that opens a string literal that the line does
/// not close. The lexer makes that quote, alone or with the text it read after it, an error token,
/// and the literal runs to the end of its line, where the lexer ends every string literal.
fn after_unclosed_quote(root: &SyntaxNode, position: TextSize) -> bool {
    let mut next = root.token_at_offset(position).left_biased();
    while let Some(token) = next {
        let range = token.text_range();
        let text = token.text();
        if token.kind() == SyntaxKind::Error && text.starts_with(['\'', '"']) && !is_quoted(text) {
            return range.start() < position;
        }
        // The token's text before the position: all of it, for a token before the position.
        let read = usize::from(position.min(range.end()) - range.start());
        if text.get(..read).unwrap_or(text).contains(['\n', '\r']) {
            return false;
        }
        next = token.prev_token();
    }
    false
}

/// Whether `text` begins and ends with the same quote, as a closed string literal does.
fn is_quoted(text: &str) -> bool {
    text.len() >= 2 && text.starts_with(['\'', '"']) && text.chars().next() == text.chars().last()
}
