//! The key that a position names in a TOML document: a part of a heading's key or of an entry's
//! key, as the names from the document's root. TOML's own parser reads the document and recovers
//! from errors, so a line that is being typed elsewhere hides no other key, and a heading below an
//! array or inline table that is not closed yet still heads the entries under it (specification
//! 14 §6.6.12).

use std::borrow::Cow;
use std::ops::Range;

use toml_parser::decoder::Encoding;
use toml_parser::lexer::{Token, TokenKind};
use toml_parser::parser::{parse_document, EventReceiver, RecursionGuard};
use toml_parser::{ErrorSink, Raw, Source, Span};

/// The deepest nesting of arrays and inline tables that is read; what lies deeper names no key.
const MAX_DEPTH: u32 = 64;

/// A part of a key that a position names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct NamedKey {
    /// The key's names from the document's root up to the part at the position: for `mesh` in
    /// `[runtime.mesh]`, `runtime` and `mesh`.
    pub(super) path: Vec<String>,
    /// The part's first byte in the document.
    pub(super) start: usize,
    /// The byte after the part.
    pub(super) end: usize,
}

/// The part of a key at byte `offset` of `text`; `None` where the offset is on no key: on a
/// value, a comment, white space or punctuation.
pub(super) fn key_at(text: &str, offset: usize) -> Option<NamedKey> {
    let tokens: Vec<_> = Source::new(text).lex().collect();
    let mut finder = Finder::new(text, offset);
    for section in sections(&tokens) {
        let mut guard = RecursionGuard::new(&mut finder, MAX_DEPTH);
        parse_document(section, &mut guard, &mut ());
    }
    finder.found
}

/// The document's tokens in the sections that are read one after another. TOML's parser reads
/// every line after the opening of an array or inline table that the document never closes as
/// part of that value, where the user sees headings: a section begins at each line inside such a
/// value that begins with `[`. A closed value is read whole, so an array of arrays keeps the
/// elements that begin its lines.
fn sections(tokens: &[Token]) -> Vec<&[Token]> {
    let mut unclosed = Unclosed::default();
    let mut guard = RecursionGuard::new(&mut unclosed, MAX_DEPTH);
    parse_document(tokens, &mut guard, &mut ());
    let mut sections = Vec::new();
    let mut start = 0;
    let mut line_start = true;
    for (index, token) in tokens.iter().enumerate() {
        match token.kind() {
            TokenKind::Newline => line_start = true,
            TokenKind::Whitespace => {}
            kind => {
                if line_start
                    && kind == TokenKind::LeftSquareBracket
                    && unclosed.holds(token.span().start())
                    && index > start
                {
                    sections.push(&tokens[start..index]);
                    start = index;
                }
                line_start = false;
            }
        }
    }
    sections.push(&tokens[start..]);
    sections
}

/// The bracket that opens a value: the `[` of an array or the `{` of an inline table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Bracket {
    Array,
    InlineTable,
}

/// Ends the innermost value in `open` when `bracket` closes it, and gives what it held. TOML's
/// parser, recovering from a `[` where an inline table expects a key, closes an array that it
/// never opened; that close ends nothing.
fn close_innermost<T>(open: &mut Vec<(Bracket, T)>, bracket: Bracket) -> Option<T> {
    if open
        .last()
        .is_some_and(|(innermost, _)| *innermost == bracket)
    {
        open.pop().map(|(_, held)| held)
    } else {
        None
    }
}

/// Finds the arrays and inline tables that the document never closes: TOML's parser closes them at
/// the end of the document, with an empty span.
#[derive(Default)]
struct Unclosed {
    /// The bracket and the first byte of each array and inline table that the parser is in.
    open: Vec<(Bracket, usize)>,
    /// The bytes of each outermost value that the document never closes, from its opening on.
    values: Vec<Range<usize>>,
}

impl Unclosed {
    fn close(&mut self, bracket: Bracket, span: Span) {
        let Some(start) = close_innermost(&mut self.open, bracket) else {
            return;
        };
        if self.open.is_empty() && span.is_empty() {
            self.values.push(start..span.end());
        }
    }

    /// Whether byte `offset` is inside a value that the document never closes.
    fn holds(&self, offset: usize) -> bool {
        self.values.iter().any(|value| value.contains(&offset))
    }
}

impl EventReceiver for Unclosed {
    fn inline_table_open(&mut self, span: Span, _error: &mut dyn ErrorSink) -> bool {
        self.open.push((Bracket::InlineTable, span.start()));
        true
    }

    fn inline_table_close(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.close(Bracket::InlineTable, span);
    }

    fn array_open(&mut self, span: Span, _error: &mut dyn ErrorSink) -> bool {
        self.open.push((Bracket::Array, span.start()));
        true
    }

    fn array_close(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.close(Bracket::Array, span);
    }
}

