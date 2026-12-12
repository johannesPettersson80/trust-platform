//! The key that a position names in a TOML document: a part of a heading's key or of an entry's
//! key, as the names from the document's root. TOML's own parser reads the document and recovers
//! from errors, so a line that is being typed elsewhere hides no other key, and a heading below an
//! array or inline table that is not closed yet still heads the entries under it (specification
//! 14 §6.6.12). The same reading gives the document's string values and where its list entries
//! are, for a key whose description depends on another setting of its entry, and each heading and
//! key, for the setting that a refusal of the runtime names.

use std::borrow::Cow;
use std::ops::Range;

use toml_parser::decoder::{Encoding, ScalarKind};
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

/// The string values of a document and where its list entries are: what a key whose description
/// depends on another setting of its entry needs, such as a driver's setting in `io.toml`, which
/// the driver that its entry names describes.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Entries {
    /// Each string that a key is given, with the key's names from the document's root and the
    /// string's first byte.
    pub(super) strings: Vec<(Vec<String>, usize, String)>,
    /// The names and the first byte of each heading of a list of sections, `[[...]]`.
    pub(super) list_headings: Vec<(Vec<String>, usize)>,
    /// The names of the list and the bytes of each inline table that is an element of a list.
    pub(super) inline_entries: Vec<(Vec<String>, Range<usize>)>,
    /// Each heading, in the order of the document.
    pub(super) headings: Vec<Heading>,
    /// Each key that an entry gives, before its `=`, with its names from the document's root and
    /// the bytes of its last name, in the order of the document.
    pub(super) keys: Vec<(Vec<String>, Range<usize>)>,
}

/// A heading of a document, `[...]` or `[[...]]`.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Heading {
    /// Its names.
    pub(super) path: Vec<String>,
    /// The first byte of its `[` or `[[`.
    pub(super) start: usize,
    /// The bytes of its last name.
    pub(super) name: Range<usize>,
    /// Whether it heads an entry of a list of sections, `[[...]]`.
    pub(super) list: bool,
}

/// The part of a key at byte `offset` of `text`, `None` where the offset is on no key (on a value,
/// a comment, white space or punctuation), and the document's entries.
pub(super) fn read(text: &str, offset: usize) -> (Option<NamedKey>, Entries) {
    let tokens: Vec<_> = Source::new(text).lex().collect();
    let mut finder = Finder::new(text, offset);
    for section in sections(&tokens) {
        let mut guard = RecursionGuard::new(&mut finder, MAX_DEPTH);
        parse_document(section, &mut guard, &mut ());
    }
    (finder.found, finder.entries)
}

/// The part of a key at byte `offset` of `text`; `None` where the offset is on no key.
#[cfg(test)]
pub(super) fn key_at(text: &str, offset: usize) -> Option<NamedKey> {
    read(text, offset).0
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

/// An array or inline table that the parser is in.
struct Open {
    /// The key of the value that it is.
    key: Vec<String>,
    /// For an inline table that is an element of a list, its place in `Entries::inline_entries`.
    entry: Option<usize>,
}

/// Follows the parser's events to the key part at `offset`.
struct Finder<'t> {
    text: &'t str,
    offset: usize,
    found: Option<NamedKey>,
    /// The names of the heading being read, from its `[` or `[[` to its end.
    heading: Option<Vec<String>>,
    /// The first byte of the heading being read, and whether it heads a list of sections.
    heading_start: (usize, bool),
    /// The bytes of the last name read, of a heading or of an entry's key.
    last_name: Range<usize>,
    /// The table that the document's entries belong to: the last heading's key.
    table: Vec<String>,
    /// Each array and inline table that the parser is in, with its bracket.
    nesting: Vec<(Bracket, Open)>,
    /// The names of the entry's key being read, up to its `=`.
    keys: Vec<String>,
    /// The key of the value after an entry's `=`, until the value begins.
    value: Option<Vec<String>>,
    /// The document's string values and list entries.
    entries: Entries,
}

impl<'t> Finder<'t> {
    fn new(text: &'t str, offset: usize) -> Self {
        Self {
            text,
            offset,
            found: None,
            heading: None,
            heading_start: (0, false),
            last_name: 0..0,
            table: Vec::new(),
            nesting: Vec::new(),
            keys: Vec::new(),
            value: None,
            entries: Entries::default(),
        }
    }

