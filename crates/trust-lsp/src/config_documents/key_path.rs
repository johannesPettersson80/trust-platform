//! The key that a position names in a TOML document: a part of a heading's key or of an entry's
//! key, as the names from the document's root. TOML's own parser reads the document and recovers
//! from errors, so a line that is being typed elsewhere hides no other key, and a heading below an
//! array or inline table that is not closed yet still heads the entries under it (specification
//! 14 §6.6.12). The same reading gives the document's string values and where its list entries
//! are, for a key whose description depends on another setting of its entry, each heading and
//! key, for the setting that a refusal of the runtime names, and what a position is at, for
//! completion.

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

/// The values of a document and where its list entries are: what a key whose description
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
    /// Each string that a key is given or that a list holds, in the order of the document: the
    /// names of the program's variables are among them (specification 25 §12.6).
    pub(super) texts: Vec<Text>,
    /// Each value other than a string that a key is given, with the key's names from the
    /// document's root: the whole number where it is one from 0 to 2^63 - 1, the largest that TOML
    /// holds, otherwise `None` (a negative or larger number, a fraction, a boolean or a date), in
    /// the order of the document.
    pub(super) numbers: Vec<(Vec<String>, Option<u64>)>,
}

/// A string that a key is given, or that a list holds.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Text {
    /// The names of the key, or of the list's key, from the document's root.
    pub(super) key: Vec<String>,
    /// Whether the list holds it.
    pub(super) element: bool,
    /// Its bytes, its quotes among them.
    pub(super) bytes: Range<usize>,
    /// What it says.
    pub(super) text: String,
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

/// What a position of a document is at, for completion (specification 14 §6.6.12).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Place {
    /// In a heading, whose `[` or `[[` is at byte `start`.
    Heading { start: usize },
    /// At a key of the table `table`: where an entry's key may begin, or in its names before its
    /// `=`. `name` holds the bytes of the name at the position, empty where none is yet, and
    /// `inline` the bytes of the inline table that holds the key, up to its `}`, or to the end of
    /// the document where it has none.
    Key {
        table: Vec<String>,
        name: Range<usize>,
        inline: Option<Range<usize>>,
    },
    /// In the value of the key `key`: `token` holds the bytes of the value's token at the
    /// position, empty where none is yet.
    Value {
        key: Vec<String>,
        token: Range<usize>,
    },
    /// Anywhere else: in a comment, after the value of an entry or the closing brackets of a
    /// heading, inside an array, or on a line that the parser recovered from an error before the
    /// position.
    Elsewhere,
}

/// The part of a key at byte `offset` of `text`, `None` where the offset is on no key (on a value,
/// a comment, white space or punctuation), and the document's entries.
pub(super) fn read(text: &str, offset: usize) -> (Option<NamedKey>, Entries) {
    let finder = run(text, offset);
    (finder.found, finder.entries)
}

/// What byte `offset` of `text` is at, and the document's entries.
pub(super) fn place(text: &str, offset: usize) -> (Place, Entries) {
    let finder = run(text, offset);
    let place = match finder.place.clone() {
        Some(place) => place,
        None => finder.place_at(None),
    };
    let place = match place {
        Place::Key {
            table,
            name,
            inline: Some(open),
        } => Place::Key {
            table,
            name,
            inline: Some(inline_table_bytes(text, open.start)),
        },
        other => other,
    };
    (place, finder.entries)
}

/// The document read up to its end, with what it holds and what byte `offset` is at.
fn run(text: &str, offset: usize) -> Finder<'_> {
    let tokens: Vec<_> = Source::new(text).lex().collect();
    let mut finder = Finder::new(text, offset);
    for section in sections(&tokens) {
        let mut guard = RecursionGuard::new(&mut finder, MAX_DEPTH);
        parse_document(section, &mut guard, &mut ());
    }
    finder
}

/// The bytes of the inline table whose `{` is at byte `start` of `text`: up to its `}`, or to the
/// end of the document where it has none.
fn inline_table_bytes(text: &str, start: usize) -> Range<usize> {
    let mut depth = 0_usize;
    for token in Source::new(&text[start..]).lex() {
        match token.kind() {
            TokenKind::LeftCurlyBracket => depth += 1,
            TokenKind::RightCurlyBracket => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return start..start + token.span().end();
                }
            }
            _ => {}
        }
    }
    start..text.len()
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
    /// The first byte of its bracket.
    start: usize,
    /// For an inline table that is an element of a list, its place in `Entries::inline_entries`.
    entry: Option<usize>,
}