/// Follows the parser's events to the key part at `offset`.
struct Finder<'t> {
    text: &'t str,
    offset: usize,
    found: Option<NamedKey>,
    /// The names of the heading being read, from its `[` or `[[` to its end.
    heading: Option<Vec<String>>,
    /// The table that the document's entries belong to: the last heading's key.
    table: Vec<String>,
    /// For each array and inline table that the parser is in, its bracket and the key of the value
    /// that it is.
    nesting: Vec<(Bracket, Vec<String>)>,
    /// The names of the entry's key being read, up to its `=`.
    keys: Vec<String>,
    /// The key of the value after an entry's `=`, until the value begins.
    value: Option<Vec<String>>,
}

impl<'t> Finder<'t> {
    fn new(text: &'t str, offset: usize) -> Self {
        Self {
            text,
            offset,
            found: None,
            heading: None,
            table: Vec::new(),
            nesting: Vec::new(),
            keys: Vec::new(),
            value: None,
        }
    }

    /// The key that the entries being read belong to: the innermost array or inline table, or
    /// else the table of the last heading.
    fn base(&self) -> &[String] {
        self.nesting.last().map_or(&self.table, |(_, key)| key)
    }

    /// The name that the key part at `span` spells, quoted or bare.
    fn name(&self, span: Span, encoding: Option<Encoding>) -> String {
        let raw = Raw::new_unchecked(&self.text[span.start()..span.end()], encoding, span);
        let mut name = Cow::Borrowed("");
        raw.decode_key(&mut name, &mut ());
        name.into_owned()
    }

    fn start_heading(&mut self) {
        self.heading = Some(Vec::new());
        self.nesting.clear();
        self.keys.clear();
        self.value = None;
    }

    /// Ends the heading being read, at its `]` or, where it has none, at the end of its line.
    fn end_heading(&mut self) {
        if let Some(heading) = self.heading.take() {
            self.table = heading;
        }
    }

    /// Opens an array or an inline table: the value of the entry before it, or an element of the
    /// array that holds it.
    fn open(&mut self, bracket: Bracket) -> bool {
        let key = self.value.take().unwrap_or_else(|| self.base().to_vec());
        self.nesting.push((bracket, key));
        self.keys.clear();
        true
    }

    fn close(&mut self, bracket: Bracket) {
        close_innermost(&mut self.nesting, bracket);
        self.keys.clear();
        self.value = None;
    }
}

impl EventReceiver for Finder<'_> {
    fn std_table_open(&mut self, _span: Span, _error: &mut dyn ErrorSink) {
        self.start_heading();
    }

    fn std_table_close(&mut self, _span: Span, _error: &mut dyn ErrorSink) {
        self.end_heading();
    }

    fn array_table_open(&mut self, _span: Span, _error: &mut dyn ErrorSink) {
        self.start_heading();
    }

    fn array_table_close(&mut self, _span: Span, _error: &mut dyn ErrorSink) {
        self.end_heading();
    }

    fn inline_table_open(&mut self, _span: Span, _error: &mut dyn ErrorSink) -> bool {
        self.open(Bracket::InlineTable)
    }

    fn inline_table_close(&mut self, _span: Span, _error: &mut dyn ErrorSink) {
        self.close(Bracket::InlineTable);
    }

    fn array_open(&mut self, _span: Span, _error: &mut dyn ErrorSink) -> bool {
        self.open(Bracket::Array)
    }

    fn array_close(&mut self, _span: Span, _error: &mut dyn ErrorSink) {
        self.close(Bracket::Array);
    }

    fn simple_key(&mut self, span: Span, encoding: Option<Encoding>, _error: &mut dyn ErrorSink) {
        let name = self.name(span, encoding);
        let at_offset = span.start() <= self.offset && self.offset < span.end();
        let path = if let Some(heading) = self.heading.as_mut() {
            heading.push(name);
            at_offset.then(|| heading.clone())
        } else {
            self.keys.push(name);
            at_offset.then(|| [self.base(), self.keys.as_slice()].concat())
        };
        if let Some(path) = path.filter(|_| self.found.is_none()) {
            self.found = Some(NamedKey {
                path,
                start: span.start(),
                end: span.end(),
            });
        }
    }

    fn key_val_sep(&mut self, _span: Span, _error: &mut dyn ErrorSink) {
        let keys = std::mem::take(&mut self.keys);
        self.value = Some([self.base(), keys.as_slice()].concat());
    }

    fn scalar(&mut self, _span: Span, _encoding: Option<Encoding>, _error: &mut dyn ErrorSink) {
        self.value = None;
    }

    fn value_sep(&mut self, _span: Span, _error: &mut dyn ErrorSink) {
        self.keys.clear();
        self.value = None;
    }

    fn newline(&mut self, _span: Span, _error: &mut dyn ErrorSink) {
        self.end_heading();
        self.keys.clear();
        self.value = None;
    }
}

#[cfg(test)]
#[path = "key_path_tests.rs"]
mod tests;