    /// The key that the entries being read belong to: the innermost array or inline table, or
    /// else the table of the last heading.
    fn base(&self) -> &[String] {
        self.nesting
            .last()
            .map_or(&self.table, |(_, open)| &open.key)
    }

    /// The name that the key part at `span` spells, quoted or bare.
    fn name(&self, span: Span, encoding: Option<Encoding>) -> String {
        let raw = Raw::new_unchecked(&self.text[span.start()..span.end()], encoding, span);
        let mut name = Cow::Borrowed("");
        raw.decode_key(&mut name, &mut ());
        name.into_owned()
    }

    /// Starts a heading at byte `start`, which heads a list of sections when `list`.
    fn start_heading(&mut self, start: usize, list: bool) {
        self.heading = Some(Vec::new());
        self.heading_start = (start, list);
        self.nesting.clear();
        self.keys.clear();
        self.value = None;
    }

    /// Ends the heading being read, at its `]` or, where it has none, at the end of its line.
    fn end_heading(&mut self) {
        if let Some(heading) = self.heading.take() {
            let (start, list) = self.heading_start;
            if list {
                self.entries.list_headings.push((heading.clone(), start));
            }
            self.entries.headings.push(Heading {
                path: heading.clone(),
                start,
                name: self.last_name.clone(),
                list,
            });
            self.table = heading;
        }
    }

    /// Opens an array or an inline table at byte `start`: the value of the entry before it, or an
    /// element of the array that holds it.
    fn open(&mut self, bracket: Bracket, start: usize) -> bool {
        let element = self.value.is_none()
            && self
                .nesting
                .last()
                .is_some_and(|(outer, _)| *outer == Bracket::Array);
        let key = self.value.take().unwrap_or_else(|| self.base().to_vec());
        let entry = (bracket == Bracket::InlineTable && element).then(|| {
            self.entries
                .inline_entries
                .push((key.clone(), start..start));
            self.entries.inline_entries.len() - 1
        });
        self.nesting.push((bracket, Open { key, entry }));
        self.keys.clear();
        true
    }

    /// Closes the innermost array or inline table, at the byte `end` after it.
    fn close(&mut self, bracket: Bracket, end: usize) {
        if let Some(Open {
            entry: Some(entry), ..
        }) = close_innermost(&mut self.nesting, bracket)
            && let Some((_, bytes)) = self.entries.inline_entries.get_mut(entry)
        {
            bytes.end = end;
        }
        self.keys.clear();
        self.value = None;
    }
}

impl EventReceiver for Finder<'_> {
    fn std_table_open(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.start_heading(span.start(), false);
    }

    fn std_table_close(&mut self, _span: Span, _error: &mut dyn ErrorSink) {
        self.end_heading();
    }

    fn array_table_open(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.start_heading(span.start(), true);
    }

    fn array_table_close(&mut self, _span: Span, _error: &mut dyn ErrorSink) {
        self.end_heading();
    }

    fn inline_table_open(&mut self, span: Span, _error: &mut dyn ErrorSink) -> bool {
        self.open(Bracket::InlineTable, span.start())
    }

    fn inline_table_close(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.close(Bracket::InlineTable, span.end());
    }

    fn array_open(&mut self, span: Span, _error: &mut dyn ErrorSink) -> bool {
        self.open(Bracket::Array, span.start())
    }

    fn array_close(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.close(Bracket::Array, span.end());
    }

    fn simple_key(&mut self, span: Span, encoding: Option<Encoding>, _error: &mut dyn ErrorSink) {
        let name = self.name(span, encoding);
        let at_offset = span.start() <= self.offset && self.offset < span.end();
        self.last_name = span.start()..span.end();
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
        let key = [self.base(), keys.as_slice()].concat();
        if !keys.is_empty() {
            self.entries
                .keys
                .push((key.clone(), self.last_name.clone()));
        }
        self.value = Some(key);
    }

    fn scalar(&mut self, span: Span, encoding: Option<Encoding>, _error: &mut dyn ErrorSink) {
        let Some(key) = self.value.take() else {
            return;
        };
        let raw = Raw::new_unchecked(&self.text[span.start()..span.end()], encoding, span);
        let mut text = Cow::Borrowed("");
        if raw.decode_scalar(&mut text, &mut ()) == ScalarKind::String {
            self.entries
                .strings
                .push((key, span.start(), text.into_owned()));
        }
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
