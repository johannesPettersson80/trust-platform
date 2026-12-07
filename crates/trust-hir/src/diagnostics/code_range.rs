//! The range that a diagnostic reports: the code that it names, without the whitespace, comments
//! and pragmas beside that code (specification 14 §6.2). The analysis ranges most diagnostics by
//! syntax node, and a node's range holds the trivia around its tokens, such as the space before a
//! name, so each diagnostic of a file is trimmed once, where the file's diagnostics are gathered.

use text_size::TextRange;
use trust_syntax::syntax::{SyntaxNode, SyntaxToken};

use super::Diagnostic;

/// Ranges each of `diagnostics`, the diagnostics of the source whose syntax tree is `root`, to the
/// code that it names ([`code_range`]).
pub(crate) fn range_to_the_code(root: &SyntaxNode, diagnostics: &mut [Diagnostic]) {
    for diagnostic in diagnostics {
        diagnostic.range = code_range(root, diagnostic.range);
    }
}

/// The part of `range` from the first to the last of its tokens that is code: neither whitespace,
/// nor a comment, nor a pragma. An end of `range` inside a token stays where it is. A range that
/// holds no code, an empty one among them, or that lies outside `root`, stays as it is.
pub(crate) fn code_range(root: &SyntaxNode, range: TextRange) -> TextRange {
    if range.is_empty() || !root.text_range().contains_range(range) {
        return range;
    }
    let first = root
        .token_at_offset(range.start())
        .right_biased()
        .and_then(|token| first_code_token(token, range));
    let last = root
        .token_at_offset(range.end())
        .left_biased()
        .and_then(|token| last_code_token(token, range));
    match (first, last) {
        (Some(first), Some(last)) => TextRange::new(
            range.start().max(first.text_range().start()),
            range.end().min(last.text_range().end()),
        ),
        _ => range,
    }
}

/// The first token, from `token` on, that is code and begins before the end of `range`.
fn first_code_token(token: SyntaxToken, range: TextRange) -> Option<SyntaxToken> {
    let mut next = Some(token);
    while let Some(token) = next {
        if token.text_range().start() >= range.end() {
            return None;
        }
        if !token.kind().is_trivia() {
            return Some(token);
        }
        next = token.next_token();
    }
    None
}

/// The last token, from `token` back, that is code and ends after the start of `range`.
fn last_code_token(token: SyntaxToken, range: TextRange) -> Option<SyntaxToken> {
    let mut previous = Some(token);
    while let Some(token) = previous {
        if token.text_range().end() <= range.start() {
            return None;
        }
        if !token.kind().is_trivia() {
            return Some(token);
        }
        previous = token.prev_token();
    }
    None
}

#[cfg(test)]
mod tests {
    use text_size::TextRange;
    use trust_syntax::parser::parse;

    use super::code_range;
    use crate::db::{Database, FileId, SemanticDatabase, SourceDatabase};
    use crate::diagnostics::DiagnosticCode;

    fn range(start: u32, end: u32) -> TextRange {
        TextRange::new(start.into(), end.into())
    }

    fn trimmed(source: &str, start: u32, end: u32) -> TextRange {
        code_range(&parse(source).syntax(), range(start, end))
    }

    /// The text of each diagnostic of `code` that the analysis reports for `source`, sorted.
    fn reported(source: &str, code: DiagnosticCode) -> Vec<String> {
        let mut database = Database::new();
        let file = FileId(0);
        database.set_source_text(file, source.to_owned());
        let mut texts: Vec<String> = database
            .diagnostics(file)
            .iter()
            .filter(|diagnostic| diagnostic.code == code)
            .map(|diagnostic| source[diagnostic.range].to_owned())
            .collect();
        texts.sort();
        texts
    }

    /// `PROGRAM Broken\nUndeclared := 1;`: `\n` is 14..15, `Undeclared` 15..25 and the space after
    /// it 25..26, worked out by hand. Catches a range that keeps the line end before the name or
    /// the space after it.
    #[test]
    fn a_range_loses_the_whitespace_before_and_after_its_code() {
        let source = "PROGRAM Broken\nUndeclared := 1;\nEND_PROGRAM\n";
        assert_eq!(trimmed(source, 14, 26), range(15, 25));
        assert_eq!(trimmed(source, 15, 26), range(15, 25));
        assert_eq!(trimmed(source, 14, 25), range(15, 25));
    }

    /// `x := 1; (* note *)`: `x` is 10..11, the `;` 16..17 and the comment 18..28; on the next
    /// line `{pragma}` is 29..37 and `y` 38..39, worked out by hand. Catches a comment or a pragma
    /// beside the code kept in its range.
    #[test]
    fn a_range_loses_the_comments_and_pragmas_beside_its_code() {
        let source = "PROGRAM P\nx := 1; (* note *)\n{pragma} y := 2;\nEND_PROGRAM\n";
        assert_eq!(trimmed(source, 10, 28), range(10, 17));
        assert_eq!(trimmed(source, 29, 39), range(38, 39));
        assert_eq!(trimmed(source, 18, 39), range(38, 39));
    }

    /// A range of whitespace, of a comment alone or of nothing, and a range inside one token,
    /// stay as they are. Catches a range that holds no code collapsed or moved onto the next code,
    /// and an end inside a token moved to the token's edge.
    #[test]
    fn a_range_without_code_or_inside_a_token_stays_as_it_is() {
        let source = "PROGRAM P\nx := 1; (* note *)\nEND_PROGRAM\n";
        assert_eq!(trimmed(source, 17, 18), range(17, 18));
        assert_eq!(trimmed(source, 18, 28), range(18, 28));
        assert_eq!(trimmed(source, 17, 29), range(17, 29));
        let end = u32::try_from(source.len()).expect("a short source");
        assert_eq!(trimmed(source, end, end), range(end, end));
        assert_eq!(trimmed(source, 1, 4), range(1, 4));
        assert_eq!(trimmed(source, 12, 16), range(12, 16));
    }

    /// The analysis reports an undefined name, a STRING literal too long for its variable and a
    /// VAR_CONFIG entry of the wrong type at the code that each names (G481's measurements:
    /// before, each began on the space or the line end before its first token). Catches a
    /// diagnostic that the analysis gathers without the trim.
    #[test]
    fn the_analysis_reports_each_diagnostic_at_the_code_that_it_names() {
        let program = "PROGRAM Main\nVAR\n    name : STRING[4];\n    level : INT;\nEND_VAR\n\
                       name := 'abcdefgh';\nlevel := Missing;\nUndeclared := 1;\nEND_PROGRAM\n";
        assert_eq!(
            reported(program, DiagnosticCode::OutOfRange),
            ["'abcdefgh'"]
        );
        assert_eq!(
            reported(program, DiagnosticCode::UndefinedVariable),
            ["Missing", "Undeclared"]
        );
        let configuration = format!(
            "{program}\nCONFIGURATION Plant\nRESOURCE Cpu ON PLC\n    TASK Cyclic (INTERVAL := \
             T#10ms, PRIORITY := 1);\n    PROGRAM P1 WITH Cyclic : Main;\nEND_RESOURCE\n\
             VAR_CONFIG\n    P1.level : DINT := 42;\nEND_VAR\nEND_CONFIGURATION\n"
        );
        assert_eq!(
            reported(&configuration, DiagnosticCode::TypeMismatch),
            ["P1.level"]
        );
    }
}
