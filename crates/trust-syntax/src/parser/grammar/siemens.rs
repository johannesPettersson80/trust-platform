//! Siemens external-source envelopes. Declarations and statements use the ST grammar.

use crate::lexer::{lex, Token, TokenKind};
use crate::parser::{ParseError, Parser};
use crate::syntax::SyntaxKind;

/// Reclassify tokens only on the explicit SCL path. A quoted name keeps
/// its quotes, so a symbolic operand cannot alias a bare local in HIR.
pub(in crate::parser) fn tokens(source: &str) -> (Vec<Token>, Vec<ParseError>) {
    let mut tokens = lex(source);
    let mut errors = Vec::new();
    let mut title_end = 0;
    let mut previous = TokenKind::Eof;
    let mut after_header = false;
    let mut after_block_keyword = false;
    for token in &mut tokens {
        let start = usize::from(token.range.start());
        let text = &source[start..usize::from(token.range.end())];
        if after_header && text.eq_ignore_ascii_case("TITLE") {
            title_end = line_end(source, start);
        }
        if start < title_end {
            continue;
        }
        let mut reject = |message: &str| {
            errors.push(ParseError {
                message: message.to_owned(),
                range: token.range,
            })
        };
        match token.kind {
            TokenKind::Error if token.range.start() == 0.into() && text == "\u{feff}" => {
                token.kind = TokenKind::Whitespace;
            }
            TokenKind::Pragma => {
                let setting = text[1..text.len() - 1].split_once(":=");
                if !after_header
                    || !setting.is_some_and(|(key, value)| {
                        key.trim().eq_ignore_ascii_case("S7_Optimized_Access")
                            && ["'TRUE'", "'FALSE'"]
                                .iter()
                                .any(|v| value.trim().eq_ignore_ascii_case(v))
                    })
                {
                    reject("unsupported or misplaced SCL attribute");
                }
                after_header = false;
            }
            TokenKind::WideStringLiteral if previous != TokenKind::TypedLiteralPrefix => {
                if text.len() == 2 || text.contains('$') {
                    reject("empty or escaped symbolic name is unsupported");
                }
                token.kind = TokenKind::Ident;
            }
            _ => {}
        }
        if !token.kind.is_trivia() {
            after_header = after_block_keyword && text.starts_with('"');
            after_block_keyword = token.kind == TokenKind::KwFunctionBlock
                || text.eq_ignore_ascii_case("DATA_BLOCK")
                || text.eq_ignore_ascii_case("ORGANIZATION_BLOCK");
            previous = token.kind;
        }
    }
    (tokens, errors)
}

fn line_end(source: &str, start: usize) -> usize {
    source[start..]
        .find(['\n', '\r'])
        .map_or(source.len(), |i| start + i)
}

impl Parser<'_, '_> {
    pub(in crate::parser) fn parse_scl_blocks(&mut self) {
        self.start_node(SyntaxKind::SourceFile);
        if self.at_end() {
            self.error("expected a Siemens external source block");
        }
        while !self.at_end() {
            if self.at(TokenKind::KwFunctionBlock) {
                self.scl_body(SyntaxKind::FunctionBlock);
            } else if self.source.at_ident_ci("ORGANIZATION_BLOCK") {
                self.scl_body(SyntaxKind::SclOrganizationBlock);
            } else if self.source.at_ident_ci("DATA_BLOCK") {
                self.scl_data_block();
            } else {
                self.error("expected FUNCTION_BLOCK, DATA_BLOCK or ORGANIZATION_BLOCK");
                while !self.at_end()
                    && !self.at(TokenKind::KwFunctionBlock)
                    && !self.source.at_ident_ci("DATA_BLOCK")
                    && !self.source.at_ident_ci("ORGANIZATION_BLOCK")
                {
                    self.bump();
                }
            }
        }
        self.finish_node();
    }