/// What an event of the parser is, for what the position is at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Touch {
    /// A name of a key or heading, or a value's token, which the position may be in or at the end
    /// of.
    Word,
    /// A comment, which the position may be in or at the end of.
    Comment,
    /// Anything else.
    Other,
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
    /// What the offset is at, once the events reach it.
    place: Option<Place>,
    /// Whether the line's heading or the value of its innermost entry is complete, until a `,`
    /// or the next line.
    done: bool,
    /// Whether the parser recovered from an error on the line.
    broken: bool,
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
            place: None,
            done: false,
            broken: false,
        }
    }

    /// Notes what the offset is at when the events reach it: at the first event that ends after
    /// the offset or begins at it or after it, or a word or comment that ends at it. The place is
    /// what the events before that one leave.
    fn reach(&mut self, span: Span, touch: Touch) {
        if self.place.is_some() {
            return;
        }
        let ends_at = span.end() == self.offset && touch != Touch::Other;
        if span.end() > self.offset || span.start() >= self.offset || ends_at {
            self.place = Some(self.place_at(Some((span, touch))));
        }
    }

    /// What the offset is at, from the events read so far: before `event`, which reaches the
    /// offset, or at the end of the document.
    fn place_at(&self, event: Option<(Span, Touch)>) -> Place {
        let mut token = self.offset..self.offset;
        match event {
            Some((span, Touch::Comment)) if span.start() < self.offset => return Place::Elsewhere,
            Some((span, Touch::Word)) if span.start() <= self.offset => {
                token = span.start()..span.end();
            }
            _ => {}
        }
        if self.broken {
            return Place::Elsewhere;
        }
        if self.heading.is_some() {
            return Place::Heading {
                start: self.heading_start.0,
            };
        }
        if let Some(key) = &self.value {
            return Place::Value {
                key: key.clone(),
                token,
            };
        }
        if self.done {
            return Place::Elsewhere;
        }
        let (base, inline) = match self.nesting.last() {
            Some((Bracket::Array, _)) => return Place::Elsewhere,
            Some((Bracket::InlineTable, open)) => {
                (open.key.as_slice(), Some(open.start..open.start))
            }
            None => (self.table.as_slice(), None),
        };
        Place::Key {
            table: [base, self.keys.as_slice()].concat(),
            name: token,
            inline,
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
        self.done = false;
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
        self.nesting.push((bracket, Open { key, start, entry }));
        self.keys.clear();
        self.done = false;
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
        self.done = true;
    }
}

impl EventReceiver for Finder<'_> {
    fn std_table_open(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.reach(span, Touch::Other);
        self.start_heading(span.start(), false);
    }

    fn std_table_close(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.reach(span, Touch::Other);
        self.end_heading();
        self.done = true;
    }

    fn array_table_open(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.reach(span, Touch::Other);
        self.start_heading(span.start(), true);
    }

    fn array_table_close(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.reach(span, Touch::Other);
        self.end_heading();
        self.done = true;
    }

    fn inline_table_open(&mut self, span: Span, _error: &mut dyn ErrorSink) -> bool {
        self.reach(span, Touch::Other);
        self.open(Bracket::InlineTable, span.start())
    }

    fn inline_table_close(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.reach(span, Touch::Other);
        self.close(Bracket::InlineTable, span.end());
    }

    fn array_open(&mut self, span: Span, _error: &mut dyn ErrorSink) -> bool {
        self.reach(span, Touch::Other);
        self.open(Bracket::Array, span.start())
    }

    fn array_close(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.reach(span, Touch::Other);
        self.close(Bracket::Array, span.end());
    }

    fn simple_key(&mut self, span: Span, encoding: Option<Encoding>, _error: &mut dyn ErrorSink) {
        self.reach(span, Touch::Word);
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

    fn key_sep(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.reach(span, Touch::Other);
    }

    fn key_val_sep(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.reach(span, Touch::Other);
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
        self.reach(span, Touch::Word);
        self.done = true;
        // A value of a key, or else an element of the innermost list.
        let (key, element) = match self.value.take() {
            Some(key) => (key, false),
            None => match self.nesting.last() {
                Some((Bracket::Array, open)) => (open.key.clone(), true),
                _ => return,
            },
        };
        let raw = Raw::new_unchecked(&self.text[span.start()..span.end()], encoding, span);
        let mut text = Cow::Borrowed("");
        let kind = raw.decode_scalar(&mut text, &mut ());
        if kind != ScalarKind::String {
            if !element {
                let number = match kind {
                    ScalarKind::Integer(radix) => i64::from_str_radix(&text, radix.value())
                        .ok()
                        .and_then(|number| u64::try_from(number).ok()),
                    _ => None,
                };
                self.entries.numbers.push((key, number));
            }
            return;
        }
        let text = text.into_owned();
        if !element {
            self.entries
                .strings
                .push((key.clone(), span.start(), text.clone()));
        }
        self.entries.texts.push(Text {
            key,
            element,
            bytes: span.start()..span.end(),
            text,
        });
    }

    fn value_sep(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.reach(span, Touch::Other);
        self.keys.clear();
        self.value = None;
        self.done = false;
    }

    fn whitespace(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.reach(span, Touch::Other);
    }

    fn comment(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.reach(span, Touch::Comment);
    }

    fn error(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.reach(span, Touch::Other);
        self.broken = true;
    }

    fn newline(&mut self, span: Span, _error: &mut dyn ErrorSink) {
        self.reach(span, Touch::Other);
        self.end_heading();
        self.keys.clear();
        self.value = None;
        self.done = false;
        self.broken = false;
    }
}

#[cfg(test)]
#[path = "key_path_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "key_path_place_tests.rs"]
mod place_tests;