    // A heading ends at the physical line, even if its text contains ST keywords.
    fn scl_line(&mut self, separator: Option<TokenKind>) {
        let start = self
            .source
            .current_token()
            .expect("heading keyword")
            .range
            .start();
        let end = line_end(self.source.source(), usize::from(start));
        self.bump();
        let on_line = |p: &Self| {
            p.source
                .current_token()
                .is_some_and(|t| usize::from(t.range.start()) < end)
        };
        if let Some(kind) = separator {
            if !on_line(self) || !self.at(kind) {
                self.error("expected SCL heading separator");
                return;
            }
            self.bump();
        }
        if !on_line(self) {
            self.error("expected SCL heading text");
        }
        while on_line(self) {
            if self.at(TokenKind::Assign) || self.at(TokenKind::Semicolon) {
                self.error("unexpected statement in SCL heading");
            }
            self.bump();
        }
    }

    fn scl_header(&mut self) {
        self.bump();
        if self.source.current_text().starts_with('"') && self.at(TokenKind::Ident) {
            self.parse_name();
        } else {
            self.error("expected quoted SCL block name");
        }
        if self.source.at_ident_ci("TITLE") {
            self.scl_line(Some(TokenKind::Eq));
        }
        if self.source.at_ident_ci("AUTHOR") {
            self.scl_line(Some(TokenKind::Colon));
        }
        if self.source.at_ident_ci("VERSION") {
            self.bump();
            if self.at(TokenKind::Colon) {
                self.bump();
            } else {
                self.error("expected ':' after VERSION");
            }
            if matches!(
                self.current(),
                TokenKind::RealLiteral | TokenKind::IntLiteral
            ) {
                self.bump();
            } else {
                self.error("expected numeric block version");
            }
        }
    }

    fn scl_begin(&mut self) {
        if self.source.at_ident_ci("BEGIN") {
            self.bump();
        } else {
            self.error("expected BEGIN");
        }
    }

    fn scl_body(&mut self, kind: SyntaxKind) {
        self.start_node(kind);
        self.scl_header();
        while matches!(
            self.current(),
            TokenKind::KwVar
                | TokenKind::KwVarInput
                | TokenKind::KwVarOutput
                | TokenKind::KwVarTemp
                | TokenKind::KwVarInOut
        ) {
            self.parse_var_block();
        }
        self.scl_begin();
        self.start_node(SyntaxKind::StmtList);
        let mut depth = 0usize;
        while self.current().can_start_statement()
            && !self.source.at_ident_ci("DATA_BLOCK")
            && !self.source.at_ident_ci("ORGANIZATION_BLOCK")
            && !self.source.at_ident_ci("END_ORGANIZATION_BLOCK")
        {
            if self.source.at_ident_ci("REGION") {
                self.scl_line(None);
                depth += 1;
            } else if self.source.at_ident_ci("END_REGION") {
                if depth == 0 {
                    self.error("END_REGION without REGION");
                }
                depth = depth.saturating_sub(1);
                self.bump();
            } else {
                self.parse_statement();
            }
        }
        if depth != 0 {
            self.error("expected END_REGION");
        }
        self.finish_node();
        let ob = kind == SyntaxKind::SclOrganizationBlock;
        if ob && self.source.at_ident_ci("END_ORGANIZATION_BLOCK")
            || !ob && self.at(TokenKind::KwEndFunctionBlock)
        {
            self.bump();
        } else if ob {
            self.error("expected END_ORGANIZATION_BLOCK");
        } else {
            self.error("expected END_FUNCTION_BLOCK");
        }
        self.finish_node();
    }

    fn scl_data_block(&mut self) {
        self.start_node(SyntaxKind::SclDataBlock);
        self.scl_header();
        if self.at(TokenKind::KwNonRetain) {
            self.bump();
        }
        if self.at(TokenKind::KwVar) {
            self.parse_var_block();
        } else if self.at(TokenKind::Ident) && self.source.current_text().starts_with('"') {
            self.parse_type_ref();
        } else {
            self.error("expected data fields or quoted instance type");
        }
        self.scl_begin();
        if self.source.at_ident_ci("END_DATA_BLOCK") {
            self.bump();
        } else {
            self.error("expected END_DATA_BLOCK");
        }
        self.finish_node();
    }
}
